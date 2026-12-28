use super::*;

impl Desktop {
    pub(super) fn permissions(ui: &mut Ui, cfg: &Config, r: Rect, f: &mut Form) {
        let lang = cfg.language;
        let x = r.left();
        let y = r.top();
        let w = r.width();
        let old = cfg.shares.iter().find(|s| Some(&s.id) == f.id.as_ref());
        let path = f.paths[0].display().to_string();
        icon(ui, pos2(x + 9., y + 19.), ic::FOLDER_OPEN, 18., TEAL);
        fit(ui, pos2(x + 26., y + 19.), w - 30., &path, 13., GRAY, false);
        ui.interact(
            area(x, y + 4., w, 30.),
            ui.id().with("path"),
            Sense::hover(),
        )
        .on_hover_text(path);
        let ttl = [
            (600, lang.tr("10 分钟")),
            (3600, lang.tr("1 小时")),
            (86400, lang.tr("24 小时")),
            (604800, lang.tr("7 天")),
            (2592000, lang.tr("30 天")),
            (0, lang.tr("长期有效")),
        ];
        let expiry = ttl
            .iter()
            .find(|(v, _)| f.expiry == Some(*v))
            .map(|(_, s)| s.to_string())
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
        text(ui, x, y + 51., lang.tr("分享名称"), 13.5, INK);
        let path_hint = if f.named && !f.name.trim().is_empty() {
            format!(
                "/{}",
                cfg.alias_for(f.id.as_deref().unwrap_or(""), f.name.trim())
            )
        } else {
            lang.tr("随机链接").to_owned()
        };
        fit(
            ui,
            pos2(x + 96., y + 51.),
            208.,
            &path_hint,
            12.,
            TEAL,
            false,
        );
        input(
            ui,
            "dir_title",
            area(x, y + 67., 307., 36.),
            &mut f.name,
            lang.tr("输入名称"),
            false,
        );
        text(ui, x + 325., y + 51., lang.tr("有效期"), 13.5, INK);
        pick(
            ui,
            area(x + 325., y + 67., 189., 36.),
            "dir_expiry",
            &expiry,
            |ui| {
                for (t, s) in ttl {
                    ui.selectable_value(&mut f.expiry, Some(t), s);
                }
            },
        );
        text(
            ui,
            x + 532.,
            y + 51.,
            lang.tr("单文件上限（MB）"),
            13.5,
            INK,
        );
        input(
            ui,
            "dir_size",
            area(x + 532., y + 67., w - 532., 36.),
            &mut f.max_mb,
            "2048",
            false,
        );
        line(ui, x, y + 118., w);
        heading(ui, x, y + 146., lang.tr("访客权限"), 15., INK);
        for (i, (mode, label)) in [
            (Mode::Private, lang.tr("禁止访问")),
            (Mode::Read, lang.tr("只读")),
            (Mode::Exchange, lang.tr("读写")),
        ]
        .into_iter()
        .enumerate()
        {
            let on = mode == f.mode;
            if btn(
                ui,
                area(x + 89. + i as f32 * 83., y + 129., 79., 34.),
                "",
                label,
                if on { MINT } else { W },
                if on { TEAL } else { GRAY },
            ) {
                f.mode = mode;
            }
        }
        if f.mode == Mode::Private {
            text(
                ui,
                x + 357.,
                y + 146.,
                lang.tr("仅下方用户可以登录，访客无法查看文件。"),
                13.,
                GRAY,
            )
        } else {
            let has_pw = old.is_some_and(|s| s.password.is_some());
            if has_pw {
                let mut kid =
                    ui.new_child(UiBuilder::new().max_rect(area(x + w - 84., y + 128., 88., 36.)));
                if kid
                    .checkbox(&mut f.clear_password, lang.tr("移除"))
                    .changed()
                {
                    f.password.clear()
                }
            }
            if f.clear_password {
                text(ui, x + 356., y + 146., lang.tr("将移除访客密码"), 13., GOLD)
            } else {
                input(
                    ui,
                    "guestpw",
                    area(
                        x + 356.,
                        y + 128.,
                        if has_pw { 253. } else { w - 356. },
                        36.,
                    ),
                    &mut f.password,
                    if has_pw {
                        lang.tr("访客密码，留空保留原密码")
                    } else {
                        lang.tr("访客密码（可选，至少 4 位）")
                    },
                    true,
                );
            }
        }
        line(ui, x, y + 176., w);
        heading(ui, x, y + 202., lang.tr("用户权限"), 15., INK);
        text(
            ui,
            x + 84.,
            y + 202.,
            lang.tr("账号仅适用于本条分享及其子目录"),
            12.5,
            GRAY,
        );
        let add = btn(
            ui,
            area(x + w - 112., y + 185., 112., 33.),
            ic::PLUS,
            lang.tr("添加用户"),
            MINT,
            TEAL,
        );
        if add {
            f.users.insert(0, UserRow::default());
        }
        let header = area(x, y + 227., w, 31.);
        card(ui, header, 6, BG, BG);
        for (dx, label) in [
            (10., lang.tr("用户名")),
            (206., lang.tr("登录密码")),
            (459., lang.tr("目录权限")),
            (645., lang.tr("移除")),
        ] {
            text(ui, x + dx, y + 242., label, 12.5, GRAY);
        }
        let list = area(x, y + 261., w, 103.);
        if f.users.is_empty() {
            center(
                ui,
                list.center(),
                if f.mode == Mode::Private {
                    lang.tr("请添加至少一个可登录的用户")
                } else {
                    lang.tr("还没有指定用户，当前仅使用访客权限")
                },
                14.,
                GRAY,
                false,
            );
        } else {
            let mut child = ui.new_child(UiBuilder::new().max_rect(list));
            child.spacing_mut().item_spacing.y = 0.;
            let mut remove = None;
            let mut scroll = ScrollArea::vertical().id_salt("accounts");
            if add {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            scroll.show_rows(&mut child, 48., f.users.len(), |ui, range| {
                for i in range {
                    let row = &mut f.users[i];
                    ui.push_id(i, |ui| {
                        let (r, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::hover());
                        let top = r.top() + 6.;
                        let field = input(
                            ui,
                            "username",
                            area(x, top, 184., 36.),
                            &mut row.name,
                            lang.tr("输入用户名"),
                            false,
                        );
                        if i == 0 && add {
                            field.request_focus()
                        }
                        input(
                            ui,
                            "userpw",
                            area(x + 196., top, 239., 36.),
                            &mut row.password,
                            if row.saved.is_some() {
                                lang.tr("留空保留原密码")
                            } else {
                                lang.tr("至少 6 位")
                            },
                            true,
                        );
                        for (j, label) in [lang.tr("只读"), lang.tr("读写")].into_iter().enumerate()
                        {
                            let on = row.writable == (j == 1);
                            if btn(
                                ui,
                                area(x + 449. + j as f32 * 78., top, 74., 36.),
                                "",
                                label,
                                if on { MINT } else { W },
                                if on { TEAL } else { GRAY },
                            ) {
                                row.writable = j == 1;
                            }
                        }
                        if tool(
                            ui,
                            area(x + 641., top, 34., 36.),
                            ic::TRASH,
                            lang.tr("移除此用户"),
                            RED,
                        ) {
                            remove = Some(i)
                        }
                    });
                }
            });
            if let Some(i) = remove {
                f.users.remove(i);
            }
        }
        let (note, tone) = if f.mode == Mode::Exchange
            && f.password.is_empty()
            && (f.clear_password || old.is_none_or(|s| s.password.is_none()))
        {
            (
                lang.tr("访客可直接写入。若只允许指定用户上传，请将访客设为只读或禁止访问。"),
                GOLD,
            )
        } else {
            (
                lang.tr("只读可浏览、预览和下载。读写还可上传、新建文本和目录，不能覆盖或删除。"),
                GRAY,
            )
        };
        icon(ui, pos2(x + 10., y + 372.), ic::SHIELD_CHECK, 17., TEAL);
        fit(ui, pos2(x + 26., y + 372.), w - 26., note, 13., tone, false);
        let mut options = ui.new_child(
            UiBuilder::new()
                .max_rect(area(x, r.bottom(), w - 230., 40.))
                .layout(Layout::left_to_right(Align::Center)),
        );
        if options
            .checkbox(&mut f.named, lang.tr("用名称生成链接"))
            .on_hover_text(
                lang.tr(
                    "默认用文件夹名。修改分享名称后，名称链接也会改变。取消勾选可使用随机链接。",
                ),
            )
            .changed()
        {
            f.listed = None;
        }
        options.add_space(10.);
        let mut listed = f.on_home(old);
        if options.add_enabled(f.named, Checkbox::new(&mut listed, lang.tr("在共享首页显示目录名")))
            .on_hover_text(lang.tr("同一网络内的访客可在首页看到目录名。隐藏后仍可通过链接访问，限制访问请设置密码或账号。"))
            .changed() {
            f.listed = Some(listed);
        }
    }
}
