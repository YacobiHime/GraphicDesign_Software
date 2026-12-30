//! キー操作の割り当ての検査。

mod common;
use common::*;

use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use gd_app::{commands::Cmd, keys::Base, state::Tool};
use gd_core::Document;

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::COMMAND;

fn window() -> Window {
    let mut s = start(None);
    s.open("x", Document::new("x", 400, 300, None));
    s
}

#[test]
fn presets_change_what_the_keys_do() {
    let mut s = window();
    let tool = |s: &mut Window, m, k| {
        s.app().set_tool(Tool::Text);
        s.steps(2);
        s.key(m, k);
        (s.app().tool, s.app().set.use_air)
    };
    assert_eq!(tool(&mut s, NONE, Key::V).0, Tool::Select);
    assert_eq!(tool(&mut s, NONE, Key::N), (Tool::Brush, false));

    // 設定の窓で選ぶと、すぐ変わる
    s.run(Cmd::Settings);
    s.press("sai2寄せ");
    s.key(NONE, Key::Escape);
    s.steps(3);
    assert_eq!(s.app().set.keys.base, Base::Sai);
    assert_eq!(tool(&mut s, NONE, Key::B), (Tool::Brush, true));
    assert_eq!(tool(&mut s, NONE, Key::V), (Tool::Brush, false));
    assert_eq!(tool(&mut s, NONE, Key::A).0, Tool::Region);
    assert_eq!(tool(&mut s, NONE, Key::M).0, Tool::Select);

    s.app().set.keys.base = Base::Photoshop;
    assert_eq!(tool(&mut s, NONE, Key::H).0, Tool::Hand);
    let flip = s.tab().view.flip;
    s.key(Modifiers::SHIFT, Key::H);
    assert_ne!(s.tab().view.flip, flip);
}

#[test]
fn any_command_can_have_a_new_key() {
    let mut s = window();
    s.run(Cmd::Keys);
    s.press("縁取りを追加のキー");
    // 使えないキーは理由を出して、待ち続ける
    s.key(NONE, Key::Num5);
    assert_eq!(s.app().set.keys.show(Cmd::AddStroke), "");
    s.key(CTRL | Modifiers::ALT, Key::S);
    assert_eq!(s.app().set.keys.show(Cmd::AddStroke), "Ctrl+Alt+S");

    // ほかの命令が使っていたキーは、新しい方だけに効く
    s.press("実寸で表示のキー");
    s.key(NONE, Key::T);
    let k = s.app().set.keys.clone();
    assert_eq!((k.show(Cmd::Actual), k.show(Cmd::Tool(Tool::Text))), ("T", ""));

    // 待っている間のEscは、やめるだけ。次のEscで窓が閉じる
    s.press("保存のキー");
    s.key(NONE, Key::Escape);
    assert!(s.app().dialog.is_some());
    assert_eq!(s.app().set.keys.show(Cmd::Save), "Ctrl+S");
    s.key(NONE, Key::Escape);
    assert!(s.app().dialog.is_none());

    s.steps(3);
    s.app().set_tool(Tool::Select);
    s.tab().view.zoom = 0.5;
    s.key(NONE, Key::T);
    assert_eq!((s.app().tool, s.tab().view.zoom), (Tool::Select, 1.0));

    s.run(Cmd::Keys);
    s.press("変えたキーを全部戻す");
    assert_eq!(s.app().set.keys, Default::default());
}

#[test]
fn copy_keys_stay_and_the_reason_is_shown() {
    let mut s = window();
    s.run(Cmd::Keys);
    s.press("影を付ける・外すのキー");
    s.h.event(Event::Copy);
    s.steps(2);
    assert_eq!(s.app().set.keys, Default::default());
    s.h.get_by_label("切り取り・コピー・貼り付けのキーは変えられません");
    s.press("なし");
    s.press("保存のキー");
    s.press("なし");
    assert_eq!(s.app().set.keys.show(Cmd::Save), "");
    s.press("保存のキー");
    s.press("戻す");
    assert_eq!(s.app().set.keys.show(Cmd::Save), "Ctrl+S");
}

#[test]
fn works_can_be_switched_with_the_keyboard() {
    let mut s = window();
    for _ in 0..2 {
        s.open("y", Document::new("y", 400, 300, None));
    }
    s.steps(4);
    assert_eq!(s.app().cur, 2);
    s.key(CTRL, Key::Tab);
    assert_eq!(s.app().cur, 0);
    s.steps(2);
    s.key(CTRL | Modifiers::SHIFT, Key::Tab);
    assert_eq!(s.app().cur, 2);
}
