//! ほかのソフトへ渡すファイル（PSDとSVG）の検査。

use std::sync::Arc;

use gd_core::{
    brush::{self, Tip, Trace},
    kurbo::{Affine, Point},
    *,
};
use gd_export::{psd, svg};
use gd_io::{Kind, PsdFile, PsdLayer};
use gd_render::Renderer;
use gd_text::Fonts;
use resvg::{tiny_skia, usvg};

const W: u32 = 480;
const H: u32 = 320;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")]))
}
fn picture(doc: &Document) -> Vec<u8> {
    Renderer::new(fonts()).scenes(doc).remove(0).flatten()
}
fn hex(v: u32) -> Fill {
    Fill::Solid(Color::hex(v))
}
fn page(bg: Option<Color>) -> Document {
    Document::new("画面", W, H, bg)
}
fn add<'a>(d: &'a mut Document, name: &str, at: [f64; 2], c: Content) -> &'a mut Layer {
    let id = d.new_id();
    let mut l = Layer::new(id, c);
    l.name = name.into();
    l.xf = Xf::at(at[0], at[1]);
    d.screens[0].layers.push(l);
    d.layer_mut(id).unwrap()
}
fn rect(w: f64, h: f64, fill: Fill) -> Content {
    Content::Shape(Shape { w, h, fill, ..Default::default() })
}
fn round(w: f64, h: f64, fill: Fill) -> Content {
    Content::Shape(Shape { w, h, radius: h / 2.0, fill, ..Default::default() })
}
fn words(s: &str, size: f64, fill: Fill) -> Content {
    Content::Text(Text {
        text: s.into(),
        font: "BIZ UDPGothic".into(),
        weight: 400,
        size,
        fill,
        align: Align::Start,
        vertical: false,
        line_height: 1.25,
        spacing: 0.0,
        ..Default::default()
    })
}
fn photo(d: &mut Document, w: u32, h: u32) -> Content {
    let px = (0..h).flat_map(|y| (0..w).flat_map(move |x| [(x * 255 / w) as u8, (y * 255 / h) as u8, 140, 255])).collect();
    let id = d.new_id();
    d.assets.insert(id, Arc::new(Asset { name: "絵".into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }));
    Content::Image { asset: id, nine: None }
}
fn trace(to: Affine, pts: &[[f64; 2]], size: f64) -> Trace {
    let mut t = Trace::new(to, 0.3, 0.0, [-1000, -1000, 1000, 1000]);
    pts.iter().for_each(|p| t.push(Tip { at: Point::new(p[0], p[1]), size, flow: 1.0 }));
    t.finish();
    t
}
fn drawn(pts: &[[f64; 2]], size: f64, c: u32) -> Content {
    let mut px = Cells::<4>::default();
    trace(Affine::IDENTITY, pts, size).apply(&Cells::default(), &mut px, brush::paint(Color::hex(c), 1.0));
    Content::Paint { px: Arc::new(px) }
}
fn hide(l: &mut Layer, pts: &[[f64; 2]], size: f64) {
    l.mask = Some(l.new_mask());
    let to = l.mask_affine().unwrap();
    let mut now = Cells::<1>::default();
    trace(to, pts, size).apply(&Cells::default(), &mut now, brush::hide(1.0));
    l.mask.as_mut().unwrap().hide = Arc::new(now);
}

/// 白の上に置いた見た目の、画素ごとの差。
fn off_by(a: &[u8], b: &[u8]) -> Vec<i32> {
    assert_eq!(a.len(), b.len());
    let on = |p: &[u8], i: usize| (p[i] as i32 * p[3] as i32 + 255 * (255 - p[3] as i32)) / 255;
    a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(a, b)| (0..3).map(|i| (on(a, i) - on(b, i)).abs()).max().unwrap()).collect()
}
/// 差の平均と、はっきり違う画素の割合（%）。
fn differ(a: &[u8], b: &[u8]) -> (f64, f64) {
    let list = off_by(a, b);
    let n = list.len() as f64;
    (list.iter().sum::<i32>() as f64 / n, list.iter().filter(|&&d| d > 24).count() as f64 / n * 100.0)
}
/// SVGを、別のソフトの部品で描く。
fn drawn_by_others(text: &str) -> Vec<u8> {
    let t = usvg::Tree::from_str(text, &usvg::Options::default(), &usvg::Resolvers::default()).unwrap();
    let (w, h) = (t.size().width() as u32, t.size().height() as u32);
    let mut p = tiny_skia::Pixmap::new(w, h).unwrap();
    resvg::render(&t, tiny_skia::Transform::default(), &mut p.as_mut());
    p.pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}
