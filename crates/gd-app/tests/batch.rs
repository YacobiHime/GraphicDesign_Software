//! まとめて加工：1枚にしたことを、ほかの絵にもする。

mod common;

use std::path::{Path, PathBuf};

use common::*;
use egui_kittest::kittest::Queryable;
use gd_app::{Dialog, batch::*, commands::Cmd, state::Tool};
use gd_core::*;

/// 白い紙に、赤い四角を描いた絵。
fn save(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
    let ink = |x: u32, y: u32| x > w / 4 && x < w * 3 / 4 && y > h / 4 && y < h * 3 / 4;
    let px: Vec<u8> = (0..w * h).flat_map(|i| if ink(i % w, i / w) { [220, 30, 50, 255] } else { [255; 4] }).collect();
    let p = dir.join(name);
    gd_io::write_png(&p, w, h, &px).unwrap();
    p
}
fn batch(s: &mut Window) -> &mut Batch {
    match &mut s.app().dialog {
        Some(Dialog::Batch(b)) => b,
        _ => panic!("まとめて加工が開いていない"),
    }
}
fn labels(s: &mut Window) -> Vec<String> {
    let b = batch(s).steps.as_ref().unwrap();
    b.list.iter().map(|x| b.label(x)).collect()
}
fn finish(s: &mut Window) -> Report {
    s.wait("加工", |a| matches!(&a.dialog, Some(Dialog::Batch(b)) if b.done.is_some()));
    batch(s).done.clone().unwrap()
}

#[test]
fn one_finished_picture_teaches_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let first = save(dir.path(), "a.png", 400, 300);
    let (b, c) = (save(dir.path(), "b.png", 800, 600), save(dir.path(), "c.png", 300, 400));
    let keep = std::fs::read(&b).unwrap();
    let mut s = start(None);
    s.app().read_files(vec![first], gd_app::jobs::How::Open);
    s.wait("開く", |a| !a.tabs.is_empty());
    let id = s.doc().screens[0].layers[0].id;
    s.tab().select(vec![id]);
    s.run(Cmd::ClearBack);
    s.run(Cmd::AddStroke);
    s.run(Cmd::Undo);
    s.run(Cmd::AddStroke);
    let font = s.doc().screens[0].name.clone();
    assert_eq!(font, "a");
    s.run(Cmd::Batch);
    assert_eq!(batch(&mut s).from, From::Opened);
    assert_eq!(labels(&mut s), ["背景を透明にする", "縁取り"]);
    batch(&mut s).files = vec![b.clone(), c];
    s.steps(3);
    s.press("2枚を加工して書き出す");
    let r = finish(&mut s);
    assert_eq!((r.made, r.failed.len(), r.stopped), (2, 0, false), "{:?}", r.failed);
    let out = gd_io::open_picture(&dir.path().join("加工した絵/b.png")).unwrap();
    assert_eq!((out.width, out.height), (800, 600));
    let at = |x: usize, y: usize| &out.pixels[(y * 800 + x) * 4..][..4];
    assert_eq!((at(5, 5)[3], at(400, 300)), (0, &[220, 30, 50, 255][..]));
    // 縁取りが、四角のすぐ外に出ている
    assert_eq!(at(197, 300)[3], 255);
    // 元の絵は変わらない
    assert_eq!(std::fs::read(&b).unwrap(), keep);
    // もう一度なら、上書きすると知らせる
    assert!(s.h.query_by_label("前に書き出したファイルを上書きします").is_some());
}

#[test]
fn recording_keeping_and_using_it_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(Some(dir.path()));
    s.open("a", page(vec![shape(1, 40.0, 40.0, 100.0, 60.0, 0x3366ff), shape(2, 240.0, 40.0, 100.0, 60.0, 0x33aa55)]));
    s.tab().select(vec![1]);
    s.run(Cmd::Shadow);
    s.run(Cmd::Record);
    s.run(Cmd::Glow);
    s.steps(2);
    assert!(s.h.query_by_label("記録中（手順1）").is_some());
    s.press("できた手順を使う…");
    // 記録する前の影は入らない
    assert_eq!(labels(&mut s), ["光彩"]);
    s.press("この手順を残す");
    assert!(matches!(batch(&mut s).from, From::Kept(_)));
    s.app().jobs.flush();
    s.app().dialog = None;
    s.steps(2);
    s.press("記録をやめる");
    assert!(s.app().record.is_none());

    // 次に始めた時も使える
    let mut s = start(Some(dir.path()));
    s.open("b", page(vec![shape(7, 40.0, 40.0, 100.0, 60.0, 0x3366ff)]));
    s.tab().select(vec![7]);
    s.run(Cmd::Batch);
    s.press("残した手順");
    assert_eq!(labels(&mut s), ["光彩"]);
    s.press("今の作品に使う");
    assert!(s.app().dialog.is_none() && s.doc().layer(7).unwrap().effects.glow.is_some());
    s.run(Cmd::Undo);
    assert!(s.doc().layer(7).unwrap().effects.glow.is_none());
    // 2度押して消す
    s.run(Cmd::Batch);
    s.press("残した手順");
    s.press("消す");
    s.press("本当に消す");
    assert!(s.app().shelf.list.is_empty());
    s.app().jobs.flush();
    assert_eq!(std::fs::read_dir(dir.path().join("steps")).unwrap().count(), 0);
}

