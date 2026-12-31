//! 図形の合体・型抜き、文字を図形に変えること、文字の曲げ方と1文字ずつの調整。

mod common;

use common::*;
use eframe::egui::{Key, Modifiers};
use gd_app::{
    commands::Cmd,
    state::{Target, Tool},
};
use gd_core::{
    kurbo::{BezPath, Rect},
    *,
};

/// 画面に出ている色
fn at(s: &mut Window, x: usize, y: usize) -> [u8; 4] {
    let t = s.tab();
    let sc = t.renderer.scenes(&t.doc).remove(0);
    sc.flatten()[(y * sc.width as usize + x) * 4..][..4].try_into().unwrap()
}
fn pixels(s: &mut Window) -> Vec<u8> {
    let t = s.tab();
    t.renderer.scenes(&t.doc).remove(0).flatten()
}
/// 違いの目立つ画素の数
fn differ(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| p.iter().zip(*q).any(|(x, y)| x.abs_diff(*y) > 48)).count()
}
fn shape_of(s: &mut Window, id: Id) -> Shape {
    let Content::Shape(x) = &s.doc().layer(id).unwrap().content else { panic!("図形になっていない") };
    x.clone()
}
fn count(s: &mut Window) -> usize {
    s.doc().screens[0].layers.len()
}
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255; 4];

fn two() -> Window {
    let mut s = start(None);
    s.open("a", page(vec![shape(1, 100.0, 100.0, 200.0, 200.0, 0xff0000), shape(2, 200.0, 200.0, 200.0, 200.0, 0x0000ff)]));
    s.tab().select(vec![1, 2]);
    s.steps(2);
    s
}

#[test]
fn four_ways_to_join() {
    // 左上だけ・重なり・右下だけ、の3か所の色
    for (how, want, left) in
        [(Join::Add, [BLUE, BLUE, BLUE], 2), (Join::Cut, [RED, WHITE, WHITE], 1), (Join::Overlap, [WHITE, BLUE, WHITE], 2), (Join::Exclude, [BLUE, WHITE, BLUE], 2)]
    {
        let mut s = two();
        s.run(Cmd::Join(how));
        assert_eq!([at(&mut s, 150, 150), at(&mut s, 250, 250), at(&mut s, 350, 350)], want, "{how:?}");
        assert_eq!((count(&mut s), s.tab().sel.clone()), (1, vec![left]), "{how:?}");
        s.run(Cmd::Undo);
        assert_eq!((count(&mut s), at(&mut s, 150, 150), at(&mut s, 250, 250)), (2, RED, BLUE));
    }
}

#[test]
fn join_buttons_appear_only_when_they_work() {
    let mut s = two();
    s.press("型抜き");
    assert_eq!((count(&mut s), at(&mut s, 250, 250)), (1, WHITE));
    assert!(!s.app().enabled(Cmd::Join(Join::Add)), "1つだけでは合わせられない");
    // 部品は、つながりが切れてしまうので対象にしない
    let mut s = two();
    s.tab().select(vec![1]);
    s.run(Cmd::MakePart);
    let part = s.tab().sel[0];
    s.tab().select(vec![part, 2]);
    assert!(!s.app().enabled(Cmd::Join(Join::Add)));
}

#[test]
fn nothing_left_changes_nothing() {
    let mut s = start(None);
    s.open("a", page(vec![shape(1, 0.0, 0.0, 50.0, 50.0, 0xff0000), shape(2, 200.0, 200.0, 50.0, 50.0, 0x0000ff)]));
    let before = s.doc().clone();
    s.tab().select(vec![1, 2]);
    s.run(Cmd::Join(Join::Overlap));
    assert_eq!(*s.doc(), before);
    assert!(s.app().toast.as_ref().unwrap().text.contains("何も残りません"));
    assert!(!s.tab().history.can_undo());
}

