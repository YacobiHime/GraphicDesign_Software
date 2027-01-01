//! 「変形」の道具を、画面で操作する検査。
mod common;

use std::sync::Arc;

use common::*;
use eframe::egui::{Key, Modifiers};
use gd_app::{commands::Cmd, state::Tool, warp::Way};
use gd_core::{
    kurbo::{Point, Rect},
    *,
};

const NONE: Modifiers = Modifiers::NONE;

/// 左半分が赤、右半分が青の絵
fn art(w: u32, h: u32) -> Asset {
    let px = (0..w * h).flat_map(|i| if i % w < w / 2 { [220, 30, 30, 255] } else { [30, 30, 220, 255] }).collect();
    Asset { name: "絵".into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }
}
/// 100,100から300×200で見える絵
fn with_art(k: u32) -> Document {
    let mut pic = Layer::new(1, Content::Image { asset: 50, nine: None });
    pic.xf = Xf::at(100.0, 100.0);
    (pic.xf.sx, pic.xf.sy) = (1.0 / k as f64, 1.0 / k as f64);
    let mut d = page(vec![pic]);
    d.assets.insert(50, Arc::new(art(300 * k, 200 * k)));
    d
}
fn color(s: &mut Window, x: f64, y: f64) -> [u8; 3] {
    let t = s.tab();
    let p = Point::new(x, y) + t.doc.screens[0].origin();
    t.color_at(p).map_or([0; 3], |c| [c.0[0], c.0[1], c.0[2]])
}
const RED: [u8; 3] = [220, 30, 30];
const BLUE: [u8; 3] = [30, 30, 220];
const WHITE: [u8; 3] = [255; 3];

fn asset(s: &mut Window, id: Id) -> Arc<Asset> {
    let d = s.doc();
    d.assets[&d.layer(id).unwrap().asset().unwrap()].clone()
}

#[test]
fn corners_pull_the_picture_and_go_back_sharp() {
    let mut s = start(None);
    s.open("a", with_art(1));
    s.tab().select(vec![1]);
    s.key(NONE, Key::W);
    assert!(s.app().tool == Tool::Warp);
    let first = asset(&mut s, 1);
    s.drag([400.0, 100.0], [480.0, 60.0]);
    assert_eq!((color(&mut s, 440.0, 110.0), color(&mut s, 110.0, 110.0), color(&mut s, 430.0, 290.0)), (BLUE, RED, WHITE));
    // つまみは、動かした所に残る
    s.drag([480.0, 60.0], [500.0, 50.0]);
    assert_eq!(color(&mut s, 470.0, 90.0), BLUE);
    let a = asset(&mut s, 1);
    assert!(Arc::ptr_eq(&a.flat().pixels, &first.pixels), "元の画素が残っている");
    assert_eq!(s.doc().assets.len(), 1, "使わなくなった絵は残さない");
    // 1回戻すと、つまみも前の場所に戻る
    s.key(CTRL, Key::Z);
    s.drag([480.0, 60.0], [400.0, 100.0]);
    let b = asset(&mut s, 1);
    assert!(b.warp.is_none() && b.pixels == first.pixels, "元の場所へ戻すと、元の絵になる");
    s.key(CTRL, Key::Z);
    s.key(CTRL, Key::Z);
    assert!(asset(&mut s, 1).warp.is_none() && !s.app().enabled(Cmd::Undo));
    // やり直して、命令でも元の形に戻せる
    s.key(CTRL, Key::Y);
    assert!(s.app().enabled(Cmd::Unwarp));
    s.press("元の形に戻す");
    assert!(Arc::ptr_eq(&asset(&mut s, 1).pixels, &first.pixels) && !s.app().enabled(Cmd::Unwarp));
    s.key(NONE, Key::Enter);
    assert!(s.app().tool == Tool::Select);
}

