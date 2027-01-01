//! The daemon alone owns the store and HTTP listener. The CLI uses a private,
//! container-local Unix socket even while sharing is stopped.
mod cli;

use crate::{
    server::Server,
    sharing::http_url,
    state::{Config, Share, Shared, Store},
};
use clap::Parser;
use cli::{Cli, Command, Request, ShareCmd, describe};
use std::{
    env, fs, io,
    net::{Ipv4Addr, SocketAddr},
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    runtime::Runtime,
    signal::unix::{SignalKind, signal},
    time::{interval, timeout},
};

const SOCKET: &str = "/tmp/rustshare.sock";
const MAX_REQUEST: usize = 65536;

// Two bind mounts can point at the same host directory under unrelated paths.
// Never list, descend into or share the private configuration directory.
static CONFIG_DIR: std::sync::OnceLock<(u64, u64)> = std::sync::OnceLock::new();

pub fn is_config_dir(meta: &fs::Metadata) -> bool {
    meta.is_dir() && CONFIG_DIR.get() == Some(&(meta.dev(), meta.ino()))
}

fn check_paths(paths: &[PathBuf], data: &Path) -> Result<(), String> {
    for p in paths {
        // Require an absolute, canonical path on input too. A symlinked ancestor
        // must not turn a path in the data mount into a path in /config.
        let rel = p
            .strip_prefix(data)
            .map_err(|_| "只能共享 /data 内的路径")?;
        if p.ancestors()
            .take_while(|a| a.starts_with(data))
            .any(|a| fs::metadata(a).is_ok_and(|m| is_config_dir(&m)))
        {
            return Err("不能共享配置目录及其内容".into());
        }
        if rel.components().any(|part| {
            !matches!(part, std::path::Component::Normal(name)
            if name.to_str().is_some_and(crate::files::valid_name))
        }) || fs::canonicalize(p).as_ref().ok() != Some(p)
        {
            return Err(format!("路径无效、包含链接或无法读取：{}", p.display()));
        }
    }
    Ok(())
}

struct Daemon<'a> {
    runtime: &'a Runtime,
    db: Shared,
    data: PathBuf,
    bind: SocketAddr,
    public: SocketAddr,
    server: Option<Server>,
}

