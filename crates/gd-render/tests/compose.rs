use std::sync::Arc;

use gd_core::*;
use gd_render::{Raster, Renderer, Scene, TILE};
use gd_text::Fonts;

struct Bench {
    doc: Document,
    r: Renderer,
}

impl Bench {
    fn new(w: u32, h: u32, bg: Option<Color>) -> Self {
        let font = concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf");
        Bench { doc: Document::new("画面", w, h, bg), r: Renderer::new(Arc::new(Fonts::from_files(&[font]))) }
    }
    fn image(&mut self, w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> &mut Layer {
        let px: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| f(x, y)).collect();
        let a = self.doc.new_id();
        let asset = Asset { name: "絵".into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) };
        self.doc.assets.insert(a, Arc::new(asset));
        self.push(Content::Image { asset: a, nine: None })
    }
    fn solid(&mut self, c: [u8; 4]) -> &mut Layer {
        let (w, h) = (self.doc.screens[0].width, self.doc.screens[0].height);
        self.image(w, h, |_, _| c)
    }
    fn push(&mut self, c: Content) -> &mut Layer {
        let id = self.doc.new_id();
        self.doc.screens[0].layers.push(Layer::new(id, c));
        self.doc.screens[0].layers.last_mut().unwrap()
    }
    fn scene(&mut self) -> Scene {
        self.r.scenes(&self.doc).remove(0)
    }
    fn at(&mut self, x: usize, y: usize) -> [u8; 4] {
        let w = self.doc.screens[0].width as usize;
        let px = self.scene().flatten();
        px[(y * w + x) * 4..][..4].try_into().unwrap()
    }
}

fn near(a: [u8; 4], b: [u8; 4]) {
    assert!(a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 1), "{a:?} != {b:?}");
}

#[test]
fn blend_values() {
    // 下 (200,100,50)、上 (100,200,50) の計算結果
    let cases: &[(BlendMode, [u8; 3])] = &[
        (BlendMode::Normal, [100, 200, 50]),
        (BlendMode::Multiply, [78, 78, 10]),
        (BlendMode::Screen, [222, 222, 90]),
        (BlendMode::Overlay, [188, 157, 20]),
        (BlendMode::LinearDodge, [255, 255, 100]),
        (BlendMode::LinearBurn, [45, 45, 0]),
        (BlendMode::LinearLight, [145, 245, 0]),
        (BlendMode::ColorDodge, [255, 255, 62]),
        (BlendMode::ColorBurn, [115, 57, 0]),
        (BlendMode::Darken, [100, 100, 50]),
        (BlendMode::Lighten, [200, 200, 50]),
        (BlendMode::Difference, [100, 100, 0]),
        (BlendMode::Subtract, [100, 0, 0]),
        (BlendMode::HardMix, [255, 255, 0]),
    ];
    for &(mode, [r, g, b]) in cases {
        let mut t = Bench::new(2, 2, Some(Color::rgb(200, 100, 50)));
        t.solid([100, 200, 50, 255]).blend = mode;
        let got = t.at(0, 0);
        assert!(got.iter().zip([r, g, b, 255]).all(|(a, b)| a.abs_diff(b) <= 1), "{mode:?}: {got:?}");
    }
}

#[test]
fn every_mode_keeps_the_backdrop_when_transparent() {
    for &mode in BlendMode::ALL {
        for ps in [false, true] {
            let mut t = Bench::new(2, 2, Some(Color::rgb(200, 100, 50)));
            let l = t.solid([10, 250, 90, 0]);
            (l.blend, l.ps_alpha) = (mode, ps);
            assert_eq!(t.at(1, 1), [200, 100, 50, 255], "{mode:?}");
            // 下に何もなければ、元の色がそのまま見える
            let mut t = Bench::new(2, 2, None);
            let l = t.solid([10, 250, 90, 255]);
            (l.blend, l.ps_alpha) = (mode, ps);
            near(t.at(1, 1), [10, 250, 90, 255]);
        }
    }
}

#[test]
fn sai_opacity_scales_the_effect() {
    // 発光を50%にすると、半分の明るさを足す。飽和した所を半分混ぜるのではない
    let mut t = Bench::new(2, 2, Some(Color::rgb(200, 100, 0)));
    let l = t.solid([200, 200, 200, 255]);
    (l.blend, l.opacity) = (BlendMode::LinearDodge, 0.5);
    near(t.at(0, 0), [255, 200, 100, 255]);
    let l = &mut t.doc.screens[0].layers[0];
    l.ps_alpha = true;
    near(t.at(0, 0), [228, 178, 100, 255]);
}

