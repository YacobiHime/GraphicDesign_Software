//! 作業の案内の検査。

mod common;

use std::{fs, path::Path};

use common::*;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use gd_app::{
    Dialog,
    commands::Cmd,
    hub::{Act, Begin, Place},
    jobs::How,
    state::Tool,
};
use gd_core::work::{Kind, Mark};
use gd_io::workspace::{self, CARD, MATERIALS, OUTPUTS, WORKS};

fn window(base: &Path, place: Place) -> Window {
    let mut s = start(None);
    s.app().set.work_dir = Some(base.into());
    s.app().set.coach = place;
    s.steps(2);
    s
}
fn art(at: &Path, c: [u8; 4]) {
    gd_io::write_png(at, 60, 40, &c.repeat(2400)).unwrap();
}
fn step(s: &mut Window) -> usize {
    s.app().job().unwrap().1.step
}
fn settle(s: &mut Window) {
    s.wait("保存", |a| a.jobs.saving == 0 && a.jobs.busy == 0);
}
fn has(s: &Window, label: &str) -> bool {
    s.h.query_all_by_label(label).next().is_some()
}

#[test]
fn a_logo_is_made_step_by_step_and_resumed() {
    for place in [Place::Side, Place::Window] {
        let t = tempfile::tempdir().unwrap();
        let mut s = window(t.path(), place);
        s.press("ロゴを作る");
        if let Some(Dialog::Begin(b)) = &mut s.app().dialog {
            b.words = "はじめる".into();
        }
        s.press("正方形");
        s.press("この設定で始める");
        settle(&mut s);
        let dir = t.path().join("はじめる");
        for n in [WORKS, MATERIALS, OUTPUTS] {
            assert!(dir.join(n).is_dir());
        }
        assert!(dir.join(CARD).is_file() && dir.join(WORKS).join("はじめる.gda").is_file());
        assert_eq!((s.doc().screens[0].width, s.texts()), (1200, vec!["はじめる".to_owned()]));
        // 文字は画面に収まり、中央にある
        let id = s.doc().screens[0].layers[0].id;
        let b = s.tab().bounds(id).unwrap();
        assert!(b.width() > 500.0 && b.x0 > 0.0 && b.x1 < 1200.0 && (b.center().x - 600.0).abs() < 3.0, "{b:?}");
        assert!(!s.tab().is_modified());

        // 要る道具だけが出る。全部にも切り替えられる
        assert!(has(&s, "ペン") && !has(&s, "ブラシ"));
        assert!(!has(&s, "動き") && has(&s, "効果"));
        // 検査では、別の窓は作業の窓の上に重なって描かれ、道具を隠す。押すのは横の欄の時だけにする
        let toggle = |s: &mut Window, name, on| {
            if place == Place::Side {
                s.press(name)
            } else {
                s.app().show_all_tools(on)
            }
            s.steps(2);
        };
        toggle(&mut s, "ほかの道具も出す", true);
        assert!(has(&s, "ブラシ") && has(&s, "動き"));
        toggle(&mut s, "道具を絞る", false);
        // 隠れた道具も、キーで選べて、その間は出る
        s.app().set_tool(Tool::Brush);
        s.steps(2);
        assert!(has(&s, "ブラシ"));

        s.tab().edit("x", None, |d| d.screens[0].layers[0].opacity = 0.5);
        s.press("次へ：形");
        assert_eq!(step(&mut s), 2);
        settle(&mut s);
        assert!(!s.tab().is_modified(), "次へ進む時に保存する");
        s.press("飛ばす");
        s.key(Modifiers::NONE, Key::F3);
        assert_eq!(step(&mut s), 4);
        assert_eq!(s.app().job().unwrap().1.marks[2..4], [Mark::Skipped, Mark::Done]);
        // 書き出し先は、作業のフォルダ
        assert_eq!(s.app().outputs(&[])[0].1, dir.join(OUTPUTS).join("はじめる.png"));
        s.app().heed_all(vec![Act::Go(2)]);
        assert_eq!(step(&mut s), 2);
        settle(&mut s);

        // 閉じて、もう一度起動した時
        let works = s.app().set.works.clone();
        assert_eq!(works, [dir.clone()]);
        drop(s);
        let mut s = window(t.path(), place);
        s.app().set.works = works;
        s.steps(2);
        s.h.get_by_label("続きから はじめる");
        assert!(s.app().set.coach == place);
        s.press("続きから はじめる");
        s.wait("読み込み", |a| !a.tabs.is_empty());
        assert_eq!(step(&mut s), 2);
        assert_eq!(s.doc().screens[0].layers[0].opacity, 0.5);
        // 一覧に戻っても、作品は開いたまま
        s.press("作業の一覧");
        assert!(s.app().home && s.app().tabs.len() == 1);
        assert!(!has(&s, "次へ：色と飾り"), "一覧を見ている間は、案内を出さない");
        s.press("続きから はじめる");
        assert!(!s.app().home && s.app().tabs.len() == 1);
    }
}

