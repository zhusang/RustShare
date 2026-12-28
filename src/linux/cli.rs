use super::SOCKET;
use crate::{
    sharing::{Form, UserRow, http_url},
    state::{Config, Mode, Share},
};
use clap::{Args, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, IsTerminal, Write},
    net::{Shutdown, SocketAddr},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Parser)]
#[command(
    name = "rustshare",
    version,
    about = "通过容器内的本地套接字管理 RustShare"
)]
pub(super) struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Serialize, Deserialize)]
pub(super) enum Command {
    /// 启动容器内的管理进程
    Serve,
    /// 查看服务状态和访客地址
    Status,
    /// 开始提供已启用的分享
    Start,
    /// 停止 HTTP 共享，管理命令仍可用
    Stop,
    /// 查看最近的传输记录
    Logs,
    /// 管理文件、目录和收集任务
    #[command(subcommand)]
    Share(ShareCmd),
    /// 管理指定目录的账号
    #[command(subcommand)]
    User(UserCmd),
}

#[derive(Subcommand, Serialize, Deserialize)]
pub(super) enum ShareCmd {
    /// 列出 ID、权限和分享链接
    List,
    /// 选一个目录或一个及以上文件，必须位于 /data 内
    Add {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        #[command(flatten)]
        options: Options,
        /// 同时创建首个账号，密码从终端读取
        #[arg(long)]
        user: Option<String>,
        #[arg(long, requires = "user")]
        writable: bool,
    },
    /// 修改分享，未指定的选项保持原值
    Edit {
        id: String,
        #[command(flatten)]
        options: Options,
    },
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
    /// 仅移除链接，保留原文件
    Remove {
        id: String,
    },
}

#[derive(Args, Default, Serialize, Deserialize)]
pub(super) struct Options {
    #[arg(long)]
    name: Option<String>,
    /// 只读、读写、收集、仅账号
    #[arg(long, value_enum)]
    mode: Option<Mode>,
    /// 自定义文件链接，传空字符串可清除
    #[arg(long)]
    alias: Option<String>,
    /// 在共享首页列出目录
    #[arg(long, action = clap::ArgAction::Set)]
    listed: Option<bool>,
    /// 有效秒数，0 表示长期
    #[arg(long)]
    expires: Option<u64>,
    /// 每个文件的上传上限，单位 MB
    #[arg(long)]
    max_mb: Option<u64>,
    /// 交互设置访客密码
    #[arg(long, conflicts_with = "clear_password")]
    password: bool,
    #[arg(long)]
    clear_password: bool,
}

#[derive(Subcommand, Serialize, Deserialize)]
pub(super) enum UserCmd {
    /// 添加或更新账号，默认只读，交互输入新密码
    Set {
        id: String,
        name: String,
        #[arg(long)]
        writable: bool,
    },
    Remove {
        id: String,
        name: String,
    },
}

#[derive(Serialize, Deserialize)]
pub(super) struct Request {
    pub command: Command,
    pub(super) guest: String,
    pub(super) account: String,
}

fn password(prompt: &str) -> Result<String, String> {
    let input = if io::stdin().is_terminal() {
        rpassword::prompt_password(prompt).map_err(|e| e.to_string())?
    } else {
        let mut line = String::new();
        io::stdin()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        line.trim_end_matches(['\r', '\n']).to_owned()
    };
    if input.trim().is_empty() {
        return Err("密码不能为空".into());
    }
    Ok(input)
}

pub(super) fn send(command: Command) -> Result<(), String> {
    let guest = match &command {
        Command::Share(ShareCmd::Edit { options, .. } | ShareCmd::Add { options, .. })
            if options.password =>
        {
            password("访客密码：")?
        }
        _ => String::new(),
    };
    let account = match &command {
        Command::Share(ShareCmd::Add { user: Some(_), .. })
        | Command::User(UserCmd::Set { .. }) => password("账号密码：")?,
        _ => String::new(),
    };
    let payload = serde_json::to_vec(&Request {
        command,
        guest,
        account,
    })
    .map_err(|e| e.to_string())?;
    if payload.len() > super::MAX_REQUEST {
        return Err("命令过长".into());
    }
    let mut client =
        UnixStream::connect(SOCKET).map_err(|e| format!("无法连接本地管理进程。{e}"))?;
    client
        .set_read_timeout(Some(Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
    client
        .write_all(&payload)
        .and_then(|_| client.shutdown(Shutdown::Write))
        .map_err(|e| e.to_string())?;
    let response: Result<String, String> =
        serde_json::from_reader(client).map_err(|e| e.to_string())?;
    println!("{}", response?);
    Ok(())
}

fn find<'a>(cfg: &'a Config, id: &str) -> Result<&'a Share, String> {
    cfg.shares
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| "找不到分享 ID".to_owned())
}

