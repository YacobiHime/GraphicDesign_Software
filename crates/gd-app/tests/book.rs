//! 見本帳と、塗りの欄の操作の検査。

mod common;

use std::sync::Arc;

use common::*;
use eframe::egui::{Key, Modifiers, pos2, vec2};
use egui_kittest::kittest::Queryable;
use gd_app::{
    commands::Cmd,
    library::{Library, MINE, Page, stock},
    state::{Target, Tool},
};
use gd_core::*;

fn fill(s: &mut Window, id: Id) -> Fill {
    *s.doc().layer(id).unwrap().fill_ref().unwrap()
}
fn two() -> Document {
    page(vec![shape(2, 100.0, 100.0, 200.0, 100.0, 0x3a6fd8), text(3, 100.0, 300.0, 80.0, "はじめる")])
}

#[test]
fn samples_change_what_is_selected() {
    let mut s = start(None);
    s.open("a", two());
    s.click(150.0, 150.0);
    // 色の枠の「見本帳」で開く
    s.press("見本帳");
    assert!(s.app().book.is_some());
    s.press("色 体力");
    assert_eq!(fill(&mut s, 2), Fill::Solid(Color::hex(0xe23b4e)));
    s.press("グラデーションの見本");
    s.press("グラデ 夕焼け");
    assert_eq!(fill(&mut s, 2).stops().len(), 4);
    // 柄に変えても元に戻せて、選んだ物だけが変わる
    s.press("柄の見本");
    s.press("柄 水玉");
    assert!(matches!(fill(&mut s, 2), Fill::Pattern { tile: Tile::Dots, .. }));
    assert_eq!(fill(&mut s, 3), Fill::Solid(Color::BLACK));
    s.key(CTRL, Key::Z);
    assert_eq!(fill(&mut s, 2).stops().len(), 4);
    s.key(CTRL, Key::Z);
    s.key(CTRL, Key::Z);
    assert_eq!(fill(&mut s, 2), Fill::Solid(Color::hex(0x3a6fd8)));
    // 1色の物に柄を付けると、元の色が下に残る
    s.app().book.as_mut().unwrap().query = "星".into();
    s.press("柄 星");
    let Fill::Pattern { a, b, .. } = fill(&mut s, 2) else { panic!() };
    assert_eq!(b, Color::hex(0x3a6fd8));
    assert_ne!(a, b);
    // 柄を選び直しても、色はそのまま
    s.app().book.as_mut().unwrap().query = "市松".into();
    s.press("柄 市松");
    s.app().book.as_mut().unwrap().query.clear();
    let Fill::Pattern { tile, a: a2, b: b2, .. } = fill(&mut s, 2) else { panic!() };
    assert_eq!((tile, a2, b2), (Tile::Checker, a, b));
    s.press("スタイルの見本");
    s.tab().select(vec![2, 3]);
    s.press("スタイル 二重フチ");
    for id in [2, 3] {
        assert_eq!(s.doc().layer(id).unwrap().effects.strokes.len(), 2);
    }
    // 使った物は「最近」に出て、新しい物が先に来る
    let names: Vec<_> = s.app().library.recent.iter().map(|e| e.name.clone()).collect();
    assert_eq!(names, ["二重フチ", "市松", "星", "水玉", "夕焼け", "体力"]);
    s.press("見本帳を閉じる");
    assert!(s.app().book.is_none());
}

#[test]
fn searching_and_folding_groups() {
    let mut s = start(None);
    s.open("a", two());
    s.key(Modifiers::NONE, Key::F6);
    s.press("図形の見本");
    assert!(s.h.query_by_label("図形 ハート").is_some());
    s.press("まとまり 記号");
    assert!(s.h.query_by_label("図形 ハート").is_none());
    // 探す時は、閉じたまとまりの中も見つかる。ひらがなでもよい
    s.app().book.as_mut().unwrap().query = "はーと".into();
    s.steps(2);
    assert!(s.h.query_by_label("図形 ハート").is_some() && s.h.query_by_label("図形 右矢印").is_none());
    s.app().book.as_mut().unwrap().query = "矢印".into();
    s.steps(2);
    assert!(s.h.query_by_label("図形 右矢印").is_some() && s.h.query_by_label("図形 山形").is_some());
    s.key(Modifiers::NONE, Key::F6);
    assert!(s.app().book.is_none());
}

