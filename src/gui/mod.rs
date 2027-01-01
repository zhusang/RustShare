mod dashboard;
mod dialogs;
mod permissions;
mod style;

use crate::{
    files,
    language::Language,
    server::Server,
    sharing::{Form, UserRow, http_url},
    startup,
    state::{self, CloseAction, Config, Mode, Share, Shared},
};
use eframe::egui::*;
use egui_phosphor::regular as ic;
use std::{
    net::{Ipv4Addr, SocketAddr},
    num::NonZeroIsize,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[cfg(windows)]
use crate::firewall;
#[cfg(windows)]
use std::sync::{Mutex, atomic::AtomicU8};
#[cfg(windows)]
use tray_icon::TrayIconEvent;

#[cfg(windows)]
const FW_UNKNOWN: u8 = 0;
#[cfg(windows)]
const FW_CHECKING: u8 = 1;
#[cfg(windows)]
const FW_ALLOWED: u8 = 2;
#[cfg(windows)]
const FW_MISSING: u8 = 3;
#[cfg(windows)]
const FW_BUSY: u8 = 4;
use style::*;
use tray_icon::{
    TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem},
};

enum Dialog {
    Edit(Form),
    Link(Option<String>, Box<qrcodegen::QrCode>),
    Network {
        ip: Ipv4Addr,
        port: String,
        options: Vec<Ipv4Addr>,
        close_action: CloseAction,
        startup: Result<startup::Setting, String>,
    },
    Remove(String),
    Close(bool),
    #[cfg(windows)]
    Firewall,
}
pub struct Desktop {
    db: Shared,
    rt: tokio::runtime::Runtime,
    server: Option<Server>,
    expiry: Option<(u64, tokio::task::JoinHandle<()>)>,
    tray: Option<Tray>,
    tray_enabled: bool,
    start_in_tray: bool,
    #[cfg(target_os = "macos")]
    login_deadline: Option<Instant>,
    quitting: Arc<AtomicBool>,
    #[cfg(windows)]
    fw_state: Arc<AtomicU8>,
    #[cfg(windows)]
    fw_prompted: bool,
    #[cfg(windows)]
    fw_notice: Arc<Mutex<Option<String>>>,
    notice: Option<(String, Instant)>,
    error: String,
    dialog: Option<Dialog>,
    logo: TextureHandle,
    history: bool,
    filter: u8,
}

struct Tray {
    #[cfg(windows)]
    window: NonZeroIsize,
    icon: TrayIcon,
    show: MenuItem,
    quit: MenuItem,
}

impl Tray {
    fn translate(&self, lang: Language) {
        self.show.set_text(lang.tr("打开 RustShare"));
        self.quit.set_text(lang.tr("停止服务并退出"));
        #[cfg(windows)]
        let tip = format!("RustShare {} · {}", crate::APP_VERSION, lang.tr("双击打开"));
        #[cfg(target_os = "macos")]
        let tip = format!("RustShare {}", crate::APP_VERSION);
        let _ = self.icon.set_tooltip(Some(tip));
    }
}

fn tray(ctx: &Context, quitting: Arc<AtomicBool>, window: Option<NonZeroIsize>) -> Option<Tray> {
    #[cfg(windows)]
    let window = window?;
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        if cfg!(test) || objc2::MainThreadMarker::new().is_none() {
            return None;
        }
    }
    #[cfg(windows)]
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PostMessageW, SW_RESTORE, ShowWindowAsync, WM_CLOSE, WM_PAINT,
    };
    let menu = Menu::new();
    let show = MenuItem::with_id("show", "打开 RustShare", true, None);
    let quit = MenuItem::with_id("exit", "停止服务并退出", true, None);
    menu.append_items(&[&show, &quit]).ok()?;
    let icon = tray_icon::Icon::from_rgba(crate::MARK.to_vec(), 64, 64).ok()?;
    let tray = TrayIconBuilder::new()
        .with_icon(icon)
        .with_menu_on_left_click(cfg!(target_os = "macos"))
        .with_menu(Box::new(menu))
        .build()
        .ok()?;
    let context = ctx.clone();
    let restore = move || {
        // A hidden window may receive no redraws, so wake it before asking
        // egui to update the viewport. The tray belongs to this root window.
        // SAFETY: the HWND comes from eframe, and is used only by its tray events.
        #[cfg(target_os = "macos")]
        if let Some(main) = objc2::MainThreadMarker::new() {
            let app = objc2_app_kit::NSApplication::sharedApplication(main);
            app.unhide(None);
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
        }
        #[cfg(windows)]
        unsafe {
            ShowWindowAsync(window.get() as _, SW_RESTORE);
        }
        context.send_viewport_cmd(ViewportCommand::Visible(true));
        context.send_viewport_cmd(ViewportCommand::Minimized(false));
        context.send_viewport_cmd(ViewportCommand::Focus);
        context.request_repaint();
    };
    let ctx = ctx.clone();
    let res = restore.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id.0 == "exit" {
            quitting.store(true, Ordering::SeqCst);
            // eframe processes the close request on the next frame. Trigger
            // that frame even while the native window is hidden.
            // SAFETY: both messages target our root HWND and take no pointers.
            #[cfg(target_os = "macos")]
            {
                res();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            #[cfg(windows)]
            unsafe {
                if PostMessageW(window.get() as _, WM_CLOSE, 0, 0) == 0 {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                PostMessageW(window.get() as _, WM_PAINT, 0, 0);
            }
        }
        if event.id.0 == "show" {
            res()
        }
    }));
    #[cfg(windows)]
    TrayIconEvent::set_event_handler(Some(move |e| {
        if matches!(e, TrayIconEvent::DoubleClick { .. }) {
            restore()
        }
    }));
    Some(Tray {
        #[cfg(windows)]
        window,
        icon: tray,
        show,
        quit,
    })
}

