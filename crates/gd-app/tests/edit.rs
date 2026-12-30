//! キャンバスとパネルを、使う人と同じように操作する検査。

mod common;

use common::*;
use eframe::egui::{Event, ImeEvent, Key, Modifiers, PointerButton};
use egui_kittest::kittest::Queryable;
use gd_app::{commands::Cmd, state::Tool};
use gd_core::*;

const NONE: Modifiers = Modifiers::NONE;

#[test]
fn text_is_typed_on_the_canvas_with_japanese_input() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.key(NONE, Key::T);
    assert_eq!(s.app().tool, Tool::Text);
    s.click(100.0, 100.0);
    assert!(s.tab().typing.is_some());
    // 変換中の文字も、すぐ絵の上に見える
    s.h.event(Event::Ime(ImeEvent::Preedit { text: "つき".into(), active_range_chars: Some(0..2) }));
    s.steps(2);
    assert_eq!(s.texts(), ["つき"]);
    s.ime(&["月夜"], "月夜");
    s.key(NONE, Key::Enter);
    s.ime(&["の"], "の魔法");
    assert_eq!(s.texts(), ["月夜\nの魔法"]);
    // 変換中のBackspaceは、日本語入力の側の物
    s.h.event(Event::Ime(ImeEvent::Preedit { text: "あ".into(), active_range_chars: None }));
    s.steps(1);
    s.key(NONE, Key::Backspace);
    s.ime(&[], "");
    assert_eq!(s.texts(), ["月夜\nの魔法"]);
    s.key(NONE, Key::Backspace);
    s.key(NONE, Key::ArrowUp);
    s.key(NONE, Key::Home);
    s.ime(&[], "白い");
    assert_eq!(s.texts(), ["白い月夜\nの魔"]);
    s.key(NONE, Key::Escape);
    assert!(s.tab().typing.is_none());
    assert_eq!(s.app().tool, Tool::Select);
    assert_eq!(s.tab().sel.len(), 1);

    // 打ち始めから終わりまでが、1回で元に戻る
    s.key(CTRL, Key::Z);
    assert!(s.texts().is_empty());
    assert!(!s.tab().history.can_undo());
    s.key(CTRL, Key::Y);
    assert_eq!(s.texts(), ["白い月夜\nの魔"]);
}

#[test]
fn empty_text_leaves_nothing_behind() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.key(NONE, Key::T);
    s.click(100.0, 100.0);
    s.click(500.0, 400.0);
    assert!(s.texts().is_empty());
    assert!(!s.tab().history.can_undo() && !s.tab().is_modified());
}

#[test]
fn double_click_rewrites_text_and_esc_ends() {
    let mut s = start(None);
    s.open("a", page(vec![text(2, 100.0, 100.0, 80.0, "はじめる")]));
    s.double(150.0, 150.0);
    assert!(s.tab().typing.is_some());
    // 最初は全部が選ばれているので、打てば置き換わる
    s.h.event(Event::Text("ABC".into()));
    s.steps(2);
    assert_eq!(s.texts(), ["ABC"]);
    // 文字を打っている間のVやTは、道具の切り替えにならない
    s.key(NONE, Key::V);
    s.h.event(Event::Text("v".into()));
    s.steps(1);
    assert_eq!(s.texts(), ["ABCv"]);
    s.key(CTRL, Key::Z);
    assert_eq!(s.texts(), ["ABC"]);
    s.key(NONE, Key::Escape);
    s.key(CTRL, Key::Z);
    assert_eq!(s.texts(), ["はじめる"]);
}

