use super::*;

impl Desktop {
    fn language_picker(&mut self, ui: &mut Ui, right: f32, space: f32, lang: Language) {
        let wide = space >= 120.;
        let width = if wide { 114. } else { 36. };
        let r = area(right - width, 19., width, 36.);
        let response = hit(ui, r, "language").on_hover_text("语言 / Language / 言語 / 언어");
        if response.hovered() {
            card(ui, r, 8, MINT, MINT);
        }
        icon(
            ui,
            r.left_center() + vec2(18., 0.),
            ic::TRANSLATE,
            20.,
            TEAL,
        );
        if wide {
            center(
                ui,
                r.left_center() + vec2(64., 0.),
                lang.name(),
                13.,
                INK,
                false,
            );
            icon(
                ui,
                r.right_center() - vec2(12., 0.),
                ic::CARET_DOWN,
                12.,
                GRAY,
            );
        }
        Popup::menu(&response).width(136.).show(|ui| {
            for choice in Language::ALL {
                if ui.selectable_label(choice == lang, choice.name()).clicked() {
                    self.set_language(ui.ctx(), choice);
                    ui.close();
                }
            }
        });
    }

    pub(super) fn dashboard(&mut self, ui: &mut Ui, cfg: &Config) {
        let lang = cfg.language;
        let screen = ui.max_rect();
        let w = screen.width();
        let h = screen.height();
        let margin = ((w - 1220.) / 2.).max(30.);
        let right = w - margin;
        let width = right - margin;
        card(ui, area(0., 0., w, 73.), 0, W, W);
        line(ui, 0., 73., w);
        ui.painter().image(
            self.logo.id(),
            area(margin, 18., 37., 37.),
            area(0., 0., 1., 1.),
            W,
        );
        let name = heading(ui, margin + 48., 35., "RustShare", 21., INK);
        let version = ui.painter().text(
            pos2(name.right() + 10., 38.),
            Align2::LEFT_CENTER,
            crate::APP_VERSION,
            FontId::proportional(13.),
            GRAY,
        );
        let has = cfg.shares.iter().any(Share::active);
        let live = self.server.is_some();
        if live
            && btn(
                ui,
                area(version.right() + 22., 19., 122., 36.),
                ic::HOUSE,
                lang.tr("共享首页"),
                MINT,
                TEAL,
            )
        {
            self.link(None)
        }
        let picker_end = right - if has { 372. } else { 335. };
        self.language_picker(
            ui,
            picker_end,
            picker_end - version.right() - if live { 144. } else { 0. },
            lang,
        );
        let ip = format!("{}:{}", cfg.ip, cfg.port);
        let label = if live {
            lang.tr("服务运行中")
        } else if has {
            lang.tr("服务已停止")
        } else {
            lang.tr("等待分享")
        };
        let status = area(right - 327., 20., 244., 34.);
        let network = hit(ui, status, "网络状态").on_hover_text(lang.tr("选择网卡和端口"));
        let tone = if live { TEAL } else { GRAY };
        card(
            ui,
            status,
            9,
            if network.hovered() { MINT } else { BG },
            Color32::TRANSPARENT,
        );
        ui.painter()
            .circle_filled(status.left_center() + vec2(15., 0.), 4., tone);
        text(ui, status.min.x + 27., 36., label, 13., tone);
        text(ui, status.min.x + 101., 36., &ip, 13., GRAY);
        if network.clicked() {
            self.network()
        }
        if has
            && tool(
                ui,
                area(right - 366., 19., 34., 35.),
                if live { ic::PAUSE } else { ic::PLAY },
                if live {
                    lang.tr("停止全部共享")
                } else {
                    lang.tr("启动共享服务")
                },
                TEAL,
            )
        {
            let mut next = cfg.clone();
            next.running = !live;
            self.change(next);
        }
        if self.tray_enabled
            && tool(
                ui,
                area(right - 78., 19., 36., 35.),
                ic::ARROW_LINE_DOWN,
                lang.tr("隐藏到系统托盘，继续共享"),
                GRAY,
            )
        {
            self.hide_to_tray(ui.ctx());
        }
        if tool(
            ui,
            area(right - 36., 19., 36., 35.),
            ic::GEAR,
            lang.tr("设置"),
            GRAY,
        ) {
            self.network()
        }
        let cw = (width - 32.) / 3.;
        let cards = [
            (
                lang.tr("分享文件"),
                lang.tr("选择一个或多个文件"),
                ic::PAPER_PLANE_TILT,
                W,
                TEAL,
            ),
            (
                lang.tr("共享目录"),
                lang.tr("持续分享文件夹里的内容"),
                ic::FOLDER_OPEN,
                BLUE,
                SKY,
            ),
            (
                lang.tr("收集文件"),
                lang.tr("按提交人自动归档"),
                ic::TRAY_ARROW_DOWN,
                GOLD,
                SAND,
            ),
        ];
        for (i, (title, desc, glyph, color, soft)) in cards.into_iter().enumerate() {
            let x = margin + i as f32 * (cw + 16.);
            let r = area(x, 99., cw, 144.);
            let resp = hit(ui, r, title);
            let hover = resp.hovered();
            let c = if i == 0 {
                if hover { rgb(4, 111, 102) } else { TEAL }
            } else {
                W
            };
            card(
                ui,
                r,
                16,
                c,
                if hover {
                    color
                } else if i == 0 {
                    TEAL
                } else {
                    LINE
                },
            );
            let icon_rect = area(x + 21., 116., 40., 40.);
            if i == 0 {
                let clip = ui.painter().with_clip_rect(r.shrink(1.));
                let p = r.right_bottom() - vec2(8., -18.);
                for radius in [59., 80., 101., 122.] {
                    clip.circle_stroke(p, radius, Stroke::new(1.3_f32, rgb(39, 144, 128)));
                }
            }
            let tile = if i == 0 { rgb(39, 148, 132) } else { soft };
            card(ui, icon_rect, 12, tile, tile);
            icon(ui, icon_rect.center(), glyph, 25., color);
            icon(
                ui,
                pos2(r.max.x - 27., 128.),
                ic::ARROW_UP_RIGHT,
                20.,
                if i == 0 || hover {
                    color
                } else {
                    rgb(145, 162, 178)
                },
            );
            heading(ui, x + 21., 182., title, 19., if i == 0 { W } else { INK });
            text(
                ui,
                x + 21.,
                214.,
                desc,
                13.5,
                if i == 0 { rgb(209, 242, 233) } else { GRAY },
            );
            if resp.clicked() {
                let selection = rfd::FileDialog::new().set_title(title);
                let paths = if i == 0 {
                    selection.pick_files().unwrap_or_default()
                } else {
                    selection.pick_folder().into_iter().collect()
                };
                self.create(paths, if i == 2 { Mode::Inbox } else { Mode::Read })
            }
        }
        for (i, label) in [lang.tr("我的共享"), lang.tr("传输记录")]
            .into_iter()
            .enumerate()
        {
            let x = margin + i as f32 * 126.;
            let r = area(x, 261., 115., 46.);
            let on = (i == 1) == self.history;
            let resp = hit(ui, r, label);
            let tab = heading(
                ui,
                x,
                285.,
                label,
                18.,
                if on {
                    INK
                } else if resp.hovered() {
                    TEAL
                } else {
                    GRAY
                },
            );
            if on {
                card(ui, area(x, 305., tab.width(), 3.), 2, TEAL, TEAL)
            }
            if resp.clicked() {
                self.history = i == 1
            }
        }
        if !self.history {
            let filter = area(right - 216., 268., 216., 34.);
            card(ui, filter, 10, rgb(231, 237, 241), Color32::TRANSPARENT);
            for (i, name) in [lang.tr("全部"), lang.tr("共享中"), lang.tr("已停止")]
                .into_iter()
                .enumerate()
            {
                let r = area(filter.min.x + 3. + 70. * i as f32, 271., 70., 28.);
                let response = hit(ui, r, name);
                let active = self.filter == i as u8;
                if active {
                    card(ui, r, 8, W, LINE)
                }
                center(
                    ui,
                    r.center(),
                    name,
                    13.,
                    if active || response.hovered() {
                        TEAL
                    } else {
                        GRAY
                    },
                    active,
                );
                if response.clicked() {
                    self.filter = i as u8
                }
            }
        } else {
            let r = area(right - 86., 269., 86., 34.);
            if btn(ui, r, "", lang.tr("清空记录"), W, GRAY) {
                self.db.log.lock().unwrap().events.clear()
            }
            text(
                ui,
                right - 285.,
                285.,
                lang.tr("本次运行，最近 200 条记录"),
                13.,
                GRAY,
            );
        }
        let body = area(margin, 323., width, h - 379.);
        card(ui, body, 16, W, LINE);
        if self.history {
            self.logs(ui, body, lang)
        } else {
            self.shares(ui, cfg, body)
        }
        icon(ui, pos2(margin + 10., h - 28.), ic::WIFI_HIGH, 18., GRAY);
        text(
            ui,
            margin + 27.,
            h - 28.,
            if cfg.ip.is_loopback() {
                lang.tr("仅本机可访问，请在网络设置中选择局域网地址")
            } else {
                lang.tr("请连接同一局域网  ·  HTTP 传输，仅限可信网络")
            },
            12.5,
            GRAY,
        );
        if live {
            let msg = match cfg.close_action {
                CloseAction::Tray => lang.tr("关闭窗口将缩小到托盘，继续共享"),
                CloseAction::Ask => lang.tr("关闭窗口可选择缩小到托盘或退出"),
                CloseAction::Exit => lang.tr("关闭窗口将停止共享，可点击右上角隐藏到托盘"),
            };
            ui.painter().text(
                pos2(right, h - 28.),
                Align2::RIGHT_CENTER,
                msg,
                FontId::proportional(12.5),
                GRAY,
            );
        }
    }
    fn empty(&self, ui: &Ui, r: Rect, title: &str, msg: &str, log: bool) {
        let p = r.center() - vec2(0., 29.);
        ui.painter().circle_filled(p, 36., MINT);
        icon(
            ui,
            p,
            if log {
                ic::CLOCK_COUNTER_CLOCKWISE
            } else {
                ic::FILES
            },
            38.,
            TEAL,
        );
        for (x, y, size, tone) in [
            (57., -17., 4., rgb(246, 187, 99)),
            (-50., 13., 4., rgb(116, 192, 174)),
            (-65., -10., 2.8, SKY),
            (64., 12., 2.8, rgb(176, 199, 233)),
        ] {
            ui.painter().circle_filled(p + vec2(x, y), size, tone);
        }
        center(ui, p + vec2(0., 62.), title, 17., INK, true);
        center(ui, p + vec2(0., 91.), msg, 13.5, GRAY, false);
    }

