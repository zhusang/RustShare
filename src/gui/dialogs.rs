use super::*;

impl Desktop {
    pub(super) fn dialogs(&mut self, ctx: &Context, cfg: &Config, mut dialog: Dialog) {
        let lang = cfg.language;
        let (key, title, w, h) = match &dialog {
            Dialog::Edit(f) if f.directory => (
                "directory",
                if f.id.is_some() {
                    lang.tr("编辑目录权限")
                } else {
                    lang.tr("共享目录与权限")
                },
                756.,
                548.,
            ),
            Dialog::Edit(f) => (
                if f.mode == Mode::Inbox {
                    "inbox"
                } else {
                    "edit"
                },
                if f.id.is_some() {
                    lang.tr("编辑分享")
                } else if f.mode == Mode::Inbox {
                    lang.tr("创建收集任务")
                } else {
                    lang.tr("创建分享")
                },
                500.,
                if f.mode == Mode::Inbox { 514. } else { 554. },
            ),
            Dialog::Remove(_) => ("remove", lang.tr("移除分享"), 440., 218.),
            Dialog::Close(_) => ("close", lang.tr("关闭 RustShare"), 440., 240.),
            #[cfg(windows)]
            Dialog::Firewall => ("firewall", lang.tr("允许通过防火墙"), 450., 234.),
            Dialog::Link(None, _) => ("qr", lang.tr("共享首页"), 460., 510.),
            Dialog::Link(..) => ("qr", lang.tr("扫码访问"), 460., 510.),
            Dialog::Network { .. } => ("net", lang.tr("设置"), 470., 548.),
        };
        let mut close = false;
        let modal = Modal::new(Id::new(key))
            .area(
                Modal::default_area(Id::new(key))
                    .fade_in(false)
                    .default_size(vec2(w, h)),
            )
            .frame(Frame::NONE.fill(W).corner_radius(18))
            .backdrop_color(Color32::from_rgba_unmultiplied(16, 34, 53, 105))
            .show(ctx, |ui| {
                ui.set_min_size(vec2(w, h));
                ui.set_max_size(vec2(w, h));
                let p = ui.min_rect().min;
                heading(ui, p.x + 26., p.y + 34., title, 20., INK);
                if tool(
                    ui,
                    area(p.x + w - 57., p.y + 16., 34., 34.),
                    ic::X,
                    lang.tr("关闭窗口"),
                    GRAY,
                ) {
                    close = true;
                }
                line(ui, p.x, p.y + 66., w);
                let x = p.x + 26.;
                let y = p.y + 68.;
                let width = w - 52.;
                let bottom = p.y + h - 65.;
                let rect = area(x, y, width, bottom - y);
                let mut accept = |ui: &mut Ui, txt: &str, accent: Color32| {
                    if btn(
                        ui,
                        area(x + width - 217., bottom, 87., 40.),
                        "",
                        lang.tr("取消"),
                        W,
                        GRAY,
                    ) {
                        close = true
                    }
                    btn(
                        ui,
                        area(x + width - 120., bottom, 120., 40.),
                        "",
                        txt,
                        accent,
                        W,
                    )
                };
                match &mut dialog {
                    Dialog::Edit(f) => {
                        if f.directory {
                            Self::permissions(ui, cfg, rect, f)
                        } else {
                            self.form(ui, cfg, rect, f)
                        }
                        if accept(
                            ui,
                            if f.id.is_some() {
                                lang.tr("保存并启用")
                            } else {
                                lang.tr("开始分享")
                            },
                            TEAL,
                        ) {
                            match self.submit(f) {
                                Ok(()) => close = true,
                                Err(e) => self.error = e,
                            }
                        }
                    }
                    Dialog::Link(id, code) => {
                        if self.server.is_none() {
                            close = true;
                            return;
                        }
                        let mid = p.x + w / 2.;
                        let (name, info) = if let Some(key) = id.as_deref() {
                            let Some(share) = cfg.shares.iter().find(|s| s.id == key && s.active())
                            else {
                                close = true;
                                return;
                            };
                            let mut info = format!(
                                "{}   /   {}",
                                lang.tr(share.guest_label()),
                                lifetime(share.expires, lang)
                            );
                            if share.password.is_some() {
                                info.push_str(lang.tr("   /   有密码"))
                            }
                            if share.on_home() {
                                info.push_str(lang.tr("   /   首页可见"))
                            }
                            (share.display_name(), info)
                        } else {
                            let count = cfg.shares.iter().filter(|s| s.on_home()).count();
                            let info = if count == 0 {
                                lang.tr("在目录权限设置中勾选「在共享首页显示目录名」").into()
                            } else {
                                lang.tr("分享这个地址，访客可自行选择目录，按各目录权限访问。").into()
                            };
                            (
                                if count == 0 {
                                    lang.tr("首页暂时没有目录")
                                } else {
                                    lang.tr("浏览共享目录")
                                },
                                info,
                            )
                        };
                        fit(ui, pos2(x, y + 28.), width, name, 17., INK, true);
                        fit(ui, pos2(x, y + 53.), width, &info, 13., GRAY, false);
                        let side = code.size();
                        let scale = ui.ctx().pixels_per_point();
                        let pitch = (212. * scale / (side + 8) as f32).floor() / scale;
                        let top = pos2(mid, y + 174.) - vec2(1., 1.) * (side as f32 * pitch / 2.);
                        let qrbox = Rect::from_center_size(pos2(mid, y + 174.), vec2(220., 220.));
                        card(ui, qrbox, 14, W, LINE);
                        let snap = |n: f32| (n * scale).round() / scale;
                        for j in 0..side {
                            for i in 0..side {
                                if code.get_module(i, j) {
                                    let a = snap(top.x + pitch * i as f32);
                                    let b = snap(top.y + pitch * j as f32);
                                    ui.painter().rect_filled(
                                        area(a, b, pitch, pitch),
                                        0,
                                        Color32::BLACK,
                                    );
                                }
                            }
                        }
                        let local = cfg.ip.is_loopback();
                        center(
                            ui,
                            pos2(mid, y + 303.),
                            if local {
                                lang.tr("当前仅本机可访问，请在设置中切换网卡")
                            } else {
                                lang.tr("使用同一局域网内的手机扫码打开")
                            },
                            13.,
                            if local { GOLD } else { GRAY },
                            false,
                        );
                        let url = self.url(id.as_deref());
                        let url_width = ui
                            .painter()
                            .layout_no_wrap(url.clone(), FontId::proportional(13.), INK)
                            .size()
                            .x;
                        fit(
                            ui,
                            pos2(mid - url_width.min(width) / 2., y + 333.),
                            width,
                            &url,
                            13.,
                            INK,
                            false,
                        );
                        ui.interact(
                            area(x, y + 318., width, 30.),
                            ui.id().with("link"),
                            Sense::hover(),
                        )
                        .on_hover_text(&url);
                        if btn(
                            ui,
                            area(x, bottom, 183., 41.),
                            ic::ARROW_SQUARE_OUT,
                            lang.tr("打开网页"),
                            W,
                            INK,
                        ) && open::that_detached(
                            percent_encoding::utf8_percent_encode(&url, percent_encoding::CONTROLS)
                                .to_string(),
                        )
                        .is_err()
                        {
                            self.notify(lang.tr("请复制链接，在浏览器打开"))
                        }
                        if btn(
                            ui,
                            area(x + 194., bottom, width - 194., 41.),
                            ic::COPY_SIMPLE,
                            lang.tr("复制链接"),
                            TEAL,
                            W,
                        ) {
                            self.copy(ctx, id.as_deref())
                        }
                    }
                    Dialog::Network { ip, port, options, close_action, startup } => {
                        text(ui, x, y + 26., lang.tr("监听地址"), 14., INK);
                        text(ui, x + width - 107., y + 26., lang.tr("端口"), 14., INK);
                        let label = |addr: Ipv4Addr| {
                            format!(
                                "{}    {}",
                                addr,
                                if addr.is_loopback() {
                                    lang.tr("仅本机")
                                } else {
                                    lang.tr("局域网")
                                }
                            )
                        };
                        pick(
                            ui,
                            area(x, y + 46., width - 122., 36.),
                            "adapter",
                            &label(*ip),
                            |ui| {
                                for &addr in options.iter() {
                                    ui.selectable_value(ip, addr, label(addr));
                                }
                            },
                        );
                        input(
                            ui,
                            "port",
                            area(x + width - 107., y + 46., 107., 36.),
                            port,
                            "8787",
                            false,
                        );
                        let half = (width - 16.) / 2.;
                        let right = x + half + 16.;
                        text(ui, x, y + 104., lang.tr("关闭窗口时"), 14., INK);
                        pick(
                            ui,
                            area(x, y + 124., half, 36.),
                            "close_action",
                            lang.tr(close_action.label()),
                            |ui| {
                                for action in
                                    [CloseAction::Ask, CloseAction::Tray, CloseAction::Exit]
                                {
                                    ui.selectable_value(close_action, action, lang.tr(action.label()));
                                }
                            },
                        );
                        text(ui, right, y + 104., lang.tr("开机自启"), 14., INK);
                        let launch_box = area(right, y + 124., half, 36.);
                        let (tip, tone) = match startup {
                            Ok(setting) => {
                                use startup::Mode::{Off, Tray, Window};
                                pick(ui, launch_box, "startup", lang.tr(setting.mode.label()), |ui| {
                                    for mode in [Off, Window, Tray] {
                                        ui.selectable_value(&mut setting.mode, mode, lang.tr(mode.label()));
                                    }
                                });
                                #[cfg(target_os = "macos")]
                                if setting.approval_pending {
                                    (lang.tr("请在系统设置的登录项中允许 RustShare。"), GOLD)
                                } else {
                                    (lang.tr("仅当前用户登录后恢复已启用的共享。"), GRAY)
                                }
                                #[cfg(windows)]
                                if setting.moved && setting.mode != Off {
                                    (lang.tr("启动项指向旧位置，保存后将改用当前程序。"), GOLD)
                                } else {
                                    (lang.tr("开机自启仅对当前用户生效，登录 Windows 后恢复已启用的共享。"), GRAY)
                                }
                            }
                            Err(e) => {
                                card(ui, launch_box, 8, BG, LINE);
                                text(ui, right + 10., y + 142., lang.tr("暂不可用"), 14., GRAY);
                                (lang.tr(e), RED)
                            }
                        };
                        fit(ui, pos2(x, y + 178.), width, tip, 12.5, tone, false);
                        ui.interact(area(x,y+164.,width,26.),ui.id().with("startup_note"),Sense::hover()).on_hover_text(tip);
                        #[cfg(windows)]
                        {
                            text(ui, x, y + 218., lang.tr("Windows 防火墙"), 14., INK);
                            let fw = self.fw_state.load(Ordering::SeqCst);
                            if fw == FW_UNKNOWN && !cfg!(test) {
                                self.check_firewall(ctx);
                            }
                            let (fw_text, fw_tone, fw_btn) = match fw {
                                FW_ALLOWED => (lang.tr("已放行，局域网设备可正常访问"), TEAL, lang.tr("重新放行")),
                                FW_MISSING => (lang.tr("未放行，其他设备可能无法访问"), GOLD, lang.tr("申请放行")),
                                FW_BUSY => (lang.tr("正在等待系统管理员授权…"), GRAY, lang.tr("授权中…")),
                                _ => (lang.tr("正在检测防火墙规则…"), GRAY, lang.tr("检测中…")),
                            };
                            let fw_box = area(x, y + 238., width - 118., 36.);
                            card(ui, fw_box, 8, BG, BG);
                            ui.painter()
                                .circle_filled(fw_box.left_center() + vec2(14., 0.), 3.5, fw_tone);
                            fit(
                                ui,
                                pos2(fw_box.min.x + 25., fw_box.center().y),
                                fw_box.width() - 34.,
                                fw_text,
                                13.,
                                fw_tone,
                                false,
                            );
                            let fw_action = area(x + width - 108., y + 238., 108., 36.);
                            if fw == FW_BUSY || fw == FW_CHECKING {
                                card(ui, fw_action, 9, BG, LINE);
                                center(ui, fw_action.center(), fw_btn, 13.5, GRAY, false);
                            } else if btn(
                                ui,
                                fw_action,
                                "",
                                fw_btn,
                                if fw == FW_MISSING { MINT } else { W },
                                if fw == FW_MISSING { TEAL } else { INK },
                            ) {
                                self.request_firewall(ctx);
                            }
                        }
                        #[cfg(target_os = "macos")]
                        {
                            text(ui, x, y + 218., lang.tr("局域网访问"), 14., INK);
                            fit(ui, pos2(x, y + 250.), width, lang.tr("如系统提示，请允许 RustShare 接受传入连接。"), 13., GRAY, false);
                        }
                        let area_info = area(x, y + 288., width, 98.);
                        card(ui, area_info, 9, BG, BG);
                        icon(ui, area_info.min + vec2(20., 23.), ic::INFO, 17., TEAL);
                        text(
                            ui,
                            x + 36.,
                            y + 311.,
                            lang.tr("仅选择可信网络的 IPv4 地址，修改后需重新发链接。"),
                            13.,
                            GRAY,
                        );
                        text(
                            ui,
                            x + 36.,
                            y + 337.,
                            lang.tr("使用 HTTP 明文传输。退出后停止服务，重开恢复。"),
                            13.,
                            GRAY,
                        );
                        #[cfg(windows)]
                        let port_tip = "使用空闲的 80 端口，链接中就可以省略端口号。";
                        #[cfg(target_os = "macos")]
                        let port_tip = "macOS 请使用 1024 到 65535 端口，默认 8787。";
                        text(
                            ui,
                            x + 36.,
                            y + 363.,
                            lang.tr(port_tip),
                            13.,
                            TEAL,
                        );
                        if accept(ui, lang.tr("保存设置"), TEAL) {
                            if let Ok(n) = port.trim().parse::<u16>()
                                && n > 0
                                && options.contains(ip)
                            {
                                let addr = SocketAddr::from((*ip, n));
                                let port_access = if self
                                    .server
                                    .as_ref()
                                    .is_some_and(|s| s.addr == addr && s.alive())
                                {
                                    Ok(())
                                } else {
                                    crate::server::check_privileged_port(lang, addr)
                                };
                                if let Err(e) = port_access {
                                    self.error = e;
                                } else {
                                    let mut next = cfg.clone();
                                    next.ip = *ip;
                                    next.port = n;
                                    next.close_action = *close_action;
                                    let save = || self.apply(next);
                                    let result = match startup {
                                        Ok(setting) => setting.save_with(save),
                                        Err(_) => save(),
                                    };
                                    match result {
                                        Ok(()) => {
                                            close = true;
                                            #[cfg(target_os = "macos")]
                                            let message = if startup::Setting::load().is_ok_and(|s| s.approval_pending) {
                                                "请在系统设置的登录项中允许 RustShare。"
                                            } else { "设置已保存" };
                                            #[cfg(windows)]
                                            let message = "设置已保存";
                                            self.notify(lang.tr(message))
                                        }
                                        Err(e) => self.error = e,
                                    }
                                }
                            } else {
                                #[cfg(windows)]
                                let range_err = "请选有效地址，端口范围为 1 到 65535。";
                                #[cfg(target_os = "macos")]
                                let range_err = "请选有效地址，端口范围为 1024 到 65535。";
                                self.error = lang.tr(range_err).into()
                            }
                        }
                    }
                    Dialog::Close(remember) => {
                        let live = self.server.is_some();
                        fit(
                            ui,
                            pos2(x, y + 24.),
                            width,
                            if live {
                                lang.tr("当前有共享正在运行")
                            } else {
                                lang.tr("要缩小到系统托盘还是直接退出？")
                            },
                            16.,
                            INK,
                            true,
                        );
                        text(
                            ui,
                            x,
                            y + 52.,
                            if live {
                                lang.tr("缩小到托盘可继续后台共享，直接退出将停止服务。")
                            } else {
                                lang.tr("缩小到托盘后，双击右下角托盘图标可随时恢复窗口。")
                            },
                            13.5,
                            GRAY,
                        );
                        let mut kid =
                            ui.new_child(UiBuilder::new().max_rect(area(x, y + 76., width, 28.)));
                        kid.checkbox(remember, lang.tr("记住我的选择（可在设置中更改）"));
                        if btn(
                            ui,
                            area(x + width - 224., bottom, 94., 40.),
                            "",
                            lang.tr("直接退出"),
                            W,
                            GRAY,
                        ) {
                            if *remember {
                                self.set_close_action(cfg, CloseAction::Exit);
                            }
                            close = true;
                            self.exit(ctx);
                        }
                        if btn(
                            ui,
                            area(x + width - 120., bottom, 120., 40.),
                            "",
                            lang.tr("缩小到托盘"),
                            TEAL,
                            W,
                        ) {
                            if *remember {
                                self.set_close_action(cfg, CloseAction::Tray);
                            }
                            close = true;
                            self.hide_to_tray(ctx);
                        }
                    }
                    #[cfg(windows)]
                    Dialog::Firewall => {
                        fit(
                            ui,
                            pos2(x, y + 24.),
                            width,
                            lang.tr("未检测到 RustShare 防火墙放行规则"),
                            16.,
                            INK,
                            true,
                        );
                        text(
                            ui,
                            x,
                            y + 52.,
                            lang.tr("其他局域网设备可能被 Windows 防火墙拦截而无法访问。"),
                            13.5,
                            GRAY,
                        );
                        text(
                            ui,
                            x,
                            y + 76.,
                            lang.tr("点击“允许放行”将申请管理员权限加入白名单。"),
                            13.5,
                            GRAY,
                        );
                        if btn(
                            ui,
                            area(x + width - 217., bottom, 87., 40.),
                            "",
                            lang.tr("暂不"),
                            W,
                            GRAY,
                        ) {
                            close = true;
                        }
                        if btn(
                            ui,
                            area(x + width - 120., bottom, 120., 40.),
                            "",
                            lang.tr("允许放行"),
                            TEAL,
                            W,
                        ) {
                            close = true;
                            self.request_firewall(ctx);
                        }
                    }
                    Dialog::Remove(id) => {
                        if let Some(s) = cfg.shares.iter().find(|s| s.id == *id) {
                            fit(ui, pos2(x, y + 22.), width, &s.name, 16., INK, true);
                            text(
                                ui,
                                x,
                                y + 52.,
                                lang.tr("原链接将失效，电脑上的文件会保留。"),
                                14.,
                                GRAY,
                            );
                            if accept(ui, lang.tr("移除分享"), RED) {
                                let mut next = cfg.clone();
                                next.shares.retain(|s| s.id != *id);
                                self.change(next);
                                close = true;
                            }
                        } else {
                            close = true
                        }
                    }
                }
                if !self.error.is_empty() {
                    fit(
                        ui,
                        pos2(x, bottom - 22.),
                        width,
                        lang.tr(&self.error),
                        13.,
                        RED,
                        false,
                    );
                    ui.interact(
                        area(x, bottom - 35., width, 25.),
                        ui.id().with("err"),
                        Sense::hover(),
                    )
                    .on_hover_text(lang.tr(&self.error));
                }
            });
        if !close && !modal.should_close() && self.dialog.is_none() {
            self.dialog = Some(dialog)
        }
    }

