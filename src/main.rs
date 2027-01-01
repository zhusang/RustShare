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

#[cfg(windows)]
fn run_desktop(
    name: &str,
    options: eframe::NativeOptions,
    create: eframe::AppCreator<'_>,
) -> eframe::Result {
    use eframe::EframePumpStatus;
    use winit::event_loop::{ControlFlow, EventLoop};

    let mut events = EventLoop::with_user_event().build()?;
    // The external event loop only reports an exit code, including when
    // graphics setup fails before eframe ever calls the app creator.
    let initialized = std::cell::Cell::new(false);
    let create: eframe::AppCreator<'_> = Box::new(|cc| {
        let app = create(cc)?;
        initialized.set(true);
        Ok(app)
    });
    let mut app = eframe::create_native(name, options, create, &events);
    loop {
        match app.pump_eframe_app(&mut events, None) {
            // eframe switches to Poll after requesting a redraw. Windows delivers
            // WM_PAINT to visible windows, but may never send it to a hidden one.
            // Wait for the message instead of spinning until that frame arrives.
            EframePumpStatus::Continue(ControlFlow::Poll) => {
                events.set_control_flow(ControlFlow::Wait)
            }
            EframePumpStatus::Continue(_) => {}
            EframePumpStatus::Exit(0) if !initialized.get() => {
                return Err(eframe::Error::AppCreation(
                    "无法初始化桌面窗口，请检查 OpenGL 支持。".into(),
                ));
            }
            EframePumpStatus::Exit(0) => return Ok(()),
            EframePumpStatus::Exit(code) => {
                return Err(winit::error::EventLoopError::ExitFailure(code).into());
            }
        }
    }
}

#[cfg(target_os = "macos")]
use eframe::run_native as run_desktop;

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
    run_desktop(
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