fn save(name: &str, bytes: &[u8]) {
    if let Some(d) = std::env::var_os("GD_OUT") {
        std::fs::write(std::path::Path::new(&d).join(name), bytes).unwrap();
    }
}
/// SVGにした物が、画面と同じに見えるか。文を返す。
#[track_caller]
fn same_svg(name: &str, doc: &Document, mean: f64, far: f64) -> String {
    let s = svg(doc, 0, &fonts()).unwrap();
    save(&format!("{name}.svg"), s.text.as_bytes());
    let (theirs, ours) = (drawn_by_others(&s.text), picture(doc));
    for (who, px) in [("theirs", &theirs), ("ours", &ours)] {
        save(&format!("{name}-{who}.png"), &gd_io::png(W, H, px, true).unwrap());
    }
    let d = differ(&theirs, &ours);
    assert!(d.0 <= mean && d.1 <= far, "{name}: 平均{:.3} はっきり違う{:.3}%", d.0, d.1);
    s.text
}
#[track_caller]
fn same_psd(name: &str, doc: &Document) -> PsdFile {
    near_psd(name, doc, 0.3)
}
/// `mean`は、重ね直した時の差の平均の上限
#[track_caller]
fn near_psd(name: &str, doc: &Document, mean: f64) -> PsdFile {
    let bytes = psd(doc, 0, &fonts()).unwrap();
    save(&format!("{name}.psd"), &bytes);
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.psd");
    std::fs::write(&p, bytes).unwrap();
    let f = gd_io::open_psd(&p).unwrap();
    // PSDは白に重ねた色で持つ決まりなので、透けた所は少し丸められる
    assert!(off_by(&f.merged.as_ref().unwrap().pixels, &picture(doc)).into_iter().all(|d| d <= 2), "{name}: 完成画像が違う");
    let c = f.check(&fonts()).unwrap();
    assert!(c.mean < mean && c.percent < 0.2, "{name}: レイヤーを重ね直すと違う {c:?}");
    assert_eq!(f.notes, Vec::<String>::new());
    f
}
fn tree(l: &[PsdLayer]) -> Vec<String> {
    l.iter()
        .flat_map(|l| {
            let kids = if let Kind::Folder { children, .. } = &l.kind { tree(children) } else { vec![] };
            std::iter::once(l.name.clone()).chain(kids.into_iter().map(|n| format!("  {n}")))
        })
        .collect()
}

/// 文字・図形・縁取り・影・グラデーション。
fn title() -> Document {
    let mut d = page(Some(Color::hex(0x20204a)));
    add(&mut d, "空", [0.0, 0.0], rect(480.0, 320.0, Fill::Gradient { a: Color::hex(0x202050), b: Color::hex(0x8060a0), angle: 20.0, mid: Stops::NONE, round: false }));
    let l = add(&mut d, "題 1", [40.0, 40.0], words("月夜の設定", 60.0, Fill::Gradient { a: Color::WHITE, b: Color::hex(0xffe08a), angle: 0.0, mid: Stops::NONE, round: false }));
    l.effects.strokes = vec![Stroke { color: Color::hex(0x4a35a8), width: 5.0, corner: Corner::Round }, Stroke { color: Color::WHITE, width: 4.0, corner: Corner::Round }];
    l.effects.shadow = Some(Shadow { dx: 3.0, dy: 6.0, blur: 8.0, opacity: 0.6, color: Color::BLACK });
    let l = add(&mut d, "星", [360.0, 150.0], Content::Shape(Shape { kind: ShapeKind::Star, w: 90.0, h: 90.0, fill: hex(0xffd040), ..Default::default() }));
    l.xf.rot = 15.0;
    l.effects.glow = Some(Glow { color: Color::hex(0xffe27a), blur: 14.0 });
    l.effects.strokes = vec![Stroke { color: Color::hex(0xa04000), width: 3.0, corner: Corner::Sharp }];
    let l = add(&mut d, "丸", [40.0, 180.0], Content::Shape(Shape { kind: ShapeKind::Ellipse, w: 120.0, h: 80.0, fill: hex(0x40a0ff), ..Default::default() }));
    l.opacity = 0.5;
    l.effects.adjust.hue = 60.0;
    d
}

