//! 書き出したファイルだけを使って、ゲームと同じように画面を組み立てる検査。

use std::{collections::HashSet, path::Path, sync::Arc};

use gd_core::{kurbo::Rect, *};
use gd_export::{Image, LayoutFile, Options, files, items, safe_name, write};
use gd_render::Renderer;
use gd_text::Fonts;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")]))
}

fn button(d: &mut Document, at: [f64; 2], size: [f64; 2], name: &str, label: &str) -> Id {
    let back = d.new_id();
    let fill = Fill::Gradient { a: Color::hex(0x5a7cff), b: Color::hex(0x1a2a80), angle: 90.0, mid: Stops::NONE, round: false };
    let mut l = Layer::new(back, Content::Shape(Shape { kind: ShapeKind::Rect, w: size[0], h: size[1], radius: size[1] / 2.0, fill, ..Default::default() }));
    l.xf = Xf::at(at[0], at[1]);
    l.effects.strokes.push(Stroke { width: 3.0, color: Color::hex(0xffd070), corner: Default::default() });
    l.effects.shadow = Some(Shadow { dx: 0.0, dy: 5.0, blur: 6.0, color: Color::BLACK, opacity: 0.6 });
    d.screens[0].layers.push(l);
    let text = d.new_id();
    let t = Text {
        text: label.into(),
        font: "BIZ UDPGothic".into(),
        weight: 400,
        size: 24.0,
        fill: Fill::Solid(Color::WHITE),
        align: Align::Center,
        vertical: false,
        line_height: 1.25,
        spacing: 0.0,
        ..Default::default()
    };
    let mut l = Layer::new(text, Content::Text(t));
    l.xf = Xf::at(at[0] + size[0] / 2.0, at[1] + size[1] / 2.0 - 15.0);
    d.screens[0].layers.push(l);
    let id = d.make_part(&[back, text]).unwrap();
    d.set_export_name(id, name).unwrap();
    let p = d.layer_mut(id).unwrap().part_mut().unwrap();
    p.states = Some(States::default());
    p.slice = Some(Slice { left: 32.0, top: 24.0, right: 32.0, bottom: 24.0 });
    id
}

fn title() -> (Document, [Id; 3]) {
    let mut d = Document::new("タイトル画面", 480, 320, None);
    let a = button(&mut d, [60.0, 40.0], [220.0, 60.0], "btn_start", "はじめる");
    let b = button(&mut d, [60.0, 140.0], [220.0, 60.0], "btn_continue", "はじめる");
    let c = button(&mut d, [61.0, 230.0], [160.0, 60.0], "btn_settings", "設定");
    (d, [a, b, c])
}

