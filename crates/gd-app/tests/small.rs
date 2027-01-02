//! 小さい窓でも、全部の道具とボタンに手が届くか。

mod common;

use common::*;
use eframe::egui::Rect;
use egui_kittest::{Harness, kittest::Queryable};
use gd_app::{App, batch::From, commands::Cmd, state::Tool};
use gd_core::*;

/// 許している最小の大きさと、拡大率150%のノートPC、1366×768で125%。
const SIZES: [[f32; 2]; 3] = [[900.0, 560.0], [1280.0, 640.0], [1093.0, 570.0]];

fn small(size: [f32; 2]) -> Window {
    let h = Harness::builder().with_size(size).with_step_dt(1.0 / 60.0).allow_missing_glyphs().with_accessibility_check(false).build_eframe(|cc| {
        let mut a = App::new(cc, test_fonts(), None, vec![]);
        a.headless = true;
        a
    });
    let mut s = Window { h, mods: Default::default() };
    s.steps(3);
    s
}
impl Window {
    fn screen(&self) -> Rect {
        self.h.ctx.content_rect()
    }
    fn place(&self, name: &str) -> Rect {
        self.h.get_all_by_label(name).next().unwrap_or_else(|| panic!("「{name}」がない")).rect()
    }
    fn shown(&self, name: &str) {
        let (r, all) = (self.place(name), self.screen());
        assert!(all.expand(1.0).contains_rect(r), "{all:?}の窓で、「{name}」がはみ出している：{r:?}");
    }
}
fn ticket() -> Document {
    page(vec![])
}

#[test]
fn every_tool_is_within_reach() {
    for size in SIZES {
        for labels in [true, false] {
            let mut s = small(size);
            s.app().set.labels = labels;
            s.open("絵", ticket());
            let mut low = 0.0;
            for name in ["選択", "範囲選択", "変形", "ブラシ", "消しゴム", "スポイト", "画面", "表示移動"] {
                let r = s.h.get_all_by_label(name).map(|n| n.rect()).find(|r| r.left() < 20.0 && r.top() > 80.0).unwrap_or_else(|| panic!("{name}がない"));
                assert!(s.screen().contains_rect(r) && r.top() >= low, "{size:?} {name} {r:?}");
                low = r.bottom();
            }
            let at = s.h.get_all_by_label("表示移動").next().unwrap().rect().center();
            s.click_at(at);
            assert_eq!(s.app().tool, Tool::Hand);
        }
    }
}

#[test]
fn the_top_bar_does_not_overlap() {
    for size in SIZES {
        let mut s = small(size);
        s.open("絵", ticket());
        let (find, save, out) = (s.place("機能を探す"), s.place("保存"), s.place("書き出し"));
        assert!(find.right() <= save.left() && save.right() <= out.left() && out.right() <= size[0], "{find:?} {save:?} {out:?}");
    }
}

#[test]
fn dialogs_keep_their_buttons_in_sight() {
    for size in SIZES {
        let mut s = small(size);
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<_> = (0..12)
            .map(|i| {
                let p = dir.path().join(format!("{i}.png"));
                gd_io::write_png(&p, 8, 8, &[200; 256]).unwrap();
                p
            })
            .collect();
        s.app().open_batch(From::Stock(3));
        if let Some(gd_app::Dialog::Batch(b)) = &mut s.app().dialog {
            b.files = files;
        }
        s.steps(4);
        s.shown("閉じる");
        s.shown("12枚を加工して書き出す");
        s.press("12枚を加工して書き出す");
        s.wait("加工", |a| matches!(&a.dialog, Some(gd_app::Dialog::Batch(b)) if b.done.is_some()));
        s.steps(3);
        s.shown("閉じる");
        s.shown("上書きして12枚を加工して書き出す");
        s.shown("フォルダを開く");
        s.app().dialog = None;

        s.run(Cmd::New);
        s.steps(3);
        s.shown("閉じる");
        for name in ["幅", "高さ"] {
            s.shown(name);
        }
        s.shown("この大きさで作る");
        s.app().dialog = None;

        s.run(Cmd::Practice);
        s.run(Cmd::ExportGame);
        s.steps(6);
        s.shown("閉じる");
        s.shown("24枚を書き出す");
        s.app().dialog = None;
        for c in [Cmd::Settings, Cmd::Keys, Cmd::Find, Cmd::Inspect, Cmd::Licenses] {
            s.run(c);
            s.steps(3);
            s.shown("閉じる");
            s.app().dialog = None;
            s.steps(2);
        }
    }
}