#[test]
fn a_figure_is_drawn_by_dragging() {
    let mut s = start(None);
    s.open("a", two());
    s.run(Cmd::Book(Page::Figure));
    s.press("図形 ハート");
    assert_eq!(s.app().tool, Tool::Shape);
    s.app().book = None;
    s.steps(2);
    s.drag([400.0, 100.0], [600.0, 200.0]);
    let id = s.tab().sel[0];
    let Content::Shape(h) = s.doc().layer(id).unwrap().content.clone() else { panic!() };
    assert_eq!((h.kind, h.w, h.h), (ShapeKind::Path, 200.0, 100.0));
    // Shiftで、元の縦横の割合になる
    s.app().set_tool(Tool::Shape);
    let (a, b) = (s.at(400.0, 300.0), s.at(500.0, 330.0));
    s.h.event(eframe::egui::Event::PointerMoved(a));
    s.steps(1);
    s.button(a, eframe::egui::PointerButton::Primary, true);
    s.hold(Modifiers::SHIFT);
    s.h.event(eframe::egui::Event::PointerMoved(b));
    s.steps(1);
    s.button(b, eframe::egui::PointerButton::Primary, false);
    s.hold(Modifiers::NONE);
    s.steps(1);
    let id = s.tab().sel[0];
    let Content::Shape(k) = s.doc().layer(id).unwrap().content.clone() else { panic!() };
    let want = stock().iter().find_map(|e| if let (gd_app::library::Item::Figure(f), "ハート") = (&e.item, &*e.name) { Some(f.w / f.h) } else { None }).unwrap();
    assert!((k.w / k.h - want).abs() < 0.03, "{} {}", k.w, k.h);
    // 押すだけでも置ける。普通の図形に戻すこともできる
    s.app().set_tool(Tool::Shape);
    s.click(200.0, 450.0);
    let id = s.tab().sel[0];
    assert!(matches!(&s.doc().layer(id).unwrap().content, Content::Shape(s) if s.kind == ShapeKind::Path && s.w > 40.0));
    s.app().set_tool(Tool::Shape);
    s.press("円");
    s.click(300.0, 500.0);
    let id = s.tab().sel[0];
    assert!(matches!(&s.doc().layer(id).unwrap().content, Content::Shape(s) if s.kind == ShapeKind::Ellipse));
}

#[test]
fn stops_of_a_gradient_are_edited_on_the_bar() {
    let mut s = start(None);
    s.open("a", two());
    s.click(150.0, 150.0);
    s.press("グラデーションにする");
    let f = fill(&mut s, 2);
    assert_eq!((f.stops().len(), f.first()), (2, Some(Color::hex(0x3a6fd8))));
    // 帯の真ん中を押すと、間の色が増えて、その色が選ばれる
    let bar = s.h.get_by_label("色の並び");
    bar.scroll_to_me();
    s.steps(3);
    let r = s.h.get_by_label("色の並び").rect();
    s.click_at(r.min + vec2(8.0 + (r.width() - 16.0) * 0.5, 10.0));
    let f = fill(&mut s, 2);
    assert_eq!(f.stops().len(), 3);
    assert!((f.stops()[1].0 - 0.5).abs() < 0.02);
    assert_eq!(s.tab().target, Target::Mid(0));
    s.press("#ffd978");
    assert_eq!(fill(&mut s, 2).stops()[1].1, Color::hex(0xffd978));
    // つまみを引くと、場所が変わる
    let a = s.h.get_by_label("グラデーションの途中の色1").rect().center();
    s.drag_at(a, a + vec2((r.width() - 16.0) * 0.25, 0.0));
    let at = fill(&mut s, 2).stops()[1].0;
    assert!((at - 0.75).abs() < 0.03, "{at}");
    // 引いている間の変化は、1回で元に戻る
    s.key(CTRL, Key::Z);
    assert!((fill(&mut s, 2).stops()[1].0 - 0.5).abs() < 0.02);
    s.press("色の並びを逆にする");
    assert_eq!(fill(&mut s, 2).stops()[2].1, Color::hex(0x3a6fd8));
    s.press("円形のグラデーション");
    assert!(matches!(fill(&mut s, 2), Fill::Gradient { round: true, .. }));
    // ダブルクリックで外す
    let a = s.h.get_by_label("グラデーションの途中の色1").rect().center();
    s.click_at(a);
    s.click_at(a);
    s.steps(2);
    assert_eq!(fill(&mut s, 2).stops().len(), 2);
    // 1色に戻し、柄にもできる
    s.press("柄にする");
    assert!(matches!(fill(&mut s, 2), Fill::Pattern { .. }));
    s.press("下を透かす");
    assert!(matches!(fill(&mut s, 2), Fill::Pattern { b: Color([.., 0]), .. }));
    s.press("1色にする");
    assert!(matches!(fill(&mut s, 2), Fill::Solid(_)));
}