#[test]
fn letters_cut_a_turned_plate_and_keep_the_ramp() {
    let mut s = start(None);
    let mut plate = shape(1, 80.0, 80.0, 400.0, 200.0, 0);
    *plate.fill_mut().unwrap() = Fill::Gradient { a: Color::hex(0xff0000), b: Color::hex(0x0000ff), angle: 90.0, mid: Stops::NONE, round: false };
    plate.xf.rot = 10.0;
    plate.effects.strokes = vec![Stroke { color: Color::BLACK, width: 4.0, corner: Corner::Round }];
    s.open("a", page(vec![plate, text(2, 160.0, 160.0, 90.0, "月夜")]));
    s.tab().select(vec![1]);
    let alone = {
        s.tab().doc.layer_mut(2).unwrap().visible = false;
        let p = pixels(&mut s);
        s.tab().doc.layer_mut(2).unwrap().visible = true;
        p
    };
    s.tab().select(vec![1, 2]);
    s.run(Cmd::Join(Join::Cut));
    let l = s.doc().layer(1).unwrap().clone();
    assert!((l.xf.rot - 10.0).abs() < 1e-9 && l.effects.strokes.len() == 1);
    assert!(shape_of(&mut s, 1).more.len() > 3, "字の形の穴が開く");
    // 字から離れた所は、色も縁も変わらない
    let now = pixels(&mut s);
    let w = s.doc().screens[0].width as usize;
    for (x, y) in [(110, 120), (300, 130), (450, 200), (250, 330)] {
        let i = (y * w + x) * 4;
        assert!((0..4).all(|k| now[i + k].abs_diff(alone[i + k]) <= 2), "{x},{y}: {:?} {:?}", &now[i..i + 4], &alone[i..i + 4]);
    }
}

#[test]
fn a_ramp_stays_put_when_the_shape_shrinks() {
    let from = Rect::new(0.0, 0.0, 200.0, 100.0);
    let color = |f: &Fill, b: Rect, x: f64| {
        let Fill::Gradient { .. } = f else { return f.first().unwrap().0[0] as f64 };
        let t = ((x - b.x0) / b.width()) as f32;
        let s = f.stops();
        let i = s.partition_point(|s| s.0 <= t).clamp(1, s.len() - 1);
        let ((t0, a), (t1, b)) = (s[i - 1], s[i]);
        a.0[0] as f64 + (b.0[0] as f64 - a.0[0] as f64) * ((t - t0) / (t1 - t0)) as f64
    };
    let f = Fill::Gradient {
        a: Color::hex(0x000000),
        b: Color::hex(0x0a0a0a),
        angle: 90.0,
        mid: Stops::new(&[(0.3, Color::hex(0xf0f0f0)), (0.8, Color::hex(0x404040))]),
        round: false,
    };
    // 向き90度は、左から右。逆向きの約束なら、ここで分かる
    let to = Rect::new(20.0, 10.0, 130.0, 60.0);
    let g = f.moved(from, to);
    let turn = |f: &Fill, b: Rect, x: f64| color(f, b, x).max(0.0);
    let same = (0..=10).map(|i| 20.0 + 11.0 * i as f64).all(|x| (turn(&f, from, x) - turn(&g, to, x)).abs() < 3.0);
    let back = (0..=10).map(|i| 20.0 + 11.0 * i as f64).all(|x| (turn(&f, from, 200.0 - x) - turn(&g, to, 150.0 - x)).abs() < 3.0);
    assert!(same || back, "{g:?}");
}

#[test]
fn text_becomes_a_shape_that_looks_the_same() {
    let mut s = start(None);
    let mut t = text(1, 60.0, 60.0, 120.0, "月夜の\n魔法");
    if let Content::Text(x) = &mut t.content {
        x.fill = Fill::grad(Color::hex(0xff3300), Color::hex(0x0033ff));
        x.bend = Bend { curve: Curve::Arc, amount: 0.3, slant: 0.2, ..Default::default() };
        x.bounce(1.0);
    }
    t.xf.rot = -8.0;
    t.effects = (STYLES[2].effects)(1.0);
    s.open("a", page(vec![t]));
    let before = pixels(&mut s);
    for each in [false, true] {
        s.tab().select(vec![1]);
        s.run(Cmd::ToShape(each));
        let now = pixels(&mut s);
        if let Some(d) = std::env::var_os("GD_SHOTS") {
            let sc = s.doc().screens[0].clone();
            for (n, p) in [("before", &before), ("now", &now)] {
                std::fs::write(std::path::Path::new(&d).join(format!("{n}-{each}.png")), gd_io::png(sc.width, sc.height, p, true).unwrap()).unwrap();
            }
        }
        assert!(differ(&before, &now) < 300, "{each}: {}か所が違う", differ(&before, &now));
        let l = s.doc().layer(1).unwrap().clone();
        assert_eq!((l.is_folder(), s.doc().layer_name(&l)), (each, "月夜の 魔法".to_owned()));
        if each {
            assert_eq!(l.children().iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["月", "夜", "の", "魔", "法"]);
        } else {
            assert_eq!(s.app().tool, Tool::Pen, "すぐに点を直せる");
        }
        s.run(Cmd::Undo);
        assert_eq!(pixels(&mut s), before);
    }
}

