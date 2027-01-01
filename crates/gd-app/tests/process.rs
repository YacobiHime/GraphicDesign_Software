//! 画像処理の画面の検査：重ねる、見比べる、切り取る、画素数を変える、傾きを直す。
mod common;

use common::*;
use eframe::egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
use gd_app::{commands::Cmd, state::Tool};
use gd_core::*;

/// 左が赤、右が青の、4×2画素の絵を画面いっぱいに敷いた作品
fn dots() -> Document {
    let mut d = Document::new("画面", 4, 2, None);
    let px: Vec<u8> = (0..8).flat_map(|i| if i % 4 < 2 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
    d.next_id = 100;
    d.assets
        .insert(50, std::sync::Arc::new(Asset { name: "絵".into(), width: 4, height: 2, cut: None, warp: None, origin: [0, 0], source: None, pixels: std::sync::Arc::new(px) }));
    d.screens[0].layers = vec![Layer::new(3, Content::Image { asset: 50, nine: None })];
    d
}
fn seen(s: &mut Window, x: i32, y: i32) -> [u8; 4] {
    let t = s.tab();
    t.refresh();
    t.scene(t.screen).unwrap().pixel(x, y)
}
fn names(s: &mut Window) -> Vec<String> {
    let d = s.doc();
    d.screens[0].layers.iter().map(|l| d.layer_name(l)).collect()
}
fn size(s: &mut Window) -> [u32; 2] {
    let p = &s.doc().screens[0];
    [p.width, p.height]
}

#[test]
fn processes_stack_compare_reorder_and_come_off() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 0.0, 0.0, 400.0, 400.0, 0x404040)]));
    let plain = seen(&mut s, 100, 100);
    s.run(Cmd::Finish(FinishKind::Invert));
    s.run(Cmd::Finish(FinishKind::Thresh));
    assert_eq!(names(&mut s).len(), 3);
    let done = seen(&mut s, 100, 100);
    assert_eq!(done, [255, 255, 255, 255]);
    // 順番を変えると結果も変わる。元に戻すと戻る
    let list = names(&mut s);
    s.press(&format!("「{}」を先に掛ける", list[2]));
    assert_eq!(names(&mut s), [list[0].clone(), list[2].clone(), list[1].clone()]);
    s.key(CTRL, Key::Z);
    assert_eq!(seen(&mut s, 100, 100), done);
    // 見比べている間も、作品は変わらない
    let before = s.doc().clone();
    s.press("処理を掛ける前の絵");
    assert!(s.tab().bare);
    assert_eq!(seen(&mut s, 100, 100), plain);
    assert!(before == *s.doc());
    // 何か変えると、掛けた後の絵に戻る
    s.press(&format!("処理「{}」を掛ける", list[2]));
    assert!(!s.tab().bare);
    let only = seen(&mut s, 100, 100);
    assert!(only != done && only != plain, "{only:?}");
    for n in &list[1..] {
        s.press(&format!("「{n}」を外す"));
    }
    assert_eq!((names(&mut s).len(), seen(&mut s, 100, 100)), (1, plain));
}

#[test]
fn every_process_has_working_settings() {
    for k in FinishKind::ALL {
        let mut s = start(None);
        s.open("a", page(vec![shape(2, 100.0, 100.0, 200.0, 100.0, 0x3a6fd8)]));
        s.run(Cmd::Finish(k));
        let get = |s: &mut Window| s.tab().one().unwrap().finish().unwrap().clone();
        let first = get(&mut s);
        // 長い名前が欄を押し広げると、右端のボタンが隠れて押せなくなる
        s.steps(3);
        let name = {
            let d = s.doc();
            d.layer_name(d.screens[0].layers.last().unwrap())
        };
        let wide = s.h.ctx.content_rect().right() as f64;
        let x = s.h.get_by_label(&format!("「{name}」を外す")).accesskit_node().raw_bounds().unwrap();
        assert!(x.x1 < wide - 10.0, "{k:?}の欄が広がりすぎ：{x:?}");
        for (i, w) in k.ways().iter().enumerate().rev().filter(|_| k != FinishKind::Shift) {
            if get(&mut s).way as usize != i {
                s.press(w);
            }
            assert_eq!(get(&mut s).way as usize, i, "{k:?} {w}");
        }
        if k.has_seed() {
            let n = get(&mut s).seed;
            s.press("並びを変える");
            assert_ne!(get(&mut s).seed, n, "{k:?}");
        }
        if k == FinishKind::Shift {
            s.press("赤・緑・青を別々にずらす");
            let f = get(&mut s);
            assert!(f.way == 1 && f.moves[0] != f.moves[2]);
            s.press("画面の端ほど強くずらす");
            assert_eq!(get(&mut s).way, 0);
        }
        if k == FinishKind::Thresh {
            s.press("白い所を透明にする");
            assert!(matches!(get(&mut s).fill, Fill::Gradient { b, .. } if b.0[3] == 0));
        }
        if k == FinishKind::Dots {
            s.press("印刷の4色で刷る");
            assert!(get(&mut s).vary >= 0.5);
        }
        while s.doc().screens[0].layers.len() > 1 && get(&mut s) != first {
            s.key(CTRL, Key::Z);
        }
        assert!(get(&mut s) == first, "{k:?}");
    }
}