#[test]
fn a_picture_gets_a_clipped_layer_on_top() {
    let mut s = start(None);
    let mut d = page(vec![]);
    let px = Arc::new([200, 100, 50, 255].repeat(80 * 60));
    d.assets.insert(5, Arc::new(Asset { name: "絵".into(), width: 80, height: 60, cut: None, warp: None, origin: [0, 0], source: None, pixels: px }));
    let mut l = Layer::new(2, Content::Image { asset: 5, nine: None });
    l.xf = Xf::at(300.0, 200.0);
    d.screens[0].layers.push(l);
    s.open("a", d);
    s.tab().select(vec![2]);
    s.run(Cmd::Book(Page::Tile));
    s.press("柄 水玉");
    let list = &s.doc().screens[0].layers;
    assert_eq!(list.len(), 2);
    assert!(list[1].clip && list[1].name == "水玉" && (list[1].xf.x, list[1].xf.y) == (300.0, 200.0));
    assert!(matches!(&list[1].content, Content::Shape(s) if (s.w, s.h) == (80.0, 60.0)));
    // 何も選んでいない時は、画面に敷くかを選べる
    s.tab().select(vec![]);
    s.press("柄 斜めじま");
    assert_eq!(s.doc().screens[0].layers.len(), 2);
    s.press("画面いっぱいに敷く");
    let l = &s.doc().screens[0].layers;
    assert!(l.len() == 3 && matches!(&l[0].content, Content::Shape(s) if (s.w, s.h) == (800.0, 600.0)));
}

#[test]
fn own_samples_stay_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(Some(dir.path()));
    let mut d = two();
    // 絵を並べた柄
    let px = Arc::new([200, 100, 50, 255, 0, 0, 0, 0].repeat(8 * 8));
    d.assets.insert(5, Arc::new(Asset { name: "布".into(), width: 16, height: 8, cut: None, warp: None, origin: [0, 0], source: None, pixels: px }));
    *d.layer_mut(2).unwrap().fill_mut().unwrap() = Fill::Pattern { tile: Tile::Image(5), a: Color::BLACK, b: Color::WHITE, size: 16.0, angle: 0.0 };
    s.open("a", d);
    s.tab().select(vec![2]);
    s.run(Cmd::Book(Page::Tile));
    s.press("今の柄を保存");
    s.tab().select(vec![3]);
    s.run(Cmd::Style(3));
    s.run(Cmd::Book(Page::Style));
    s.press("今の見た目を保存");
    s.run(Cmd::Book(Page::Ramp));
    s.press("今のグラデーションを保存");
    // グラデーションでない物は、保存せずに理由を伝える
    s.tab().select(vec![2]);
    s.press("今のグラデーションを保存");
    assert!(s.app().toast.as_ref().unwrap().text.contains("グラデーションで塗った"));
    let names: Vec<_> = s.app().library.entries.iter().map(|e| (e.group.clone(), e.name.clone())).collect();
    assert_eq!(names, [(MINE.into(), "柄 1".into()), (MINE.into(), "スタイル 1".into()), (MINE.into(), "グラデーション 1".to_string())]);
    s.steps(3);
    s.app().jobs.flush();
    drop(s);

    let mut s = start(Some(dir.path()));
    assert_eq!(s.app().library.entries.len(), 3);
    s.open("b", two());
    s.tab().select(vec![2]);
    s.run(Cmd::Book(Page::Tile));
    s.press("柄 柄 1");
    // 絵は、使う作品の中に写る
    let Fill::Pattern { tile: Tile::Image(id), .. } = fill(&mut s, 2) else { panic!() };
    assert_eq!((s.doc().assets[&id].width, s.doc().used_assets().len()), (16, 1));
    // 保存した見た目は、どの大きさの文字でも同じ割合になる
    s.tab().doc.layer_mut(3).unwrap().transform(kurbo::Point::ZERO, 0.5, 0.0);
    s.tab().select(vec![3]);
    s.run(Cmd::Book(Page::Style));
    s.press("スタイル スタイル 1");
    assert_eq!(s.doc().layer(3).unwrap().effects.strokes[0].width, 3.0);
    // 消すと、絵のファイルを使う物もなくなる
    let ids = s.app().library.entries.iter().map(|e| e.id).collect();
    s.app().library.remove(&ids, &Default::default());
    s.steps(3);
    assert!(s.app().library.pictures.is_empty() && s.app().library.recent.is_empty());
    s.app().jobs.flush();
    drop(s);
    assert!(Library::load(dir.path(), &Default::default()).0.entries.is_empty());
}

#[test]
fn a_broken_library_is_kept_aside() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("library")).unwrap();
    std::fs::write(dir.path().join("library/library.json"), b"{ broken").unwrap();
    let (l, said) = Library::load(dir.path(), &Default::default());
    assert_eq!((l, said.is_some()), (Library::default(), true));
    assert!(dir.path().join("library/library-読めなかった物.json").exists());
}

