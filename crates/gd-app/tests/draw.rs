//! ブラシ・消しゴム・範囲選択・ペン・ルビなど、描く道具の検査。

mod common;

use common::*;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, TouchDeviceId, TouchId, TouchPhase};
use egui_kittest::kittest::Queryable;
use gd_app::{
    commands::Cmd,
    state::{Drawing, Tool},
};
use gd_core::{kurbo::Point, *};

const NONE: Modifiers = Modifiers::NONE;

/// 画面に見えている色。
fn seen(s: &mut Window, x: f64, y: f64) -> [u8; 4] {
    s.steps(1);
    let t = s.tab();
    t.refresh();
    t.scene(1).unwrap().pixel(x as i32, y as i32)
}
fn layers(s: &mut Window) -> Vec<Id> {
    s.doc().screens[0].layers.iter().map(|l| l.id).collect()
}
fn pen(s: &mut Window, list: &[(Pos2, f32)]) {
    let touch = |phase, pos, f| Event::Touch { device_id: TouchDeviceId(1), id: TouchId(1), phase, pos, force: Some(f) };
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: NONE };
    let (first, f) = list[0];
    s.h.event(touch(TouchPhase::Start, first, f));
    s.h.event(Event::PointerMoved(first));
    s.h.event(button(first, true));
    for (p, f) in &list[1..] {
        s.h.event(touch(TouchPhase::Move, *p, *f));
        s.h.event(Event::PointerMoved(*p));
        s.steps(1);
    }
    let last = list[list.len() - 1].0;
    s.h.event(touch(TouchPhase::End, last, 0.0));
    s.h.event(button(last, false));
    s.h.event(Event::PointerGone);
    s.steps(2);
}

#[test]
fn a_brush_makes_its_own_layer_and_keeps_using_it() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 300.0, 300.0, 0x3050d0), shape(3, 500.0, 100.0, 100.0, 100.0, 0x00ff00)]));
    s.click(200.0, 200.0);
    s.key(NONE, Key::B);
    assert_eq!(s.app().tool, Tool::Brush);
    s.app().color = Color::hex(0xff0000);
    s.app().set.brush.steady = 0.0;
    s.app().set.brush.size = 20.0;
    s.drag([150.0, 250.0], [350.0, 250.0]);
    // 選んでいた図形のすぐ上に、1枚だけできる
    let ids = layers(&mut s);
    assert_eq!((ids.len(), ids[0], ids[2]), (3, 2, 3));
    assert_eq!(s.tab().sel, [ids[1]]);
    assert_eq!(seen(&mut s, 250.0, 250.0), [255, 0, 0, 255]);
    assert_eq!(seen(&mut s, 250.0, 230.0), [0x30, 0x50, 0xd0, 255]);
    // 続けて描くと、同じレイヤーに入る
    s.drag([150.0, 300.0], [350.0, 300.0]);
    assert_eq!(layers(&mut s).len(), 3);
    assert_eq!(seen(&mut s, 250.0, 300.0), [255, 0, 0, 255]);
    // 1回ずつ元に戻せる
    s.key(CTRL, Key::Z);
    assert_eq!(seen(&mut s, 250.0, 300.0), [0x30, 0x50, 0xd0, 255]);
    s.key(CTRL, Key::Z);
    assert_eq!(layers(&mut s), [2, 3]);
    s.key(CTRL, Key::Y);
    assert_eq!(seen(&mut s, 250.0, 250.0), [255, 0, 0, 255]);
    // 消しゴムは、描いた絵の画素を消す
    let id = layers(&mut s)[1];
    s.tab().select(vec![id]);
    s.key(NONE, Key::E);
    s.drag([250.0, 200.0], [250.0, 290.0]);
    assert_eq!(seen(&mut s, 250.0, 250.0), [0x30, 0x50, 0xd0, 255]);
    assert!(s.doc().layer(id).unwrap().mask.is_none());
    // Escで途中でやめると、何も残らない
    let before = s.doc().clone();
    let (a, b) = (s.at(200.0, 250.0), s.at(300.0, 260.0));
    s.h.event(Event::PointerMoved(a));
    s.steps(1);
    s.button(a, PointerButton::Primary, true);
    s.h.event(Event::PointerMoved(b));
    s.steps(1);
    assert_ne!(s.doc(), &before);
    s.key(NONE, Key::Escape);
    assert_eq!(s.doc(), &before);
    s.button(b, PointerButton::Primary, false);
    assert_eq!(s.doc(), &before);
}