impl Desktop {
    pub fn new(
        ctx: &Context,
        db: Shared,
        rt: tokio::runtime::Runtime,
        window: Option<NonZeroIsize>,
        launch: startup::Mode,
    ) -> Self {
        style::init(ctx);
        let repaint = ctx.clone();
        // egui coalesces requests so a burst of transfers only needs one refresh.
        db.on_activity.get_or_init(|| {
            Box::new(move || repaint.request_repaint_after(Duration::from_millis(250)))
        });
        let logo = ctx.load_texture(
            "logo",
            ColorImage::from_rgba_unmultiplied([64, 64], crate::MARK),
            TextureOptions::LINEAR,
        );
        let quitting = Arc::new(AtomicBool::new(false));
        let tray = tray(ctx, quitting.clone(), window);
        if let Some(tray) = &tray {
            tray.translate(db.config.read().unwrap().language);
        }
        let tray_enabled = tray.is_some();
        let mut app = Self {
            db,
            rt,
            server: None,
            expiry: None,
            tray,
            tray_enabled,
            start_in_tray: launch == startup::Mode::Tray,
            #[cfg(target_os = "macos")]
            login_deadline: None,
            quitting,
            #[cfg(windows)]
            fw_state: Arc::new(AtomicU8::new(if cfg!(test) {
                FW_ALLOWED
            } else {
                FW_UNKNOWN
            })),
            #[cfg(windows)]
            fw_prompted: false,
            #[cfg(windows)]
            fw_notice: Arc::new(Mutex::new(None)),
            logo,
            history: false,
            filter: 0,
            notice: None,
            dialog: None,
            error: String::new(),
        };
        let cfg = app.config();
        if cfg.running && cfg.shares.iter().any(Share::active) {
            #[cfg(target_os = "macos")]
            if launch != startup::Mode::Off && !state::addresses().contains(&cfg.ip) {
                // Wait for Wi-Fi without blocking the AppKit event loop.
                app.login_deadline = Some(Instant::now() + Duration::from_secs(45));
                return app;
            }
            app.restore_service(&cfg);
        }
        #[cfg(feature = "preview")]
        app.preview();
        app
    }
    fn restore_service(&mut self, cfg: &Config) {
        if let Err(e) = self.activate(cfg) {
            self.network();
            self.error = e;
        }
    }
    fn config(&self) -> Arc<Config> {
        self.db.config.read().unwrap().clone()
    }
    fn set_language(&mut self, ctx: &Context, language: Language) {
        let mut next = (*self.config()).clone();
        if next.language == language {
            return;
        }
        next.language = language;
        if let Err(e) = self.db.save(next) {
            self.notify(e);
            return;
        }
        if let Some(tray) = &self.tray {
            tray.translate(language);
        }
        ctx.send_viewport_cmd(ViewportCommand::Title(language.window_title()));
        ctx.request_repaint();
    }
    fn notify(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), Instant::now() + Duration::from_secs(4)));
    }
    fn network(&mut self) {
        let cfg = self.config();
        self.error.clear();
        self.dialog = Some(Dialog::Network {
            ip: cfg.ip,
            port: cfg.port.to_string(),
            options: state::addresses(),
            close_action: cfg.close_action,
            startup: startup::Setting::load(),
        });
    }
    fn hide_to_tray(&self, ctx: &Context) {
        #[cfg(all(target_os = "macos", not(test)))]
        {
            let _ = ctx;
            if let Some(main) = objc2::MainThreadMarker::new() {
                objc2_app_kit::NSApplication::sharedApplication(main).hide(None);
            }
        }
        #[cfg(any(windows, test))]
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }
    fn exit(&self, ctx: &Context) {
        self.quitting.store(true, Ordering::SeqCst);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    fn set_close_action(&mut self, cfg: &Config, action: CloseAction) {
        let mut next = cfg.clone();
        next.close_action = action;
        if let Err(e) = self.db.save(next) {
            self.notify(cfg.language.with("保存设置失败：{}", e));
        }
    }
    #[cfg(windows)]
    fn check_firewall(&self, ctx: &Context) {
        if self
            .fw_state
            .compare_exchange(FW_UNKNOWN, FW_CHECKING, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let state = self.fw_state.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let next = if firewall::allowed() {
                FW_ALLOWED
            } else {
                FW_MISSING
            };
            state.store(next, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }
    #[cfg(windows)]
    fn request_firewall(&self, ctx: &Context) {
        let prev = self.fw_state.swap(FW_BUSY, Ordering::SeqCst);
        if prev == FW_BUSY {
            return;
        }
        let state = self.fw_state.clone();
        let notice = self.fw_notice.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let (next, msg) = match firewall::allow() {
                Ok(()) => (FW_ALLOWED, "已加入 Windows 防火墙白名单".into()),
                Err(e) => (
                    if firewall::allowed() {
                        FW_ALLOWED
                    } else {
                        FW_MISSING
                    },
                    e,
                ),
            };
            state.store(next, Ordering::SeqCst);
            *notice.lock().unwrap() = Some(msg);
            ctx.request_repaint();
        });
    }
    fn handle_close(&mut self, ctx: &Context, cfg: &Config) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.quitting.load(Ordering::SeqCst) || !self.tray_enabled {
            return;
        }
        match cfg.close_action {
            CloseAction::Exit => {}
            CloseAction::Tray => {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.hide_to_tray(ctx);
            }
            CloseAction::Ask => {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                if !matches!(self.dialog, Some(Dialog::Close(_))) {
                    self.error.clear();
                    self.dialog = Some(Dialog::Close(false));
                }
            }
        }
    }
    fn activate(&mut self, cfg: &Config) -> Result<(), String> {
        let addr = SocketAddr::from((cfg.ip, cfg.port));
        if self
            .server
            .as_ref()
            .is_some_and(|s| s.addr == addr && s.alive())
        {
            return Ok(());
        }
        if !state::addresses().contains(&cfg.ip) {
            return Err("原来的网卡地址不可用，请选择当前网络。".into());
        }
        let next = Server::start(&self.rt, self.db.clone(), addr)?;
        self.stop_service();
        self.server = Some(next);
        Ok(())
    }
    fn stop_service(&mut self) {
        if let Some(server) = self.server.take() {
            self.rt.block_on(server.stop());
        }
    }
    fn apply(&mut self, cfg: Config) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        {
            self.login_deadline = None;
            self.start_in_tray = false;
        }
        let online = cfg.running && cfg.shares.iter().any(Share::active);
        if online {
            self.activate(&cfg)?
        }
        let lang = cfg.language;
        if let Err(e) = self.db.save(cfg) {
            self.stop_service();
            return Err(lang.with("无法保存配置，已停止服务。{}", e));
        }
        if !online {
            self.stop_service();
        }
        Ok(())
    }
    fn change(&mut self, cfg: Config) {
        if let Err(e) = self.apply(cfg) {
            self.network();
            self.error = e
        }
    }
    fn create(&mut self, paths: Vec<PathBuf>, mode: Mode) {
        if paths.is_empty() {
            return;
        }
        self.error.clear();
        self.dialog = Some(Dialog::Edit(Form::new(paths, mode, self.config().language)));
    }
    fn edit(&mut self, s: &Share) {
        self.error.clear();
        self.dialog = Some(Dialog::Edit(Form::edit(s)));
    }
    fn submit(&mut self, f: &Form) -> Result<(), String> {
        let mut cfg = (*self.config()).clone();
        let id = f.apply(&mut cfg, &self.db.dir, true)?;
        self.apply(cfg)?;
        self.history = false;
        self.filter = 0;
        self.link(Some(&id));
        Ok(())
    }
    fn url(&self, id: Option<&str>) -> String {
        let Some(server) = &self.server else {
            return String::new();
        };
        let path = if let Some(id) = id {
            let cfg = self.db.config.read().unwrap();
            let Some(s) = cfg.shares.iter().find(|s| s.id == id) else {
                return String::new();
            };
            s.link_path()
        } else {
            "/".into()
        };
        http_url(server.addr, &path)
    }
    fn link(&mut self, id: Option<&str>) {
        if self.server.is_none() {
            self.notify("请先启动服务");
            return;
        }
        let url = self.url(id);
        let wire =
            percent_encoding::utf8_percent_encode(&url, percent_encoding::CONTROLS).to_string();
        if let Ok(code) = qrcodegen::QrCode::encode_text(&wire, qrcodegen::QrCodeEcc::Medium) {
            self.error.clear();
            self.dialog = Some(Dialog::Link(id.map(str::to_owned), Box::new(code)));
        } else {
            self.notify("地址过长，无法生成二维码，请缩短链接");
        }
    }
    fn copy(&mut self, ctx: &Context, id: Option<&str>) {
        ctx.copy_text(self.url(id));
        self.notify("链接已复制");
    }
    fn open_folder(&mut self, s: &Share) {
        let root = if s.folder {
            s.root()
        } else {
            s.root().parent().unwrap_or(s.root())
        };
        if !root.is_dir() || open::that_detached(root).is_err() {
            self.notify("无法打开本地文件夹，请检查路径")
        }
    }
}
impl eframe::App for Desktop {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.render(ctx)
    }
}
impl Desktop {
    fn schedule_expiry(&mut self, ctx: &Context, cfg: &Config) {
        let now = state::now();
        let next = cfg
            .shares
            .iter()
            .map(|s| s.expires)
            .filter(|&t| t > now)
            .min();
        if next == self.expiry.as_ref().map(|(t, _)| *t) {
            return;
        }
        if let Some((_, timer)) = self.expiry.take() {
            timer.abort();
        }
        let Some(deadline) = next else { return };
        let ctx = ctx.clone();
        #[cfg(windows)]
        let window = self.tray.as_ref().map(|tray| tray.window);
        let timer = self.rt.spawn(async move {
            // Expiry is wall-clock based. Recheck it after sleep or clock changes
            // without waking the UI until a share actually expires.
            loop {
                let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
                let remaining = Duration::from_secs(deadline).saturating_sub(now);
                if remaining.is_zero() {
                    break;
                }
                tokio::time::sleep(remaining.min(Duration::from_secs(60))).await;
            }
            #[cfg(windows)]
            if let Some(window) = window {
                use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_PAINT};
                // A normal redraw can be suppressed in the tray. Deliver one frame
                // so the last expired share releases its listener there too.
                // SAFETY: this is our root HWND and WM_PAINT takes no pointers.
                if unsafe { PostMessageW(window.get() as _, WM_PAINT, 0, 0) } != 0 {
                    return;
                }
            }
            ctx.request_repaint();
        });
        self.expiry = Some((deadline, timer));
    }

    fn render(&mut self, ctx: &Context) {
        #[cfg(feature = "preview")]
        if let Ok(path) = std::env::var("RUSTSHARE_CAPTURE") {
            let n = ctx.cumulative_frame_nr();
            if n >= 6 {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
            }
            let image = ctx.input(|i| {
                i.events.iter().find_map(|e| {
                    if let Event::Screenshot { image, .. } = e {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(image) = image {
                let bytes: Vec<_> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                image::save_buffer(
                    &path,
                    &bytes,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                self.exit(ctx);
            }
            ctx.request_repaint();
        }
        let cfg = self.config();
        self.schedule_expiry(ctx, &cfg);
        #[cfg(target_os = "macos")]
        if let Some(deadline) = self.login_deadline {
            if Instant::now() >= deadline || state::addresses().contains(&cfg.ip) {
                self.login_deadline = None;
                if cfg.running && cfg.shares.iter().any(Share::active) {
                    self.restore_service(&cfg);
                }
            } else {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }
        #[cfg(windows)]
        let ready = true;
        #[cfg(target_os = "macos")]
        let ready = self.login_deadline.is_none() && (cfg!(test) || ctx.cumulative_frame_nr() > 0);
        if ready
            && std::mem::take(&mut self.start_in_tray)
            && self.tray_enabled
            && self.dialog.is_none()
        {
            self.hide_to_tray(ctx);
        }
        self.handle_close(ctx, &cfg);
        #[cfg(windows)]
        {
            let fw_msg = self.fw_notice.lock().unwrap().take();
            if let Some(msg) = fw_msg {
                self.notify(msg);
            }
            if !cfg!(test) && self.server.is_some() && !cfg.ip.is_loopback() {
                match self.fw_state.load(Ordering::SeqCst) {
                    FW_UNKNOWN => self.check_firewall(ctx),
                    FW_MISSING if !self.fw_prompted && self.dialog.is_none() => {
                        self.fw_prompted = true;
                        self.error.clear();
                        self.dialog = Some(Dialog::Firewall);
                    }
                    _ => {}
                }
            }
        }
        if self.server.is_some() && !cfg.shares.iter().any(Share::active) {
            self.stop_service();
        }
        if self.server.as_ref().is_some_and(|s| !s.alive()) {
            self.server = None;
            self.notify("服务已停止，请检查网络后重试");
        }
        let paths = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if self.dialog.is_none() && !paths.is_empty() {
            self.create(paths, Mode::Read)
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| self.dashboard(ui, &cfg));
        if let Some(dialog) = self.dialog.take() {
            self.dialogs(ctx, &cfg, dialog)
        }
        let now = Instant::now();
        if let Some((msg, end)) = &self.notice
            && *end > now
        {
            ctx.request_repaint_after((*end - now).max(Duration::from_millis(50)));
            let r = ctx.content_rect();
            let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("toast")));
            let galley = p.layout(
                cfg.language.tr(msg).into(),
                FontId::proportional(14.),
                W,
                r.width() - 100.,
            );
            let block = Rect::from_center_size(
                pos2(r.center().x, r.max.y - 54.),
                galley.size() + vec2(42., 23.),
            );
            p.rect_filled(block, 12, INK);
            p.galley(block.min + vec2(21., 11.), galley, W);
        } else {
            self.notice = None;
        }
        if self.dialog.is_none() && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let r = ctx.content_rect().shrink(14.);
            let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("drop")));
            p.rect_filled(r, 20, Color32::from_rgba_unmultiplied(227, 248, 241, 246));
            p.rect_stroke(r, 20, Stroke::new(2_f32, TEAL), StrokeKind::Inside);
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                cfg.language.tr("松开鼠标，创建分享"),
                FontId::proportional(24.),
                TEAL,
            );
        }
    }
}

