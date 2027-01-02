//! 動くイベントCGの画面の検査。

mod common;

use common::*;
use eframe::egui::{Event, Key as K, Modifiers, PointerButton};
use egui_kittest::kittest::Queryable;
use gd_app::{
    cg::{CAMERA, Desk, Frames, LAYERS, MOVE, OUT, Pick, Trace},
    commands::Cmd,
    hub::{Act, Begin, Place},
    jobs::How,
};
use gd_core::{work::Kind, *};
use gd_export::MotionFormat;

impl Window {
    fn desk(&mut self) -> &mut Desk {
        self.app().desk.as_mut().expect("動くCGの画面が出ていない")
    }
    /// 最新の絵が出るまで待つ。
    fn settle(&mut self) {
        self.steps(2);
        self.wait("絵の準備", |a| a.desk.as_ref().is_some_and(|s| s.settled()));
        self.steps(2);
    }
    fn cg(&mut self) -> Cg {
        self.doc().screens[0].cg.clone().unwrap()
    }
    /// 絵の上の点を順に通って、なぞる。
    fn stroke(&mut self, line: &[[f64; 2]]) {
        let pts: Vec<_> = line.iter().map(|p| self.desk().spot(*p)).collect();
        self.h.event(Event::PointerMoved(pts[0]));
        self.steps(1);
        self.button(pts[0], PointerButton::Primary, true);
        for w in pts.windows(2) {
            for i in 1..=6 {
                self.h.event(Event::PointerMoved(w[0].lerp(w[1], i as f32 / 6.0)));
                self.steps(1);
            }
        }
        self.button(*pts.last().unwrap(), PointerButton::Primary, false);
        self.steps(2);
    }
    fn name(&mut self, id: Id) -> String {
        let d = self.doc();
        d.layer_name(d.layer(id).unwrap())
    }
    fn names(&mut self, ids: &[Id]) -> Vec<String> {
        ids.iter().map(|i| self.name(*i)).collect()
    }
}
/// 動きを付けていない見本と、付けてあった動き。
fn plain() -> (Document, Cg) {
    let mut d = vista();
    let cg = d.screens[0].cg.take().unwrap();
    (d, cg)
}

#[test]
fn the_sample_moves_and_stops() {
    let mut s = start(None);
    s.run(Cmd::SceneSample);
    s.settle();
    assert_eq!(s.desk().step, CAMERA);
    let a = s.desk().clock();
    s.wait("次のコマ", |x| x.desk.as_ref().unwrap().clock() > a);
    // 何もしていないので、保存を聞かれない
    assert!(!s.tab().is_modified());
    s.key(Modifiers::NONE, K::Space);
    assert!(!s.desk().playing);
    s.press("再生");
    assert!(s.desk().playing);
    s.press("編集に戻る");
    assert!(s.app().desk.is_none());
    s.run(Cmd::Scene);
    s.settle();
    // 動きの画面にない命令を使うと、編集に戻ってから効く
    s.run(Cmd::SelectAll);
    assert!(s.app().desk.is_none() && s.tab().sel.len() > 3);
    // 立ち絵の画面とは、どちらか1つだけが出る
    s.run(Cmd::Scene);
    s.run(Cmd::MotionSample);
    assert!(s.app().stage_on() && !s.app().cg_on());
    s.run(Cmd::Scene);
    assert!(!s.app().stage_on() && s.app().cg_on());
}

#[test]
fn depths_are_guessed_and_changed() {
    let (d, _) = plain();
    let ids: Vec<Id> = d.screens[0].layers.iter().map(|l| l.id).collect();
    let mut s = start(None);
    s.open("絵", d);
    s.run(Cmd::Scene);
    s.settle();
    assert_eq!(s.desk().step, LAYERS);
    let cg = s.cg();
    assert_eq!((cg.depths[&ids[0]], cg.depths[&ids[1]], cg.depths[&ids[2]], cg.depths[&ids[3]]), (-1.0, -0.45, 0.0, 0.8));
    // 絵の人物を押すと、その層が選ばれる
    s.press("止める");
    s.settle();
    let p = s.desk().spot([960.0, 820.0]);
    s.click_at(p);
    assert_eq!(s.desk().pick, Pick::Plane(ids[2]));
    // 中を分けると、フォルダの中の髪だけを手前にできる
    s.press("中のレイヤーも分けて決める");
    s.steps(2);
    s.h.get_by_label("前髪").scroll_to_me();
    s.steps(3);
    s.press("前髪");
    let hair = s.desk().pick;
    assert!(matches!(hair, Pick::Plane(i) if s.name(i) == "前髪"));
    s.run(Cmd::Undo);
    assert!(s.app().cg_on());
}

