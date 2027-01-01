use network_interface::{NetworkInterface, NetworkInterfaceConfig};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    io::Write,
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::{SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn token() -> String {
    hex::encode(rand::random::<[u8; 16]>())
}

#[cfg(windows)]
fn preferred_index() -> Option<u32> {
    let mut index = 0;
    // Query Windows' routing table for the default interface without opening a socket.
    // SAFETY: index is a writable u32 that remains valid for this synchronous call.
    let status = unsafe {
        windows_sys::Win32::NetworkManagement::IpHelper::GetBestInterface(
            u32::from_ne_bytes([192, 0, 2, 1]),
            &mut index,
        )
    };
    (status == 0).then_some(index)
}

pub fn addresses() -> Vec<Ipv4Addr> {
    let mut list = vec![];
    #[cfg(windows)]
    let index = preferred_index();
    #[cfg(not(windows))]
    let index = None;
    let mut preferred = None;
    for nic in NetworkInterface::show().unwrap_or_default() {
        for a in nic.addr {
            if let IpAddr::V4(ip) = a.ip()
                && ip.is_private()
            {
                if Some(nic.index) == index {
                    preferred = Some(ip);
                }
                list.push(ip);
            }
        }
    }
    list.sort_by_key(|ip| (Some(*ip) != preferred, ip.octets()[0] != 192, *ip));
    list.dedup();
    list.push(Ipv4Addr::LOCALHOST);
    list
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Password {
    salt: [u8; 16],
    digest: [u8; 32],
}
impl Password {
    pub fn dummy() -> Self {
        Self {
            salt: [0; 16],
            digest: [0; 32],
        }
    }
    fn hash(pw: &str, salt: [u8; 16]) -> [u8; 32] {
        let mut output = [0; 32];
        pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pw.as_bytes(), &salt, 600_000, &mut output);
        output
    }
    pub fn new(pw: &str) -> Self {
        let salt = rand::random();
        Self {
            salt,
            digest: Self::hash(pw, salt),
        }
    }
    pub fn matches(&self, pw: &str) -> bool {
        self.digest.ct_eq(&Self::hash(pw, self.salt)).into()
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(target_os = "linux", derive(clap::ValueEnum))]
pub enum Mode {
    Read,
    Exchange,
    Inbox,
    Private,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Read => "只读分享",
            Self::Exchange => "双向共享",
            Self::Inbox => "文件收集",
            Self::Private => "仅限账号",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub password: Password,
    pub writable: bool,
}

pub struct Session {
    pub share: String,
    pub user: Option<String>,
    pub expires: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Share {
    pub id: String,
    pub name: String,
    // Earlier shares remain accessible only through their original links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(default)]
    pub listed: bool,
    pub paths: Vec<PathBuf>,
    pub folder: bool,
    pub mode: Mode,
    pub password: Option<Password>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Account>,
    pub expires: u64,
    pub max_mb: u64,
    pub enabled: bool,
}
impl Share {
    pub fn link_alias(&self) -> Option<&str> {
        self.alias.as_deref().filter(|_| self.mode != Mode::Inbox)
    }
    pub fn directory_alias(&self) -> Option<&str> {
        self.link_alias().filter(|_| self.folder)
    }
    pub fn display_name(&self) -> &str {
        self.directory_alias().unwrap_or(&self.name)
    }
    pub fn on_home(&self) -> bool {
        self.listed && self.active() && self.directory_alias().is_some()
    }
    pub fn link_path(&self) -> String {
        match self.link_alias() {
            Some(alias) => alias_path(alias),
            None => format!("/s/{}", self.id),
        }
    }
    pub fn account(&self, name: &str) -> Option<&Account> {
        if !self.folder || self.mode == Mode::Inbox {
            return None;
        }
        self.accounts.iter().find(|a| a.name == name)
    }
    pub fn credential(&self, user: Option<&str>) -> Option<&Password> {
        match user {
            Some(name) => self.account(name).map(|a| &a.password),
            None if self.mode == Mode::Private => None,
            None => self.password.as_ref(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    pub fn guest_label(&self) -> &'static str {
        if self.folder {
            match self.mode {
                Mode::Read => "访客只读",
                Mode::Exchange => "访客读写",
                _ => self.mode.label(),
            }
        } else {
            self.mode.label()
        }
    }
    pub fn active(&self) -> bool {
        self.enabled && !self.expired()
    }
    pub fn expired(&self) -> bool {
        self.expires != 0 && self.expires <= now()
    }
    pub fn root(&self) -> &Path {
        &self.paths[0]
    }
    pub fn overlaps(&self, other: &Self) -> bool {
        if self.mode != Mode::Inbox && other.mode != Mode::Inbox {
            return false;
        }
        self.paths
            .iter()
            .any(|a| other.paths.iter().any(|b| overlaps(a, b)))
    }
}

pub fn overlaps(a: &Path, b: &Path) -> bool {
    #[cfg(target_os = "linux")]
    return a.starts_with(b) || b.starts_with(a);
    #[cfg(not(target_os = "linux"))]
    {
        let a = a.to_string_lossy().to_lowercase();
        let b = b.to_string_lossy().to_lowercase();
        Path::new(&a).starts_with(&b) || Path::new(&b).starts_with(&a)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum CloseAction {
    #[default]
    Ask,
    Tray,
    Exit,
}
#[cfg(not(target_os = "linux"))]
impl CloseAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "每次询问",
            Self::Tray => "缩小到托盘",
            Self::Exit => "直接退出",
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub language: crate::language::Language,
    pub ip: Ipv4Addr,
    pub port: u16,
    pub running: bool,
    pub shares: Vec<Share>,
    #[serde(default)]
    pub close_action: CloseAction,
}

// Leave Chinese characters readable when copying a URL. Escape ASCII delimiters
// even in names like "A #1" and "100%". A name always occupies one path segment.
pub fn alias_path(name: &str) -> String {
    use std::fmt::Write;
    let mut out = String::from("/");
    for c in name.chars() {
        if c.is_ascii() && !c.is_ascii_alphanumeric() && !"-._~".contains(c) {
            write!(out, "%{:02X}", c as u8).unwrap();
        } else {
            out.push(c);
        }
    }
    out
}

const RESERVED_ALIASES: [&str; 4] = ["s", "reader", "catalog.json", "favicon.ico"];

impl Config {
    // Include paused and expired shares so resuming one cannot take over a link.
    fn other_aliases(&self, id: &str) -> impl Iterator<Item = String> {
        self.shares
            .iter()
            .filter(move |s| s.id != id)
            .filter_map(Share::link_alias)
            .map(str::to_lowercase)
    }

    // An explicitly chosen address must never be silently renamed.
    pub fn file_alias(&self, id: &str, input: &str) -> Result<Option<String>, &'static str> {
        let input = input.trim();
        if input.is_empty() {
            return Ok(None);
        }
        let alias = input.strip_prefix('/').unwrap_or(input).trim();
        if matches!(alias, "" | "." | "..")
            || alias.contains(['/', '\\'])
            || alias.chars().any(char::is_control)
        {
            return Err("只填链接的最后一段，例如 baobiao。");
        }
        if alias.chars().count() > 128 {
            return Err("自定义链接最多 128 个字符。");
        }
        let key = alias.to_lowercase();
        if RESERVED_ALIASES.contains(&key.as_str()) {
            return Err("这是系统保留的地址，请换一个。");
        }
        if self.other_aliases(id).any(|other| other == key) {
            return Err("此链接已被其他分享占用，请换一个。");
        }
        Ok(Some(alias.to_owned()))
    }

    pub fn alias_for(&self, id: &str, name: &str) -> String {
        if let Some(old) = self.shares.iter().find(|s| s.id == id && s.name == name)
            && let Some(alias) = old.directory_alias()
        {
            return alias.to_owned();
        }
        let mut base: String = name
            .trim()
            .chars()
            .take(128)
            .map(|c| {
                if c.is_control() || matches!(c, '/' | '\\') {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        if matches!(base.as_str(), "" | "." | "..") {
            base = "共享目录".into();
        }
        let mut used: HashSet<_> = self.other_aliases(id).collect();
        used.extend(RESERVED_ALIASES.map(String::from));
        let mut candidate = base.clone();
        let mut n = 2;
        while used.contains(&candidate.to_lowercase()) {
            candidate = format!("{base}-{n}");
            n += 1;
        }
        candidate
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            language: Default::default(),
            ip: addresses()[0],
            port: 8787,
            running: false,
            shares: vec![],
            close_action: CloseAction::Ask,
        }
    }
}

#[derive(Clone)]
pub struct Activity {
    pub time: u64,
    pub title: String,
    pub action: &'static str,
    pub file: String,
    pub ip: IpAddr,
    pub user: String,
}
#[derive(Default)]
pub struct History {
    pub events: VecDeque<Activity>,
    pub counts: HashMap<String, [usize; 2]>,
}

#[derive(Default)]
pub struct Access {
    pub sessions: HashMap<String, Session>,
    pub attempts: HashMap<(String, IpAddr), (u64, u32)>,
}

pub struct Store {
    pub dir: PathBuf,
    // A desktop frame can keep its snapshot while an edit publishes the next
    // configuration, without cloning all paths and accounts or holding a lock.
    pub config: RwLock<Arc<Config>>,
    pub log: Mutex<History>,
    #[cfg(not(target_os = "linux"))]
    pub on_activity: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    pub access: Mutex<Access>,
    pub uploads: tokio::sync::Semaphore,
    pub archives: Arc<tokio::sync::Semaphore>,
    pub logins: Arc<tokio::sync::Semaphore>,
    _lock: fs::File,
}
pub type Shared = Arc<Store>;

impl Store {
    pub fn load(dir: PathBuf) -> Result<Shared, String> {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dir = dunce::canonicalize(dir).map_err(|e| e.to_string())?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("rustshare.lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| "RustShare 已在运行，或无法锁定配置目录。")?;
        let file = dir.join("shares.json");
        let cfg: Config = if file.exists() {
            serde_json::from_slice(&fs::read(&file).map_err(|e| e.to_string())?)
                .map_err(|e| format!("配置无法读取，未覆盖原文件。\n{}\n{e}", file.display()))?
        } else {
            Config::default()
        };
        if cfg.shares.iter().any(|s| s.paths.is_empty()) {
            return Err("配置缺少共享路径".into());
        }
        Ok(Arc::new(Self {
            dir,
            config: RwLock::new(Arc::new(cfg)),
            log: Mutex::default(),
            #[cfg(not(target_os = "linux"))]
            on_activity: Default::default(),
            access: Mutex::default(),
            uploads: tokio::sync::Semaphore::new(8),
            archives: Arc::new(tokio::sync::Semaphore::new(2)),
            logins: Arc::new(tokio::sync::Semaphore::new(2)),
            _lock: lock,
        }))
    }
    pub fn save(&self, cfg: Config) -> Result<(), String> {
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(&cfg).map_err(|e| e.to_string())?;
        tmp.write_all(&bytes)
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        tmp.persist(self.dir.join("shares.json"))
            .map_err(|e| e.to_string())?;
        let mut old = self.config.write().unwrap();
        let mut auth = self.access.lock().unwrap();
        auth.sessions.retain(|_, session| {
            let credential = |c: &Config| {
                c.shares
                    .iter()
                    .find(|s| s.id == session.share && s.active())
                    .and_then(|s| s.credential(session.user.as_deref()))
                    .cloned()
            };
            let prev = credential(&old);
            cfg.running && session.expires > now() && prev.is_some() && prev == credential(&cfg)
        });
        *old = Arc::new(cfg);
        Ok(())
    }
    pub fn record(
        &self,
        s: &Share,
        action: &'static str,
        file: &str,
        ip: IpAddr,
        user: Option<&str>,
    ) {
        let mut log = self.log.lock().unwrap();
        let counts = log.counts.entry(s.id.clone()).or_default();
        if action == "上传" {
            counts[1] += 1;
        } else if action == "下载" {
            counts[0] += 1;
        }
        log.events.push_front(Activity {
            time: now(),
            title: s.name.clone(),
            action,
            file: file.to_owned(),
            ip,
            user: user.unwrap_or("访客").to_owned(),
        });
        log.events.truncate(200);
        drop(log);
        #[cfg(not(target_os = "linux"))]
        if let Some(wake) = self.on_activity.get() {
            wake();
        }
    }
}
