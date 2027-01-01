//! くり返す模様、すりガラス、枠から飛び出す絵、ドット絵の検査。

use std::sync::Arc;

use gd_core::*;
use gd_render::Renderer;
use gd_text::Fonts;

const RED: Color = Color([255, 0, 0, 255]);
const BLUE: Color = Color([0, 0, 255, 255]);

fn draw(d: &Document) -> Vec<u8> {
    Renderer::new(Arc::new(Fonts::from_files(&[] as &[&str]))).scenes(d).remove(0).flatten()
}
fn at(px: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
    px[(y * w + x) * 4..][..4].try_into().unwrap()
}
fn near(a: [u8; 4], b: [u8; 4], by: u8) {
    assert!(a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= by), "{a:?} != {b:?}");
}
fn block(d: &mut Document, x: f64, y: f64, w: f64, h: f64, c: Color) -> Layer {
    Layer { xf: Xf::at(x, y), ..Layer::new(d.new_id(), Content::Shape(Shape { w, h, fill: Fill::Solid(c), ..Default::default() })) }
}

#[test]
fn a_wrapped_screen_goes_on_from_the_other_side() {
    let mut d = Document::new("模様", 100, 80, Some(Color::WHITE));
    d.screens[0].wrap = true;
    // 右下の角からはみ出す四角は、四つの角に出る
    let mut l = block(&mut d, 90.0, 70.0, 20.0, 20.0, RED);
    l.effects.shadow = Some(Shadow { dx: 0.0, dy: 0.0, blur: 4.0, color: Color::BLACK, opacity: 1.0 });
    let back = block(&mut d, 0.0, 0.0, 100.0, 80.0, BLUE);
    d.screens[0].layers.extend([back, l]);
    let px = draw(&d);
    for (x, y) in [(5, 5), (95, 75), (5, 75), (95, 5)] {
        near(at(&px, 100, x, y), [255, 0, 0, 255], 0);
    }
    near(at(&px, 100, 50, 40), [0, 0, 255, 255], 0);
    // 2枚並べても、大きな画面に続けて描いた時と同じ絵になる
    let mut big = Document::new("続き", 300, 240, Some(Color::WHITE));
    for (i, j) in (0..4).flat_map(|j| (0..4).map(move |i| (i, j))) {
        let b = block(&mut big, i as f64 * 100.0, j as f64 * 80.0, 100.0, 80.0, BLUE);
        big.screens[0].layers.insert(0, b);
        let mut r = d.screens[0].layers[1].clone();
        r.id = big.new_id();
        r.xf = Xf::at(i as f64 * 100.0 - 10.0, j as f64 * 80.0 - 10.0);
        big.screens[0].layers.push(r);
    }
    let all = draw(&big);
    for (x, y) in (0..80).flat_map(|y| (0..100).map(move |x| (x, y))) {
        near(at(&px, 100, x, y), at(&all, 300, x + 100, y + 80), 1);
    }
}

fn stripes(d: &mut Document) {
    for i in 0..10 {
        let l = block(d, i as f64 * 20.0, 0.0, 10.0, 200.0, Color::BLACK);
        d.screens[0].layers.push(l);
    }
}

#[test]
fn glass_blurs_only_what_is_behind_it() {
    let make = |group: bool| {
        let mut d = Document::new("ガラス", 200, 200, Some(Color::WHITE));
        stripes(&mut d);
        let mut g = block(&mut d, 50.0, 50.0, 100.0, 100.0, Color([255, 255, 255, 0]));
        g.effects.glass = Some(30.0);
        let over = block(&mut d, 90.0, 90.0, 20.0, 20.0, RED);
        if group {
            let part = Folder { part: Some(Part::default()), ..Folder::new(vec![g, over]) };
            let id = d.new_id();
            d.screens[0].layers.push(Layer::new(id, Content::Folder(part)));
        } else {
            d.screens[0].layers.extend([g, over]);
        }
        d
    };
    for group in [false, true] {
        let px = draw(&make(group));
        // 外はくっきり、中は灰色、上に置いた物はぼけない
        near(at(&px, 200, 5, 100), [0, 0, 0, 255], 0);
        near(at(&px, 200, 15, 100), [255; 4], 0);
        near(at(&px, 200, 72, 72), [128, 128, 128, 255], 14);
        near(at(&px, 200, 65, 120), [128, 128, 128, 255], 14);
        near(at(&px, 200, 100, 100), [255, 0, 0, 255], 0);
    }
    // 置き換えた作品も、同じ絵になる
    for group in [false, true] {
        let mut d = make(group);
        let before = draw(&d);
        Renderer::new(Arc::new(Fonts::from_files(&[] as &[&str]))).frost(&mut d, 0);
        let mut any = false;
        d.screens[0].layers.iter().for_each(|l| l.visit(&mut |l| any |= l.effects.glass.is_some()));
        assert!(!any);
        assert!(before.iter().zip(draw(&d)).all(|(a, b)| a.abs_diff(b) <= 1));
    }
}

