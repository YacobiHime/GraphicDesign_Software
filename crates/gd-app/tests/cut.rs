//! 絵の背景や紙を透明にする操作の検査。

mod common;

use std::sync::Arc;

use common::*;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use gd_app::{commands::Cmd, state::Tool};
use gd_core::*;

/// 白い紙に描いた、黒い輪と、輪の中の赤い点。60×60。
fn drawing() -> Vec<u8> {
    (0..3600)
        .flat_map(|i| {
            let r = ((i % 60) as f64 + 0.5 - 30.0).hypot((i / 60) as f64 + 0.5 - 30.0);
            if (r - 20.0).abs() < 2.0 {
                [0, 0, 0, 255]
            } else if r < 5.0 {
                [255, 0, 0, 255]
            } else {
                [255; 4]
            }
        })
        .collect()
}
fn art() -> Asset {
    Asset { name: "絵".into(), width: 60, height: 60, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(drawing()) }
}
/// 青い板の上に、2倍の大きさで絵を置いた画面。
fn with_art() -> Document {
    let mut d = page(vec![shape(2, 0.0, 0.0, 800.0, 600.0, 0x0000ff)]);
    d.assets.insert(5, Arc::new(art()));
    let mut l = Layer::new(6, Content::Image { asset: 5, nine: None });
    l.xf = Xf { sx: 2.0, sy: 2.0, ..Xf::at(100.0, 100.0) };
    d.screens[0].layers.push(l);
    d
}
fn seen(s: &mut Window, x: f64, y: f64) -> [u8; 3] {
    let c = s.tab().color_at(kurbo::Point::new(x, y)).unwrap().0;
    [c[0], c[1], c[2]]
}
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255; 3];

#[test]
fn a_plain_back_is_cleared_and_restored() {
    let mut s = start(None);
    s.open("a", with_art());
    s.tab().select(vec![6]);
    s.press("背景を透明に");
    let all = |s: &mut Window| [(105.0, 105.0), (160.0, 140.0), (160.0, 160.0), (160.0, 120.0)].map(|(x, y)| seen(s, x, y));
    assert_eq!(all(&mut s), [BLUE, WHITE, [255, 0, 0], [0; 3]]);
    assert!(s.app().toast.as_ref().unwrap().text.contains("背景を透明にしました"));
    // 前の絵は、控えの中にだけ残る
    assert_eq!(s.doc().assets.len(), 1);
    s.run(Cmd::Undo);
    assert_eq!(all(&mut s)[0], WHITE);
    s.run(Cmd::Redo);

    // 囲まれた所も
    s.press("背景と同じ色の所を、全部消す");
    assert_eq!(all(&mut s), [BLUE, BLUE, [255, 0, 0], [0; 3]]);
    s.press("絵の外側から続いている所だけを消す");
    assert_eq!(all(&mut s)[1], WHITE);

    // クリックした所を消す
    s.press("クリックした所を消す");
    assert_eq!(s.app().spotting(), Some(6));
    s.click(160.0, 140.0);
    assert_eq!(all(&mut s), [BLUE, BLUE, [255, 0, 0], [0; 3]]);
    s.click(160.0, 160.0);
    assert_eq!(all(&mut s), [BLUE, BLUE, BLUE, [0; 3]]);
    s.click(160.0, 160.0);
    assert!(s.app().toast.as_ref().unwrap().text.contains("もう透明"));
    // 押しても、動いたり選び直したりしない
    assert_eq!((s.tab().sel.clone(), s.doc().layer(6).unwrap().xf.x), (vec![6], 100.0));
    s.run(Cmd::Undo);
    assert_eq!(all(&mut s)[2], [255, 0, 0]);
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!((s.app().spotting(), s.tab().sel.clone()), (None, vec![6]));
    s.press("クリックで消した所を戻す");
    assert_eq!(all(&mut s)[1], WHITE);
    s.press("元の絵に戻す");
    assert_eq!(all(&mut s), [WHITE, WHITE, [255, 0, 0], [0; 3]]);
    assert!(s.doc().assets.values().all(|a| a.cut.is_none()));
}

