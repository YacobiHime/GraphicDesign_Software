//! 初めて使う人の順番で操作して、途中の画面を絵にする。`GD_SHOTS=フォルダ cargo test -p gd-app --test walk -- --ignored`

mod common;

use std::{path::PathBuf, sync::Arc};

use common::*;
use eframe::egui::{Key, Modifiers, Vec2, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use gd_app::App;
use gd_text::Fonts;

struct Walk {
    s: Window,
    dir: PathBuf,
    n: usize,
}
impl std::ops::Deref for Walk {
    type Target = Window;
    fn deref(&self) -> &Window {
        &self.s
    }
}
impl std::ops::DerefMut for Walk {
    fn deref_mut(&mut self) -> &mut Window {
        &mut self.s
    }
}
impl Walk {
    fn shot(&mut self, name: &str) {
        self.s.steps(12);
        self.n += 1;
        self.s.h.render().unwrap().save(self.dir.join(format!("{:02}-{name}.png", self.n))).unwrap();
    }
    /// 同じ名前のボタンがいくつかあれば、最初の物を押す
    fn tap(&mut self, label: &str) {
        self.s.steps(3);
        // 見える所まで送ってから押す
        self.s.h.get_all_by_label(label).next().unwrap_or_else(|| panic!("「{label}」がない")).scroll_to_me();
        self.s.steps(30);
        self.s.h.get_all_by_label(label).next().unwrap().click();
        self.s.steps(3);
    }
    fn say(&mut self) {
        let t = self.s.app().toast.as_ref().map(|t| t.text.clone());
        eprintln!("{:02} {t:?}", self.n);
    }
}
fn begin(size: Vec2, name: &str) -> Option<(Walk, tempfile::TempDir)> {
    let dir = PathBuf::from(std::env::var_os("GD_SHOTS")?).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let data = tempfile::tempdir().unwrap();
    let at = data.path().join("設定");
    let h = Harness::builder().with_size(size).with_step_dt(1.0 / 60.0).allow_missing_glyphs().wgpu().build_eframe(|cc| {
        let mut a = App::new(cc, Arc::new(Fonts::system()), Some(at), vec![]);
        a.headless = true;
        a
    });
    Some((Walk { s: Window { h, mods: Modifiers::NONE }, dir, n: 0 }, data))
}
/// 絵の代わりに、少し色の付いた人の形
fn art(at: &std::path::Path, back: [u8; 4]) {
    let (w, h) = (900u32, 1200u32);
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = ((i % w) as f64 - 450.0, (i / w) as f64);
            if x.hypot(y - 380.0) < 190.0 {
                [255, 224, 205, 255]
            } else if (x / 1.1).hypot(y - 330.0) < 250.0 {
                [190, 70, 90, 255]
            } else if (x / 1.2).hypot(y - 1150.0) < 480.0 {
                [70, 90, 180, 255]
            } else {
                back
            }
        })
        .collect();
    gd_io::write_png(at, w, h, &px).unwrap();
}
fn walk(size: Vec2, name: &str) {
    let Some((mut s, data)) = begin(size, name) else { return };
    let art_file = data.path().join("立ち絵.png");
    art(&art_file, [0; 4]);

    s.shot("ホーム");
    s.press("新規作成…");
    s.shot("新規作成");
    s.press("SNS・Web");
    s.shot("SNS");
    s.press("ひな形 動画の表紙");
    s.shot("ひな形を選んだ");
    s.press("このひな形で作る");
    s.shot("ひな形を開いた");
    s.say();
    // 題名を書き換える
    s.double(260.0, 330.0);
    s.shot("文字の編集");
    s.key(CTRL, Key::A);
    s.ime(&["ねこの", "猫の"], "猫の\n描き方");
    s.shot("打った");
    s.key(Modifiers::NONE, Key::Escape);
    s.shot("打ち終えた");
    // 枠に絵を入れる
    let at = s.at(960.0, 400.0);
    s.app().over = Some(at);
    let how = s.app().how_to_drop();
    s.app().read_files(vec![art_file], how);
    s.wait("読み込み", |a| !a.tabs[a.cur].doc.assets.is_empty());
    s.shot("絵を入れた");
    s.say();
    s.tap("中の絵を動かす");
    s.shot("中の絵を動かす");
    s.key(Modifiers::NONE, Key::Escape);
    s.key(Modifiers::NONE, Key::Escape);
    // 題名にスタイル
    s.click(260.0, 330.0);
    s.tap("見本帳");
    s.shot("見本帳");
    s.tap("スタイルの見本");
    s.shot("スタイルのページ");
    s.tap("スタイル 金の二重フチ");
    s.shot("金の二重フチ");
    s.say();
    s.tap("グラデーションの見本");
    s.shot("グラデのページ");
    s.tap("柄の見本");
    s.shot("柄のページ");
    s.tap("図形の見本");
    s.tap("図形 ハート");
    s.shot("図形を選んだ");
    s.drag([500.0, 80.0], [640.0, 200.0]);
    s.shot("図形を描いた");
    s.say();
    s.tap("グラデーションの見本");
    s.shot("図形にグラデ");
    s.tap("ブラシの見本");
    s.shot("ブラシのページ");
    s.tap("書き出し");
    s.shot("書き出し");
}

