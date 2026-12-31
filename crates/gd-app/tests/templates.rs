//! 新規作成・ひな形・絵を入れる枠の検査。

mod common;

use std::path::PathBuf;

use common::*;
use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use gd_app::{Ask, commands::Cmd, dialogs::Dialog, jobs::How, start::Recent, templates::TEMPLATES};
use gd_core::*;

fn picture(dir: &std::path::Path, name: &str, w: u32, h: u32, c: [u8; 4]) -> PathBuf {
    let p = dir.join(name);
    gd_io::write_png(&p, w, h, &c.repeat((w * h) as usize)).unwrap();
    p
}
/// 1つ目の画面の座標に、絵のファイルを落とす。
fn drop_at(s: &mut Window, x: f64, y: f64, files: Vec<PathBuf>) {
    let n = files.len();
    let at = s.at(x, y);
    s.app().over = Some(at);
    let how = s.app().how_to_drop();
    let before = s.doc().assets.len();
    s.app().read_files(files, how);
    s.wait("読み込み", |a| a.tabs[a.cur].doc.assets.len() == before + n);
}
/// 画面に見えている色。
fn seen(s: &mut Window, x: usize, y: usize) -> [u8; 4] {
    s.tab().refresh();
    let scene = &s.tab().scenes[0].1;
    let i = (y * scene.width as usize + x) * 4;
    scene.flatten()[i..i + 4].try_into().unwrap()
}

#[test]
fn every_template_is_sound() {
    let font = test_fonts().default_family().to_owned();
    for t in TEMPLATES {
        let d = t.build(&font);
        assert!(gd_app::start::CATS.contains(&t.cat), "{}", t.name);
        let mut ids = vec![];
        for s in &d.screens {
            assert!(!s.layers.is_empty(), "{}", t.name);
            s.layers.iter().for_each(|l| {
                l.visit(&mut |l| {
                    ids.push(l.id);
                    assert!(!l.name.is_empty() || matches!(l.content, Content::Text(_)), "名前がない：{} {l:?}", t.name);
                })
            });
        }
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "番号が重なっている：{}", t.name);
        assert!(ids.iter().all(|&i| i < d.next_id));
        assert_eq!(out_of_step(&d), None, "{}", t.name);
        // 素材のファイル名は重ならない
        let mut files: Vec<_> = d.marked().iter().map(|(_, l)| l.export.clone().unwrap()).collect();
        let n = files.len();
        files.sort();
        files.dedup();
        assert_eq!(files.len(), n, "{}", t.name);
        // 保存して開き直しても、同じ物になる
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.gda");
        gd_io::Saver::default().save(&d, &p, None).unwrap();
        assert_eq!(gd_io::load(&p).unwrap().document, d, "{}", t.name);
    }
}

#[test]
fn a_new_work_from_a_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(Some(dir.path()));
    s.app().open_new("印刷");
    s.press("白紙 A4");
    s.press("この大きさで作る");
    let d = s.doc();
    assert_eq!((d.screens[0].width, d.screens[0].height, d.screens[0].print), (2480, 3508, Some(Print { dpi: 300.0, bleed: 0.0 })));
    assert_eq!(s.tab().name, "A4");
    // 塗り足しは、紙の外側に足す
    s.app().open_new("印刷");
    s.press("白紙 名刺");
    s.press("縦長");
    s.press("この大きさで作る");
    let d = &s.doc().screens[0];
    assert_eq!((d.width, d.height), (841, 1337));
    let t = d.trim().unwrap();
    assert!((t.width() - 55.0 / 25.4 * 350.0).abs() < 1.0);
    // 使った大きさは、新しい物から「最近」に出る。同じ物は1つにまとまる
    s.app().open_new("SNS・Web");
    s.press("白紙 正方形");
    s.press("この大きさで作る");
    s.app().open_new("印刷");
    s.press("白紙 A4");
    s.press("この大きさで作る");
    let names = |s: &mut Window| s.app().set.starts.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&mut s), ["A4", "正方形", "名刺"]);
    s.steps(3);
    drop(s);
    let mut s = start(Some(dir.path()));
    assert_eq!(names(&mut s), ["A4", "正方形", "名刺"]);
    s.run(Cmd::New);
    s.press("白紙 名刺");
    s.press("この大きさで作る");
    assert_eq!((s.doc().screens[0].width, s.doc().screens[0].height), (841, 1337));
    // mmとpxを切り替えても、同じ大きさのまま
    s.app().open_new("漫画・同人");
    s.press("白紙 漫画の原稿 B4");
    s.press("画面に出す物");
    s.press("紙に印刷する物");
    s.press("この大きさで作る");
    let d = &s.doc().screens[0];
    assert!(d.width.abs_diff(6071) < 3 && d.height.abs_diff(8598) < 3, "{} {}", d.width, d.height);
}

