//! 部品・ボタン・9スライス・素材の書き出しを、画面の操作で確かめる。

mod common;

use common::*;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use gd_app::commands::Cmd;
use gd_core::{kurbo::Rect, *};

const NONE: Modifiers = Modifiers::NONE;
const PICK: Modifiers = Modifiers { shift: true, ..CTRL };

fn round(l: Layer, r: f64) -> Layer {
    let mut l = l;
    if let Content::Shape(s) = &mut l.content {
        s.radius = r;
    }
    l
}
/// 図形1つから、画面の操作だけでボタンを作る
fn with_button() -> (Window, Id) {
    let mut s = start(None);
    s.open("ui", page(vec![shape(2, 500.0, 50.0, 100.0, 100.0, 0x00aa00), round(shape(3, 100.0, 100.0, 200.0, 60.0, 0x3050d0), 20.0)]));
    s.click(120.0, 130.0);
    s.press("文字を入れてボタンにする");
    s.key(Modifiers::NONE, Key::Escape);
    let id = s.tab().sel[0];
    (s, id)
}
fn part(s: &mut Window, id: Id) -> Part {
    s.doc().layer(id).unwrap().part().unwrap().clone()
}
fn color(s: &mut Window, x: f64, y: f64) -> [u8; 4] {
    s.tab().refresh();
    s.tab().scenes[0].1.pixel(x as i32, y as i32)
}

#[test]
fn a_shape_becomes_a_button_with_four_states() {
    let (mut s, id) = with_button();
    let l = s.doc().layer(id).unwrap().clone();
    assert_eq!((l.children().len(), l.export.as_deref()), (2, Some("btn_1")));
    assert_eq!(s.doc().layer_name(&l), "ボタン「ボタン」");
    // 文字は、図形の真ん中に入る
    let text = l.children()[1].id;
    let b = s.tab().bounds(text).unwrap();
    assert!((b.center().x - 200.0).abs() < 1.0 && (b.center().y - 130.0).abs() < 1.0, "{b:?}");
    assert_eq!(part(&mut s, id).states.unwrap().press.dy, 4.0);

    // 状態を押すと、その見た目になる
    let base = color(&mut s, 110.0, 130.0);
    assert_eq!(base, [0x30, 0x50, 0xd0, 255]);
    s.press("押した時");
    let press = color(&mut s, 110.0, 130.0);
    assert!(press[2] < base[2] - 20, "{press:?}");
    assert_eq!(color(&mut s, 200.0, 162.0)[..3], color(&mut s, 200.0, 158.0)[..3]);
    s.press("使えない時");
    let off = color(&mut s, 110.0, 130.0);
    assert!(off[0].abs_diff(off[2]) < 6, "{off:?}");
    // 状態の見た目を変えるのは、元に戻せる。見る状態の切り替えは、元に戻す対象にしない
    s.press("通常");
    s.run(Cmd::Undo);
    assert!(s.doc().layer(id).is_none(), "ボタンにする前に戻る");
    s.run(Cmd::Redo);
    assert!(part(&mut s, id).states.is_some());
}

/// ボタンを作ると、そのまま文字を打てる。終わると、ボタンを選んだ状態に戻る。
#[test]
fn a_new_button_takes_its_words_at_once() {
    let mut s = start(None);
    s.open("ui", page(vec![shape(3, 100.0, 100.0, 200.0, 60.0, 0x3050d0)]));
    s.click(120.0, 130.0);
    s.press("文字を入れてボタンにする");
    s.ime(&["つづ"], "つづき");
    s.key(Modifiers::NONE, Key::Escape);
    assert_eq!(s.texts(), ["つづき"]);
    let id = s.tab().sel[0];
    assert!(s.doc().is_part(id) && s.tab().inside.is_none());
    // 続けて複製できる
    s.key(CTRL, Key::J);
    assert_eq!(s.texts(), ["つづき", "つづき"]);
    for _ in 0..3 {
        s.run(Cmd::Undo);
    }
    assert!(s.doc().layer(id).is_none(), "ボタンにする前に戻る");
}