#[test]
fn only_the_clicked_place_goes() {
    let mut s = start(None);
    s.open("a", with_art());
    s.tab().select(vec![6]);
    s.press("クリックした所を消す");
    s.click(160.0, 140.0);
    assert_eq!((seen(&mut s, 105.0, 105.0), seen(&mut s, 160.0, 140.0)), (WHITE, BLUE));
    // 絵の外を押しても、何も変わらない。道具を替えると終わる
    s.click(500.0, 500.0);
    assert_eq!(s.app().spotting(), Some(6));
    s.app().set_tool(Tool::Text);
    s.steps(2);
    assert!(s.app().spotting().is_none() && s.app().spot.is_none());
    s.app().set_tool(Tool::Select);
    s.press("クリックで消した所を戻す");
    assert!(s.doc().assets.values().all(|a| a.cut.is_none()));
}

#[test]
fn lines_take_the_chosen_color() {
    let mut s = start(None);
    let mut d = with_art();
    // 赤い点のない、黒い線だけの絵
    let px: Vec<u8> = drawing().chunks_exact(4).flat_map(|c| if c[1] == 0 && c[0] == 255 { [255; 4] } else { [c[0], c[1], c[2], 255] }).collect();
    d.assets.insert(5, Arc::new(Asset { pixels: Arc::new(px), ..art() }));
    s.open("a", d);
    s.tab().select(vec![6]);
    let drawn_next = s.app().color;
    s.press("線だけを残す");
    let all = |s: &mut Window| [(105.0, 105.0), (160.0, 160.0), (160.0, 120.0)].map(|(x, y)| seen(s, x, y));
    assert_eq!(all(&mut s), [BLUE, BLUE, [0; 3]]);
    assert_eq!((s.app().color, s.app().line_color()), (drawn_next, Some(Color::BLACK)));
    s.h.get_by_label("選んだ絵の");
    // 色を選ぶと、線の色が変わる。続けて変えても、元に戻すのは1回
    for c in [0x00ff00, 0xffff00, 0xff8000] {
        s.app().apply_color(Color::hex(c));
    }
    assert_eq!(all(&mut s), [BLUE, BLUE, [255, 128, 0]]);
    assert_eq!(s.app().current_color(), Color::hex(0xff8000));
    s.run(Cmd::Undo);
    assert_eq!(all(&mut s)[2], [0; 3]);
    s.press("描いた時の色のままにする");
    assert_eq!((all(&mut s)[2], s.app().line_color()), ([0; 3], None));
    // 選び直すと、次に描く物の色に戻る
    s.tab().select(vec![]);
    assert_ne!(s.app().current_color(), Color::BLACK);
}

/// 大きい絵では、バーを離した時に1回だけ計算する。
#[test]
fn big_pictures_wait_for_the_release() {
    let mut s = start(None);
    let mut d = with_art();
    let (w, h) = (2400u32, 2000u32);
    let px: Vec<u8> = (0..w * h).flat_map(|i| if (i % w) / 100 == 5 { [0, 0, 0, 255] } else { [255; 4] }).collect();
    d.assets.insert(5, Arc::new(Asset { width: w, height: h, pixels: Arc::new(px), ..art() }));
    d.screens[0].layers[1].xf = Xf { sx: 0.2, sy: 0.2, ..Xf::default() };
    s.open("a", d);
    s.tab().select(vec![6]);
    s.run(Cmd::LineOnly);
    s.steps(2);
    let before = s.doc().assets.values().next().unwrap().clone();
    let r = s.h.get_by_label("線を濃くする").rect();
    s.h.event(eframe::egui::Event::PointerMoved(r.left_center() + eframe::egui::vec2(4.0, 0.0)));
    s.steps(1);
    s.button(r.left_center() + eframe::egui::vec2(4.0, 0.0), eframe::egui::PointerButton::Primary, true);
    s.h.event(eframe::egui::Event::PointerMoved(r.center()));
    s.steps(2);
    assert!(s.app().cut_wait.is_some() && Arc::ptr_eq(s.doc().assets.values().next().unwrap(), &before));
    let Some(Cut::Line { strong, .. }) = s.app().cut_now() else { panic!() };
    assert!(strong > 30.0);
    s.button(r.center(), eframe::egui::PointerButton::Primary, false);
    s.steps(2);
    assert!(s.app().cut_wait.is_none());
    let Some(Cut::Line { strong: now, .. }) = s.doc().assets.values().next().unwrap().cut.as_ref().map(|c| c.how.clone()) else { panic!() };
    assert_eq!(now, strong);
}

