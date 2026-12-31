//! 絵の仕上げの操作の検査。
mod common;

use common::*;
use eframe::egui::{Key, Modifiers};
use gd_app::{commands::Cmd, library::Page, state::Target};
use gd_core::*;

fn two() -> Document {
    page(vec![shape(2, 100.0, 100.0, 200.0, 100.0, 0x3a6fd8), shape(3, 150.0, 120.0, 100.0, 40.0, 0x202020)])
}
fn finish(s: &mut Window) -> Finish {
    s.tab().one().unwrap().finish().unwrap().clone()
}
fn names(s: &mut Window) -> Vec<String> {
    let d = s.doc();
    d.screens[0].layers.iter().map(|l| d.layer_name(l)).collect()
}

#[test]
fn samples_cover_the_picture_and_swap() {
    let mut s = start(None);
    s.open("a", two());
    s.press("絵に仕上げを掛ける");
    assert_eq!(s.app().book.as_ref().unwrap().page, Page::Finish);
    s.steps(20);
    s.press("仕上げ 夕焼け");
    assert_eq!(names(&mut s).last().unwrap(), "夕焼け");
    assert_eq!(finish(&mut s).kind, FinishKind::Map);
    // 続けて押すと入れ替わる。何枚か重ねる物は、フォルダに入る
    s.press("仕上げ アニメの夜");
    assert_eq!(names(&mut s).len(), 3);
    let set = s.tab().one().unwrap().clone();
    assert!(set.children().len() > 2 && set.blend == BlendMode::PassThrough);
    // 「重ねる」にすると、上に増える
    s.press("今の仕上げの上に重ねる");
    s.app().book.as_mut().unwrap().query = "粒子".into();
    s.press("仕上げ 粒子");
    assert_eq!(names(&mut s)[2..], ["アニメの夜", "粒子"]);
    for _ in 0..3 {
        s.key(CTRL, Key::Z);
    }
    assert_eq!(s.doc().screens[0].layers.len(), 2);
}

#[test]
fn a_swapped_finish_keeps_where_it_works() {
    let mut s = start(None);
    s.open("a", two());
    s.tab().select(vec![3]);
    s.run(Cmd::Finish(FinishKind::Tint));
    s.press("掛ける所");
    let id = s.tab().sel[0];
    // すぐ下の物だけに掛ける
    s.run(Cmd::Clip);
    s.run(Cmd::Book(Page::Finish));
    s.press("仕上げ アニメの夕方");
    let l = s.tab().one().unwrap().clone();
    assert!(l.clip && l.id != id);
    // まとめた物をクリッピングしても、下地に掛かる
    let bare = s.tab().doc.clone();
    let px = |s: &mut Window, x, y| {
        let t = s.tab();
        t.refresh();
        t.scene(t.screen).unwrap().pixel(x, y)
    };
    let (on, off) = (px(&mut s, 200, 140), px(&mut s, 120, 180));
    s.tab().doc.remove(l.id);
    assert_ne!(px(&mut s, 200, 140), on);
    assert_eq!(px(&mut s, 120, 180), off);
    s.tab().doc = bare;
}

#[test]
fn settings_change_the_finish() {
    let mut s = start(None);
    s.open("a", two());
    s.run(Cmd::Finish(FinishKind::Tint));
    // カラーサークルで、影と光の色を変える
    s.press("光の色");
    assert_eq!(s.tab().target, Target::Fill2);
    s.app().apply_color(Color::hex(0xffcc88));
    s.press("影の色");
    s.app().apply_color(Color::hex(0x334488));
    let Fill::Gradient { a, b, .. } = finish(&mut s).fill else { panic!() };
    assert_eq!((a, b), (Color::hex(0x334488), Color::hex(0xffcc88)));
    // 端から消える色は、消えた先の色も変わる
    s.run(Cmd::Finish(FinishKind::Wash));
    s.app().apply_color(Color::hex(0x3366ff));
    let f = finish(&mut s);
    assert_eq!(f.fade().unwrap().0, Color::hex(0x3366ff));
    // グラデーションの見本も使える。柄は使えない
    s.run(Cmd::Book(Page::Ramp));
    s.press("グラデ 夕焼け");
    assert!(finish(&mut s).fade().is_none() && finish(&mut s).fill.stops().len() == 4);
    let now = finish(&mut s);
    s.press("柄の見本");
    s.press("柄 水玉");
    assert_eq!(finish(&mut s), now);
    // 縁取りや素材にする命令は使えない
    for c in [Cmd::AddStroke, Cmd::Shadow, Cmd::MarkExport, Cmd::MakePart, Cmd::FlipH] {
        assert!(!s.app().enabled(c), "{c:?}");
    }
}