#[test]
fn hair_and_a_tilted_face_are_traced() {
    let (d, sample) = plain();
    let mut s = start(None);
    s.open("絵", d);
    s.run(Cmd::Scene);
    s.settle();
    s.press("次へ：動かす所");
    s.settle();
    assert_eq!(s.desk().step, MOVE);
    // 短すぎる線は、使わない
    s.press("なぞって揺らす");
    assert_eq!(s.desk().trace, Trace::Sway);
    let p = sample.sways[0].line[1];
    s.stroke(&[p, [p[0] + 4.0, p[1]]]);
    assert!(s.cg().sways.is_empty());
    for w in &sample.sways[..2] {
        s.desk().trace = Trace::Sway;
        s.stroke(&w.line);
    }
    let sways = s.cg().sways;
    assert_eq!(sways.len(), 2);
    assert_eq!(s.names(&sways[0].layers), ["横髪"]);
    assert_eq!((sways[0].name.as_str(), sways[1].name.as_str()), ("横髪", "横髪 2"));
    let (a, b) = (sways[0].line[0], sample.sways[0].line[0]);
    assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 12.0, "{a:?} {b:?}");
    assert_ne!(sways[0].secs, sways[1].secs);
    // 傾いた顔の、上まつげをなぞる
    for f in &sample.folds {
        s.desk().trace = Trace::Eye;
        s.stroke(&f.edge);
    }
    let folds = s.cg().folds;
    assert_eq!((folds.len(), folds[0].who, folds[1].who), (2, 1, 1));
    for (f, g) in folds.iter().zip(&sample.folds) {
        let mut names = s.names(&f.layers);
        names.sort();
        for n in ["白目", "瞳", "上まつ毛"] {
            assert!(names.iter().any(|x| x == n), "{names:?}");
        }
        assert!(!names.iter().any(|n| ["顔", "前髪", "眉", "体"].contains(&n.as_str())), "{names:?}");
        // 閉じる線は、手で決めた見本の近くに来る
        let (a, b) = (f.line[1], g.line[1]);
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 30.0, "{a:?} {b:?}");
    }
    // 線の点をつまんで直す
    let at = s.desk().spot(folds[1].line[1]);
    let to = at + eframe::egui::vec2(0.0, 12.0);
    s.drag_at(at, to);
    let now = s.cg().folds[1].line[1];
    assert!(now[1] > folds[1].line[1][1] + 5.0, "{now:?}");
    s.run(Cmd::Undo);
    assert_eq!(s.cg().folds, folds);
    // 絵を押して、動かす絵を外したり戻したりする
    s.desk().choose(Pick::Sway(0));
    s.desk().adding = true;
    let p = s.desk().spot(sample.sways[0].line[2]);
    s.click_at(p);
    assert!(s.cg().sways[0].layers.is_empty());
    s.click_at(p);
    assert_eq!(s.cg().sways[0].layers, sways[0].layers);
    s.press("この揺れを消す");
    assert_eq!(s.cg().sways.len(), 1);
    s.settle();
}

#[test]
fn the_camera_and_the_shapes_are_framed() {
    let mut s = start(None);
    s.run(Cmd::SceneSample);
    s.settle();
    let was = s.cg();
    s.press("始めと終わりの枠を直す");
    s.settle();
    assert_eq!(s.desk().frames, Frames::Shot);
    // 終わりの枠を、左へ動かす
    let at = s.desk().spot(was.shots[0].to.at);
    s.drag_at(at, at - eframe::egui::vec2(40.0, 0.0));
    let now = s.cg().shots[0].clone();
    assert!(now.to.at[0] < was.shots[0].to.at[0] - 20.0 && now.from == was.shots[0].from && now.to.zoom == was.shots[0].to.zoom, "{now:?}");
    let c = s.h.get_by_label("終わりの角4").rect().center();
    s.drag_at(c, c - eframe::egui::vec2(60.0, 34.0));
    assert!(s.cg().shots[0].to.zoom > now.to.zoom + 0.02);
    s.press("枠を決めて、動きを見る");
    assert_eq!(s.desk().frames, Frames::Off);
    // スマホの縦で見せる範囲
    s.press("縦（スマホ）");
    s.press("見せる範囲を直す");
    s.settle();
    let v = s.cg().wanted(2, [1920.0, 1080.0]);
    let at = s.desk().spot([v[0] + v[2] / 2.0, v[1] + v[3] / 2.0]);
    s.drag_at(at, at + eframe::egui::vec2(50.0, 0.0));
    let w = s.cg().views[2].unwrap();
    assert!(w[0] > v[0] + 20.0 && (w[2] - v[2]).abs() < 1.0, "{v:?} {w:?}");
    s.press("自動に戻す");
    assert_eq!(s.cg().views[2], None);
    // 舞う物と、カメラの動きを足す
    s.press("＋雪");
    assert_eq!(s.cg().falls.last().unwrap().kind, FallKind::Snow);
    s.press("動きを足す");
    assert_eq!(s.cg().shots.last().unwrap().name, "動き1");
    s.settle();
}