/// 同じ絵を使うほかのレイヤーは変えず、連動する写しは一緒に変える。枠の中の絵も相手にできる。
#[test]
fn copies_and_frames() {
    let mut s = start(None);
    s.open("a", with_art());
    s.tab().select(vec![6]);
    s.run(Cmd::Duplicate);
    let two = s.tab().sel[0];
    let at = |s: &mut Window, id: Id| {
        let d = s.doc();
        let Content::Image { asset, .. } = d.layer(id).unwrap().content else { panic!() };
        (asset, d.assets[&asset].cut.is_some())
    };
    assert_eq!(at(&mut s, 6).0, at(&mut s, two).0);
    s.run(Cmd::ClearBack);
    assert_eq!((at(&mut s, 6).1, at(&mut s, two).1, s.doc().assets.len()), (false, true, 2));

    // 部品にして連動させた写しは、中の絵も一緒に変わる
    s.tab().select(vec![6]);
    s.run(Cmd::MakePart);
    s.run(Cmd::LinkCopy);
    s.app().tabs[0].select(vec![6]);
    s.steps(2);
    for _ in 0..3 {
        s.run(Cmd::ClearBack);
        s.run(Cmd::Uncut);
    }
    s.run(Cmd::ClearBack);
    assert_eq!(out_of_step(&s.doc()), None);
    assert!(at(&mut s, 6).1);
    // 使わない絵が、たまっていかない
    assert_eq!(s.doc().assets.len(), 2);

    s.open("b", page(vec![shape(2, 100.0, 100.0, 200.0, 200.0, 0x0000ff)]));
    s.tab().select(vec![2]);
    s.run(Cmd::Slot);
    let slot = s.doc().slots(1)[0];
    s.app().put_in_slot(slot, art());
    s.tab().select(vec![slot]);
    s.steps(2);
    s.press("背景を透明にする");
    assert_eq!((seen(&mut s, 105.0, 105.0), seen(&mut s, 200.0, 200.0)), (BLUE, [255, 0, 0]));
    s.press("クリックした所を消す");
    s.click(200.0, 160.0);
    assert_eq!(seen(&mut s, 200.0, 160.0), BLUE);
}

/// 置いた時に、1色の背景なら案内する。もう透明なら、消さずに伝える。
#[test]
fn a_placed_picture_offers_to_clear_its_back() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("絵.png");
    gd_io::write_png(&file, 60, 60, &drawing()).unwrap();
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 0.0, 0.0, 800.0, 600.0, 0x0000ff)]));
    let how = s.app().how_to_place(false);
    s.app().read_files(vec![file.clone()], how);
    s.wait("読み込み", |a| !a.tabs[a.cur].doc.assets.is_empty());
    s.steps(2);
    assert_eq!(s.app().toast.as_ref().unwrap().action.as_ref().unwrap().1, Cmd::ClearBack);
    s.run(Cmd::ClearBack);
    let a = s.doc().assets.values().next().unwrap().clone();
    assert!(a.cut.is_some());
    // 描き直しても、背景は透明のまま
    let mut px = drawing();
    px[..4].copy_from_slice(&[255, 255, 254, 255]);
    gd_io::write_png(&file, 60, 60, &px).unwrap();
    s.app().reload_selected();
    s.wait("読み直し", |a| a.jobs.busy == 0);
    s.steps(2);
    let b = s.doc().assets.values().next().unwrap().clone();
    assert_eq!((b.raw()[2], b.pixels[3], b.cut.as_ref().map(|c| &c.how)), (254, 0, a.cut.as_ref().map(|c| &c.how)));

    // 透けている絵を貼り付けた時は、案内しない
    s.app().place_picture("b", None, 60, 60, a.pixels.clone());
    assert!(s.app().toast.as_ref().unwrap().action.is_none());
    s.run(Cmd::ClearBack);
    assert!(s.app().toast.as_ref().unwrap().text.contains("もう透明"));
    assert!(s.app().cut_now().is_none());
}

