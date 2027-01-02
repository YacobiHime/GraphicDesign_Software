//! 動く立ち絵の検査。

use std::sync::Arc;

use gd_core::*;
use gd_render::{Grade, Puppet, Renderer};
use gd_text::Fonts;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files::<&str>(&[]))
}
fn flat(d: &Document) -> Vec<u8> {
    Renderer::new(fonts()).scenes(d).remove(0).flatten()
}
fn save(name: &str, w: u32, h: u32, px: &[u8]) {
    if let Some(d) = std::env::var_os("GD_OUT") {
        std::fs::write(std::path::Path::new(&d).join(format!("{name}.png")), gd_png(w, h, px)).unwrap();
    }
}
/// 圧縮しないPNG。検査の絵を見るためだけに使う
fn gd_png(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    let crc = |b: &[u8]| {
        !b.iter().fold(!0u32, |c, b| {
            let mut c = c ^ *b as u32;
            (0..8).for_each(|_| c = if c & 1 > 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 });
            c
        })
    };
    let mut raw = vec![];
    px.chunks_exact(w as usize * 4).for_each(|r| {
        raw.push(0);
        raw.extend_from_slice(r)
    });
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), v| ((a + *v as u32) % 65521, (b + (a + *v as u32) % 65521) % 65521));
    let mut z = vec![0x78, 1];
    let n = raw.chunks(65535).count();
    raw.chunks(65535).enumerate().for_each(|(i, c)| {
        z.push((i + 1 == n) as u8);
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    });
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = vec![];
    head.extend(w.to_be_bytes());
    head.extend(h.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    for (k, d) in [(b"IHDR", head), (b"IDAT", z), (b"IEND", vec![])] {
        out.extend((d.len() as u32).to_be_bytes());
        let mut c = k.to_vec();
        c.extend(d);
        out.extend(&c);
        out.extend(crc(&c).to_be_bytes());
    }
    out
}
fn puppet(d: &Document, k: f64) -> Puppet {
    Puppet::new(d, d.screens[0].id, k, fonts()).unwrap()
}
fn posed(p: &mut Puppet, pose: Pose) -> Vec<u8> {
    p.draw(&Frame { pose, ..Default::default() })
}
/// 白の上に置いた見た目の、差の平均
fn differ(a: &[u8], b: &[u8]) -> f64 {
    let on = |p: &[u8], i: usize| (p[i] as i32 * p[3] as i32 + 255 * (255 - p[3] as i32)) / 255;
    a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(a, b)| (0..3).map(|i| (on(a, i) - on(b, i)).abs()).max().unwrap() as f64).sum::<f64>() / (a.len() / 4) as f64
}

#[test]
fn at_rest_it_looks_like_the_picture() {
    let d = figure();
    let mut p = puppet(&d, 1.0);
    let (a, b) = (flat(&d), posed(&mut p, Pose::default()));
    assert!(differ(&a, &b) < 0.05, "{}", differ(&a, &b));
    // 半分にしても、同じ大きさ
    let mut h = puppet(&d, 0.5);
    assert_eq!((h.size(), posed(&mut h, Pose::default()).len()), ((500, 600), 500 * 600 * 4));
}

#[test]
fn poses_move_the_right_parts() {
    let d = figure();
    let mut p = puppet(&d, 0.5);
    let (w, h) = p.size();
    let rest = posed(&mut p, Pose::default());
    let n = Pose::default();
    let mut shots = vec![("0-rest", n)];
    shots.extend([
        ("1-turn", Pose { turn: 1.0, ..n }),
        ("2-turn", Pose { turn: -1.0, look_x: -1.0, ..n }),
        ("3-up", Pose { nod: 1.0, mouth: 1.0, ..n }),
        ("4-down", Pose { nod: -1.0, eyes: 0.5, brow: -1.0, ..n }),
        ("5-tilt", Pose { tilt: 1.0, eyes: 0.0, mouth: 0.6, brow: 1.0, ..n }),
        ("6-lean", Pose { lean: 1.0, arm_l: 0.8, arm_r: -0.5, ..n }),
        ("7-jump", Pose { jump: 1.0, ..n }),
    ]);
    for (name, pose) in shots {
        let px = posed(&mut p, pose);
        save(name, w, h, &px);
        assert!(name == "0-rest" || differ(&px, &rest) > 0.4, "{name}: 動いていない");
        // 足元は、つながったまま
        let foot = |px: &[u8]| px[((h - 1) * w * 4) as usize..].chunks_exact(4).filter(|p| p[3] > 200).count() as i32;
        assert!((foot(&px) - foot(&rest)).abs() < if name == "6-lean" { 60 } else { 4 }, "{name}: 足元が動いた");
    }
    // 目の高さの色：閉じると、白目も瞳も消える
    let whites = |px: &[u8]| px.chunks_exact(4).skip((200 * w) as usize).take((50 * w) as usize).filter(|p| p[0] > 250 && p[1] > 250 && p[2] > 250 && p[3] > 250).count();
    let shut = posed(&mut p, Pose { eyes: 0.0, ..n });
    assert!(whites(&rest) > 400 && whites(&shut) < 20, "{} {}", whites(&rest), whites(&shut));
    // 揺れ
    let sway = p.draw(&Frame { lag: [1.0; 4], ..Default::default() });
    save("8-sway", w, h, &sway);
    assert!(differ(&sway, &rest) > 0.5);
}

