//! 仕上げレイヤーの検査。
use std::sync::Arc;

use gd_core::{
    brush::{Tip, Trace, hide, paint},
    kurbo::{Affine, Point},
    *,
};
use gd_render::{Renderer, Scene, TILE};
use gd_text::Fonts;

const W: u32 = 300;
const H: u32 = 200;

fn renderer() -> Renderer {
    Renderer::new(Arc::new(Fonts::from_files::<&str>(&[])))
}
fn plate(d: &mut Document, x: f64, y: f64, w: f64, h: f64, fill: Fill) -> Layer {
    let mut l = Layer::new(d.new_id(), Content::Shape(Shape { w, h, fill, ..Default::default() }));
    l.xf = Xf::at(x, y);
    l
}
fn coat(d: &mut Document, f: Finish) -> Layer {
    Layer::new(d.new_id(), Content::Finish(f))
}
/// 左に明るい空、右に暗い壁、真ん中に透けた丸がある絵
fn picture(bg: Option<Color>) -> Document {
    let mut d = Document::new("絵", W, H, bg);
    let a = plate(&mut d, 0.0, 0.0, 160.0, 150.0, Fill::grad(Color::hex(0xfff2d0), Color::hex(0x4a90d8)));
    let b = plate(&mut d, 150.0, 40.0, 110.0, 130.0, Fill::Solid(Color::hex(0x41283c)));
    let mut c = plate(&mut d, 90.0, 60.0, 90.0, 90.0, Fill::Solid(Color::hex(0xe2546c)));
    if let Content::Shape(s) = &mut c.content {
        s.kind = ShapeKind::Ellipse;
    }
    c.opacity = 0.7;
    d.screens[0].layers = vec![a, b, c];
    d
}
fn render(d: &Document) -> Vec<u8> {
    renderer().scenes(d).remove(0).flatten()
}
fn at(px: &[u8], x: usize, y: usize) -> [u8; 4] {
    px[(y * W as usize + x) * 4..][..4].try_into().unwrap()
}
fn worst(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

#[test]
fn every_finish_keeps_the_shape_and_the_original() {
    let plain = render(&picture(None));
    for kind in FinishKind::ALL {
        let mut d = picture(None);
        let id = d.new_id();
        let mut l = Layer::new(id, Content::Finish(Finish::new(kind)));
        l.blend = kind.blend();
        d.screens[0].layers.push(l);
        let px = render(&d);
        let moves = matches!(kind, FinishKind::Mosaic | FinishKind::Weight | FinishKind::Clean | FinishKind::Blur | FinishKind::Streak | FinishKind::Burst);
        assert!(moves || px.chunks_exact(4).zip(plain.chunks_exact(4)).all(|(a, b)| a[3] == b[3]), "{kind:?}: 透け具合が変わった");
        // 線の色は、線にクリッピングした時だけ働く
        // ごみ取りは、小さなごみがなければ何も変えない
        assert_eq!(px == plain, matches!(kind, FinishKind::Trace | FinishKind::Clean), "{kind:?}");
        for f in [|l: &mut Layer| l.visible = false, |l: &mut Layer| l.opacity = 0.0] {
            let mut d = d.clone();
            f(d.layer_mut(id).unwrap());
            assert_eq!(render(&d), plain, "{kind:?}: 隠すと元の絵に戻る");
        }
        let Some(Content::Finish(f)) = d.layer_mut(id).map(|l| &mut l.content) else { panic!() };
        f.power = 0.0;
        assert!(worst(&render(&d), &plain) <= 1, "{kind:?}: 強さ0なら変わらない");
    }
}

#[test]
fn pieces_of_the_picture_match_the_whole() {
    // 画面は小さな四角に分けて描く。境目がずれたり、書き出しと違ったりしない
    let mut d = Document::new("絵", 600, 420, Some(Color::hex(0x203050)));
    for i in 0..6 {
        let l = plate(&mut d, 60.0 * i as f64, 40.0 * i as f64, 200.0, 120.0, Fill::grad(Color::hex(0xffffff), Color::hex(0x992200 + i * 40)));
        d.screens[0].layers.push(l);
    }
    for kind in FinishKind::ALL {
        let mut l = coat(&mut d, Finish::new(kind));
        l.blend = kind.blend();
        d.screens[0].layers.push(l);
    }
    let s = renderer().scenes(&d).remove(0);
    let whole = s.flatten();
    s.ready(0);
    for (tx, ty) in [(0, 0), (1, 0), (2, 1), (1, 1)] {
        let (px, w, h) = s.tile(0, tx, ty);
        for y in 0..h {
            let from = ((ty * TILE) as usize + y) * 600 + (tx * TILE) as usize;
            assert!(worst(&px[y * w * 4..][..w * 4], &whole[from * 4..][..w * 4]) <= 1, "{tx},{ty}の{y}行目");
        }
    }
}

/// `step`で作品を変えていき、変わったと知らせた範囲の外が、本当に変わっていないかを確かめる。
fn follow(mut d: Document, steps: &[&dyn Fn(&mut Document)]) {
    let mut r = renderer();
    let mut old: Option<(Scene, Vec<u8>)> = None;
    for (n, f) in [&(|_: &mut Document| {}) as &dyn Fn(&mut Document)].iter().chain(steps).enumerate() {
        f(&mut d);
        let s = r.scenes(&d).remove(0);
        let px = s.flatten();
        assert!(worst(&px, &render(&d)) <= 1, "{n}回目: 使い回した結果が、作り直した物と違う");
        if let Some((o, before)) = &old {
            let area = s.changed(o);
            for (i, (a, b)) in px.chunks_exact(4).zip(before.chunks_exact(4)).enumerate() {
                let (x, y) = ((i as u32 % W) as i32, (i as u32 / W) as i32);
                let inside = area.is_some_and(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
                assert!(inside || a == b, "{n}回目: {x},{y}の変化を知らせていない {area:?}");
            }
        }
        old = Some((s, px));
    }
}

#[test]
fn changes_reach_as_far_as_the_light() {
    let mut d = picture(Some(Color::hex(0x101828)));
    let mark = plate(&mut d, 20.0, 20.0, 12.0, 12.0, Fill::Solid(Color::WHITE));
    let id = mark.id;
    d.screens[0].layers.push(mark);
    for f in [
        Finish { size: 14.0, from: 0.5, ..Finish::new(FinishKind::Bloom) },
        Finish { size: 9.0, ..Finish::new(FinishKind::Shift) },
        Finish { size: 10.0, ..Finish::new(FinishKind::Soft) },
    ] {
        let mut l = coat(&mut d, f.clone());
        l.blend = f.kind.blend();
        d.screens[0].layers.push(l);
    }
    let last = d.screens[0].layers.last().unwrap().id;
    follow(
        d,
        &[
            &move |d| d.layer_mut(id).unwrap().xf.x += 40.0,
            &move |d| d.layer_mut(id).unwrap().xf.y += 90.0,
            &move |d| d.layer_mut(last).unwrap().visible = false,
            &move |d| *d.layer_mut(id).unwrap().fill_mut().unwrap() = Fill::Solid(Color::hex(0xff2020)),
            &move |d| d.layer_mut(last).unwrap().visible = true,
            &move |d| {
                let Some(Content::Finish(f)) = d.layer_mut(last).map(|l| &mut l.content) else { panic!() };
                f.power = 0.9;
            },
            &move |d| drop(d.remove(id)),
        ],
    );
}

#[test]
fn a_clipped_finish_touches_only_its_base() {
    let mut d = picture(None);
    let plain = render(&d);
    let mut l = coat(&mut d, Finish { fill: Fill::Solid(Color::hex(0x00ff00)), power: 1.0, ..Finish::new(FinishKind::Wash) });
    l.clip = true;
    d.screens[0].layers.insert(2, l);
    let px = render(&d);
    // 下地の壁だけが緑になる
    assert_eq!(at(&px, 250, 160), [0, 255, 0, 255]);
    assert_eq!(at(&px, 20, 20), at(&plain, 20, 20));
    assert_eq!(at(&px, 290, 190), [0; 4]);
}

#[test]
fn folders_keep_the_finish_inside() {
    let green = Finish { fill: Fill::Solid(Color::hex(0x00ff00)), power: 1.0, ..Finish::new(FinishKind::Wash) };
    for (blend, whole) in [(BlendMode::PassThrough, true), (BlendMode::Normal, false)] {
        let mut d = picture(Some(Color::WHITE));
        let l = coat(&mut d, green.clone());
        let top = d.screens[0].layers.pop().unwrap();
        let id = d.new_id();
        let mut f = Layer::new(id, Content::Folder(Folder::new(vec![top, l])));
        f.blend = blend;
        d.screens[0].layers.push(f);
        let px = render(&d);
        // 「通過」なら下の絵にも掛かり、そうでなければフォルダの中だけ
        assert_eq!(at(&px, 5, 5) == [0, 255, 0, 255], whole, "{blend:?}");
        assert_eq!(at(&px, 135, 105)[1] == 255, whole);
    }
}

#[test]
fn a_mask_keeps_the_finish_away() {
    let mut d = picture(Some(Color::WHITE));
    let plain = render(&d);
    let mut l = coat(&mut d, Finish { fill: Fill::Solid(Color::BLACK), power: 1.0, ..Finish::new(FinishKind::Wash) });
    let mut m = l.new_mask();
    let mut h = Cells::<1>::new(0);
    let mut t = Trace::new(Affine::IDENTITY, 0.5, 0.0, [-500, -500, 500, 500]);
    t.push(Tip { at: Point::new(60.0, 60.0), size: 40.0, flow: 1.0 });
    t.apply(&Cells::new(0), &mut h, hide(1.0));
    m.hide = Arc::new(h);
    l.mask = Some(m);
    d.screens[0].layers.push(l);
    let px = render(&d);
    assert_eq!(at(&px, 60, 60), at(&plain, 60, 60));
    assert_eq!(at(&px, 200, 60), [0, 0, 0, 255]);
}

#[test]
fn lines_take_the_color_below() {
    let mut d = Document::new("絵", W, H, None);
    let a = plate(&mut d, 0.0, 0.0, 100.0, 200.0, Fill::Solid(Color::hex(0xffc8a0)));
    let b = plate(&mut d, 100.0, 0.0, 100.0, 200.0, Fill::Solid(Color::hex(0x6090ff)));
    // ブラシで描いた黒い線
    let mut px = Cells::<4>::new(0);
    let mut t = Trace::new(Affine::IDENTITY, 0.5, 0.0, [-500, -500, 500, 500]);
    (0..=60).for_each(|i| t.push(Tip { at: Point::new(10.0 + i as f64 * 4.5, 100.0), size: 6.0, flow: 1.0 }));
    t.apply(&Cells::new(0), &mut px, paint(Color::BLACK, 1.0));
    let line = Layer::new(d.new_id(), Content::Paint { px: Arc::new(px) });
    let mut c = coat(&mut d, Finish { power: 1.0, ..Finish::new(FinishKind::Trace) });
    c.clip = true;
    d.screens[0].layers = vec![a, b, line, c];
    let px = render(&d);
    let (skin, cloth, none) = (at(&px, 50, 100), at(&px, 150, 100), at(&px, 250, 100));
    // 肌の上では赤茶、服の上では紺。暗さは残る
    assert!(skin[0] > skin[2] + 40 && skin[0] < 200, "{skin:?}");
    assert!(cloth[2] > cloth[0] + 40 && cloth[2] < 200, "{cloth:?}");
    // 下に塗りがなければ、元の線の色
    assert_eq!(none, [0, 0, 0, 255]);
    // 塗った所は変わらない
    assert_eq!(at(&px, 50, 50), [255, 200, 160, 255]);
    // 下の塗りを変えると、線の色も付いてくる
    *d.screens[0].layers[0].fill_mut().unwrap() = Fill::Solid(Color::hex(0x60d060));
    let green = at(&render(&d), 50, 100);
    assert!(green[1] > green[0] + 40, "{green:?}");
}

#[test]
fn settled_pictures_look_the_same() {
    // 仕上げを知らない形式に書き出しても、同じ見た目になる
    for bg in [Some(Color::hex(0xf2e6d0)), None] {
        for kind in FinishKind::ALL {
            let mut d = picture(bg);
            let mut l = coat(&mut d, Finish::new(kind));
            (l.blend, l.opacity) = (kind.blend(), 0.8);
            d.screens[0].layers.push(l);
            // クリッピングした物と、フォルダの中の物も
            let mut c = coat(&mut d, Finish::new(kind));
            (c.blend, c.clip) = (kind.blend(), true);
            d.screens[0].layers.insert(2, c);
            let plain = render(&d);
            let got = renderer().settle(&d, 0).unwrap();
            assert!(got.screens[0].layers.iter().all(|l| l.finish().is_none()));
            let px = render(&got);
            // 透けた所の色は、見える濃さで比べる
            let seen = |p: &[u8]| [0, 1, 2, 3].map(|i| if i < 3 && kind.swaps() { (p[i] as u32 * p[3] as u32 / 255) as u8 } else { p[i] });
            let off = px.chunks_exact(4).zip(plain.chunks_exact(4)).filter(|(a, b)| worst(&seen(a), &seen(b)) > 4).count();
            // 透けた縁の画素だけは、少し濃くなる
            assert!(off <= if bg.is_some() { 0 } else { 900 }, "{bg:?} {kind:?}: {off}");
        }
    }
    assert!(renderer().settle(&picture(None), 0).is_none());
}

#[test]
fn half_seen_folders_mix_the_finish() {
    // 半分だけ見せたフォルダの中の仕上げは、半分だけ効く
    let mut d = Document::new("絵", W, H, Some(Color::hex(0x808080)));
    let l = coat(&mut d, Finish { fill: Fill::Solid(Color::WHITE), power: 1.0, ..Finish::new(FinishKind::Wash) });
    let id = d.new_id();
    let mut f = Layer::new(id, Content::Folder(Folder::new(vec![l])));
    f.opacity = 0.5;
    d.screens[0].layers.push(f);
    let c = at(&render(&d), 100, 100);
    assert!(c[0].abs_diff(192) <= 1, "{c:?}");
}

/// 薄い影に仕上げを重ねても、絵にした時に影が濃くならない。
#[test]
fn soft_shadows_keep_their_density_when_settled() {
    for (bg, folder) in [(None, false), (Some(Color::WHITE), true)] {
        let mut d = Document::new("a", 320, 200, bg);
        let mut l = plate(&mut d, 40.0, 40.0, 220.0, 100.0, Fill::Solid(Color::hex(0xa9ed7b)));
        l.effects.shadow = Some(Shadow { color: Color::BLACK, opacity: 0.6, dx: 6.0, dy: 8.0, blur: 14.0 });
        let (a, b) = (coat(&mut d, Finish::new(FinishKind::Shift)), coat(&mut d, Finish::new(FinishKind::Tint)));
        let list = vec![l, a, b];
        d.screens[0].layers = if folder { vec![Layer::new(d.new_id(), Content::Folder(Folder::new(list)))] } else { list };
        let got = renderer().settle(&d, 0).unwrap();
        assert!(worst(&render(&d), &render(&got)) < 6, "{bg:?} {}", worst(&render(&d), &render(&got)));
        // 置き換えた後に、番号が重なっていない
        let mut ids = vec![];
        got.screens[0].layers.iter().for_each(|l| l.visit(&mut |l| ids.push(l.id)));
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!((ids.len(), ids.last().is_some_and(|&i| i < got.next_id)), (n, true));
    }
}

/// 色の変換表は、表のとおりに色を変え、強さで混ざる。表がなければ何もしない。
#[test]
fn tables_change_the_colors() {
    let d = |f: Finish| {
        let mut d = picture(None);
        let l = coat(&mut d, f);
        d.screens[0].layers.push(l);
        d
    };
    let plain = render(&picture(None));
    let table = Arc::new(Lut::new(17, |c| [1.0 - c[0], c[2], c[1]]));
    let full = render(&d(Finish { lut: Some(table.clone()), ..Finish::new(FinishKind::Lut) }));
    let half = render(&d(Finish { lut: Some(table.clone()), power: 0.5, ..Finish::new(FinishKind::Lut) }));
    for (x, y) in [(20, 20), (220, 120), (80, 140)] {
        let (a, b, h) = (at(&plain, x, y), at(&full, x, y), at(&half, x, y));
        for (i, want) in [255 - a[0], a[2], a[1]].into_iter().enumerate() {
            assert!(b[i].abs_diff(want) <= 1, "{a:?} {b:?}");
            assert!(h[i].abs_diff(((a[i] as u16 + b[i] as u16) / 2) as u8) <= 1, "{h:?}");
        }
        assert_eq!(a[3], b[3]);
    }
    assert!(worst(&render(&d(Finish::new(FinishKind::Lut))), &plain) == 0);
    // 絵にしても同じ
    let one = d(Finish { lut: Some(table), ..Finish::new(FinishKind::Lut) });
    assert!(worst(&render(&renderer().settle(&one, 0).unwrap()), &full) <= 4);
}

/// 縁取りを付けたフォルダの中身が、画面の外へはみ出していても止まらない。
#[test]
fn shifted_colors_survive_outside_the_screen() {
    for (x, y) in [(-400.0, 20.0), (20.0, -400.0), (500.0, 20.0), (20.0, 500.0), (-60.0, -60.0)] {
        let mut d = Document::new("a", W, H, None);
        let p = plate(&mut d, x, y, 120.0, 90.0, Fill::Solid(Color::hex(0xe2546c)));
        let c = coat(&mut d, Finish { size: 9.0, ..Finish::new(FinishKind::Shift) });
        let mut f = Layer::new(d.new_id(), Content::Folder(Folder::new(vec![p, c])));
        f.effects.strokes = vec![Stroke { color: Color::WHITE, width: 5.0, corner: Default::default() }];
        d.screens[0].layers = vec![f];
        render(&d);
        renderer().settle(&d, 0);
    }
}

/// 1つの処理を掛けた絵
fn processed(bg: Option<Color>, f: Finish) -> Document {
    let mut d = picture(bg);
    let l = coat(&mut d, f);
    d.screens[0].layers.push(l);
    d
}
fn clear_paper() -> Fill {
    Fill::grad(Color::BLACK, Color([255, 255, 255, 0]))
}

#[test]
fn each_process_gives_the_same_pieces_and_the_whole() {
    use gd_render::TILE;
    let mut d = Document::new("絵", 600, 420, None);
    for i in 0..6 {
        let l = plate(&mut d, 60.0 * i as f64, 40.0 * i as f64, 200.0, 120.0, Fill::grad(Color::hex(0xffffff), Color::hex(0x992200 + i * 40)));
        d.screens[0].layers.push(l);
    }
    for r in recipes().into_iter().filter(|r| r.group.starts_with("処理")) {
        let mut d = d.clone();
        for c in r.coats {
            let l = coat(&mut d, c.finish);
            d.screens[0].layers.push(l);
        }
        let s = renderer().scenes(&d).remove(0);
        let whole = s.flatten();
        for (tx, ty) in [(0, 0), (1, 0), (1, 1), (2, 1)] {
            let (px, w, h) = s.tile(0, tx, ty);
            for (i, p) in px.chunks_exact(4).enumerate() {
                let (x, y) = (i % w + (tx * TILE) as usize, i / w + (ty * TILE) as usize);
                let q = &whole[(y * 600 + x) * 4..][..4];
                let on = |c: u8, a: u8| (c as i32 * a as i32 + 127) / 255;
                assert!(h > 0 && p[3].abs_diff(q[3]) <= 1 && (0..3).all(|j| (p[j] as i32 - on(q[j], q[3])).abs() <= 2), "{}: {x},{y} {p:?} {q:?}", r.name);
            }
        }
    }
}

#[test]
fn zoomed_out_looks_like_the_full_size() {
    // 縮めた表示と、等倍で計算した物の明るさが、大きくずれない
    for r in recipes().into_iter().filter(|r| r.group.starts_with("処理")) {
        let mut d = Document::new("絵", 512, 384, Some(Color::WHITE));
        let a = plate(&mut d, 20.0, 20.0, 400.0, 300.0, Fill::grad(Color::hex(0xfff2d0), Color::hex(0x4a90d8)));
        let b = plate(&mut d, 150.0, 90.0, 210.0, 200.0, Fill::Solid(Color::hex(0x41283c)));
        d.screens[0].layers = vec![a, b];
        for c in r.coats {
            let l = coat(&mut d, c.finish);
            d.screens[0].layers.push(l);
        }
        let s = renderer().scenes(&d).remove(0);
        let (full, small) = (s.flatten(), s.flatten_at(2));
        let mean =
            |px: &[u8]| px.chunks_exact(4).map(|p| (0..3).map(|i| p[i] as f64 * p[3] as f64 / 255.0 + 255.0 - p[3] as f64).sum::<f64>() / 3.0).sum::<f64>() / (px.len() / 4) as f64;
        assert!((mean(&full) - mean(&small)).abs() < 5.0, "{}: {} {}", r.name, mean(&full), mean(&small));
    }
}

#[test]
fn changes_reach_as_far_as_the_processing() {
    for f in [
        Finish { size: 9.0, ..Finish::new(FinishKind::Blur) },
        Finish { size: 40.0, ..Finish::new(FinishKind::Blur) },
        Finish { way: 2, ..Finish::new(FinishKind::Thresh) },
        Finish { way: 1, ..Finish::new(FinishKind::Thresh) },
        Finish::new(FinishKind::Clean),
        Finish::new(FinishKind::Lines),
        Finish::new(FinishKind::Weight),
        Finish::new(FinishKind::Burst),
        Finish::new(FinishKind::Smooth),
        Finish::new(FinishKind::Water),
        Finish::new(FinishKind::Glitch),
        Finish { way: 1, moves: [[-6.0, 0.0], [0.0, 3.0], [6.0, -2.0]], ..Finish::new(FinishKind::Shift) },
    ] {
        let mut d = picture(None);
        let mark = plate(&mut d, 20.0, 20.0, 12.0, 12.0, Fill::Solid(Color::BLACK));
        let id = mark.id;
        d.screens[0].layers.push(mark);
        let l = coat(&mut d, f);
        d.screens[0].layers.push(l);
        follow(d, &[&move |d| d.layer_mut(id).unwrap().xf.x += 40.0, &move |d| d.layer_mut(id).unwrap().xf.y += 90.0, &move |d| drop(d.remove(id))]);
    }
}

#[test]
fn paper_turns_clear_and_comes_back() {
    let plain = render(&picture(Some(Color::WHITE)));
    let mut d = processed(Some(Color::WHITE), Finish { fill: clear_paper(), soft: 0.0, ..Finish::new(FinishKind::Thresh) });
    let px = render(&d);
    assert_eq!(at(&px, 290, 190)[3], 0, "白い背景も透明になる");
    assert_eq!(at(&px, 250, 60), [0, 0, 0, 255], "暗い壁は黒く残る");
    let id = d.screens[0].layers[3].id;
    d.layer_mut(id).unwrap().visible = false;
    assert_eq!(render(&d), plain, "外すと元に戻る");
}

#[test]
fn settings_change_the_processing() {
    // 黒と白だけになる
    let px = render(&processed(Some(Color::WHITE), Finish { soft: 0.0, ..Finish::new(FinishKind::Thresh) }));
    assert!(px.chunks_exact(4).filter(|p| p[0] > 8 && p[0] < 247).count() < 60);
    // 段の数だけの明るさになる
    let px = render(&processed(Some(Color::WHITE), Finish { size: 3.0, ..Finish::new(FinishKind::Post) }));
    assert!(px.iter().all(|&v| [0, 127, 128, 255].contains(&v)));
    // 2回反転すると戻る
    let mut d = processed(Some(Color::WHITE), Finish::new(FinishKind::Invert));
    let l = coat(&mut d, Finish::new(FinishKind::Invert));
    d.screens[0].layers.push(l);
    assert!(worst(&render(&d), &render(&picture(Some(Color::WHITE)))) <= 1);
    // モザイクの1ますは、1色になる
    let px = render(&processed(Some(Color::WHITE), Finish::new(FinishKind::Mosaic)));
    assert_eq!(at(&px, 100, 100), at(&px, 119, 119));
    assert_ne!(at(&px, 100, 20), at(&px, 100, 80));
    // 色ごとにずらす：赤だけ動かせば、緑と青は変わらない
    let plain = render(&picture(Some(Color::WHITE)));
    let px = render(&processed(Some(Color::WHITE), Finish { way: 1, moves: [[8.0, 0.0], [0.0; 2], [0.0; 2]], ..Finish::new(FinishKind::Shift) }));
    assert_eq!(at(&px, 154, 100)[0], at(&plain, 146, 100)[0]);
    assert!(px.chunks_exact(4).zip(plain.chunks_exact(4)).all(|(a, b)| a[1..] == b[1..]));
}

/// 影の掛かった紙に、線とごみがある絵
fn scan() -> Document {
    let mut d = Document::new("紙", W, H, None);
    let paper =
        plate(&mut d, 0.0, 0.0, W as f64, H as f64, Fill::Gradient { angle: 90.0, round: false, a: Color::hex(0x606060), b: Color::hex(0xf4f4f4), mid: Default::default() });
    let line = plate(&mut d, 20.0, 100.0, 260.0, 3.0, Fill::Solid(Color::hex(0x202020)));
    let dust: Vec<Layer> = (0..6).map(|i| plate(&mut d, 30.0 + 45.0 * i as f64, 40.0, 3.0, 3.0, Fill::Solid(Color::hex(0x202020)))).collect();
    d.screens[0].layers = [paper, line].into_iter().chain(dust).collect();
    d
}

#[test]
fn shaded_paper_keeps_only_the_line() {
    let mut d = scan();
    let l = coat(&mut d, Finish::new(FinishKind::Clean));
    d.screens[0].layers.push(l);
    let l = coat(&mut d, Finish { way: 2, soft: 0.0, ..Finish::new(FinishKind::Thresh) });
    d.screens[0].layers.push(l);
    let px = render(&d);
    for x in 22..278 {
        assert!(at(&px, x, 101)[0] < 60, "{x}: 線が途切れた");
        assert!(at(&px, x, 41)[0] > 200, "{x}: ごみが残った {:?}", at(&px, x, 41));
        assert!(at(&px, x, 160)[0] > 200, "{x}: 影が黒くなった");
    }
}

#[test]
fn a_flat_copy_of_processing_looks_the_same() {
    // PSDやSVGのために、処理を絵に置き換えても見た目が変わらない
    for bg in [None, Some(Color::WHITE)] {
        for r in recipes().into_iter().filter(|r| r.group.starts_with("処理")) {
            for clip in [false, true] {
                let mut d = picture(bg);
                for c in &r.coats {
                    let mut l = coat(&mut d, c.finish.clone());
                    l.clip = clip;
                    d.screens[0].layers.push(l);
                }
                let want = render(&d);
                let flat = renderer().settle(&d, 0).unwrap();
                let got = render(&flat);
                let on = |p: &[u8], i: usize| p[i] as i32 * p[3] as i32 / 255 + 255 - p[3] as i32;
                let far = want.chunks_exact(4).zip(got.chunks_exact(4)).filter(|(a, b)| a[3].abs_diff(b[3]) > 6 || (0..3).any(|i| (on(a, i) - on(b, i)).abs() > 6)).count();
                assert!(far < 700, "{} 切り抜き{clip} 背景{}: {far}画素", r.name, bg.is_some());
            }
        }
    }
}
