//! 完成品に仕上げる：雰囲気、素材の棚、点検、別の大きさ、スタンプ、表紙。

mod common;

use std::path::{Path, PathBuf};

use common::*;
use egui_kittest::kittest::Queryable;
use gd_app::{
    commands::Cmd,
    jobs::How,
    library::Page,
    state::Tool,
    templates::{Cover, TEMPLATES, change_spine},
};
use gd_core::{
    work::{Kind, Work},
    *,
};
use gd_io::workspace;
use gd_render::FlawKind;

/// 頭と体だけの、背景が透明な人物。
fn person(w: u32, h: u32) -> Vec<u8> {
    let (fw, fh) = (w as f64, h as f64);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % w) as f64 / fw - 0.5, (i as u32 / w) as f64 / fh);
        let head = (x * fw / fh).hypot(y - 0.25) < 0.14;
        if head || (x.abs() < 0.22 && y > 0.36) {
            p.copy_from_slice(if head { &[60, 90, 200, 255] } else { &[220, 60, 90, 255] });
        }
    }
    px
}
fn file(dir: &Path, name: &str, clear: bool) -> PathBuf {
    let p = dir.join(name);
    let px = if clear { person(300, 400) } else { [200, 120, 60, 255].repeat(300 * 400) };
    gd_io::write_png(&p, 300, 400, &px).unwrap();
    p
}
fn template(name: &str) -> Document {
    TEMPLATES.iter().find(|t| t.name == name).unwrap().build(test_fonts().default_family())
}
fn place(s: &mut Window, files: Vec<PathBuf>, how: How) {
    let n = s.doc().assets.len() + files.len();
    s.app().read_files(files, how);
    s.wait("読み込み", |a| a.tabs[a.cur].doc.assets.len() == n && a.jobs.busy == 0);
}
fn moods_of(d: &Document) -> Vec<(Id, Mood, Option<Id>)> {
    let mut v = vec![];
    d.screens.iter().for_each(|s| {
        s.layers.iter().for_each(|l| {
            l.visit(&mut |l| {
                if let Some(Craft { make: Make::Mood(m), .. }) = l.craft() {
                    v.push((l.id, m.clone(), d.place(l.id).unwrap().parent));
                }
            })
        })
    });
    v
}
fn book(s: &mut Window, p: Page) {
    s.app().toggle_book(Some(p));
    s.steps(4);
}

/// 雰囲気を探して押す。
fn mood(s: &mut Window, name: &str) {
    s.app().book.as_mut().unwrap().query = name.into();
    s.steps(3);
    let label = format!("雰囲気 {name}");
    s.h.get_all_by_label(&label).next().unwrap().click();
    s.steps(3);
}

