#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod files;
#[cfg(windows)]
mod firewall;
#[cfg(not(target_os = "linux"))]
mod gui;
mod language;
#[cfg(target_os = "linux")]
mod linux;
mod server;
mod sharing;
#[cfg(not(target_os = "linux"))]
mod startup;
mod state;

#[cfg(windows)]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const APP_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
#[cfg(not(target_os = "linux"))]
const MARK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mark.rgba"));

#[cfg(not(target_os = "linux"))]
fn launch() -> Result<(), String> {
    let base = directories::BaseDirs::new().ok_or("无法找到应用数据目录")?;
    let dir = base.data_local_dir().join("RustShare");
    #[cfg(feature = "preview")]
    let dir = std::env::var_os("RUSTSHARE_PREVIEW")
        .map(std::path::PathBuf::from)
        .unwrap_or(dir);
    let store = state::Store::load(dir)?;
    #[cfg(windows)]
    let launch = startup::Mode::launch_mode();
    #[cfg(windows)]
    if launch != startup::Mode::Off {
        startup::wait_for_network(&store.config.read().unwrap());
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let language = store.config.read().unwrap().language;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(language.window_title())
            .with_inner_size([1000., 680.])
            .with_min_inner_size([840., 580.])
            .with_drag_and_drop(true)
            .with_icon(eframe::egui::IconData {
                rgba: MARK.to_vec(),
                width: 64,
                height: 64,
            }),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "RustShare",
        options,
        Box::new(move |cc| {
            #[cfg(target_os = "macos")]
            let (launch, window) = (startup::Mode::launch_mode(), None);
            #[cfg(windows)]
            let window = cc.window_handle().ok().and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(w) => Some(w.hwnd),
                _ => None,
            });
            Ok(Box::new(gui::Desktop::new(
                &cc.egui_ctx,
                store,
                runtime,
                window,
                launch,
            )))
        }),
    )
    .map_err(|e| e.to_string())
}
#[cfg(not(target_os = "linux"))]
fn main() {
    if let Err(e) = launch() {
        rfd::MessageDialog::new()
            .set_title("RustShare")
            .set_description(e)
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    match linux::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("RustShare: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
