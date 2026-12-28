use crate::{
    files,
    language::Language,
    state::{self, Account, Config, Mode, Password, Share, now},
};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

pub(crate) struct Form {
    pub id: Option<String>,
    pub name: String,
    pub paths: Vec<PathBuf>,
    pub mode: Mode,
    pub expiry: Option<u64>,
    pub password: String,
    pub clear_password: bool,
    pub max_mb: String,
    pub directory: bool,
    pub named: bool,
    pub file_alias: String,
    pub listed: Option<bool>,
    pub users: Vec<UserRow>,
}
#[derive(Default)]
pub(crate) struct UserRow {
    pub name: String,
    pub password: String,
    pub saved: Option<Password>,
    pub writable: bool,
}
impl Form {
    pub fn on_home(&self, old: Option<&Share>) -> bool {
        self.directory
            && self.named
            && self.listed.unwrap_or(
                self.mode != Mode::Private
                    && self.password.is_empty()
                    && (self.clear_password || old.is_none_or(|s| s.password.is_none())),
            )
    }

    fn accounts(&self, lang: Language) -> Result<Vec<Account>, String> {
        if self.mode == Mode::Private && self.users.is_empty() {
            return Err("关闭访客访问前，请至少添加一个用户。".into());
        }
        let mut seen = std::collections::HashSet::new();
        let mut accounts = Vec::new();
        for (i, row) in self.users.iter().enumerate() {
            let name = row.name.trim();
            if name.is_empty()
                || name.chars().any(char::is_control)
                || name.chars().count() > 32
                || name == "访客"
            {
                return Err(lang.with(
                    "请填写第 {} 行的用户名，限 32 个字符，不能使用“访客”。",
                    i + 1,
                ));
            }
            if !seen.insert(name.to_lowercase()) {
                return Err(lang.with("用户名“{}”重复了。", name));
            }
            let password = if row.password.is_empty() {
                row.saved
                    .clone()
                    .ok_or_else(|| lang.with("请为“{}”设置登录密码。", name))?
            } else {
                if row.password.trim().chars().count() < 6 {
                    return Err(lang.with("用户“{}”的密码至少需要 6 个字符。", name));
                }
                Password::new(&row.password)
            };
            accounts.push(Account {
                name: name.into(),
                writable: row.writable,
                password,
            });
        }
        Ok(accounts)
    }
}

impl Form {
    pub fn new(paths: Vec<PathBuf>, mode: Mode, lang: Language) -> Self {
        let folder = paths.len() == 1 && paths[0].is_dir();
        let name = if paths.len() == 1 {
            files::label(&paths[0])
        } else {
            lang.with("{} 个共享项目", paths.len())
        };
        Self {
            id: None,
            name,
            paths,
            mode,
            expiry: Some(if mode == Mode::Inbox {
                86400
            } else if folder {
                0
            } else {
                3600
            }),
            password: String::new(),
            clear_password: false,
            max_mb: "2048".into(),
            directory: folder && mode != Mode::Inbox,
            named: folder && mode != Mode::Inbox,
            file_alias: String::new(),
            listed: None,
            users: vec![],
        }
    }
    pub fn edit(s: &Share) -> Self {
        Self {
            id: Some(s.id.clone()),
            name: s.name.clone(),
            paths: s.paths.clone(),
            mode: s.mode,
            expiry: None,
            password: String::new(),
            clear_password: false,
            max_mb: s.max_mb.to_string(),
            directory: s.folder && s.mode != Mode::Inbox,
            named: s.directory_alias().is_some(),
            file_alias: if s.folder {
                String::new()
            } else {
                s.link_alias().unwrap_or_default().to_owned()
            },
            listed: if s.listed && s.mode != Mode::Private && s.password.is_none() {
                None
            } else {
                Some(s.listed)
            },
            users: s
                .accounts
                .iter()
                .map(|a| UserRow {
                    name: a.name.clone(),
                    saved: Some(a.password.clone()),
                    writable: a.writable,
                    password: String::new(),
                })
                .collect(),
        }
    }