struct Pic {
    w: usize,
    h: usize,
    px: Vec<u8>,
}
fn open(p: &Path) -> Pic {
    let i = image::open(p).unwrap().into_rgba8();
    Pic { w: i.width() as usize, h: i.height() as usize, px: i.into_raw() }
}
/// ゲーム側の描き方。`to`の大きさに、角を保って伸ばして重ねる。
fn draw(canvas: &mut Pic, p: &Pic, src: [usize; 4], at: [i32; 2], to: [usize; 2], nine: [usize; 4]) {
    let axis = |v: usize, from: usize, to: usize, a: usize, b: usize| {
        if v < a {
            v
        } else if v >= to - b {
            from - (to - v)
        } else {
            a + (v - a) * (from - a - b) / (to - a - b)
        }
    };
    for y in 0..to[1] {
        for x in 0..to[0] {
            let (cx, cy) = (at[0] + x as i32, at[1] + y as i32);
            if cx < 0 || cy < 0 || cx as usize >= canvas.w || cy as usize >= canvas.h {
                continue;
            }
            let (sx, sy) = (src[0] + axis(x, src[2], to[0], nine[0], nine[2]), src[1] + axis(y, src[3], to[1], nine[1], nine[3]));
            let s = &p.px[(sy * p.w + sx) * 4..][..4];
            let d = &mut canvas.px[(cy as usize * canvas.w + cx as usize) * 4..][..4];
            let (sa, da) = (s[3] as f32 / 255.0, d[3] as f32 / 255.0);
            let a = sa + da * (1.0 - sa);
            for i in 0..3 {
                let v = (s[i] as f32 * sa + d[i] as f32 * da * (1.0 - sa)) / a.max(1e-6);
                d[i] = v.round() as u8;
            }
            d[3] = (a * 255.0).round() as u8;
        }
    }
}
fn blank(w: usize, h: usize) -> Pic {
    Pic { w, h, px: vec![0; w * h * 4] }
}
/// 白の上に置いた見た目の、一番大きい差と、差が3を超える画素の数
fn differ(a: &[u8], b: &[u8]) -> (i32, usize) {
    assert_eq!(a.len(), b.len());
    let white = |p: &[u8], i: usize| (p[i] as i32 * p[3] as i32 + 255 * (255 - p[3] as i32)) / 255;
    let d: Vec<i32> = a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(a, b)| (0..3).map(|i| (white(a, i) - white(b, i)).abs()).max().unwrap()).collect();
    (d.iter().copied().max().unwrap(), d.iter().filter(|v| **v > 3).count())
}
fn read(dir: &Path) -> LayoutFile {
    serde_json::from_slice(&std::fs::read(dir.join("layout.json")).unwrap()).unwrap()
}
fn picture(doc: &Document) -> Vec<u8> {
    Renderer::new(fonts()).scenes(doc).remove(0).flatten()
}
/// 1倍か2倍の画像で、全部の素材を並べる
fn assemble(dir: &Path, l: &LayoutFile, state: &str, k: usize) -> Pic {
    let [w, h] = l.screens[0].size.map(|v| v as usize);
    let mut c = blank(w * k, h * k);
    for i in l.images.iter().filter(|i| i.state == state && i.visible) {
        let (p, src) = source(dir, i, &format!("{k}x"));
        assert_eq!([src[2], src[3]], i.size.map(|v| v as usize * k));
        draw(&mut c, &p, src, i.position.map(|v| v * k as i32), [src[2], src[3]], [0; 4]);
    }
    c
}
fn source(dir: &Path, i: &Image, scale: &str) -> (Pic, [usize; 4]) {
    if let Some(f) = i.files.get(scale) {
        let p = open(&dir.join(f));
        let r = [0, 0, p.w, p.h];
        return (p, r);
    }
    let a = &i.atlas[scale];
    (open(&dir.join(&a.file)), a.rect.map(|v| v as usize))
}

#[test]
fn game_can_rebuild_the_title_screen() {
    let (mut doc, ids) = title();
    let dir = tempfile::tempdir().unwrap();
    let opt = Options::default();
    let list = items(&doc, dir.path(), &opt, &[]);
    let done = write(&doc, "月夜", &list, dir.path(), &opt, &fonts()).unwrap();
    assert_eq!((done.images, done.empty.len()), (24, 0));
    let names: HashSet<String> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(names, files(&list, "月夜", &opt).into_iter().collect());
    assert!(names.contains("btn_start_press@2x.png"));

    let l = read(dir.path());
    assert_eq!((l.version, &*l.document, l.images.len()), (1, "月夜", 12));
    // 通常の状態を並べると、作品の画面と同じになる
    assert!(differ(&assemble(dir.path(), &l, "normal", 1).px, &picture(&doc)).0 <= 2);
    // 差し替えるだけで、押した時の画面になる
    for (state, key) in [(State::Press, "press"), (State::Off, "off"), (State::Hover, "hover")] {
        ids.iter().for_each(|&i| doc.layer_mut(i).unwrap().part_mut().unwrap().state = state);
        assert!(differ(&assemble(dir.path(), &l, key, 1).px, &picture(&doc)).0 <= 2, "{key}");
    }
    // 2倍は、2倍の大きさで作った画面と同じになる
    ids.iter().for_each(|&i| doc.layer_mut(i).unwrap().part_mut().unwrap().state = State::Normal);
    let s = &mut doc.screens[0];
    (s.width, s.height) = (960, 640);
    s.layers.iter_mut().for_each(|l| l.transform(kurbo::Point::ZERO, 2.0, 0.0));
    assert!(differ(&assemble(dir.path(), &l, "normal", 2).px, &picture(&doc)).0 <= 2);
}

