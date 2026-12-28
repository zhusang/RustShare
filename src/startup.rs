//! The current user's Windows startup entry is the source of truth. Never
//! register on launch, on share edits, or when just opening Settings.
use crate::state::{self, Config, Share};
use std::time::{Duration, Instant};
use windows_registry::CURRENT_USER;

// Windows may stop sending repaint events to a hidden window. Wait only
// during a login launch, before creating the window or hiding it in the tray.
pub fn wait_for_network(cfg: &Config) {
    let deadline = Instant::now() + Duration::from_secs(45);
    while cfg.running
        && cfg.shares.iter().any(Share::active)
        && !state::addresses().contains(&cfg.ip)
    {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        std::thread::sleep(remaining.min(Duration::from_secs(1)));
    }
}

const NAME: &str = "RustShare";
const WINDOW_ARG: &str = "--autostart=window";
const TRAY_ARG: &str = "--autostart=tray";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Window,
    Tray,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "关闭",
            Self::Window => "登录后显示主窗口",
            Self::Tray => "登录后缩小到托盘",
        }
    }

    fn parse(arg: &str) -> Option<Self> {
        match arg {
            WINDOW_ARG => Some(Self::Window),
            TRAY_ARG => Some(Self::Tray),
            _ => None,
        }
    }

    pub fn launch_mode() -> Self {
        std::env::args_os()
            .nth(1)
            .as_deref()
            .and_then(|arg| arg.to_str())
            .and_then(Self::parse)
            .unwrap_or(Self::Off)
    }

    fn command(self, exe: &str) -> Result<Option<String>, String> {
        let arg = match self {
            Self::Off => return Ok(None),
            Self::Window => WINDOW_ARG,
            Self::Tray => TRAY_ARG,
        };
        let cmd = format!(r#""{exe}" {arg}"#);
        // Windows limits the entire Run command line to 260 characters.
        if cmd.encode_utf16().count() > 260 {
            return Err("启动路径太长，请将程序移到较短的路径后再开启自启。".into());
        }
        Ok(Some(cmd))
    }
}

pub struct Setting {
    path: String,
    exe: String,
    original: Option<String>,
    pub mode: Mode,
    pub moved: bool,
}

fn read(path: &str) -> Result<Option<String>, String> {
    match CURRENT_USER.open(path).and_then(|key| key.get_string(NAME)) {
        Ok(value) => Ok(Some(value)),
        // HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND / ERROR_PATH_NOT_FOUND)
        Err(e) if matches!(e.code().0 as u32, 0x8007_0002 | 0x8007_0003) => Ok(None),
        Err(e) => Err(format!("无法读取开机自启设置。{e}")),
    }
}

fn write(path: &str, cmd: Option<&str>) -> Result<(), String> {
    #[cfg(test)]
    assert!(path.starts_with(r"Software\RustShare-Test-"));
    CURRENT_USER
        .create(path)
        .and_then(|key| match cmd {
            Some(cmd) => key.set_string(NAME, cmd),
            None => key.remove_value(NAME),
        })
        .map_err(|e| format!("无法更改开机自启设置。{e}"))
}

impl Setting {
    pub fn load() -> Result<Self, String> {
        #[cfg(not(test))]
        let path = r"Software\Microsoft\Windows\CurrentVersion\Run".to_owned();
        #[cfg(test)]
        let path = format!(r"Software\RustShare-Test-{}", crate::state::token());
        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径。{e}"))?;
        let exe = dunce::simplified(&exe)
            .to_str()
            .ok_or("程序路径不是有效的 Unicode 文本。")?;
        Self::at(path, exe)
    }

    fn at(path: String, exe: &str) -> Result<Self, String> {
        let original = read(&path)?;
        let (mode, moved) = match original.as_deref() {
            None => (Mode::Off, false),
            Some(cmd) => {
                // A differently formatted entry may belong to another program.
                let (old, mode) = cmd
                    .strip_prefix('"')
                    .and_then(|s| s.split_once("\" "))
                    .and_then(|(old, arg)| Mode::parse(arg).map(|mode| (old, mode)))
                    .ok_or("已有同名启动项，未修改。请先检查 Windows 启动应用。")?;
                (mode, !old.eq_ignore_ascii_case(exe))
            }
        };
        Ok(Self {
            path,
            exe: exe.to_owned(),
            original,
            mode,
            moved,
        })
    }

    /// Apply only on confirmation. Restore the old entry if the new network
    /// configuration cannot be activated or saved.
    pub fn save_with(
        &self,
        save_config: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let next = self.mode.command(&self.exe)?;
        if next == self.original {
            return save_config();
        }
        if read(&self.path)? != self.original {
            return Err("启动项已在其他地方更改，请重新打开设置。".into());
        }
        write(&self.path, next.as_deref())?;
        if let Err(error) = save_config() {
            if read(&self.path).as_ref() != Ok(&next)
                || write(&self.path, self.original.as_deref()).is_err()
            {
                return Err(format!("未能还原启动项，请重新检查设置。{error}"));
            }
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_round_trip_in_isolated_key() {
        // A unique volatile key outside the Windows startup locations.
        let path = format!(r"Software\RustShare-Test-{}", crate::state::token());
        let key = CURRENT_USER
            .options()
            .create()
            .read()
            .write()
            .volatile()
            .open(&path)
            .unwrap();
        key.set_string("unrelated", "keep").unwrap();
        let exe = r"C:\中文 工作目录\RustShare 0.3.2.exe";
        let load = || Setting::at(path.clone(), exe).unwrap();
        let mut form = load();
        assert_eq!(form.mode, Mode::Off);
        form.mode = Mode::Tray;
        assert_eq!(load().mode, Mode::Off);
        form.save_with(|| Ok(())).unwrap();
        assert_eq!(
            key.get_string(NAME).unwrap(),
            format!(r#""{exe}" --autostart=tray"#)
        );
        let mut moved = Setting::at(path.clone(), r"D:\新位置\RustShare.exe").unwrap();
        assert_eq!(moved.mode, Mode::Tray);
        assert!(moved.moved);
        moved.save_with(|| Ok(())).unwrap();
        assert_eq!(
            key.get_string(NAME).unwrap(),
            r#""D:\新位置\RustShare.exe" --autostart=tray"#
        );
        assert!(
            form.save_with(|| panic!("stale settings should not save"))
                .is_err()
        );
        moved = load();
        moved.mode = Mode::Window;
        assert!(moved.save_with(|| Err("port occupied".into())).is_err());
        assert_eq!(load().mode, Mode::Tray);
        moved.save_with(|| Ok(())).unwrap();
        let mut disable = load();
        assert_eq!(disable.mode, Mode::Window);
        disable.mode = Mode::Off;
        disable.save_with(|| Ok(())).unwrap();
        assert!(read(&path).unwrap().is_none());
        assert_eq!(key.get_string("unrelated").unwrap(), "keep");
        key.set_string(NAME, "custom command").unwrap();
        assert!(Setting::at(path.clone(), exe).is_err());
        assert_eq!(key.get_string(NAME).unwrap(), "custom command");
        assert!(Mode::Tray.command(&"x".repeat(260)).is_err());
        drop(key);
        CURRENT_USER.remove_tree(path).unwrap();
    }
}
