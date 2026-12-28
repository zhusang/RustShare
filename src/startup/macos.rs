//! The system controls registration. Only the window preference belongs to us.
use super::Mode;
use objc2_core_services::{kAEOpenApplication, keyAELaunchedAsLogInItem, keyAEPropData};
use objc2_foundation::{NSAppleEventManager, NSUserDefaults, ns_string};
use objc2_service_management::{SMAppService, SMAppServiceStatus as Status};

impl Mode {
    // Called from winit's applicationDidFinishLaunching, while the initial
    // Apple event is current. A manual launch always opens the window.
    pub fn launch_mode() -> Self {
        let login = NSAppleEventManager::sharedAppleEventManager()
            .currentAppleEvent()
            .filter(|event| event.eventID() == kAEOpenApplication)
            .and_then(|event| event.paramDescriptorForKeyword(keyAEPropData))
            .is_some_and(|value| value.enumCodeValue() == keyAELaunchedAsLogInItem);
        if login { preference() } else { Self::Off }
    }
}

fn preference() -> Mode {
    if NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("StartInMenuBar")) {
        Mode::Tray
    } else {
        Mode::Window
    }
}

pub struct Setting {
    original: Mode,
    pub mode: Mode,
    pub approval_pending: bool,
}

impl Setting {
    pub fn load() -> Result<Self, String> {
        // GUI tests run without an application bundle and must never change login items.
        let status = if cfg!(test) {
            Status::NotRegistered
        } else {
            // SAFETY: the application deployment target is macOS 13 or newer.
            unsafe { SMAppService::mainAppService().status() }
        };
        let mode = match status {
            Status::Enabled | Status::RequiresApproval => preference(),
            Status::NotRegistered => Mode::Off,
            _ => return Err("请从“应用程序”文件夹运行 RustShare.app。".into()),
        };
        Ok(Self {
            original: mode,
            mode,
            approval_pending: status == Status::RequiresApproval,
        })
    }

    pub fn save_with(&self, save: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        if cfg!(test) || self.mode == self.original {
            return save();
        }
        let current = Self::load()?;
        if current.mode != self.original || current.approval_pending != self.approval_pending {
            return Err("启动项已在其他地方更改，请重新打开设置。".into());
        }
        let toggle = |mode| -> Result<(), String> {
            // SAFETY: use the system's service for this main bundle only, on macOS 13+.
            let service = unsafe { SMAppService::mainAppService() };
            let result = if mode == Mode::Off {
                unsafe { service.unregisterAndReturnError() }
            } else {
                unsafe { service.registerAndReturnError() }
            };
            result.map_err(|e| format!("无法更改登录项。{e}"))
        };
        let change_registration = self.mode == Mode::Off || self.original == Mode::Off;
        if change_registration {
            toggle(self.mode)?;
        }
        if let Err(err) = save() {
            if change_registration && toggle(self.original).is_err() {
                return Err(format!("未能还原启动项，请重新检查设置。{err}"));
            }
            return Err(err);
        }
        NSUserDefaults::standardUserDefaults()
            .setBool_forKey(self.mode == Mode::Tray, ns_string!("StartInMenuBar"));
        Ok(())
    }
}