#[test]
fn a_corner_never_turns_the_picture_inside_out() {
    let mut s = start(None);
    s.open("a", with_art(1));
    s.tab().select(vec![1]);
    s.run(Cmd::Tool(Tool::Warp));
    s.drag([100.0, 100.0], [500.0, 400.0]);
    let a = asset(&mut s, 1);
    assert!(a.width < 400 && a.height < 300 && color(&mut s, 380.0, 280.0) == BLUE);
    s.key(CTRL, Key::Z);
    // Altで奥行きを付けると、左右が同じだけ縮む
    s.hold(Modifiers::ALT);
    s.drag([100.0, 100.0], [160.0, 100.0]);
    s.hold(NONE);
    assert_eq!((color(&mut s, 140.0, 105.0), color(&mut s, 360.0, 105.0), color(&mut s, 170.0, 105.0), color(&mut s, 330.0, 105.0)), (WHITE, WHITE, RED, BLUE));
    // Escで、引いている途中の変形をやめる
    let was = s.doc().clone();
    let (a, b) = (s.at(400.0, 300.0), s.at(430.0, 340.0));
    s.h.event(eframe::egui::Event::PointerMoved(a));
    s.steps(1);
    s.button(a, eframe::egui::PointerButton::Primary, true);
    s.h.event(eframe::egui::Event::PointerMoved(b));
    s.steps(2);
    assert!(*s.doc() != was);
    s.key(NONE, Key::Escape);
    s.button(b, eframe::egui::PointerButton::Primary, false);
    assert!(*s.doc() == was && s.app().tool == Tool::Warp);
    s.drag([400.0, 300.0], [420.0, 300.0]);
    assert_eq!((color(&mut s, 412.0, 297.0), color(&mut s, 330.0, 105.0)), (BLUE, BLUE));
}

#[test]
fn the_net_bends_where_it_is_held() {
    let mut s = start(None);
    s.open("a", with_art(1));
    s.tab().select(vec![1]);
    s.run(Cmd::Tool(Tool::Warp));
    s.press("網の目をつまんで、布のように曲げる");
    // つまみの間をつまんでも、絵がちょうど付いてくる（赤と青の境目）
    s.drag([250.0, 150.0], [290.0, 150.0]);
    assert_eq!((color(&mut s, 284.0, 150.0), color(&mut s, 296.0, 150.0)), (RED, BLUE));
    // 角は動かない
    assert_eq!((color(&mut s, 103.0, 103.0), color(&mut s, 397.0, 297.0)), (RED, BLUE));
    let a = asset(&mut s, 1);
    s.press("細かく曲げる");
    assert!(asset(&mut s, 1) == a, "つまみの数を変えただけでは、絵は変わらない");
    s.drag([400.0, 300.0], [440.0, 320.0]);
    assert_eq!((color(&mut s, 430.0, 312.0), color(&mut s, 284.0, 150.0)), (BLUE, RED));
}

#[test]
fn rubbing_moves_line_and_color_together() {
    let mut d = with_art(1);
    // 塗りの境目に、手描きの線を重ねる
    let line = Cells::from_flat(0, 245, 100, 10, 200, &[0, 0, 0, 255].repeat(2000));
    let ink = Layer::new(2, Content::Paint { px: Arc::new(line) });
    let kids = vec![d.screens[0].layers.remove(0), ink];
    d.screens[0].layers.push(Layer::new(3, Content::Folder(Folder::new(kids))));
    let mut s = start(None);
    s.open("a", d);
    s.tab().select(vec![2]);
    s.run(Cmd::Tool(Tool::Warp));
    s.press("丸いペン先でなぞって、少しずつ形を直す");
    s.press("フォルダごと変形する");
    assert_eq!(s.tab().sel, [3]);
    s.app().set.warp.brush.opacity = 100.0;
    let was = s.doc().clone();
    s.drag([250.0, 200.0], [280.0, 200.0]);
    let edge = |s: &mut Window| (200..330).find(|&x| color(s, x as f64, 200.0) == [0; 3]).unwrap();
    let x = edge(&mut s);
    assert!((258..277).contains(&x), "{x}");
    // 線のすぐ左は赤、すぐ右は青のまま
    assert_eq!((color(&mut s, x as f64 - 3.0, 200.0), color(&mut s, x as f64 + 14.0, 200.0)), (RED, BLUE));
    assert_eq!(color(&mut s, 250.0, 110.0), [0; 3]);
    assert!(matches!(s.doc().layer(2).unwrap().content, Content::Paint { .. }), "描いた絵のまま");
    // 元の形へ戻すブラシ
    s.press("なぞった所を、変形する前の形に近づける");
    for _ in 0..12 {
        s.drag([262.0, 196.0], [268.0, 204.0]);
    }
    assert!((243..250).contains(&edge(&mut s)), "{}", edge(&mut s));
    for _ in 0..13 {
        s.key(CTRL, Key::Z);
    }
    assert!(*s.doc() == was);
}