#[test]
fn a_part_is_picked_as_one_and_opened_by_double_click() {
    let (mut s, id) = with_button();
    let (back, label) = {
        let l = s.doc().layer(id).unwrap();
        (l.children()[0].id, l.children()[1].id)
    };
    s.click(550.0, 100.0);
    assert_eq!((s.tab().sel.clone(), s.tab().inside), (vec![2], None));
    // 文字の上を押しても、部品が選ばれて一緒に動く
    s.drag([200.0, 130.0], [240.0, 200.0]);
    assert_eq!(s.tab().sel, [id]);
    assert_eq!(s.tab().bounds(back).unwrap(), Rect::new(140.0, 170.0, 340.0, 230.0));

    // 端をダブルクリックすると、中へ入って、押した物が選ばれる
    s.double(150.0, 200.0);
    assert_eq!((s.tab().inside, s.tab().sel.clone()), (Some(id), vec![back]));
    s.h.get_by_label_contains("終わる（Esc）");
    s.click(240.0, 200.0);
    assert_eq!(s.tab().sel, [label]);
    // 中で描いた物は、部品に入る
    s.key(NONE, Key::U);
    s.drag([150.0, 180.0], [165.0, 195.0]);
    assert_eq!(s.doc().layer(id).unwrap().children().len(), 3);
    s.key(NONE, Key::Escape);
    assert_eq!((s.tab().inside, s.tab().sel.clone()), (None, vec![id]));
    s.key(NONE, Key::Escape);
    assert!(s.tab().sel.is_empty());

    // 文字のダブルクリックは、すぐに打ち始める
    s.double(240.0, 200.0);
    assert!(s.tab().typing.is_some());
    s.ime(&[], "はじめる");
    s.key(NONE, Key::Escape);
    assert_eq!(s.texts(), ["はじめる"]);
    // 外にある物を押すと、出てそれを選ぶ
    s.click(550.0, 100.0);
    assert_eq!((s.tab().inside, s.tab().sel.clone()), (None, vec![2]));

    // sai2と同じキーで、中の物を直接選べる
    s.hold(PICK);
    s.click(240.0, 200.0);
    s.hold(NONE);
    assert_eq!((s.tab().inside, s.tab().sel.clone()), (Some(id), vec![label]));
}

#[test]
fn a_band_and_select_all_take_parts_whole() {
    let (mut s, id) = with_button();
    s.key(NONE, Key::Escape);
    s.drag([60.0, 60.0], [150.0, 120.0]);
    assert_eq!(s.tab().sel, [id]);
    s.run(Cmd::SelectAll);
    assert_eq!(s.tab().sel, [2, id]);
    s.run(Cmd::MakePart);
    let outer = s.tab().sel[0];
    assert_eq!(s.doc().screens[0].layers.len(), 1);
    // 入れ子の部品は、1段ずつ入って1段ずつ出る
    s.double(120.0, 130.0);
    assert_eq!((s.tab().inside, s.tab().sel.clone()), (Some(outer), vec![id]));
    s.double(120.0, 130.0);
    assert_eq!(s.tab().inside, Some(id));
    s.key(NONE, Key::Escape);
    assert_eq!((s.tab().inside, s.tab().sel.clone()), (Some(outer), vec![id]));
    s.key(NONE, Key::Escape);
    assert_eq!((s.tab().inside, s.tab().sel.clone()), (None, vec![outer]));
    s.run(Cmd::Ungroup);
    assert_eq!(s.doc().screens[0].layers.len(), 2);

    // 部品にするのをやり直したら、中身ではなく部品が選ばれる
    s.run(Cmd::SelectAll);
    s.run(Cmd::MakePart);
    s.run(Cmd::Undo);
    s.run(Cmd::SelectAll);
    s.run(Cmd::Redo);
    let whole = s.doc().screens[0].layers[0].id;
    assert_eq!((s.tab().inside, s.tab().sel.clone()), (None, vec![whole]));
}

