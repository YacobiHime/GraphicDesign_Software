//! UI素材を、部品ごとに作って書き出す検査。

mod common;

use std::{fs, path::Path};

use common::*;
use egui_kittest::kittest::Queryable;
use gd_app::{
    Dialog,
    commands::Cmd,
    hub::{Act, Begin, Place},
    state::Tool,
};
use gd_core::{
    kurbo::Point,
    work::{Kind, PieceKind},
    *,
};
use gd_io::workspace::OUTPUTS;

fn window(base: &Path, pick: usize) -> Window {
    let mut s = start(None);
    s.app().set.work_dir = Some(base.into());
    s.app().set.coach = Place::Side;
    let mut b = Begin::new(Kind::Parts);
    b.pick = pick;
    s.app().begin_work(&b);
    settle(&mut s);
    s
}
fn settle(s: &mut Window) {
    s.wait("保存", |a| a.jobs.saving == 0 && a.jobs.busy == 0);
}
fn step(s: &mut Window) -> usize {
    s.app().job().unwrap().1.step
}
fn files(at: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(at).map_or(vec![], |d| d.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect());
    v.sort();
    v
}
fn here(s: &mut Window) -> PieceKind {
    s.app().piece_kind().unwrap()
}

#[test]
fn every_piece_keeps_its_own_step_and_is_exported_alone() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 0);
    let dir = t.path().join("ボタン");
    assert_eq!((here(&mut s), step(&mut s), s.tab().solo), (PieceKind::Button, 1, true));
    s.press("次へ：見た目");
    s.press("飛ばす");
    assert_eq!(step(&mut s), 3);

    // 模様を足すと、模様だけが大きく見え、進み具合は初めからになる
    s.press("＋ 部品を足す");
    s.press("足す 模様");
    assert_eq!((here(&mut s), step(&mut s)), (PieceKind::Pattern, 1));
    assert_eq!(s.tab().shown().count(), 1);
    assert!(s.h.query_all_by_label("状態と伸縮").next().is_none());
    s.app().heed_all(vec![Act::Next, Act::Next]);
    s.steps(2);
    s.h.get_by_label("手順4 つなぎ目（今ここ）");
    assert!(s.tab().seam);
    s.press("部品 ボタン1");
    assert_eq!((here(&mut s), step(&mut s), s.tab().seam), (PieceKind::Button, 3, false));

    // 1つだけ書き出す
    s.press("書き出す ボタン1");
    assert!(matches!(&s.app().dialog, Some(Dialog::Export(e)) if e.game && e.only.is_some()));
    assert!(s.h.query_by_label("素材 btn").is_some() && s.h.query_by_label("素材 pattern_1").is_none());
    s.press("CSSを付ける（Webゲーム用）");
    s.press("8枚を書き出す");
    settle(&mut s);
    let out = files(&dir.join(OUTPUTS).join("ボタン_素材"));
    assert!(out.iter().any(|f| f == "btn_normal.png") && out.iter().any(|f| f == "ui.css"), "{out:?}");
    assert!(!out.iter().any(|f| f.starts_with("pattern")), "{out:?}");

    // まとめて書き出す
    s.press("まとめて書き出す…");
    s.h.get_by_label("素材 pattern_1");
    s.press("10枚を書き出す");
    settle(&mut s);
    assert!(files(&dir.join(OUTPUTS).join("ボタン_素材")).iter().any(|f| f == "pattern_1@2x.png"));

    // 閉じて開くと、同じ部品の同じ手順に戻る
    s.press("部品 pattern_1");
    s.run(Cmd::Save);
    settle(&mut s);
    s.app().drop_tab(0);
    s.app().coach.works.clear();
    s.app().resume(&dir);
    s.wait("読み込み", |a| !a.tabs.is_empty());
    assert_eq!((here(&mut s), step(&mut s), s.tab().solo), (PieceKind::Pattern, 3, true));
    s.press("ひと揃いで見る");
    assert_eq!(s.tab().shown().count(), 2);
    // ひと揃いの時も、一覧の部品を押すと選べる
    s.press("部品 ボタン1");
    assert_eq!((here(&mut s), step(&mut s), s.tab().solo), (PieceKind::Button, 3, false));
}

