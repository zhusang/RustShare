#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod files;
mod firewall;
mod gui;
mod server;
mod state;

const MARK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mark.rgba"));

fn launch() -> Result<(), String> {
    let base = directories::BaseDirs::new().ok_or("无法找到应用数据目录")?;
    let dir = base.data_local_dir().join("RustShare");
    #[cfg(feature = "preview")]
    let dir = std::env::var_os("RUSTSHARE_PREVIEW")
        .map(std::path::PathBuf::from)
        .unwrap_or(dir);
    let store = state::Store::load(dir)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("RustShare  ·  局域网文件共享")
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
        Box::new(move |cc| Ok(Box::new(gui::Desktop::new(&cc.egui_ctx, store, runtime)))),
    )
    .map_err(|e| e.to_string())
}
fn main() {
    if let Err(e) = launch() {
        rfd::MessageDialog::new()
            .set_title("RustShare")
            .set_description(e)
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
