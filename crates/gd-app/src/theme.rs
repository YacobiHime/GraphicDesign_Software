//! 配色・書体・アイコン。値は試作（prototype/style.css）と同じ。

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, OnceLock},
};

use eframe::egui::{
    self, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Painter, Pos2, Rect, Shadow, Shape, Stroke, TextStyle, Theme, Ui, Vec2,
    vec2,
};
use gd_core::kurbo::{self, BezPath, PathEl};
use gd_text::Fonts;

use crate::icons::ICONS;

/// 無彩色だけで組み、差し色は選択を示す青だけにする。絵の色の見え方を邪魔しないため。
#[derive(Clone, Copy)]
pub struct Pal {
    pub canvas: Color32,
    pub bar: Color32,
    pub panel: Color32,
    pub head: Color32,
    pub field: Color32,
    pub line: Color32,
    pub soft: Color32,
    pub hover: Color32,
    pub ink: Color32,
    pub sub: Color32,
    pub acc: Color32,
    pub accbg: Color32,
    pub accink: Color32,
}

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
const DARK: Pal = Pal {
    canvas: c(0x262626),
    bar: c(0x333333),
    panel: c(0x3b3b3b),
    head: c(0x323232),
    field: c(0x272727),
    line: c(0x232323),
    soft: c(0x4b4b4b),
    hover: c(0x4a4a4a),
    ink: c(0xececec),
    sub: c(0xbcbcbc),
    acc: c(0x3d8bf2),
    accbg: c(0x2f5f9e),
    accink: c(0xffffff),
};
const LIGHT: Pal = Pal {
    canvas: c(0xa9a9a9),
    bar: c(0xe6e6e6),
    panel: c(0xf3f3f3),
    head: c(0xdedede),
    field: c(0xffffff),
    line: c(0xc4c4c4),
    soft: c(0xd4d4d4),
    hover: c(0xdcdcdc),
    ink: c(0x1e1e1e),
    sub: c(0x555555),
    acc: c(0x1766c9),
    accbg: c(0xbcd7f8),
    accink: c(0x0b2e5c),
};
/// 一番押してほしいボタン
pub const PRIMARY: Color32 = c(0x1a6fdc);

pub fn pal(ui: &Ui) -> Pal {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install_fonts(ctx: &Context, fonts: &Fonts) {
    let mut d = FontDefinitions::default();
    let own = |f: (Arc<Vec<u8>>, u32)| FontData { index: f.1, ..FontData::from_owned(f.0.to_vec()) };
    let mut bold = d.families[&FontFamily::Proportional].clone();
    // 小さくても読みやすく、横幅が詰まりすぎないUDフォントを優先する
    if let Some(name) = ["BIZ UDPGothic", "Meiryo UI", "Yu Gothic UI", "Meiryo", "Noto Sans JP", "Noto Sans CJK JP"]
        .into_iter()
        .find(|n| fonts.family(n).is_some())
        .or(Some(fonts.default_family()))
    {
        if let Some(f) = fonts.file(name, 400) {
            d.font_data.insert("ui".into(), Arc::new(own(f)));
            d.families.values_mut().for_each(|v| v.insert(0, "ui".into()));
            bold.insert(0, "ui".into());
        }
        if let Some(f) = fonts.file(name, 700) {
            d.font_data.insert("ui-bold".into(), Arc::new(own(f)));
            bold.insert(0, "ui-bold".into());
        }
    }
    d.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(d);
}

pub fn apply(ctx: &Context, dark: bool) {
    ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
    for (theme, p) in [(Theme::Dark, DARK), (Theme::Light, LIGHT)] {
        ctx.style_mut_of(theme, |s| {
            s.text_styles = BTreeMap::from([
                (TextStyle::Body, font(13.0)),
                (TextStyle::Button, font(13.0)),
                (TextStyle::Small, font(12.0)),
                (TextStyle::Heading, self::bold(16.0)),
                (TextStyle::Monospace, FontId::monospace(12.5)),
            ]);
            s.spacing.item_spacing = vec2(7.0, 5.0);
            s.spacing.button_padding = vec2(9.0, 4.0);
            s.spacing.interact_size = vec2(30.0, 26.0);
            s.spacing.menu_margin = Margin::same(4);
            s.spacing.window_margin = Margin::ZERO;
            s.spacing.icon_width = 16.0;
            s.spacing.scroll.floating = true;
            s.interaction.tooltip_delay = 0.45;
            let v = &mut s.visuals;
            v.override_text_color = None;
            v.panel_fill = p.panel;
            v.window_fill = p.panel;
            v.window_stroke = Stroke::new(1.0, p.soft);
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(6);
            let shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) };
            (v.window_shadow, v.popup_shadow) = (shadow, shadow);
            v.extreme_bg_color = p.field;
            v.text_edit_bg_color = Some(p.field);
            v.faint_bg_color = p.head;
            v.weak_text_color = Some(p.sub);
            v.selection.bg_fill = p.accbg;
            v.selection.stroke = Stroke::new(1.0, p.accink);
            v.hyperlink_color = p.acc;
            let r = CornerRadius::same(4);
            let set = |w: &mut egui::style::WidgetVisuals, fill, ink, line| {
                (w.bg_fill, w.weak_bg_fill, w.corner_radius, w.expansion) = (fill, fill, r, 0.0);
                w.fg_stroke = Stroke::new(1.0, ink);
                w.bg_stroke = Stroke::new(1.0, line);
            };
            set(&mut v.widgets.noninteractive, p.panel, p.ink, p.soft);
            set(&mut v.widgets.inactive, p.soft, p.ink, Color32::TRANSPARENT);
            set(&mut v.widgets.hovered, p.hover, p.ink, Color32::TRANSPARENT);
            set(&mut v.widgets.active, p.accbg, p.accink, Color32::TRANSPARENT);
            set(&mut v.widgets.open, p.accbg, p.accink, Color32::TRANSPARENT);
            // チェックや入力欄の枠は、地の色と見分けられる濃さにする
            v.widgets.inactive.bg_fill = p.field;
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.soft);
        });
    }
}