#[test]
fn every_kind_starts_ready_to_export() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 0);
    for k in PieceKind::ALL.into_iter().skip(1) {
        s.run(Cmd::AddPiece(k));
        assert_eq!(here(&mut s), k);
        let id = s.tab().screen;
        if k == PieceKind::Dots {
            // まだ描いていない紙では、次へ進まない
            s.app().heed_all(vec![Act::Next]);
            assert_eq!(step(&mut s), 1);
            continue;
        }
        let items = s.app().game_items(&[]);
        let it = items.iter().find(|i| i.screen == id).unwrap_or_else(|| panic!("{k:?}"));
        assert!(it.name.starts_with(k.stem()), "{}", it.name);
        // 始まりの形が、紙からはみ出して切れていない
        let (doc, fonts) = (s.doc().clone(), test_fonts());
        let (p, nine) = gd_export::render(&doc, it.id, &it.states, &fonts).unwrap();
        let screen = doc.screen(id).unwrap();
        assert!(p.width <= screen.width && p.height <= screen.height, "{k:?} {}×{}", p.width, p.height);
        assert_eq!(nine.is_some(), k == PieceKind::Frame);
    }
    // 隠れている部品には、触れない
    let (a, b) = (s.doc().screens[0].clone(), s.tab().screen);
    assert!(a.id != b);
    let p = a.rect().center();
    assert!(s.tab().screen_at(p).is_none() && s.tab().hit(p).is_none() && s.tab().color_at(p).is_none());
}

#[test]
fn a_loose_piece_becomes_one_material() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 6);
    assert_eq!(here(&mut s), PieceKind::Set);
    let id = s.tab().screen;
    s.app().export_piece(id);
    assert!(s.app().dialog.is_none(), "空の部品は書き出せない");
    s.tab().edit("x", None, |d| {
        for i in 0..2 {
            let l = d.new_id();
            d.screens[0].layers.push(Layer { xf: Xf::at(40.0 * i as f64, 20.0), ..Layer::new(l, Content::Shape(Shape { w: 90.0, h: 60.0, ..Default::default() })) });
        }
    });
    s.app().export_piece(id);
    s.steps(2);
    s.h.get_by_label("素材 ui");
    assert_eq!(s.doc().screens[0].layers.len(), 1);
    s.app().dialog = None;
    s.run(Cmd::Undo);
    assert_eq!(s.doc().screens[0].layers.len(), 2);
}

#[test]
fn a_tile_and_a_picture_become_patterns() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 6);
    let mut id = 0;
    s.tab().edit("x", None, |d| {
        id = d.new_id();
        let fill = Fill::Pattern { tile: Tile::Hemp, a: Color::hex(0x335577), b: Color::WHITE, size: 48.0, angle: 30.0 };
        d.screens[0].layers.push(Layer::new(id, Content::Shape(Shape { w: 300.0, h: 200.0, fill, ..Default::default() })));
    });
    s.tab().select(vec![id]);
    s.run(Cmd::TilePiece);
    assert_eq!((here(&mut s), s.tab().seam), (PieceKind::Pattern, true));
    let screen = s.tab().screen;
    let item = s.app().game_items(&[]).into_iter().find(|i| i.id == screen).unwrap();
    let (doc, fonts) = (s.doc().clone(), test_fonts());
    let p = gd_export::render(&doc, item.id, &item.states, &fonts).unwrap().0;
    // 端の色の変わり方が、中と同じくらいに収まる
    let at = |x: u32, y: u32| p.pixels[((y * p.width + x) * 4) as usize] as i32;
    let jump = |a: u32, b: u32| (0..p.height).map(|y| (at(a, y) - at(b, y)).abs()).sum::<i32>();
    let most = (1..p.width).map(|x| jump(x - 1, x)).max().unwrap();
    assert!(jump(p.width - 1, 0) <= most, "{} {most}", jump(p.width - 1, 0));

    // 端を重ねると、1枚の絵になって小さくなる。元に戻せる
    let before = s.doc().clone();
    s.run(Cmd::Seamless);
    let now = s.doc().screen(screen).unwrap().clone();
    assert!(now.width < p.width && matches!(now.layers[..], [Layer { content: Content::Image { .. }, .. }]));
    s.run(Cmd::Undo);
    assert_eq!(*s.doc(), before);
}