#[test]
fn nine_slice_keeps_the_corners() {
    let (mut s, id) = with_button();
    s.press("伸ばせるようにする");
    let p = part(&mut s, id);
    let n = p.slice.unwrap();
    // 角の丸み20が入る幅で始まる。文字があるので、素材には文字を入れない
    assert!((20.0..29.0).contains(&n.left) && n.left == n.right && p.no_text, "{p:?}");
    s.h.get_by_label("伸ばした見本");
    // 右の辺を引くと、角の丸みはそのままで横に伸びる
    s.drag([300.0, 130.0], [420.0, 130.0]);
    let back = s.doc().layer(id).unwrap().children()[0].clone();
    let label = s.doc().layer(id).unwrap().children()[1].id;
    let Content::Shape(q) = &back.content else { panic!() };
    assert_eq!((q.w, q.h, q.radius), (320.0, 60.0, 20.0));
    assert!((s.tab().bounds(label).unwrap().center().x - 260.0).abs() < 1.5);
    // 緑の線を引くと、伸ばさない範囲が変わる
    let x = 100.0 + n.left;
    s.drag([x, 112.0], [x + 30.0, 112.0]);
    assert_eq!(part(&mut s, id).slice.unwrap().left, n.left + 30.0);
    assert_eq!(s.tab().bounds(id).unwrap().x0, 100.0);
    s.run(Cmd::Undo);
    s.run(Cmd::Undo);
    let Content::Shape(q) = &s.doc().layer(id).unwrap().children()[0].content else { panic!() };
    assert_eq!(q.w, 200.0);
}

#[test]
fn materials_are_written_for_the_game() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, id) = with_button();
    s.click(550.0, 100.0);
    s.press("ゲームの素材にする");
    assert_eq!(s.doc().layer(2).unwrap().export.as_deref(), Some("image_1"));
    // 同じ名前は付けられない
    s.h.get_by(|n| n.role() == eframe::egui::accesskit::Role::TextInput && n.value().as_deref() == Some("image_1")).click();
    s.steps(2);
    s.key(CTRL, Key::A);
    s.h.event(eframe::egui::Event::Text("BTN_1".into()));
    s.key(NONE, Key::Enter);
    assert_eq!(s.doc().layer(2).unwrap().export.as_deref(), Some("BTN_2"));

    s.app().set_game_dir(dir.path().join("ui"));
    s.run(Cmd::Export);
    s.wait("見本", |a| matches!(&a.dialog, Some(gd_app::Dialog::Export(e)) if e.game && e.pics.len() == 2));
    // 一覧の大きさは、書き出される画像と同じ
    let shown = |s: &mut Window| match &s.app().dialog {
        Some(gd_app::Dialog::Export(e)) => e.pics[&id].as_ref().unwrap().size,
        _ => panic!("書き出しの窓がない"),
    };
    assert_eq!(shown(&mut s), [200, 64]);
    s.press("ボタンの状態ごとに分ける");
    s.wait("見本", |a| matches!(&a.dialog, Some(gd_app::Dialog::Export(e)) if e.pics.len() == 2));
    assert_eq!(shown(&mut s), [200, 60]);
    s.press("ボタンの状態ごとに分ける");
    s.press("10枚を書き出す");
    let json = dir.path().join("ui/layout.json");
    s.wait("書き出し", |_| json.exists());
    let l: serde_json::Value = serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
    let images = l["images"].as_array().unwrap();
    assert_eq!(images.len(), 5);
    assert_eq!((images[0]["name"].as_str(), images[0]["position"][0].as_i64()), (Some("BTN_2"), Some(500)));
    let press = images.iter().find(|i| i["state"] == "press").unwrap();
    // どの状態も同じ大きさ。押した時に沈む4画素を含む
    assert_eq!((press["size"][0].as_i64(), press["size"][1].as_i64()), (Some(200), Some(64)));
    assert_eq!(press["files"]["2x"], "btn_1_press@2x.png");
    assert!(dir.path().join("ui/btn_1_press@2x.png").exists());
    assert_eq!(s.doc().layer(id).unwrap().export.as_deref(), Some("btn_1"));
    // 一部だけを、1枚にまとめて書き出す
    s.app().dialog = None;
    s.app().set.game.atlas = true;
    s.app().export_game(&[2]);
    s.wait("まとめ", |_| dir.path().join("ui/ui_atlas@2x.png").exists());
}