#[test]
fn brushes_are_picked_and_remember_their_size() {
    let mut s = start(None);
    s.open("絵", page(vec![]));
    s.run(Cmd::Book(Page::Brush));
    s.press("ブラシ チョーク");
    assert_eq!(s.app().tool, Tool::Brush);
    assert!(s.app().brush().stamp.is_some());
    s.app().brush_mut().size = 77.0;
    s.press("ブラシ 平筆");
    assert_eq!(s.app().brush().size, 56.0);
    s.press("ブラシ チョーク");
    assert_eq!(s.app().brush().size, 77.0, "前に使った時の大きさに戻る");
    s.press("選んだ時の設定に戻す");
    assert_eq!(s.app().brush().size, 30.0);
    // すぐ持ち替えられる2つと、行き来できる
    s.press("くっきりしたブラシ");
    assert!(s.app().brush().stamp.is_none());
    s.press("見本帳のブラシ チョーク");
    assert!(s.app().brush().stamp.is_some());
    // 消しゴムは、別に覚える
    s.run(Cmd::Tool(Tool::Eraser));
    assert!(s.app().brush().stamp.is_none());
    s.press("ブラシ かすれ筆");
    assert_eq!((s.app().tool, s.app().brush().size), (Tool::Eraser, 64.0));
    s.run(Cmd::Tool(Tool::Brush));
    assert_eq!(s.app().brush().size, 30.0);
}

#[test]
fn a_shape_becomes_a_brush() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(Some(dir.path()));
    s.open("絵", page(vec![shape(5, 300.0, 300.0, 60.0, 20.0, 0x00ff00)]));
    s.run(Cmd::Book(Page::Brush));
    s.press("選んだ絵をブラシにする");
    assert!(s.app().library.entries.is_empty(), "何も選んでいなければ、作らない");
    s.tab().select(vec![5]);
    s.press("選んだ絵をブラシにする");
    let b = s.app().brush();
    assert_eq!((s.app().tool, b.size, b.stamp.unwrap().gap), (Tool::Brush, 60.0, 1.0));
    // 横に引くと、60画素ごとに同じ形が並ぶ。色は、今の色になる
    s.tab().select(vec![]);
    s.app().apply_color(Color::hex(0xff0000));
    s.app().brush_mut().stamp.as_mut().unwrap().gap = 2.0;
    s.drag([100.0, 100.0], [340.0, 100.0]);
    s.tab().refresh();
    let at = |s: &mut Window, x: i32, y: i32| s.tab().scene(1).unwrap().pixel(x, y);
    for x in [100, 220, 340] {
        assert_eq!(at(&mut s, x, 100), [255, 0, 0, 255], "x={x}");
        assert_eq!((at(&mut s, x, 115), at(&mut s, x + 28, 108)), ([255; 4], [255, 0, 0, 255]), "x={x}");
    }
    assert_eq!(at(&mut s, 160, 100), [255; 4]);
    // 次に開いた時も使える
    s.steps(2);
    s.app().jobs.flush();
    drop(s);
    let mut s = start(Some(dir.path()));
    assert_eq!(s.app().library.entries.len(), 1);
    let gd_app::library::Item::Brush(b) = s.app().library.entries[0].item else { panic!() };
    assert!(s.app().nib(&b).is_some());
}

#[test]
fn a_brush_can_be_saved() {
    let mut s = start(None);
    s.open("絵", page(vec![]));
    s.run(Cmd::Tool(Tool::Brush));
    s.app().brush_mut().size = 123.0;
    s.run(Cmd::Book(Page::Brush));
    s.press("今のブラシを保存");
    let e = s.app().library.entries[0].clone();
    assert_eq!((e.name.as_str(), e.item.page()), ("ブラシ 1", Some(Page::Brush)));
    s.app().brush_mut().size = 5.0;
    s.app().use_entry(&e);
    assert_eq!(s.app().brush().size, 123.0);
}