#[test]
fn normal_alpha_over_transparent() {
    let mut t = Bench::new(1, 1, None);
    t.solid([255, 0, 0, 128]);
    t.solid([0, 0, 255, 128]);
    near(t.at(0, 0), [85, 0, 170, 192]);
}

#[test]
fn clipping_stays_inside_the_base() {
    let mut t = Bench::new(4, 1, None);
    t.image(2, 1, |x, _| [255, 255, 255, if x == 0 { 255 } else { 128 }]);
    let top = t.solid([255, 0, 0, 255]);
    (top.clip, top.blend) = (true, BlendMode::Multiply);
    near(t.at(0, 0), [255, 0, 0, 255]);
    near(t.at(1, 0), [255, 0, 0, 128]);
    assert_eq!(t.at(2, 0)[3], 0, "下地の外には出ない");
    t.doc.screens[0].layers[0].visible = false;
    assert_eq!(t.at(0, 0)[3], 0, "下地を隠すと、クリッピングも隠れる");
}

#[test]
fn folders_pass_through_or_isolate() {
    let mut t = Bench::new(1, 1, Some(Color::rgb(200, 100, 50)));
    let id = t.solid([128, 128, 128, 255]).id;
    t.doc.layer_mut(id).unwrap().blend = BlendMode::Multiply;
    let g = t.doc.group(&[id]).unwrap();
    near(t.at(0, 0), [100, 50, 25, 255]);
    t.doc.layer_mut(g).unwrap().opacity = 0.5;
    near(t.at(0, 0), [150, 75, 38, 255]);
    // 通常のフォルダは中だけで合成するので、乗算が下に効かない
    let f = t.doc.layer_mut(g).unwrap();
    (f.opacity, f.blend) = (1.0, BlendMode::Normal);
    near(t.at(0, 0), [128, 128, 128, 255]);
}

#[test]
fn tiles_match_the_exported_picture() {
    let mut t = Bench::new(600, 300, Some(Color::rgb(30, 40, 90)));
    t.image(500, 280, |x, y| [x as u8, y as u8, 90, (x + y) as u8]).xf = Xf { rot: 12.0, sx: 0.7, sy: 1.1, ..Xf::at(60.3, -10.7) };
    let l = t.push(Content::Text(sample_text()));
    (l.xf, l.effects) = (Xf::at(120.0, 60.0), (STYLES[2].effects)(1.0));
    let s = t.scene();
    let whole = s.flatten();
    for (tx, ty) in [(0, 0), (1, 0), (2, 1)] {
        let (px, w, h) = s.tile(0, tx, ty);
        for y in 0..h {
            let from = ((ty * TILE) as usize + y) * 600 + (tx * TILE) as usize;
            assert_eq!(px[y * w * 4..][..w * 4], whole[from * 4..][..w * 4], "{tx},{ty} の {y} 行目");
        }
    }
}

fn sample_text() -> Text {
    Text {
        text: "月夜の\n魔法使い".into(),
        font: "BIZ UDPGothic".into(),
        weight: 400,
        size: 80.0,
        fill: Fill::Gradient { a: Color::WHITE, b: Color::hex(0xffe08a), angle: 0.0, mid: Stops::NONE, round: false },
        align: Align::Start,
        vertical: false,
        line_height: 1.2,
        spacing: 0.0,
        ..Default::default()
    }
}

#[test]
fn only_the_moved_area_is_reported() {
    let mut t = Bench::new(400, 400, Some(Color::WHITE));
    t.solid([1, 2, 3, 255]);
    let a = t.image(10, 10, |_, _| [255, 0, 0, 255]).id;
    let b = t.image(10, 10, |_, _| [0, 255, 0, 255]).id;
    t.doc.layer_mut(b).unwrap().xf = Xf::at(300.0, 300.0);
    let s0 = t.scene();
    assert_eq!(t.scene().changed(&s0), None);
    t.doc.layer_mut(a).unwrap().xf = Xf::at(20.0, 5.0);
    let s1 = t.scene();
    assert_eq!(s1.changed(&s0), Some([0, 0, 30, 15]));
    t.doc.move_layer(a, b, MoveTo::Above);
    assert_eq!(t.scene().changed(&s1), Some([20, 5, 310, 310]));
    t.doc.layer_mut(b).unwrap().visible = false;
    let s2 = t.scene();
    t.doc.remove(b);
    assert_eq!(t.scene().changed(&s2), Some([300, 300, 310, 310]));
}