#[test]
fn dragging_moves_snaps_and_copies() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 100.0, 100.0, 0xff0000), shape(3, 400.0, 300.0, 100.0, 100.0, 0x00ff00)]));
    let x = |s: &mut Window, id| s.doc().layer(id).map(|l| (l.xf.x, l.xf.y)).unwrap();
    // 何も選んでいなくても、つかんで動かせる。緑の左端の近くで、ぴったり揃う
    s.drag([150.0, 150.0], [453.0, 190.0]);
    assert_eq!(x(&mut s, 2), (400.0, 140.0));
    assert_eq!(s.tab().sel, [2]);
    s.key(CTRL, Key::Z);
    assert_eq!(x(&mut s, 2), (100.0, 100.0));
    // Altを押しながらだと、元を残して写しが動く
    s.hold(Modifiers::ALT);
    s.drag([150.0, 150.0], [250.0, 500.0]);
    s.hold(NONE);
    assert_eq!(s.doc().screens[0].layers.len(), 3);
    assert_eq!(x(&mut s, 2), (100.0, 100.0));
    let new = s.tab().sel[0];
    assert_eq!(x(&mut s, new), (200.0, 450.0));
    // 矢印キーは1ずつ、Shiftで10ずつ。続けて押した分は1回で戻る
    s.key(NONE, Key::ArrowRight);
    assert_eq!(x(&mut s, new), (201.0, 450.0));
    s.key(Modifiers::SHIFT, Key::ArrowDown);
    assert_eq!(x(&mut s, new), (201.0, 460.0));
    // どの道具でも、Ctrlを押しながらなら動かせる
    s.key(NONE, Key::U);
    s.hold(CTRL);
    s.drag([600.0, 100.0], [560.0, 100.0]);
    s.hold(NONE);
    assert_eq!(x(&mut s, new), (161.0, 460.0));
    s.key(CTRL, Key::Z);
    s.key(CTRL, Key::Z);
    s.key(CTRL, Key::Z);
    s.key(CTRL, Key::Z);
    assert_eq!(s.doc().screens[0].layers.len(), 2);
}

#[test]
fn handles_change_size_with_the_opposite_corner_fixed() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 200.0, 200.0, 100.0, 50.0, 0xff0000), text(3, 100.0, 400.0, 40.0, "はじめる")]));
    s.click(250.0, 220.0);
    s.drag([300.0, 250.0], [420.0, 330.0]);
    let Content::Shape(k) = &s.doc().layer(2).unwrap().content else { panic!() };
    assert_eq!((k.w, k.h), (220.0, 130.0));
    assert_eq!(s.doc().layer(2).unwrap().xf.x, 200.0);
    // 左上のつまみなら、右下が動かない
    s.drag([200.0, 200.0], [220.0, 230.0]);
    let l = s.doc().layer(2).unwrap().clone();
    let Content::Shape(k) = &l.content else { panic!() };
    assert_eq!((k.w, k.h, l.xf.x, l.xf.y), (200.0, 100.0, 220.0, 230.0));

    // 文字は、大きさを変えると字の大きさが変わる
    s.click(150.0, 420.0);
    let b = s.tab().bounds(3).unwrap();
    s.drag([b.x1, b.y1], [b.x1 + b.width(), b.y1 + b.height()]);
    let Content::Text(t) = &s.doc().layer(3).unwrap().content else { panic!() };
    assert!((t.size - 80.0).abs() < 1.5, "{}", t.size);
    let n = s.tab().bounds(3).unwrap();
    assert!((n.x0 - b.x0).abs() < 1.0 && (n.y0 - b.y0).abs() < 1.0);

    // 上の丸で回る。Shiftで15度ずつ
    s.click(300.0, 280.0);
    let c = s.at(320.0, 280.0);
    let top = s.at(320.0, 230.0) - eframe::egui::vec2(0.0, 26.0);
    s.hold(Modifiers::SHIFT);
    s.drag_at(top, c + eframe::egui::vec2(120.0, 5.0));
    s.hold(NONE);
    assert_eq!(s.doc().layer(2).unwrap().xf.rot, 90.0);
}