#[test]
fn pen_pressure_changes_the_width() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.run(Cmd::Tool(Tool::Brush));
    s.app().color = Color::BLACK;
    let b = &mut s.app().set.brush;
    (b.size, b.steady, b.by_size) = (40.0, 0.0, true);
    let line: Vec<(Pos2, f32)> = (0..=20).map(|i| (s.at(200.0 + i as f64 * 20.0, 300.0), if i < 10 { 0.25 } else { 1.0 })).collect();
    pen(&mut s, &line);
    // 弱い所は細く、強い所は太い
    assert_eq!(seen(&mut s, 300.0, 300.0), [0, 0, 0, 255]);
    assert_eq!(seen(&mut s, 300.0, 310.0), [255; 4]);
    assert_eq!(seen(&mut s, 500.0, 315.0), [0, 0, 0, 255]);
    // 離す時に筆圧が0で届いても、最後に丸い点が残らない
    assert_eq!(seen(&mut s, 625.0, 300.0), [255; 4]);
    // 1回の描画の間に押して離しても、点が打てる
    let p = s.at(300.0, 500.0);
    s.h.event(Event::Touch { device_id: TouchDeviceId(1), id: TouchId(1), phase: TouchPhase::Start, pos: p, force: Some(1.0) });
    s.h.event(Event::PointerMoved(p));
    s.h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: NONE });
    s.h.event(Event::Touch { device_id: TouchDeviceId(1), id: TouchId(1), phase: TouchPhase::End, pos: p, force: None });
    s.h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: NONE });
    s.h.event(Event::PointerGone);
    s.steps(2);
    assert_eq!(seen(&mut s, 300.0, 500.0), [0, 0, 0, 255]);
    // マウスなら、設定した太さのまま描ける
    s.drag([100.0, 100.0], [300.0, 100.0]);
    assert_eq!(seen(&mut s, 200.0, 115.0), [0, 0, 0, 255]);
}

#[test]
fn shift_joins_strokes_and_keys_change_the_size() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.run(Cmd::Tool(Tool::Brush));
    s.app().color = Color::BLACK;
    s.click(100.0, 100.0);
    s.hold(Modifiers::SHIFT);
    s.click(500.0, 400.0);
    s.hold(NONE);
    assert_eq!(seen(&mut s, 300.0, 250.0), [0, 0, 0, 255]);
    assert_eq!(layers(&mut s).len(), 1);
    // かっこのキーと、Ctrl+Alt+ドラッグ
    s.app().set.brush.size = 9.0;
    s.key(NONE, Key::CloseBracket);
    s.key(NONE, Key::CloseBracket);
    assert_eq!(s.app().set.brush.size, 13.0);
    s.key(NONE, Key::OpenBracket);
    s.key(NONE, Key::OpenBracket);
    assert_eq!(s.app().set.brush.size, 9.0);
    let doc = s.doc().clone();
    s.hold(Modifiers { alt: true, ..CTRL });
    s.drag([300.0, 300.0], [350.0, 300.0]);
    s.hold(NONE);
    assert!((s.app().set.brush.size - 59.0).abs() <= 1.0, "{}", s.app().set.brush.size);
    assert_eq!(s.doc(), &doc, "大きさを変えても、作品は変わらない");
    s.key(NONE, Key::Num5);
    assert_eq!(s.app().set.brush.opacity, 50.0);
    // 画面の外には描けないと知らせる
    s.drag([-900.0, -900.0], [-850.0, -900.0]);
    assert_eq!(s.doc(), &doc);
}

