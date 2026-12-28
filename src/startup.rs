#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::Setting;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Setting;

#[cfg(windows)]
use crate::state::{self, Config, Share};
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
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
}
