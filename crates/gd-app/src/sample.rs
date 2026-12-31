//! 練習用の作品。絵のファイルを使わず、図形と文字だけで組み立てる。

use gd_core::{kurbo::Point, *};

fn shape(d: &mut Document, name: &str, kind: ShapeKind, at: [f64; 4], fill: Fill) -> Layer {
    let mut l = Layer::new(d.new_id(), Content::Shape(Shape { kind, w: at[2], h: at[3], radius: 0.0, fill, ..Default::default() }));
    l.name = name.into();
    l.xf = Xf::at(at[0], at[1]);
    l
}
fn text(d: &mut Document, font: &str, s: &str, at: [f64; 2], size: f64, fill: Fill) -> Layer {
    let t = Text { text: s.into(), font: font.into(), weight: 700, size, fill, align: Align::Start, vertical: false, line_height: 1.2, spacing: 0.02, ..Default::default() };
    let mut l = Layer::new(d.new_id(), Content::Text(t));
    l.xf = Xf::at(at[0], at[1]);
    l
}
fn folder(d: &mut Document, name: &str, children: Vec<Layer>, open: bool) -> Layer {
    let mut l = Layer::new(d.new_id(), Content::Folder(Folder { open, ..Folder::new(children) }));
    l.name = name.into();
    l
}
const fn solid(v: u32) -> Fill {
    Fill::Solid(Color::hex(v))
}
const fn grad(a: u32, b: u32) -> Fill {
    Fill::Gradient { a: Color::hex(a), b: Color::hex(b), angle: 0.0, mid: Stops::NONE, round: false }
}

pub fn practice(font: &str) -> Document {
    use ShapeKind::*;
    let mut doc = Document::new("タイトル画面", 1280, 720, Some(Color::hex(0x10153f)));
    let d = &mut doc;

    let sky = shape(d, "空", Rect, [0.0, 0.0, 1280.0, 720.0], grad(0x10153f, 0x8a6bb8));
    let stars = (0..46)
        .map(|i| {
            let (x, y, r) = ((i * 397 % 1270) as f64, (i * 211 % 400) as f64, 2.0 + (i % 4) as f64);
            let mut l = shape(d, "", Ellipse, [x, y, r, r], solid(0xffffff));
            l.opacity = 0.35 + (i % 4) as f64 * 0.18;
            l
        })
        .collect();
    let stars = folder(d, "星", stars, false);
    let mut moon = shape(d, "月", Ellipse, [830.0, 90.0, 250.0, 250.0], grad(0xfff8dc, 0xffe6a6));
    moon.effects.glow = Some(Glow { color: Color::hex(0xfff0b8), blur: 70.0 });
    let far = shape(d, "遠くの丘", Ellipse, [-260.0, 500.0, 1100.0, 520.0], solid(0x35357c));
    let near = shape(d, "近くの丘", Ellipse, [420.0, 560.0, 1300.0, 520.0], solid(0x171b4d));
    let mut back = folder(d, "背景", vec![sky, stars, moon, far, near], false);
    back.locked = true;

    let mut logo = text(d, font, "月夜の\n魔法使い", [86.0, 56.0], 122.0, solid(0xffffff));
    logo.effects = (STYLES[2].effects)(1.5);
    if let (Some(f), Some(to)) = (logo.fill_mut(), STYLES[2].fill) {
        *f = to;
    }

    let mut buttons = vec![];
    for (i, (s, file)) in [("はじめる", "btn_start"), ("つづきから", "btn_continue"), ("設定", "btn_settings")].into_iter().enumerate() {
        let y = 424.0 + i as f64 * 88.0;
        let mut b = shape(d, "ボタン", Rect, [100.0, y, 330.0, 70.0], grad(0x4f68e0, 0x232a86));
        if let Content::Shape(s) = &mut b.content {
            s.radius = 35.0;
        }
        b.effects.strokes = vec![Stroke { color: Color::hex(0xffd978), width: 4.0, corner: Corner::Round }];
        b.effects.shadow = Some(Shadow { color: Color::hex(0x05071f), opacity: 0.6, dx: 0.0, dy: 5.0, blur: 6.0 });
        let mut t = text(d, font, s, [265.0, y + 13.0], 36.0, solid(0xffffff));
        if let Content::Text(t) = &mut t.content {
            t.align = Align::Center;
        }
        t.effects.strokes = vec![Stroke { color: Color::hex(0x1b2057), width: 3.0, corner: Corner::Round }];
        let mut b = folder(d, "", vec![b, t], false);
        if let Content::Folder(f) = &mut b.content {
            f.part = Some(Part { states: Some(States::default()), ..Default::default() });
        }
        (b.blend, b.export) = (BlendMode::Normal, Some(file.into()));
        buttons.push(b);
    }
    let mut star = shape(d, "星の飾り", Star, [1010.0, 400.0, 130.0, 130.0], grad(0xfff3a8, 0xffc53d));
    star.effects.glow = Some(Glow { color: Color::hex(0xffe27a), blur: 26.0 });
    star.transform(Point::new(1075.0, 465.0), 1.0, 14.0);
    let mut ver = text(d, font, "Ver. 1.0.0", [1130.0, 672.0], 20.0, solid(0xffffff));
    ver.opacity = 0.8;

    let list = &mut d.screens[0].layers;
    list.push(back);
    list.push(star);
    list.push(logo);
    let ids: Vec<Id> = buttons.iter().map(|b| b.id).collect();
    list.extend(buttons);
    list.push(ver);
    // 3つのボタンは、1つ直すと全部変わる
    for i in 1..ids.len() {
        d.link_to(ids[i], ids[0], kurbo::Vec2::new(0.0, i as f64 * 88.0));
    }
    doc
}