#[test]
fn a_mood_goes_around_the_person() {
    let t = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.open("a", page(vec![shape(1, 0.0, 0.0, 800.0, 600.0, 0xffffff), text(2, 40.0, 40.0, 40.0, "題名")]));
    s.tab().select(vec![1]);
    place(&mut s, vec![file(t.path(), "人物.png", true)], How::Place);
    let who = s.tab().sel[0];
    book(&mut s, Page::Mood);
    mood(&mut s, "桜ふぶき");
    let m = moods_of(s.doc());
    assert_eq!(m.len(), 2);
    assert!(!m[0].1.front && m[1].1.front);
    let order: Vec<Id> = s.doc().screens[0].layers.iter().map(|l| l.id).collect();
    assert_eq!(order, [1, m[0].0, who, m[1].0, 2]);
    // 顔の場所が分かっていて、手前の飾りは重ならない
    let f = m[1].1.space.face.expect("顔が見つかる");
    assert!((f[0] - 0.5).abs() < 0.03 && (0.15..0.4).contains(&f[1]), "{f:?}");
    // 絵から拾った色
    let c = s.doc().layer(m[1].0).unwrap().craft().unwrap().colors.clone();
    assert!(c.contains(&Color::rgb(220, 60, 90)) && c.contains(&Color::rgb(60, 90, 200)), "{c:?}");

    // 続けて押すと入れ替わり、戻せる
    mood(&mut s, "光の玉");
    let n = moods_of(s.doc());
    assert!(n.len() == 2 && n.iter().all(|x| x.1.name == "光の玉"));
    s.run(Cmd::Undo);
    assert_eq!(moods_of(s.doc()), m);
    s.tab().select(vec![m[1].0]);
    s.steps(3);
    s.press("並べ直す");
    assert_ne!(s.doc().layer(m[1].0).unwrap().children().len(), 0);

    // 囲んだ所を避ける
    s.press("囲んだ所を避ける");
    assert_eq!(s.app().tool, Tool::Region);
    s.drag([500.0, 60.0], [700.0, 260.0]);
    s.press("囲んだ所を避ける");
    for (_, m, _) in moods_of(s.doc()) {
        let f = m.space.face.unwrap();
        assert!((f[0] - 0.75).abs() < 0.01 && (f[3] - 100.0 / 600.0).abs() < 0.01, "{f:?}");
    }
    // 見本帳に残して、また使える
    s.press("今の雰囲気を保存");
    mood(&mut s, "雰囲気 1");
    assert_eq!(moods_of(s.doc()).len(), 2);
}

#[test]
fn a_mood_is_laid_inside_the_frame() {
    let t = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.open("a", template("同人誌の表紙"));
    let screen = s.doc().screens[0].id;
    let slot = s.doc().slots(screen)[0];
    s.tab().select(vec![slot]);
    let how = s.app().how_to_place(false);
    place(&mut s, vec![file(t.path(), "人物.png", true)], how);
    s.tab().select(vec![]);
    book(&mut s, Page::Mood);
    mood(&mut s, "桜ふぶき");
    let m = moods_of(s.doc());
    assert_eq!(m.iter().map(|x| (x.1.front, x.2)).collect::<Vec<_>>(), [(false, Some(slot)), (true, None)]);
    let l = s.doc().layer(slot).unwrap();
    assert!(l.slot_picture().is_some_and(|p| p.asset().is_some()));
    assert!(l.children()[1].craft().is_some() && l.children()[1].clip);
    // 後ろの飾りが、人物の横に見える
    s.tab().refresh();
    let with = s.tab().scenes[0].1.flatten();
    s.run(Cmd::Undo);
    s.tab().refresh();
    assert_ne!(with, s.tab().scenes[0].1.flatten());
    s.run(Cmd::Redo);

    // 背景のある絵に入れ替えると、手前だけになる
    s.tab().select(vec![slot]);
    let how = s.app().how_to_place(true);
    place(&mut s, vec![file(t.path(), "背景つき.png", false)], how);
    for (i, _, _) in moods_of(s.doc()) {
        s.tab().doc.remove(i);
    }
    s.tab().select(vec![]);
    s.steps(3);
    mood(&mut s, "桜ふぶき");
    assert_eq!(moods_of(s.doc()).iter().map(|x| x.1.front).collect::<Vec<_>>(), [true]);
}