#[test]
fn image_is_not_blurred_when_moved_by_a_fraction() {
    let mut t = Bench::new(8, 1, None);
    t.image(4, 1, |x, _| if x % 2 == 0 { [255, 255, 255, 255] } else { [0, 0, 0, 255] }).xf = Xf::at(1.4, 0.0);
    let v: Vec<u8> = (0..8).map(|x| t.at(x, 0)[0]).collect();
    assert_eq!(v, [0, 255, 0, 255, 0, 0, 0, 0]);
}

#[test]
fn strokes_grow_outward_in_order() {
    let red = Color::rgb(255, 0, 0);
    let blue = Color::rgb(0, 0, 255);
    let st = |color, width| Stroke { color, width, corner: Corner::Round };
    let shape = Shape { kind: ShapeKind::Rect, w: 20.0, h: 20.0, radius: 0.0, fill: Fill::Solid(Color::WHITE), ..Default::default() };
    let check = |t: &mut Bench| {
        let row: Vec<[u8; 4]> = (0..60).map(|x| t.at(x, 30)).collect();
        assert_eq!(row[14][3], 0);
        assert_eq!((row[15], row[17]), ([0, 0, 255, 255], [0, 0, 255, 255]), "外側が2本目");
        assert_eq!((row[18], row[19]), ([255, 0, 0, 255], [255, 0, 0, 255]), "内側が1本目");
        assert_eq!((row[20], row[39], row[40]), ([255; 4], [255; 4], [255, 0, 0, 255]));
    };
    // 図形（輪郭から作る）と絵（アルファから作る）で、同じ幅になる
    let mut t = Bench::new(60, 60, None);
    let l = t.push(Content::Shape(shape.clone()));
    (l.xf, l.effects.strokes) = (Xf::at(20.0, 20.0), vec![st(red, 2.0), st(blue, 3.0)]);
    check(&mut t);
    let mut t = Bench::new(60, 60, None);
    let l = t.image(20, 20, |_, _| [255; 4]);
    (l.xf, l.effects.strokes) = (Xf::at(20.0, 20.0), vec![st(red, 2.0), st(blue, 3.0)]);
    check(&mut t);
    // 塗りなしなら、縁取りだけが残る
    let mut t = Bench::new(60, 60, None);
    let l = t.push(Content::Shape(Shape { fill: Fill::None, ..shape }));
    (l.xf, l.effects.strokes) = (Xf::at(20.0, 20.0), vec![st(red, 2.0)]);
    assert_eq!((t.at(30, 30)[3], t.at(19, 30)), (0, [255, 0, 0, 255]));
}

#[test]
fn shadow_is_offset_and_soft() {
    let mut t = Bench::new(80, 80, None);
    let l = t.push(Content::Shape(Shape { kind: ShapeKind::Rect, w: 20.0, h: 20.0, radius: 0.0, fill: Fill::Solid(Color::WHITE), ..Default::default() }));
    l.xf = Xf::at(30.0, 30.0);
    l.effects.shadow = Some(Shadow { color: Color::BLACK, opacity: 0.5, dx: 0.0, dy: 10.0, blur: 0.0 });
    near(t.at(40, 55), [0, 0, 0, 128]);
    assert_eq!(t.at(40, 61)[3], 0);
    t.doc.screens[0].layers[0].effects.shadow.as_mut().unwrap().blur = 10.0;
    let edge = t.at(40, 60)[3];
    assert!((40..90).contains(&edge), "ぼかした縁は半分ほどの濃さ: {edge}");
}

#[test]
fn scaled_and_adjusted_pictures() {
    let mut t = Bench::new(40, 40, None);
    let l = t.image(80, 80, |_, _| [100, 50, 200, 255]);
    l.xf = Xf { sx: 0.25, sy: 0.25, ..Xf::at(10.0, 10.0) };
    near(t.at(20, 20), [100, 50, 200, 255]);
    assert_eq!((t.at(9, 20)[3], t.at(30, 20)[3]), (0, 0));
    t.doc.screens[0].layers[0].effects.adjust = Adjust { saturation: 0.0, ..Default::default() };
    let c = t.at(20, 20);
    assert!(c[0].abs_diff(c[1]) <= 1 && c[1].abs_diff(c[2]) <= 1, "{c:?}");
}