#[test]
fn cropping_keeps_the_inside_where_it_was() {
    let mut s = start(None);
    let mut d = page(vec![shape(2, 100.0, 100.0, 200.0, 100.0, 0x3a6fd8)]);
    d.screens[0].guides.x.push(150.0);
    s.open("a", d);
    s.run(Cmd::Finish(FinishKind::Rays));
    let was = s.tab().one().unwrap().finish().unwrap().at;
    let full = size(&mut s).map(f64::from);
    // 囲む前に押すと、囲む道具に替わるだけ
    s.run(Cmd::Crop);
    assert_eq!((s.app().tool, size(&mut s)), (Tool::Region, full.map(|v| v as u32)));
    s.drag([90.0, 80.0], [290.0, 180.0]);
    assert!(s.tab().region.is_some());
    s.press("画像を切り取る");
    assert_eq!(size(&mut s), [200, 100]);
    let d = s.doc();
    assert_eq!((d.layer(2).unwrap().xf.x, d.layer(2).unwrap().xf.y, d.screens[0].guides.x[0]), (10.0, 20.0, 60.0));
    // 光の中心は、絵の同じ所に残る
    let f = d.screens[0].layers[1].finish().unwrap();
    assert!((f.at[0] * 200.0 + 90.0 - was[0] * full[0]).abs() < 1e-6 && (f.at[1] * 100.0 + 80.0 - was[1] * full[1]).abs() < 1e-6);
    s.key(CTRL, Key::Z);
    assert_eq!(size(&mut s), full.map(|v| v as u32));
}

#[test]
fn pixels_stay_square_or_become_smooth() {
    let mut s = start(None);
    for sharp in [true, false] {
        s.open("a", dots());
        s.run(Cmd::Resample);
        s.press("4倍");
        if sharp {
            s.press("ドット絵向き。画素の形を保つ");
        }
        s.press("この大きさにする");
        assert_eq!(size(&mut s), [16, 8]);
        let mid: Vec<_> = (6..10).map(|x| seen(&mut s, x, 4)).collect();
        let pure = mid.iter().all(|p| *p == [255, 0, 0, 255] || *p == [0, 0, 255, 255]);
        assert_eq!(pure, sharp, "{mid:?}");
        assert_eq!((seen(&mut s, 1, 4), seen(&mut s, 14, 4)), ([255, 0, 0, 255], [0, 0, 255, 255]));
        s.key(CTRL, Key::Z);
        assert!(s.doc().screens == dots().screens);
    }
}

#[test]
fn tilting_leaves_no_gap_and_starts_from_the_original() {
    let mut s = start(None);
    s.open("a", page(vec![]));
    let [w, h] = size(&mut s);
    s.tab().doc.screens[0].layers.push(shape(2, 0.0, 0.0, w as f64, h as f64, 0x3a6fd8));
    s.tab().doc.screens[0].background = None;
    let first = s.doc().clone();
    s.run(Cmd::Straighten);
    s.steps(2);
    let corners = |s: &mut Window| [(1, 1), (w as i32 - 2, 1), (1, h as i32 - 2), (w as i32 - 2, h as i32 - 2)].map(|(x, y)| seen(s, x, y)[3]);
    for deg in [3.0, -12.5, 40.0, 7.0] {
        s.app().turn(deg, true);
        assert_eq!(corners(&mut s), [255; 4], "{deg}度で余白が出た");
    }
    s.app().turn(7.0, false);
    assert!(corners(&mut s).contains(&0));
    // 何度動かしても、始めの絵から計算する
    s.app().turn(0.0, true);
    assert!(s.doc().screens[0].layers == first.screens[0].layers);
    s.app().turn(5.0, true);
    s.steps(2);
    s.press("これで決める");
    s.key(CTRL, Key::Z);
    assert!(*s.doc() == first);
}

#[test]
fn a_lone_picture_needs_no_picking() {
    let mut s = start(None);
    s.open("a", dots());
    s.run(Cmd::Finish(FinishKind::Shift));
    // 処理を選んだままでも、1枚だけの絵には直接掛けられる
    assert!(s.app().enabled(Cmd::LineOnly));
    s.run(Cmd::LineOnly);
    assert_eq!(s.tab().sel, [3]);
    assert!(s.app().cut_now().is_some());
}

#[test]
fn the_guide_shows_before_and_after() {
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 100.0, 100.0, 200.0, 100.0, 0x3a6fd8)]));
    s.app().set.coach = gd_app::hub::Place::Side;
    s.run(Cmd::Coach);
    s.run(Cmd::Finish(FinishKind::Mono));
    s.steps(3);
    s.h.get_by_label("掛ける前の見本");
    s.h.get_by_label("掛けた後の見本");
    s.h.get_by_label(gd_app::lessons::about(FinishKind::Mono).0);
    s.tab().select(vec![2]);
    s.steps(3);
    assert!(s.h.query_by_label("掛ける前の見本").is_none());
}