#[test]
fn the_eraser_only_hides_and_can_bring_back() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 400.0, 300.0, 0x3050d0)]));
    s.run(Cmd::Tool(Tool::Eraser));
    s.app().set.eraser.size = 40.0;
    // 何も選んでいなければ、押した所の物を選んで消す
    s.drag([150.0, 250.0], [450.0, 250.0]);
    assert_eq!(s.tab().sel, [2]);
    assert_eq!(seen(&mut s, 300.0, 250.0), [255; 4]);
    assert_eq!(seen(&mut s, 300.0, 200.0), [0x30, 0x50, 0xd0, 255]);
    // 動かすと、消した所も一緒に動く
    s.run(Cmd::Tool(Tool::Select));
    s.hold(CTRL);
    s.drag([120.0, 120.0], [120.0, 170.0]);
    s.hold(NONE);
    assert_eq!(seen(&mut s, 300.0, 300.0), [255; 4]);
    assert_eq!(seen(&mut s, 300.0, 250.0), [0x30, 0x50, 0xd0, 255]);
    // なぞって戻す
    s.run(Cmd::RestoreBit);
    assert!(s.app().back);
    s.drag([250.0, 300.0], [350.0, 300.0]);
    s.run(Cmd::Tool(Tool::Select));
    assert_eq!(seen(&mut s, 300.0, 300.0), [0x30, 0x50, 0xd0, 255]);
    assert_eq!(seen(&mut s, 180.0, 300.0), [255; 4]);
    // まとめて戻す
    s.press("消した部分を元に戻す");
    assert!(s.doc().layer(2).unwrap().mask.is_none());
    assert_eq!(seen(&mut s, 180.0, 300.0), [0x30, 0x50, 0xd0, 255]);
    s.key(CTRL, Key::Z);
    assert_eq!(seen(&mut s, 180.0, 300.0), [255; 4]);
    // 固定した物は消せない
    s.run(Cmd::Lock);
    let doc = s.doc().clone();
    s.run(Cmd::Tool(Tool::Eraser));
    s.drag([150.0, 200.0], [450.0, 200.0]);
    assert_eq!(s.doc(), &doc);
}

#[test]
fn a_region_keeps_cuts_and_splits() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 400.0, 300.0, 0x3050d0)]));
    s.key(NONE, Key::M);
    assert_eq!(s.app().tool, Tool::Region);
    s.drag([200.0, 200.0], [300.0, 300.0]);
    // 何も選んでいなければ、囲んだ所の物を選ぶ
    assert_eq!(s.tab().sel, [2]);
    // 囲みの中を引けば、囲みだけが動く
    s.drag([250.0, 250.0], [270.0, 250.0]);
    let b = kurbo::Shape::bounding_box(&s.tab().region.as_ref().unwrap().path);
    assert_eq!((b.x0, b.x1), (220.0, 320.0));
    s.press("囲んだ部分を消す");
    assert_eq!(seen(&mut s, 250.0, 250.0), [255; 4]);
    assert_eq!(seen(&mut s, 210.0, 250.0), [0x30, 0x50, 0xd0, 255]);
    s.key(CTRL, Key::Z);
    assert_eq!(seen(&mut s, 250.0, 250.0), [0x30, 0x50, 0xd0, 255]);

    s.run(Cmd::Tool(Tool::Region));
    s.app().set.region_shape = 1;
    s.drag([200.0, 200.0], [300.0, 300.0]);
    s.press("囲んだ部分だけ残す");
    assert_eq!(seen(&mut s, 250.0, 250.0), [0x30, 0x50, 0xd0, 255]);
    assert_eq!(seen(&mut s, 203.0, 203.0), [255; 4], "丸い囲みの角は消える");
    assert_eq!(seen(&mut s, 400.0, 250.0), [255; 4]);
    let b = s.tab().bounds(2).unwrap();
    assert!((b.width() - 100.0).abs() <= 2.0, "枠も、残した所だけになる: {b:?}");
    // 消えた所を押しても選ばれない
    s.key(NONE, Key::Escape);
    s.click(400.0, 250.0);
    assert!(s.tab().sel.is_empty());
    s.key(CTRL, Key::Z);

    // 分けると、同じ見た目のまま2枚になる
    s.tab().select(vec![2]);
    s.run(Cmd::Tool(Tool::Region));
    s.app().set.region_shape = 0;
    s.drag([200.0, 200.0], [300.0, 300.0]);
    s.press("別のレイヤーに分ける");
    let ids = layers(&mut s);
    assert_eq!(ids.len(), 2);
    assert_eq!(s.tab().sel, [ids[1]]);
    assert_eq!(seen(&mut s, 250.0, 250.0), [0x30, 0x50, 0xd0, 255]);
    s.drag([250.0, 250.0], [650.0, 450.0]);
    assert_eq!(seen(&mut s, 250.0, 250.0), [255; 4]);
    assert_eq!(seen(&mut s, 650.0, 450.0), [0x30, 0x50, 0xd0, 255]);
}

