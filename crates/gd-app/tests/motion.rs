//! 動く立ち絵の画面の検査。

mod common;

use common::*;
use eframe::egui::{Key as K, Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use gd_app::{
    commands::Cmd,
    jobs::How,
    motion::{CHECK, MOVE, OUT, PARTS, Pick, Stage},
};
use gd_core::*;
use gd_export::MotionFormat;

impl Window {
    fn stage(&mut self) -> &mut Stage {
        self.app().stage.as_mut().expect("動く立ち絵の画面が出ていない")
    }
    /// 最新の絵と点検がそろうまで待つ。
    fn settle(&mut self) {
        self.steps(2);
        self.wait("動きの準備", |a| a.stage.as_ref().is_some_and(|s| s.settled()));
    }
    fn motion(&mut self) -> Motion {
        self.doc().screens[0].motion.clone().unwrap()
    }
    fn role(&mut self, name: &str) -> Option<Role> {
        let mut out = None;
        self.doc().screens[0].layers.iter().for_each(|l| {
            l.visit(&mut |l| {
                if l.name == name {
                    out = l.role
                }
            })
        });
        out
    }
}

#[test]
fn the_sample_moves_and_stops() {
    let mut s = start(None);
    s.run(Cmd::MotionSample);
    s.settle();
    assert_eq!((s.stage().step, s.stage().playing), (MOVE, true));
    assert!(s.stage().findings.as_ref().unwrap().is_empty());
    let a = s.stage().shown;
    s.wait("次のコマ", |x| x.stage.as_ref().unwrap().shown != a);
    // 何もしていないので、保存を聞かれない
    assert!(!s.tab().is_modified());
    s.key(Modifiers::NONE, K::Space);
    assert!(!s.stage().playing);
    s.key(Modifiers::NONE, K::Space);
    s.press("止める");
    assert!(!s.stage().playing);
    s.press("喜ぶ");
    assert!(s.stage().playing && matches!(s.stage().pick, Pick::Ready(i) if presets()[i].name == "喜ぶ"));
    // 編集に戻ると、いつもの画面になる
    s.press("編集に戻る");
    assert!(s.app().stage.is_none());
    let id = s.doc().screens[0].layers[6].id;
    s.tab().select(vec![id]);
    s.steps(2);
    s.run(Cmd::Motion);
    s.settle();
    // 動きの画面にない命令を使うと、編集に戻ってから効く
    s.run(Cmd::SelectAll);
    assert!(s.app().stage.is_none() && s.tab().sel.len() > 5);
}

#[test]
fn a_psd_from_sai2_goes_all_the_way() {
    let dir = tempfile::tempdir().unwrap();
    // 見本の人を、sai2で描いたPSDの代わりにする
    let mut d = figure();
    d.screens[0].layers.retain(|l| l.role != Some(Role::Brow));
    d.screens[0].layers.iter_mut().find(|l| l.role == Some(Role::Swing)).unwrap().name = "レイヤー7".into();
    let file = dir.path().join("女の子.psd");
    std::fs::write(&file, gd_export::psd(&d, 0, &test_fonts()).unwrap()).unwrap();
    let mut s = start(None);
    s.run(Cmd::Motion);
    assert!(s.stage().step == 0 && !s.tab().is_modified());
    s.app().read_files(vec![file.clone()], How::Motion);
    s.wait("PSDを分ける", |a| a.stage.as_ref().is_some_and(|s| s.step == PARTS));
    s.settle();
    assert_eq!(s.app().tabs.len(), 2);
    assert_eq!((s.role("前髪"), s.role("瞳"), s.role("後ろ髪"), s.role("閉じた目")), (Some(Role::HairFront), Some(Role::Iris), Some(Role::HairBack), Some(Role::EyeShut)));
    // 名前で分からない物だけを選ぶ
    assert_eq!(s.role("レイヤー7"), None);
    s.h.get_by_label("あと1枚、決まっていません");
    s.h.get_by_label("レイヤー7の役割").click();
    s.steps(4);
    s.h.get_by_label("揺れる飾り").scroll_to_me();
    s.steps(4);
    s.h.get_by_label("揺れる飾り").click();
    s.steps(4);
    assert_eq!(s.role("レイヤー7"), Some(Role::Swing));
    s.h.get_by_label("全部決まっています");
    // 点検：足りない物を知らせ、「ない」と決められる
    s.press("次へ：点検");
    s.settle();
    assert_eq!(s.stage().step, CHECK);
    let roles = |s: &mut Window| s.stage().findings.as_ref().unwrap().iter().filter_map(|f| f.role).collect::<Vec<_>>();
    assert_eq!(roles(&mut s), [Role::Brow]);
    s.press("この絵にはない");
    s.settle();
    assert!(roles(&mut s).is_empty() && s.motion().skip == [Role::Brow]);
    s.key(CTRL, K::Z);
    s.settle();
    assert_eq!(roles(&mut s), [Role::Brow]);
    // sai2で眉を描き足して上書き保存すると、増えたレイヤーにも役割が付く
    let whole = figure();
    std::fs::write(&file, gd_export::psd(&whole, 0, &test_fonts()).unwrap()).unwrap();
    s.wait("描き直しの反映", |a| {
        let mut n = 0;
        a.tabs[1].doc.screens[0].layers.iter().for_each(|l| l.visit(&mut |l| n += (l.role == Some(Role::Brow)) as usize));
        n == 1
    });
    s.settle();
    assert!(!roles(&mut s).contains(&Role::Brow));
}

#[test]
fn making_a_motion_by_hand() {
    let mut s = start(None);
    s.run(Cmd::MotionSample);
    s.settle();
    s.press("新しい動きを作る");
    assert_eq!((s.motion().takes.len(), s.stage().pick), (1, Pick::Own(0)));
    s.settle();
    // 時間の帯の真ん中を押して、つまみを動かすと、姿勢が1つ増える
    let band = s.h.get_by_label("時間の帯").rect();
    s.click_at(band.center());
    let at = s.stage().clock;
    assert!((at - 1.0).abs() < 0.02 && !s.stage().playing, "{at}");
    let dial = s.h.get_by_label("首のかしげ").rect();
    s.drag_at(dial.center(), dial.right_center() - vec2(4.0, 0.0));
    let t = s.motion().takes[0].clone();
    assert!(t.keys.len() == 2 && t.keys[1].pose.tilt > 0.9 && t.keys[0].pose.tilt == 0.0, "{t:?}");
    s.settle();
    assert!(s.stage().shown.unwrap().pose.tilt > 0.9);
    // 置いた姿勢を、右へ動かす
    s.drag_at(band.center() + vec2(0.0, 7.0), band.center() + vec2(band.width() * 0.2, 7.0));
    let t = s.motion().takes[0].clone();
    assert!(t.keys.len() == 2 && t.keys[1].at > 1.3, "{t:?}");
    // 1回ずつ、元に戻せる
    s.key(CTRL, K::Z);
    assert!((s.motion().takes[0].keys[1].at - 1.0).abs() < 0.02);
    s.key(CTRL, K::Z);
    assert_eq!(s.motion().takes[0].keys.len(), 1);
    // 用意した動きを手直しする
    s.press("うなずく");
    s.press("この動きを手直しする");
    let m = s.motion();
    assert!(m.takes.len() == 2 && m.takes[1].name.starts_with("うなずく") && m.takes[1].keys.len() > 1);
    s.press("この動きを消す");
    assert_eq!((s.motion().takes.len(), s.stage().pick), (1, Pick::Ready(0)));
    // 中心のつまみ
    s.press("中心を直すつまみを出す");
    s.settle();
    let j = s.h.get_by_label("首の付け根").rect().center();
    s.drag_at(j, j + vec2(0.0, 40.0));
    let m = s.motion();
    assert!(m.joints.len() == 1 && m.joints[&Joint::Neck][1] > 680.0, "{:?}", m.joints);
    s.settle();
    s.press("自動で決めた場所に戻す");
    assert!(s.motion().joints.is_empty());
}

#[test]
fn exporting_and_the_draft() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.run(Cmd::MotionSample);
    s.settle();
    s.run(Cmd::Export);
    assert_eq!(s.stage().step, OUT);
    let out = dir.path().join("動き");
    s.stage().dir = Some(out.clone());
    (s.app().set.motion.percent, s.app().set.motion.fps) = (10, 12);
    s.steps(3);
    s.press("うなずく");
    s.press("ゲーム用（並べた1枚とJSON）");
    assert_eq!(s.app().set.motion.format, MotionFormat::Sheet);
    s.press("2つの動きを書き出す");
    s.wait("書き出し", |a| a.toast.as_ref().is_some_and(|t| t.text.contains("書き出しました")));
    let mut names: Vec<String> = std::fs::read_dir(&out).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["動きの見本_うなずく.json", "動きの見本_うなずく.png", "動きの見本_待機.json", "動きの見本_待機.png"]);
    s.steps(3);
    s.h.get_by_label("上書きして2つの動きを書き出す");
    // 下書き
    s.press("1 準備");
    let psd = dir.path().join("立ち絵.psd");
    s.app().save_draft(psd.clone());
    s.wait("下書き", |a| a.stage.as_ref().unwrap().draft.is_some());
    let p = gd_io::open_psd(&psd).unwrap();
    assert_eq!((p.width, p.height), (2000, 2400));
    // 何も描いていない下書きを読んでも、止まらない
    s.app().read_files(vec![psd], How::Motion);
    s.wait("下書きを読む", |a| a.stage.as_ref().is_some_and(|s| s.step == PARTS));
    s.settle();
}