#[test]
fn files_are_read_into_the_book() {
    let dir = tempfile::tempdir().unwrap();
    let from = tempfile::tempdir().unwrap();
    let file = |name: &str, b: &[u8]| {
        let p = from.path().join(name);
        std::fs::write(&p, b).unwrap();
        p
    };
    let gpl = |n: &str| format!("GIMP Palette\n#\n1 2 3 {n}\n255 0 0 赤\n");
    let palette = file("肌.gpl", gpl("こい").as_bytes());
    let px: Vec<u8> = (0..400).flat_map(|i| if i % 20 < 10 { [255; 4] } else { [0, 0, 0, 255] }).collect();
    let png = file("板.png", &gd_io::png(20, 20, &px, true).unwrap());
    let svg = file("三角.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 10H10L5 0Z"/></svg>"#);
    let broken = file("だめ.abr", b"\0\x06\0\x02xxxx");

    let mut s = start(Some(dir.path()));
    s.open("絵", page(vec![shape(5, 300.0, 300.0, 60.0, 20.0, 0x00ff00)]));
    s.app().read_packs(vec![palette.clone()]);
    s.wait("読み込み", |a| !a.library.entries.is_empty());
    s.steps(2);
    assert!(s.app().toast.as_ref().unwrap().text.contains("「肌」から、色2個"), "{}", s.app().toast.as_ref().unwrap().text);
    s.press("まとまり 肌");
    s.press("まとまり 肌");
    s.tab().select(vec![5]);
    s.press("色 こい");
    assert_eq!(fill(&mut s, 5), Fill::Solid(Color::hex(0x010203)));
    // 同じファイルをもう一度読み込んでも、増えない
    s.app().read_packs(vec![palette.clone()]);
    s.wait("読み込み", |a| a.toast.as_ref().is_some_and(|t| t.text.contains("もう見本帳に入っています")));
    assert_eq!(s.app().library.entries.len(), 2);
    // 一部を消してから読み直すと、その分だけ足す
    let red = s.app().library.entries[1].id;
    s.app().forget(&[red].into(), "赤");
    s.app().read_packs(vec![palette.clone()]);
    s.wait("読み込み", |a| a.library.entries.len() == 2);
    // 名前が同じでも中身が違えば、前の物を消さずに分けて足す
    std::fs::write(&palette, gpl("うすい")).unwrap();
    s.app().read_packs(vec![palette]);
    s.wait("読み込み", |a| a.library.entries.iter().any(|e| e.name == "うすい"));
    let groups: Vec<_> = s.app().library.entries.iter().map(|e| e.group.clone()).collect();
    assert_eq!(groups, ["肌", "肌", "肌（2）", "肌（2）"]);
    // 消した物は戻せる
    let two = s.app().library.entries[2..].iter().map(|e| e.id).collect();
    let before = s.app().library.entries.clone();
    s.app().forget(&two, "肌（2）");
    assert_eq!(s.app().library.entries.len(), 2);
    s.press("見本帳に戻す");
    assert_eq!(s.app().library.entries, before);
    s.app().forget(&two, "肌（2）");
    // 絵は、開いているページの素材になる
    s.app().toggle_book(Some(Page::Tile));
    s.app().read_packs(vec![png.clone()]);
    s.wait("読み込み", |a| a.library.entries.len() == 3);
    assert_eq!(s.app().library.entries[2].item.page(), Some(Page::Tile));
    s.app().toggle_book(Some(Page::Brush));
    s.app().read_packs(vec![png, svg, broken]);
    s.wait("読み込み", |a| a.library.entries.len() == 5);
    let pages: Vec<_> = s.app().library.entries[3..].iter().map(|e| (e.name.clone(), e.group.clone(), e.item.page().unwrap())).collect();
    let loose = gd_app::packs::LOOSE;
    assert_eq!(pages, [("板".into(), loose.into(), Page::Brush), ("三角".into(), loose.into(), Page::Figure)]);
    assert!(matches!(&s.app().dialog, Some(gd_app::Dialog::Message { text, .. }) if text.contains("だめ.abr")));
    // 残し終えたら、ブラシの先端は手放す。使う時に読み直せる
    s.wait("保存", |a| a.jobs.saving == 0 && a.library.pictures.len() == 1);
    let ask = |s: &mut Window| {
        let gd_app::library::Item::Brush(b) = s.app().library.entries.iter().find(|e| e.name == "板" && e.item.page() == Some(Page::Brush)).unwrap().item else { panic!() };
        s.app().nib(&b).unwrap().1.full().2.iter().all(|&v| v == 255)
    };
    assert!(ask(&mut s));
    s.app().jobs.flush();
    drop(s);
    let mut s = start(Some(dir.path()));
    assert_eq!((s.app().library.entries.len(), s.app().library.pictures.len()), (5, 1));
    assert!(ask(&mut s));
    // 消した絵のファイルは、戻せるように残り、次に始めた時になくなる
    let count = || std::fs::read_dir(dir.path().join("library")).unwrap().count();
    assert_eq!(count(), 3);
    let all = s.app().library.entries.iter().map(|e| e.id).collect();
    s.app().forget(&all, "全部");
    s.steps(2);
    s.app().jobs.flush();
    s.steps(2);
    s.app().bring_back();
    assert!(ask(&mut s));
    // 手に持っているブラシの先端は、見本を消しても、始め直しても残る
    let b = s.app().library.entries.iter().find(|e| e.name == "板" && e.item.page() == Some(Page::Brush)).unwrap().clone();
    s.app().use_entry(&b);
    s.app().forget(&all, "全部");
    s.steps(2);
    s.app().jobs.flush();
    drop(s);
    let mut s = start(Some(dir.path()));
    assert_eq!((s.app().library.entries.len(), count()), (0, 2));
    s.app().tool = Tool::Brush;
    let b = s.app().brush();
    assert!(s.app().nib(&b).is_some());
}

#[test]
fn files_go_to_the_book_or_to_the_picture() {
    let from = tempfile::tempdir().unwrap();
    let (palette, png) = (from.path().join("肌.gpl"), from.path().join("板.png"));
    std::fs::write(&palette, "GIMP Palette\n255 0 0 赤\n0 0 255 青\n").unwrap();
    let px: Vec<u8> = (0..400).flat_map(|i| [(i % 20) as u8 * 12, 0, 0, 255]).collect();
    std::fs::write(&png, gd_io::png(20, 20, &px, true).unwrap()).unwrap();
    let all = || vec![palette.clone(), png.clone()];

    let mut s = start(None);
    s.steps(2);
    // ホームでも素材は読める。絵は、作品として開く
    assert!(s.app().enabled(Cmd::LoadPack));
    let rest = s.app().take_packs(all());
    assert_eq!(rest, [png.clone()]);
    s.wait("読み込み", |a| a.library.entries.len() == 2);
    assert!(s.app().home && s.app().toast.as_ref().unwrap().text.contains("作品を開くと使えます"));
    s.open("絵", page(vec![]));
    s.press("色 青");
    // 見本帳の上なら、柄のページでは絵も素材になる。外や、色のページでは、作品に置く
    let (inside, outside) = (s.app().book_area.center(), pos2(300.0, 500.0));
    for (page, at, book) in [(Page::Tile, inside, true), (Page::Brush, inside, true), (Page::Tile, outside, false), (Page::Color, inside, false)] {
        s.app().book = None;
        s.app().toggle_book(Some(page));
        s.steps(2);
        s.app().over = Some(at);
        assert_eq!((s.app().is_for_book(&png), s.app().is_for_book(&palette)), (book, true), "{page:?} {at}");
    }
    // ホームに戻った後は、見えていない見本帳には入れない
    s.app().toggle_book(Some(Page::Tile));
    s.app().over = Some(inside);
    s.app().home = true;
    assert!(!s.app().is_for_book(&png));
}

/// 色を選ぶ前は、置く場所で見える色になる。選んだ後は変えない。
#[test]
fn the_first_color_can_be_seen() {
    let mut s = start(None);
    let look = |s: &mut Window| s.tab().one().unwrap().fill_ref().copied();
    let (white, dark) = (Color::WHITE, Color::hex(0x1b2057));
    s.open("a", page(vec![shape(2, 400.0, 0.0, 400.0, 600.0, 0x203060)]));
    assert_eq!(s.app().color, dark);
    for (x, want) in [(100.0, dark), (500.0, white), (300.0, dark)] {
        s.app().tool = Tool::Shape;
        s.drag([x, 200.0], [x + 60.0, 260.0]);
        assert_eq!(look(&mut s), Some(Fill::Solid(want)));
        s.tab().select(vec![]);
    }
    s.app().tool = Tool::Text;
    s.click(600.0, 400.0);
    s.ime(&[], "始");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(look(&mut s), Some(Fill::Solid(white)));
    // 線は、暗い所から始めても、画面の白で見える色
    s.tab().select(vec![]);
    s.app().tool = Tool::Brush;
    s.drag([500.0, 500.0], [100.0, 500.0]);
    assert_eq!(s.app().color, dark);
    // 自分で白を選んだら、白い所でも白のまま
    s.tab().select(vec![]);
    s.app().apply_color(white);
    s.app().tool = Tool::Shape;
    s.drag([100.0, 100.0], [160.0, 160.0]);
    assert_eq!(look(&mut s), Some(Fill::Solid(white)));
}

/// 前に選んだ物の縁取りを、次に選んだ物へ持ち越さない。
#[test]
fn picking_another_thing_goes_back_to_its_fill() {
    let mut s = start(None);
    let edge = Stroke { color: Color::BLACK, width: 4.0, corner: Corner::Round };
    let mut d = two();
    d.screens[0].layers.iter_mut().for_each(|l| l.effects.strokes.push(edge));
    s.open("a", d);
    s.click(150.0, 150.0);
    s.tab().target = Target::Stroke(0);
    s.steps(2);
    s.app().apply_color(Color::hex(0xff0000));
    assert_eq!((fill(&mut s, 2), s.doc().layer(2).unwrap().effects.strokes[0].color), (Fill::Solid(Color::hex(0x3a6fd8)), Color::hex(0xff0000)));
    s.tab().select(vec![3]);
    s.app().apply_color(Color::hex(0x00ff00));
    assert_eq!((fill(&mut s, 3), s.doc().layer(3).unwrap().effects.strokes[0].color), (Fill::Solid(Color::hex(0x00ff00)), Color::BLACK));
}

/// 見本の図形は、見本の名前で置く。
#[test]
fn a_stamped_shape_keeps_its_name() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.press("見本帳");
    s.press("図形の見本");
    s.press("図形 ハート");
    s.drag([100.0, 100.0], [200.0, 200.0]);
    let l = s.tab().one().unwrap().clone();
    assert_eq!((s.doc().layer_name(&l), l.children().len()), ("ハート".into(), 0));
}