#[test]
fn works_outputs_line_up_on_the_shelf() {
    let t = tempfile::tempdir().unwrap();
    let mut logo = Work::new(Kind::Logo, "題字");
    let dir = workspace::create(t.path(), "題字", &mut logo).unwrap();
    file(&dir.join(workspace::OUTPUTS), "ロゴ.png", true);
    std::fs::write(dir.join(workspace::OUTPUTS).join("メモ.txt"), "x").unwrap();
    let mut empty = Work::new(Kind::Logo, "空");
    workspace::create(t.path(), "空", &mut empty).unwrap();
    let list = gd_app::racks::racks(None, &[], t.path());
    assert_eq!((list.len(), list[0].name.as_str(), list[0].files.len()), (1, "題字", 1));

    let mut s = start(None);
    s.app().set.work_dir = Some(t.path().into());
    s.open("a", page(vec![]));
    book(&mut s, Page::Shelf);
    s.press("素材 ロゴ");
    s.wait("配置", |a| a.tabs[a.cur].doc.screens[0].layers.len() == 1);
    // 引いて持っていくと、離した所に置く
    s.wait("見本", |a| a.jobs.busy == 0);
    let from = s.h.get_by_label("素材 ロゴ").rect().center();
    let to = s.at(200.0, 300.0);
    s.tab().select(vec![]);
    s.drag_at(from, to);
    s.wait("配置", |a| a.tabs[a.cur].doc.screens[0].layers.len() == 2);
    let id = s.tab().sel[0];
    let c = s.tab().bounds(id).unwrap().center();
    assert!((c.x - 200.0).abs() < 12.0 && (c.y - 300.0).abs() < 40.0, "{c:?}");
    // 探す
    s.app().book.as_mut().unwrap().query = "ない名前".into();
    s.steps(3);
    assert!(s.h.query_by_label("素材 ロゴ").is_none());
}

/// 何も選んでいなければ、空の枠から先に埋まる。文字の上には重ならない。
#[test]
fn a_picture_goes_to_the_open_frame_first() {
    let t = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.open("a", Cover { full: true, ..Default::default() }.build(test_fonts().default_family()));
    for n in 1..=3 {
        s.tab().select(vec![]);
        let how = s.app().how_to_place(false);
        place(&mut s, vec![file(t.path(), &format!("{n}.png"), true)], how);
        let full: Vec<String> = s.doc().screens[0].layers.iter().filter(|l| l.slot_picture().is_some()).map(|l| l.name.clone()).collect();
        assert_eq!(full, ["表紙の絵", "裏表紙の絵", "小さな絵"][..n]);
    }
}

#[test]
fn flaws_are_found_and_cured() {
    let mut s = start(None);
    s.open("a", template("年賀状"));
    let kinds = |s: &mut Window| -> Vec<FlawKind> { s.app().find_flaws().into_iter().flat_map(|l| l.1).map(|f| f.kind).collect() };
    let k = kinds(&mut s);
    assert!(k.contains(&FlawKind::Empty) && k.contains(&FlawKind::Sample), "{k:?}");
    assert!(!k.contains(&FlawKind::Out) && !k.contains(&FlawKind::Near) && !k.contains(&FlawKind::Short) && !k.contains(&FlawKind::Small), "{k:?}");

    let mut d = page(vec![text(1, 300.0, 200.0, 60.0, "まんなか"), text(2, -30.0, 400.0, 60.0, "はみだし")]);
    d.screens[0].print = Some(Print { dpi: 254.0, bleed: 1.0, spine: 0.0 });
    d.screens[0].background = None;
    s.open("b", d);
    s.run(Cmd::Check);
    s.steps(3);
    s.h.get_by_label_contains("気になる所 「はみだし」").click();
    s.steps(3);
    assert_eq!(s.tab().sel, [2]);
    s.press("内側へ動かす");
    let b = s.tab().bounds(2).unwrap();
    assert!(b.x0 >= 40.0 && b.y0 > 300.0, "{b:?}");
    s.press("白にする");
    assert_eq!(s.doc().screens[0].background, Some(Color::WHITE));
    assert_eq!(kinds(&mut s), []);
    s.press("点検を閉じる");
    assert!(s.app().check.is_none());
}

#[test]
fn templates_pass_the_check() {
    let mut s = start(None);
    for t in TEMPLATES.iter().filter(|t| ["年賀状", "お品書き", "スタンプ（8個）", "同人誌の表紙", "同人誌の表紙（裏表紙つき）"].contains(&t.name))
    {
        s.open(t.name, t.build(test_fonts().default_family()));
        for f in s.app().find_flaws().into_iter().flat_map(|l| l.1) {
            assert!(matches!(f.kind, FlawKind::Empty | FlawKind::Sample), "{} {f:?}", t.name);
        }
    }
}