/// 線だけを残した絵に、クリックで消すやり方を重ねて、紙を戻してしまわない。
#[test]
fn clicking_does_not_undo_the_lines() {
    let mut s = start(None);
    s.open("a", with_art());
    s.tab().select(vec![6]);
    s.run(Cmd::LineOnly);
    let how = s.app().cut_now();
    assert!(!s.app().enabled(Cmd::CutSpot));
    s.run(Cmd::ClearBack);
    s.press("クリックした所を消す");
    assert!(s.app().spotting().is_some());
    // 元に戻して線だけの絵になったら、クリックで消すのも終わる
    s.run(Cmd::Undo);
    s.steps(2);
    assert!(s.app().spot.is_none());
    s.click(160.0, 120.0);
    assert_eq!(s.app().cut_now(), how);
}

/// クリックで消している途中で別の作品に移ったら、そちらの絵は消さない。
#[test]
fn clicking_ends_with_the_document() {
    let mut s = start(None);
    s.open("a", with_art());
    s.open("b", with_art());
    for i in [1, 0] {
        s.app().show_tab(i);
        s.tab().select(vec![6]);
    }
    s.press("クリックした所を消す");
    s.app().show_tab(1);
    s.click(160.0, 140.0);
    assert!(s.app().spotting().is_none() && s.app().tabs.iter().all(|t| t.doc.assets.values().all(|a| a.cut.is_none())));
}

/// 何枚か置いた時や、別の物を選んだ後でも、案内のボタンは違う絵に効かない。
#[test]
fn the_offer_is_about_its_own_picture() {
    let dir = tempfile::tempdir().unwrap();
    let (plain, photo) = (dir.path().join("1.png"), dir.path().join("2.png"));
    gd_io::write_png(&plain, 60, 60, &drawing()).unwrap();
    let px: Vec<u8> = (0..3600u32).flat_map(|i| [(i % 60 * 4) as u8, (i / 60 * 4) as u8, 90, 255]).collect();
    gd_io::write_png(&photo, 60, 60, &px).unwrap();
    let mut s = start(None);
    s.open("a", page(vec![shape(2, 0.0, 0.0, 800.0, 600.0, 0x0000ff)]));
    let place = |s: &mut Window, files: Vec<std::path::PathBuf>| {
        let n = s.doc().assets.len() + files.len();
        let how = s.app().how_to_place(false);
        s.app().read_files(files, how);
        s.wait("読み込み", |a| a.tabs[a.cur].doc.assets.len() == n);
        s.steps(2);
        s.app().toast.as_ref().and_then(|t| t.action.as_ref()).map(|a| a.1)
    };
    // 最後が写真なら、案内しない
    assert_eq!(place(&mut s, vec![plain.clone(), photo.clone()]), None);
    let other = s.tab().sel[0];
    assert_eq!(place(&mut s, vec![photo, plain]), Some(Cmd::ClearBack));
    let own = s.tab().sel[0];
    s.tab().select(vec![other]);
    s.steps(2);
    // 同じ名前のボタンが「プロパティ」にもあるので、案内の中の方を押す
    let toast = s.app().toast_box;
    let at = s.h.get_all_by_label("背景を透明にする").map(|n| n.rect().center()).find(|p| toast.contains(*p)).unwrap();
    s.click_at(at);
    s.steps(2);
    assert_eq!(s.tab().sel, [own]);
    let cut = |s: &mut Window, id: Id| {
        let d = s.doc();
        d.assets[&d.layer(id).unwrap().asset().unwrap()].cut.is_some()
    };
    assert_eq!((cut(&mut s, own), cut(&mut s, other)), (true, false));
}