    // Validate a draft against the current configuration before touching the listener or disk.
    pub fn apply(
        &self,
        cfg: &mut Config,
        private: &Path,
        activate: bool,
    ) -> Result<String, String> {
        let f = self;
        let old = cfg
            .shares
            .iter()
            .find(|s| Some(&s.id) == f.id.as_ref())
            .cloned();
        if f.id.is_some() && old.is_none() {
            return Err("分享已被移除".into());
        }
        let paths = files::prepare(&f.paths, private, cfg.language)?;
        let folder = paths.len() == 1 && paths[0].is_dir();
        if !folder && (f.directory || f.mode != Mode::Read || !f.users.is_empty()) {
            return Err("请选择一个文件夹来接收文件。".into());
        }
        if f.name.trim().is_empty() {
            return Err("请填写分享名称。".into());
        }
        let id = f.id.clone().unwrap_or_else(state::token);
        let alias = if folder {
            (f.directory && f.named).then(|| cfg.alias_for(&id, f.name.trim()))
        } else {
            cfg.file_alias(&id, &f.file_alias)?
        };
        if f.mode != Mode::Private
            && !f.password.is_empty()
            && f.password.trim().chars().count() < 4
        {
            return Err("访问密码至少需要 4 个字符。".into());
        }
        let max_mb = if !folder {
            2048
        } else {
            f.max_mb
                .parse::<u64>()
                .ok()
                .filter(|m| (1..=1_048_576).contains(m))
                .ok_or("单文件上限请填 1 到 1048576 之间的整数。")?
        };
        let expires = match f.expiry {
            None => old.as_ref().map_or(0, |s| s.expires),
            Some(0) => 0,
            Some(seconds) => now().checked_add(seconds).ok_or("有效期过长")?,
        };
        if expires > 0 && expires <= now() {
            return Err("原链接已过期，请重新选择有效期。".into());
        }
        if f.mode == Mode::Inbox && !f.users.is_empty() {
            return Err("收集任务不能设置账号。".into());
        }
        let accounts = f.accounts(cfg.language)?;
        let password = if f.mode == Mode::Private {
            None
        } else if !f.password.is_empty() {
            Some(Password::new(&f.password))
        } else if f.clear_password {
            None
        } else {
            old.as_ref().and_then(|s| s.password.clone())
        };
        let share = Share {
            id: id.clone(),
            name: f.name.trim().into(),
            alias,
            listed: f.on_home(old.as_ref()),
            paths,
            mode: f.mode,
            folder,
            password,
            accounts,
            expires,
            max_mb,
            enabled: activate || old.as_ref().is_some_and(|s| s.enabled),
        };
        if cfg
            .shares
            .iter()
            .any(|other| other.id != id && share.overlaps(other))
        {
            return Err("收件箱和其他分享的目录不能重复或互相包含。".into());
        }
        // Creating a new link must not silently resume links the user stopped.
        if activate && !cfg.running {
            for s in &mut cfg.shares {
                s.enabled = false
            }
        }
        cfg.shares.retain(|s| s.id != id);
        cfg.shares.insert(0, share);
        cfg.running |= activate;
        Ok(id)
    }
}

pub fn http_url(addr: SocketAddr, path: &str) -> String {
    if addr.port() == 80 {
        format!("http://{}{path}", addr.ip())
    } else {
        format!("http://{addr}{path}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_offline_does_not_resume_or_lose_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let private = dir.path().join("prefs");
        let mut cfg = Config::default();
        let folder = dir.path().join("资料");
        std::fs::create_dir(&folder).unwrap();
        let mut form = Form::new(vec![folder.clone()], Mode::Read, cfg.language);
        form.password = "visitor".into();
        let id = form.apply(&mut cfg, &private, true).unwrap();
        cfg.shares[0].enabled = false;
        cfg.running = false;
        let mut edit = Form::edit(&cfg.shares[0]);
        edit.mode = Mode::Exchange;
        edit.apply(&mut cfg, &private, false).unwrap();
        assert!(!cfg.running && !cfg.shares[0].enabled);
        assert_eq!(cfg.shares[0].id, id);
        assert!(cfg.shares[0].password.as_ref().unwrap().matches("visitor"));
        let inbox = Form::new(vec![folder], Mode::Inbox, cfg.language);
        assert!(inbox.apply(&mut cfg, &private, true).is_err());
        assert!(!cfg.running && cfg.shares.len() == 1);
    }
}