#[test]
fn erased_part_stays_where_it_was() {
    let mut s = start(None);
    s.open("a", page(vec![text(1, 60.0, 60.0, 160.0, "月夜")]));
    s.tab().select(vec![1]);
    s.run(Cmd::Tool(Tool::Eraser));
    s.drag([60.0, 150.0], [380.0, 150.0]);
    assert!(s.doc().layer(1).unwrap().mask.is_some());
    let before = pixels(&mut s);
    for each in [false, true] {
        s.tab().select(vec![1]);
        s.run(Cmd::ToShape(each));
        let now = pixels(&mut s);
        assert!(differ(&before, &now) < 30, "{each}: {}", differ(&before, &now));
        s.run(Cmd::Undo);
    }
}

#[test]
fn every_part_of_a_letter_can_be_moved() {
    let mut s = start(None);
    // 「の」のような穴のある形。外の線と、穴の線
    let mut p = BezPath::new();
    for (b, turn) in [(Rect::new(0.0, 0.0, 300.0, 300.0), false), (Rect::new(100.0, 100.0, 200.0, 200.0), true)] {
        let mut c = [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)];
        if turn {
            c.reverse();
        }
        p.move_to(c[0]);
        c[1..].iter().for_each(|q| p.line_to(*q));
        p.close_path();
    }
    let mut l = Layer::new(1, Content::Shape(Shape { fill: Fill::Solid(Color::BLACK), ..Shape::from_path(&p) }));
    l.xf = Xf::at(100.0, 100.0);
    s.open("a", page(vec![l]));
    s.tab().select(vec![1]);
    s.run(Cmd::Tool(Tool::Pen));
    assert_eq!(at(&mut s, 280, 280), WHITE);
    // 穴の右下の点を内側へ寄せる
    s.drag([300.0, 300.0], [230.0, 230.0]);
    assert_eq!(at(&mut s, 280, 280), [0, 0, 0, 255], "穴が小さくなる");
    assert_eq!((shape_of(&mut s, 1).w, shape_of(&mut s, 1).more.len()), (300.0, 1), "外の線は動かない");
    // 穴の線の途中に点を足す
    s.click(200.0, 250.0);
    assert_eq!(shape_of(&mut s, 1).more[0].len(), 5);
    // 点を消していくと、穴がなくなる
    for _ in 0..3 {
        s.run(Cmd::DropNode);
        let x = shape_of(&mut s, 1);
        if let Some(n) = x.parts().get(1) {
            let q = n[0].point();
            s.click(100.0 + q.x, 100.0 + q.y);
        }
    }
    assert!(shape_of(&mut s, 1).more.is_empty());
    assert_eq!(at(&mut s, 220, 220), [0, 0, 0, 255]);
    assert_eq!(shape_of(&mut s, 1).nodes.len(), 4);
    while s.tab().history.can_undo() {
        s.run(Cmd::Undo);
    }
    assert_eq!(at(&mut s, 280, 280), WHITE);
}

#[test]
fn plain_shapes_get_points_too() {
    let mut s = start(None);
    let mut round = shape(1, 100.0, 100.0, 200.0, 100.0, 0x336699);
    if let Content::Shape(x) = &mut round.content {
        x.radius = 30.0;
    }
    s.open("a", page(vec![round]));
    let before = pixels(&mut s);
    s.click(200.0, 150.0);
    s.press("点を直す");
    assert_eq!((shape_of(&mut s, 1).kind, s.app().tool), (ShapeKind::Path, Tool::Pen));
    assert!(differ(&before, &pixels(&mut s)) < 4);
}

#[test]
fn joined_in_a_linked_part_changes_every_copy() {
    let mut s = two();
    s.run(Cmd::MakePart);
    s.run(Cmd::LinkCopy);
    let copies = s.doc().screens[0].layers.iter().map(|l| l.id).collect::<Vec<_>>();
    assert_eq!(copies.len(), 2);
    s.tab().select(vec![copies[0]]);
    s.run(Cmd::EnterPart);
    s.tab().select(vec![1, 2]);
    s.run(Cmd::Join(Join::Exclude));
    assert_eq!(out_of_step(s.doc()), None);
    assert!(copies.iter().all(|&i| s.doc().layer(i).unwrap().children().len() == 1));
}