#[cfg(feature = "preview")]
impl Desktop {
    fn preview(&mut self) {
        let Ok(page) = std::env::var("RUSTSHARE_PAGE") else {
            return;
        };
        if page == "network" {
            self.network();
            return;
        }
        let root = self.db.dir.parent().unwrap().join("sample");
        let _ = std::fs::create_dir_all(&root);
        if page == "new" {
            self.create(vec![root], Mode::Inbox);
            return;
        }
        if page == "file" {
            self.create(vec![PathBuf::from(r"D:\工作资料\项目周报.pdf")], Mode::Read);
            if let Some(Dialog::Edit(f)) = &mut self.dialog {
                f.file_alias = "weekly".into();
            }
            return;
        }
        if page == "permissions" {
            let dir = root.join("项目资料");
            let _ = std::fs::create_dir_all(&dir);
            self.create(vec![dir], Mode::Read);
            if let Some(Dialog::Edit(f)) = &mut self.dialog {
                for (name, writable) in [("小林", true), ("Ming", false)] {
                    f.users.push(UserRow {
                        name: name.into(),
                        writable,
                        saved: Some(state::Password::dummy()),
                        ..Default::default()
                    })
                }
            }
            return;
        }
        if page != "list" && page != "qr" && page != "homepage" {
            return;
        }
        let mut cfg = (*self.config()).clone();
        cfg.ip = Ipv4Addr::LOCALHOST;
        for (name, mode, life) in [
            ("项目资料", Mode::Exchange, 0),
            ("周报收集", Mode::Inbox, 86400),
            ("课程资料", Mode::Read, 3600),
        ] {
            let dir = root.join(name);
            let _ = std::fs::create_dir_all(&dir);
            cfg.shares.push(Share {
                id: state::token(),
                name: name.into(),
                alias: (mode != Mode::Inbox).then(|| name.into()),
                listed: mode != Mode::Inbox,
                paths: vec![dunce::canonicalize(dir).unwrap()],
                mode,
                expires: if life == 0 { 0 } else { state::now() + life },
                max_mb: 64,
                folder: true,
                password: None,
                accounts: vec![],
                enabled: true,
            });
        }
        self.server = Some(
            Server::start(&self.rt, self.db.clone(), (Ipv4Addr::LOCALHOST, 0).into()).unwrap(),
        );
        cfg.port = self.server.as_ref().unwrap().addr.port();
        let id = cfg.shares[0].id.clone();
        *self.db.config.write().unwrap() = Arc::new(cfg);
        if page == "qr" {
            self.link(Some(&id))
        } else if page == "homepage" {
            self.link(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn render(app: &mut Desktop, ctx: &Context, events: Vec<Event>, paths: Vec<PathBuf>) {
        let mut input = RawInput {
            screen_rect: Some(area(0., 0., 1000., 680.)),
            events,
            ..Default::default()
        };
        for path in paths {
            input.dropped_files.push(DroppedFile {
                path: Some(path),
                ..Default::default()
            });
        }
        let _ = ctx.run(input, |c| app.render(c));
    }
    fn click(app: &mut Desktop, ctx: &Context, x: f32, y: f32) {
        let pos = pos2(x, y);
        for _ in 0..3 {
            render(app, ctx, vec![Event::PointerMoved(pos)], vec![]);
        }
        for pressed in [true, false] {
            render(
                app,
                ctx,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
                vec![],
            );
        }
        render(app, ctx, vec![], vec![]);
    }
    #[test]
    fn links_hide_default_http_port() {
        let addr = SocketAddr::from(([192, 168, 0, 100], 80));
        assert_eq!(http_url(addr, "/"), "http://192.168.0.100/");
        assert_eq!(http_url(addr, "/课程资料"), "http://192.168.0.100/课程资料");
    }

    #[test]
    fn idle_dashboard_sleeps_until_activity_or_a_deadline() {
        let tmp = tempfile::tempdir().unwrap();
        let store = state::Store::load(tmp.path().join("prefs")).unwrap();
        let dir = tmp.path().join("public");
        std::fs::create_dir(&dir).unwrap();
        let mut cfg = Config {
            ip: Ipv4Addr::LOCALHOST,
            port: 0,
            ..Default::default()
        };
        Form::new(vec![dir], Mode::Read, cfg.language)
            .apply(&mut cfg, &store.dir, true)
            .unwrap();
        store.save(cfg.clone()).unwrap();
        let ctx = Context::default();
        let mut app = Desktop::new(
            &ctx,
            store.clone(),
            tokio::runtime::Runtime::new().unwrap(),
            None,
            startup::Mode::Off,
        );
        let settle = |app: &mut Desktop| {
            for _ in 0..6 {
                render(app, &ctx, vec![], vec![]);
            }
            assert!(!ctx.has_requested_repaint());
        };
        assert!(app.server.is_some());
        settle(&mut app);
        assert!(app.expiry.is_none());
        store.record(
            &cfg.shares[0],
            "下载",
            "test",
            Ipv4Addr::LOCALHOST.into(),
            None,
        );
        assert!(ctx.has_requested_repaint());
        app.history = true;
        settle(&mut app);

        app.notify("链接已复制");
        render(&mut app, &ctx, vec![], vec![]);
        assert!(ctx.has_requested_repaint());
        app.notice.as_mut().unwrap().1 = Instant::now();
        settle(&mut app);
        assert!(app.notice.is_none());

        let deadline = state::now() + 600;
        cfg.shares[0].expires = deadline;
        store.save(cfg.clone()).unwrap();
        settle(&mut app);
        assert_eq!(app.expiry.as_ref().unwrap().0, deadline);
        cfg.shares[0].expires = state::now() - 1;
        store.save(cfg).unwrap();
        settle(&mut app);
        assert!(app.expiry.is_none() && app.server.is_none());
    }

    #[test]
    fn language_menu_updates_and_persists_without_changing_shares() {
        let tmp = tempfile::tempdir().unwrap();
        let prefs = tmp.path().join("prefs");
        let store = state::Store::load(prefs.clone()).unwrap();
        let ctx = Context::default();
        let mut app = Desktop::new(
            &ctx,
            store,
            tokio::runtime::Runtime::new().unwrap(),
            None,
            startup::Mode::Off,
        );
        let find = |app: &mut Desktop, caption: &str| {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(area(0., 0., 1000., 680.)),
                    ..Default::default()
                },
                |c| app.render(c),
            );
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == caption => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {caption}"))
        };
        find(&mut app, "分享文件");
        for (lang, label) in [
            (Language::En, "Share files"),
            (Language::Ja, "ファイルを共有"),
            (Language::Ko, "파일 공유"),
        ] {
            click(&mut app, &ctx, 580., 36.);
            let choice = find(&mut app, lang.name());
            click(&mut app, &ctx, choice.x, choice.y);
            assert_eq!(app.config().language, lang);
            find(&mut app, label);
            assert!(app.server.is_none());
            assert!(app.config().shares.is_empty());
        }
        drop(app);
        let saved = state::Store::load(prefs).unwrap();
        assert_eq!(saved.config.read().unwrap().language, Language::Ko);
    }
    #[test]
    fn close_action_behavior() {
        let legacy: Config =
            serde_json::from_str(r#"{"ip":"127.0.0.1","port":8787,"running":false,"shares":[]}"#)
                .unwrap();
        assert_eq!(legacy.language, Language::Zh);
        assert_eq!(legacy.close_action, CloseAction::Ask);

        let tmp = tempfile::tempdir().unwrap();
        let store = state::Store::load(tmp.path().join("prefs")).unwrap();
        let ctx = Context::default();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut app = Desktop::new(&ctx, store.clone(), rt, None, startup::Mode::Off);
        app.tray_enabled = true;

        let request_close = |app: &mut Desktop, ctx: &Context| -> Vec<ViewportCommand> {
            let mut input = RawInput {
                screen_rect: Some(area(0., 0., 1000., 680.)),
                ..Default::default()
            };
            input
                .viewports
                .entry(ViewportId::ROOT)
                .or_default()
                .events
                .push(ViewportEvent::Close);
            let out = ctx.run(input, |c| app.render(c));
            out.viewport_output
                .get(&ViewportId::ROOT)
                .map(|v| v.commands.clone())
                .unwrap_or_default()
        };

        // Ask: cancels close and opens Dialog::Close(false)
        let cmds = request_close(&mut app, &ctx);
        assert!(cmds.contains(&ViewportCommand::CancelClose));
        assert!(matches!(app.dialog, Some(Dialog::Close(false))));
        app.dialog = None;

        // Tray: cancels close and hides window
        let mut cfg = (*app.config()).clone();
        cfg.close_action = CloseAction::Tray;
        store.save(cfg.clone()).unwrap();
        let cmds = request_close(&mut app, &ctx);
        assert!(cmds.contains(&ViewportCommand::CancelClose));
        assert!(cmds.contains(&ViewportCommand::Visible(false)));
        assert!(app.dialog.is_none());

        // Forced quit from tray menu bypasses interception even in Tray mode
        app.quitting.store(true, Ordering::SeqCst);
        let cmds = request_close(&mut app, &ctx);
        assert!(!cmds.contains(&ViewportCommand::CancelClose));
        app.quitting.store(false, Ordering::SeqCst);

        // Exit: allows close directly
        cfg.close_action = CloseAction::Exit;
        store.save(cfg).unwrap();
        let cmds = request_close(&mut app, &ctx);
        assert!(!cmds.contains(&ViewportCommand::CancelClose));
        assert!(app.dialog.is_none());
    }
    #[test]
    fn startup_options_and_tray_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        let store = state::Store::load(tmp.path().join("prefs")).unwrap();
        let ctx = Context::default();
        let mut app = Desktop::new(
            &ctx,
            store,
            tokio::runtime::Runtime::new().unwrap(),
            None,
            startup::Mode::Tray,
        );
        let frame = |app: &mut Desktop| {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(area(0., 0., 1000., 680.)),
                    ..Default::default()
                },
                |c| app.render(c),
            );
            out.viewport_output[&ViewportId::ROOT].commands.clone()
        };
        let hide = ViewportCommand::Visible(false);
        app.start_in_tray = true;
        assert!(!frame(&mut app).contains(&hide)); // no tray available
        app.tray_enabled = true;
        app.start_in_tray = true;
        assert!(frame(&mut app).contains(&hide));
        assert!(!frame(&mut app).contains(&hide)); // restored windows must stay open