/// 白紙と、1枚の絵から始める
fn walk_from_a_picture(size: Vec2, name: &str) {
    let Some((mut s, data)) = begin(size, name) else { return };
    let file = data.path().join("絵.png");
    art(&file, [255; 4]);
    s.press("新規作成…");
    s.press("印刷");
    s.shot("印刷");
    s.press("白紙 A5");
    s.shot("A5を選んだ");
    s.press("この大きさで作る");
    s.shot("白紙");
    s.key(Modifiers::NONE, Key::T);
    s.shot("文字の道具");
    s.click(300.0, 400.0);
    s.ime(&["おしら", "お知らせ"], "お知らせ");
    s.shot("文字を置いた");
    s.key(Modifiers::NONE, Key::Escape);
    s.app().tool = gd_app::state::Tool::Brush;
    s.shot("ブラシ");
    s.drag([300.0, 900.0], [1200.0, 1200.0]);
    s.shot("ブラシで描いた");
    s.say();
    s.app().read_files(vec![file], gd_app::jobs::How::Open);
    s.wait("開く", |a| a.tabs.len() == 2);
    s.shot("絵を開いた");
    s.say();
    s.click(450.0, 380.0);
    s.shot("絵を選んだ");
    s.app().tool = gd_app::state::Tool::Text;
    s.click(120.0, 900.0);
    s.ime(&["だい"], "題名");
    s.key(Modifiers::NONE, Key::Escape);
    s.press("スタイル 白フチ");
    s.shot("題名に白フチ");
    s.key(CTRL, Key::S);
    s.shot("保存");
    s.key(Modifiers::NONE, Key::Escape);
    s.tap("書き出し");
    s.tap("ゲームの素材");
    s.shot("ゲームの素材");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_with_a_picture() {
    walk_from_a_picture(vec2(1360.0, 860.0), "絵");
}
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_on_a_desktop() {
    walk(vec2(1360.0, 860.0), "大");
}
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_on_a_laptop() {
    walk(vec2(1180.0, 640.0), "小");
}

const NOTE: Vec2 = vec2(1280.0, 640.0);

impl Walk {
    /// 名前の一部で探して押す
    fn part(&mut self, label: &str) {
        self.s.steps(3);
        self.s.h.get_all_by_label_contains(label).next().unwrap_or_else(|| panic!("「{label}」がない")).scroll_to_me();
        self.s.steps(10);
        self.s.h.get_all_by_label_contains(label).next().unwrap().click();
        self.s.steps(3);
    }
    fn layers(&mut self) {
        let t = self.s.tab();
        let names: Vec<_> = t.doc.screens.iter().flat_map(|s| s.layers.iter().map(|l| t.doc.layer_name(l))).collect();
        let sel: Vec<_> = t.sel.iter().filter_map(|i| t.doc.layer(*i)).map(|l| t.doc.layer_name(l)).collect();
        eprintln!("   レイヤー {names:?} 選択 {sel:?}");
    }
}

/// 白い背景の絵を1枚仕上げて、ほかの絵にも同じ加工をする
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_to_many() {
    let Some((mut s, data)) = begin(NOTE, "まとめて") else { return };
    let files: Vec<PathBuf> = (1..=3).map(|i| data.path().join(format!("立ち絵{i}.png"))).collect();
    files.iter().for_each(|f| art(f, [255; 4]));
    s.app().read_files(vec![files[0].clone()], gd_app::jobs::How::Open);
    s.wait("開く", |a| !a.tabs.is_empty());
    s.shot("開いた");
    s.say();
    s.click(450.0, 380.0);
    s.shot("絵を選んだ");
    s.layers();
    s.tap("背景を透明に");
    s.steps(20);
    s.shot("背景を透明にした");
    s.say();
    s.key(Modifiers::NONE, Key::T);
    s.click(200.0, 950.0);
    s.ime(&["つき"], "月夜の魔法");
    s.shot("打った");
    s.key(Modifiers::NONE, Key::Escape);
    s.shot("文字を置いた");
    s.layers();
    s.tap("もっと見る");
    s.shot("スタイル");
    s.tap("スタイル 金の二重フチ");
    s.say();
    s.tap("曲げる・斜めにする");
    s.tap("曲げ方 弓なり");
    s.shot("弓なりにした");
    s.tap("効果の見本");
    s.shot("効果のページ");
    s.tap("効果 アニメの夕方");
    s.steps(20);
    s.shot("夕方にした");
    s.say();
    s.layers();
    s.tap("見本帳を閉じる");
    s.tap("書き出し");
    s.shot("書き出し");
    let out = data.path().join("出力");
    std::fs::create_dir_all(&out).unwrap();
    s.app().set.export.dir = Some(out.clone());
    s.steps(3);
    s.part("枚を書き出す");
    s.wait("書き出し", |a| a.jobs.busy + a.jobs.saving == 0);
    s.shot("書き出した");
    s.say();
    eprintln!("   出力 {:?}", std::fs::read_dir(&out).unwrap().map(|f| f.unwrap().file_name()).collect::<Vec<_>>());
    s.tap("ファイル");
    s.shot("ファイルのメニュー");
    s.part("同じ加工を、ほかの絵にもする…");
    if let Some(gd_app::Dialog::Batch(b)) = &mut s.app().dialog {
        b.files = files[1..].to_vec();
    }
    s.steps(5);
    s.wait("見本", |a| a.jobs.busy == 0);
    s.shot("まとめて加工");
    s.part("枚を加工して書き出す");
    s.wait("加工", |a| matches!(&a.dialog, Some(gd_app::Dialog::Batch(b)) if b.done.is_some()));
    s.shot("加工した");
    for f in std::fs::read_dir(data.path().join("加工した絵")).unwrap() {
        let f = f.unwrap().path();
        eprintln!("   加工した絵 {f:?}");
        std::fs::copy(&f, s.dir.join(format!("結果-{}", f.file_name().unwrap().to_string_lossy()))).unwrap();
    }
}

/// レイヤー付きのPSDを開いて形を直し、保存して開き直す。その間にsai2側で絵が変わる
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_with_layers() {
    let Some((mut s, data)) = begin(NOTE, "レイヤー") else { return };
    let psd = data.path().join("立ち絵.psd");
    layered(&psd, [74, 58, 120]);
    s.app().read_files(vec![psd.clone()], gd_app::jobs::How::Open);
    s.wait("開く", |a| !a.tabs.is_empty());
    s.shot("開いた");
    s.say();
    s.layers();
    s.click(600.0, 480.0);
    s.shot("顔をクリック");
    s.layers();
    s.key(Modifiers::NONE, Key::W);
    s.shot("変形の道具");
    s.drag([1200.0, 0.0], [1100.0, 90.0]);
    s.shot("角を引いた");
    s.say();
    s.part("丸いペン先でなぞって");
    s.shot("なぞって直す");
    s.drag([600.0, 250.0], [600.0, 180.0]);
    s.shot("なぞった");
    s.say();
    s.key(Modifiers::NONE, Key::V);
    layered(&psd, [200, 90, 60]);
    s.steps(30);
    std::thread::sleep(std::time::Duration::from_millis(600));
    s.steps(30);
    s.shot("sai2で描き直した");
    s.say();
    let work = data.path().join("立ち絵.gda");
    s.key(CTRL, Key::S);
    s.shot("保存");
    eprintln!("   聞くこと {:?}", s.app().ask.is_some());
    let cur = s.app().cur;
    s.app().save(cur, Some(work.clone()));
    s.wait("保存", |a| a.jobs.saving == 0);
    s.say();
    s.key(CTRL, Key::W);
    s.shot("閉じた");
    s.app().read_files(vec![work], gd_app::jobs::How::Open);
    s.wait("開く", |a| !a.home);
    s.shot("開き直した");
    s.say();
}
fn layered(at: &std::path::Path, hair: [u8; 3]) {
    use ag_psd::psd as raw;
    let (w, h) = (1200u32, 900u32);
    let ball = |cx: f32, cy: f32, rx: f32, ry: f32, c: [u8; 3]| -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                if ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) < 1.0 { [c[0], c[1], c[2], 255] } else { [0; 4] }
            })
            .collect()
    };
    let list = [
        ("空", ball(600.0, 450.0, 9000.0, 9000.0, [160, 205, 240])),
        ("髪", ball(600.0, 500.0, 250.0, 330.0, hair)),
        ("服", ball(600.0, 900.0, 260.0, 200.0, [245, 245, 250])),
        ("肌", ball(600.0, 470.0, 165.0, 185.0, [255, 226, 208])),
        ("右目", ball(535.0, 480.0, 24.0, 38.0, [60, 90, 170])),
        ("左目", ball(665.0, 480.0, 24.0, 38.0, [60, 90, 170])),
    ];
    let px = |data: Vec<u8>| raw::PixelData { width: w, height: h, data };
    let mut merged = vec![0u8; (w * h * 4) as usize];
    for (_, l) in &list {
        merged.chunks_exact_mut(4).zip(l.chunks_exact(4)).filter(|(_, s)| s[3] > 0).for_each(|(d, s)| d.copy_from_slice(s));
    }
    let children = list.map(|(n, data)| {
        let mut l = raw::Layer { left: Some(0.0), top: Some(0.0), right: Some(w as f64), bottom: Some(h as f64), image_data: Some(px(data)), ..Default::default() };
        l.additional_info.name = Some(n.into());
        l
    });
    let p = raw::Psd { width: w as f64, height: h as f64, children: Some(children.into()), image_data: Some(px(merged)), ..Default::default() };
    std::fs::write(at, ag_psd::write_psd(&p, &raw::WriteOptions::default())).unwrap();
}

