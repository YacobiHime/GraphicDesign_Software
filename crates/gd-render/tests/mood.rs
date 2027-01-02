//! 雰囲気のセットを、見本の人物に載せて見る。`GD_MOODS=フォルダ cargo test -p gd-render --test mood -- --ignored`

use std::{path::PathBuf, sync::Arc};

use gd_core::{kurbo::Point, *};
use gd_render::Renderer;
use gd_text::Fonts;
use rayon::prelude::*;

fn draw(d: &Document) -> Vec<u8> {
    Renderer::new(Arc::new(Fonts::from_files(&[] as &[&str]))).scenes(d).remove(0).flatten()
}
/// 見本の人物と、その前後に置いたセット。
fn scene(k: &MoodKit, colors: [Color; 6], flow: Option<Flow>, w: u32, h: u32) -> Document {
    let mut d = Document::new(k.name, w, h, Some(Color::WHITE));
    let (fw, fh) = (w as f64, h as f64);
    // 顔と体のおおよその場所
    let s = (fh / 1200.0 * 0.94).min(fw / 1000.0 * 1.2);
    let (x, y) = (fw / 2.0 - 500.0 * s, fh - 1200.0 * s);
    let at = |cx: f64, cy: f64, rx: f64, ry: f64| [(x + cx * s) / fw, (y + cy * s) / fh, rx * s / fw, ry * s / fh];
    let space = Space { face: Some(at(500.0, 420.0, 200.0, 230.0)), person: Some(at(500.0, 680.0, 300.0, 560.0)) };
    let put = |d: &mut Document, front| {
        let m = Mood { space, flow, ..k.half(front) };
        if !m.bits.is_empty() {
            let c = Craft { make: Make::Mood(m), seed: 1, at: Xf::default(), w: fw, h: fh, colors: colors.to_vec() };
            let l = c.folder(d, k.name, "");
            d.screens[0].layers.push(l);
        }
    };
    put(&mut d, false);
    let mut who = figure().screens.remove(0).layers;
    who.iter_mut().for_each(|l| {
        l.transform(Point::ZERO, s, 0.0);
        l.translate(Point::new(x, y).to_vec2());
        l.visit_mut(&mut |l| l.id = d.new_id());
    });
    let f = Layer { blend: BlendMode::Normal, ..Layer::new(d.new_id(), Content::Folder(Folder::new(who))) };
    d.screens[0].layers.push(f);
    put(&mut d, true);
    d
}

#[test]
fn moods_are_seen_behind_and_before() {
    let k = mood_named("ポップな図形").unwrap();
    let d = scene(k, k.colors, None, 300, 400);
    let (all, mut plain) = (draw(&d), d.clone());
    plain.screens[0].layers.retain(|l| l.craft().is_none());
    let px = draw(&plain);
    let changed = (0..px.len() / 4).filter(|&i| px[i * 4..][..4] != all[i * 4..][..4]).count();
    assert!(changed > 300 * 400 / 3, "{changed}");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn sheet() {
    let dir = PathBuf::from(std::env::var("GD_MOODS").expect("GD_MOODSに、置く所を書く"));
    std::fs::create_dir_all(&dir).unwrap();
    let mine = {
        let (d, who) = (figure(), draw(&figure()));
        assert_eq!(who.len(), (d.screens[0].width * d.screens[0].height * 4) as usize);
        palette(&who).unwrap()
    };
    let save = |name: String, d: Document| {
        let s = &d.screens[0];
        image::save_buffer(dir.join(name), &draw(&d), s.width, s.height, image::ColorType::Rgba8).unwrap();
    };
    moods().par_iter().enumerate().for_each(|(i, k)| {
        save(format!("a{i:02}.png"), scene(k, k.colors, None, 750, 1000));
        save(format!("b{i:02}.png"), scene(k, mine, None, 750, 1000));
        save(format!("c{i:02}.png"), scene(k, k.colors, Some(Flow::Near), 1280, 720));
    });
}