    fn file_link(&mut self, ui: &mut Ui, cfg: &Config, r: Rect, f: &mut Form) {
        let lang = cfg.language;
        let x = r.left();
        let y = r.top();
        text(ui, x, y, lang.tr("自定义链接（可选）"), 14., INK);
        // Validate the full pasted address instead of truncating it to a different link.
        let field = area(x, y + 18., r.width(), 36.);
        let edit = text_field(
            "file_alias",
            field,
            &mut f.file_alias,
            lang.tr("只填网址最后一段，例如 baobiao 或 周报"),
        );
        if ui.place(field, edit).changed() {
            self.error.clear();
        }
        let (hint, tone) = match cfg.file_alias(f.id.as_deref().unwrap_or(""), &f.file_alias) {
            Ok(Some(alias)) => (
                http_url((cfg.ip, cfg.port).into(), &state::alias_path(&alias)),
                TEAL,
            ),
            Ok(None) => (lang.tr("留空使用随机链接").to_owned(), GRAY),
            Err(reason) => {
                self.error = reason.to_owned();
                return;
            }
        };
        let preview = area(x + 140., y - 12., r.width() - 140., 24.);
        fit(
            ui,
            preview.left_center(),
            preview.width(),
            &hint,
            12.5,
            tone,
            false,
        );
        ui.interact(preview, ui.id().with("link_preview"), Sense::hover())
            .on_hover_text(hint);
    }