/// 残せない時は伝えて、後でもう一度試す。
#[test]
fn a_library_that_cannot_be_kept_is_told_and_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(Some(dir.path()));
    // フォルダを作れないよう、同じ名前のファイルを置く
    let block = dir.path().join("library");
    std::fs::write(&block, "").unwrap();
    s.app().library.add(MINE, "赤", gd_app::library::Item::Color(Color::hex(0xff0000)));
    s.wait("知らせ", |a| a.toast.as_ref().is_some_and(|t| t.text.contains("残せませんでした")));
    std::fs::remove_file(&block).unwrap();
    let wait = s.app().retry.unwrap() - s.app().time;
    assert!((20.0..=30.0).contains(&wait));
    s.app().retry = Some(0.0);
    s.steps(2);
    s.app().jobs.flush();
    assert_eq!(Library::load(dir.path(), &Default::default()).0.entries.len(), 1);
}

/// 一覧を読めない時は、残っている絵を消さず、番号も重ねない。
#[test]
fn a_lost_list_does_not_take_the_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("library");
    std::fs::create_dir_all(&at).unwrap();
    let id = (1u64 << 32) + 7;
    gd_io::write_png(&at.join(format!("{id}.png")), 1, 1, &[1, 2, 3, 255]).unwrap();
    std::fs::write(at.join("library.json"), "{").unwrap();
    let (mut l, _) = Library::load(dir.path(), &Default::default());
    assert!(at.join(format!("{id}.png")).exists());
    assert_eq!(l.add_picture("新しい絵", 1, 1, vec![9, 9, 9, 255]), id + 1);
    // 読むことも書くこともできない一覧は、上書きしない
    std::fs::create_dir(at.join("library.json")).unwrap();
    let (mut l, said) = Library::load(dir.path(), &Default::default());
    assert!(said.unwrap().contains("残りません"));
    l.add(MINE, "赤", gd_app::library::Item::Color(Color::BLACK));
    l.save(dir.path()).unwrap();
    assert!(at.join("library.json").is_dir());
}