#[test]
fn game_can_stretch_a_button() {
    let (mut doc, ids) = title();
    let id = ids[0];
    // 縦にも伸ばすので、角の丸みは9スライスの幅に収める
    let b = doc.layer_mut(id).unwrap();
    b.part_mut().unwrap().no_text = true;
    b.visit_mut(&mut |l| {
        if let Content::Shape(s) = &mut l.content {
            s.radius = 16.0;
        }
    });
    b.part_mut().unwrap().slice = Some(Slice { left: 32.0, top: 18.0, right: 32.0, bottom: 18.0 });
    let dir = tempfile::tempdir().unwrap();
    let opt = Options { scales: vec![1], ..Options::default() };
    write(&doc, "ui", &items(&doc, dir.path(), &opt, &[]), dir.path(), &opt, &fonts()).unwrap();
    let l = read(dir.path());

    // ソフトの中で、横と縦に伸ばしたボタン
    let (from, to) = (Rect::new(60.0, 40.0, 280.0, 100.0), Rect::new(60.0, 40.0, 420.0, 180.0));
    let mut r = Renderer::new(fonts());
    let before = doc.clone();
    doc.screens[0].layers.retain(|l| l.id == id);
    let b = doc.layer_mut(id).unwrap();
    b.stretch(from, to, &mut |l| r.bounds(&before, l));
    b.children_mut().unwrap().retain(|l| !matches!(l.content, Content::Text(_)));

    for (state, key) in [(State::Normal, "normal"), (State::Press, "press")] {
        doc.layer_mut(id).unwrap().part_mut().unwrap().state = state;
        // ゲームの中で、書き出した画像を同じだけ伸ばしたボタン
        let i = l.images.iter().find(|i| i.name == "btn_start" && i.state == key).unwrap();
        let n = i.nine_slice.unwrap();
        let p = open(&dir.path().join(&i.files["1x"]));
        let mut c = blank(480, 320);
        let size = [i.size[0] as usize + 140, i.size[1] as usize + 80];
        draw(&mut c, &p, [0, 0, p.w, p.h], i.position, size, [n.left, n.top, n.right, n.bottom].map(|v| v as usize));
        // 縦の色の変化は、角の分だけ少しずれる。形は同じになる
        let ours = picture(&doc);
        let shape = |v: &[u8]| v.chunks_exact(4).map(|p| p[3]).collect::<Vec<u8>>();
        let far = shape(&ours).iter().zip(shape(&c.px)).map(|(a, b)| a.abs_diff(b)).max().unwrap();
        assert!(far <= 6, "{key}: {far}");
    }
    // 抜いた文字は、位置と一緒に書いてある
    let i = l.images.iter().find(|i| i.name == "btn_start").unwrap();
    assert_eq!((i.texts.len(), &*i.texts[0].text, &*i.texts[0].color, &*i.texts[0].align), (1, "はじめる", "#ffffff", "center"));
    let t = i.texts[0].rect;
    assert!((t[0] + t[2] / 2.0 - 170.0).abs() < 3.0 && (t[1] + t[3] / 2.0 - 70.0).abs() < 6.0, "{t:?}");
    assert!(l.images.iter().find(|i| i.name == "btn_settings").unwrap().texts.is_empty());
}