#[test]
fn bend_and_put_back() {
    let mut s = start(None);
    s.open("a", page(vec![text(1, 100.0, 200.0, 80.0, "月夜の魔法")]));
    let before = s.doc().clone();
    s.tab().select(vec![1]);
    s.press("曲げる・斜めにする");
    s.press("曲げ方 山なり");
    let bend = |s: &mut Window| if let Content::Text(t) = &s.doc().layer(1).unwrap().content { t.bend } else { panic!() };
    assert_eq!((bend(&mut s).curve, bend(&mut s).amount), (Curve::Arch, 0.4));
    let c = s.tab().bounds(1).unwrap();
    assert!(c.height() > 130.0, "{c:?}");
    // 曲げた文字も、そのまま打ち直せる
    s.run(Cmd::EditText);
    s.key(CTRL, Key::A);
    s.ime(&["まほう"], "魔法");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!((s.texts(), bend(&mut s).curve), (vec!["魔法".to_owned()], Curve::Arch));
    s.press("まっすぐに戻す");
    assert!(bend(&mut s).is_flat());
    for _ in 0..3 {
        s.run(Cmd::Undo);
    }
    assert_eq!(*s.doc(), before);
}

#[test]
fn one_letter_gets_its_own_look() {
    let mut s = start(None);
    s.open("a", page(vec![text(1, 100.0, 200.0, 80.0, "月夜の魔法")]));
    s.tab().select(vec![1]);
    s.press("1文字ずつ変える");
    assert_eq!(s.tab().typing.as_ref().unwrap().range(), 0..3);
    s.press("次の字");
    s.press("次の字");
    assert_eq!(s.tab().typing.as_ref().unwrap().range(), 6..9);
    s.press("選んだ文字の色");
    assert_eq!(s.tab().target, Target::Mark(6, 9));
    s.app().apply_color(Color::hex(0xff0000));
    s.steps(2);
    s.key(Modifiers::NONE, Key::Escape);
    let marks = |s: &mut Window| if let Content::Text(t) = &s.doc().layer(1).unwrap().content { t.marks.clone() } else { panic!() };
    assert_eq!(marks(&mut s), [Mark { start: 6, end: 9, color: Some(Color::hex(0xff0000)), ..Default::default() }]);
    assert_eq!(s.tab().target, Target::Fill, "選び終わったら、全体の色に戻る");
    let red = pixels(&mut s).chunks_exact(4).filter(|p| *p == RED).count();
    assert!(red > 300, "{red}");
    // 前に字を足しても、色は「の」に付いていく
    s.run(Cmd::EditText);
    s.key(CTRL, Key::Home);
    s.ime(&["か"], "月");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!((s.texts(), marks(&mut s)[0].start, marks(&mut s)[0].end), (vec!["月月夜の魔法".to_owned()], 9, 12));
    // 色の付いた字を選んで打ち直すと、新しい字が色を受け継ぐ
    s.run(Cmd::EditText);
    let ed = s.tab().typing.as_mut().unwrap();
    (ed.anchor, ed.caret) = (9, 12);
    s.ime(&["ま", "まほ"], "魔法");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!((s.texts(), marks(&mut s).len(), marks(&mut s)[0].start, marks(&mut s)[0].end), (vec!["月月夜魔法魔法".to_owned()], 1, 9, 15));
    s.run(Cmd::Bounce);
    assert!(marks(&mut s).len() > 4);
    s.run(Cmd::Level);
    assert_eq!(marks(&mut s).len(), 1, "色は残る");
}

#[test]
fn raised_edge_and_inner_shadow() {
    let mut s = start(None);
    s.open("a", page(vec![shape(1, 100.0, 100.0, 200.0, 200.0, 0x808080)]));
    s.click(200.0, 200.0);
    s.press("立体的な縁");
    let (up, down, mid) = (at(&mut s, 200, 104), at(&mut s, 200, 295), at(&mut s, 200, 200));
    assert!(up[0] > 160 && down[0] < 100 && mid == [128, 128, 128, 255], "{up:?} {down:?} {mid:?}");
    assert_eq!(at(&mut s, 200, 98), WHITE, "形の外には出ない");
    s.press("縁の明るい所の色");
    s.app().apply_color(Color::hex(0xff0000));
    s.steps(1);
    assert!(at(&mut s, 200, 104)[1] < 100);
    s.press("立体的な縁");
    s.press("内側の影");
    let (up, mid) = (at(&mut s, 200, 102), at(&mut s, 200, 200));
    assert!(up[0] < 100 && mid == [128, 128, 128, 255], "{up:?} {mid:?}");
}