#[test]
fn a_full_size_picture_does_not_move_by_accident() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 0.0, 0.0, 800.0, 600.0, 0x8888ff), shape(3, 300.0, 200.0, 80.0, 80.0, 0xff0000)]));
    s.drag([100.0, 100.0], [400.0, 300.0]);
    assert_eq!(s.doc().layer(2).unwrap().xf.x, 0.0);
    // 代わりに、囲んだ物が選ばれる
    assert_eq!(s.tab().sel, [3]);
    s.click(50.0, 50.0);
    assert_eq!(s.tab().sel, [2]);
    s.drag([50.0, 50.0], [90.0, 50.0]);
    assert_eq!(s.doc().layer(2).unwrap().xf.x, 40.0);
}

#[test]
fn folders_move_together_and_open_on_click() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 80.0, 80.0, 0xff0000), shape(3, 300.0, 100.0, 80.0, 80.0, 0x00ff00)]));
    s.key(CTRL, Key::A);
    s.key(CTRL, Key::G);
    let f = s.tab().sel[0];
    assert!(s.doc().layer(f).unwrap().is_folder());
    s.drag([120.0, 120.0], [120.0, 320.0]);
    assert_eq!((s.doc().layer(2).unwrap().xf.y, s.doc().layer(3).unwrap().xf.y), (300.0, 300.0));
    assert_eq!(s.tab().sel, [f]);
    s.click(320.0, 320.0);
    assert_eq!(s.tab().sel, [3]);
    s.run(Cmd::Undo);
    s.run(Cmd::Undo);
    assert_eq!(s.doc().screens[0].layers.len(), 2);
}

#[test]
fn styles_strokes_and_colors_from_the_panel() {
    let mut s = start(None);
    s.open("a", page(vec![text(2, 100.0, 100.0, 80.0, "はじめる")]));
    s.click(150.0, 150.0);
    s.press("スタイル 白フチ");
    let l = s.doc().layer(2).unwrap().clone();
    assert_eq!(l.effects.strokes.len(), 1);
    assert_eq!(l.fill_ref().unwrap().first(), Some(Color::hex(0xe8456b)));
    s.press("＋ 外側にもう1本追加");
    assert_eq!(s.doc().layer(2).unwrap().effects.strokes.len(), 2);
    // 今足した縁取りの色が、そのまま変えられる
    s.press("#1b2057");
    assert_eq!(s.doc().layer(2).unwrap().effects.strokes[1].color, Color::hex(0x1b2057));
    s.press("塗りの色");
    let r = s.h.get_by_label("カラーサークル").rect();
    s.click_at(r.center() + eframe::egui::vec2(35.0, -35.0));
    let c = s.doc().layer(2).unwrap().fill_ref().unwrap().first().unwrap();
    assert!(c.0[0] > 240 && c.0[1] < 20, "{c:?}");
    s.click_at(r.center() + eframe::egui::vec2(0.0, 59.0));
    let c = s.doc().layer(2).unwrap().fill_ref().unwrap().first().unwrap();
    assert!(c.0[0] < 20 && c.0[1] > 235 && c.0[2] > 235, "真下は水色: {c:?}");
    s.key(CTRL, Key::Z);
    s.key(CTRL, Key::Z);
    assert_eq!(s.doc().layer(2).unwrap().fill_ref().unwrap().first(), Some(Color::hex(0xe8456b)));
}

#[test]
fn bars_change_values_by_dragging_as_one_step() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 200.0, 200.0, 0xff0000)]));
    s.click(150.0, 150.0);
    let n = s.tab().history.position();
    let r = s.h.get_all_by_label("不透明度").next().unwrap().rect();
    s.drag_at(r.left_center() + eframe::egui::vec2(4.0, 0.0), r.center());
    let o = s.doc().layer(2).unwrap().opacity;
    assert!((o - 0.5).abs() < 0.02, "{o}");
    assert_eq!(s.tab().history.position(), n + 1);
    // ダブルクリックで数字を打てる。全角でもよい
    s.click_at(r.center());
    s.click_at(r.center());
    s.steps(2);
    s.h.event(Event::Text("８０".into()));
    s.steps(1);
    s.key(NONE, Key::Enter);
    assert_eq!(s.doc().layer(2).unwrap().opacity, 0.8);
    // Enterが、続けて「文字を書き換える」などに化けない
    assert!(s.tab().typing.is_none());
}