#[test]
fn small_versions_ignore_transparent_colors() {
    let r = Raster::new(4, 4, (0..16).flat_map(|i| if i % 4 < 2 { [255, 0, 0, 255] } else { [0, 255, 0, 0] }).collect());
    let t = r.thumbnail(1, 1);
    assert_eq!((t[0], t[1]), (255, 0));
    assert!(t[3].abs_diff(128) <= 1);
}

#[test]
fn hit_ignores_transparent_pixels() {
    let mut t = Bench::new(100, 100, None);
    let id = t.image(20, 20, |x, _| [0, 0, 0, if x < 10 { 255 } else { 0 }]).id;
    t.doc.layer_mut(id).unwrap().xf = Xf::at(50.0, 50.0);
    t.scene();
    let l = t.doc.layer(id).unwrap().clone();
    assert!(t.r.hit(&t.doc, &l, (55.0, 55.0).into()));
    assert!(!t.r.hit(&t.doc, &l, (65.0, 55.0).into()));
    assert!(!t.r.hit(&t.doc, &l, (10.0, 10.0).into()));
}

#[test]
fn part_states_change_the_whole_part() {
    let mut b = Bench::new(40, 40, Some(Color::WHITE));
    let id = b.image(10, 10, |_, _| [200, 100, 50, 255]).id;
    let part = b.doc.make_part(&[id]).unwrap();
    let set = |b: &mut Bench, s| {
        let p = b.doc.layer_mut(part).unwrap().part_mut().unwrap();
        p.states = Some(States::default());
        p.state = s;
    };
    let before = b.scene();
    assert_eq!(b.at(5, 2), [200, 100, 50, 255]);
    set(&mut b, State::Normal);
    assert_eq!(b.scene().changed(&before), None);

    set(&mut b, State::Press);
    // 4画素下がって、暗くなる
    assert_eq!(b.at(5, 2), [255, 255, 255, 255]);
    let p = b.at(5, 12);
    assert_eq!(p, [164, 82, 41, 255]);
    let area = b.scene().changed(&before).unwrap();
    assert!(area[1] <= 0 && area[3] >= 14, "{area:?}");
    assert_eq!(b.scene().bounds(), Some([0, 4, 10, 14]));

    set(&mut b, State::Off);
    // 灰色になって、下が透ける
    let p = b.at(5, 5);
    assert!(p[0] == p[1] && p[1] == p[2] && p[0] > 160, "{p:?}");
}

#[test]
fn nine_patch_keeps_corners() {
    // 角が赤、辺が緑、中が青
    let px: Vec<u8> = (0..12u32)
        .flat_map(|y| (0..12u32).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let (ex, ey) = (!(4..8).contains(&x), !(4..8).contains(&y));
            if ex && ey {
                [255, 0, 0, 255]
            } else if ex || ey {
                [0, 255, 0, 255]
            } else {
                [0, 0, 255, 255]
            }
        })
        .collect();
    let r = gd_render::nine_patch(&Raster::new(12, 12, px), &Slice::even(4.0), 40, 20);
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&r.pixels()[(y * 40 + x) * 4..][..4]).unwrap();
    for (x, y) in [(0, 0), (3, 3), (36, 0), (39, 19), (0, 16)] {
        assert_eq!(at(x, y), [255, 0, 0, 255], "{x} {y}");
    }
    for (x, y) in [(4, 0), (35, 3), (0, 4), (39, 15), (20, 19)] {
        assert_eq!(at(x, y), [0, 255, 0, 255], "{x} {y}");
    }
    for (x, y) in [(4, 4), (35, 15), (20, 10)] {
        assert_eq!(at(x, y), [0, 0, 255, 255], "{x} {y}");
    }
}

#[test]
fn stretched_picture_is_drawn_at_its_new_size() {
    let mut b = Bench::new(60, 40, None);
    let id = b.image(12, 12, |x, _| if x < 4 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).id;
    let part = b.doc.make_part(&[id]).unwrap();
    b.doc.layer_mut(part).unwrap().part_mut().unwrap().slice = Some(Slice::even(4.0));
    let (doc, from) = (b.doc.clone(), kurbo::Rect::new(0.0, 0.0, 12.0, 12.0));
    b.doc.layer_mut(part).unwrap().stretch(from, kurbo::Rect::new(0.0, 0.0, 50.0, 30.0), &mut |l| b.r.bounds(&doc, l));
    let l = b.doc.layer(id).unwrap().clone();
    assert_eq!(b.r.bounds(&b.doc, &l), Some(kurbo::Rect::new(0.0, 0.0, 50.0, 30.0)));
    assert_eq!((b.at(3, 15), b.at(4, 15), b.at(49, 29), b.at(50, 29)), ([255, 0, 0, 255], [0, 0, 255, 255], [0, 0, 255, 255], [0; 4]));
}

