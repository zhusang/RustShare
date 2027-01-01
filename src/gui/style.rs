use crate::language::Language;
use eframe::egui::*;
pub const BG: Color32 = rgb(244, 247, 249);
pub const INK: Color32 = rgb(23, 41, 66);
pub const GRAY: Color32 = rgb(97, 115, 138);
pub const LINE: Color32 = rgb(222, 230, 236);
pub const TEAL: Color32 = rgb(6, 124, 111);
pub const MINT: Color32 = rgb(223, 245, 239);
pub const BLUE: Color32 = rgb(65, 101, 192);
pub const SKY: Color32 = rgb(232, 239, 255);
pub const GOLD: Color32 = rgb(181, 107, 20);
pub const SAND: Color32 = rgb(255, 241, 218);
pub const RED: Color32 = rgb(191, 67, 55);
pub const W: Color32 = Color32::WHITE;
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub fn area(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
#[cfg(target_os = "macos")]
fn mac_fonts(fonts: &mut FontDefinitions, bold: FontFamily) {
    // Collections contain several weights and languages. Select a face with
    // the desired glyph instead of assuming that the first is suitable.
    for (sample, choices) in [
        ('한', &["AppleSDGothicNeo.ttc", "AppleGothic.ttf"][..]),
        (
            'あ',
            &["ヒラギノ角ゴシック W3.ttc", "Hiragino Sans GB.ttc"][..],
        ),
        (
            '简',
            &["PingFang.ttc", "STHeiti Light.ttc", "Hiragino Sans GB.ttc"][..],
        ),
    ] {
        for file in choices {
            let Ok(bytes) = std::fs::read(std::path::Path::new("/System/Library/Fonts").join(file))
            else {
                continue;
            };
            let faces: Vec<_> = (0..ttf_parser::fonts_in_collection(&bytes).unwrap_or(1))
                .filter_map(|index| {
                    let face = ttf_parser::Face::parse(&bytes, index).ok()?;
                    face.glyph_index(sample)?;
                    Some((index, face.weight().to_number()))
                })
                .collect();
            if faces.is_empty() {
                continue;
            }
            for (family, weight) in [(FontFamily::Proportional, 400), (bold.clone(), 600)] {
                let &(index, _) = faces
                    .iter()
                    .min_by_key(|(_, w)| w.abs_diff(weight))
                    .unwrap();
                let key = format!("{file}-{index}");
                fonts.font_data.entry(key.clone()).or_insert_with(|| {
                    let mut face = FontData::from_owned(bytes.clone());
                    face.index = index;
                    face.into()
                });
                fonts.families.get_mut(&family).unwrap().insert(0, key);
            }
            break;
        }
    }
}

#[cfg(windows)]
fn windows_fonts(fonts: &mut FontDefinitions, bold: FontFamily) {
    use std::{path::PathBuf, sync::LazyLock};

    // epaint clones owned font buffers when it creates its font faces. Borrow
    // one process-wide copy of each system font, including across DPI changes.
    struct Face {
        name: &'static str,
        bytes: Vec<u8>,
    }
    static FACES: LazyLock<[Vec<Face>; 2]> = LazyLock::new(|| {
        let root =
            PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
        [
            ["msyh.ttc", "malgun.ttf", "YuGothM.ttc"],
            ["msyhbd.ttc", "malgunbd.ttf", "YuGothB.ttc"],
        ]
        .map(|files| {
            files
                .into_iter()
                .zip(["simsun.ttc", "gulim.ttc", "msgothic.ttc"])
                .filter_map(|(name, fallback)| {
                    let bytes = std::fs::read(root.join(name))
                        .or_else(|_| std::fs::read(root.join(fallback)))
                        .ok()?;
                    Some(Face { name, bytes })
                })
                .collect()
        })
    });
    for (family, faces) in [FontFamily::Proportional, bold]
        .into_iter()
        .zip(FACES.iter())
    {
        for face in faces.iter().rev() {
            fonts
                .font_data
                .insert(face.name.into(), FontData::from_static(&face.bytes).into());
            fonts
                .families
                .get_mut(&family)
                .unwrap()
                .insert(0, face.name.into());
        }
    }
}

pub fn init(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let bold = FontFamily::Name("bold".into());
    let icons = FontFamily::Name("icons".into());
    fonts.font_data.insert(
        "glyphs".into(),
        egui_phosphor::Variant::Regular.font_data().into(),
    );
    fonts.families.insert(icons, vec!["glyphs".into()]);
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(bold.clone(), fallback);
    // Keep all four language names and mixed-script file names readable.
    #[cfg(windows)]
    windows_fonts(&mut fonts, bold);
    #[cfg(target_os = "macos")]
    mac_fonts(&mut fonts, bold);
    ctx.set_fonts(fonts);
    ctx.set_theme(ThemePreference::Light);
    ctx.all_styles_mut(|s| {
        s.visuals = Visuals::light();
        s.spacing.item_spacing = vec2(8., 7.);
        s.spacing.interact_size = vec2(40., 34.);
        s.spacing.button_padding = vec2(10., 7.);
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.visuals.override_text_color = Some(INK);
        s.visuals.panel_fill = BG;
        s.visuals.extreme_bg_color = W;
        s.visuals.selection.bg_fill = MINT;
        s.visuals.selection.stroke = Stroke::new(1_f32, TEAL);
        s.visuals.widgets.inactive.weak_bg_fill = BG;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, LINE);
        s.visuals.widgets.hovered.weak_bg_fill = MINT;
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, TEAL);
        s.visuals.widgets.active.bg_stroke = Stroke::new(1_f32, TEAL);
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.active,
        ] {
            w.corner_radius = 7.into();
        }
    })
}
pub fn card(ui: &Ui, r: Rect, radius: u8, color: Color32, edge: Color32) {
    ui.painter().rect(
        r,
        radius,
        color,
        Stroke::new(1_f32, edge),
        StrokeKind::Inside,
    );
}
pub fn line(ui: &Ui, x: f32, y: f32, width: f32) {
    ui.painter()
        .hline(x..=x + width, y, Stroke::new(1_f32, LINE));
}
fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name("bold".into()))
    } else {
        FontId::proportional(size)
    }
}
pub fn text(ui: &Ui, x: f32, y: f32, s: &str, size: f32, c: Color32) {
    ui.painter()
        .text(pos2(x, y), Align2::LEFT_CENTER, s, font(size, false), c);
}
pub fn heading(ui: &Ui, x: f32, y: f32, s: &str, size: f32, c: Color32) -> Rect {
    ui.painter()
        .text(pos2(x, y), Align2::LEFT_CENTER, s, font(size, true), c)
}
pub fn center(ui: &Ui, p: Pos2, s: &str, size: f32, c: Color32, strong: bool) {
    ui.painter()
        .text(p, Align2::CENTER_CENTER, s, font(size, strong), c);
}
pub fn fit(ui: &Ui, pos: Pos2, width: f32, s: &str, size: f32, c: Color32, strong: bool) {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(s.into(), font(size, strong), c);
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(pos - vec2(0., galley.size().y / 2.), galley, c);
}
pub fn icon(ui: &Ui, p: Pos2, glyph: &str, size: f32, c: Color32) {
    ui.painter().text(
        p,
        Align2::CENTER_CENTER,
        glyph,
        FontId::new(size, FontFamily::Name("icons".into())),
        c,
    );
}
pub fn hit(ui: &mut Ui, r: Rect, id: &str) -> Response {
    ui.interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn tool(ui: &mut Ui, r: Rect, glyph: &str, tip: &str, color: Color32) -> bool {
    let resp = hit(ui, r, tip).on_hover_text(tip);
    if resp.hovered() {
        card(
            ui,
            r,
            8,
            if color == RED { rgb(255, 234, 230) } else { BG },
            Color32::TRANSPARENT,
        )
    }
    icon(
        ui,
        r.center(),
        glyph,
        20.,
        if resp.hovered() && color == GRAY {
            INK
        } else {
            color
        },
    );
    resp.clicked()
}
pub fn btn(ui: &mut Ui, r: Rect, glyph: &str, title: &str, fill: Color32, fg: Color32) -> bool {
    let resp = hit(ui, r, title);
    let base = if fill == W {
        BG
    } else {
        fill.gamma_multiply(0.91)
    };
    card(
        ui,
        r,
        9,
        if resp.hovered() { base } else { fill },
        if fill == W {
            LINE
        } else {
            Color32::TRANSPARENT
        },
    );
    let p = r.center();
    let natural = ui
        .painter()
        .layout_no_wrap(title.to_owned(), font(14., true), fg)
        .size()
        .x;
    let room = r.width() - if glyph.is_empty() { 10. } else { 34. };
    let size = (14. * room / natural.max(1.)).clamp(11., 14.);
    let mid = if glyph.is_empty() {
        p
    } else {
        let w = natural * size / 14.;
        icon(ui, p - vec2(w / 2. + 4., 0.), glyph, 18., fg);
        p + vec2(12., 0.)
    };
    center(ui, mid, title, size, fg, true);
    resp.clicked()
}
pub fn input(
    ui: &mut Ui,
    id: &str,
    r: Rect,
    val: &mut String,
    placeholder: &str,
    password: bool,
) -> Response {
    let field = text_field(id, r, val, placeholder)
        .password(password)
        .char_limit(128);
    ui.place(r, field)
}
pub fn text_field<'a>(id: &str, r: Rect, val: &'a mut String, placeholder: &str) -> TextEdit<'a> {
    TextEdit::singleline(val)
        .id_salt(id)
        .margin(Margin::symmetric(10, 7))
        .desired_width(r.width() - 20.)
        .font(FontId::proportional(14.))
        .hint_text(placeholder)
}
pub fn pick(ui: &mut Ui, r: Rect, id: &str, label: &str, inner: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(UiBuilder::new().max_rect(r));
    ComboBox::from_id_salt(id)
        .selected_text(label)
        .width(r.width())
        .show_ui(&mut child, inner);
}
pub fn clock(t: u64, fmt: &str) -> String {
    chrono::DateTime::from_timestamp(t as i64, 0)
        .map(|d| d.with_timezone(&chrono::Local).format(fmt).to_string())
        .unwrap_or_default()
}
pub fn lifetime(t: u64, lang: Language) -> String {
    if t == 0 {
        lang.tr("长期有效").into()
    } else {
        lang.with("{} 到期", clock(t, "%m-%d %H:%M"))
    }
}