impl Daemon<'_> {
    fn apply(&mut self, cfg: Config) -> Result<(), String> {
        let active = cfg.running && cfg.shares.iter().any(Share::active);
        if active {
            for s in cfg.shares.iter().filter(|s| s.active()) {
                check_paths(&s.paths, &self.data)?;
            }
        }
        // Start the listener before committing. On failure, keep the previous
        // configuration; an uncommitted listener is dropped on return.
        let start = active && !self.server.as_ref().is_some_and(Server::alive);
        let next = if start {
            Some(Server::start(self.runtime, self.db.clone(), self.bind)?)
        } else {
            None
        };
        self.db.save(cfg)?;
        if !active {
            self.server = None;
        } else if start {
            self.server = next;
        }
        Ok(())
    }

    fn handle(&mut self, req: Request) -> Result<String, String> {
        let cfg = self.db.config.read().unwrap().clone();
        match req.command {
            Command::Status => Ok(format!(
                "RustShare {}  {}  {}  shares={}",
                crate::APP_VERSION,
                if self.server.as_ref().is_some_and(Server::alive) {
                    "online"
                } else {
                    "stopped"
                },
                http_url(self.public, "/"),
                cfg.shares.len()
            )),
            Command::Share(ShareCmd::List) => Ok(cfg
                .shares
                .iter()
                .map(|s| describe(s, self.public))
                .collect::<Vec<_>>()
                .join("\n")),
            Command::Logs => Ok(self
                .db
                .log
                .lock()
                .unwrap()
                .events
                .iter()
                .map(|e| {
                    format!(
                        "{}  {}  {}  {}  {}  {}",
                        e.time, e.ip, e.user, e.action, e.title, e.file
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")),
            _ => {
                let mut cfg = (*cfg).clone();
                let changed = req.change(&mut cfg, &self.db.dir, &self.data)?;
                let message = changed
                    .and_then(|id| cfg.shares.iter().find(|s| s.id == id))
                    .map(|s| describe(s, self.public))
                    .unwrap_or_else(|| "OK".into());
                self.apply(cfg)?;
                Ok(message)
            }
        }
    }

    async fn client(&mut self, mut stream: UnixStream) -> io::Result<()> {
        let mut bytes = Vec::new();
        (&mut stream)
            .take(MAX_REQUEST as u64 + 1)
            .read_to_end(&mut bytes)
            .await?;
        let response = if bytes.len() > MAX_REQUEST {
            Err("命令过长".into())
        } else {
            serde_json::from_slice::<Request>(&bytes)
                .map_err(|_| "无法识别管理命令".to_owned())
                .and_then(|req| self.handle(req))
        };
        stream.write_all(&serde_json::to_vec(&response)?).await?;
        stream.shutdown().await
    }

    async fn serve(&mut self) -> io::Result<()> {
        let mut terminate = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        if let Ok(meta) = fs::symlink_metadata(SOCKET) {
            if !meta.file_type().is_socket() {
                return Err(io::Error::other("管理套接字路径已被占用"));
            }
            fs::remove_file(SOCKET)?;
        }
        let socket = UnixListener::bind(SOCKET)?;
        fs::set_permissions(SOCKET, fs::Permissions::from_mode(0o600))?;
        let mut tick = interval(Duration::from_secs(1));
        eprintln!("RustShare {} 管理服务已启动", crate::APP_VERSION);
        loop {
            tokio::select! {
                _ = terminate.recv() => break,
                _ = interrupt.recv() => break,
                _ = tick.tick() => {
                    if let Some(server) = &self.server {
                        if !server.alive() {
                            return Err(io::Error::other("HTTP 服务异常停止"));
                        }
                        if !self.db.config.read().unwrap().shares.iter().any(Share::active) {
                            self.server = None;
                        }
                    }
                },
                incoming = socket.accept() => {
                    let (client, _) = incoming?;
                    // Serialize changes. A stalled CLI must not hold up later commands.
                    if !matches!(timeout(Duration::from_secs(5), self.client(client)).await, Ok(Ok(()))) {
                        eprintln!("管理客户端已断开或超时");
                    }
                },
            }
        }
        self.server = None;
        fs::remove_file(SOCKET)
    }
}

pub fn run() -> Result<(), String> {
    let command = Cli::parse().command;
    if !matches!(command, Command::Serve) {
        return cli::send(command);
    }

    let ip = env::var("RUSTSHARE_HOST_IP")
        .unwrap_or_default()
        .parse::<Ipv4Addr>()
        .ok()
        .filter(|ip| ip.is_private() || ip.is_loopback())
        .ok_or("RUSTSHARE_HOST_IP 需要填写宿主机的私有 IPv4 或回环地址")?;
    let port = env::var("RUSTSHARE_PORT")
        .unwrap_or_else(|_| "8787".into())
        .parse::<u16>()
        .ok()
        .filter(|&port| port > 0)
        .ok_or("RUSTSHARE_PORT 无效")?;
    let db = Store::load("/config".into())?;
    let meta = fs::metadata(&db.dir).map_err(|e| e.to_string())?;
    CONFIG_DIR
        .set((meta.dev(), meta.ino()))
        .map_err(|_| "配置目录已初始化")?;
    let data = fs::canonicalize("/data").map_err(|e| format!("无法打开 /data。{e}"))?;
    if data != Path::new("/data")
        || !data.is_dir()
        || is_config_dir(&fs::metadata(&data).map_err(|e| e.to_string())?)
    {
        return Err("请分别挂载 /data 和 /config".into());
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let mut cfg = db.config.read().unwrap().as_ref().clone();
    cfg.ip = ip;
    cfg.port = port;
    let mut daemon = Daemon {
        runtime: &runtime,
        db,
        data,
        public: (ip, port).into(),
        // Only the container listens on all interfaces. Compose publishes a
        // specific host IP, which is also used to build the visitor links.
        bind: (Ipv4Addr::UNSPECIFIED, 8787).into(),
        server: None,
    };
    // Keep local management usable if a data mount or a shared folder disappeared.
    if let Err(error) = daemon.apply(cfg) {
        eprintln!("共享未恢复。{error}。修复后运行 rustshare start。");
    }
    runtime.block_on(daemon.serve()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
