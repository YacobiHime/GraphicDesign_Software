//! ガイド線：引く、動かす、消す、ぴったり付く。

mod common;

use common::*;
use eframe::egui::{Key, Modifiers};
use gd_app::{commands::Cmd, guides::Lay, state::Tool};
use gd_core::*;

fn lines(s: &mut Window) -> (Vec<f64>, Vec<f64>) {
    let g = &s.doc().screens[0].guides;
    (g.x.clone(), g.y.clone())
}

/// 640×400の画面に、四角が1つ
fn open() -> Window {
    let mut s = start(None);
    let mut d = page(vec![shape(1, 50.0, 60.0, 100.0, 80.0, 0x3366ff)]);
    (d.screens[0].width, d.screens[0].height) = (640, 400);
    s.open("a", d);
    s
}

#[test]
fn lines_are_laid_removed_and_undone() {
    let mut s = open();
    let before = s.doc().clone();
    s.run(Cmd::Guide(Lay::Center));
    assert_eq!(lines(&mut s), (vec![320.0], vec![200.0]));
    s.app().set.guides.margin = 40.0;
    s.run(Cmd::Guide(Lay::Margin));
    assert_eq!(lines(&mut s), (vec![320.0, 40.0, 600.0], vec![200.0, 40.0, 360.0]));
    // もう一度で、その線だけ消える
    s.run(Cmd::Guide(Lay::Center));
    assert_eq!(lines(&mut s), (vec![40.0, 600.0], vec![40.0, 360.0]));
    // 見た目と書き出す絵は変わらない
    let draw = |d: &Document| gd_render::Renderer::new(test_fonts()).scenes(d).remove(0).flatten();
    assert!(draw(s.doc()) == draw(&before));
    // 保存しても残る
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("a.gda");
    gd_io::Saver::default().save(s.doc(), &at, None).unwrap();
    assert_eq!(gd_io::load(&at).unwrap().document.screens[0].guides, s.doc().screens[0].guides);
    s.run(Cmd::Guide(Lay::Clear));
    assert!(s.doc().screens[0].guides.is_empty());
    (0..4).for_each(|_| s.run(Cmd::Undo));
    assert_eq!(s.doc().screens, before.screens);
    // 1本ずつ引く時は、重ならない
    s.run(Cmd::Guide(Lay::Down));
    s.run(Cmd::Guide(Lay::Down));
    assert_eq!(lines(&mut s).0, [160.0, 180.0]);
    // 入らない大きさなら、引かずに知らせる
    s.app().set.guides.margin = 900.0;
    s.run(Cmd::Guide(Lay::Columns));
    assert_eq!(lines(&mut s).0.len(), 2);
    assert!(s.app().toast.as_ref().is_some_and(|t| t.text.contains("引けませんでした")));
}

#[test]
fn lines_move_and_leave_by_dragging() {
    let mut s = open();
    s.run(Cmd::Guide(Lay::Center));
    s.drag([320.0, 330.0], [411.0, 300.0]);
    assert_eq!(lines(&mut s), (vec![411.0], vec![200.0]));
    s.run(Cmd::Undo);
    assert_eq!(lines(&mut s).0, [320.0]);
    // 画面の外へ出すと消える
    s.drag([500.0, 200.0], [500.0, -30.0]);
    assert_eq!(lines(&mut s), (vec![320.0], vec![]));
    // 物の上では、物が動く
    s.tab().doc.screens[0].guides.x = vec![100.0];
    s.drag([100.0, 100.0], [300.0, 250.0]);
    assert_eq!(lines(&mut s).0, [100.0]);
    assert!(s.doc().layer(1).unwrap().xf.x > 200.0);
    // 「画面」の道具では、線を優先する。隠した線はつかめない
    s.run(Cmd::Tool(Tool::Screen));
    s.drag([100.0, 20.0], [130.0, 20.0]);
    assert_eq!(lines(&mut s).0, [130.0]);
    s.run(Cmd::ShowGuides);
    s.drag([130.0, 20.0], [135.0, 20.0]);
    assert_eq!(lines(&mut s).0, [130.0]);
}

#[test]
fn things_stick_to_the_lines() {
    let mut s = open();
    s.tab().doc.screens[0].guides = Guides { x: vec![187.0, 433.0], y: vec![271.0] };
    s.tab().select(vec![1]);
    s.steps(2);
    let near = |s: &mut Window| 4.0 * s.tab().view.ppp / s.tab().view.zoom;
    // 左の辺が線の近くに来たら付く
    let e = near(&mut s);
    s.drag([100.0, 100.0], [100.0 + 137.0 + e, 100.0]);
    assert_eq!(s.doc().layer(1).unwrap().xf.x, 187.0);
    // 右下の角を引いて、大きさを線に合わせる
    s.drag([287.0, 140.0], [433.0 - e, 271.0 + e]);
    let b = s.tab().bounds(1).unwrap();
    assert_eq!((b.x1.round(), b.y1.round()), (433.0, 271.0));
    // 新しい図形も、両方の角が付く
    s.key(Modifiers::NONE, Key::Escape);
    s.app().tool = Tool::Shape;
    s.drag([433.0 + e, 271.0 + e], [560.0, 380.0]);
    let l = s.doc().screens[0].layers.last().unwrap().clone();
    assert_eq!((l.xf.x, l.xf.y), (433.0, 271.0));
    // Ctrlを押している間と、線を隠している時は付かない
    s.run(Cmd::ShowGuides);
    s.app().tool = Tool::Shape;
    s.drag([187.0 + e, 20.0], [300.0, 50.0]);
    assert_ne!(s.doc().screens[0].layers.last().unwrap().xf.x, 187.0);
}