#[test]
fn screens_line_up_and_layers_move_between_them() {
    let (mut s, id) = with_button();
    s.key(NONE, Key::Escape);
    s.run(Cmd::DuplicateScreen);
    s.steps(3);
    let (names, copy) = {
        let d = s.doc();
        (d.marked().iter().map(|(_, l)| l.export.clone().unwrap()).collect::<Vec<_>>(), d.screens[1].id)
    };
    assert_eq!(names, ["btn_1", "btn_2"]);
    assert_eq!(s.doc().screens[1].pos, [880, 0]);
    // 画面の道具で引くと、中身ごと動く。近い画面の端にぴたっと合う
    s.key(NONE, Key::A);
    s.drag([1200.0, 300.0], [1160.0, 302.0]);
    assert_eq!(s.doc().screens[1].pos, [840, 0]);
    s.key(NONE, Key::V);
    // となりの画面へ引いた物は、その画面の物になる
    s.drag([120.0, 130.0], [1000.0, 400.0]);
    let p = s.doc().place(id).unwrap();
    assert_eq!((p.screen, p.parent), (copy, None));
    let b = s.tab().bounds(id).unwrap();
    assert!((b.x0 - 980.0).abs() < 8.0 && (b.y0 - 370.0).abs() < 8.0, "{b:?}");
    s.run(Cmd::Undo);
    assert_ne!(s.doc().place(id).unwrap().screen, copy);
}

/// どんな順番で操作しても、落ちたり、元に戻せなくなったりしない。
#[test]
fn any_order_of_operations_holds_together() {
    use Cmd::*;
    use gd_app::state::Tool as Kind;
    let list = [
        MakePart,
        MakeButton,
        DropStates,
        SetState(State::Hover),
        SetState(State::Press),
        SetState(State::Off),
        SetState(State::Normal),
        EnterPart,
        LeavePart,
        Slice,
        MarkExport,
        DuplicateScreen,
        Duplicate,
        Group,
        Ungroup,
        Delete,
        Undo,
        Undo,
        Redo,
        SelectAll,
        Deselect,
        Forward,
        Back,
        Clip,
        Visible,
        Lock,
        FlipH,
        Copy,
        Paste,
        DeleteScreen,
        Tool(Kind::Region),
        Tool(Kind::Pen),
        Tool(Kind::Brush),
        Tool(Kind::Eraser),
        RegionKeep,
        RegionCut,
        RegionSplit,
        Restore,
        RestoreBit,
        Blur,
        Line,
        TurnNode,
        DropNode,
        GoOn,
        LinkCopy,
        LinkCopy,
        LinkSame,
        Unlink,
    ];
    // `GD_SEEDS=100..160`のようにすると、ほかの並びも試せる
    let seeds = std::env::var("GD_SEEDS").ok().and_then(|v| v.split_once("..").map(|(a, b)| a.parse().unwrap()..b.parse().unwrap())).unwrap_or(1..9u64);
    for seed in seeds {
        let mut s = start(None);
        s.open("ui", page(vec![shape(2, 100.0, 100.0, 200.0, 60.0, 0x3050d0), text(3, 420.0, 120.0, 40.0, "はじめる"), shape(4, 300.0, 300.0, 120.0, 120.0, 0xd05030)]));
        let first = s.doc().clone();
        let mut r = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut log = vec![];
        let mut next = |n: u64| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r >> 20) % n
        };
        for _ in 0..90 {
            let (x, y) = (next(760) as f64 + 20.0, next(560) as f64 + 20.0);
            // 道具の途中の動きも、確かめる
            if next(3) == 0 {
                let c = [Tool(Kind::Region), Tool(Kind::Pen), Tool(Kind::Brush), Tool(Kind::Eraser)][next(4) as usize];
                log.push(format!("{c:?}"));
                s.run(c);
                s.app().set.region_shape = next(3) as usize;
            }
            match next(10) {
                0..=4 => {
                    let c = list[next(list.len() as u64) as usize];
                    log.push(format!("{c:?}"));
                    s.run(c);
                }
                5 => {
                    log.push(format!("click {x} {y}"));
                    s.click(x, y);
                }
                6 => {
                    log.push(format!("double {x} {y}"));
                    s.double(x, y);
                }
                7 => {
                    let to = [next(760) as f64 + 20.0, next(560) as f64 + 20.0];
                    log.push(format!("drag {x} {y} {to:?}"));
                    s.drag([x, y], to);
                }
                8 => {
                    let k = [Key::Backspace, Key::Enter, Key::Delete][next(3) as usize];
                    log.push(format!("{k:?}"));
                    s.key(NONE, k);
                }
                _ => {
                    log.push("esc".into());
                    s.key(NONE, Key::Escape);
                }
            }
            s.app().dialog = None;
            let t = s.tab();
            let ids: Vec<Id> = {
                let mut v = vec![];
                t.doc.screens.iter().for_each(|s| s.layers.iter().for_each(|l| l.visit(&mut |l| v.push(l.id))));
                v
            };
            let mut one = ids.clone();
            one.sort_unstable();
            one.dedup();
            assert_eq!(one.len(), ids.len(), "同じ番号が2つある: {seed} {log:?}");
            assert!(t.sel.iter().all(|i| ids.contains(i)), "ない物を選んでいる: {seed} {log:?}");
            assert!(t.inside.is_none_or(|i| t.doc.is_part(i)), "ない部品の中にいる: {seed} {log:?}");
            assert!(t.sel.iter().all(|&i| t.doc.part_around(i) == t.inside), "選んだ物が今の部品の中にない: {seed} {log:?} {:?} {:?}", t.sel, t.inside);
            let mut names: Vec<String> = t.doc.marked().iter().map(|(_, l)| l.export.clone().unwrap().to_lowercase()).collect();
            let n = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), n, "素材の名前が重なった: {seed} {log:?}");
            assert!(!t.doc.screens.is_empty());
            assert_eq!(out_of_step(&t.doc), None, "連動する写しが食い違う: {seed} {log:?}");
        }
        let doc = s.doc().clone();
        for n in 0..doc.screens.len() {
            let (psd, svg) = same_elsewhere(&doc, n);
            if std::env::var_os("GD_SEEDS").is_some() {
                println!("{seed} 画面{n} PSD {psd:.3} SVG {svg:.3}");
            }
            assert!(psd < 0.6, "PSDのレイヤーを重ね直すと違う: {psd:.3} {seed} {log:?}");
            assert!(svg < 2.5, "SVGの見た目が違う: {svg:.3} {seed} {log:?}");
        }
        for _ in 0..200 {
            s.run(Undo);
        }
        s.tab().tidy();
        assert_eq!(s.doc().screens, first.screens, "全部戻すと、最初と同じになる: {seed} {log:?}");
    }
}

