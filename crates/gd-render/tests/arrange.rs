//! 点検と、別の大きさへの並べ直し。

use std::sync::Arc;

use gd_core::{kurbo::Rect, *};
use gd_render::{FlawKind, Renderer};
use gd_text::Fonts;

fn renderer() -> Renderer {
    Renderer::new(Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")])))
}
fn rect(id: Id, [x, y, w, h]: [f64; 4], c: u32) -> Layer {
    let mut l = Layer::new(id, Content::Shape(Shape { kind: ShapeKind::Rect, w, h, fill: Fill::Solid(Color::hex(c)), ..Default::default() }));
    l.xf = Xf::at(x, y);
    l
}
fn words(id: Id, x: f64, y: f64, size: f64, s: &str) -> Layer {
    let mut l = Layer::new(id, Content::Text(Text { text: s.into(), font: "BIZ UDPGothic".into(), weight: 400, size, line_height: 1.25, ..Default::default() }));
    l.xf = Xf::at(x, y);
    l
}
fn picture(d: &mut Document, id: Id, n: u32, size: f64) -> Layer {
    let a = d.new_id();
    d.assets.insert(
        a,
        Arc::new(Asset {
            name: "絵".into(),
            width: n,
            height: n,
            origin: [0, 0],
            source: None,
            cut: None,
            warp: None,
            pixels: Arc::new([200, 80, 60, 255].repeat((n * n) as usize)),
        }),
    );
    let mut l = Layer::new(id, Content::Image { asset: a, nine: None });
    l.xf = Xf { sx: size / n as f64, sy: size / n as f64, ..Xf::at(200.0, 200.0) };
    l
}
fn page(w: u32, h: u32) -> Document {
    let mut d = Document::new("a", w, h, Some(Color::WHITE));
    d.next_id = 1000;
    d
}
fn kinds(r: &mut Renderer, d: &Document) -> Vec<(FlawKind, Option<Id>)> {
    r.inspect(d, d.screens[0].id).into_iter().map(|f| (f.kind, f.id)).collect()
}
fn bounds(r: &mut Renderer, d: &Document, id: Id) -> Rect {
    r.bounds(d, d.layer(id).unwrap()).unwrap()
}

#[test]
fn a_clean_page_has_no_flaws() {
    let mut d = page(1000, 1000);
    let p = picture(&mut d, 3, 500, 400.0);
    d.screens[0].layers = vec![rect(1, [0.0, 0.0, 1000.0, 1000.0], 0xeeeeee), p, words(2, 200.0, 700.0, 60.0, "はじめる")];
    assert_eq!(kinds(&mut renderer(), &d), []);
}

#[test]
fn each_flaw_is_found_and_the_move_cures_it() {
    let mut r = renderer();
    let mut d = page(1000, 1000);
    d.screens[0].layers = vec![words(1, -30.0, 300.0, 60.0, "はじめる"), words(2, 400.0, 500.0, 5.0, "はじめる")];
    let all = r.inspect(&d, d.screens[0].id);
    let out = all.iter().find(|f| f.id == Some(1)).unwrap().clone();
    assert!(matches!(out.kind, FlawKind::Out | FlawKind::Near));
    assert!(all.iter().any(|f| f.id == Some(2) && f.kind == FlawKind::Small), "{all:?}");
    d.layer_mut(1).unwrap().translate(out.by.unwrap());
    assert!(kinds(&mut r, &d).iter().all(|k| k.1 != Some(1)));

    // 引き伸ばした絵
    let p = picture(&mut d, 3, 50, 600.0);
    d.screens[0].layers = vec![p];
    assert_eq!(kinds(&mut r, &d), [(FlawKind::Coarse, Some(3))]);

    // 塗り足しに届かない背景と、印刷で透明な所
    d.screens[0].print = Some(Print { dpi: 254.0, bleed: 3.0, spine: 0.0 });
    d.screens[0].layers = vec![rect(4, [30.0, 30.0, 940.0, 940.0], 0x3366aa)];
    assert!(kinds(&mut r, &d).contains(&(FlawKind::Short, Some(4))));
    d.screens[0].background = None;
    assert!(kinds(&mut r, &d).iter().any(|k| k.0 == FlawKind::Clear));
}

#[test]
fn a_page_is_laid_out_again_in_any_size() {
    let mut r = renderer();
    let mut d = page(1080, 1080);
    let p = picture(&mut d, 3, 500, 500.0);
    d.screens[0].layers = vec![
        rect(1, [0.0, 0.0, 1080.0, 1080.0], 0x224488),
        rect(2, [0.0, 900.0, 1080.0, 180.0], 0xffcc00),
        p,
        rect(5, [300.0, 760.0, 480.0, 100.0], 0xffffff),
        words(4, 340.0, 780.0, 50.0, "はじめる"),
    ];
    let from = d.screens[0].id;
    for (w, h) in [(1080, 1350), (1920, 1080), (1500, 500), (500, 1500), (270, 270)] {
        let mut d = d.clone();
        let to = Screen { id: d.new_id(), name: "別".into(), pos: [2000, 0], width: w, height: h, layers: vec![], ..d.screens[0].clone() };
        r.refit(&mut d, from, to).unwrap();
        assert_eq!(d.screens.len(), 2);
        let ids: Vec<Id> = d.screens[1].layers.iter().map(|l| l.id).collect();
        assert_eq!(ids.len(), 5);
        let b: Vec<Rect> = ids.iter().map(|&i| bounds(&mut r, &d, i)).collect();
        let (fw, fh) = (w as f64, h as f64);
        // 背景は画面いっぱい、下の帯は下の端のまま
        assert!(b[0].x0 <= 0.5 && b[0].y0 <= 0.5 && b[0].x1 >= fw - 0.5 && b[0].y1 >= fh - 0.5, "{w}x{h} {:?}", b[0]);
        assert!(b[1].x0 <= 0.5 && b[1].x1 >= fw - 0.5 && (b[1].y1 - fh).abs() < 1.0, "{w}x{h} {:?}", b[1]);
        // 絵は縦横の比が変わらず、画面に収まる
        assert!((b[2].width() / b[2].height() - 1.0).abs() < 0.01, "{w}x{h} {:?}", b[2]);
        for q in &b[2..] {
            assert!(q.x0 >= -1.0 && q.y0 >= -1.0 && q.x1 <= fw + 1.0 && q.y1 <= fh + 1.0, "{w}x{h} {q:?}");
        }
        // ボタンの文字は、ボタンの上に乗ったまま
        let c = b[4].center();
        assert!(b[3].contains(c), "{w}x{h} {:?} {:?}", b[3], b[4]);
    }
}

/// 左にそろえた文字は、長さが違っても、そろったままになる。
#[test]
fn a_shared_edge_stays_shared() {
    let mut r = renderer();
    let mut d = page(1000, 1400);
    d.screens[0].layers =
        vec![rect(1, [80.0, 1000.0, 700.0, 60.0], 0), rect(2, [80.0, 1200.0, 120.0, 60.0], 0), rect(3, [800.0, 1200.0, 120.0, 60.0], 0), rect(4, [300.0, 200.0, 400.0, 60.0], 0)];
    let (from, id) = (d.screens[0].id, d.new_id());
    let to = Screen { id, pos: [2000, 0], width: 1920, height: 1080, layers: vec![], ..d.screens[0].clone() };
    r.refit(&mut d, from, to).unwrap();
    let ids: Vec<Id> = d.screens[1].layers.iter().map(|l| l.id).collect();
    let b: Vec<Rect> = ids.iter().map(|&i| bounds(&mut r, &d, i)).collect();
    assert!((b[0].x0 - b[1].x0).abs() <= 1.0, "{b:?}");
    assert!((b[1].x0 - (1920.0 - b[2].x1)).abs() <= 1.0 && (b[3].center().x - 960.0).abs() <= 1.0, "{b:?}");
}

/// 横長の枠に入れ直した人物は、顔が残る。
#[test]
fn a_face_stays_in_the_frame() {
    let mut d = page(600, 900);
    let a = d.new_id();
    let px: Vec<u8> = (0..300 * 450)
        .flat_map(|i| {
            let (x, y) = ((i % 300) as f64 - 150.0, (i / 300) as f64);
            if x.hypot(y - 90.0) < 50.0 || (x.abs() < 25.0 && y > 130.0) || (x.abs() < 115.0 && y > 155.0) { [200, 60, 60, 255] } else { [0; 4] }
        })
        .collect();
    d.assets.insert(a, Arc::new(Asset { name: "人".into(), width: 300, height: 450, origin: [0, 0], source: None, cut: None, warp: None, pixels: Arc::new(px) }));
    let slot = d.new_slot(Shape { kind: ShapeKind::Rect, w: 600.0, h: 900.0, fill: Fill::Solid(Color::WHITE), ..Default::default() }, Xf::default());
    let id = slot.id;
    d.screens[0].layers.push(slot);
    d.fill_slot(id, a);
    let (from, to) = (d.screens[0].id, d.new_id());
    let to = Screen { id: to, pos: [2000, 0], width: 1600, height: 600, layers: vec![], ..d.screens[0].clone() };
    renderer().refit(&mut d, from, to).unwrap();
    let p = d.screens[1].layers[0].slot_picture().unwrap();
    let (top, k) = (p.xf.y, p.xf.sy);
    assert!(top + 60.0 * k > 0.0 && top + 130.0 * k < 600.0 && top + 450.0 * k >= 599.0, "{top} {k}");
}