#[test]
fn pictures_are_copied_and_redrawn_ones_are_offered() {
    let t = tempfile::tempdir().unwrap();
    let base = t.path().join("作業");
    let (a, b) = (t.path().join("一.png"), t.path().join("二.png"));
    art(&a, [200, 0, 0, 255]);
    art(&b, [0, 200, 0, 255]);
    let mut s = window(&base, Place::Side);
    s.press("画像を処理する");
    assert!(s.h.get_by_label("この設定で始める").accesskit_node().is_disabled());
    if let Some(Dialog::Begin(x)) = &mut s.app().dialog {
        x.files = vec![a.clone(), b.clone()];
    }
    s.press("この設定で始める");
    s.wait("読み込み", |a| a.tabs.len() == 2);
    settle(&mut s);
    let dir = base.join("一");
    assert_eq!((s.app().cur, s.tab().name.clone()), (0, "一".into()));
    assert!(dir.join(WORKS).join("二.gda").is_file());
    let copy = dir.join(MATERIALS).join("一.png");
    assert_eq!(gd_io::sources(s.doc()), [copy.clone()]);
    assert_eq!(s.app().job().unwrap().1.materials.len(), 2);

    // 元の絵を描き直すと、聞いてから取り込む
    std::thread::sleep(std::time::Duration::from_millis(1100));
    art(&a, [0, 0, 200, 255]);
    s.app().enter_work();
    s.steps(2);
    s.press("取り込む");
    s.wait("取り込み", |a| a.tabs[0].doc.assets.values().any(|x| x.pixels[..4] == [0, 0, 200, 255]));
    assert!(dir.join(MATERIALS).join("一（前）.png").is_file());

    // 後から置いた絵も写す
    let c = t.path().join("三.png");
    art(&c, [9, 9, 9, 255]);
    s.app().read_files(vec![c], How::Place);
    s.wait("置く", |a| a.tabs[0].doc.assets.len() == 2);
    assert!(dir.join(MATERIALS).join("三.png").is_file());
    settle(&mut s);

    // 読めない絵だけなら、フォルダを作らない
    let bad = t.path().join("壊.png");
    fs::write(&bad, "x").unwrap();
    let mut w = Begin::new(Kind::Process);
    w.files = vec![bad];
    s.app().begin_work(&w);
    s.wait("読み込み", |a| a.dialog.is_some());
    assert!(!base.join("壊").exists());
}

#[test]
fn a_puppet_follows_the_guide() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), Place::Side);
    let mut b = Begin::new(Kind::Puppet);
    b.pick = 1;
    s.app().begin_work(&b);
    s.steps(3);
    assert!(s.app().stage_on());
    // 絵がないうちは進まない
    s.press("次へ：パーツ");
    assert_eq!(step(&mut s), 1);
    // 空の作品を、選んだ絵の作品に置き換える
    let p = t.path().join("人.png");
    art(&p, [200, 0, 0, 255]);
    s.app().read_files(vec![p], How::Motion);
    s.wait("読み込み", |a| a.tabs.iter().any(|t| !t.doc.assets.is_empty()));
    settle(&mut s);
    assert_eq!(s.app().tabs.len(), 1);
    assert_eq!(s.tab().path.clone().unwrap(), t.path().join("立ち絵").join(WORKS).join("立ち絵.gda"));
    assert!(s.app().stage_on());
    s.press("次へ：パーツ");
    assert_eq!((step(&mut s), s.app().stage.as_ref().unwrap().step), (2, 1));
    // 手順が2か所に出ない
    assert!(!has(&s, "2 パーツ"));
    // 動きの画面の側で進んでも、案内が付いてくる
    s.run(Cmd::Export);
    assert_eq!((step(&mut s), s.app().stage.as_ref().unwrap().step), (6, 5));
    s.press("編集に戻る");
    assert!(!s.app().stage_on());
    s.app().heed_all(vec![Act::Go(4)]);
    s.steps(2);
    assert_eq!(s.app().stage.as_ref().unwrap().step, 3);
}

