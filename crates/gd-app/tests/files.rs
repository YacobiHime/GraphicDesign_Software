//! 保存・書き出し・sai2とのやり取りの検査。

mod common;

use std::{fs, path::Path};

use ag_psd::psd as raw;
use common::*;
use eframe::egui::Key as Press;
use egui_kittest::kittest::Queryable;
use gd_app::{Ask, Dialog, commands::Cmd, jobs::How};
use gd_core::*;

fn psd(path: &Path, color: [u8; 4], names: &[&str]) {
    let px = |w: u32, h: u32, c: [u8; 4]| raw::PixelData { width: w, height: h, data: c.repeat((w * h) as usize) };
    let children = names
        .iter()
        .map(|n| {
            let mut l = raw::Layer { left: Some(0.0), top: Some(0.0), right: Some(60.0), bottom: Some(40.0), image_data: Some(px(60, 40, color)), ..Default::default() };
            l.additional_info.name = Some((*n).into());
            l
        })
        .collect();
    let p = raw::Psd { width: 60.0, height: 40.0, children: Some(children), image_data: Some(px(60, 40, color)), ..Default::default() };
    fs::write(path, ag_psd::write_psd(&p, &raw::WriteOptions::default())).unwrap();
}

#[test]
fn a_psd_opens_updates_and_splits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("立ち絵.psd");
    psd(&path, [255, 0, 0, 255], &["線画", "肌"]);
    let mut s = start(None);
    s.app().read_files(vec![path.clone()], How::Open);
    s.wait("読み込み", |a| !a.tabs.is_empty());
    // 絵と同じ大きさの作品ができ、絵がぴったり入る
    let d = s.doc();
    assert_eq!((d.screens[0].width, d.screens[0].height), (60, 40));
    let l = d.screens[0].layers[0].clone();
    assert_eq!((l.xf.x, l.xf.y, l.xf.sx), (0.0, 0.0, 1.0));
    assert_eq!(s.app().toast.as_ref().unwrap().split, Some(l.id));

    // sai2で描き直して上書き保存すると、置いた絵も変わる
    s.steps(3);
    psd(&path, [0, 0, 255, 255], &["線画", "肌"]);
    let blue = |a: &mut gd_app::App| a.tabs[0].doc.assets.values().any(|x| x.pixels[..4] == [0, 0, 255, 255]);
    s.wait("上書きの反映", blue);
    assert!(s.app().toast.as_ref().unwrap().text.contains("立ち絵.psd"));

    s.tab().select(vec![l.id]);
    s.run(Cmd::Split);
    s.wait("レイヤーを分ける", |a| a.tabs[0].doc.screens[0].layers[0].is_folder());
    assert_eq!(s.doc().screens[0].layers[0].children().len(), 2);
    // 間に文字を挟んでも、描き直した後に残る
    s.tab().edit("文字", None, |d| {
        let f = d.screens[0].layers[0].id;
        d.insert(Place { screen: d.screens[0].id, parent: Some(f), index: 1 }, text(900, 0.0, 0.0, 20.0, "はじめる"));
    });
    psd(&path, [0, 255, 0, 255], &["線画", "影", "肌"]);
    s.wait("分けたレイヤーの更新", |a| a.tabs[0].doc.screens[0].layers[0].children().len() == 4);
    assert_eq!(s.texts(), ["はじめる"]);
}

#[test]
fn updates_wait_until_the_drag_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.psd");
    psd(&path, [255, 0, 0, 255], &["a"]);
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.app().read_files(vec![path.clone()], How::Place);
    s.wait("配置", |a| a.tabs[0].doc.screens[0].layers.len() == 1);
    let id = s.tab().sel[0];
    let l = s.doc().layer(id).unwrap().clone();
    assert_eq!((l.xf.x, l.xf.y), (370.0, 280.0));
    let (a, b) = (s.at(400.0, 300.0), s.at(300.0, 200.0));
    s.h.event(eframe::egui::Event::PointerMoved(a));
    s.steps(1);
    s.button(a, eframe::egui::PointerButton::Primary, true);
    s.h.event(eframe::egui::Event::PointerMoved(b));
    s.steps(2);
    psd(&path, [0, 0, 255, 255], &["a"]);
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(15));
        s.steps(1);
    }
    let red = |s: &mut Window| s.doc().assets.values().any(|x| x.pixels[..4] == [255, 0, 0, 255]);
    assert!(red(&mut s));
    s.button(b, eframe::egui::PointerButton::Primary, false);
    s.wait("差し替え", |a| a.tabs[0].doc.assets.values().any(|x| x.pixels[..4] == [0, 0, 255, 255]));
    assert!(s.doc().layer(id).unwrap().xf.x < 300.0, "動かした分も残る");
}