/// 柄を続けて試しても、大きさが跳ねない。保存した柄は、同じ大きさの物に同じ見た目で付く。
#[test]
fn tiles_keep_their_size() {
    let mut s = start(None);
    let mut d = page(vec![shape(2, 0.0, 0.0, 600.0, 600.0, 0x3a6fd8), text(3, 0.0, 300.0, 40.0, "始"), text(4, 0.0, 400.0, 40.0, "始")]);
    let px = Arc::new([200, 40, 40, 255].repeat(400 * 300));
    d.assets.insert(5, Arc::new(Asset { name: "絵".into(), width: 400, height: 300, cut: None, warp: None, origin: [0, 0], source: None, pixels: px }));
    d.screens[0].layers.push(Layer::new(6, Content::Image { asset: 5, nine: None }));
    s.open("a", d);
    let size = |s: &mut Window| {
        let Some(Fill::Pattern { size, tile, .. }) = s.tab().one().unwrap().fill_ref().copied() else { panic!() };
        size / tile.start()
    };
    let put = |s: &mut Window, name: &str| {
        let e = gd_app::library::stock().iter().find(|e| e.name == name && e.item.page() == Some(Page::Tile)).unwrap().clone();
        s.app().use_entry(&e);
        s.steps(1);
    };
    s.run(Cmd::Book(Page::Tile));
    for (id, want) in [(2, 2.0), (6, 1.0)] {
        s.tab().select(vec![id]);
        for name in ["水玉", "水玉", "星"] {
            put(&mut s, name);
            assert_eq!(size(&mut s), want, "{id} {name}");
        }
        s.tab().edit_sel("", None, |l| l.fill_mut().unwrap().scale(1.5));
        put(&mut s, "市松");
        assert_eq!(size(&mut s), want * 1.5);
    }
    s.tab().select(vec![3]);
    put(&mut s, "水玉");
    s.tab().edit_sel("", None, |l| {
        if let Some(Fill::Pattern { a, size, .. }) = l.fill_mut() {
            (*a, *size) = (Color::hex(0x00ff00), 17.0);
        }
    });
    let own = fill(&mut s, 3);
    s.press("今の柄を保存");
    s.tab().select(vec![4]);
    s.press("柄 柄 1");
    let (Fill::Pattern { a, b, size, .. }, Fill::Pattern { a: a2, b: b2, .. }) = (fill(&mut s, 4), own) else { panic!() };
    assert_eq!((a, b, size.round()), (a2, b2, 17.0));
}

/// 色を変える相手がなくなったら、塗りに戻す。変える色のない物では、そう書く。
#[test]
fn colors_never_go_nowhere() {
    let mut s = start(None);
    let mut d = two();
    let px = Arc::new([200, 40, 40, 255].repeat(100));
    d.assets.insert(5, Arc::new(Asset { name: "絵".into(), width: 10, height: 10, cut: None, warp: None, origin: [0, 0], source: None, pixels: px }));
    d.screens[0].layers.push(Layer::new(6, Content::Image { asset: 5, nine: None }));
    s.open("a", d);
    s.tab().select(vec![2]);
    s.tab().edit_sel("縁", None, |l| l.effects.strokes.push(Stroke { color: Color::BLACK, width: 4.0, corner: Corner::Round }));
    s.tab().target = Target::Stroke(0);
    s.run(Cmd::Undo);
    assert_eq!(s.tab().target, Target::Fill);
    s.app().apply_color(Color::hex(0x123456));
    assert_eq!(fill(&mut s, 2), Fill::Solid(Color::hex(0x123456)));
    s.run(Cmd::Book(Page::Color));
    s.tab().select(vec![6]);
    s.steps(2);
    s.h.get_by_label("押すと、次に描く物の色になります。");
}