        let selected = |app: &Desktop| match &app.dialog {
            Some(Dialog::Network { startup: Ok(s), .. }) => s.mode,
            _ => panic!("startup field missing"),
        };
        click(&mut app, &ctx, 952., 36.);
        assert_eq!(selected(&app), startup::Mode::Off);
        app.start_in_tray = true;
        assert!(!frame(&mut app).contains(&hide)); // do not hide a startup error dialog
        click(&mut app, &ctx, 668., 274.);
        click(&mut app, &ctx, 597., 397.);
        assert_eq!(selected(&app), startup::Mode::Tray);
        click(&mut app, &ctx, 540., 567.);
        assert!(app.dialog.is_none());
        click(&mut app, &ctx, 952., 36.);
        assert_eq!(selected(&app), startup::Mode::Off);
    }

    #[test]
    fn network_dialog_port_guidance_and_validation() {
        fn collect_texts(shape: &Shape, out: &mut Vec<(String, Pos2)>) {
            match shape {
                Shape::Text(t) => out.push((
                    t.galley.text().to_owned(),
                    t.visual_bounding_rect().center(),
                )),
                Shape::Vec(items) => {
                    for s in items {
                        collect_texts(s, out);
                    }
                }
                _ => {}
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let store = state::Store::load(tmp.path().join("prefs")).unwrap();
        let ctx = Context::default();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut app = Desktop::new(&ctx, store, rt, None, startup::Mode::Off);
        app.dialog = Some(Dialog::Network {
            ip: Ipv4Addr::LOCALHOST,
            port: "0".into(),
            options: vec![Ipv4Addr::LOCALHOST],
            close_action: CloseAction::Ask,
            startup: Err("test".into()),
        });
        render(&mut app, &ctx, vec![], vec![]);
        let out = ctx.run(
            RawInput {
                screen_rect: Some(area(0., 0., 1000., 680.)),
                ..Default::default()
            },
            |c| app.render(c),
        );
        let mut texts = Vec::new();
        for clipped in &out.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        #[cfg(target_os = "macos")]
        assert!(texts.iter().any(|(t, _)| t.contains("1024")), "{texts:?}");
        #[cfg(windows)]
        assert!(texts.iter().any(|(t, _)| t.contains("80")), "{texts:?}");
        let save_pos = texts
            .iter()
            .find_map(|(t, pos)| (t == "保存设置").then_some(*pos))
            .expect("missing save button");
        click(&mut app, &ctx, save_pos.x, save_pos.y);
        assert!(matches!(app.dialog, Some(Dialog::Network { .. })));
        #[cfg(target_os = "macos")]
        assert!(app.error.contains("1024"), "{}", app.error);
        #[cfg(windows)]
        assert!(app.error.contains("65535"), "{}", app.error);

        app.error.clear();
        app.dialog = Some(Dialog::Network {
            ip: Ipv4Addr::LOCALHOST,
            port: "80".into(),
            options: vec![Ipv4Addr::LOCALHOST],
            close_action: CloseAction::Ask,
            startup: Err("test".into()),
        });
        render(&mut app, &ctx, vec![], vec![]);
        if std::net::TcpListener::bind("127.0.0.1:80")
            .err()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
        {
            click(&mut app, &ctx, save_pos.x, save_pos.y);
            assert!(matches!(app.dialog, Some(Dialog::Network { .. })));
            assert!(app.error.contains("1024"), "{}", app.error);
            assert_eq!(app.config().port, 8787);
        }
    }
    #[test]
    fn file_link_flow() {
        let tmp = tempfile::tempdir().unwrap();
        let store = state::Store::load(tmp.path().join("prefs")).unwrap();
        let files = ["甲.txt", "乙.txt"].map(|name| {
            let file = tmp.path().join(name);
            std::fs::write(&file, name).unwrap();
            file
        });
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        store
            .save(Config {
                ip: Ipv4Addr::LOCALHOST,
                port,
                ..Default::default()
            })
            .unwrap();
        let ctx = Context::default();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut app = Desktop::new(&ctx, store.clone(), rt, None, startup::Mode::Off);
        render(&mut app, &ctx, vec![], vec![]);
        render(&mut app, &ctx, vec![], files.to_vec());
        click(&mut app, &ctx, 320., 317.);
        render(&mut app, &ctx, vec![Event::Text("周报 #1".into())], vec![]);
        click(&mut app, &ctx, 665., 572.);
        assert!(
            matches!(app.dialog, Some(Dialog::Link(..))),
            "{}",
            app.error
        );
        let saved: Config =
            serde_json::from_slice(&std::fs::read(store.dir.join("shares.json")).unwrap()).unwrap();
        let share = &saved.shares[0];
        let link = format!("http://127.0.0.1:{port}/周报%20%231");
        let random = format!("http://127.0.0.1:{port}/s/{}", share.id);
        assert_eq!(app.url(Some(&share.id)), link);
        assert_eq!(share.link_alias(), Some("周报 #1"));
        assert!(!share.on_home());
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        app.rt.block_on(async {
            let list = http
                .get(format!("{link}/list"))
                .send()
                .await
                .unwrap()
                .json::<serde_json::Value>()
                .await
                .unwrap();
            assert_eq!(list["name"], "2 个共享项目");
            assert_eq!(list["entries"].as_array().unwrap().len(), 2);
            let file = http
                .get(format!("{link}/file"))
                .query(&[("path", "乙.txt")])
                .send()
                .await
                .unwrap();
            assert_eq!(file.text().await.unwrap(), "乙.txt");
            assert_eq!(http.get(&random).send().await.unwrap().status(), 200);
        });

        // A collision must leave the existing share untouched.
        app.create(vec![files[0].clone()], Mode::Read);
        let Some(Dialog::Edit(mut single)) = app.dialog.take() else {
            panic!()
        };
        assert!(single.file_alias.is_empty());
        single.file_alias = "周报 #1".into();
        assert!(app.submit(&single).unwrap_err().contains("占用"));
        assert_eq!(app.config().shares.len(), 1);
        single.file_alias.clear();
        app.submit(&single).unwrap();
        let plain = app.config().shares[0].clone();
        assert_eq!(plain.link_path(), format!("/s/{}", plain.id));

        app.edit(&plain);
        click(&mut app, &ctx, 320., 317.);
        render(&mut app, &ctx, vec![Event::Paste("a".repeat(129))], vec![]);
        click(&mut app, &ctx, 665., 572.);
        assert!(app.error.contains("128"), "{}", app.error);
        assert!(app.config().shares[0].link_alias().is_none());

        app.edit(share);
        let Some(Dialog::Edit(mut edit)) = app.dialog.take() else {
            panic!()
        };
        assert_eq!(edit.file_alias, "周报 #1");
        edit.file_alias = "weekly".into();
        app.submit(&edit).unwrap();
        let renamed = format!("http://127.0.0.1:{port}/weekly");
        assert_eq!(app.url(Some(&share.id)), renamed);
        let status =
            |app: &Desktop, url: &str| app.rt.block_on(http.get(url).send()).unwrap().status();
        assert_eq!(status(&app, &link), 410);
        assert_eq!(status(&app, &renamed), 200);
        edit.file_alias.clear();
        app.submit(&edit).unwrap();
        assert_eq!(app.url(Some(&share.id)), random);
        assert_eq!(status(&app, &renamed), 410);
        assert_eq!(status(&app, &random), 200);
    }

    #[test]
    fn pause_releases_listener_before_resume() {
        let tmp = tempfile::tempdir().unwrap();
        let store = state::Store::load(tmp.path().join("prefs")).unwrap();
        // A single-thread runtime cannot process a pending abort in the background.
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut app = Desktop::new(&Context::default(), store, rt, None, startup::Mode::Off);
        let mut cfg = Config {
            ip: Ipv4Addr::LOCALHOST,
            port: 0,
            ..Default::default()
        };
        app.activate(&cfg).unwrap();
        cfg.port = app.server.as_ref().unwrap().addr.port();
        app.apply(cfg.clone()).unwrap();
        assert!(app.server.is_none());
        app.activate(&cfg).unwrap();
    }

    #[test]
    fn desktop_flow() {
        let tmp = tempfile::tempdir().unwrap();
        let store = state::Store::load(tmp.path().join("prefs")).unwrap();
        let dir = tmp.path().join("分享目录");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("样例.txt");
        std::fs::write(&file, "from desktop").unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        store
            .save(Config {
                ip: Ipv4Addr::LOCALHOST,
                port,
                running: false,
                shares: vec![],
                ..Default::default()
            })
            .unwrap();
        let ctx = Context::default();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut app = Desktop::new(&ctx, store.clone(), rt, None, startup::Mode::Off);
        let check_version = |app: &mut Desktop| {
            let input = RawInput {
                screen_rect: Some(area(0., 0., 840., 580.)),
                ..Default::default()
            };
            let frame = ctx.run(input, |c| app.render(c));
            assert!(frame.shapes.iter().any(|s| {
                matches!(&s.shape, Shape::Text(t)
                    if t.galley.text() == crate::APP_VERSION
                        && s.clip_rect.contains_rect(t.visual_bounding_rect()))
            }));
        };
        check_version(&mut app);
        assert!(app.server.is_none());
        render(&mut app, &ctx, vec![], vec![dir.clone()]);
        assert!(matches!(app.dialog, Some(Dialog::Edit(_))));
        click(&mut app, &ctx, 795., 569.);
        assert!(
            matches!(app.dialog, Some(Dialog::Link(..))),
            "{}",
            app.error
        );
        let cfg = app.config();
        let link = app.url(Some(&cfg.shares[0].id));
        assert_eq!(link, format!("http://127.0.0.1:{port}/分享目录"));
        assert!(cfg.shares[0].on_home());
        let get = || async {
            reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap()
                .get(format!("{link}/file"))
                .query(&[("path", "样例.txt")])
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap()
        };
        assert_eq!(app.rt.block_on(get()), "from desktop");
        click(&mut app, &ctx, 690., 120.);
        assert!(app.dialog.is_none());
        check_version(&mut app);
        click(&mut app, &ctx, 318., 37.);
        assert!(matches!(app.dialog, Some(Dialog::Link(None, _))));
        assert_eq!(app.url(None), format!("http://127.0.0.1:{port}/"));
        click(&mut app, &ctx, 690., 120.);
        click(&mut app, &ctx, 899., 367.);
        assert!(!app.config().shares[0].enabled);
        assert!(app.server.is_none());
        click(&mut app, &ctx, 723., 367.);
        assert!(app.config().shares[0].enabled, "{}", app.error);
        assert!(app.server.is_some(), "{}", app.error);
        assert_eq!(app.rt.block_on(get()), "from desktop");
        click(&mut app, &ctx, 863., 367.);
        assert!(matches!(app.dialog, Some(Dialog::Edit(_))));
        click(&mut app, &ctx, 277., 279.);
        click(&mut app, &ctx, 795., 569.);
        assert!(app.error.contains("至少添加一个用户"), "{}", app.error);
        click(&mut app, &ctx, 795., 335.);
        click(&mut app, &ctx, 221., 420.);
        render(&mut app, &ctx, vec![Event::Text("小林".into())], vec![]);
        click(&mut app, &ctx, 395., 420.);
        render(
            &mut app,
            &ctx,
            vec![Event::Text("member123".into())],
            vec![],
        );
        click(&mut app, &ctx, 708., 420.);
        click(&mut app, &ctx, 795., 569.);
        let saved = app.config();
        assert_eq!(saved.shares[0].mode, Mode::Private, "{}", app.error);
        assert!(saved.shares[0].account("小林").unwrap().writable);
        assert!(!saved.shares[0].on_home());
        assert_eq!(app.url(Some(&saved.shares[0].id)), link);
        assert!(matches!(app.dialog, Some(Dialog::Link(..))));
        click(&mut app, &ctx, 690., 120.);
        click(&mut app, &ctx, 863., 367.);
        click(&mut app, &ctx, 292., 569.);
        click(&mut app, &ctx, 795., 569.);
        assert!(app.config().shares[0].on_home());
        click(&mut app, &ctx, 690., 120.);
        click(&mut app, &ctx, 863., 367.);
        click(&mut app, &ctx, 155., 569.);
        click(&mut app, &ctx, 795., 569.);
        let random = app.config().shares[0].clone();
        assert!(!random.on_home());
        assert_eq!(
            app.url(Some(&random.id)),
            format!("http://127.0.0.1:{port}/s/{}", random.id)
        );
        click(&mut app, &ctx, 690., 120.);
        click(&mut app, &ctx, 935., 367.);
        assert!(matches!(app.dialog, Some(Dialog::Remove(_))));
        click(&mut app, &ctx, 640., 405.);
        assert!(app.config().shares.is_empty() && app.server.is_none());
        assert_eq!(std::fs::read_to_string(file).unwrap(), "from desktop");
    }
}