#[test]
fn atlas_holds_everything_once() {
    let (doc, _) = title();
    let dir = tempfile::tempdir().unwrap();
    let opt = Options { atlas: true, ..Options::default() };
    let list = items(&doc, dir.path(), &opt, &[]);
    let done = write(&doc, "ui", &list, dir.path(), &opt, &fonts()).unwrap();
    assert_eq!(done.images, 2);
    assert_eq!(files(&list, "ui", &opt), ["ui_atlas.png", "ui_atlas@2x.png", "layout.json"]);
    let l = read(dir.path());
    assert!(l.images.iter().all(|i| i.files.is_empty() && i.atlas.len() == 2));
    assert!(differ(&assemble(dir.path(), &l, "normal", 1).px, &picture(&doc)).0 <= 2);
    // どの2つも、すき間を空けて並ぶ
    let r: Vec<[u32; 4]> = l.images.iter().map(|i| i.atlas["2x"].rect).collect();
    for (n, a) in r.iter().enumerate() {
        for b in &r[..n] {
            assert!(a[0] >= b[0] + b[2] + 2 || b[0] >= a[0] + a[2] + 2 || a[1] >= b[1] + b[3] + 2 || b[1] >= a[1] + a[3] + 2, "{a:?} {b:?}");
        }
    }
    let p = open(&dir.path().join("ui_atlas.png"));
    assert!(p.w.is_power_of_two() && p.h.is_power_of_two());
    let used: u32 = l.images.iter().map(|i| i.size[0] * i.size[1]).sum();
    assert!(used as usize * 10 > p.w * p.h * 4, "すき間が多すぎる: {}×{}", p.w, p.h);
}

#[test]
fn materials_inside_a_window_are_taken_out() {
    let (mut doc, ids) = title();
    let back = doc.new_id();
    let mut l = Layer::new(back, Content::Shape(Shape { kind: ShapeKind::Rect, w: 300.0, h: 290.0, radius: 12.0, fill: Fill::Solid(Color::hex(0x202040)), ..Default::default() }));
    l.xf = Xf::at(20.0, 15.0);
    doc.screens[0].layers.insert(0, l);
    let w = doc.make_part(&[back, ids[0], ids[1], ids[2]]).unwrap();
    doc.set_export_name(w, "window").unwrap();
    doc.layer_mut(w).unwrap().visible = false;
    let dir = tempfile::tempdir().unwrap();
    let opt = Options { scales: vec![1], ..Options::default() };
    let done = write(&doc, "ui", &items(&doc, dir.path(), &opt, &[]), dir.path(), &opt, &fonts()).unwrap();
    assert_eq!(done.images, 13);
    let mut l = read(dir.path());
    assert_eq!((&*l.images[0].name, l.images[0].size, l.images[0].position), ("window", [300, 290], [20, 15]));
    // 隠した窓も書き出し、隠れていることを伝える
    assert!(l.images.iter().all(|i| !i.visible));
    assert!(l.images[1..].iter().all(|i| i.parent.as_deref() == Some("window")));
    l.images.iter_mut().for_each(|i| i.visible = true);
    doc.layer_mut(w).unwrap().visible = true;
    assert!(differ(&assemble(dir.path(), &l, "normal", 1).px, &picture(&doc)).0 <= 2);
}

#[test]
fn names_never_collide() {
    let (mut doc, ids) = title();
    let set = |d: &mut Document, i: usize, n: &str| d.layer_mut(ids[i]).unwrap().export = Some(n.into());
    set(&mut doc, 0, "a/b");
    set(&mut doc, 1, "A?b");
    set(&mut doc, 2, "a_b_normal");
    doc.layer_mut(ids[2]).unwrap().part_mut().unwrap().states = None;
    let dir = Path::new("D:/game");
    let names = |opt: &Options, src: &[std::path::PathBuf]| items(&doc, dir, opt, src).into_iter().map(|i| i.name).collect::<Vec<_>>();
    // 状態の名前まで付けた時に、重なる物も避ける
    assert_eq!(names(&Options::default(), &[]), ["a_b", "A_b_2", "a_b_normal_2"]);
    // 元の絵は上書きしない
    let opt = Options { states: false, scales: vec![1], ..Options::default() };
    assert_eq!(names(&opt, &[dir.join("A_B.png")]), ["a_b_2", "A_b_3", "a_b_normal"]);
    assert_eq!(
        (safe_name("CON", "x"), safe_name(" ..", "x"), safe_name("com1.png", "x"), safe_name("comic", "x")),
        ("_CON".into(), "x".into(), "_com1.png".into(), "comic".into())
    );
}