pub(super) fn describe(share: &Share, public: SocketAddr) -> String {
    let state = if share.expired() {
        "expired"
    } else if share.enabled {
        "enabled"
    } else {
        "paused"
    };
    let users = share
        .accounts
        .iter()
        .map(|a| format!("{}={}", a.name, if a.writable { "rw" } else { "ro" }))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{}  {}  {}  {}  {}  expires={} max_mb={} password={} users=[{}]",
        share.id,
        state,
        share.mode.label(),
        share.name,
        http_url(public, &share.link_path()),
        share.expires,
        share.max_mb,
        share.password.is_some(),
        users
    )
}

impl Options {
    fn update(self, f: &mut Form, guest: String) -> Result<(), String> {
        if let Some(name) = self.name {
            if name.chars().any(char::is_control) {
                return Err("分享名称包含控制字符".into());
            }
            f.name = name;
        }
        let folder = f.paths.len() == 1 && f.paths[0].is_dir();
        if let Some(mode) = self.mode {
            if (f.mode == Mode::Inbox) != (mode == Mode::Inbox) {
                return Err("收集任务请单独创建".into());
            }
            f.mode = mode;
        }
        if self.password && (guest.is_empty() || f.mode == Mode::Private) {
            return Err("请为允许访客的分享输入密码".into());
        }
        if let Some(alias) = self.alias {
            if folder {
                return Err("目录链接请使用 --name 指定".into());
            }
            f.file_alias = alias;
        }
        if let Some(listed) = self.listed {
            if !f.directory || !f.named {
                return Err("只有具名共享目录可在首页显示".into());
            }
            f.listed = Some(listed);
        }
        if let Some(limit) = self.max_mb {
            if !folder {
                return Err("文件分享无需设置上传上限".into());
            }
            f.max_mb = limit.to_string();
        }
        f.expiry = self.expires.or(f.expiry);
        f.password = guest;
        f.clear_password = self.clear_password;
        Ok(())
    }
}

impl Request {
    /// Only the daemon calls this, on a private copy of the configuration.
    pub(super) fn change(
        self,
        cfg: &mut Config,
        private: &Path,
        data: &Path,
    ) -> Result<Option<String>, String> {
        let mut updated = None;
        match self.command {
            Command::Start => cfg.running = true,
            Command::Stop => cfg.running = false,
            Command::Share(ShareCmd::Add {
                paths,
                options,
                user,
                writable,
            }) => {
                super::check_paths(&paths, data)?;
                let mut form = Form::new(paths, options.mode.unwrap_or(Mode::Read), cfg.language);
                options.update(&mut form, self.guest)?;
                if let Some(name) = user {
                    form.users.push(UserRow {
                        name,
                        password: self.account,
                        writable,
                        saved: None,
                    });
                }
                updated = Some(form.apply(cfg, private, true)?);
            }
            Command::Share(ShareCmd::Edit { id, options }) => {
                let mut form = Form::edit(find(cfg, &id)?);
                options.update(&mut form, self.guest)?;
                updated = Some(form.apply(cfg, private, false)?);
            }
            Command::Share(ShareCmd::Remove { id }) => {
                find(cfg, &id)?;
                cfg.shares.retain(|s| s.id != id);
            }
            Command::Share(action @ (ShareCmd::Pause { .. } | ShareCmd::Resume { .. })) => {
                let (id, enable) = match action {
                    ShareCmd::Pause { id } => (id, false),
                    ShareCmd::Resume { id } => (id, true),
                    _ => unreachable!(),
                };
                let share = cfg
                    .shares
                    .iter_mut()
                    .find(|s| s.id == id)
                    .ok_or("找不到分享 ID")?;
                if enable && share.expired() {
                    return Err("请先用 --expires 延长有效期".into());
                }
                share.enabled = enable;
                updated = Some(id);
            }
            Command::User(cmd) => {
                let id = match &cmd {
                    UserCmd::Set { id, .. } | UserCmd::Remove { id, .. } => id,
                };
                let s = find(cfg, id)?;
                if !s.folder || s.mode == Mode::Inbox {
                    return Err("仅共享目录支持账号".into());
                }
                let mut form = Form::edit(s);
                match cmd {
                    UserCmd::Set { name, writable, .. } => {
                        form.users.retain(|a| a.name != name.trim());
                        form.users.push(UserRow {
                            name,
                            password: self.account,
                            writable,
                            saved: None,
                        });
                    }
                    UserCmd::Remove { name, .. } => {
                        if s.account(&name).is_none() {
                            return Err("找不到账号".into());
                        }
                        form.users.retain(|a| a.name != name);
                    }
                }
                updated = Some(form.apply(cfg, private, false)?);
            }
            _ => return Err("无效的管理命令".into()),
        }
        Ok(updated)
    }
}