/// 縮小版を作りながらタイルを並べて描いても、互いに待ち合って固まらない。
#[test]
fn tiles_never_wait_for_each_other() {
    use rayon::prelude::*;
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let px = Arc::new([90, 120, 200, 255].repeat(1024 * 1024));
        for _ in 0..60 {
            // タイルごとに、違う絵から描き始めるように並べる
            let mut b = Bench::new(2048, 2048, None);
            for i in 0..9 {
                let l = b.image(1, 1, |_, _| [0; 4]);
                l.xf = Xf::at((i % 3 * 512) as f64, (i / 3 * 512) as f64);
                let Content::Image { asset, .. } = l.content else { panic!() };
                let whole = Asset { name: "絵".into(), width: 1024, height: 1024, cut: None, warp: None, origin: [0, 0], source: None, pixels: px.clone() };
                b.doc.assets.insert(asset, Arc::new(whole));
            }
            let s = b.scene();
            let at: Vec<(u32, u32)> = (0..1024 / TILE).flat_map(|y| (0..1024 / TILE).map(move |x| (x, y))).collect();
            let all: Vec<u8> = at.into_par_iter().map(|(x, y)| s.tile(1, x, y).0[0]).collect();
            assert!(all.iter().all(|&p| p == 90));
        }
        done.send(()).unwrap();
    });
    wait.recv_timeout(std::time::Duration::from_secs(30)).expect("描画が固まった");
}

#[test]
fn strokes_of_pictures_follow_slanted_edges() {
    // 少し傾いた板。輪郭から作る縁取りと、画素から作る縁取りが、ほぼ同じになる
    let plate = Shape { w: 200.0, h: 60.0, fill: Fill::Solid(Color::WHITE), ..Default::default() };
    let stroke = vec![Stroke { color: Color::BLACK, width: 7.0, corner: Corner::Round }];
    for rot in [0.0, 2.0, 11.0, 45.0, 88.5] {
        let xf = Xf { rot, ..Xf::at(60.3, 50.6) };
        let mut a = Bench::new(260, 300, None);
        let l = a.push(Content::Shape(plate.clone()));
        (l.xf, l.effects.strokes) = (xf, stroke.clone());
        let mut b = Bench::new(260, 300, None);
        let mut inner = Layer::new(b.doc.new_id(), Content::Shape(plate.clone()));
        inner.xf = xf;
        b.push(Content::Folder(Folder::new(vec![inner]))).effects.strokes = stroke.clone();
        let (p, q) = (a.scene().flatten(), b.scene().flatten());
        // 角の数画素だけは、少し丸くなる
        let m = xf.affine();
        let corners = [(0.0, 0.0), (200.0, 0.0), (200.0, 60.0), (0.0, 60.0)].map(|c| m * gd_core::kurbo::Point::from(c));
        for (i, (p, q)) in p.chunks_exact(4).zip(q.chunks_exact(4)).enumerate() {
            let at = gd_core::kurbo::Point::new((i % 260) as f64 + 0.5, (i / 260) as f64 + 0.5);
            let near = corners.iter().any(|c| c.distance(at) < 11.0);
            let d = p[3].abs_diff(q[3]);
            assert!(d < if near { 150 } else { 40 }, "{rot}度 {at:?}: {d}");
        }
    }
    // 細い線画のまわりにも、むらなく付く
    for (width, rot) in [(1.0, 0.0), (1.5, 0.0), (1.5, 7.0), (2.5, 30.0), (1.2, 45.0)] {
        let xf = Xf { rot, ..Xf::at(60.3, 80.45) };
        let line = Shape { w: 150.0, h: width, fill: Fill::Solid(Color::WHITE), ..Default::default() };
        let mut a = Bench::new(260, 220, None);
        let l = a.push(Content::Shape(line.clone()));
        (l.xf, l.effects.strokes) = (xf, stroke.clone());
        let mut b = Bench::new(260, 220, None);
        let mut inner = Layer::new(b.doc.new_id(), Content::Shape(line));
        inner.xf = xf;
        b.push(Content::Folder(Folder::new(vec![inner]))).effects.strokes = stroke.clone();
        let (p, q) = (a.scene().flatten(), b.scene().flatten());
        let off: Vec<u8> = p.chunks_exact(4).zip(q.chunks_exact(4)).map(|(p, q)| p[3].abs_diff(q[3])).filter(|d| *d > 0).collect();
        let mean = off.iter().map(|&d| d as f64).sum::<f64>() / off.len().max(1) as f64;
        assert!(mean < 45.0, "太さ{width} {rot}度: 縁の違いの平均 {mean:.1}");
    }
}

