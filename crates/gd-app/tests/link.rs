//! 連動する部品を、画面の操作で確かめる。

mod common;

use common::*;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use gd_app::commands::Cmd;
use gd_core::{kurbo::Rect, *};

const NONE: Modifiers = Modifiers::NONE;

/// 1つのボタンと、画面の操作で置いた、連動する写し
fn two() -> (Window, Id, Id) {
    let mut s = start(None);
    s.open("ui", page(vec![shape(3, 100.0, 100.0, 200.0, 60.0, 0x3050d0)]));
    s.click(120.0, 130.0);
    s.press("文字を入れてボタンにする");
    s.key(Modifiers::NONE, Key::Escape);
    let a = s.tab().sel[0];
    s.press("連動する写しを置く");
    let b = s.tab().sel[0];
    assert_ne!(a, b);
    (s, a, b)
}
fn kid(s: &mut Window, part: Id, n: usize) -> Layer {
    s.doc().layer(part).unwrap().children()[n].clone()
}
fn color(s: &mut Window, x: f64, y: f64) -> [u8; 4] {
    s.tab().refresh();
    s.tab().scenes[0].1.pixel(x as i32, y as i32)
}

#[test]
fn one_change_reaches_every_copy() {
    let (mut s, a, b) = two();
    // 下に空きがあるので、重ならずに下へ置かれる
    assert_eq!(s.tab().bounds(b).unwrap(), Rect::new(100.0, 176.0, 300.0, 236.0));
    s.h.get_by_label("ほかの1か所も一緒に変わります");

    // 文字は、それぞれで変えられる
    s.double(200.0, 206.0);
    s.key(CTRL, Key::A);
    s.ime(&[], "つづき");
    s.key(NONE, Key::Escape);
    assert_eq!(s.texts(), ["ボタン", "つづき"]);

    // 写しの下地の色を変えると、元の方も変わる
    s.click(110.0, 206.0);
    assert_eq!(s.tab().inside, Some(b));
    s.h.get_by_label_contains("ほかの1か所も変わります");
    s.tab().edit_sel("色", None, |l| *l.fill_mut().unwrap() = Fill::Solid(Color::hex(0xd03050)));
    s.steps(2);
    assert_eq!((color(&mut s, 110.0, 130.0), color(&mut s, 110.0, 206.0)), ([0xd0, 0x30, 0x50, 255], [0xd0, 0x30, 0x50, 255]));

    // 中で引いて動かすのも、離した時に移る
    let x = kid(&mut s, a, 0).xf.x;
    s.hold(CTRL);
    s.drag([110.0, 206.0], [140.0, 206.0]);
    s.hold(NONE);
    let moved = kid(&mut s, b, 0).xf.x - 100.0;
    assert!(moved > 20.0, "{moved}");
    assert_eq!(kid(&mut s, a, 0).xf.x, x + moved);

    // 外から部品を動かしても、ほかは動かない
    s.key(NONE, Key::Escape);
    assert_eq!(s.tab().sel, [b]);
    let was = s.doc().layer(a).unwrap().clone();
    s.drag([200.0, 206.0], [200.0, 400.0]);
    assert_eq!(s.doc().layer(a).unwrap(), &was);
    // 1回で、両方とも元に戻る
    s.run(Cmd::Undo);
    s.run(Cmd::Undo);
    assert_eq!((kid(&mut s, a, 0).xf.x, kid(&mut s, b, 0).xf.x), (x, 100.0));
    assert_eq!(out_of_step(s.doc()), None);
}