#[test]
fn other_sizes_are_laid_out() {
    let mut s = start(None);
    s.open("a", template("お知らせ（正方形）"));
    let was = s.doc().screens[0].clone();
    s.run(Cmd::Refit);
    s.press("縦長の投稿");
    s.press("横長");
    s.press("Xのヘッダー");
    s.press("3つの画面を作る");
    assert_eq!(s.doc().screens.iter().map(|s| (s.width, s.height)).collect::<Vec<_>>(), [(1080, 1080), (1080, 1350), (1920, 1080), (1500, 500)]);
    assert_eq!(s.doc().screens[0], was);
    for (_, list) in s.app().find_flaws() {
        for f in list {
            assert!(!matches!(f.kind, FlawKind::Out), "{f:?}");
        }
    }
    // 背景は、どの大きさでも端まで届く
    s.tab().refresh();
    for (_, c) in &s.tab().scenes {
        let (w, h) = (c.width as i32, c.height as i32);
        assert_ne!(c.pixel(3, h - 3), [255; 4]);
        assert_eq!(c.pixel(w - 1, 0)[3], 255);
    }
    s.run(Cmd::Undo);
    assert_eq!(s.doc().screens.len(), 1);
}

#[test]
fn stamps_take_a_picture_each() {
    let t = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.open("わたしのスタンプ", template("スタンプ（8個）"));
    let files = ["a.png", "b.png", "c.png"].map(|n| file(t.path(), n, true)).to_vec();
    place(&mut s, files, How::Place);
    let has = |s: &Screen| matches!(s.layers.first().map(|l| &l.content), Some(Content::Image { .. }));
    assert_eq!(s.doc().screens.iter().map(has).collect::<Vec<_>>()[..5], [true, true, true, false, false]);
    for (_, list) in s.app().find_flaws() {
        assert!(list.iter().all(|f| f.kind != FlawKind::Stamp), "{list:?}");
    }
    let names: Vec<String> = s.app().outputs(&[]).iter().map(|o| o.1.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!((names[0].as_str(), names[8].as_str(), names[9].as_str()), ("01.png", "main.png", "tab.png"));
}

#[test]
fn a_cover_opens_to_the_right_side() {
    let font = test_fonts().default_family().to_owned();
    let x_of = |d: &Document, name: &str| d.screens[0].layers.iter().find(|l| l.name == name).map(|l| l.children()[0].xf.x).unwrap();
    for (a5, w) in [(false, 182.0), (true, 148.0)] {
        for right in [true, false] {
            let mut d = Cover { a5, full: true, spine: 8.0, right }.build(&font);
            let p = d.screens[0].print.unwrap();
            assert!((p.mm(d.screens[0].width as f64) - (w * 2.0 + 8.0 + 6.0)).abs() < 0.1);
            // 右とじは、表紙が左に来る
            assert_eq!(x_of(&d, "表紙の絵") < x_of(&d, "裏表紙の絵"), right);
            let id = d.screens[0].id;
            let (front, rear) = (x_of(&d, "表紙の絵"), x_of(&d, "裏表紙の絵"));
            change_spine(&mut d, id, 12.5);
            let by = p.px(4.5);
            assert!((p.mm(d.screens[0].width as f64) - (w * 2.0 + 12.5 + 6.0)).abs() < 0.1);
            let moved = [x_of(&d, "表紙の絵") - front, x_of(&d, "裏表紙の絵") - rear];
            let want = if right { [0.0, by] } else { [by, 0.0] };
            assert!(moved.iter().zip(want).all(|(a, b)| (a - b).abs() < 1.5), "{moved:?} {want:?}");
            let s = d.screens[0].spine().unwrap();
            let band = d.screens[0].layers.iter().find(|l| l.name == "背").unwrap();
            assert!((band.xf.x - s.x0).abs() < 2.0 && matches!(&band.content, Content::Shape(x) if (x.w - s.width()).abs() < 2.0));
        }
    }
}