/// ゲームのボタンを一から作って、並べて、書き出す
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_for_a_game() {
    let Some((mut s, data)) = begin(NOTE, "ゲーム") else { return };
    s.press("自由に作る");
    s.press("ゲーム");
    s.shot("新規作成");
    s.tap("白紙 ゲーム画面（HD）");
    s.press("この大きさで作る");
    s.shot("白紙");
    s.tap("3等分");
    s.shot("ガイド線");
    s.say();
    s.key(Modifiers::NONE, Key::U);
    s.shot("図形の道具");
    s.drag([430.0, 250.0], [850.0, 350.0]);
    s.shot("四角を描いた");
    s.tap("文字を入れてボタンにする");
    s.shot("ボタンにした");
    s.say();
    s.ime(&["はじめ"], "はじめる");
    s.key(Modifiers::NONE, Key::Escape);
    s.shot("ボタンの文字");
    s.layers();
    s.key(CTRL, Key::J);
    s.shot("複製した");
    s.say();
    s.drag([640.0, 320.0], [640.0, 470.0]);
    s.shot("下へ動かした");
    s.layers();
    s.key(CTRL, Key::A);
    s.shot("全部選んだ");
    s.layers();
    s.tap("左右の中央を揃える");
    s.say();
    s.tap("書き出し");
    s.tap("ゲームの素材");
    s.shot("ゲームの素材");
    let _ = data;
}