#[test]
fn empty_materials_are_reported() {
    let (mut doc, ids) = title();
    let p = doc.layer_mut(ids[1]).unwrap();
    p.part_mut().unwrap().no_text = true;
    p.children_mut().unwrap().retain(|l| matches!(l.content, Content::Text(_)));
    let dir = tempfile::tempdir().unwrap();
    let opt = Options::default();
    let done = write(&doc, "ui", &items(&doc, dir.path(), &opt, &[]), dir.path(), &opt, &fonts()).unwrap();
    assert_eq!((done.images, done.empty), (16, vec!["btn_continue".to_owned()]));
    assert_eq!(read(dir.path()).images.len(), 8);
}

/// 描いた絵・消した部分・ぼかし・ルビも、画面と同じ見た目で書き出される。
#[test]
fn retouched_materials_look_the_same() {
    use gd_core::{
        brush::{self, Tip, Trace},
        kurbo::{Affine, Point},
    };
    let mut doc = Document::new("絵", 400, 300, None);
    let line = |a: [f64; 2], b: [f64; 2], size: f64| {
        let mut t = Trace::new(Affine::IDENTITY, 0.5, 0.0, [0, 0, 400, 300]);
        [a, b].iter().for_each(|p| t.push(Tip { at: Point::new(p[0], p[1]), size, flow: 1.0 }));
        t.finish();
        t
    };
    let mut px = Cells::<4>::default();
    line([60.0, 60.0], [180.0, 90.0], 30.0).apply(&Cells::default(), &mut px, brush::paint(Color::hex(0xff8040), 0.8));
    let id = doc.new_id();
    let mut l = Layer::new(id, Content::Paint { px: Arc::new(px) });
    l.effects.blur = 4.0;
    l.effects.strokes.push(Stroke { width: 4.0, color: Color::WHITE, corner: Default::default() });
    doc.screens[0].layers.push(l);
    doc.set_export_name(id, "splash").unwrap();

    let id = doc.new_id();
    let mut l = Layer::new(id, Content::Shape(Shape { w: 120.0, h: 100.0, fill: Fill::Solid(Color::hex(0x3050d0)), ..Default::default() }));
    l.xf = Xf::at(240.0, 30.0);
    let mut mask = l.new_mask();
    let mut hide = Cells::<1>::default();
    line([20.0, 20.0], [90.0, 80.0], 24.0).apply(&Cells::default(), &mut hide, brush::hide(1.0));
    mask.hide = Arc::new(hide);
    l.mask = Some(mask);
    doc.screens[0].layers.push(l);
    doc.set_export_name(id, "panel").unwrap();

    let id = doc.new_id();
    let mut t = Text {
        text: "設定をはじめる".into(),
        font: "BIZ UDPGothic".into(),
        weight: 400,
        size: 40.0,
        fill: Fill::Solid(Color::BLACK),
        align: Align::Start,
        vertical: false,
        line_height: 1.25,
        spacing: 0.0,
        ..Default::default()
    };
    t.set_ruby(0, "設定".len(), "はじ");
    let mut l = Layer::new(id, Content::Text(t));
    l.xf = Xf::at(40.0, 200.0);
    doc.screens[0].layers.push(l);
    doc.set_export_name(id, "label").unwrap();

    let dir = tempfile::tempdir().unwrap();
    let opt = Options::default();
    let done = write(&doc, "絵", &items(&doc, dir.path(), &opt, &[]), dir.path(), &opt, &fonts()).unwrap();
    assert!(done.empty.is_empty());
    let l = read(dir.path());
    let want = picture(&doc);
    assert!(want.chunks_exact(4).filter(|p| p[3] > 0).count() > 10000);
    assert!(differ(&assemble(dir.path(), &l, "normal", 1).px, &want).0 <= 2);
}

