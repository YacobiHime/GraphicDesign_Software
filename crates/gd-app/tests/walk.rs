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