#[test]
fn svg_keeps_text_and_shapes_as_lines() {
    let d = title();
    let s = same_svg("title", &d, 0.6, 0.3);
    assert!(!s.contains("<image"), "絵に直さず、線のまま入る");
    assert!(s.contains(r#"<g id="題_1""#), "レイヤーの名前が残る");
    assert_eq!(s.matches("<linearGradient").count(), 2);
}

#[test]
fn svg_shows_gradients_and_tiles() {
    // 多色と円形
    let mut d = page(Some(Color::WHITE));
    let sunset = Fill::ramp(&[0x2b1055, 0x7597de, 0xff7e5f, 0xfeb47b].map(Color::hex));
    let Fill::Gradient { a, b, mid, .. } = sunset else { panic!() };
    add(&mut d, "空", [0.0, 0.0], rect(480.0, 160.0, sunset));
    let l = add(&mut d, "丸", [40.0, 40.0], rect(200.0, 220.0, Fill::Gradient { a, b, mid, angle: 0.0, round: true }));
    l.xf.rot = 12.0;
    add(&mut d, "月夜", [250.0, 180.0], words("月夜の", 70.0, Fill::Gradient { a, b, mid, angle: 60.0, round: false })).effects.adjust.hue = 80.0;
    let s = same_svg("ramps", &d, 0.8, 0.3);
    assert_eq!((s.matches("<linearGradient").count(), s.matches("<radialGradient").count()), (2, 1));
    // 柄
    for (n, page_of) in TILES.chunks(8).enumerate() {
        let mut d = page(Some(Color::hex(0xf4f0e8)));
        for (i, &(name, _, tile)) in page_of.iter().enumerate() {
            let at = [(i % 4) as f64 * 118.0 + 6.0, (i / 4) as f64 * 156.0 + 6.0];
            let Fill::Pattern { size, .. } = Fill::pattern(tile, Color::BLACK, Color::WHITE) else { panic!() };
            let l = add(&mut d, name, at, rect(110.0, 146.0, Fill::Pattern { tile, a: Color::hex(0x24408c), b: Color::hex(0xffffff), size, angle: 0.0 }));
            l.xf.rot = if n == 1 && i == 2 { 5.0 } else { 0.0 };
        }
        // 細いしまは、線の縁の混ぜ方がソフトごとに少し違う
        let s = same_svg(&format!("tiles{n}"), &d, 3.0, 3.0);
        // 紙や布の質感だけは、絵にして入れる
        let textures = page_of.iter().filter(|t| t.2.shade(0.3, 0.3).is_some()).count();
        assert_eq!((s.matches("<image").count(), s.matches("<pattern").count()), (textures, page_of.len()));
    }
}

#[test]
fn svg_shows_pictures_and_retouching() {
    let mut d = page(None);
    let p = photo(&mut d, 200, 150);
    add(&mut d, "写真", [20.0, 20.0], p.clone());
    let l = add(&mut d, "写真", [250.0, 20.0], p);
    (l.xf.sx, l.xf.sy, l.xf.rot) = (0.8, 0.8, 10.0);
    l.effects.adjust = Adjust { brightness: 1.2, contrast: 0.9, saturation: 0.4, hue: 40.0 };
    l.effects.curves.all = vec![[0.0, 0.1], [0.5, 0.7], [1.0, 1.0]];
    l.effects.curves.red = vec![[0.0, 0.0], [0.5, 0.3], [1.0, 1.0]];
    let l = add(&mut d, "線", [0.0, 0.0], drawn(&[[30.0, 200.0], [200.0, 260.0]], 24.0, 0xff4080));
    l.effects.blur = 5.0;
    let l = add(&mut d, "欠けた四角", [230.0, 180.0], rect(200.0, 100.0, hex(0x30a060)));
    hide(l, &[[240.0, 200.0], [380.0, 260.0]], 30.0);
    let l = add(&mut d, "欠けて縁取り", [30.0, 190.0], rect(120.0, 100.0, hex(0xf0d020)));
    hide(l, &[[60.0, 180.0], [120.0, 300.0]], 20.0);
    l.effects.strokes.push(Stroke { color: Color::BLACK, width: 4.0, corner: Corner::Round });
    let s = same_svg("retouch", &d, 0.6, 0.4);
    // 同じ絵は1回だけ入れる。ほかは、描いた線・マスク・縁取り付きの絵
    assert_eq!((s.matches("<image").count(), s.matches("<use").count()), (4, 2));
    // 重なりの検査は、idがぶつからないことも含む
    assert!(s.contains(r#"id="写真""#) && s.contains(r#"id="写真-2""#));
}

#[test]
fn svg_groups_clips_and_blends() {
    let mut d = page(Some(Color::hex(0xc0c8d8)));
    add(&mut d, "下地", [40.0, 40.0], round(200.0, 80.0, hex(0x3060c0)));
    let l = add(&mut d, "模様", [60.0, 20.0], rect(60.0, 140.0, hex(0xffe060)));
    (l.clip, l.opacity) = (true, 0.7);
    let l = add(&mut d, "影の付いた下地", [40.0, 180.0], words("設定", 90.0, hex(0xc03050)));
    l.effects.shadow = Some(Shadow { dx: 8.0, dy: 8.0, blur: 4.0, opacity: 0.8, color: Color::BLACK });
    l.opacity = 0.8;
    add(&mut d, "帯", [30.0, 220.0], rect(300.0, 30.0, hex(0x30e0a0))).clip = true;
    add(&mut d, "隠した下地", [300.0, 30.0], rect(50.0, 50.0, hex(0))).visible = false;
    add(&mut d, "見えない", [300.0, 30.0], rect(50.0, 50.0, hex(0xff0000))).clip = true;
    let a = add(&mut d, "a", [300.0, 60.0], rect(120.0, 90.0, hex(0xd08040))).id;
    let l = add(&mut d, "b", [340.0, 90.0], rect(120.0, 90.0, hex(0x60a0d0)));
    l.blend = BlendMode::Multiply;
    let b = l.id;
    let f = d.group(&[a, b]).unwrap();
    let l = d.layer_mut(f).unwrap();
    (l.blend, l.opacity) = (BlendMode::Normal, 0.75);
    hide(l, &[[300.0, 180.0], [460.0, 60.0]], 16.0);
    let l = add(&mut d, "重ね", [250.0, 200.0], rect(200.0, 100.0, hex(0x8090ff)));
    l.blend = BlendMode::Overlay;
    // 透けた影の上で切り抜いた所だけは、SVGでは少し濃くなる
    let s = same_svg("groups", &d, 1.0, 1.6);
    assert!(!s.contains("見えない"));
    assert_eq!(svg(&d, 0, &fonts()).unwrap().notes.len(), 0);
    // SVGにない合成モードは、近い物にして知らせる
    d.layer_mut(b).unwrap().blend = BlendMode::LinearBurn;
    assert_eq!(svg(&d, 0, &fonts()).unwrap().notes.len(), 1);
}

#[test]
fn svg_shows_the_state_of_a_button() {
    let mut d = page(Some(Color::WHITE));
    let a = add(&mut d, "板", [100.0, 100.0], round(240.0, 70.0, Fill::Gradient { a: Color::hex(0x5a7cff), b: Color::hex(0x1a2a80), angle: 90.0, mid: Stops::NONE, round: false }));
    a.effects.strokes.push(Stroke { color: Color::hex(0xffd070), width: 3.0, corner: Corner::Round });
    let a = a.id;
    let b = add(&mut d, "字", [170.0, 115.0], words("設定の魔法", 28.0, hex(0xffffff))).id;
    let id = d.make_part(&[a, b]).unwrap();
    d.layer_mut(id).unwrap().part_mut().unwrap().states = Some(States::default());
    for s in [State::Normal, State::Hover, State::Press, State::Off] {
        d.layer_mut(id).unwrap().part_mut().unwrap().state = s;
        let t = same_svg(&format!("button-{}", s.key()), &d, 0.6, 0.3);
        assert!(!t.contains("<image"));
    }
}

#[test]
fn psd_keeps_layers_for_sai2_and_photoshop() {
    let mut d = title();
    let l = add(&mut d, "陰影", [0.0, 200.0], rect(480.0, 60.0, hex(0xa0a0c0)));
    (l.blend, l.opacity) = (BlendMode::LinearBurn, 0.5);
    let l = add(&mut d, "欠けた線", [0.0, 0.0], drawn(&[[-30.0, 200.0], [300.0, 260.0]], 24.0, 0xff4080));
    hide(l, &[[100.0, 100.0], [120.0, 300.0]], 30.0);
    let a = add(&mut d, "a", [300.0, 60.0], rect(120.0, 90.0, hex(0xd08040))).id;
    let l = add(&mut d, "b", [340.0, 90.0], rect(120.0, 90.0, hex(0x60a0d0)));
    (l.blend, l.clip) = (BlendMode::Multiply, true);
    let b = l.id;
    let f = d.group(&[a, b]).unwrap();
    let l = d.layer_mut(f).unwrap();
    l.name = "まとめ".into();
    l.opacity = 0.75;
    hide(l, &[[300.0, 180.0], [460.0, 60.0]], 16.0);
    add(&mut d, "空っぽ", [0.0, 0.0], drawn(&[], 1.0, 0));
    add(&mut d, "行き場なし", [0.0, 0.0], rect(100.0, 100.0, hex(0xff0000))).clip = true;
    // 空の下地で切り抜いた物は、作品でも見えない
    let l = add(&mut d, "隠した物", [0.0, 0.0], rect(100.0, 100.0, hex(0xff0000)));
    l.visible = false;

    let p = same_psd("layers", &d);
    assert_eq!(tree(&p.layers), ["背景", "空", "題 1", "星", "丸", "陰影", "欠けた線", "まとめ", "  a", "  b", "隠した物"]);
    let by = |n: &str| p.layers.iter().find(|l| l.name == n).unwrap();
    assert_eq!((by("陰影").blend, by("陰影").opacity, by("陰影").ps_alpha), (BlendMode::LinearBurn, 127.0 / 255.0, false));
    assert!((by("丸").opacity - 0.5).abs() < 0.01 && !by("隠した物").visible);
    let Kind::Folder { children, .. } = &by("まとめ").kind else { panic!() };
    assert!(children[1].clip && children[1].blend == BlendMode::Multiply);
}

#[test]
fn psd_flattens_only_what_it_cannot_say() {
    let mut d = page(None);
    let a = add(&mut d, "板", [100.0, 100.0], round(240.0, 70.0, hex(0x5a7cff))).id;
    let b = add(&mut d, "字", [170.0, 115.0], words("設定の魔法", 28.0, hex(0xffffff))).id;
    let id = d.make_part(&[a, b]).unwrap();
    let l = d.layer_mut(id).unwrap();
    l.name = "ボタン".into();
    l.part_mut().unwrap().states = Some(States::default());
    // ふだんの見た目なら、中のレイヤーも残る
    assert_eq!(tree(&same_psd("button", &d).layers), ["ボタン", "  板", "  字"]);
    // 押した時の見た目や、全体に付けた縁取りは、1枚にまとめる
    d.layer_mut(id).unwrap().part_mut().unwrap().state = State::Press;
    assert_eq!(tree(&same_psd("press", &d).layers), ["ボタン"]);
    let l = d.layer_mut(id).unwrap();
    l.part_mut().unwrap().state = State::Normal;
    l.effects.strokes.push(Stroke { color: Color::BLACK, width: 4.0, corner: Corner::Round });
    assert_eq!(tree(&same_psd("outlined", &d).layers), ["ボタン"]);
}

/// 「囲んだ部分だけ残す」のマスクは、外側が隠れたまま渡る。
#[test]
fn psd_masks_hide_the_outside() {
    let mut d = page(Some(Color::WHITE));
    let p = photo(&mut d, 300, 200);
    let l = add(&mut d, "写真", [50.0, 50.0], p);
    let mut m = l.new_mask();
    let mut now = Cells::<1>::new(255);
    let mut t = trace(l.mask_affine_at(&l.xf).unwrap_or(l.xf.affine()), &[[150.0, 150.0], [200.0, 150.0]], 80.0);
    t.apply(&Cells::new(255), &mut now, brush::show(1.0));
    m.hide = Arc::new(now);
    l.mask = Some(m);
    let f = same_psd("window", &d);
    assert_eq!(tree(&f.layers), ["背景", "写真"]);
    same_svg("window", &d, 0.3, 0.2);
}

/// 下地のないクリッピングはふつうに描く。途中に空の物があっても、続きは落とさない。
#[test]
fn odd_clipping_looks_the_same() {
    for bg in [None, Some(Color([255, 255, 0, 128]))] {
        let mut d = page(bg);
        add(&mut d, "下地なし1", [20.0, 20.0], rect(120.0, 80.0, hex(0x3050d0))).clip = true;
        add(&mut d, "空", [30.0, 30.0], words("", 30.0, hex(0))).clip = true;
        add(&mut d, "下地なし2", [180.0, 40.0], rect(120.0, 80.0, hex(0xd05030))).clip = true;
        add(&mut d, "下地", [40.0, 180.0], round(300.0, 100.0, hex(0x40a060)));
        add(&mut d, "空", [30.0, 30.0], words("", 30.0, hex(0))).clip = true;
        add(&mut d, "切り抜き", [200.0, 150.0], rect(200.0, 90.0, hex(0xffffff))).clip = true;
        add(&mut d, "空の下地", [30.0, 30.0], words("", 30.0, hex(0)));
        add(&mut d, "見えない", [380.0, 20.0], rect(80.0, 80.0, hex(0x000000))).clip = true;
        let px = picture(&d);
        let at = |x: usize, y: usize| <[u8; 4]>::try_from(&px[(y * W as usize + x) * 4..][..4]).unwrap();
        assert_eq!((at(60, 60), at(240, 80), at(260, 200)), ([0x30, 0x50, 0xd0, 255], [0xd0, 0x50, 0x30, 255], [255; 4]));
        assert_eq!(at(420, 60), at(420, 120), "空の下地で切り抜いた物は見えない");
        let name = format!("clip-{}", bg.is_some());
        same_svg(&name, &d, 0.1, 0.1);
        same_psd(&name, &d);
    }
}

/// 曲げた文字、1文字だけの色、内側の影、立体的な縁。
#[test]
fn logos_look_the_same_in_other_software() {
    let mut d = page(Some(Color::hex(0x20204a)));
    let l = add(&mut d, "題", [40.0, 60.0], words("月夜の設定", 70.0, Fill::grad(Color::WHITE, Color::hex(0xffe08a))));
    if let Content::Text(t) = &mut l.content {
        t.bend = Bend { curve: Curve::Arc, amount: 0.3, slant: 0.2, ..Default::default() };
        t.bounce(0.6);
        t.set_mark(3..6, |m| m.color = Some(Color::hex(0xff5070)));
    }
    l.effects.strokes = vec![Stroke { color: Color::hex(0x4a35a8), width: 5.0, corner: Corner::Round }];
    let s = same_svg("bent", &d, 0.6, 0.3);
    assert!(!s.contains("<image") && s.contains("#ff5070"), "曲げても、色を変えても、線のまま");
    let l = add(&mut d, "板", [60.0, 200.0], rect(160.0, 70.0, hex(0x40a0ff)));
    l.effects = Effects { inner: Some(Shadow::INNER), rim: Some(Rim::default()), ..(STYLES[1].effects)(1.0) };
    let l = add(&mut d, "札", [260.0, 200.0], rect(160.0, 70.0, hex(0xe0a020)));
    (l.xf.rot, l.effects.bevel) = (6.0, Some(Bevel::default()));
    let s = same_svg("raised", &d, 0.7, 0.4);
    assert_eq!(s.matches("<image").count(), 2, "影と明暗だけが、絵になって重なる");
    same_psd("raised", &d);
}

/// 面の塗り分け、内側の線、線で組む文字、縁の荒れ。
#[test]
fn ornaments_look_the_same_in_other_software() {
    let facets = |kind| Facets { kind, count: 3, shade: 0.5, ..Default::default() };
    let mut d = page(Some(Color::hex(0xf0ece0)));
    for (i, kind) in [FacetKind::Slash, FacetKind::Fold, FacetKind::Letter].into_iter().enumerate() {
        let l = add(&mut d, kind.name(), [20.0, 10.0 + 70.0 * i as f64], words("星の道", 60.0, hex(0xe8456b)));
        l.effects.facets = Some(facets(kind));
        l.effects.strokes = vec![Stroke { color: Color::WHITE, width: 4.0, corner: Corner::Round }];
    }
    let l = add(&mut d, "テープ", [220.0, 10.0], words("星の道", 60.0, hex(0xe8456b)));
    l.effects.facets = Some(facets(FacetKind::Strip));
    if let Content::Text(t) = &mut l.content {
        t.bones = Some(Bones { width: 0.12, round: false, ball: 0.0, gap: 0.0 });
    }
    let l = add(&mut d, "切り絵", [220.0, 80.0], words("星の道", 60.0, hex(0xd62839)));
    l.effects.rough = Some(Rough { size: 9.0, ..Default::default() });
    l.effects.facets = Some(Facets { whole: true, ..facets(FacetKind::Stripe) });
    l.effects.shadow = Some(Shadow { dy: 2.0, blur: 3.0, ..Default::default() });
    let s = same_svg("facets", &d, 0.9, 0.9);
    assert!(!s.contains("<image"), "塗り分けも、切った縁も、線のまま");
    same_psd("facets", &d);

    let l = add(&mut d, "線", [220.0, 150.0], words("星の道", 60.0, hex(0x1d3557)));
    l.effects.inline = Some(Inline::default());
    let s = same_svg("inline", &d, 0.9, 0.9);
    assert_eq!(s.matches("<image").count(), 1, "内側の線だけが、絵になって重なる");
    for (x, kind) in [(20.0, RoughKind::Print), (220.0, RoughKind::Scratch)] {
        let l = add(&mut d, kind.name(), [x, 215.0], words("星の道", 60.0, hex(0x202020)));
        l.effects.rough = Some(Rough { kind, size: 8.0, ..Default::default() });
    }
    let s = same_svg("worn", &d, 0.9, 0.9);
    assert_eq!(s.matches("<image").count(), 3, "かすれた物は、丸ごと絵になる");
    same_psd("worn", &d);
}

/// 仕上げは、ほかのソフトにはないので、絵のレイヤーにして渡す。
#[test]
fn finishes_look_the_same_in_other_software() {
    for bg in [Some(Color::hex(0x9fc4e8)), None] {
        let mut d = page(bg);
        let p = photo(&mut d, 120, 90);
        add(&mut d, "絵", [20.0, 20.0], p);
        add(&mut d, "塗り", [100.0, 60.0], rect(90.0, 70.0, hex(0xe08040)));
        add(&mut d, "線", [110.0, 70.0], round(60.0, 40.0, hex(0x202020)));
        for (kind, clip) in [(FinishKind::Trace, true), (FinishKind::Tint, false), (FinishKind::Bloom, false), (FinishKind::Rays, false), (FinishKind::Edge, false)] {
            let mut f = Finish::new(kind);
            f.scale(0.2);
            let l = add(&mut d, kind.name(), [0.0, 0.0], Content::Finish(f));
            (l.blend, l.clip) = (kind.blend(), clip);
        }
        let name = if bg.is_some() { "finish-bg" } else { "finish" };
        // 画面いっぱいのレイヤーを何枚も重ねるので、8bitの丸めが少し積もる
        let f = near_psd(name, &d, 0.7);
        assert!(f.layer_count() >= 8, "レイヤーは分かれたまま {}", f.layer_count());
        same_svg(name, &d, 1.5, 3.0);
    }
}