#[test]
fn new_words_and_states_are_shared() {
    let (mut s, a, b) = two();
    // 中で新しく置いた文字は、写しにも同じ文字が入る。選んでいた下地のすぐ上に入る
    s.double(110.0, 206.0);
    s.key(NONE, Key::T);
    s.click(260.0, 220.0);
    s.ime(&[], "設定");
    s.key(NONE, Key::Escape);
    s.key(NONE, Key::Escape);
    assert_eq!(s.texts(), ["設定", "ボタン", "設定", "ボタン"]);
    // 状態の見た目も一緒に変わる
    s.tab().select(vec![a]);
    s.steps(2);
    s.press("なくす");
    assert!([a, b].iter().all(|&i| s.doc().layer(i).unwrap().part().unwrap().states.is_none()));
    // 文字も同じにする
    s.press("文字の内容も同じにする");
    s.double(200.0, 130.0);
    s.key(CTRL, Key::A);
    s.ime(&[], "はじめる");
    s.key(NONE, Key::Escape);
    assert_eq!(s.texts(), ["設定", "はじめる", "設定", "はじめる"]);
    s.run(Cmd::Undo);
    assert_eq!(s.texts(), ["設定", "ボタン", "設定", "ボタン"]);
}

#[test]
fn copies_can_go_to_another_screen_and_another_work() {
    let (mut s, a, _) = two();
    s.run(Cmd::AddScreen);
    let screen = s.tab().screen;
    s.tab().select(vec![a]);
    s.run(Cmd::LinkCopyTo(screen));
    let c = s.tab().sel[0];
    assert_eq!((s.doc().place(c).unwrap().screen, s.doc().linked_with(a).len(), s.tab().screen), (screen, 3, screen));
    assert_eq!(kid(&mut s, c, 0).xf, kid(&mut s, a, 0).xf);
    s.tab().edit_sel("x", None, |l| l.opacity = 0.5);
    assert_eq!(s.doc().layer(a).unwrap().opacity, 0.5);
    // 画面を複製しても、連動したまま
    s.run(Cmd::DuplicateScreen);
    assert_eq!(s.doc().linked_with(a).len(), 4);

    // 貼り付けた物も連動する。別の作品に貼ると、元の作品とは別になる
    s.tab().select(vec![a]);
    s.run(Cmd::Copy);
    s.app().paste();
    assert_eq!(s.doc().linked_with(a).len(), 5);
    s.open("別", page(vec![]));
    s.app().paste();
    let n = s.tab().sel[0];
    assert_eq!(s.doc().linked_with(n), [n]);
    s.app().paste();
    let n = s.tab().sel[0];
    assert_eq!(s.doc().linked_with(n), [n], "別々に貼った物どうしは、連動しない");
}

#[test]
fn separate_buttons_are_made_alike_and_let_go() {
    let mut s = start(None);
    let mut blue = shape(3, 100.0, 100.0, 200.0, 60.0, 0x3050d0);
    blue.effects.strokes = vec![Stroke { color: Color::BLACK, width: 6.0, corner: Corner::Round }];
    s.open("ui", page(vec![blue, shape(4, 100.0, 300.0, 300.0, 80.0, 0x00aa00)]));
    let mut ids = vec![];
    for y in [130.0, 340.0] {
        s.click(120.0, y);
        s.press("文字を入れてボタンにする");
        s.key(Modifiers::NONE, Key::Escape);
        s.run(Cmd::Slice);
        ids.push(s.tab().sel[0]);
        s.key(NONE, Key::Escape);
    }
    let (a, b) = (ids[0], ids[1]);
    let old = s.tab().bounds(b).unwrap();
    s.tab().select(vec![a, b]);
    s.steps(2);
    s.press("見た目を揃えて連動させる");
    s.tab().select(vec![a, b]);
    assert!(!s.app().enabled(Cmd::LinkSame), "もう連動している");
    // 伸ばせる部品なので、大きさはそのまま。色と縁が揃う
    let now = s.tab().bounds(b).unwrap();
    assert!((now.width() - old.width()).abs() < 1.0 && (now.center() - old.center()).hypot() < 1.0, "{old:?} {now:?}");
    let (p, q) = (kid(&mut s, a, 0), kid(&mut s, b, 0));
    assert_eq!((p.fill_ref(), &p.effects), (q.fill_ref(), &q.effects));
    assert_eq!(s.doc().layer(b).unwrap().export.as_deref(), Some("btn_2"));
    // 辺を引いて伸ばしても、ほかは伸びない
    s.tab().select(vec![b]);
    s.steps(2);
    let was = s.doc().layer(a).unwrap().clone();
    s.drag([now.x1, now.center().y], [now.x1 + 60.0, now.center().y]);
    assert!(s.tab().bounds(b).unwrap().width() > now.width() + 40.0);
    assert_eq!(s.doc().layer(a).unwrap(), &was);

    s.run(Cmd::Unlink);
    s.tab().edit("x", None, |d| d.layer_mut(b).unwrap().opacity = 0.2);
    assert_eq!(s.doc().layer(a).unwrap().opacity, 1.0);
    s.run(Cmd::Undo);
    s.run(Cmd::Undo);
    assert_eq!(s.doc().linked_with(a).len(), 2);
}

