//! 飾りを置く、作り直す、点線にする。

mod common;

use common::*;
use egui_kittest::kittest::Queryable;
use gd_app::{commands::Cmd, library::Page};
use gd_core::*;

fn one(s: &mut Window) -> Layer {
    s.tab().one().expect("1つ選んでいる").clone()
}
fn open(s: &mut Window) {
    s.open("a", page(vec![]));
    s.app().toggle_book(Some(Page::Deco));
    s.steps(3);
}
fn find(s: &mut Window, q: &str) {
    s.app().book.as_mut().unwrap().query = q.into();
    s.steps(3);
}

#[test]
fn decorations_are_put_and_remade() {
    let mut s = start(None);
    open(&mut s);
    // 見せ方を選んでから押すと、その見せ方で置かれる
    find(&mut s, "き");
    s.press("飾り 丸い星");
    let l = one(&mut s);
    assert!(matches!(&l.content, Content::Shape(x) if x.line.is_none()));
    s.press("飾りを線だけにする");
    s.tab().select(vec![]);
    s.press("飾り 三日月");
    assert!(matches!(&one(&mut s).content, Content::Shape(x) if x.line.is_some()));
    s.press("塗りと線をずらす");
    s.press("飾り 稲妻");
    let duo = one(&mut s);
    assert!(matches!(duo.craft(), Some(Craft { make: Make::Duo(_), .. })));
    // 同じ物を続けて置いても、ぴったり重ならない
    s.press("飾り 稲妻");
    let b: Vec<_> = s.doc().screens[0].layers.iter().filter(|l| l.name == "稲妻").map(|l| l.craft().unwrap().at).collect();
    assert_eq!(b.len(), 2);
    assert!((b[0].x - b[1].x).abs() > 5.0);

    find(&mut s, "破片");
    s.press("飾り 破片");
    let was = one(&mut s);
    let n = was.children().len();
    assert!(n > 10);
    s.press("並べ直す");
    let now = one(&mut s);
    assert_eq!(now.id, was.id);
    assert_ne!(now.children(), was.children());
    // 色は、色の輪で変えられ、中の図形の色も変わる
    assert!(s.app().current_color() == was.craft().unwrap().colors[0]);
    s.app().apply_color(Color::hex(0x123456));
    let now = one(&mut s);
    assert_eq!(now.craft().unwrap().colors[0], Color::hex(0x123456));
    assert!(now.children().iter().any(|l| l.fill_ref() == Some(&Fill::Solid(Color::hex(0x123456)))));
    s.run(Cmd::Undo);
    s.run(Cmd::Undo);
    assert_eq!(one(&mut s), was);
}

#[test]
fn notes_keep_their_words() {
    let mut s = start(None);
    open(&mut s);
    find(&mut s, "付せん");
    s.press("飾り 付せん");
    let id = one(&mut s).id;
    let text = |s: &mut Window| s.doc().layer(id).unwrap().children().iter().find_map(|l| if let Content::Text(t) = &l.content { Some((l.id, t.text.clone())) } else { None });
    let (words, _) = text(&mut s).expect("文字が入っている");
    s.tab().edit("文字", None, |d| {
        if let Content::Text(t) = &mut d.layer_mut(words).unwrap().content {
            t.text = "本日".into()
        }
    });
    s.press("罫線");
    assert_eq!(text(&mut s), Some((words, "本日".into())));
    // 見本帳に残して、また使える
    s.press("選んだ飾りを保存");
    find(&mut s, "飾り 1");
    s.press("飾り 飾り 1");
    let l = one(&mut s);
    assert_ne!(l.id, id);
    assert!(matches!(l.craft(), Some(Craft { make: Make::Note(Note { rule: Rule::Lines, .. }), .. })));
}

#[test]
fn splashes_and_dashes_change_shape() {
    let mut s = start(None);
    open(&mut s);
    find(&mut s, "垂れる");
    s.press("飾り 垂れるしぶき");
    let was = one(&mut s);
    s.press("形を変える");
    assert_ne!(one(&mut s), was);
    s.tab().select(vec![]);
    find(&mut s, "丸い点の輪");
    s.press("飾り 丸い点の輪");
    let dash = |s: &mut Window| if let Content::Shape(x) = one(s).content { x.dash } else { None };
    assert_eq!(dash(&mut s), Some(Dash::DOTS));
    s.press("長い点線");
    assert_eq!(dash(&mut s), Some(Dash::LONG));
    s.press("実線");
    assert_eq!(dash(&mut s), None);
    assert!(s.h.query_by_label("線の長さ").is_none());
}