#[test]
fn the_edge_of_the_screen_stays_put() {
    let mut d = page(vec![Layer::new(1, Content::Image { asset: 50, nine: None })]);
    d.assets.insert(50, Arc::new(art(800, 600)));
    let mut s = start(None);
    s.open("a", d);
    s.tab().select(vec![1]);
    s.app().set.warp.way = Way::Rub;
    s.run(Cmd::Tool(Tool::Warp));
    s.drag([30.0, 300.0], [120.0, 300.0]);
    for y in [260.0, 300.0, 340.0] {
        assert_eq!(color(&mut s, 0.5, y), RED);
    }
    assert!(asset(&mut s, 1).warp.is_some());
    s.key(CTRL, Key::Z);
    s.app().set.warp.pin = false;
    s.drag([30.0, 300.0], [120.0, 300.0]);
    assert_eq!(color(&mut s, 0.5, 300.0), WHITE);
}

#[test]
fn words_shapes_and_masks_bend_as_well() {
    let mut a = shape(1, 100.0, 100.0, 200.0, 100.0, 0x20a040);
    // 右半分を隠すマスク
    a.mask = Some(a.new_mask());
    let at = a.mask_affine().unwrap().inverse() * Point::new(200.0, 100.0);
    a.mask.as_mut().unwrap().hide = Arc::new(Cells::from_flat(0, at.x as i32, at.y as i32, 100, 100, &[255; 10000]));
    let t = text(2, 100.0, 300.0, 80.0, "月夜の魔法");
    let mut s = start(None);
    s.open("a", page(vec![a, t]));
    let green = [0x20, 0xa0, 0x40];
    assert_eq!((color(&mut s, 150.0, 150.0), color(&mut s, 250.0, 150.0)), (green, WHITE));
    s.tab().select(vec![1]);
    s.run(Cmd::Tool(Tool::Warp));
    // 左の辺を引くと、マスクの境目（200）も一緒に伸びて180になる
    s.drag([100.0, 150.0], [60.0, 150.0]);
    assert_eq!((color(&mut s, 70.0, 150.0), color(&mut s, 175.0, 150.0), color(&mut s, 185.0, 150.0)), (green, green, WHITE));
    assert!(matches!(&s.doc().layer(1).unwrap().content, Content::Shape(s) if s.kind == ShapeKind::Path));
    // グラデーションは、形と一緒に動く
    s.key(CTRL, Key::Z);
    let blend = Fill::grad(Color::hex(0xff0000), Color::hex(0x0000ff));
    s.tab().edit_sel("塗り", None, |l| *l.fill_mut().unwrap() = blend);
    s.steps(2);
    s.drag([170.0, 130.0], [170.0, 230.0]);
    assert_eq!(s.doc().layer(1).unwrap().fill_ref(), Some(&blend));

    s.tab().select(vec![2]);
    s.steps(2);
    let b = s.tab().bounds(2).unwrap() - s.doc().screens[0].origin();
    s.drag([b.x1, b.y0], [b.x1, b.y0 - 60.0]);
    let c = s.tab().bounds(2).unwrap() - s.doc().screens[0].origin();
    assert!(c.y0 < b.y0 - 15.0 && c.y1 > b.y1 - 30.0 && c.x0 > b.x0 - 5.0, "{b:?} {c:?}");
    let l = s.doc().layer(2).unwrap().clone();
    assert!(matches!(&l.content, Content::Shape(_)) && s.doc().layer_name(&l) == "月夜の魔法");
    assert!(s.app().toast.as_ref().unwrap().text.contains("文字を曲げる"));
    s.key(CTRL, Key::Z);
    assert!(matches!(&s.doc().layer(2).unwrap().content, Content::Text(_)));
}