#[test]
fn links_survive_saving() {
    let (mut s, a, b) = two();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.gda");
    let doc = s.doc().clone();
    gd_io::Saver::default().save(&doc, &path, None).unwrap();
    let back = gd_io::load(&path).unwrap().document;
    assert_eq!(back.linked_with(a), [a, b]);
    assert_eq!(out_of_step(&back), None);
}

#[test]
fn practice_buttons_are_linked() {
    let mut s = start(None);
    s.run(Cmd::Practice);
    s.steps(3);
    let id = s.doc().screens[0].layers.iter().find(|l| l.export.as_deref() == Some("btn_start")).unwrap().id;
    let list = s.doc().linked_with(id);
    assert_eq!(list.len(), 3);
    let names: Vec<_> = list.iter().map(|&i| s.doc().layer(i).unwrap().export.clone().unwrap()).collect();
    assert_eq!(names, ["btn_start", "btn_continue", "btn_settings"]);
    assert_eq!(out_of_step(s.doc()), None);
}

/// 連動する部品の中と外を、どんな順番で直しても、写しどうしが食い違わない。
#[test]
fn copies_never_drift_apart() {
    use Cmd::*;
    let seeds = std::env::var("GD_SEEDS").ok().and_then(|v| v.split_once("..").map(|(a, b)| a.parse().unwrap()..b.parse().unwrap())).unwrap_or(1..4u64);
    let mut reached = 0;
    for seed in seeds {
        let (mut s, a, b) = two();
        // 別の画面にも、2つをまとめた部品にも置いておく
        s.run(AddScreen);
        let screen = s.tab().screen;
        s.tab().select(vec![a]);
        s.run(LinkCopyTo(screen));
        s.tab().select(vec![a, b]);
        s.run(MakePart);
        s.run(LinkCopy);
        assert_eq!(s.doc().linked_with(a).len(), 5);
        let first = s.doc().clone();
        s.tab().history = Default::default();

        let mut r = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut next = |n: u64| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r >> 20) % n
        };
        let mut log = vec![];
        for step in 0..70 {
            // 半分は連動する部品の中の物、残りは何でも
            let (mut deep, mut all) = (vec![], vec![]);
            for l in s.doc().screens.iter().flat_map(|s| &s.layers) {
                l.visit(&mut |l| {
                    all.push(l.id);
                    if l.link().is_some() {
                        l.children().iter().for_each(|c| c.visit(&mut |c| deep.push(c.id)));
                    }
                });
            }
            if all.is_empty() || all.len() > 250 {
                break;
            }
            let from = if next(2) == 0 && !deep.is_empty() { &deep } else { &all };
            let id = from[next(from.len() as u64) as usize];
            s.tab().select(vec![id]);
            s.steps(1);
            let before = s.doc().clone();
            let c = [
                Duplicate,
                Delete,
                Group,
                Ungroup,
                FlipH,
                FlipV,
                Forward,
                Back,
                Front,
                AddStroke,
                Shadow,
                Blur,
                Gradient,
                FillKind(1),
                FillKind(2),
                Style(5),
                Visible,
                Lock,
                Clip,
                MakePart,
                MakeButton,
                DropStates,
                LinkCopy,
                LinkSame,
                Unlink,
                Undo,
                Redo,
                MarkExport,
                DuplicateScreen,
            ];
            let what = match next(12) {
                0..=4 => {
                    let c = c[next(c.len() as u64) as usize];
                    s.run(c);
                    format!("{c:?}")
                }
                5 => {
                    let v = next(0xffffff) as u32;
                    s.tab().edit_sel("色", None, |l| l.fill_mut().into_iter().for_each(|f| *f = Fill::Solid(Color::hex(v))));
                    "色".into()
                }
                6 => {
                    let v = 0.3 + next(7) as f64 / 10.0;
                    s.tab().edit_sel("不透明度", None, |l| l.opacity = v);
                    "不透明度".into()
                }
                7 | 8 => {
                    // 角のつまみで大きさを変える、上から引いて動かす
                    let Some(q) = s.tab().bounds(id) else { continue };
                    let to = [next(300) as f64 - 150.0, next(200) as f64 - 100.0];
                    let p = if next(2) == 0 { [q.x1, q.y1] } else { [q.center().x, q.center().y] };
                    s.drag(p, [p[0] + to[0], p[1] + to[1]]);
                    format!("引く {p:?} {to:?}")
                }
                9 => {
                    // 選んだ物のすぐ上に、図形を描く
                    let Some(q) = s.tab().bounds(id) else { continue };
                    s.run(Tool(gd_app::state::Tool::Shape));
                    s.drag([q.x0 + 3.0, q.y0 + 3.0], [q.x0 + 33.0, q.y0 + 23.0]);
                    s.run(Tool(gd_app::state::Tool::Select));
                    "図形を描く".into()
                }
                10 => {
                    let Some(q) = s.tab().bounds(id) else { continue };
                    let t = if next(2) == 0 { gd_app::state::Tool::Brush } else { gd_app::state::Tool::Eraser };
                    s.run(Tool(t));
                    s.drag([q.x0 + 5.0, q.y0 + 5.0], [q.x1 - 5.0, q.y1 - 5.0]);
                    s.run(Tool(gd_app::state::Tool::Select));
                    format!("{t:?}")
                }
                _ => {
                    s.run(Copy);
                    let to = all[next(all.len() as u64) as usize];
                    s.tab().select(vec![to]);
                    s.app().paste();
                    format!("貼り付け {to}")
                }
            };
            log.push(format!("{step} {id} {what}"));
            reached += (deep.contains(&id) && *s.doc() != before) as usize;
            let mut ids = vec![];
            s.doc().screens.iter().for_each(|s| s.layers.iter().for_each(|l| l.visit(&mut |l| ids.push(l.id))));
            let n = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), n, "同じ番号が2つある {seed} {log:#?}");
            let wrong = out_of_step(s.doc()).or_else(|| out_of_place(s.doc()));
            assert!(wrong.is_none(), "{} {seed} {log:#?}", wrong.unwrap());
        }
        while s.tab().history.can_undo() {
            s.run(Undo);
        }
        // 一覧での開け閉めは、元に戻す対象ではない
        let shut = |mut d: Document| {
            d.screens.iter_mut().for_each(|s| {
                s.layers.iter_mut().for_each(|l| {
                    l.visit_mut(&mut |l| {
                        if let Content::Folder(f) = &mut l.content {
                            f.open = false;
                        }
                    })
                })
            });
            d.screens
        };
        assert_eq!(shut(s.doc().clone()), shut(first), "全部戻すと、最初と同じになる {seed} {log:#?}");
    }
    assert!(reached > 40, "連動する部品の中を、ほとんど直していない {reached}");
}