#[test]
fn ready_made_steps_work_without_a_work_and_broken_files_do_not_stop_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = save(dir.path(), "a.png", 500, 300);
    let bad = dir.path().join("こわれた.png");
    std::fs::write(&bad, b"not a picture").unwrap();
    let mut s = start(None);
    s.run(Cmd::Batch);
    for i in 0..7 {
        s.app().dialog = None;
        s.app().open_batch(From::Stock(i));
        let out = dir.path().join(format!("out{i}"));
        let b = batch(&mut s);
        (b.files, b.dir) = (vec![a.clone(), bad.clone()], Some(out.clone()));
        if i == 3 {
            // 検査用の書体にある字
            *b.steps.as_mut().unwrap().words_mut(0).unwrap() = "月夜".into();
        }
        s.app().set.batch.work = i == 3;
        s.steps(3);
        s.press("2枚を加工して書き出す");
        let r = finish(&mut s);
        assert_eq!((r.made, r.failed.len()), (1, 1), "{i}: {:?}", r.failed);
        assert_eq!(r.failed[0].0, "こわれた.png");
        let p = gd_io::open_picture(&out.join("a.png")).unwrap();
        let px = |x: u32, y: u32| -> [u8; 4] { p.pixels[((y * p.width + x) * 4) as usize..][..4].try_into().unwrap() };
        match i {
            0 | 1 => assert_eq!(px(2, 2)[3], 0),
            2 => assert!(p.width > 500 && px(1, 1)[3] == 0),
            3 => {
                assert_eq!((p.width, px(250, 150)), (500, [220, 30, 50, 255]));
                // 作品として残した物は、文字を打ち直せる
                let d = gd_io::load(&out.join("a.gda")).unwrap().document;
                assert!(matches!(&d.screens[0].layers[1].content, Content::Text(t) if t.text == "月夜"));
                assert!((400..500).any(|x| (250..300).any(|y| px(x, y) != [255; 4])), "右下に名前がある");
            }
            5 => assert!(px(250, 150)[0] == px(250, 150)[1]),
            6 => assert_eq!((p.width, p.height, px(540, 10), px(540, 540)), (1080, 1080, [255; 4], [220, 30, 50, 255])),
            _ => {}
        }
    }
}

#[test]
fn files_never_land_on_the_originals_or_on_each_other() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("x")).unwrap();
    let a = save(dir.path(), "A.png", 40, 40);
    let b = save(&dir.path().join("x"), "a.png", 40, 40);
    let mut s = start(None);
    s.app().open_batch(From::Stock(5));
    let set = BatchSet { work: true, ..Default::default() };
    let t = batch(&mut s);
    (t.files, t.dir) = (vec![a.clone(), b, dir.path().join("a_3.gda")], Some(dir.path().to_owned()));
    let out = t.outputs(&set);
    let low: Vec<String> = out.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_lowercase()).collect();
    assert_eq!(low[0], "a_2.png");
    assert!(out.iter().all(|p| !t.files.contains(p) && !t.files.contains(&p.with_extension("gda"))));
    assert_eq!(low.iter().collect::<std::collections::BTreeSet<_>>().len(), 3, "{low:?}");
}

#[test]
fn the_sample_shows_up_and_words_can_be_changed() {
    let dir = tempfile::tempdir().unwrap();
    let a = save(dir.path(), "a.png", 500, 300);
    let mut s = start(None);
    s.open("a", page(vec![shape(1, 40.0, 40.0, 100.0, 60.0, 0x3366ff)]));
    s.app().tool = Tool::Select;
    s.app().open_batch(From::Stock(3));
    s.steps(2);
    s.app().read_files(vec![], gd_app::jobs::How::Open);
    let mut list = vec![a, dir.path().join("x.txt")];
    s.app().drop_to_batch(&mut list);
    assert!(list.is_empty() && batch(&mut s).files.len() == 1);
    *batch(&mut s).steps.as_mut().unwrap().words_mut(0).unwrap() = "月夜".into();
    assert_eq!(labels(&mut s), ["文字「月夜」を右下に足す"]);
    s.wait("見本", |a| matches!(&a.dialog, Some(Dialog::Batch(b)) if b.has_sample()));
}