#[test]
fn a_big_picture_is_quick_and_ends_at_full_detail() {
    let mut s = start(None);
    s.open("a", with_art(12));
    s.tab().select(vec![1]);
    s.run(Cmd::Tool(Tool::Warp));
    let (a, b) = (s.at(400.0, 300.0), s.at(440.0, 330.0));
    s.h.event(eframe::egui::Event::PointerMoved(a));
    s.steps(1);
    s.button(a, eframe::egui::PointerButton::Primary, true);
    s.h.event(eframe::egui::Event::PointerMoved(b));
    s.steps(2);
    let x = asset(&mut s, 1);
    assert!(x.width < 2100, "引いている間は粗い {}", x.width);
    let quick = color(&mut s, 420.0, 312.0);
    s.button(b, eframe::egui::PointerButton::Primary, false);
    s.steps(1);
    let x = asset(&mut s, 1);
    assert!(x.width > 4000 && x.flat().width == 3600);
    assert_eq!((quick, color(&mut s, 420.0, 312.0)), (BLUE, BLUE));
}

#[test]
fn it_says_why_it_cannot_bend() {
    let mut d = with_art(1);
    d.layer_mut(1).unwrap().locked = true;
    let thin = shape(2, 500.0, 100.0, 1.0, 100.0, 0);
    d.screens[0].layers.push(thin);
    let mut s = start(None);
    s.open("a", d);
    s.run(Cmd::Tool(Tool::Warp));
    s.click(600.0, 500.0);
    assert!(s.app().toast.as_ref().unwrap().text.contains("上で押して"));
    s.tab().select(vec![1]);
    s.click(200.0, 200.0);
    assert!(s.app().toast.as_ref().unwrap().text.contains("固定"));
    s.tab().select(vec![2]);
    s.click(600.0, 500.0);
    assert!(s.app().toast.as_ref().unwrap().text.contains("細すぎて"));
    // 何も選んでいなければ、押した物を選ぶ
    s.tab().doc.layer_mut(1).unwrap().locked = false;
    s.tab().select(vec![]);
    s.click(200.0, 200.0);
    assert_eq!(s.tab().sel, [1]);
    assert_eq!(s.tab().bounds(1).map(|b| b.size()), Some(Rect::new(0.0, 0.0, 300.0, 200.0).size()));
}

#[test]
#[ignore = "速さを測る"]
fn speed_on_a_big_picture() {
    for (k, name) in [(8, "2400×1600"), (16, "4800×3200")] {
        for way in [Way::Corners, Way::Net, Way::Rub] {
            let mut s = start(None);
            s.open("a", with_art(k));
            s.tab().select(vec![1]);
            s.app().set.warp.way = way;
            s.run(Cmd::Tool(Tool::Warp));
            let a = s.at(if way == Way::Rub { 300.0 } else { 400.0 }, if way == Way::Rub { 200.0 } else { 300.0 });
            s.h.event(eframe::egui::Event::PointerMoved(a));
            s.steps(1);
            s.button(a, eframe::egui::PointerButton::Primary, true);
            let t = std::time::Instant::now();
            for i in 1..=10 {
                s.h.event(eframe::egui::Event::PointerMoved(a + eframe::egui::vec2(i as f32 * 3.0, i as f32 * 2.0)));
                s.steps(1);
            }
            let each = t.elapsed() / 10;
            let t = std::time::Instant::now();
            s.button(a + eframe::egui::vec2(30.0, 20.0), eframe::egui::PointerButton::Primary, false);
            s.steps(2);
            println!("{name} {way:?} 1コマ {each:.1?} 離した時 {:.1?}", t.elapsed());
            let x = asset(&mut s, 1);
            assert!(x.warp.is_some() && x.width > 290 * k, "{} {}", x.warp.is_some(), x.width);
        }
    }
}