/// 動く立ち絵を、案内のとおりに最後まで
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_to_move() {
    let Some((mut s, data)) = begin(NOTE, "動く") else { return };
    s.run(gd_app::commands::Cmd::Motion);
    s.shot("準備");
    s.tap("見本の人で試す");
    s.wait("準備", |a| a.stage.as_ref().is_some_and(|s| s.settled()));
    s.shot("見本");
    s.say();
    for n in ["次へ：点検", "次へ：動き", "次へ：表情と場面", "次へ：書き出し"] {
        if s.h.query_by_label(n).is_some() {
            s.tap(n);
            s.steps(10);
            s.shot(n);
        }
    }
    s.tap("編集に戻る");
    s.shot("編集に戻った");
    s.say();
    let _ = data;
}

/// 動く立ち絵の、表情と場面、Webのゲーム用の書き出し、手順書
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_with_scenes() {
    use gd_app::{commands::Cmd, motion::CAST};
    let Some((mut s, data)) = begin(NOTE, "場面") else { return };
    s.app().browse = |_| Ok(());
    s.open("ミナ", gd_core::cast());
    s.run(Cmd::Motion);
    s.wait("準備", |a| a.stage.as_ref().is_some_and(|s| s.settled()));
    s.app().stage.as_mut().unwrap().go(CAST);
    s.steps(20);
    s.tap("場面 勝ち");
    s.steps(30);
    s.shot("場面");
    s.tap("表情 笑顔");
    s.steps(30);
    s.shot("表情");
    s.run(Cmd::Export);
    s.wait("目安", |a| a.stage.as_ref().unwrap().guess.is_some());
    s.app().stage.as_mut().unwrap().dir = Some(data.path().join("out"));
    s.steps(10);
    s.shot("Webの書き出し");
    s.tap("Webのゲーム用に書き出す");
    s.wait("書き出し", |a| a.stage.as_ref().unwrap().web_done.is_some());
    s.steps(10);
    s.shot("Webに書き出した");
    s.app().stage.as_mut().unwrap().go(0);
    s.steps(5);
    s.tap("sai2で描く手順書を見る");
    s.shot("手順書");
    let p = gd_app::paper::Paper { goal: gd_core::Goal::Bust, size: (2000, 2400) };
    std::fs::write(s.dir.join("paper.html"), p.html()).unwrap();
}