#[test]
fn layers_can_be_hidden_reordered_and_renamed() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 0.0, 0.0, 80.0, 80.0, 0xff0000), shape(3, 100.0, 0.0, 80.0, 80.0, 0x00ff00), shape(4, 200.0, 0.0, 80.0, 80.0, 0x0000ff)]));
    for (id, n) in [(2, "赤"), (3, "緑"), (4, "青")] {
        s.tab().doc.layer_mut(id).unwrap().name = n.into();
    }
    s.steps(2);
    s.press("赤を隠す");
    assert!(!s.doc().layer(2).unwrap().visible);
    s.press("赤を表示する");
    let order = |s: &mut Window| s.doc().screens[0].layers.iter().map(|l| l.name.clone()).collect::<String>();
    assert_eq!(order(&mut s), "赤緑青");
    let (a, b) = (s.h.get_by_label("レイヤー 赤").rect(), s.h.get_by_label("レイヤー 青").rect());
    s.drag_at(a.center(), b.center_top() + eframe::egui::vec2(0.0, 5.0));
    assert_eq!(order(&mut s), "緑青赤");
    s.key(CTRL, Key::Z);
    assert_eq!(order(&mut s), "赤緑青");
    let p = s.h.get_by_label("レイヤー 緑").rect().center();
    s.click_at(p);
    s.click_at(p);
    s.steps(2);
    s.h.event(Event::Text("森".into()));
    s.key(CTRL, Key::A);
    s.h.event(Event::Text("森".into()));
    s.key(NONE, Key::Enter);
    assert_eq!(order(&mut s), "赤森青");
    // フォルダへ入れる
    s.tab().select(vec![3]);
    s.run(Cmd::Group);
    let f = s.h.get_by_label("レイヤー フォルダ").rect();
    let a = s.h.get_by_label("レイヤー 赤").rect();
    s.drag_at(a.center(), f.center());
    assert_eq!(s.doc().screens[0].layers.len(), 2);
    assert_eq!(s.doc().ancestors(2).len(), 1);
}

#[test]
fn keys_follow_photoshop_and_sai() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 200.0, 200.0, 0x336699)]));
    s.key(NONE, Key::Tab);
    assert!(s.app().hidden);
    assert!(s.h.query_by_label("カラーサークル").is_none());
    s.key(NONE, Key::Tab);
    s.key(NONE, Key::H);
    assert!(s.tab().view.flip);
    s.key(NONE, Key::H);
    s.key(CTRL, Key::Num1);
    assert_eq!(s.tab().view.zoom, 1.0);
    s.key(CTRL, Key::Num0);
    assert!(s.tab().view.zoom < 1.3);
    // 右クリックで色を取る
    s.key(NONE, Key::U);
    let p = s.at(150.0, 150.0);
    s.h.event(Event::PointerMoved(p));
    s.steps(1);
    s.button(p, PointerButton::Secondary, true);
    s.button(p, PointerButton::Secondary, false);
    assert_eq!(s.app().color, Color::hex(0x336699));
    // スペースで表示だけが動く
    let x = s.tab().view.x;
    s.h.key_down(Key::Space);
    s.steps(1);
    s.drag([400.0, 400.0], [500.0, 400.0]);
    s.h.key_up(Key::Space);
    s.steps(1);
    assert!(s.tab().view.x > x + 50.0);
    assert_eq!(s.doc().screens[0].layers.len(), 1);
    // 図形を描く
    s.drag([400.0, 100.0], [500.0, 180.0]);
    let id = s.tab().sel[0];
    let Content::Shape(k) = &s.doc().layer(id).unwrap().content else { panic!() };
    assert!((k.w - 100.0).abs() < 2.0 && (k.h - 80.0).abs() < 2.0);
    assert_eq!(s.app().tool, Tool::Select);
    s.key(NONE, Key::Delete);
    assert_eq!(s.doc().screens[0].layers.len(), 1);
}