#[test]
fn a_part_for_the_web_and_clips_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.app().browse = |_| Ok(());
    s.run(Cmd::SceneSample);
    s.settle();
    s.run(Cmd::Export);
    assert_eq!((s.desk().step, s.app().set.for_web), (OUT, true));
    s.desk().dir = Some(dir.path().into());
    s.app().set.cg_web.percent = 30;
    let id = s.doc().screens[0].id;
    s.app().tabs[0].edit("", None, |d| d.screen_mut(id).unwrap().cg.as_mut().unwrap().folder = "ending".into());
    s.wait("目安", |a| a.desk.as_ref().unwrap().guess.as_ref().is_some_and(|g| g.0.percent == 30));
    s.steps(3);
    s.press("Webのゲーム用に書き出す");
    s.wait("書き出し", |a| a.desk.as_ref().unwrap().web_done.is_some());
    let out = dir.path().join("ending");
    assert!(["figure.js", "LiveScene.vue", "scene.d.ts", "index.html"].iter().all(|f| out.join(f).is_file()));
    s.steps(3);
    s.h.get_by_label("上書きして書き出す");
    s.app().try_web(&out);
    assert!(s.app().serving.is_some());
    s.app().serving = None;
    // 動く画像
    s.app().set.for_web = false;
    (s.app().set.clip.height, s.app().set.clip.fps, s.app().set.clip.format) = (72, 2, MotionFormat::Gif);
    s.app().tabs[0].edit("", None, |d| d.screen_mut(id).unwrap().cg.as_mut().unwrap().shots[0].secs = 1.0);
    s.steps(3);
    s.press("1つの動きを書き出す");
    s.wait("動画", |a| a.desk.as_ref().unwrap().progress_done());
    assert!(std::fs::read_dir(dir.path()).unwrap().flatten().any(|f| f.path().extension().is_some_and(|e| e == "gif")));
}

#[test]
fn separate_pictures_are_stacked_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let file = |n: &str, x: std::ops::Range<u32>, c: [u8; 4]| {
        let p = dir.path().join(n);
        image::RgbaImage::from_fn(160, 90, |i, _| image::Rgba(if x.contains(&i) { c } else { [0; 4] })).save(&p).unwrap();
        p
    };
    let list = vec![file("手前.png", 0..20, [0, 99, 0, 255]), file("人物.png", 60..100, [200, 0, 0, 255]), file("背景.png", 0..160, [0, 0, 200, 255])];
    let mut s = start(None);
    s.app().read_files(list, How::Scene);
    s.wait("読み込み", |a| a.desk.is_some());
    s.settle();
    assert_eq!((s.app().tabs.len(), s.desk().step), (1, LAYERS));
    let ids: Vec<Id> = s.doc().screens[0].layers.iter().map(|l| l.id).collect();
    assert_eq!(s.names(&ids), ["背景.png", "人物.png", "手前.png"]);
    let cg = s.cg();
    assert_eq!(ids.iter().map(|i| cg.depths[i]).collect::<Vec<_>>(), [-0.8, 0.0, 0.8]);
    // 画面を写すと、動きの設定も写したレイヤーに付く
    s.press("編集に戻る");
    s.run(Cmd::DuplicateScreen);
    let d = s.doc().clone();
    let (new, c) = (d.screens[1].layers[2].id, d.screens[1].cg.clone().unwrap());
    assert!(new != ids[2] && c.depths[&new] == 0.8 && c.depths.len() == 3);
}