/// 作業を選び、案内に沿って進め、続きから再開する
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_with_the_guide() {
    use gd_app::{
        Dialog,
        hub::{Act, Place},
    };
    let Some((mut s, data)) = begin(vec2(1360.0, 800.0), "案内") else { return };
    s.app().set.work_dir = Some(data.path().join("作業"));
    s.app().set.coach = Place::Side;
    s.shot("ホーム");
    s.press("ロゴを作る");
    if let Some(Dialog::Begin(b)) = &mut s.app().dialog {
        b.words = "猫の将棋".into();
    }
    s.shot("ロゴの設定");
    s.press("この設定で始める");
    s.wait("保存", |a| a.jobs.saving == 0);
    s.shot("文字");
    s.press("次へ：形");
    s.press("飛ばす");
    s.app().heed_all(vec![Act::Show("スタイル")]);
    s.shot("場所を見る");
    s.app().heed_all(vec![Act::Next, Act::Next]);
    s.steps(200);
    s.shot("できあがり");
    s.app().set.coach = Place::Window;
    s.app().heed_all(vec![Act::Go(2)]);
    s.shot("別の窓");
    s.app().heed_all(vec![Act::Slim]);
    s.steps(20);
    s.shot("細い窓");
    s.app().heed_all(vec![Act::List]);
    s.wait("見本", |_| true);
    s.shot("続きから");
    s.press("完成品に仕上げる");
    s.shot("完成品の設定");
    s.press("この設定で始める");
    s.wait("保存", |a| a.jobs.saving == 0);
    s.app().set.coach = Place::Side;
    s.app().set.coach_slim = false;
    s.shot("完成品");
    let mut b = gd_app::hub::Begin::new(gd_core::work::Kind::Puppet);
    b.pick = 1;
    s.app().begin_work(&b);
    s.wait("保存", |a| a.jobs.saving == 0);
    s.shot("立ち絵");
}

/// 「画像を処理する」を、絵を選んで進める。`GD_PIC`は試しに使う絵
#[test]
#[ignore]
fn walk_with_processes() {
    use gd_app::{
        commands::Cmd,
        hub::{Begin, Place},
    };
    use gd_core::FinishKind;
    let Some((mut s, data)) = begin(vec2(1360.0, 860.0), "処理") else { return };
    let Some(pic) = std::env::var_os("GD_PIC") else { return };
    s.app().set.work_dir = Some(data.path().join("作業"));
    s.app().set.coach = Place::Side;
    let p = image::open(pic).unwrap().to_rgba8();
    let (w, h) = p.dimensions();
    let mut d = gd_core::Document::new("画面", w, h, None);
    d.next_id = 100;
    let a = gd_core::Asset { name: "絵".into(), width: w, height: h, origin: [0, 0], source: None, cut: None, warp: None, pixels: Arc::new(p.into_raw()) };
    d.assets.insert(50, Arc::new(a));
    d.screens[0].layers = vec![gd_core::Layer::new(3, gd_core::Content::Image { asset: 50, nine: None })];
    s.open("絵", d);
    s.run(Cmd::Fit);
    s.press("画像処理");
    s.steps(4);
    s.shot("メニュー");
    s.press("線");
    s.steps(4);
    s.shot("小メニュー");
    s.key(Modifiers::NONE, Key::Escape);
    for (k, n) in [(FinishKind::Clean, "ごみ"), (FinishKind::Thresh, "二値化"), (FinishKind::Curve, "曲線"), (FinishKind::Water, "にじみ"), (FinishKind::Shift, "色ずれ")]
    {
        s.run(Cmd::Finish(k));
        s.wait("描く", |_| true);
        s.steps(10);
        s.shot(n);
    }
    s.run(Cmd::Resample);
    s.steps(4);
    s.shot("画素数");
    s.key(Modifiers::NONE, Key::Escape);
    s.run(Cmd::Straighten);
    s.steps(4);
    s.app().turn(4.0, true);
    s.steps(4);
    s.shot("傾き");
    let mut b = Begin::new(gd_core::work::Kind::Process);
    b.files = vec![PathBuf::from(std::env::var_os("GD_PIC").unwrap())];
    s.app().begin_work(&b);
    s.steps(30);
    s.wait("保存", |a| a.jobs.saving == 0);
    s.shot("案内");
    s.run(Cmd::Finish(FinishKind::Thresh));
    s.press("影のある紙");
    s.app().heed_all(vec![gd_app::hub::Act::Go(2)]);
    s.steps(10);
    s.shot("前と後");
    s.run(Cmd::Undo);
    s.run(Cmd::Undo);
    s.app().heed_all(vec![gd_app::hub::Act::Go(1)]);
    s.run(Cmd::Finish(FinishKind::Clean));
    s.run(Cmd::Finish(FinishKind::Thresh));
    s.press("影のある紙");
    s.press("画像処理");
    s.h.get_by_label("線").hover();
    s.steps(30);
    s.h.get_by_label_contains("線を太く").hover();
    s.steps(60);
    s.shot("重ねた見本");
    s.key(Modifiers::NONE, Key::Escape);
    s.run(Cmd::Book(gd_app::library::Page::Finish));
    s.steps(60);
    s.shot("見本帳");
}