#[test]
fn a_lasso_cuts_what_was_painted_for_real() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.run(Cmd::Tool(Tool::Brush));
    s.app().color = Color::BLACK;
    s.app().set.brush.size = 60.0;
    s.drag([100.0, 300.0], [700.0, 300.0]);
    let id = s.tab().sel[0];
    s.run(Cmd::Tool(Tool::Region));
    s.app().set.region_shape = 2;
    let pts = [[300.0, 200.0], [500.0, 200.0], [500.0, 400.0], [300.0, 400.0]].map(|p| s.at(p[0], p[1]));
    s.h.event(Event::PointerMoved(pts[0]));
    s.steps(1);
    s.button(pts[0], PointerButton::Primary, true);
    for p in &pts[1..] {
        s.h.event(Event::PointerMoved(*p));
        s.steps(1);
    }
    s.button(pts[3], PointerButton::Primary, false);
    s.steps(2);
    s.key(NONE, Key::Delete);
    assert!(s.doc().layer(id).unwrap().mask.is_none());
    assert_eq!(seen(&mut s, 400.0, 300.0), [255; 4]);
    assert_eq!(seen(&mut s, 200.0, 300.0), [0, 0, 0, 255]);
    // 続けてもう1か所囲める
    assert_eq!(s.app().tool, Tool::Region);
    // 離れた所を囲んでも、全部は消えない
    s.app().set.region_shape = 0;
    s.drag([10.0, 10.0], [60.0, 60.0]);
    let doc = s.doc().clone();
    s.run(Cmd::RegionKeep);
    assert_eq!(s.doc(), &doc);
}

#[test]
fn a_region_is_copied_as_a_piece() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 400.0, 300.0, 0x3050d0)]));
    s.run(Cmd::Tool(Tool::Region));
    s.drag([200.0, 200.0], [300.0, 280.0]);
    s.h.event(Event::Copy);
    s.steps(2);
    assert_eq!(layers(&mut s), [2]);
    s.app().paste();
    s.steps(2);
    let id = *layers(&mut s).last().unwrap();
    let b = s.tab().bounds(id).unwrap();
    assert_eq!((b.x0.round(), b.y0.round(), b.width().round(), b.height().round()), (220.0, 220.0, 100.0, 80.0));
}