#[test]
fn saving_opening_and_closing() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.open("ロゴ", page(vec![text(2, 100.0, 100.0, 80.0, "はじめる")]));
    s.tab().select(vec![2]);
    s.run(Cmd::Style(2));
    assert!(s.tab().is_modified());
    // 保存先がまだないので、聞かれる
    s.run(Cmd::Save);
    let uid = s.tab().uid;
    assert_eq!(s.app().ask.take(), Some(Ask::SaveAs { uid }));
    // 保存しないで閉じようとすると、確かめる
    s.app().close_tab(0);
    s.steps(2);
    assert!(matches!(s.app().dialog, Some(Dialog::CloseTab(_))));
    s.press("やめる");
    assert_eq!(s.app().tabs.len(), 1);

    // 保存する前に選んだ素材の書き出し先は、開き直しても残る
    let game = dir.path().join("game");
    s.app().set_game_dir(game.clone());
    let path = dir.path().join("ロゴ完成");
    s.app().save(0, Some(path.clone()));
    s.wait("保存", |a| a.jobs.saving == 0);
    let file = dir.path().join("ロゴ完成.gda");
    assert!(file.exists() && !s.tab().is_modified());
    assert_eq!(s.tab().name, "ロゴ完成");
    let doc = s.doc().clone();
    s.app().close_tab(0);
    s.steps(2);
    assert!(s.app().tabs.is_empty() && s.app().home);
    s.app().read_files(vec![file.clone()], How::Open);
    s.wait("読み込み", |a| !a.tabs.is_empty());
    assert_eq!(*s.doc(), doc);
    assert_eq!(s.app().game_dir(), game);
    assert_eq!(s.app().set.recent, [file]);
}

#[test]
fn a_failed_save_is_reported_and_stays_unsaved() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    s.tab().edit("x", None, |d| d.screens[0].layers.push(shape(2, 0.0, 0.0, 9.0, 9.0, 0)));
    s.app().save(0, Some("/ないフォルダ/a.gda".into()));
    s.wait("保存", |a| a.jobs.saving == 0);
    assert!(s.tab().is_modified());
    assert!(matches!(s.app().dialog, Some(Dialog::Message { .. })));
}

#[test]
fn export_writes_pictures_and_never_over_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("絵.png");
    gd_io::write_png(&src, 200, 100, &[10, 20, 30, 255].repeat(20000)).unwrap();
    let before = fs::read(&src).unwrap();
    let mut s = start(None);
    s.app().read_files(vec![src.clone()], How::Open);
    s.wait("読み込み", |a| !a.tabs.is_empty());
    s.run(Cmd::Export);
    s.press("1枚を書き出す");
    let out = dir.path().join("絵_書き出し.png");
    s.wait("書き出し", |_| out.exists());
    assert_eq!(fs::read(&src).unwrap(), before);
    assert_eq!(gd_io::open_picture(&out).unwrap().width, 200);
    s.app().set.export.long_side = Some(100);
    s.app().set.export.format = gd_export::Format::Jpeg;
    s.app().export_now(&[]);
    let out = dir.path().join("絵.jpg");
    s.wait("書き出し", |_| out.exists());
    let p = gd_io::open_picture(&out).unwrap();
    assert_eq!((p.width, p.height), (100, 50));

    // 選んだ物だけ。影などのはみ出しも入り、まわりは透明
    let t = s.tab();
    t.edit("x", None, |d| d.screens[0].layers.push(shape(900, 20.0, 20.0, 30.0, 30.0, 0xff0000)));
    t.select(vec![900]);
    s.run(Cmd::AddStroke);
    let out = dir.path().join("部品.png");
    s.app().export_selected(out.clone());
    s.wait("書き出し", |_| out.exists());
    let p = gd_io::open_picture(&out).unwrap();
    assert!(p.width > 30 && p.width < 60, "{}", p.width);
    assert_eq!(p.pixels[3], 0);
    // 拡張子で形式を選べる
    for n in ["部品.svg", "部品.psd"] {
        let out = dir.path().join(n);
        s.app().export_selected(out.clone());
        s.wait("書き出し", |_| out.exists());
    }
    assert!(fs::read_to_string(dir.path().join("部品.svg")).unwrap().contains("<path"));
    assert_eq!(gd_io::open_psd(&dir.path().join("部品.psd")).unwrap().layers.len(), 1);
}