/// 見本帳の「飾り」から置いて、作り直す。
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_with_decor() {
    let Some((mut s, _d)) = begin(vec2(1440.0, 900.0), "decor") else { return };
    let mut d = gd_core::Document::new("飾り", 1280, 800, Some(gd_core::Color::hex(0x24344f)));
    d.next_id = 50;
    s.open("飾り", d);
    s.app().color = gd_core::Color::hex(0xffc857);
    s.app().color2 = gd_core::Color::hex(0xf26a8d);
    s.app().toggle_book(Some(gd_app::library::Page::Deco));
    s.shot("ページ");
    s.tap("塗りと線をずらす");
    s.shot("ずらす");
    s.tap("飾り 破片");
    s.shot("散らす");
    s.tap("並べ直す");
    s.app().tabs[0].select(vec![]);
    s.tap("飾り メモ（画びょう）");
    s.shot("貼り紙");
    s.app().tabs[0].select(vec![]);
    s.app().book.as_mut().unwrap().query = "れる".into();
    s.tap("飾り 垂れるしぶき");
    s.shot("しぶき");
    s.app().tabs[0].select(vec![]);
    s.app().book.as_mut().unwrap().query = "輪".into();
    s.tap("飾り 縫い目の輪");
    s.app().book = None;
    s.shot("点線");
}

/// UI素材を、部品ごとに作る。
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_with_pieces() {
    use gd_app::hub::{Act, Place};
    let Some((mut s, data)) = begin(vec2(1440.0, 900.0), "pieces") else { return };
    s.app().set.work_dir = Some(data.path().join("作業"));
    s.app().set.coach = Place::Side;
    s.press("UI素材を作る");
    s.shot("始め方");
    s.press("この設定で始める");
    s.wait("保存", |a| a.jobs.saving == 0);
    s.shot("ボタン");
    for k in ["枠・窓", "模様", "ゲージ", "アイコン", "ドット絵"] {
        s.press("＋ 部品を足す");
        if k == "枠・窓" {
            s.shot("足す");
        }
        s.press(&format!("足す {k}"));
        s.shot(k.split('・').next().unwrap());
    }
    s.press("部品 pattern_1");
    s.app().heed_all(vec![Act::Next, Act::Next]);
    s.shot("つなぎ目");
    s.press("ひと揃いで見る");
    s.shot("ひと揃い");
    s.press("部品 ボタン1");
    s.press("この見た目を、ほかにも使う");
    s.shot("見た目を写す");
    s.press("見た目を写す 枠・窓1");
    s.press("部品 枠・窓1");
    let id = s.doc().screens[1].layers[0].id;
    s.tab().select(vec![id]);
    s.shot("写した枠");
    s.press("スマホ・タブレット・PCで見る");
    s.shot("機器");
    s.press("部品 ドット絵1");
    s.app().color = gd_core::Color::hex(0xd94a4a);
    for (y, x0, x1) in [(8, 8, 12), (8, 18, 22), (9, 6, 14), (9, 16, 24), (10, 5, 25), (11, 5, 25), (12, 6, 24), (13, 7, 23), (14, 9, 21), (15, 11, 19), (16, 13, 17)] {
        let o = s.doc().screens.iter().find(|s| s.name == "ドット絵1").unwrap().origin() - s.doc().screens[0].origin();
        s.drag([x0 as f64 + 0.5 + o.x, y as f64 + 0.5 + o.y], [x1 as f64 + 0.5 + o.x, y as f64 + 0.5 + o.y]);
    }
    s.shot("ドット絵を描く");
    s.press("まとめて書き出す…");
    s.steps(60);
    s.shot("書き出し");
}

/// 枠から飛び出す絵と、すりガラス。
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_with_glass_and_pop() {
    use gd_app::hub::{Begin, Place};
    use gd_core::{work::Kind, *};
    let Some((mut s, data)) = begin(vec2(1440.0, 900.0), "glass") else { return };
    s.app().set.work_dir = Some(data.path().join("作業"));
    s.app().set.coach = Place::Side;
    let mut b = Begin::new(Kind::Parts);
    b.pick = 6;
    s.app().begin_work(&b);
    s.wait("保存", |a| a.jobs.saving == 0);
    let at = data.path().join("人.png");
    art(&at, [0, 0, 0, 0]);
    let (px, w, h) = {
        let i = image::open(&at).unwrap().to_rgba8();
        (i.as_raw().clone(), i.width(), i.height())
    };
    let mut ids = [0; 2];
    s.tab().edit("x", None, |d| {
        let a = d.new_id();
        d.assets.insert(a, Arc::new(Asset { name: "人".into(), width: w, height: h, origin: [0, 0], source: None, cut: None, warp: None, pixels: Arc::new(px) }));
        let (sw, sh) = (d.screens[0].width as f64, d.screens[0].height as f64);
        let k = sh * 0.75 / h as f64;
        let frame = Shape { w: sw * 0.35, h: sh * 0.5, radius: 24.0, fill: Fill::grad(Color::hex(0xffd36b), Color::hex(0xff8a5c)), ..Default::default() };
        let frame = Layer { xf: Xf::at(sw * 0.08, sh * 0.35), ..Layer::new(d.new_id(), Content::Shape(frame)) };
        let p = Layer { xf: Xf { sx: k, sy: k, ..Xf::at(sw * 0.08, sh * 0.12) }, clip: true, ..Layer::new(d.new_id(), Content::Image { asset: a, nine: None }) };
        ids[0] = d.new_id();
        let f = Folder { part: Some(Part { slot: true, ..Default::default() }), ..Folder::new(vec![frame, p]) };
        d.screens[0].layers.push(Layer::new(ids[0], Content::Folder(f)));
        ids[1] = d.new_id();
        let g = Shape { w: sw * 0.5, h: sh * 0.3, radius: 24.0, fill: Fill::Solid(Color::WHITE), ..Default::default() };
        d.screens[0].layers.push(Layer { xf: Xf::at(sw * 0.3, sh * 0.5), ..Layer::new(ids[1], Content::Shape(g)) });
    });
    s.tab().select(vec![ids[0]]);
    s.press("飛び出す側 上");
    s.press("選んでいない時を白黒にする");
    s.shot("飛び出す");
    s.tab().select(vec![ids[1]]);
    s.press("すりガラスにする");
    s.shot("すりガラス");
}