fn picture(d: &mut Document, w: u32, h: u32, c: [u8; 4]) -> Id {
    let id = d.new_id();
    d.assets
        .insert(id, Arc::new(Asset { name: "絵".into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(c.repeat((w * h) as usize)) }));
    id
}

#[test]
fn a_picture_comes_out_of_the_frame_on_the_chosen_side() {
    let mut d = Document::new("枠", 200, 200, Some(Color::WHITE));
    let l = block(&mut d, 50.0, 80.0, 100.0, 80.0, BLUE);
    let id = l.id;
    d.screens[0].layers.push(l);
    d.layer_mut(id).unwrap().effects.strokes.push(Stroke { width: 6.0, color: Color::BLACK, corner: Default::default() });
    let slot = d.make_slot(id).unwrap();
    let a = picture(&mut d, 60, 140, [255, 0, 0, 255]);
    let p = d.fill_slot(slot, a).unwrap();
    d.layer_mut(p).unwrap().xf = Xf::at(70.0, 40.0);
    let plain = draw(&d);
    near(at(&plain, 200, 100, 60), [255; 4], 0);
    near(at(&plain, 200, 100, 77), [0, 0, 0, 255], 0);
    d.layer_mut(slot).unwrap().part_mut().unwrap().pop[1] = true;
    let px = draw(&d);
    // 上は枠の線より手前に出て、下は枠の中に残る
    near(at(&px, 200, 100, 60), [255, 0, 0, 255], 0);
    near(at(&px, 200, 100, 77), [255, 0, 0, 255], 0);
    near(at(&px, 200, 60, 77), [0, 0, 0, 255], 0);
    near(at(&px, 200, 100, 162), [0, 0, 0, 255], 0);
    near(at(&px, 200, 100, 172), [255; 4], 0);
    near(at(&px, 200, 100, 120), [255, 0, 0, 255], 0);
    // 使えない時の白黒は、飛び出した所にも効く
    let part = d.layer_mut(slot).unwrap().part_mut().unwrap();
    part.states = Some(States { off: Look { adjust: Adjust { saturation: 0.0, ..Default::default() }, ..Default::default() }, ..Default::default() });
    part.state = State::Off;
    let px = draw(&d);
    let (a, b) = (at(&px, 200, 100, 60), at(&px, 200, 100, 120));
    assert_eq!(a, b);
    assert!(a[0] == a[1] && a[1] == a[2] && a[0] < 200, "{a:?}");
}

#[test]
fn dots_stay_square_when_enlarged() {
    let mut d = Document::new("ドット", 64, 64, None);
    let flat: Vec<u8> = (0..16).flat_map(|i| if (i % 4 + i / 4) % 2 == 0 { [255, 0, 0, 255] } else { [0; 4] }).collect();
    let px = Cells::<4>::from_flat(0, 0, 0, 4, 4, &flat);
    let id = d.new_id();
    let mut l = Layer::new(id, Content::Paint { px: Arc::new(px) });
    l.crisp = true;
    l.transform(kurbo::Point::ZERO, 8.0, 0.0);
    d.screens[0].layers.push(l);
    let out = draw(&d);
    for (x, y) in (0..32).flat_map(|y| (0..32).map(move |x| (x, y))) {
        let on = (x / 8 + y / 8) % 2 == 0;
        near(at(&out, 64, x, y), if on { [255, 0, 0, 255] } else { [0; 4] }, 0);
    }
    assert_eq!(at(&out, 64, 33, 3)[3], 0);
}