#[test]
fn a_new_work_from_a_template() {
    let mut s = start(None);
    s.run(Cmd::New);
    s.press("ひな形 タイトル画面");
    s.press("このひな形で作る");
    assert_eq!(s.tab().name, "タイトル画面");
    assert!(!s.tab().is_modified());
    assert!(s.texts().contains(&"ゲームの題名".to_owned()));
    // もう一度は「最近」から。2回押すだけで作れる
    s.run(Cmd::New);
    let r = s.h.get_by_label("最近 タイトル画面").rect().center();
    s.click_at(r);
    s.click_at(r);
    s.steps(3);
    assert!(s.app().dialog.is_none());
    assert_eq!(s.app().tabs.len(), 2);
}

#[test]
fn own_templates_are_kept_and_reused() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(Some(dir.path()));
    s.open("作品", page(vec![shape(2, 10.0, 10.0, 50.0, 50.0, 0xff0000), text(3, 10.0, 80.0, 30.0, "文字")]));
    s.run(Cmd::SaveTemplate);
    assert!(matches!(&s.app().dialog, Some(Dialog::Template(n)) if n == "作品"));
    s.app().dialog = Some(Dialog::Template("いつもの 1/2".into()));
    s.press("ひな形を保存");
    let file = dir.path().join("templates/いつもの 1_2.gda");
    s.wait("保存", |a| a.jobs.saving == 0 && a.toast.as_ref().is_some_and(|t| t.text.contains("ひな形「いつもの")));
    assert!(file.exists());
    drop(s);

    let mut s = start(Some(dir.path()));
    s.app().open_new("保存した物");
    s.press("ひな形 いつもの 1_2");
    s.press("このひな形で作る");
    s.wait("読み込み", |a| !a.tabs.is_empty());
    assert_eq!((s.tab().name.clone(), s.tab().path.clone(), s.tab().is_modified()), ("いつもの 1_2".into(), None, false));
    assert_eq!(s.doc().screens[0].layers.len(), 2);
    // 最近の作品には入れない。書き換えても、元のひな形は変わらない
    assert!(s.app().set.recent.is_empty());
    s.tab().edit("x", None, |d| d.screens[0].layers.clear());
    assert_eq!(gd_io::load(&file).unwrap().document.screens[0].layers.len(), 2);
    // 消すのは、2回押してから
    s.app().open_new("保存した物");
    s.press("このひな形を消す");
    assert!(file.exists());
    s.press("本当に消す");
    assert!(!file.exists() && s.app().set.starts.is_empty());
}

#[test]
fn pictures_dropped_on_slots_are_cut_to_their_shape() {
    let dir = tempfile::tempdir().unwrap();
    let red = picture(dir.path(), "赤.png", 100, 50, [255, 0, 0, 255]);
    let blue = picture(dir.path(), "青.png", 40, 40, [0, 0, 255, 255]);
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 200.0, 200.0, 0xcccccc), shape(3, 400.0, 100.0, 200.0, 200.0, 0xcccccc)]));
    for id in [2, 3] {
        s.tab().select(vec![id]);
        s.run(Cmd::Slot);
    }
    let slots = s.doc().slots(1);
    assert_eq!(slots.len(), 2);
    drop_at(&mut s, 200.0, 200.0, vec![red.clone()]);
    assert_eq!(seen(&mut s, 110, 110), [255, 0, 0, 255]);
    assert_eq!(seen(&mut s, 95, 200), [255, 255, 255, 255], "はみ出した所は切り抜く");
    assert_eq!(seen(&mut s, 500, 200), [204, 204, 204, 255]);
    // 同じ枠にもう一度で、入れ替わる。1回で元に戻せる
    drop_at(&mut s, 200.0, 200.0, vec![blue.clone()]);
    assert_eq!(seen(&mut s, 200, 200), [0, 0, 255, 255]);
    assert_eq!(s.doc().screens[0].layers.len(), 2);
    s.key(CTRL, Key::Z);
    assert_eq!(seen(&mut s, 200, 200), [255, 0, 0, 255]);
    s.key(CTRL, Key::Z);
    // 2枚まとめて落とすと、次の空いた枠にも入る。余りは普通に置く
    drop_at(&mut s, 200.0, 200.0, vec![red.clone(), blue.clone(), red.clone()]);
    assert_eq!((seen(&mut s, 200, 110), seen(&mut s, 500, 110)), ([255, 0, 0, 255], [0, 0, 255, 255]));
    assert_eq!(s.doc().screens[0].layers.len(), 3);
    // 枠の外に落とした絵は、いつも通り置く
    drop_at(&mut s, 700.0, 500.0, vec![blue.clone()]);
    assert_eq!(s.doc().screens[0].layers.len(), 4);
    assert!(s.app().how_to_place() == How::Place);
}