    fn form(&mut self, ui: &mut Ui, cfg: &Config, r: Rect, f: &mut Form) {
        let lang = cfg.language;
        let x = r.min.x;
        let y = r.min.y;
        let w = r.width();
        let folder = f.paths.len() == 1 && f.paths[0].is_dir();
        let inbox = f.mode == Mode::Inbox;
        let old = cfg.shares.iter().find(|s| f.id.as_ref() == Some(&s.id));
        let has_pw = old.is_some_and(|s| s.password.is_some());
        let src = area(x, y + 13., w, 48.);
        card(ui, src, 9, BG, BG);
        icon(
            ui,
            pos2(x + 23., y + 37.),
            if folder { ic::FOLDER_OPEN } else { ic::FILES },
            21.,
            TEAL,
        );
        let info = if f.paths.len() == 1 {
            f.paths[0].display().to_string()
        } else {
            format!(
                "{} · {}",
                lang.with("已选择 {} 项", f.paths.len()),
                files::label(&f.paths[0])
            )
        };
        fit(ui, pos2(x + 43., y + 37.), w - 60., &info, 13., GRAY, false);
        ui.interact(src, ui.id().with("source"), Sense::hover())
            .on_hover_text(
                f.paths
                    .iter()
                    .take(30)
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        let spacing = if inbox { 78. } else { 72. };
        let title_y = y + if inbox { 84. } else { 78. };
        text(
            ui,
            x,
            title_y,
            if inbox {
                lang.tr("收集任务名称")
            } else {
                lang.tr("分享名称")
            },
            14.,
            INK,
        );
        input(
            ui,
            "title",
            area(x, title_y + 18., w, 36.),
            &mut f.name,
            lang.tr("输入名称"),
            false,
        );
        let mut access_y = title_y + spacing;
        if !inbox {
            self.file_link(ui, cfg, area(x, access_y, w, 54.), f);
            access_y += spacing;
        }
        text(ui, x, access_y, lang.tr("访客权限"), 14., INK);
        let half = (w - 16.) / 2.;
        let z = x + half + 16.;
        if folder && !inbox {
            pick(
                ui,
                area(x, access_y + 18., half, 36.),
                "mode",
                lang.tr(f.mode.label()),
                |ui| {
                    ui.selectable_value(&mut f.mode, Mode::Read, lang.tr("只读分享"));
                    ui.selectable_value(&mut f.mode, Mode::Exchange, lang.tr("双向共享"));
                },
            );
        } else {
            card(ui, area(x, access_y + 18., half, 35.), 8, BG, BG);
            text(
                ui,
                x + 11.,
                access_y + 35.,
                if inbox {
                    lang.tr("仅上传，按提交人归档")
                } else {
                    lang.tr("仅预览和下载")
                },
                14.,
                INK,
            );
        }
        text(ui, z, access_y, lang.tr("有效期"), 14., INK);
        let options = [
            (600, lang.tr("10 分钟")),
            (3600, lang.tr("1 小时")),
            (86400, lang.tr("24 小时")),
            (604800, lang.tr("7 天")),
            (2592000, lang.tr("30 天")),
            (0, lang.tr("长期有效")),
        ];
        let label = options
            .iter()
            .find(|(v, _)| f.expiry == Some(*v))
            .map(|(_, label)| label.to_string())
            .unwrap_or_else(|| {
                old.map(|s| {
                    if s.expired() {
                        lang.tr("已过期，请修改").into()
                    } else {
                        lifetime(s.expires, lang)
                    }
                })
                .unwrap_or_default()
            });
        pick(
            ui,
            area(z, access_y + 18., half, 36.),
            "expiry",
            &label,
            |ui| {
                for (v, n) in options {
                    ui.selectable_value(&mut f.expiry, Some(v), n);
                }
            },
        );
        let password_y = access_y + spacing;
        text(ui, x, password_y, lang.tr("访问密码（可选）"), 14., INK);
        let writable = f.mode != Mode::Read;
        if has_pw {
            let mut kid = ui.new_child(UiBuilder::new().max_rect(area(
                x + half - 81.,
                password_y - 17.,
                96.,
                34.,
            )));
            if kid
                .checkbox(&mut f.clear_password, lang.tr("移除"))
                .changed()
            {
                f.password.clear()
            }
        }
        let v = if has_pw && !f.clear_password {
            lang.tr("留空保留原密码")
        } else {
            lang.tr("至少 4 位")
        };
        if !f.clear_password {
            input(
                ui,
                "password",
                area(x, password_y + 18., if writable { half } else { w }, 36.),
                &mut f.password,
                v,
                true,
            );
        } else {
            text(ui, x, password_y + 35., lang.tr("将移除密码"), 13., GOLD)
        }
        if writable {
            text(ui, z, password_y, lang.tr("单文件上限（MB）"), 14., INK);
            input(
                ui,
                "max",
                area(z, password_y + 18., half, 36.),
                &mut f.max_mb,
                "2048",
                false,
            );
        }
        let help = match f.mode {
            Mode::Inbox => lang.tr("只允许提交。访客无法查看收件箱，同名文件自动编号。"),
            Mode::Read if folder => lang.tr("访客可以浏览、预览、下载当前目录及其子目录的文件。"),
            Mode::Read
                if !f.file_alias.trim().is_empty()
                    && f.password.is_empty()
                    && (!has_pw || f.clear_password) =>
            {
                lang.tr("自定义链接容易被猜到。分享私密文件时，建议设置访问密码。")
            }
            Mode::Read => lang.tr("访客可以预览和下载所选项目，原文件留在本机。"),
            Mode::Exchange => lang.tr("所有访客都能浏览、下载和上传文件，不能覆盖或删除。"),
            Mode::Private => lang.tr("需要使用账号登录。"),
        };
        let help_y = password_y + 82.;
        icon(ui, pos2(x + 9., help_y), ic::SHIELD_CHECK, 17., TEAL);
        let hint = ui
            .painter()
            .layout(help.into(), FontId::proportional(13.), GRAY, w - 25.);
        ui.painter().galley(pos2(x + 25., help_y - 9.), hint, GRAY);
    }
}