#[test]
fn a_well_made_figure_passes_the_check() {
    let d = figure();
    let id = d.screens[0].id;
    for k in [0.4, 0.8] {
        let f = puppet(&d, k).check(&d, id);
        assert!(f.is_empty(), "{f:#?}");
    }
}

fn found(d: &Document) -> Vec<gd_render::Finding> {
    puppet(d, 0.5).check(d, d.screens[0].id)
}
fn by_name<'a>(d: &'a mut Document, n: &str) -> &'a mut Layer {
    d.screens[0].layers.iter_mut().find(|l| l.name == n).unwrap()
}

#[test]
fn the_check_finds_what_is_missing() {
    // 顔がない
    let mut d = figure();
    d.screens[0].layers.retain(|l| l.role != Some(Role::Face));
    let f = found(&d);
    assert_eq!((f[0].grade, f[0].role), (Grade::Stop, Some(Role::Face)));
    // 「この絵にはない」とした物は、聞かない
    let mut d = figure();
    d.screens[0].layers.retain(|l| l.role != Some(Role::Brow));
    assert_eq!(found(&d).iter().map(|f| f.role).collect::<Vec<_>>(), [Some(Role::Brow)]);
    d.screens[0].motion.as_mut().unwrap().skip.push(Role::Brow);
    assert!(found(&d).is_empty());
    // おでこがない
    let mut d = figure();
    let l = by_name(&mut d, "顔");
    if let Content::Shape(s) = &mut l.content {
        let k = 0.63;
        (l.xf.y, s.h) = (l.xf.y + s.h * (1.0 - k), s.h * k);
    }
    let f = found(&d);
    assert!(f.iter().any(|f| f.text.contains("おでこ") && f.area.is_some()), "{f:#?}");
    // 首が短い
    let mut d = figure();
    let l = by_name(&mut d, "首");
    if let Content::Shape(s) = &mut l.content {
        (l.xf.y, s.h) = (l.xf.y + 120.0, s.h - 120.0);
    }
    let f = found(&d);
    assert!(f.iter().any(|f| f.role == Some(Role::Neck)), "{f:#?}");
    // 役割のないレイヤーと、はみ出す瞳
    let mut d = figure();
    by_name(&mut d, "リボン（揺れる飾り）").role = None;
    by_name(&mut d, "瞳").clip = false;
    let f = found(&d);
    assert!(f.iter().any(|f| f.layers.len() == 1 && f.text.contains("リボン")) && f.iter().any(|f| f.text.contains("クリッピング")), "{f:#?}");
}

#[test]
fn folders_and_blends_stay_as_they_are() {
    // フォルダに入れて役割をフォルダに付けても、同じに見える
    let mut d = figure();
    let list = std::mem::take(&mut d.screens[0].layers);
    let (head, body): (Vec<Layer>, Vec<Layer>) = list.into_iter().partition(|l| l.role.is_some_and(|r| r.on_head() && r != Role::HairBack));
    let mut f = Layer::new(900, Content::Folder(Folder::new(head)));
    (f.name, f.role) = ("頭".into(), Some(Role::Face));
    d.screens[0].layers = body;
    d.screens[0].layers.push(f);
    let glow = Finish::new(FinishKind::Tint);
    d.screens[0].layers.push(Layer::new(901, Content::Finish(glow)));
    let mut p = puppet(&d, 1.0);
    assert!(differ(&flat(&d), &posed(&mut p, Pose::default())) < 0.1);
    // 押した所のパーツが分かる
    let at = p.pick(gd_core::kurbo::Point::new(500.0, 1000.0)).and_then(|i| d.role_of(i));
    assert_eq!(at, Some(Role::Body));
}