#[test]
fn every_start_works_and_every_spot_is_known() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), Place::Side);
    for k in [Kind::Parts, Kind::Logo, Kind::Finish] {
        for pick in 0..gd_app::hub::choices(k) {
            let mut b = Begin::new(k);
            b.pick = pick;
            s.app().begin_work(&b);
            s.steps(2);
            settle(&mut s);
            assert!(s.app().dialog.is_none() && s.app().job().is_some(), "{k:?} {pick}");
            let n = s.app().job().unwrap().0.file_name().unwrap().to_string_lossy().into_owned();
            assert!(!n.contains(['/', '\\']), "{n}");
            s.app().drop_tab(0);
        }
    }
    for todo in gd_app::lessons::lessons(Kind::Puppet).iter().flat_map(|l| l.todo).filter(|t| !t.spot.is_empty()) {
        let source = [include_str!("../src/motion.rs"), include_str!("../src/cast.rs")].concat();
        assert!(source.contains(&format!("section(ui, \"{}\"", todo.spot)), "{}", todo.spot);
    }
    // 「場所を見る」の名前が、本当に画面に出る物か。道具・メニュー・枠は、いつも出ている
    let mut b = Begin::new(Kind::Logo);
    b.words = "a".into();
    s.app().begin_work(&b);
    settle(&mut s);
    s.app().show_all_tools(true);
    let id = s.doc().screens[0].layers[0].id;
    for kind in [Kind::Process, Kind::Logo, Kind::Finish, Kind::Parts] {
        for todo in gd_app::lessons::lessons(kind).iter().chain(gd_app::lessons::of_pieces()).flat_map(|l| l.todo).filter(|t| !t.spot.is_empty()) {
            // 絵・枠・部品・いくつも選んだ時にだけ出る物
            let source = [
                include_str!("../src/retouch.rs"),
                include_str!("../src/slots.rs"),
                include_str!("../src/parts.rs"),
                include_str!("../src/shapes.rs"),
                include_str!("../src/sizes.rs"),
            ]
            .concat();
            if ["色合い", "絵の枠", "状態", "9スライス", "形を合わせる", "重ねた処理"].contains(&todo.spot) {
                assert!(source.contains(&format!("section(ui, \"{}\"", todo.spot)), "{}", todo.spot);
                continue;
            }
            // 画面の設定は、何も選んでいない時に出る
            s.tab().select(if ["背景", "くり返す模様"].contains(&todo.spot) { vec![] } else { vec![id] });
            s.app().heed_all(vec![Act::Show(todo.spot)]);
            s.steps(4);
            let ctx = s.h.ctx.clone();
            assert!(gd_app::widgets::marked(&ctx, todo.spot).is_some(), "「{}」が見つからない", todo.spot);
        }
    }
}

#[test]
fn a_broken_record_never_locks_the_work_away() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), Place::Window);
    s.app().begin_work(&Begin::new(Kind::Logo));
    settle(&mut s);
    let (dir, file) = (s.app().job().unwrap().0.clone(), s.tab().path.clone().unwrap());
    s.app().drop_tab(0);
    fs::write(dir.join(CARD), "{").unwrap();
    s.app().resume(&dir);
    assert!(matches!(&s.app().dialog, Some(Dialog::Message { text, .. }) if text.contains("そのまま開けます")));
    s.app().dialog = None;
    s.app().read_files(vec![file], How::Open);
    s.wait("読み込み", |a| !a.tabs.is_empty());
    assert!(s.app().job().is_none() && has(&s, "ブラシ"));
    assert!(workspace::open(&dir).is_err(), "壊れた記録を、勝手に書き換えない");
}

#[test]
fn the_guide_can_be_put_away_and_called_back() {
    let t = tempfile::tempdir().unwrap();
    for place in [Place::Window, Place::Side] {
        let mut s = window(t.path(), place);
        s.app().begin_work(&Begin::new(Kind::Logo));
        settle(&mut s);
        s.steps(2);
        assert!(has(&s, "次へ：形"));
        s.app().heed_all(vec![Act::Hide]);
        s.steps(3);
        assert!(!has(&s, "次へ：形"));
        s.key(Modifiers::NONE, Key::F2);
        s.steps(2);
        assert!(has(&s, "次へ：形"));
    }
    // 自由に作る時は、呼んだ時だけ出る
    let mut s = window(t.path(), Place::Side);
    s.open("x", page(vec![]));
    assert!(!s.app().coach_on());
    s.key(Modifiers::NONE, Key::F2);
    s.steps(2);
    s.h.get_by_label("今の道具");
}
