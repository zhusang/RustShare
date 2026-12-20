use super::*;

impl Desktop {
    pub(super) fn dialogs(&mut self, ctx: &Context, cfg: &Config, mut dialog: Dialog) {
        let (key, title, w, h) = match &dialog {
            Dialog::Edit(f) if f.directory => (
                "directory",
                if f.id.is_some() {
                    "编辑目录权限"
                } else {
                    "共享目录与权限"
                },
                756.,
                548.,
            ),
            Dialog::Edit(f) => (
                "edit",
                if f.id.is_some() {
                    "编辑分享"
                } else if f.mode == Mode::Inbox {
                    "创建收集任务"
                } else {
                    "创建分享"
                },
                500.,
                514.,
            ),
            Dialog::Remove(_) => ("remove", "移除分享", 440., 218.),
            Dialog::Close(_) => ("close", "关闭 RustShare", 440., 240.),
            Dialog::Firewall => ("firewall", "允许通过防火墙", 450., 234.),
            Dialog::Link(None, _) => ("qr", "共享首页", 460., 510.),
            Dialog::Link(..) => ("qr", "扫码访问", 460., 510.),
            Dialog::Network(..) => ("net", "设置", 470., 502.),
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
                    "关闭",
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
                        "取消",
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
                                "保存并启用"
                            } else {
                                "开始分享"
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
                                share.guest_label(),
                                lifetime(share.expires)
                            );
                            if share.password.is_some() {
                                info.push_str("   /   有密码")
                            }
                            if share.on_home() {
                                info.push_str("   /   首页可见")
                            }
                            (share.display_name(), info)
                        } else {
                            let count = cfg.shares.iter().filter(|s| s.on_home()).count();
                            let info = if count == 0 {
                                "在目录权限设置中勾选「在共享首页显示目录名」".into()
                            } else {
                                "分享这个地址，访客可自行选择目录，按各目录权限访问。".into()
                            };
                            (
                                if count == 0 {
                                    "首页暂时没有目录"
                                } else {
                                    "浏览共享目录"
                                },
                                info,
                            )
                        };
                        fit(ui, pos2(x, y + 28.), width, name, 17., INK, true);
                        text(ui, x, y + 53., &info, 13., GRAY);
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
                                "当前仅本机可访问，请在设置中切换网卡"
                            } else {
                                "使用同一局域网内的手机扫码打开"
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
                            "打开网页",
                            W,
                            INK,
                        ) && open::that_detached(
                            percent_encoding::utf8_percent_encode(&url, percent_encoding::CONTROLS)
                                .to_string(),
                        )
                        .is_err()
                        {
                            self.notify("请复制链接，在浏览器打开")
                        }
                        if btn(
                            ui,
                            area(x + 194., bottom, width - 194., 41.),
                            ic::COPY_SIMPLE,
                            "复制链接",
                            TEAL,
                            W,
                        ) {
                            self.copy(ctx, id.as_deref())
                        }
                    }
                    Dialog::Network(ip, port, options, close_action) => {
                        text(ui, x, y + 26., "监听地址", 14., INK);
                        text(ui, x + width - 107., y + 26., "端口", 14., INK);
                        let label = |addr: Ipv4Addr| {
                            format!(
                                "{}    {}",
                                addr,
                                if addr.is_loopback() {
                                    "仅本机"
                                } else {
                                    "局域网"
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
                        text(ui, x, y + 104., "关闭窗口时", 14., INK);
                        pick(
                            ui,
                            area(x, y + 124., width, 36.),
                            "close_action",
                            close_action.label(),
                            |ui| {
                                for action in
                                    [CloseAction::Ask, CloseAction::Tray, CloseAction::Exit]
                                {
                                    ui.selectable_value(close_action, action, action.label());
                                }
                            },
                        );
                        text(ui, x, y + 178., "Windows 防火墙", 14., INK);
                        let fw = self.fw_state.load(Ordering::SeqCst);
                        if fw == FW_UNKNOWN && !cfg!(test) {
                            self.check_firewall(ctx);
                        }
                        let (fw_text, fw_tone, fw_btn) = match fw {
                            FW_ALLOWED => ("已放行，局域网设备可正常访问", TEAL, "重新放行"),
                            FW_MISSING => ("未放行，其他设备可能无法访问", GOLD, "申请放行"),
                            FW_BUSY => ("正在等待系统管理员授权…", GRAY, "授权中…"),
                            _ => ("正在检测防火墙规则…", GRAY, "检测中…"),
                        };
                        let fw_box = area(x, y + 198., width - 118., 36.);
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
                        let fw_action = area(x + width - 108., y + 198., 108., 36.);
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
                        let area_info = area(x, y + 248., width, 98.);
                        card(ui, area_info, 9, BG, BG);
                        icon(ui, area_info.min + vec2(20., 23.), ic::INFO, 17., TEAL);
                        text(
                            ui,
                            x + 36.,
                            y + 271.,
                            "仅选择可信网络的 IPv4 地址，修改后需重新发链接。",
                            13.,
                            GRAY,
                        );
                        text(
                            ui,
                            x + 36.,
                            y + 297.,
                            "使用 HTTP 明文传输。退出后停止服务，重开恢复。",
                            13.,
                            GRAY,
                        );
                        text(
                            ui,
                            x + 36.,
                            y + 323.,
                            "使用空闲的 80 端口，链接中就可以省略端口号。",
                            13.,
                            TEAL,
                        );
                        if accept(ui, "保存设置", TEAL) {
                            if let Ok(n) = port.trim().parse::<u16>()
                                && n > 0
                                && options.contains(ip)
                            {
                                let mut next = cfg.clone();
                                next.ip = *ip;
                                next.port = n;
                                next.close_action = *close_action;
                                match self.apply(next) {
                                    Ok(()) => {
                                        close = true;
                                        self.notify("设置已保存")
                                    }
                                    Err(e) => self.error = e,
                                }
                            } else {
                                self.error = "请选有效地址，端口范围为 1 到 65535。".into()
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
                                "当前有共享正在运行"
                            } else {
                                "要缩小到系统托盘还是直接退出？"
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
                                "缩小到托盘可继续后台共享，直接退出将停止服务。"
                            } else {
                                "缩小到托盘后，双击右下角托盘图标可随时恢复窗口。"
                            },
                            13.5,
                            GRAY,
                        );
                        let mut kid =
                            ui.new_child(UiBuilder::new().max_rect(area(x, y + 76., width, 28.)));
                        kid.checkbox(remember, "记住我的选择（可在设置中更改）");
                        if btn(
                            ui,
                            area(x + width - 224., bottom, 94., 40.),
                            "",
                            "直接退出",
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
                            "缩小到托盘",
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
                    Dialog::Firewall => {
                        fit(
                            ui,
                            pos2(x, y + 24.),
                            width,
                            "未检测到 RustShare 防火墙放行规则",
                            16.,
                            INK,
                            true,
                        );
                        text(
                            ui,
                            x,
                            y + 52.,
                            "其他局域网设备可能被 Windows 防火墙拦截而无法访问。",
                            13.5,
                            GRAY,
                        );
                        text(
                            ui,
                            x,
                            y + 76.,
                            "点击“允许放行”将申请管理员权限加入白名单。",
                            13.5,
                            GRAY,
                        );
                        if btn(
                            ui,
                            area(x + width - 217., bottom, 87., 40.),
                            "",
                            "暂不",
                            W,
                            GRAY,
                        ) {
                            close = true;
                        }
                        if btn(
                            ui,
                            area(x + width - 120., bottom, 120., 40.),
                            "",
                            "允许放行",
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
                                "原链接将失效，电脑上的文件会保留。",
                                14.,
                                GRAY,
                            );
                            if accept(ui, "移除分享", RED) {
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
                        &self.error,
                        13.,
                        RED,
                        false,
                    );
                    ui.interact(
                        area(x, bottom - 35., width, 25.),
                        ui.id().with("err"),
                        Sense::hover(),
                    )
                    .on_hover_text(&self.error);
                }
            });
        if !close && !modal.should_close() && self.dialog.is_none() {
            self.dialog = Some(dialog)
        }
    }

    fn form(&mut self, ui: &mut Ui, cfg: &Config, r: Rect, f: &mut Form) {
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
                "已选择 {} 项 · {}",
                f.paths.len(),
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
        text(
            ui,
            x,
            y + 84.,
            if inbox {
                "收集任务名称"
            } else {
                "分享名称"
            },
            14.,
            INK,
        );
        input(
            ui,
            "title",
            area(x, y + 102., w, 36.),
            &mut f.name,
            "输入名称",
            false,
        );
        text(ui, x, y + 162., "访客权限", 14., INK);
        let half = (w - 16.) / 2.;
        let z = x + half + 16.;
        if folder && !inbox {
            pick(
                ui,
                area(x, y + 180., half, 36.),
                "mode",
                f.mode.label(),
                |ui| {
                    ui.selectable_value(&mut f.mode, Mode::Read, "只读分享");
                    ui.selectable_value(&mut f.mode, Mode::Exchange, "双向共享");
                },
            );
        } else {
            card(ui, area(x, y + 180., half, 35.), 8, BG, BG);
            text(
                ui,
                x + 11.,
                y + 197.,
                if inbox {
                    "仅上传，按提交人归档"
                } else {
                    "仅预览和下载"
                },
                14.,
                INK,
            );
        }
        text(ui, z, y + 162., "有效期", 14., INK);
        let options = [
            (600, "10 分钟"),
            (3600, "1 小时"),
            (86400, "24 小时"),
            (604800, "7 天"),
            (2592000, "30 天"),
            (0, "长期有效"),
        ];
        let label = options
            .iter()
            .find(|(v, _)| f.expiry == Some(*v))
            .map(|(_, label)| label.to_string())
            .unwrap_or_else(|| {
                old.map(|s| {
                    if s.expired() {
                        "已过期，请修改".into()
                    } else {
                        lifetime(s.expires)
                    }
                })
                .unwrap_or_default()
            });
        pick(ui, area(z, y + 180., half, 36.), "expiry", &label, |ui| {
            for (v, n) in options {
                ui.selectable_value(&mut f.expiry, Some(v), n);
            }
        });
        text(ui, x, y + 240., "访问密码（可选）", 14., INK);
        let writable = f.mode != Mode::Read;
        if has_pw {
            let mut kid =
                ui.new_child(UiBuilder::new().max_rect(area(x + 138., y + 223., 96., 34.)));
            if kid.checkbox(&mut f.clear_password, "移除").changed() {
                f.password.clear()
            }
        }
        let v = if has_pw && !f.clear_password {
            "留空保留原密码"
        } else {
            "至少 4 位"
        };
        if !f.clear_password {
            input(
                ui,
                "password",
                area(x, y + 258., if writable { half } else { w }, 36.),
                &mut f.password,
                v,
                true,
            );
        } else {
            text(ui, x, y + 275., "将移除密码", 13., GOLD)
        }
        if writable {
            text(ui, z, y + 240., "单文件上限（MB）", 14., INK);
            input(
                ui,
                "max",
                area(z, y + 258., half, 36.),
                &mut f.max_mb,
                "2048",
                false,
            );
        }
        let help = match f.mode {
            Mode::Inbox => "只允许提交。访客无法查看收件箱，同名文件自动编号。",
            Mode::Read if folder => "访客可以浏览、预览、下载当前目录及其子目录的文件。",
            Mode::Read => "访客可以预览和下载所选项目，原文件留在本机。",
            Mode::Exchange => "所有访客都能浏览、下载和上传文件，不能覆盖或删除。",
            Mode::Private => "需要使用账号登录。",
        };
        icon(ui, pos2(x + 9., y + 322.), ic::SHIELD_CHECK, 17., TEAL);
        text(ui, x + 25., y + 322., help, 13., GRAY);
    }
}