fn dots(s: &mut Window) -> Cells<4> {
    let id = s.tab().screen;
    match &s.doc().screen(id).unwrap().layers[0].content {
        Content::Paint { px } => (**px).clone(),
        c => panic!("{c:?}"),
    }
}

#[test]
fn dots_are_placed_one_cell_at_a_time() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 5);
    assert_eq!((here(&mut s), s.app().tool), (PieceKind::Dots, Tool::Brush));
    let red = Color::hex(0xff0000);
    s.app().color = red;
    s.steps(3);
    // 1ますが、窓の中で十分に大きい
    let v = s.tab().view;
    assert!(v.zoom / v.ppp >= 12.0, "{}", v.zoom);
    s.click(4.7, 6.2);
    let px = dots(&mut s);
    assert_eq!((px.get(4, 6), px.get(5, 6), px.get(4, 5)), (red.0, [0; 4], [0; 4]));
    // 引いた線は、濃さが半端なますを作らない。離れたますも出さない
    s.drag([10.5, 10.5], [25.5, 15.5]);
    let px = dots(&mut s);
    let on: Vec<(i32, i32)> = (0..32 * 32).map(|i| (i % 32, i / 32)).filter(|p| px.get(p.0, p.1)[3] > 0).collect();
    assert_eq!(on.len(), 17, "{on:?}");
    assert!(on.iter().all(|p| px.get(p.0, p.1) == red.0));
    // 囲んだ中だけを塗る。消しゴムは透明に戻す
    for (a, b) in [([2.5, 20.5], [8.5, 20.5]), ([8.5, 20.5], [8.5, 26.5]), ([8.5, 26.5], [2.5, 26.5]), ([2.5, 26.5], [2.5, 20.5])] {
        s.drag(a, b);
    }
    s.app().color = Color::hex(0x00aa00);
    s.run(Cmd::Tool(Tool::Fill));
    s.click(5.5, 23.5);
    let px = dots(&mut s);
    assert_eq!((px.get(3, 21), px.get(7, 25), px.get(8, 23), px.get(9, 23)), ([0, 170, 0, 255], [0, 170, 0, 255], red.0, [0; 4]));
    s.run(Cmd::Tool(Tool::Eraser));
    s.app().set.dot_size = 2;
    s.click(6.0, 24.0);
    let px = dots(&mut s);
    assert_eq!((px.get(5, 23)[3], px.get(6, 24)[3], px.get(4, 23)[3], px.get(7, 24)[3]), (0, 0, 255, 255));
    for _ in 0..8 {
        s.run(Cmd::Undo);
    }
    assert!(dots(&mut s).get(4, 6)[3] == 0);

    // 4倍に書き出しても、ますの角がはっきりしている
    (0..8).for_each(|_| s.run(Cmd::Redo));
    let (id, doc) = (s.tab().screen, s.doc().clone());
    let it = s.app().game_items(&[]).into_iter().find(|i| i.screen == id).unwrap();
    // 余白も残るので、並べた時に大きさがそろう
    let p = gd_export::render(&doc, it.id, &it.states, &test_fonts()).unwrap().0;
    assert_eq!((p.width, p.height, p.pixels[(21 * 32 + 3) * 4 + 1]), (32, 32, 170));
    let mut big = doc.clone();
    big.scale(4.0);
    let p = gd_export::render(&big, it.id, &it.states, &test_fonts()).unwrap().0;
    assert!(p.pixels.chunks_exact(4).all(|c| c[3] == 0 || c[3] == 255));
}