#[test]
fn the_light_can_be_dragged() {
    let mut s = start(None);
    s.open("a", two());
    s.run(Cmd::Finish(FinishKind::Flare));
    let (w, h) = (s.doc().screens[0].width as f64, s.doc().screens[0].height as f64);
    let from = finish(&mut s).at;
    s.drag([from[0] * w, from[1] * h], [w * 0.25, h * 0.5]);
    let at = finish(&mut s).at;
    assert!((at[0] - 0.25).abs() < 0.01 && (at[1] - 0.5).abs() < 0.01, "{at:?}");
    s.key(CTRL, Key::Z);
    assert_eq!(finish(&mut s).at, from);
    // 画面の外にある光も、キャンバスの端の印で動かせる。向きも変えられる
    s.run(Cmd::Finish(FinishKind::Rays));
    let f = finish(&mut s);
    let a = f.angle.to_radians();
    let r = h.hypot(w) * 0.45;
    let tip = [f.at[0] * w - a.sin() * r, f.at[1] * h + a.cos() * r];
    s.drag(tip, [f.at[0] * w, tip[1]]);
    assert!(finish(&mut s).angle.abs() < 2.0, "{}", finish(&mut s).angle);
    // 印でない所を引いても、仕上げは動かない
    let now = finish(&mut s);
    s.hold(CTRL);
    s.drag([w * 0.9, h * 0.9], [w * 0.5, h * 0.9]);
    s.hold(Modifiers::NONE);
    assert_eq!(finish(&mut s), now);
}

#[test]
fn lines_are_toned_once() {
    let mut s = start(None);
    s.open("a", two());
    // 下に塗りがなければ、しない
    s.tab().select(vec![2]);
    s.run(Cmd::LineTone);
    assert_eq!(s.doc().screens[0].layers.len(), 2);
    s.tab().select(vec![3]);
    s.run(Cmd::LineTone);
    let l = s.tab().one().unwrap().clone();
    assert!(l.clip && l.finish().unwrap().kind == FinishKind::Trace);
    s.tab().select(vec![3]);
    s.run(Cmd::LineTone);
    assert_eq!((s.doc().screens[0].layers.len(), s.tab().sel.clone()), (3, vec![l.id]));
    // 切り抜いた線は、線とまとめてから掛ける
    s.key(CTRL, Key::Z);
    s.tab().select(vec![3]);
    s.run(Cmd::Clip);
    s.run(Cmd::LineTone);
    let d = s.doc();
    let g = &d.screens[0].layers[1];
    assert!(g.clip && g.children().len() == 2 && g.children()[1].clip && !g.children()[0].clip);
    let t = s.tab();
    t.refresh();
    let c = t.scene(t.screen).unwrap().pixel(200, 140);
    assert!(c[2] > c[0] + 30, "下の青になじむ {c:?}");
}

#[test]
fn own_finishes_are_kept_for_any_size() {
    let mut s = start(None);
    s.open("a", two());
    s.run(Cmd::Finish(FinishKind::Soft));
    let size = finish(&mut s).size;
    let k = s.doc().screens[0].width.min(s.doc().screens[0].height) as f64 / 1000.0;
    assert!((size - Finish::new(FinishKind::Soft).size * k).abs() < 1e-6);
    s.run(Cmd::Book(Page::Finish));
    s.press("選んだ仕上げを保存");
    s.app().book.as_mut().unwrap().query = "仕上げ 1".into();
    s.press("仕上げ 仕上げ 1");
    assert!((finish(&mut s).size - size).abs() < 1e-6);
}