/// 画像に入れない文字のルビは、文字数で数えた位置と読みで渡す。
#[test]
fn ruby_is_told_to_the_game() {
    let (mut doc, ids) = title();
    let p = doc.layer_mut(ids[2]).unwrap();
    p.part_mut().unwrap().no_text = true;
    p.visit_mut(&mut |l| {
        if let Content::Text(t) = &mut l.content {
            t.text = "の設定".into();
            t.set_ruby("の".len(), t.text.len(), "はじ");
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let opt = Options::default();
    write(&doc, "ui", &items(&doc, dir.path(), &opt, &[]), dir.path(), &opt, &fonts()).unwrap();
    let l = read(dir.path());
    let t = &l.images.iter().find(|i| i.name == "btn_settings").unwrap().texts[0];
    assert_eq!(t.ruby, [gd_export::RubyInfo { start: 1, length: 2, text: "はじ".into() }]);
    assert!(l.images.iter().filter(|i| i.name != "btn_settings").all(|i| i.texts.is_empty()));
}

/// 素材に付けるSVGは、同じ素材のPNGと同じ大きさ・同じ見た目になる。
#[test]
fn vector_materials_match_the_pictures() {
    let (d, _) = title();
    let dir = tempfile::tempdir().unwrap();
    for atlas in [false, true] {
        let dir = dir.path().join(if atlas { "atlas" } else { "each" });
        let opt = Options { scales: vec![1], svg: true, atlas, ..Default::default() };
        let list = items(&d, &dir, &opt, &[]);
        let done = write(&d, "タイトル", &list, &dir, &opt, &fonts()).unwrap();
        assert_eq!((done.images, done.notes.len()), (if atlas { 13 } else { 24 }, 0));
        for f in files(&list, "タイトル", &opt) {
            assert!(dir.join(&f).exists(), "{f}がない");
        }
        let l = read(&dir);
        let shown: Vec<&Image> = l.images.iter().filter(|i| i.files.contains_key("svg")).collect();
        assert_eq!(shown.len(), 12);
        if atlas {
            continue;
        }
        for i in shown {
            let text = std::fs::read_to_string(dir.join(&i.files["svg"])).unwrap();
            let t = resvg::usvg::Tree::from_str(&text, &Default::default(), &Default::default()).unwrap();
            let p = open(&dir.join(&i.files["1x"]));
            assert_eq!((t.size().width() as usize, t.size().height() as usize), (p.w, p.h), "{}", i.files["svg"]);
            let mut m = resvg::tiny_skia::Pixmap::new(p.w as u32, p.h as u32).unwrap();
            resvg::render(&t, Default::default(), &mut m.as_mut());
            let on = |c: u8, a: u8| (c as i32 * a as i32 + 255 * (255 - a as i32)) / 255;
            let sum: i64 = m
                .pixels()
                .iter()
                .zip(p.px.chunks_exact(4))
                .map(|(a, b)| {
                    let a = a.demultiply();
                    [(a.red(), b[0]), (a.green(), b[1]), (a.blue(), b[2])].map(|(x, y)| (on(x, a.alpha()) - on(y, b[3])).abs()).into_iter().max().unwrap() as i64
                })
                .sum();
            let mean = sum as f64 / (p.w * p.h) as f64;
            // 描く部品が違うので、輪郭のにじみ方だけは少し違う
            assert!(mean < 1.5, "{} 平均{mean:.3}", i.files["svg"]);
        }
    }
}