#[test]
fn odd_pictures_do_not_stop_it() {
    // 空、1枚だけ、画面の外
    let mut d = Document::new("a", 300, 200, None);
    let mut p = puppet(&d, 1.0);
    assert!(!p.alive() && posed(&mut p, Pose::default()).iter().all(|v| *v == 0));
    for r in Role::ALL {
        let mut l = Layer::new(5, Content::Shape(Shape { kind: ShapeKind::Ellipse, w: 90.0, h: 3.0, fill: Fill::Solid(Color::BLACK), ..Default::default() }));
        (l.role, l.xf) = (Some(*r), Xf::at(-40.0, 199.0));
        d.screens[0].layers = vec![l];
        let mut p = puppet(&d, 0.37);
        for t in presets().iter().take(3) {
            p.draw(&t.frames(5.0, &Tune::default())[2]);
        }
        p.check(&d, 1);
    }
}

#[test]
#[ignore = "速さを測る"]
fn speed() {
    let mut big = figure();
    let s = &mut big.screens[0];
    (s.width, s.height) = (4000, 4800);
    s.layers.iter_mut().for_each(|l| l.transform(Default::default(), 4.0, 0.0));
    for (d, k) in [(figure(), 0.75), (big, 0.1875)] {
        let t = std::time::Instant::now();
        let mut p = puppet(&d, k);
        let a = t.elapsed();
        let f = presets()[0].frames(30.0, &Tune::default());
        let t = std::time::Instant::now();
        f.iter().take(60).for_each(|f| drop(p.draw(f)));
        let b = t.elapsed() / 60;
        let t = std::time::Instant::now();
        p.check(&d, 1);
        println!("{k}: 用意{a:.0?} 1コマ{b:.1?} 点検{:.0?}", t.elapsed());
    }
}

#[test]
fn faces_and_clothes_can_be_switched() {
    let d = cast();
    let id = d.screens[0].id;
    let script = d.script(id);
    assert_eq!(script.feels.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["ふつう", "笑顔"]);
    assert_eq!(script.switches.iter().map(|s| (s.name.as_str(), s.options.len())).collect::<Vec<_>>(), [("表情", 2), ("リボン", 2)]);
    assert!(d.unassigned(id).is_empty());
    let mut p = puppet(&d, 0.5);
    let (w, h) = p.size();
    let n = Pose::default();
    // 初めは、差分のない見本と同じ
    let rest = posed(&mut p, n);
    let mut plain = puppet(&figure(), 0.5);
    assert!(differ(&rest, &posed(&mut plain, n)) < 0.05);
    let mut worn: Worn = script.switches.iter().map(|s| (s.id, s.now)).collect();
    let pick = |s: &Switch, n: &str| s.options.iter().find(|o| o.1 == n).map(|o| o.0);
    worn[0].1 = pick(&script.switches[0], "笑顔");
    p.set_worn(&worn);
    let smile = posed(&mut p, n);
    save("f-smile", w, h, &smile);
    // 閉じた目だけの表情では、目を開く姿勢でも閉じた目が見える
    let whites = |px: &[u8]| px.chunks_exact(4).skip((200 * w) as usize).take((50 * w) as usize).filter(|p| p[0] > 250 && p[1] > 250 && p[2] > 250 && p[3] > 250).count();
    assert!(differ(&smile, &rest) > 0.3 && whites(&smile) < 20, "{}", whites(&smile));
    worn[1].1 = pick(&script.switches[1], "青");
    p.set_worn(&worn);
    let blue = posed(&mut p, n);
    save("f-blue", w, h, &blue);
    let count = |px: &[u8]| px.chunks_exact(4).filter(|p| p[2] > 200 && p[0] < 60 && p[3] > 250).count();
    assert!(count(&blue) > 300 && count(&smile) == 0);
    // 「なし」も選べる。点検は、ふだんの見え方で行い、終わると元に戻る
    worn[1].1 = None;
    p.set_worn(&worn);
    assert!(count(&posed(&mut p, n)) == 0);
    let found = p.check(&d, id);
    assert!(found.iter().all(|f| f.grade == Grade::Hint), "{found:?}");
    worn[1].1 = pick(&script.switches[1], "青");
    p.set_worn(&worn);
    assert_eq!(posed(&mut p, n), blue);
}

#[test]
fn finishes_are_baked_for_the_web() {
    let mut d = figure();
    let id = d.screens[0].id;
    let n = d.new_id();
    d.screens[0].layers.push(Layer::new(n, Content::Finish(Finish::new(FinishKind::Invert))));
    let mut a = puppet(&d, 0.5);
    let mut b = Puppet::for_web(&d, id, 0.5, fonts()).unwrap();
    let pose = Pose { turn: 0.6, ..Default::default() };
    let (x, y) = (posed(&mut a, pose), posed(&mut b, pose));
    assert!(differ(&x, &posed(&mut puppet(&figure(), 0.5), pose)) > 20.0, "反転していない");
    // 頬は乗算で重ねているので、そこだけは少し違う
    assert!(differ(&x, &y) < 1.0, "{}", differ(&x, &y));
}