type Lines = Vec<(Vec<[f32; 2]>, bool)>;

fn lines(name: &str) -> &'static Lines {
    static CACHE: OnceLock<HashMap<&'static str, Lines>> = OnceLock::new();
    let all = CACHE.get_or_init(|| {
        ICONS
            .iter()
            .map(|(name, d)| {
                let mut out: Lines = vec![];
                let path = BezPath::from_svg(d).unwrap_or_else(|e| panic!("アイコン{name}: {e}"));
                kurbo::flatten(&path, 0.04, |e| match e {
                    PathEl::MoveTo(p) => out.push((vec![[p.x as f32, p.y as f32]], false)),
                    PathEl::LineTo(p) => out.last_mut().expect("最初は必ずMoveTo").0.push([p.x as f32, p.y as f32]),
                    PathEl::ClosePath => out.last_mut().expect("最初は必ずMoveTo").1 = true,
                    _ => {}
                });
                (*name, out)
            })
            .collect()
    });
    all.get(name).unwrap_or_else(|| panic!("アイコンがない: {name}"))
}

/// `center`に、一辺`size`のアイコンを描く。
pub fn icon(p: &Painter, name: &str, center: Pos2, size: f32, color: Color32) {
    let k = size / 24.0;
    let stroke = Stroke::new((1.7 * k).max(1.0), color);
    for (pts, closed) in lines(name) {
        let pts: Vec<Pos2> = pts.iter().map(|[x, y]| center + vec2(x - 12.0, y - 12.0) * k).collect();
        p.add(if *closed { Shape::closed_line(pts, stroke) } else { Shape::line(pts, stroke) });
    }
}

/// 透明を示す市松模様。
pub fn checker(p: &Painter, r: Rect, cell: f32) {
    p.rect_filled(r, 0.0, c(0xb5b5b5));
    let (nx, ny) = ((r.width() / cell).ceil() as i32, (r.height() / cell).ceil() as i32);
    for y in 0..ny {
        for x in (y % 2..nx).step_by(2) {
            let at = r.min + Vec2::new(x as f32, y as f32) * cell;
            p.rect_filled(Rect::from_min_size(at, Vec2::splat(cell)).intersect(r), 0.0, c(0x959595));
        }
    }
}

pub fn color32(c: gd_core::Color) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