#[test]
fn a_picture_moves_inside_its_slot() {
    let dir = tempfile::tempdir().unwrap();
    let mut two = [[255, 0, 0, 255], [0, 0, 255, 255]].concat().repeat(1);
    two = (0..40).flat_map(|_| two[..4].repeat(40).into_iter().chain(two[4..8].repeat(40))).collect();
    let file = dir.path().join("二色.png");
    gd_io::write_png(&file, 80, 40, &two).unwrap();
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 200.0, 200.0, 0xcccccc)]));
    s.click(200.0, 200.0);
    s.press("絵の枠にする");
    // 空の枠を2回押すと、絵を選ぶ画面になる
    s.double(200.0, 200.0);
    assert!(matches!(s.app().ask.take(), Some(Ask::Place)));
    let how = s.app().how_to_place();
    assert!(matches!(how, How::Into { .. }));
    s.app().read_files(vec![file], how);
    s.wait("読み込み", |a| !a.tabs[a.cur].doc.assets.is_empty());
    assert_eq!((seen(&mut s, 190, 200), seen(&mut s, 210, 200)), ([255, 0, 0, 255], [0, 0, 255, 255]));
    let slot = s.doc().slots(1)[0];
    let shape = s.doc().layer(slot).unwrap().slot().unwrap().0.xf;
    // 引くと枠ごと動く
    s.drag([150.0, 150.0], [250.0, 150.0]);
    assert_eq!((seen(&mut s, 290, 200), seen(&mut s, 310, 200)), ([255, 0, 0, 255], [0, 0, 255, 255]));
    // 2回押すと、中の絵だけが動く
    s.double(250.0, 150.0);
    assert_eq!(s.tab().inside, Some(slot));
    s.drag([250.0, 150.0], [290.0, 150.0]);
    assert_eq!((seen(&mut s, 330, 200), seen(&mut s, 350, 200)), ([255, 0, 0, 255], [0, 0, 255, 255]));
    let now = s.doc().layer(slot).unwrap().slot().unwrap().0.xf;
    assert_eq!((now.x - shape.x, now.y - shape.y), (100.0, 0.0));
    s.key(Modifiers::NONE, Key::Escape);
    s.key(Modifiers::NONE, Key::Escape);
    s.tab().select(vec![slot]);
    s.press("枠いっぱいに広げる");
    assert_eq!((seen(&mut s, 290, 200), seen(&mut s, 310, 200)), ([255, 0, 0, 255], [0, 0, 255, 255]));
    s.press("絵の全体を枠に収める");
    assert_eq!((seen(&mut s, 300, 110), seen(&mut s, 220, 200)), ([204, 204, 204, 255], [255, 0, 0, 255]));
    s.press("枠をやめる");
    assert!(s.doc().slots(1).is_empty() && s.doc().is_part(slot));
}

#[test]
fn a_full_background_slot_lets_pictures_on_top() {
    let dir = tempfile::tempdir().unwrap();
    let red = picture(dir.path(), "赤.png", 80, 60, [255, 0, 0, 255]);
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 0.0, 0.0, 800.0, 600.0, 0xcccccc)]));
    s.tab().select(vec![2]);
    s.run(Cmd::Slot);
    s.tab().select(vec![]);
    drop_at(&mut s, 400.0, 300.0, vec![red.clone()]);
    assert_eq!(s.doc().screens[0].layers.len(), 1);
    drop_at(&mut s, 400.0, 300.0, vec![red]);
    assert_eq!(s.doc().screens[0].layers.len(), 2);
    // コピーした絵を貼る時は、枠を選んでいる時だけ枠に入る
    s.tab().select(vec![]);
    let px = std::sync::Arc::new([0, 255, 0, 255].repeat(100));
    s.app().place_picture("a", None, 10, 10, px.clone());
    assert_eq!(s.doc().screens[0].layers.len(), 3);
    let slot = s.doc().slots(1)[0];
    s.tab().select(vec![slot]);
    s.app().place_picture("b", None, 10, 10, px);
    assert_eq!(s.doc().screens[0].layers.len(), 3);
    assert_eq!(seen(&mut s, 5, 5), [0, 255, 0, 255]);
}

#[test]
fn print_settings_can_be_changed() {
    let mut s = start(None);
    let mut d = page(vec![]);
    d.screens[0].print = Some(Print { dpi: 254.0, bleed: 0.0 });
    s.open("a", d);
    assert!(s.h.query_by_label_contains("紙では 80 × 60 mm").is_some());
    let _ = Recent { name: String::new(), w: 1, h: 1, clear: false, print: None, from: None };
    s.h.event(Event::PointerGone);
}

/// ひな形を全部描いて、PNGにする。`GD_SHOTS`に置き場所を渡す。
#[test]
#[ignore = "見た目を人が確かめるため"]
fn pictures_of_templates() {
    let Ok(dir) = std::env::var("GD_SHOTS") else { return };
    let fonts = std::sync::Arc::new(gd_text::Fonts::system());
    let mut r = gd_render::Renderer::new(fonts.clone());
    for (i, t) in TEMPLATES.iter().enumerate() {
        let mut d = t.build(fonts.default_family());
        let k = 900.0 / d.screens.iter().map(|s| s.width.max(s.height)).max().unwrap() as f64;
        d.scale(k);
        for (j, s) in r.scenes(&d).iter().enumerate() {
            gd_io::write_png(format!("{dir}/{i:02}-{j}.png").as_ref(), s.width, s.height, &s.flatten()).unwrap();
        }
    }
}