#[test]
fn a_picture_comes_out_of_its_frame_and_turns_grey() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 6);
    let (mut slot, mut pic) = (0, 0);
    s.tab().edit("x", None, |d| {
        let frame = Layer { xf: Xf::at(100.0, 200.0), ..shape(d.new_id(), 0.0, 0.0, 100.0, 100.0, 0xeeeeee) };
        let a = d.new_id();
        d.assets.insert(
            a,
            std::sync::Arc::new(Asset {
                name: "猫".into(),
                width: 80,
                height: 180,
                origin: [0, 0],
                source: None,
                cut: None,
                warp: None,
                pixels: std::sync::Arc::new([200, 40, 40, 255].repeat(80 * 180)),
            }),
        );
        pic = d.new_id();
        let p = Layer { xf: Xf::at(110.0, 110.0), ..Layer::new(pic, Content::Image { asset: a, nine: None }) };
        slot = d.new_id();
        let f = Folder { part: Some(Part { slot: true, ..Default::default() }), ..Folder::new(vec![frame, p]) };
        d.screens[0].layers.push(Layer { clip: false, ..Layer::new(slot, Content::Folder(f)) });
        d.layer_mut(pic).unwrap().clip = true;
    });
    s.tab().select(vec![slot]);
    s.steps(3);
    let at = |s: &mut Window, x: f64, y: f64| {
        s.tab().refresh();
        let o = s.doc().screens[0].origin();
        s.tab().color_at(Point::new(x, y) + o)
    };
    assert!(at(&mut s, 150.0, 150.0).is_none());
    s.press("飛び出す側 上");
    assert!(at(&mut s, 150.0, 150.0).is_some(), "上だけは枠の外も見える");
    assert!(at(&mut s, 150.0, 295.0).is_some() && at(&mut s, 105.0, 150.0).is_none());
    s.press("選んでいない時を白黒にする");
    s.steps(2);
    let off = s.doc().layer(slot).unwrap().part().unwrap().states.unwrap().off;
    assert_eq!(off.adjust.saturation, 0.0);
    s.tab().edit("x", None, |d| d.layer_mut(slot).unwrap().part_mut().unwrap().state = State::Off);
    let c = at(&mut s, 150.0, 250.0).unwrap();
    assert!(c.0[0].abs_diff(c.0[1]) < 3 && c.0[1].abs_diff(c.0[2]) < 3, "{c:?}");
}

#[test]
fn glass_is_set_from_the_panel() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 6);
    let mut id = 0;
    s.tab().edit("x", None, |d| {
        id = d.new_id();
        d.screens[0].layers.push(shape(id, 20.0, 20.0, 200.0, 120.0, 0xffffff));
    });
    s.tab().select(vec![id]);
    s.press("すりガラスにする");
    let l = s.doc().layer(id).unwrap().clone();
    assert!(l.effects.glass == Some(16.0) && l.fill < 0.5);
    s.press("すりガラスにする");
    let l = s.doc().layer(id).unwrap().clone();
    assert!(l.effects.glass.is_none() && l.fill == 1.0);
}

