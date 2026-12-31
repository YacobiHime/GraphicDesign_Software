//! 差分とリムライトの操作の検査。
mod common;

use common::*;
use eframe::egui::Key;
use gd_app::{Dialog, commands::Cmd};
use gd_core::*;

fn faces() -> Document {
    let mut a = shape(2, 100.0, 100.0, 60.0, 20.0, 0xff0000);
    let mut b = shape(3, 100.0, 100.0, 20.0, 60.0, 0x0000ff);
    (a.name, b.name) = ("笑顔".into(), "泣き".into());
    page(vec![shape(1, 60.0, 60.0, 200.0, 200.0, 0xffe0c0), a, b])
}
fn seen(s: &mut Window, ids: &[Id]) -> Vec<bool> {
    ids.iter().map(|&i| s.doc().layer(i).unwrap().visible).collect()
}

#[test]
fn layers_become_variants_and_switch() {
    let mut s = start(None);
    s.open("a", faces());
    s.tab().select(vec![2, 3]);
    s.run(Cmd::Variant);
    let f = s.tab().one().unwrap().clone();
    assert!(f.is_variant() && f.children().len() == 2);
    // 2つとも見えていたので、上の物だけになる
    assert_eq!(seen(&mut s, &[2, 3]), [false, true]);
    s.press("差分 笑顔");
    assert_eq!(seen(&mut s, &[2, 3]), [true, false]);
    // 一覧の丸い印でも切り替わる
    s.press("泣きを表示する");
    assert_eq!(seen(&mut s, &[2, 3]), [false, true]);
    s.key(CTRL, Key::Z);
    assert_eq!(seen(&mut s, &[2, 3]), [true, false]);
    s.run(Cmd::NextVariant);
    s.run(Cmd::NextVariant);
    s.run(Cmd::PrevVariant);
    assert_eq!(seen(&mut s, &[2, 3]), [false, true]);
    s.press("差分 なし");
    assert_eq!(seen(&mut s, &[2, 3]), [false, false]);
    // 描き足した物は差分に加わり、いつも見せる物にもできる
    s.tab().edit("足す", None, |d| {
        let l = shape(9, 0.0, 0.0, 10.0, 10.0, 0x00ff00);
        d.layer_mut(f.id).unwrap().children_mut().unwrap().push(l);
        d.next_id = d.next_id.max(10);
    });
    s.press("差分 笑顔");
    assert_eq!(seen(&mut s, &[2, 3, 9]), [true, false, false]);
    s.tab().select(vec![9]);
    s.press("切り替えに入れず、いつも見せる");
    assert_eq!(seen(&mut s, &[2, 3, 9]), [true, false, true]);
    // やめると、それぞれの表示に戻る
    s.tab().select(vec![f.id]);
    s.press("中身を1つだけ見せる");
    s.press("泣きを表示する");
    assert_eq!(seen(&mut s, &[2, 3, 9]), [true, true, true]);
}

#[test]
fn combinations_are_written_from_the_dialog() {
    let mut s = start(None);
    let dir = std::env::temp_dir().join(format!("gd-app-variants-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    s.open("少女", faces());
    s.tab().select(vec![2, 3]);
    s.run(Cmd::Variant);
    s.tab().variant_dir = Some(dir.clone());
    s.tab().select(vec![]);
    s.press("差分をまとめて書き出す…");
    assert!(matches!(&s.app().dialog, Some(Dialog::Export(e)) if e.vary));
    s.press("なし");
    s.press("3枚を書き出す");
    s.wait("書き出し", |a| a.jobs.busy == 0);
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(
        names,
        ["少女_なし.png", "少女_泣き.png", "少女_笑顔.png", "少女_variants.json"]
            .map(String::from)
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    );
    // 書き出しても、作品の見え方は変わらない
    assert_eq!(seen(&mut s, &[2, 3]), [false, true]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rim_light_from_the_panel() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 300.0, 200.0, 0x202040)]));
    s.click(200.0, 200.0);
    s.press("リムライト");
    let r = s.tab().one().unwrap().effects.rim.unwrap();
    assert_eq!(r.width, 4.0, "大きさに合わせる");
    s.press("リムライトの色");
    s.app().apply_color(Color::hex(0x66ccff));
    assert_eq!(s.tab().one().unwrap().effects.rim.unwrap().color, Color::hex(0x66ccff));
    s.run(Cmd::Rim);
    assert!(s.tab().one().unwrap().effects.rim.is_none());
}

#[test]
fn new_layers_go_above_the_variants() {
    let mut s = start(None);
    s.open("a", faces());
    s.tab().select(vec![2, 3]);
    s.run(Cmd::Variant);
    let f = s.tab().sel[0];
    s.tab().select(vec![3]);
    s.run(Cmd::Finish(FinishKind::Bloom));
    let new = s.tab().sel[0];
    assert_eq!((s.doc().place(new).unwrap().parent, seen(&mut s, &[2, 3])), (None, vec![false, true]));
    // 複製は差分に加わり、増えた方が見える
    s.tab().select(vec![3]);
    s.run(Cmd::Duplicate);
    let copy = s.tab().sel[0];
    assert_eq!((s.doc().place(copy).unwrap().parent, seen(&mut s, &[2, 3, copy])), (Some(f), vec![false, false, true]));
}