#[test]
fn a_psd_is_split_and_redrawn() {
    let dir = tempfile::tempdir().unwrap();
    let (d, sample) = plain();
    let file = dir.path().join("一枚.psd");
    std::fs::write(&file, gd_export::psd(&d, 0, &test_fonts()).unwrap()).unwrap();
    let mut s = start(None);
    s.app().read_files(vec![file.clone()], How::Scene);
    s.wait("PSDを分ける", |a| a.desk.is_some() && a.tabs[0].doc.screens[0].layers[0].is_folder());
    s.settle();
    let planes = {
        let id = s.doc().screens[0].id;
        s.doc().planes(id)
    };
    assert_eq!(s.names(&planes)[..4], ["空（奥）", "山（中景）", "人物", "枝（手前）"]);
    let cg = s.cg();
    assert_eq!(planes[..4].iter().map(|i| cg.depths[i]).collect::<Vec<_>>(), [-1.0, -0.45, 0.0, 0.8]);
    s.press("次へ：動かす所");
    s.settle();
    s.press("なぞって揺らす");
    s.stroke(&sample.sways[0].line);
    let layers = s.cg().sways[0].layers.clone();
    assert_eq!(s.names(&layers), ["横髪"]);
    // sai2で描き直しても、付けた動きは同じ名前のレイヤーに残る
    let mut e = d.clone();
    e.screens[0].layers[3].name = "花の枝（手前）".into();
    std::fs::write(&file, gd_export::psd(&e, 0, &test_fonts()).unwrap()).unwrap();
    s.wait("描き直しの反映", |a| {
        let mut n = 0;
        a.tabs[0].doc.screens[0].layers.iter().for_each(|l| l.visit(&mut |l| n += (l.name == "花の枝（手前）") as usize));
        n == 1
    });
    s.settle();
    assert_eq!(s.names(&layers), ["横髪"]);
    let id = s.doc().screens[0].id;
    let (planes, cg) = (s.doc().planes(id), s.cg());
    assert!(planes.iter().all(|i| cg.depths.contains_key(i)));
}

#[test]
fn a_moving_picture_follows_the_guide() {
    let t = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.app().set.work_dir = Some(t.path().into());
    s.app().set.coach = Place::Side;
    let step = |s: &mut Window| s.app().job().unwrap().1.step;
    let mut b = Begin::new(Kind::Scene);
    b.pick = 1;
    s.app().begin_work(&b);
    s.steps(3);
    assert!(s.app().cg_on());
    // 絵がないうちは進まない
    s.press("次へ：色と光");
    assert_eq!(step(&mut s), 1);
    let p = t.path().join("人.png");
    image::RgbaImage::from_pixel(160, 90, image::Rgba([200, 0, 0, 255])).save(&p).unwrap();
    s.app().read_files(vec![p], How::Scene);
    s.wait("読み込み", |a| a.tabs.iter().any(|t| !t.doc.assets.is_empty()));
    s.settle();
    assert_eq!((s.app().tabs.len(), step(&mut s), s.desk().step), (1, 1, LAYERS));
    // 色と光は、ふつうの画面で行う
    s.press("次へ：色と光");
    assert!(step(&mut s) == 2 && !s.app().cg_on());
    s.press("次へ：動かす所");
    assert_eq!((step(&mut s), s.desk().step), (3, MOVE));
    // 動きの画面の側で進んでも、案内が付いてくる
    s.run(Cmd::Export);
    assert_eq!((step(&mut s), s.desk().step), (5, OUT));
    s.app().heed_all(vec![Act::Go(4)]);
    s.steps(2);
    assert_eq!(s.desk().step, CAMERA);
    // 説明の「場所を見る」の名前は、本当に画面にある物
    let source = include_str!("../src/cg.rs");
    for (i, l) in gd_app::lessons::lessons(Kind::Scene).iter().enumerate().filter(|l| l.0 != 1) {
        for t in l.todo.iter().filter(|t| !t.spot.is_empty()) {
            assert!(source.contains(&format!("section(ui, \"{}\"", t.spot)), "{i} {}", t.spot);
        }
    }
}

#[test]
fn a_draft_for_sai2_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.run(Cmd::Scene);
    s.steps(3);
    assert!(!s.tab().is_modified());
    s.h.get_by_label("見本の絵で試す");
    let psd = dir.path().join("一枚");
    s.app().save_cg_draft(psd);
    s.wait("下書き", |a| a.desk.as_ref().unwrap().draft.is_some());
    let p = gd_io::open_picture(&dir.path().join("一枚.psd")).unwrap();
    assert_eq!((p.width, p.height), (2560, 1440));
}