#[test]
fn devices_follow_the_pieces() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 0);
    for k in [PieceKind::Frame, PieceKind::Pattern, PieceKind::Gauge, PieceKind::Icon] {
        s.run(Cmd::AddPiece(k));
    }
    let n = s.doc().screens.len();
    s.press("スマホ・タブレット・PCで見る");
    assert_eq!(s.doc().screens.len(), n + 3);
    let sizes: Vec<(u32, u32)> = s.doc().screens[n..].iter().map(|s| (s.width, s.height)).collect();
    assert_eq!(sizes, [(390, 844), (820, 1180), (1440, 900)]);
    assert!(!s.tab().solo);
    for d in s.doc().screens[n..].to_vec() {
        assert_eq!(d.layers.len(), 5, "{}", d.name);
        for l in &d.layers[1..] {
            let b = s.tab().bounds(l.id).unwrap();
            assert!(b.x0 >= d.rect().x0 && b.x1 <= d.rect().x1 && b.y1 <= d.rect().y1, "{} {b:?}", d.name);
        }
    }
    // 素材には、機器の画面の物が混ざらない
    assert_eq!(s.app().game_items(&[]).len(), 5);
    // ボタンの色を変えると、3つの画面も変わる。枠の長さは画面ごとのまま
    let look = |s: &mut Window| -> Vec<String> {
        s.doc().screens[n..].iter().map(|d| d.layers.iter().filter(|l| l.part().is_some()).map(|l| format!("{:?}", l.children())).collect::<String>()).collect()
    };
    let old = look(&mut s);
    let button = s.doc().screens[0].layers[0].id;
    let inner = s.doc().layer(button).unwrap().children().iter().find(|l| matches!(l.content, Content::Shape(_))).unwrap().id;
    s.tab().edit("色", None, |d| *d.layer_mut(inner).and_then(Layer::fill_mut).unwrap() = Fill::Solid(Color::hex(0x12ab34)));
    let new = look(&mut s);
    assert!(old.iter().zip(&new).all(|(a, b)| a != b));
    // もう一度押しても、増えない。動かした場所も変わらない
    let moved = s.doc().screens[n].layers[2].id;
    s.tab().edit("動かす", None, |d| d.layer_mut(moved).unwrap().xf.y += 7.0);
    let before: Vec<(usize, Vec<Xf>)> = s.doc().screens[n..].iter().map(|d| (d.layers.len(), d.layers.iter().map(|l| l.xf).collect())).collect();
    s.run(Cmd::Devices);
    let after: Vec<(usize, Vec<Xf>)> = s.doc().screens[n..].iter().map(|d| (d.layers.len(), d.layers.iter().map(|l| l.xf).collect())).collect();
    assert_eq!(before, after);
    // 部品を押すと、部品だけを大きく見せる所へ戻る
    s.press("部品 ボタン1");
    assert!(s.tab().solo && s.tab().screen == s.doc().screens[0].id);
}

#[test]
fn a_small_piece_is_shown_sharply() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 0);
    s.steps(3);
    let k = s.tab().sharp_times();
    assert!(k > 1, "{k}");
    // 直すと、細かい絵も直る
    let a = s.tab().sharp_pixels().unwrap();
    let button = s.doc().screens[0].layers[0].id;
    s.tab().edit("x", None, |d| d.layer_mut(button).unwrap().opacity = 0.5);
    s.steps(2);
    assert!(a != s.tab().sharp_pixels().unwrap());
    s.run(Cmd::AddPiece(PieceKind::Dots));
    s.steps(2);
    assert_eq!(s.tab().sharp_times(), 1);
}

#[test]
fn a_look_is_given_to_another_piece() {
    let t = tempfile::tempdir().unwrap();
    let mut s = window(t.path(), 0);
    s.run(Cmd::AddPiece(PieceKind::Frame));
    s.run(Cmd::AddPiece(PieceKind::Pattern));
    // 模様からは写せない
    assert!(s.h.query_by_label("この見た目を、ほかにも使う").is_none());
    s.press("部品 ボタン1");
    let fills = |s: &mut Window, i: usize| {
        let mut v = vec![];
        s.doc().screens[i].layers[0].visit(&mut |l| {
            if let Content::Shape(x) = &l.content {
                v.push((x.w, x.h, x.fill));
            }
        });
        v.into_iter().max_by(|a, b| (a.0 * a.1).total_cmp(&(b.0 * b.1))).unwrap()
    };
    let (a, old) = (fills(&mut s, 0), fills(&mut s, 1));
    assert!(a.2 != old.2);
    s.press("この見た目を、ほかにも使う");
    s.press("見た目を写す 枠・窓1");
    let new = fills(&mut s, 1);
    assert_eq!((new.2, new.0, new.1), (a.2, old.0, old.1));
    s.run(Cmd::Undo);
    assert!(fills(&mut s, 1) == old);
    // ボタンの文字は、HTMLで出す方も選べる
    let id = s.doc().screens[0].layers[0].id;
    s.tab().select(vec![id]);
    s.press("画像には入れず、ゲームやページの側で文字を出します");
    assert!(s.doc().layer(id).unwrap().part().unwrap().no_text);
}
