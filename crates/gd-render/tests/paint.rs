//! グラデーションと柄の検査。

use std::sync::Arc;

use gd_core::{kurbo::Point, *};
use gd_render::Renderer;
use gd_text::Fonts;

fn page(w: u32, h: u32, fill: Fill) -> Document {
    let mut d = Document::new("画面", w, h, None);
    let id = d.new_id();
    d.screens[0].layers.push(Layer::new(id, Content::Shape(Shape { w: w as f64, h: h as f64, fill, ..Default::default() })));
    d
}
fn draw(d: &Document) -> Vec<u8> {
    let font = concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf");
    Renderer::new(Arc::new(Fonts::from_files(&[font]))).scenes(d).remove(0).flatten()
}
fn at(px: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
    px[(y * w + x) * 4..][..4].try_into().unwrap()
}
fn near(a: [u8; 4], b: [u8; 4], by: u8) {
    assert!(a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= by), "{a:?} != {b:?}");
}

#[test]
fn colors_in_the_middle_of_a_gradient() {
    let fill = Fill::ramp(&[0x000000, 0xff0000, 0x00ff00, 0xffffff].map(Color::hex));
    let px = draw(&page(4, 300, fill));
    near(at(&px, 4, 1, 0), [0, 0, 0, 255], 2);
    near(at(&px, 4, 1, 50), [128, 0, 0, 255], 2);
    near(at(&px, 4, 1, 100), [254, 1, 0, 255], 2);
    near(at(&px, 4, 1, 150), [127, 128, 0, 255], 2);
    near(at(&px, 4, 1, 299), [254, 255, 254, 255], 2);
}

#[test]
fn a_round_gradient_grows_from_the_middle() {
    let Fill::Gradient { a, b, angle, mid, .. } = Fill::grad(Color::WHITE, Color::BLACK) else { panic!() };
    let px = draw(&page(200, 100, Fill::Gradient { a, b, angle, mid, round: true }));
    near(at(&px, 200, 100, 50), [253, 253, 253, 255], 3);
    // 横長の箱では、横にも縦にも端でちょうど変わり切る
    near(at(&px, 200, 150, 50), [127, 127, 127, 255], 3);
    near(at(&px, 200, 100, 75), [126, 126, 126, 255], 3);
    near(at(&px, 200, 199, 50), [1, 1, 1, 255], 2);
    near(at(&px, 200, 0, 0), [0, 0, 0, 255], 0);
}

#[test]
fn every_tile_repeats_without_a_seam() {
    for &(name, _, tile) in TILES {
        let Fill::Pattern { a, b, angle: _, .. } = Fill::pattern(tile, Color::BLACK, Color::WHITE) else { panic!() };
        let (w, h) = (40usize, (40.0 * tile.ratio()).round() as usize);
        // 高さが画素の整数にならない柄は、横だけを比べる
        let whole = (40.0 * tile.ratio()).fract() == 0.0;
        let px = draw(&page(160, 160, Fill::Pattern { tile, a, b, size: 40.0, angle: 0.0 }));
        for (x, y) in (0..100).flat_map(|y| (0..100).map(move |x| (x, y))) {
            let y = y * (160 - h) / 100;
            near(at(&px, 160, x, y), at(&px, 160, x + w, y), 1);
            if whole {
                near(at(&px, 160, x, y), at(&px, 160, x, y + h), 1);
            }
        }
        // 全部が同じ色になっていない
        let dark = px.chunks_exact(4).filter(|p| p[0] < 128).count() as f64 / (160.0 * 160.0);
        assert!(tile.is_texture() || (0.04..0.75).contains(&dark), "{name} {dark}");
        let (low, high) = px.chunks_exact(4).fold((255, 0), |(a, b), p| (p[0].min(a), p[0].max(b)));
        assert!(high - low > 40, "{name} {low} {high}");
    }
}