#[test]
fn features_are_found_by_other_softwares_words() {
    let mut s = start(None);
    s.open("a", page(vec![text(2, 100.0, 100.0, 80.0, "はじめる")]));
    s.click(150.0, 150.0);
    s.key(CTRL, Key::K);
    s.steps(2);
    s.h.event(Event::Text("ふくろ".into()));
    s.steps(2);
    s.h.event(Event::Text("x".into()));
    s.steps(2);
    s.key(NONE, Key::Backspace);
    s.key(CTRL, Key::A);
    s.h.event(Event::Text("ふちどり".into()));
    s.steps(2);
    s.key(NONE, Key::Enter);
    s.steps(2);
    assert!(s.app().dialog.is_none());
    assert_eq!(s.doc().layer(2).unwrap().effects.strokes.len(), 1);
    // 窓を閉じたEnterが、キャンバスでの書き換えを始めない
    assert!(s.tab().typing.is_none());
}

#[test]
fn copied_things_paste_as_they_are_and_foreign_pictures_as_pictures() {
    let mut s = start(None);
    s.open("a", page(vec![text(2, 100.0, 100.0, 80.0, "はじめる")]));
    s.click(150.0, 150.0);
    s.h.event(Event::Copy);
    s.steps(2);
    s.app().paste();
    assert_eq!(s.texts(), ["はじめる", "はじめる"]);
    // sai2でコピーした絵
    let px = std::sync::Arc::new(eframe::egui::ColorImage::from_rgba_unmultiplied([40, 30], &[200, 100, 50, 255].repeat(1200)));
    s.h.event(Event::PasteImage(px));
    s.steps(3);
    let id = s.tab().sel[0];
    let Content::Image { asset, .. } = s.doc().layer(id).unwrap().content else { panic!() };
    assert_eq!((s.doc().assets[&asset].width, s.doc().assets[&asset].height), (40, 30));
}

#[test]
fn practice_walks_through_every_step() {
    let mut s = start(None);
    s.press("練習用の作品で試す");
    assert_eq!(s.app().practice.map(|p| p.1), Some([false; 5]));
    let logo = s.doc().screens[0].layers.iter().find(|l| matches!(&l.content, Content::Text(t) if t.text.starts_with("月夜"))).unwrap().id;
    let b = s.tab().bounds(logo).unwrap();
    s.double(b.center().x, b.center().y);
    s.ime(&[], "白い夜");
    s.key(NONE, Key::Escape);
    s.run(Cmd::Style(3));
    let c = s.tab().bounds(logo).unwrap().center();
    s.drag([c.x, c.y], [c.x + 30.0, c.y + 20.0]);
    assert_eq!(s.app().practice.map(|p| p.1), Some([true, true, true, false, false]));
    let start = s.doc().screens[0].layers.iter().find(|l| l.export.as_deref() == Some("btn_start")).unwrap().id;
    let c = s.tab().bounds(start).unwrap().center();
    s.click(c.x, c.y);
    assert_eq!(s.tab().sel, [start]);
    s.press("押した時");
    assert_eq!(s.app().practice.map(|p| p.1), Some([true, true, true, true, false]));
    s.h.get_by_role_and_label(eframe::egui::Role::Button, "書き出し").click();
    s.steps(2);
    assert!(s.app().practice.is_none());
    assert!(s.app().dialog.is_some());
}

/// 描き直し続けると、何もしていなくても電気を使い、sai2の動きも重くなる。
#[test]
fn nothing_is_redrawn_while_idle() {
    let mut s = start(None);
    s.open("a", page(vec![text(2, 100.0, 100.0, 80.0, "はじめる"), shape(3, 400.0, 300.0, 100.0, 100.0, 0x00ff00)]));
    s.click(150.0, 150.0);
    let quiet = |s: &mut Window, what: &str| {
        s.steps(600);
        s.app().toast = None;
        s.steps(60);
        assert!(s.h.run_ok().is_some_and(|n| n < 4), "{what}: {:?}", s.h.ctx.repaint_causes());
    };
    quiet(&mut s, "選んでいる時");
    s.run(Cmd::New);
    quiet(&mut s, "窓を出している時");
    s.app().dialog = None;
    s.app().home = true;
    quiet(&mut s, "ホーム");
}

