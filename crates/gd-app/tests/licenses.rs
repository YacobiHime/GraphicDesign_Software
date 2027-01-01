//! 使っている部品の使用許諾の一覧の検査。

mod common;

use common::*;
use egui_kittest::kittest::Queryable;
use gd_app::{Dialog, commands::Cmd, licenses::Book};

/// 部品を変えたのに一覧を作り直していなければ、ここで分かる。
#[test]
fn the_list_matches_the_parts_in_use() {
    let lock = include_str!("../../../Cargo.lock");
    let get = |b: &str, k: &str| b.lines().find_map(|l| Some(l.strip_prefix(k)?.strip_prefix(" = \"")?.strip_suffix('"')?.to_owned()));
    let mut names: Vec<String> =
        lock.split("[[package]]").skip(1).filter(|b| get(b, "source").is_some()).map(|b| format!("{} {}\n", get(b, "name").unwrap(), get(b, "version").unwrap())).collect();
    names.sort();
    let mark = names.concat().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, c| (h ^ c as u64).wrapping_mul(0x100_0000_01b3));
    let book = Book::read();
    assert_eq!(book.lock, format!("{mark:016x}"), "部品が変わりました。python3 installer/licenses.py を動かしてください");
    for p in &book.parts {
        assert!(book.text(p).len() > 200 && !p.license.is_empty(), "{}の許諾の文がない", p.name);
        assert!(p.home.starts_with("https://") || p.home.starts_with("http://"), "{}", p.name);
    }
    // 渡せなくなる条件の許諾は、混ざっていない
    assert!(!book.whole().contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(book.parts.len() > 150 && book.parts.iter().any(|p| p.name == "epaint_default_fonts" && p.license.contains("OFL-1.1")));
}

#[test]
fn the_list_opens_from_help_and_can_be_searched() {
    let mut s = start(None);
    s.run(Cmd::Licenses);
    s.steps(3);
    s.h.get_by_label_contains("Copyright notices for The Rust Standard Library");
    let Some(Dialog::Licenses(l)) = &mut s.app().dialog else { panic!() };
    l.query = "WINIT".into();
    s.steps(3);
    assert!(s.h.query_by_label("部品 accesskit").is_none());
    s.press("部品 winit");
    s.steps(3);
    s.h.get_by_label_contains("TERMS AND CONDITIONS FOR USE");
    s.press("閉じる");
    assert!(s.app().dialog.is_none());
}