#[test]
fn the_pen_draws_lines_and_curves_that_can_be_fixed() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.key(NONE, Key::P);
    s.app().color = Color::hex(0xff0000);
    s.app().set.line_width = 8.0;
    let empty = s.doc().clone();
    s.click(100.0, 100.0);
    assert_eq!(s.doc(), &empty, "1点だけでは、まだ作品は変わらない");
    s.click(300.0, 100.0);
    let id = s.tab().sel[0];
    assert_eq!(seen(&mut s, 200.0, 100.0), [255, 0, 0, 255]);
    // 引くと曲線になる
    s.drag([300.0, 300.0], [200.0, 300.0]);
    let nodes = |s: &mut Window| if let Content::Shape(x) = &s.doc().layer(id).unwrap().content { x.nodes() } else { panic!() };
    let n = nodes(&mut s);
    assert_eq!(n.len(), 3);
    assert!((n[2].after[0] + 100.0).abs() < 1.5, "{:?}", n[2]);
    // 1つ戻して、置き直す
    s.key(NONE, Key::Backspace);
    assert_eq!(nodes(&mut s).len(), 2);
    s.click(300.0, 300.0);
    // 最初の点を押すと閉じる
    s.click(100.0, 100.0);
    assert!(s.tab().drawing().is_none());
    let closed = |s: &mut Window| if let Content::Shape(x) = &s.doc().layer(id).unwrap().content { x.closed } else { panic!() };
    assert!(closed(&mut s));
    assert_eq!(seen(&mut s, 200.0, 200.0), [255, 0, 0, 255], "閉じた所にも線がある");

    // 点を動かしても、ほかの点は動かない
    s.drag([300.0, 100.0], [500.0, 60.0]);
    assert_eq!(seen(&mut s, 300.0, 80.0), [255, 0, 0, 255]);
    let at = |s: &mut Window, i: usize| {
        let l = s.doc().layer(id).unwrap().clone();
        let Content::Shape(x) = &l.content else { panic!() };
        l.xf.affine() * x.nodes()[i].point()
    };
    for (i, want) in [(0, Point::new(100.0, 100.0)), (1, Point::new(500.0, 60.0)), (2, Point::new(300.0, 300.0))] {
        assert!(at(&mut s, i).distance(want) < 1.0, "{i} {:?}", at(&mut s, i));
    }
    // 線の途中を押すと点が増え、Altを押しながら押すと曲がる
    s.click(200.0, 200.0);
    assert_eq!(nodes(&mut s).len(), 4);
    s.hold(Modifiers::ALT);
    s.click(500.0, 60.0);
    s.hold(NONE);
    assert_ne!(nodes(&mut s)[1].after, [0.0; 2]);
    // 選んだ点を消す
    s.key(NONE, Key::Delete);
    assert_eq!(nodes(&mut s).len(), 3);
    assert!(s.doc().layer(id).is_some());
    // 線だけ・塗りの切り替え
    s.run(Cmd::Line);
    assert!(matches!(&s.doc().layer(id).unwrap().content, Content::Shape(x) if x.line.is_none()));
    // 全部戻すと、何もない所まで戻る
    while s.tab().history.can_undo() {
        s.key(CTRL, Key::Z);
    }
    assert_eq!(s.doc().screens, empty.screens);
}

#[test]
fn a_drawn_line_can_be_continued_and_picked() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.run(Cmd::Tool(Tool::Pen));
    s.app().color = Color::BLACK;
    s.app().set.line_width = 4.0;
    s.click(200.0, 200.0);
    s.click(400.0, 200.0);
    s.key(NONE, Key::Enter);
    let id = s.tab().sel[0];
    assert_eq!(s.app().tool, Tool::Pen);
    // 前の端を選んで、そこから描き足す
    s.click(200.0, 200.0);
    s.press("ここから続きを描く");
    assert_eq!(s.tab().drawing(), Some(Drawing::On(id)));
    s.click(200.0, 400.0);
    s.click(200.0, 400.0);
    assert!(s.tab().drawing().is_none(), "同じ所を2回押すと終わる");
    assert_eq!(seen(&mut s, 200.0, 300.0), [0, 0, 0, 255]);
    assert_eq!(layers(&mut s), [id]);
    // 細い線は、少し外れて押しても選べる
    s.key(NONE, Key::Escape);
    s.key(NONE, Key::Escape);
    assert!(s.tab().sel.is_empty());
    s.click(300.0, 204.0);
    assert_eq!(s.tab().sel, [id]);
    s.steps(40);
    s.double(250.0, 201.0);
    assert_eq!(s.app().tool, Tool::Pen);
}