/// 絵とロゴを棚から置いて、雰囲気を足し、点検して、年賀状にする
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_to_finish() {
    use gd_app::{commands::Cmd, hub::Place, library::Page};
    use gd_core::work::{Kind, Work};
    use gd_io::workspace;
    let Some((mut s, data)) = begin(vec2(1440.0, 860.0), "完成") else { return };
    let base = data.path().join("作業");
    for (kind, name, file) in [(Kind::Process, "新年の絵", "人物.png"), (Kind::Logo, "題字", "ロゴ.png")] {
        let mut w = Work::new(kind, name);
        let dir = workspace::create(&base, name, &mut w).unwrap();
        let mut d = gd_core::Document::new("", 900, 1200, None);
        d.screens[0].layers =
            if kind == Kind::Logo { vec![text(1, 120.0, 400.0, 300.0, "迎春")] } else { gd_app::templates::stand_in(&mut d, 900.0, 1200.0).into_iter().collect() };
        let c = gd_render::Renderer::new(Arc::new(Fonts::system())).scenes(&d).remove(0);
        gd_io::write_png(&dir.join(workspace::OUTPUTS).join(file), 900, 1200, &c.flatten()).unwrap();
    }
    s.app().set.work_dir = Some(base.clone());
    s.app().set.coach = Place::Side;
    s.steps(3);
    s.tap("完成品に仕上げる");
    s.shot("始め方");
    s.tap("同人誌の表紙");
    s.tap("裏表紙と背も続ける");
    s.shot("表紙の形");
    s.tap("年賀状");
    s.tap("この設定で始める");
    s.wait("保存", |a| a.jobs.saving == 0 && a.jobs.busy == 0);
    s.shot("年賀状");
    s.tap("素材の棚を開く");
    s.wait("見本", |a| a.jobs.busy == 0);
    s.shot("素材の棚");
    s.tap("素材 人物");
    s.wait("配置", |a| a.jobs.busy == 0 && !a.tabs[a.cur].doc.assets.is_empty());
    s.shot("棚から置いた");
    s.app().toggle_book(Some(Page::Mood));
    s.shot("雰囲気");
    s.app().book.as_mut().unwrap().query = "桜ふぶき".into();
    s.tap("雰囲気 桜ふぶき");
    s.shot("桜ふぶき");
    s.say();
    s.app().book = None;
    s.app().toast = None;
    s.tab().select(vec![]);
    s.run(Cmd::Check);
    s.shot("点検");
    s.app().check = None;
    s.run(Cmd::Refit);
    s.tap("縦長の投稿");
    s.tap("横長");
    s.shot("別の大きさ");
    s.tap("2つの画面を作る");
    s.shot("並べ直した");
    let font = Fonts::system().default_family().to_owned();
    let d = gd_app::templates::Cover { full: true, spine: 9.0, ..Default::default() }.build(&font);
    s.open("表紙", d);
    s.shot("表紙の続き");
}

