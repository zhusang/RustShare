use super::*;

impl Desktop {
    pub(super) fn dashboard(&mut self, ui: &mut Ui, cfg: &Config) {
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
        heading(ui, margin + 48., 35., "RustShare", 21., INK);
        let has = cfg.shares.iter().any(Share::active);
        let live = self.server.is_some();
        if live
            && btn(
                ui,
                area(margin + 181., 19., 122., 36.),
                ic::HOUSE,
                "共享首页",
                MINT,
                TEAL,
            )
        {
            self.link(None)
        }
        let ip = format!("{}:{}", cfg.ip, cfg.port);
        let label = if live {
            "服务运行中"
        } else if has {
            "服务已停止"
        } else {
            "等待分享"
        };
        let status = area(right - 327., 20., 244., 34.);
        let network = hit(ui, status, "网络状态").on_hover_text("选择网卡和端口");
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
                    "停止全部共享"
                } else {
                    "启动共享服务"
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
                "隐藏到系统托盘，继续共享",
                GRAY,
            )
        {
            self.hide_to_tray(ui.ctx());
        }
        if tool(
            ui,
            area(right - 36., 19., 36., 35.),
            ic::GEAR,
            "设置",
            GRAY,
        ) {
            self.network()
        }
        let cw = (width - 32.) / 3.;
        let cards = [
            (
                "分享文件",
                "选择一个或多个文件",
                ic::PAPER_PLANE_TILT,
                W,
                TEAL,
            ),
            (
                "共享目录",
                "持续分享文件夹里的内容",
                ic::FOLDER_OPEN,
                BLUE,
                SKY,
            ),
            (
                "收集文件",
                "按提交人自动归档",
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
                    clip.circle_stroke(p, radius, Stroke::new(1.3, rgb(39, 144, 128)));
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
        for (i, label) in ["我的共享", "传输记录"].into_iter().enumerate() {
            let x = margin + i as f32 * 106.;
            let r = area(x, 261., 89., 46.);
            let on = (i == 1) == self.history;
            let resp = hit(ui, r, label);
            heading(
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
                card(ui, area(x, 305., 72., 3.), 2, TEAL, TEAL)
            }
            if resp.clicked() {
                self.history = i == 1
            }
        }
        if !self.history {
            let filter = area(right - 216., 268., 216., 34.);
            card(ui, filter, 10, rgb(231, 237, 241), Color32::TRANSPARENT);
            for (i, name) in ["全部", "共享中", "已停止"].into_iter().enumerate() {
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
            if btn(ui, r, "", "清空记录", W, GRAY) {
                self.db.log.lock().unwrap().events.clear()
            }
            text(
                ui,
                right - 285.,
                285.,
                "本次运行，最近 200 条记录",
                13.,
                GRAY,
            );
        }
        let body = area(margin, 323., width, h - 379.);
        card(ui, body, 16, W, LINE);
        if self.history {
            self.logs(ui, body)
        } else {
            self.shares(ui, cfg, body)
        }
        icon(ui, pos2(margin + 10., h - 28.), ic::WIFI_HIGH, 18., GRAY);
        text(
            ui,
            margin + 27.,
            h - 28.,
            if cfg.ip.is_loopback() {
                "仅本机可访问，请在网络设置中选择局域网地址"
            } else {
                "请连接同一局域网  ·  HTTP 传输，仅限可信网络"
            },
            12.5,
            GRAY,
        );
        let msg = if live {
            match cfg.close_action {
                CloseAction::Tray => "关闭窗口将缩小到托盘，继续共享",
                CloseAction::Ask => "关闭窗口可选择缩小到托盘或退出",
                CloseAction::Exit => "关闭窗口将停止共享，可点击右上角隐藏到托盘",
            }
        } else {
            concat!("RustShare  v", env!("CARGO_PKG_VERSION"))
        };
        ui.painter().text(
            pos2(right, h - 28.),
            Align2::RIGHT_CENTER,
            msg,
            FontId::proportional(12.5),
            GRAY,
        );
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
                    "拖入文件或文件夹",
                    "从上方选择一种分享方式，也可以直接拖到这里",
                    false,
                )
            } else {
                self.empty(ui, r, "没有符合条件的分享", "试试切换到“全部”", false)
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
                                    "查看二维码"
                                } else {
                                    "编辑分享"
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
                            "  ·  有密码"
                        } else {
                            ""
                        };
                        let people = if s.accounts.is_empty() {
                            String::new()
                        } else {
                            format!("  ·  {} 个用户", s.accounts.len())
                        };
                        let sub = format!(
                            "{}{people}  ·  {}{extra}",
                            s.guest_label(),
                            lifetime(s.expires)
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
                            "已过期"
                        } else if !s.enabled {
                            "已暂停"
                        } else if !live {
                            "未启动"
                        } else {
                            "共享中"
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
                            .on_hover_text("此目录显示在共享首页");
                        }
                        let stats = match s.mode {
                            Mode::Inbox => format!("本次收 {} 份", counts[1]),
                            Mode::Read if !s.accounts.iter().any(|a| a.writable) => {
                                format!("下载 {} 次", counts[0])
                            }
                            _ => format!("上传 {}  ·  下载 {}", counts[1], counts[0]),
                        };
                        fit(ui, pos2(mid - 3., y + 13.), 109., &stats, 12., GRAY, false);
                        if running {
                            if btn(
                                ui,
                                area(controls, y - 17., 86., 34.),
                                ic::QR_CODE,
                                "扫码",
                                MINT,
                                TEAL,
                            ) {
                                self.link(Some(&s.id))
                            }
                            if btn(
                                ui,
                                area(controls + 93., y - 17., 82., 34.),
                                ic::COPY_SIMPLE,
                                "复制",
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
                                "重新设置"
                            } else {
                                "恢复共享"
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
                        if tool(ui, act(0.), ic::FOLDER_OPEN, "打开所在目录", GRAY) {
                            self.open_folder(s)
                        }
                        let editable = s.folder && s.mode != Mode::Inbox;
                        let edit = if editable {
                            btn(ui, act(1.).expand2(vec2(1., 0.)), "", "权限", MINT, TEAL)
                        } else {
                            tool(ui, act(1.), ic::PENCIL, "编辑分享", GRAY)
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
                                    "暂停此分享"
                                } else {
                                    "启用此分享"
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
                        if tool(ui, act(3.), ic::TRASH, "移除分享", RED) {
                            self.dialog = Some(Dialog::Remove(s.id.clone()));
                            self.error.clear();
                        }
                    });
                }
            });
    }
    fn logs(&self, ui: &mut Ui, r: Rect) {
        let logs = self.db.log.lock().unwrap().events.clone();
        if logs.is_empty() {
            self.empty(
                ui,
                r,
                "暂无传输记录",
                "访客的浏览、预览、下载和上传会显示在这里",
                true,
            );
            return;
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(8., 6.))));
        child.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().id_salt("log").show_rows(
            &mut child,
            55.,
            logs.len(),
            |ui, range| {
                for i in range {
                    let e = &logs[i];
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
                    heading(ui, x + 87., y, e.action, 13., tone);
                    fit(
                        ui,
                        pos2(x + 147., y),
                        155.,
                        &format!("{} · {}", e.user, e.title),
                        14.,
                        INK,
                        false,
                    );
                    fit(
                        ui,
                        pos2(x + 312., y),
                        w - 462.,
                        if e.file.is_empty() {
                            "分享首页"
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