#[test]
fn inner_shadow_stays_inside() {
    let mut t = Bench::new(80, 80, None);
    let l = t.push(Content::Shape(Shape { w: 40.0, h: 40.0, fill: Fill::Solid(Color::WHITE), ..Default::default() }));
    l.xf = Xf::at(20.0, 20.0);
    l.effects.inner = Some(Shadow { color: Color::BLACK, opacity: 0.5, dx: 0.0, dy: 10.0, blur: 0.0 });
    near(t.at(40, 25), [127, 127, 127, 255]);
    assert_eq!((t.at(40, 35), t.at(40, 18)[3], t.at(40, 61)[3]), ([255; 4], 0, 0));
    // 塗りがなくても、影だけが見える
    *t.doc.screens[0].layers[0].fill_mut().unwrap() = Fill::None;
    near(t.at(40, 25), [0, 0, 0, 128]);
    assert_eq!(t.at(40, 35)[3], 0);
}

#[test]
fn raised_edges_face_the_light() {
    for (angle, bright, dark) in [(0.0, (40, 23), (40, 56)), (90.0, (56, 40), (23, 40)), (180.0, (40, 56), (40, 23)), (-90.0, (23, 40), (56, 40))] {
        for picture in [false, true] {
            let mut t = Bench::new(80, 80, None);
            let l = if picture {
                t.image(40, 40, |_, _| [128, 128, 128, 255])
            } else {
                t.push(Content::Shape(Shape { w: 40.0, h: 40.0, fill: Fill::Solid(Color::hex(0x808080)), ..Default::default() }))
            };
            l.xf = Xf::at(20.0, 20.0);
            l.effects.bevel = Some(Bevel { angle, size: 6.0, ..Default::default() });
            let (b, d) = (t.at(bright.0, bright.1), t.at(dark.0, dark.1));
            assert!(b[0] > 160 && d[0] < 90, "{angle} {picture}: {b:?} {d:?}");
            assert_eq!((t.at(40, 40), t.at(18, 40)[3]), ([128, 128, 128, 255], 0));
        }
    }
}

#[test]
fn colored_letters_share_the_edges() {
    let mut t = Bench::new(400, 220, None);
    let mut x = sample_text();
    x.set_mark(3..6, |m| m.color = Some(Color::hex(0xff0000)));
    let l = t.push(Content::Text(x));
    (l.xf, l.effects) = (Xf::at(30.0, 20.0), (STYLES[2].effects)(1.0));
    let px = t.scene().flatten();
    let reds: Vec<usize> = px.chunks_exact(4).enumerate().filter(|(_, p)| **p == [255, 0, 0, 255]).map(|(i, _)| i % 400).collect();
    let (min, max) = (reds.iter().min().unwrap(), reds.iter().max().unwrap());
    assert!(reds.len() > 200 && *min >= 108 && *max <= 192, "2文字目だけが赤い: {} {min} {max}", reds.len());
}

#[test]
fn rim_light_falls_on_the_side_of_the_light() {
    for (angle, lit, dark) in [(0.0, (40, 22), (40, 57)), (90.0, (57, 40), (22, 40)), (180.0, (40, 57), (40, 22)), (-90.0, (22, 40), (57, 40))] {
        for picture in [false, true] {
            let mut t = Bench::new(80, 80, None);
            let l = if picture {
                t.image(40, 40, |_, _| [40, 40, 80, 255])
            } else {
                t.push(Content::Shape(Shape { w: 40.0, h: 40.0, fill: Fill::Solid(Color([40, 40, 80, 255])), ..Default::default() }))
            };
            l.xf = Xf::at(20.0, 20.0);
            l.effects.rim = Some(Rim { angle, width: 6.0, blur: 0.0, opacity: 1.0, color: Color::hex(0xffe0a0) });
            near(t.at(lit.0, lit.1), [255, 224, 160, 255]);
            near(t.at(dark.0, dark.1), [40, 40, 80, 255]);
            assert_eq!((t.at(40, 40), t.at(18, 40)[3]), ([40, 40, 80, 255], 0));
        }
    }
}