#[test]
fn saved_work_keeps_the_motion() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(None);
    s.run(Cmd::MotionSample);
    s.settle();
    s.press("この動きを手直しする");
    let want = s.motion();
    let file = dir.path().join("a.gda");
    s.app().save(0, Some(file.clone()));
    s.app().jobs.flush();
    s.wait("保存", |a| a.jobs.saving == 0);
    let d = gd_io::load(&file).unwrap().document;
    assert_eq!(d.screens[0].motion.as_ref(), Some(&want));
    assert_eq!(d.screens[0].layers.iter().map(|l| l.role).collect::<Vec<_>>(), figure().screens[0].layers.iter().map(|l| l.role).collect::<Vec<_>>());
    // 別の作品に切り替えても、戻ると続きから
    s.open("別", page(vec![]));
    assert!(!s.app().stage_on());
    s.run(Cmd::PrevTab);
    assert!(s.app().stage_on());
    s.settle();
    s.key(Modifiers::NONE, K::Delete);
    assert_eq!(s.doc().screens[0].layers.len(), figure().screens[0].layers.len());
}

#[test]
#[ignore = "速さを測る"]
fn speed_of_the_page() {
    // 8枚の大きな絵のレイヤーを足した、重めの作品
    let mut d = figure();
    for i in 0..8u8 {
        let a = d.new_id();
        let px: Vec<u8> = (0..2000 * 2400).flat_map(|n| [(n % 251) as u8, i * 20, 90, if n % 2000 < 900 { 255 } else { 0 }]).collect();
        d.assets.insert(
            a,
            std::sync::Arc::new(Asset { name: "絵".into(), width: 2000, height: 2400, cut: None, warp: None, origin: [0, 0], source: None, pixels: std::sync::Arc::new(px) }),
        );
        let id = d.new_id();
        let mut l = Layer::new(id, Content::Image { asset: a, nine: None });
        (l.role, l.name) = (Some(Role::HairBack), format!("髪{i}"));
        d.screens[0].layers.insert(0, l);
    }
    let mut s = start(None);
    s.open("重い", d);
    let time = |s: &mut Window, what: &str| {
        s.steps(10);
        let t = std::time::Instant::now();
        s.steps(60);
        println!("{what} {:.1?}", t.elapsed() / 60);
    };
    time(&mut s, "編集の画面");
    s.run(Cmd::Motion);
    let t = std::time::Instant::now();
    s.settle();
    println!("準備と点検 {:.1?}", t.elapsed());
    for step in [PARTS, CHECK, MOVE, OUT] {
        s.stage().go(step);
        time(&mut s, &format!("{}番目", step + 1));
    }
}