    fn shares(&mut self, ui: &mut Ui, cfg: &Config, r: Rect) {
        let lang = cfg.language;
        let live = self.server.is_some();
        let shows: Vec<_> = cfg
            .shares
            .iter()
            .filter(|s| self.filter == 0 || (s.active() && live) == (self.filter == 1))
            .collect();
        if shows.is_empty() {
            if self.filter == 0 {
                self.empty(
                    ui,
                    r,
                    lang.tr("拖入文件或文件夹"),
                    lang.tr("从上方选择一种分享方式，也可以直接拖到这里"),
                    false,
                )
            } else {
                self.empty(
                    ui,
                    r,
                    lang.tr("没有符合条件的分享"),
                    lang.tr("试试切换到“全部”"),
                    false,
                )
            }
            return;
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(6., 4.))));
        child.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical()
            .id_salt(("shares", self.filter))
            .show_rows(&mut child, 79., shows.len(), |ui, range| {
                for i in range {
                    let s = shows[i];
                    ui.push_id(&s.id, |ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 79.), Sense::hover());
                        let x = rect.left() + 13.;
                        let y = rect.center().y;
                        let end = rect.right() - 12.;
                        let running = live && s.active();
                        if i > 0 {
                            line(ui, x, y - 39.5, end - x)
                        }
                        let (color, soft, glyph) = match s.mode {
                            Mode::Inbox => (GOLD, SAND, ic::TRAY_ARROW_DOWN),
                            Mode::Exchange => (BLUE, SKY, ic::ARROWS_LEFT_RIGHT),
                            Mode::Read if s.folder => (BLUE, SKY, ic::FOLDER),
                            _ => (TEAL, MINT, ic::FILES),
                        };
                        let tile = area(x, y - 22., 44., 44.);
                        card(ui, tile, 11, soft, soft);
                        icon(ui, tile.center(), glyph, 24., color);
                        let label_x = x + 57.;
                        let controls = end - 330.;
                        let cap = controls - label_x - 145.;
                        let tip = hit(ui, area(x, y - 29., cap + 57., 58.), "share").on_hover_text(
                            format!(
                                "{}\n{}",
                                s.root().display(),
                                if running {
                                    lang.tr("查看二维码")
                                } else {
                                    lang.tr("编辑分享")
                                }
                            ),
                        );
                        fit(
                            ui,
                            pos2(label_x, y - 12.),
                            cap,
                            s.display_name(),
                            15.,
                            if tip.hovered() { TEAL } else { INK },
                            true,
                        );
                        let extra = if s.password.is_some() {
                            lang.tr("  ·  有密码")
                        } else {
                            ""
                        };
                        let people = if s.accounts.is_empty() {
                            String::new()
                        } else {
                            lang.with("  ·  {} 个用户", s.accounts.len())
                        };
                        let sub = format!(
                            "{}{people}  ·  {}{extra}",
                            lang.tr(s.guest_label()),
                            lifetime(s.expires, lang)
                        );
                        fit(ui, pos2(label_x, y + 13.), cap + 8., &sub, 12., GRAY, false);
                        if tip.clicked() {
                            if running {
                                self.link(Some(&s.id))
                            } else {
                                self.edit(s)
                            }
                        }
                        let status = if s.expired() {
                            lang.tr("已过期")
                        } else if !s.enabled {
                            lang.tr("已暂停")
                        } else if !live {
                            lang.tr("未启动")
                        } else {
                            lang.tr("共享中")
                        };
                        let counts = self
                            .db
                            .log
                            .lock()
                            .unwrap()
                            .counts
                            .get(&s.id)
                            .copied()
                            .unwrap_or_default();
                        let mid = controls - 111.;
                        let tone = if running { TEAL } else { GRAY };
                        ui.painter().circle_filled(pos2(mid, y - 10.), 3.5, tone);
                        text(ui, mid + 12., y - 11., status, 13., tone);
                        if running && s.on_home() {
                            let point = pos2(mid + 68., y - 10.);
                            icon(ui, point, ic::HOUSE, 15., TEAL);
                            ui.interact(
                                Rect::from_center_size(point, vec2(22., 22.)),
                                ui.id().with("listed"),
                                Sense::hover(),
                            )
                            .on_hover_text(lang.tr("此目录显示在共享首页"));
                        }
                        let stats = match s.mode {
                            Mode::Inbox => lang.with("本次收 {} 份", counts[1]),
                            Mode::Read if !s.accounts.iter().any(|a| a.writable) => {
                                lang.with("下载 {} 次", counts[0])
                            }
                            _ if lang == Language::Zh => {
                                format!("上传 {}  ·  下载 {}", counts[1], counts[0])
                            }
                            _ => format!("↑ {}   ·   ↓ {}", counts[1], counts[0]),
                        };
                        fit(ui, pos2(mid - 3., y + 13.), 109., &stats, 12., GRAY, false);
                        if running {
                            if btn(
                                ui,
                                area(controls, y - 17., 86., 34.),
                                ic::QR_CODE,
                                lang.tr("扫码"),
                                MINT,
                                TEAL,
                            ) {
                                self.link(Some(&s.id))
                            }
                            if btn(
                                ui,
                                area(controls + 93., y - 17., 82., 34.),
                                ic::COPY_SIMPLE,
                                lang.tr("复制"),
                                W,
                                INK,
                            ) {
                                self.copy(ui.ctx(), Some(&s.id))
                            }
                        } else if btn(
                            ui,
                            area(controls + 47., y - 17., 128., 34.),
                            if s.expired() { ic::CLOCK } else { ic::PLAY },
                            if s.expired() {
                                lang.tr("重新设置")
                            } else {
                                lang.tr("恢复共享")
                            },
                            MINT,
                            TEAL,
                        ) {
                            if s.expired() {
                                self.edit(s)
                            } else {
                                let mut next = cfg.clone();
                                next.running = true;
                                for row in &mut next.shares {
                                    if !cfg.running {
                                        row.enabled = false
                                    }
                                    if row.id == s.id {
                                        row.enabled = true
                                    }
                                }
                                self.change(next)
                            }
                        }
                        let act = |i: f32| area(end - 142. + i * 36., y - 17., 33., 34.);
                        if tool(ui, act(0.), ic::FOLDER_OPEN, lang.tr("打开所在目录"), GRAY) {
                            self.open_folder(s)
                        }
                        let editable = s.folder && s.mode != Mode::Inbox;
                        let edit = if editable && lang == Language::En {
                            tool(ui, act(1.), ic::USER_GEAR, lang.tr("权限"), TEAL)
                        } else if editable {
                            btn(
                                ui,
                                act(1.).expand2(vec2(1., 0.)),
                                "",
                                lang.tr("权限"),
                                MINT,
                                TEAL,
                            )
                        } else {
                            tool(ui, act(1.), ic::PENCIL, lang.tr("编辑分享"), GRAY)
                        };
                        if edit {
                            self.edit(s)
                        }
                        if !s.expired()
                            && tool(
                                ui,
                                act(2.),
                                if s.enabled { ic::PAUSE } else { ic::PLAY },
                                if s.enabled {
                                    lang.tr("暂停此分享")
                                } else {
                                    lang.tr("启用此分享")
                                },
                                GRAY,
                            )
                        {
                            let mut next = cfg.clone();
                            if let Some(row) = next.shares.iter_mut().find(|p| p.id == s.id) {
                                row.enabled = !row.enabled;
                                if row.enabled {
                                    next.running = true
                                }
                            }
                            self.change(next)
                        }
                        if tool(ui, act(3.), ic::TRASH, lang.tr("移除分享"), RED) {
                            self.dialog = Some(Dialog::Remove(s.id.clone()));
                            self.error.clear();
                        }
                    });
                }
            });
    }
    fn logs(&self, ui: &mut Ui, r: Rect, lang: Language) {
        let logs = self.db.log.lock().unwrap();
        if logs.events.is_empty() {
            drop(logs);
            self.empty(
                ui,
                r,
                lang.tr("暂无传输记录"),
                lang.tr("访客的浏览、预览、下载和上传会显示在这里"),
                true,
            );
            return;
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(8., 6.))));
        child.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().id_salt("log").show_rows(
            &mut child,
            55.,
            logs.events.len(),
            |ui, range| {
                let visible: Vec<_> = logs.events.range(range.clone()).cloned().collect();
                drop(logs);
                for (i, e) in range.zip(visible) {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 55.), Sense::hover());
                    let x = rect.left() + 14.;
                    let y = rect.center().y;
                    let w = rect.width() - 28.;
                    if i > 0 {
                        line(ui, x, y - 27., w)
                    }
                    text(ui, x, y, &clock(e.time, "%H:%M:%S"), 13., GRAY);
                    let tone = match e.action {
                        "上传" => TEAL,
                        "下载" => BLUE,
                        _ => GRAY,
                    };
                    heading(ui, x + 80., y, lang.tr(e.action), 13., tone);
                    fit(
                        ui,
                        pos2(x + 147., y),
                        155.,
                        &format!(
                            "{} · {}",
                            if e.user == "访客" {
                                lang.tr("访客")
                            } else {
                                &e.user
                            },
                            e.title
                        ),
                        14.,
                        INK,
                        false,
                    );
                    fit(
                        ui,
                        pos2(x + 312., y),
                        w - 462.,
                        if e.file.is_empty() {
                            lang.tr("分享首页")
                        } else {
                            &e.file
                        },
                        13.,
                        GRAY,
                        false,
                    );
                    ui.painter().text(
                        pos2(x + w, y),
                        Align2::RIGHT_CENTER,
                        e.ip.to_string(),
                        FontId::proportional(13.),
                        GRAY,
                    );
                }
            },
        );
    }
}