#[test]
fn ruby_follows_while_typing() {
    let mut s = start(None);
    s.open("a", page(vec![text(2, 100.0, 200.0, 60.0, "月夜の村")]));
    s.click(150.0, 230.0);
    let top = s.tab().bounds(2).unwrap();
    s.press("＋ ルビを振る");
    let boxes: Vec<_> = s.h.get_all_by(|n| n.role() == eframe::egui::accesskit::Role::TextInput && n.placeholder() == Some("よみ")).map(|n| n.rect().center()).collect();
    assert_eq!(boxes.len(), 2, "月夜 と 村 の2か所");
    s.click_at(boxes[0]);
    s.h.event(Event::Text("つきよ".into()));
    s.steps(1);
    s.key(NONE, Key::Enter);
    let ruby = |s: &mut Window| if let Content::Text(t) = &s.doc().layer(2).unwrap().content { t.ruby.clone() } else { panic!() };
    assert_eq!(ruby(&mut s), [Ruby { start: 0, end: 6, text: "つきよ".into() }]);
    let now = s.tab().bounds(2).unwrap();
    assert!((now.x0 - top.x0).abs() < 1.0);
    // 前に文字を足しても、同じ文字に付いて行く
    s.double(150.0, 235.0);
    s.key(NONE, Key::Home);
    s.ime(&["あ", "ああ"], "ああ");
    s.key(NONE, Key::Escape);
    assert_eq!(s.texts(), ["ああ月夜の村"]);
    assert_eq!(ruby(&mut s), [Ruby { start: 6, end: 12, text: "つきよ".into() }]);
    s.key(CTRL, Key::Z);
    assert_eq!(ruby(&mut s), [Ruby { start: 0, end: 6, text: "つきよ".into() }]);
    s.key(CTRL, Key::Z);
    assert!(ruby(&mut s).is_empty());
}

#[test]
fn tone_curves_and_blur_from_the_panel() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 300.0, 300.0, 0x808080)]));
    s.app().set.pro = true;
    s.click(200.0, 200.0);
    let curve = |n: &egui_kittest::kittest::AccessKitNode<'_>| n.role() == eframe::egui::accesskit::Role::Canvas && n.label().as_deref() == Some("トーンカーブ");
    s.h.get_by(curve).scroll_to_me();
    s.steps(4);
    let r = s.h.get_by(curve).rect();
    // 真ん中を上へ引くと、中くらいの明るさが明るくなる
    s.drag_at(r.center(), r.center() - eframe::egui::vec2(0.0, 40.0));
    let c = seen(&mut s, 250.0, 250.0);
    assert!(c[0] > 160 && c[0] == c[1], "{c:?}");
    assert_eq!(s.doc().layer(2).unwrap().effects.curves.all.len(), 3);
    s.run(Cmd::ResetCurves);
    assert_eq!(seen(&mut s, 250.0, 250.0), [0x80, 0x80, 0x80, 255]);
    s.key(CTRL, Key::Z);
    s.key(CTRL, Key::Z);
    assert!(s.doc().layer(2).unwrap().effects.curves.is_default());
    // ぼかし
    s.run(Cmd::Blur);
    let edge = seen(&mut s, 98.0, 250.0);
    assert!(edge[0] < 250 && edge[0] > 0x80, "{edge:?}");
    // フォルダにも効果が掛かる
    s.run(Cmd::Group);
    s.run(Cmd::Shadow);
    let f = s.tab().sel[0];
    assert!(s.doc().layer(f).unwrap().is_folder() && s.doc().layer(f).unwrap().effects.shadow.is_some());
    // スタイルを付けても、色合いとぼかしは残る
    s.tab().select(vec![2]);
    s.run(Cmd::Style(1));
    assert!(s.doc().layer(2).unwrap().effects.blur > 0.0);
}

/// ブラシを持っている時に色を選んでも、選んでいる物の色は変わらない。
#[test]
fn choosing_a_color_for_the_brush_leaves_the_selection_alone() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 200.0, 200.0, 0x0000ff)]));
    s.tab().select(vec![2]);
    let blue = Fill::Solid(Color::hex(0x0000ff));
    s.run(Cmd::Tool(Tool::Brush));
    s.app().apply_color(Color::hex(0xff0000));
    assert_eq!((s.app().current_color(), s.doc().layer(2).unwrap().fill_ref()), (Color::hex(0xff0000), Some(&blue)));
    s.run(Cmd::Tool(Tool::Select));
    assert_eq!(s.app().current_color(), Color::hex(0x0000ff));
    s.app().apply_color(Color::hex(0x00ff00));
    assert_eq!(s.doc().layer(2).unwrap().fill_ref(), Some(&Fill::Solid(Color::hex(0x00ff00))));
}