/// 手順に沿って、文字を線で組み、面で塗り分け、荒らして、書き出す手前まで
#[test]
#[ignore = "人が見るための絵を作る"]
fn walk_to_logo() {
    use gd_app::{commands::Cmd, hub::Place, library::Page};
    let Some((mut s, data)) = begin(vec2(1440.0, 860.0), "ロゴ") else { return };
    s.app().set.work_dir = Some(data.path().join("作業"));
    s.app().set.coach = Place::Side;
    s.steps(3);
    s.tap("ロゴを作る");
    s.tap("この設定で始める");
    s.wait("保存", |a| a.jobs.saving == 0 && a.jobs.busy == 0);
    let mut id = None;
    s.doc().screens[0].layers.iter().for_each(|l| l.visit(&mut |l| id = id.or(matches!(l.content, gd_core::Content::Text(_)).then_some(l.id))));
    s.tab().select(vec![id.unwrap()]);
    s.shot("文字");
    s.run(Cmd::NextStep);
    s.tab().select(vec![id.unwrap()]);
    s.run(Cmd::Bones);
    s.shot("線で組む");
    s.run(Cmd::Bones);
    s.run(Cmd::NextStep);
    s.tab().select(vec![id.unwrap()]);
    s.run(Cmd::Facets);
    s.shot("面で塗り分ける");
    s.tap("テープを重ねる");
    s.shot("テープ");
    s.run(Cmd::Undo);
    s.run(Cmd::Facets);
    s.run(Cmd::Inline);
    s.shot("内側の線");
    s.run(Cmd::Inline);
    s.run(Cmd::Rough);
    s.tap("印刷のかすれ");
    s.shot("かすれ");
    s.say();
    s.run(Cmd::Rough);
    s.app().toggle_book(Some(Page::Style));
    s.app().book.as_mut().unwrap().query = "ロゴ".into();
    s.shot("見本帳");
    // 説明書の絵
    s.app().book = None;
    s.app().toast = None;
    s.tab().edit("", None, |d| {
        d.screens[0].background = Some(gd_core::Color::hex(0xefeae0));
        let l = d.layer_mut(id.unwrap()).unwrap();
        let gd_core::Content::Text(t) = &mut l.content else { return };
        (t.text, t.weight, t.size) = ("月夜の将棋".into(), 700, 260.0);
        (l.xf.x, l.xf.y) = (150.0, 240.0);
    });
    let n = gd_core::STYLES.iter().position(|x| x.name == "折り紙").unwrap();
    s.run(Cmd::Style(n));
    s.run(Cmd::Fit);
    // 付けて外すと、欄が見える所まで送られる
    s.run(Cmd::Inline);
    s.run(Cmd::Inline);
    s.steps(3);
    s.app().toast = None;
    s.shot("折り紙");
}

/// 動くイベントCGの画面を、手順ごとに撮る。
#[test]
#[ignore]
fn walk_with_an_event_picture() {
    use gd_app::{
        cg::{Frames, LAYERS, MOVE, OUT, Pick, Trace},
        commands::Cmd,
        hub::{Act, Begin, Place},
    };
    let ready = |s: &mut Walk| {
        s.steps(3);
        s.wait("絵", |a| a.desk.as_ref().is_some_and(|d| d.settled()));
        // 画面の形を変えた後の、新しいコマを待つ
        for _ in 0..8 {
            std::thread::sleep(std::time::Duration::from_millis(40));
            s.steps(4);
        }
    };
    for (size, name) in [(vec2(1360.0, 860.0), "大"), (vec2(1024.0, 700.0), "小")] {
        let Some((mut s, data)) = begin(size, &format!("CG{name}")) else { return };
        s.app().set.work_dir = Some(data.path().join("作業"));
        s.app().set.coach = Place::Side;
        let mut b = Begin::new(gd_core::work::Kind::Scene);
        b.pick = 1;
        s.app().begin_work(&b);
        s.wait("保存", |a| a.jobs.saving == 0);
        s.steps(4);
        s.shot("始まり");
        let d = gd_core::vista();
        s.app().tabs[0].edit("", None, |x| *x = d);
        for i in [1, 3, 4, 5] {
            s.app().heed_all(vec![Act::Go(i)]);
            s.wait("絵", |a| a.desk.as_ref().is_some_and(|d| d.settled()));
            s.steps(25);
            s.shot(&format!("手順{i}"));
        }
        s.app().set.coach = Place::Off;
        s.app().desk.as_mut().unwrap().go(LAYERS);
        let id = s.app().tabs[0].doc.screens[0].layers[2].id;
        s.app().desk.as_mut().unwrap().pick = Pick::Plane(id);
        s.steps(25);
        s.shot("奥行き");
        s.app().desk.as_mut().unwrap().go(MOVE);
        for (p, n) in [(Pick::Sway(0), "揺れ"), (Pick::Fold(0), "目")] {
            s.app().desk.as_mut().unwrap().choose(p);
            ready(&mut s);
            s.shot(n);
        }
        s.app().desk.as_mut().unwrap().choose(Pick::None);
        s.app().desk.as_mut().unwrap().trace = Trace::Eye;
        s.steps(6);
        s.shot("なぞる");
        s.run(Cmd::Scene);
        s.run(Cmd::Scene);
        for (f, shape, n) in [(Frames::Shot, 0, "カメラの枠"), (Frames::Shape, 2, "スマホの枠"), (Frames::Off, 2, "スマホ")] {
            let d = s.app().desk.as_mut().unwrap();
            (d.frames, d.shape) = (f, shape);
            ready(&mut s);
            s.shot(n);
        }
        s.app().set.for_web = false;
        s.app().desk.as_mut().unwrap().go(OUT);
        ready(&mut s);
        s.shot("動画");
    }
}