/// PSDとSVGにして、ほかの部品で描き直した時の、画面との差の平均。
fn same_elsewhere(doc: &Document, screen: usize) -> (f64, f64) {
    let fonts = test_fonts();
    let ours = gd_render::Renderer::new(fonts.clone()).scenes(doc).remove(screen);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.psd");
    std::fs::write(&path, gd_export::psd(doc, screen, &fonts).unwrap()).unwrap();
    let f = gd_io::open_psd(&path).unwrap();
    assert_eq!(f.merged.as_ref().unwrap().pixels.len(), ours.flatten().len());
    let psd = f.check(&fonts).map_or(0.0, |c| c.mean as f64);

    let s = gd_export::svg(doc, screen, &fonts).unwrap();
    let t = resvg::usvg::Tree::from_str(&s.text, &Default::default(), &Default::default()).unwrap();
    let mut p = resvg::tiny_skia::Pixmap::new(ours.width, ours.height).unwrap();
    resvg::render(&t, Default::default(), &mut p.as_mut());
    let on = |c: u8, a: u8| (c as i32 * a as i32 + 255 * (255 - a as i32)) / 255;
    let sum: i64 = p
        .pixels()
        .iter()
        .zip(ours.flatten().chunks_exact(4))
        .map(|(a, b)| {
            let a = a.demultiply();
            [(a.red(), b[0]), (a.green(), b[1]), (a.blue(), b[2])].map(|(x, y)| (on(x, a.alpha()) - on(y, b[3])).abs()).into_iter().max().unwrap() as i64
        })
        .sum();
    (psd, sum as f64 / (ours.width * ours.height) as f64)
}