/// 上のバーに入りきらない時は、矢印で送って最後まで使える。
#[test]
fn the_option_bar_can_be_moved() {
    let mut s = small(SIZES[0]);
    let mut d = page(vec![]);
    let id = d.new_id();
    d.screens[0].layers = vec![shape(id, 100.0, 100.0, 200.0, 200.0, 0x3366cc)];
    s.open("絵", d);
    s.tab().select(vec![id]);
    s.run(Cmd::Tool(Tool::Warp));
    s.app().set.warp.way = gd_app::warp::Way::Rub;
    s.steps(4);
    assert!(s.h.query_by_label("続きの項目を見る").is_some(), "続きがあるのに、矢印がない");
    for _ in 0..4 {
        if s.h.query_by_label("続きの項目を見る").is_some() {
            s.press("続きの項目を見る");
            s.steps(30);
        }
    }
    assert!(s.h.query_by_label("続きの項目を見る").is_none());
    s.shown("画面の端は動かさない");
    s.press("前の項目を見る");
}

/// プロパティとレイヤーの境目を引くと、広さが変わり、ダブルクリックで戻る。
#[test]
fn the_side_can_be_divided_by_hand() {
    let mut s = small(SIZES[1]);
    s.open("絵", ticket());
    let name = "プロパティとレイヤーの境目";
    let from = s.place(name).center();
    s.drag_at(from, from + eframe::egui::vec2(0.0, 30.0));
    s.steps(3);
    let now = s.place(name).center();
    assert!((now.y - from.y - 30.0).abs() < 8.0, "{from:?} {now:?}");
    assert!(s.app().set.layers_part.is_some());
}

/// 動く立ち絵を始めた時、絵がなくても試せることが、どの大きさの窓でもすぐ見える。
#[test]
fn the_sample_figure_is_offered_at_once() {
    for size in SIZES {
        let mut s = small(size);
        let dir = tempfile::tempdir().unwrap();
        s.app().set.work_dir = Some(dir.path().into());
        s.run(Cmd::Home);
        s.steps(3);
        s.press("動く立ち絵を作る");
        s.press("これから描く");
        s.shown("この設定で始める");
        s.press("この設定で始める");
        s.steps(5);
        s.shown("見本の人で試す");
        s.press("見本の人で試す");
        s.steps(3);
        assert!(s.app().stage.is_some() && !s.tab().doc.screens[0].layers.is_empty());
    }
}

/// 動くイベントCGも、絵がなくても試せて、次へ進むボタンがいつでも見える。
#[test]
fn the_sample_picture_is_offered_at_once() {
    for size in SIZES {
        let mut s = small(size);
        let dir = tempfile::tempdir().unwrap();
        s.app().set.work_dir = Some(dir.path().into());
        s.run(Cmd::Home);
        s.steps(3);
        s.press("動くイベントCGを作る");
        s.press("これから描く");
        s.shown("この設定で始める");
        s.press("この設定で始める");
        s.steps(5);
        s.shown("見本の絵で試す");
        s.press("見本の絵で試す");
        s.wait("絵の準備", |a| a.desk.as_ref().is_some_and(|d| d.settled()));
        for step in gd_app::cg::LAYERS..=gd_app::cg::OUT {
            s.app().desk.as_mut().unwrap().go(step);
            s.steps(4);
            s.shown("止める");
            if step == gd_app::cg::OUT {
                s.shown("Webのゲーム用に書き出す");
            }
        }
    }
}

#[test]
fn a_work_can_be_started_and_followed() {
    use gd_app::hub::{Begin, Place};
    use gd_core::work::Kind;
    for size in SIZES {
        let dir = tempfile::tempdir().unwrap();
        let mut s = small(size);
        s.app().set.work_dir = Some(dir.path().into());
        s.app().set.coach = Place::Side;
        for k in Kind::ALL.into_iter().filter(|k| k.planned().is_none()) {
            s.app().home = true;
            s.app().dialog = Some(gd_app::Dialog::Begin(Begin::new(k)));
            s.steps(4);
            let b = s.h.get_by_label("この設定で始める");
            b.scroll_to_me();
            s.steps(20);
            s.shown("この設定で始める");
            s.app().dialog = None;
            s.steps(2);
        }
        s.app().begin_work(&Begin::new(Kind::Logo));
        s.wait("保存", |a| a.jobs.saving == 0);
        for n in ["戻る", "飛ばす", "次へ：形", "書き出し", "ほかの道具も出す"] {
            s.shown(n);
        }
        // 案内の中で、ボタンが重ならない
        assert!(s.place("飛ばす").right() < s.place("次へ：形").left());
    }
}