/// Windowsのペンは指と同じ扱いで届き、離した時には位置もなくなる。
#[test]
fn a_pen_can_drag_things_and_rows() {
    use eframe::egui::{Pos2, TouchDeviceId, TouchId, TouchPhase};
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 100.0, 100.0, 0xff0000), shape(3, 400.0, 300.0, 100.0, 100.0, 0x00ff00)]));
    let pen = |s: &mut Window, list: &[Pos2]| {
        let touch = |phase, pos| Event::Touch { device_id: TouchDeviceId(1), id: TouchId(1), phase, pos, force: Some(0.4) };
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: NONE };
        s.h.event(touch(TouchPhase::Start, list[0]));
        s.h.event(Event::PointerMoved(list[0]));
        s.h.event(button(list[0], true));
        s.steps(1);
        for p in &list[1..] {
            s.h.event(touch(TouchPhase::Move, *p));
            s.h.event(Event::PointerMoved(*p));
            s.steps(1);
        }
        let last = list[list.len() - 1];
        s.h.event(touch(TouchPhase::End, last));
        s.h.event(button(last, false));
        s.h.event(Event::PointerGone);
        s.steps(2);
    };
    let line = [s.at(150.0, 150.0), s.at(170.0, 200.0), s.at(180.0, 520.0)];
    pen(&mut s, &line);
    let at = |s: &mut Window| s.doc().layer(2).map(|l| (l.xf.x, l.xf.y)).unwrap();
    assert_eq!(at(&mut s), (130.0, 470.0));
    // 離した後の動きは、もう効かない
    let p = s.at(700.0, 100.0);
    s.h.event(Event::PointerMoved(p));
    s.steps(2);
    assert_eq!(at(&mut s), (130.0, 470.0));
    let line = [s.at(180.0, 520.0), s.at(180.0, 420.0)];
    pen(&mut s, &line);
    assert_eq!(at(&mut s), (130.0, 370.0));
    // レイヤーの並べ替え
    let rows: Vec<Id> = s.doc().screens[0].layers.iter().map(|l| l.id).collect();
    let (a, b) = {
        let v: Vec<_> = s.h.get_all_by_label("レイヤー 四角").map(|n| n.rect()).collect();
        (v[v.len() - 1], v[0])
    };
    pen(&mut s, &[a.center(), a.center() - eframe::egui::vec2(0.0, 12.0), b.center_top() + eframe::egui::vec2(0.0, 4.0)]);
    let now: Vec<Id> = s.doc().screens[0].layers.iter().map(|l| l.id).collect();
    assert_eq!(now, rows.into_iter().rev().collect::<Vec<_>>());
}

#[test]
fn direction_and_alignment_keep_the_place() {
    let mut s = start(None);
    s.open("a", page(vec![text(2, 100.0, 100.0, 60.0, "月夜の\n白い魔法")]));
    s.click(150.0, 130.0);
    let a = s.tab().bounds(2).unwrap();
    for label in ["中央揃え", "右揃え", "縦書き"] {
        s.h.get_all_by_label(label).next().unwrap().click();
        s.steps(2);
        let b = s.tab().bounds(2).unwrap();
        assert!((a.x0 - b.x0).abs() < 0.01 && (a.y0 - b.y0).abs() < 0.01, "{label}: {a:?} {b:?}");
    }
    let b = s.tab().bounds(2).unwrap();
    assert!(b.height() > b.width());
    for _ in 0..3 {
        s.run(Cmd::Undo);
    }
    assert_eq!(s.tab().bounds(2), Some(a));
}