/// 壊れた一覧を残してある間は、その一覧が使う絵を片付けない。
#[test]
fn a_broken_list_keeps_its_pictures_for_later() {
    use gd_app::library::Item;
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("library");
    std::fs::create_dir_all(&at).unwrap();
    let png = at.join(format!("{}.png", (1u64 << 32) + 7));
    gd_io::write_png(&png, 1, 1, &[1, 2, 3, 255]).unwrap();
    for n in 1..4 {
        std::fs::write(at.join("library.json"), format!("{{ {n}")).unwrap();
        let (mut l, said) = Library::load(dir.path(), &Default::default());
        assert!(said.is_some());
        l.add(MINE, "赤", Item::Color(Color::BLACK));
        l.save(dir.path()).unwrap();
        // 新しい一覧ができた後に、もう一度始める
        let (l, said) = Library::load(dir.path(), &Default::default());
        assert_eq!((l.entries.len(), said, png.exists()), (1, None, true));
    }
    // 2回目に壊れた物で、前に残した物を上書きしない
    assert_eq!(std::fs::read(at.join("library-読めなかった物.json")).unwrap(), b"{ 1");
    assert_eq!(std::fs::read(at.join("library-読めなかった物（3）.json")).unwrap(), b"{ 3");
}

/// 絵を読めなかった見本は、隠すだけにして、読めるようになったら戻す。
#[test]
fn a_tile_that_cannot_be_read_comes_back() {
    use gd_app::library::Item;
    let dir = tempfile::tempdir().unwrap();
    let (mut l, _) = Library::load(dir.path(), &Default::default());
    let id = l.add_picture("柄", 1, 1, vec![9, 8, 7, 255]);
    let tile = Fill::Pattern { tile: Tile::Image(id), size: 10.0, angle: 0.0, a: Color::BLACK, b: Color::WHITE };
    l.add(MINE, "柄", Item::Fill(tile));
    l.save(dir.path()).unwrap();
    let png = dir.path().join(format!("library/{id}.png"));
    let good = std::fs::read(&png).unwrap();
    std::fs::write(&png, b"").unwrap();
    for n in 0..3 {
        let (mut l, said) = Library::load(dir.path(), &Default::default());
        // 伝えるのは最初だけ
        assert_eq!((l.entries.len(), said.is_some(), png.exists()), (n, n == 0, true));
        l.add(MINE, "赤", Item::Color(Color::BLACK));
        l.remove(&Default::default(), &Default::default());
        l.save(dir.path()).unwrap();
    }
    std::fs::write(&png, good).unwrap();
    let (l, said) = Library::load(dir.path(), &Default::default());
    assert_eq!((l.entries.len(), l.pictures.contains_key(&id), said), (4, true, None));
}

/// .cubeを読み込み、見本帳から掛けて、保存して開き直す。
#[test]
fn color_tables_become_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("あおみ.cube");
    let rows: String = (0..8).map(|i| format!("{} {} {}\n", i & 1, i >> 1 & 1, 1)).collect();
    std::fs::write(&at, format!("TITLE \"Untitled\"\nLUT_3D_SIZE 2\n{rows}")).unwrap();
    let bad = dir.path().join("だめ.cube");
    std::fs::write(&bad, "LUT_3D_SIZE 2\n0 0 0\n").unwrap();
    let keep = dir.path().join("set");
    let mut s = start(Some(&keep));
    s.open("絵", page(vec![shape(5, 0.0, 0.0, 640.0, 400.0, 0x804020)]));
    s.app().read_packs(vec![at, bad]);
    s.wait("読み込み", |a| a.library.entries.len() == 1);
    assert!(matches!(&s.app().dialog, Some(gd_app::Dialog::Message { text, .. }) if text.contains("だめ.cube") && text.contains("色の数")));
    s.app().dialog = None;
    let e = s.app().library.entries[0].clone();
    assert_eq!((e.name.as_str(), e.item.page()), ("あおみ", Some(Page::Finish)));
    let gd_app::library::Item::Finish(coats) = &e.item else { panic!() };
    s.app().put_finish(&e.name, coats);
    let draw = |d: &Document| gd_render::Renderer::new(test_fonts()).scenes(d).remove(0).flatten()[..4].to_vec();
    assert_eq!(draw(s.doc()), [0x80, 0x40, 255, 255]);
    let file = dir.path().join("a.gda");
    gd_io::Saver::default().save(s.doc(), &file, None).unwrap();
    assert!(gd_io::load(&file).unwrap().document.screens == s.doc().screens);
    s.app().jobs.flush();
    drop(s);
    assert!(start(Some(&keep)).app().library.entries[0].item == e.item);
}