/// 隠している表情の差分も一緒に動き、9スライスで伸ばした絵も変形でき、開き直しても同じ。
#[test]
fn hidden_faces_and_stretched_frames_follow() {
    let mut d = with_art(1);
    let mut hidden = d.screens[0].layers[0].clone();
    (hidden.id, hidden.visible) = (2, false);
    let base = d.screens[0].layers.remove(0);
    d.screens[0].layers.push(Layer::new(3, Content::Folder(Folder::new(vec![base, hidden]))));
    let slice = Slice { left: 20.0, top: 20.0, right: 20.0, bottom: 20.0, ..Default::default() };
    let mut frame = Layer::new(4, Content::Image { asset: 50, nine: Some(Nine { width: 340, height: 100, slice }) });
    frame.xf = Xf::at(420.0, 400.0);
    d.screens[0].layers.push(frame);
    let mut s = start(None);
    s.open("a", d);
    s.tab().select(vec![3]);
    s.run(Cmd::Tool(Tool::Warp));
    s.drag([400.0, 100.0], [440.0, 60.0]);
    let (a, b) = (asset(&mut s, 1), asset(&mut s, 2));
    assert!(a.warp.is_some() && a.pixels == b.pixels && a.origin == b.origin);
    s.tab().select(vec![4]);
    s.steps(2);
    s.drag([760.0, 400.0], [700.0, 440.0]);
    let c = asset(&mut s, 4);
    assert_eq!((c.flat().width, c.flat().height), (340, 100));
    assert!(matches!(s.doc().layer(4).unwrap().content, Content::Image { nine: None, .. }));
    assert!(s.app().toast.as_ref().unwrap().text.contains("角を保って"));
    let dir = tempfile::tempdir().unwrap();
    gd_io::Saver::default().save(s.doc(), &dir.path().join("a.gda"), None).unwrap();
    let got = gd_io::load(&dir.path().join("a.gda")).unwrap().document;
    for (id, a) in &s.doc().assets {
        let b = &got.assets[id];
        assert_eq!((&a.pixels, &a.flat().pixels, a.warp.is_some()), (&b.pixels, &b.flat().pixels, b.warp.is_some()));
    }
    // 開き直した後に四隅を戻す操作をしても、元の画素から作られる
    s.open("b", got);
    s.tab().select(vec![1]);
    s.run(Cmd::Unwarp);
    assert!(asset(&mut s, 1).pixels == asset(&mut s, 2).flat().pixels);
}

/// 表示を回したり反転したりしていても、つまみは見えている所で動く。
#[test]
fn it_works_in_a_turned_view_and_on_a_turned_picture() {
    let mut d = with_art(1);
    d.layer_mut(1).unwrap().xf.rot = 20.0;
    let mut s = start(None);
    s.open("a", d);
    s.tab().select(vec![1]);
    let c = s.at(250.0, 200.0);
    s.tab().view.change(c, |v| (v.rot, v.flip) = (30.0, true));
    s.steps(2);
    s.run(Cmd::Tool(Tool::Warp));
    let o = s.doc().screens[0].origin();
    let q = s.tab().quad(&[1]).unwrap().map(|p| p - o);
    let to = q[2] + kurbo::Vec2::new(30.0, 20.0);
    s.drag([q[2].x, q[2].y], [to.x, to.y]);
    let p = to + (q[0] - to) * 0.04;
    assert_eq!(color(&mut s, p.x, p.y), BLUE);
    let p = q[0] + (to - q[0]) * 0.02;
    assert_eq!(color(&mut s, p.x, p.y), RED);
}

/// 画面を動かしたのを、変形の道具のまま戻しても、つまみの場所がずれない。
#[test]
fn it_follows_the_screen() {
    let mut s = start(None);
    s.open("a", with_art(1));
    let id = s.doc().screens[0].id;
    s.tab().edit("画面を移動", None, |d| d.screen_mut(id).unwrap().pos = [300, 200]);
    s.tab().select(vec![1]);
    s.run(Cmd::Tool(Tool::Warp));
    s.drag([400.0, 100.0], [410.0, 90.0]);
    s.key(CTRL, Key::Z);
    s.key(CTRL, Key::Z);
    assert_eq!(s.doc().screens[0].pos, [0, 0]);
    s.drag([400.0, 300.0], [440.0, 340.0]);
    assert_eq!((color(&mut s, 425.0, 325.0), color(&mut s, 103.0, 103.0)), (BLUE, RED));
}