/// PSDとSVGは大きさを変えず、レイヤーを分けたまま書き出す。元のPSDは上書きしない。
#[test]
fn export_hands_layers_to_other_software() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("絵.png");
    gd_io::write_png(&src, 200, 100, &[10, 20, 30, 255].repeat(20000)).unwrap();
    let mut s = start(None);
    s.app().read_files(vec![src], How::Open);
    s.wait("読み込み", |a| !a.tabs.is_empty());
    s.tab().edit("x", None, |d| d.screens[0].layers.push(shape(900, 20.0, 20.0, 30.0, 30.0, 0xff0000)));
    s.app().set.export.long_side = Some(50);
    s.run(Cmd::Export);
    s.press("PSD");
    assert_eq!(s.app().set.export.format, gd_export::Format::Psd);
    s.press("1枚を書き出す");
    let out = dir.path().join("絵.psd");
    s.wait("書き出し", |_| out.exists());
    let before = fs::read(&out).unwrap();
    let p = gd_io::open_psd(&out).unwrap();
    assert_eq!((p.width, p.height, p.layers.len()), (200, 100, 2));

    // そのPSDを開いて作った作品からは、別の名前になる
    s.app().read_files(vec![out.clone()], How::Open);
    s.wait("読み込み", |a| a.tabs.len() == 2);
    s.app().export_now(&[]);
    let next = dir.path().join("絵_書き出し.psd");
    s.wait("書き出し", |_| next.exists());
    assert_eq!(fs::read(&out).unwrap(), before);

    s.app().set.export.format = gd_export::Format::Svg;
    s.app().export_now(&[]);
    let out = dir.path().join("絵.svg");
    s.wait("書き出し", |_| out.exists());
    assert!(fs::read_to_string(out).unwrap().contains(r#"width="200" height="100""#));
}

#[test]
fn unsaved_work_survives_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut s = start(Some(dir.path()));
        s.open("大事な絵", page(vec![text(2, 100.0, 100.0, 80.0, "はじめる")]));
        s.tab().edit("x", None, |d| d.layer_mut(2).unwrap().opacity = 0.5);
        s.app().back_up_now();
        s.wait("控え", |a| a.jobs.saving == 0);
        // 終了の処理をしないまま消える
    }
    let mut s = start(Some(dir.path()));
    assert_eq!(s.app().lost.iter().map(|l| l.name.clone()).collect::<Vec<_>>(), ["大事な絵"]);
    s.press("開く");
    s.wait("復元", |a| !a.tabs.is_empty());
    assert_eq!(s.doc().layer(2).unwrap().opacity, 0.5);
    assert!(s.tab().is_modified() && s.tab().path.is_none());
    // 保存すれば、控えは消える
    s.app().save(0, Some(dir.path().join("a.gda")));
    s.wait("保存", |a| a.jobs.saving == 0);
    assert!(s.app().lost.is_empty());
    drop(s);
    let mut s = start(Some(dir.path()));
    assert!(s.app().lost.is_empty());
}

#[test]
fn leaving_without_an_answer_keeps_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(Some(dir.path()));
    s.open("途中の絵", page(vec![text(2, 100.0, 100.0, 80.0, "はじめる")]));
    s.tab().edit("x", None, |d| d.layer_mut(2).unwrap().opacity = 0.5);
    eframe::App::on_exit(s.app());
    drop(s);
    let mut s = start(Some(dir.path()));
    assert_eq!(s.app().lost.len(), 1);
    // 変更のない作品だけなら、控えは残らない
    s.app().forget_lost();
    s.open("見ただけ", page(vec![]));
    eframe::App::on_exit(s.app());
    drop(s);
    assert!(start(Some(dir.path())).app().lost.is_empty());
}

#[test]
fn unsupported_files_are_explained() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("絵.sai2");
    fs::write(&p, b"x").unwrap();
    let mut s = start(None);
    s.app().read_files(vec![p], How::Open);
    s.wait("読み込み", |a| a.dialog.is_some());
    let Some(Dialog::Message { text, .. }) = &s.app().dialog else { panic!() };
    assert!(text.contains("PSD"));
}

#[test]
fn the_window_opens_as_it_was_left() {
    use eframe::egui::ViewportId;
    use gd_app::state::Settings;
    let dir = tempfile::tempdir().unwrap();
    assert!(Settings::load(dir.path()).maximized);
    let mut s = start(Some(dir.path()));
    let mut look = |maximized, minimized| {
        let v = s.h.input_mut().viewports.entry(ViewportId::ROOT).or_default();
        (v.maximized, v.minimized) = (Some(maximized), Some(minimized));
        s.steps(2);
        Settings::load(dir.path()).maximized
    };
    assert!(!look(false, false));
    assert!(look(true, false));
    // しまっている間の知らせでは変えない
    assert!(look(false, true));
}

/// 作品を全部、キーで閉じる。最後の1つを閉じると、ホームに戻る。
#[test]
fn works_close_by_key_until_none_is_left() {
    let mut s = start(None);
    for name in ["a", "b"] {
        s.open(name, page(vec![]));
        let t = s.tab();
        t.history.mark_saved();
    }
    s.steps(2);
    s.key(CTRL, Press::W);
    assert_eq!(s.app().tabs.len(), 1);
    s.key(CTRL, Press::W);
    assert!(s.app().tabs.is_empty() && s.app().home);
    s.key(CTRL, Press::W);
    s.h.get_by_label("何から始めますか");
}