#[test]
fn a_tile_grows_with_the_shape() {
    for &(name, _, tile) in TILES {
        let d = page(120, 120, Fill::pattern(tile, Color::hex(0x203060), Color::hex(0xf0e0d0)));
        let small = draw(&d);
        let mut big = page(240, 240, Fill::None);
        let mut l = d.screens[0].layers[0].clone();
        l.transform(Point::ZERO, 2.0, 0.0);
        big.screens[0].layers = vec![l];
        let big = draw(&big);
        // 倍の大きさの4画素の平均が、元の1画素と同じ
        let mut sum = 0u64;
        for (x, y) in (0..120).flat_map(|y| (0..120).map(move |x| (x, y))) {
            let p = at(&small, 120, x, y);
            for i in 0..3 {
                let q: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(dx, dy)| at(&big, 240, x * 2 + dx, y * 2 + dy)[i] as u32).sum();
                sum += (q / 4).abs_diff(p[i] as u32) as u64;
            }
        }
        let mean = sum as f64 / (120.0 * 120.0 * 3.0);
        assert!(mean < 4.0, "{name} {mean}");
    }
}

#[test]
fn a_picture_can_be_a_tile() {
    let mut d = page(40, 40, Fill::None);
    let id = d.new_id();
    let px = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [0, 0, 0, 0]].iter().flat_map(|c| (0..4).flat_map(move |_| *c)).collect::<Vec<u8>>();
    // 4×4の、横じまの絵
    d.assets.insert(id, Arc::new(Asset { name: "柄".into(), width: 4, height: 4, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }));
    *d.screens[0].layers[0].fill_mut().unwrap() = Fill::Pattern { tile: Tile::Image(id), a: Color::BLACK, b: Color::WHITE, size: 4.0, angle: 0.0 };
    let px = draw(&d);
    for y in 0..40 {
        let p = at(&px, 40, 7, y);
        // 元の画素のまま並ぶ。透明な所は透ける
        assert_eq!(p[3] == 0, y % 4 == 3, "{y} {p:?}");
        if y % 4 < 3 {
            assert!(p[y % 4] > 200, "{y} {p:?}");
        }
    }
    // 使っている絵として、保存に残る
    assert_eq!(d.used_assets().len(), 1);
}

/// 図形の見本を並べて描く。`GD_OUT`があれば、絵にして残す。
#[test]
fn every_figure_can_be_drawn() {
    let n = stock::FIGURES.len() as u32;
    let (w, h) = (8 * 110, n.div_ceil(8) * 110);
    let mut d = Document::new("画面", w, h, Some(Color::WHITE));
    for (i, f) in stock::FIGURES.iter().enumerate() {
        let mut s = f.shape();
        assert!(s.w <= 100.5 && s.h <= 100.5 && s.w.max(s.h) > 60.0, "{} {} {}", f.name, s.w, s.h);
        s.fill = Fill::Solid(Color::hex(0x2a3f86));
        let (i, at) = (i as u32, [(110.0 - s.w) / 2.0, (110.0 - s.h) / 2.0]);
        let id = d.new_id();
        let mut l = Layer::new(id, Content::Shape(s));
        l.xf = Xf::at((i % 8 * 110) as f64 + at[0], (i / 8 * 110) as f64 + at[1]);
        d.screens[0].layers.push(l);
    }
    let px = draw(&d);
    if let Some(dir) = std::env::var_os("GD_OUT") {
        image::save_buffer(std::path::Path::new(&dir).join("figures.png"), &px, w, h, image::ColorType::Rgba8).unwrap();
    }
    for (i, f) in stock::FIGURES.iter().enumerate() {
        let (x0, y0) = (i % 8 * 110, i / 8 * 110);
        let ink = (0..110).flat_map(|y| (0..110).map(move |x| (x, y))).filter(|(x, y)| at(&px, w as usize, x0 + x, y0 + y)[0] < 128).count();
        // 「細い光」は、髪の毛ほどの線
        let least = if f.name == "細い光" { 40 } else { 600 };
        assert!((least..9900).contains(&ink), "{} {ink}", f.name);
    }
    // くり抜いた所は、下が見える
    let ring = stock::FIGURES.iter().position(|f| f.name == "丸枠").unwrap();
    assert_eq!(at(&px, w as usize, ring % 8 * 110 + 55, ring / 8 * 110 + 55), [255; 4]);
}
