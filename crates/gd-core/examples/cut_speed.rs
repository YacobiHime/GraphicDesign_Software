//! 大きい絵で、透明にするのに掛かる時間を測る。

use std::{sync::Arc, time::Instant};

use gd_core::*;

fn main() {
    let (w, h) = (4000u32, 6000u32);
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            let r = (x - 2000.0).hypot(y - 3000.0);
            let v = if r < 1500.0 && ((x / 40.0).sin() * (y / 50.0).cos()).abs() < 0.1 { 20 } else { 255 };
            [v, v, if r < 1500.0 { v / 2 } else { v }, 255]
        })
        .collect();
    let a = Asset { name: String::new(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) };
    let time = |name: &str, f: &dyn Fn()| {
        let t = Instant::now();
        f();
        println!("{name}: {:?}", t.elapsed());
    };
    time("線を調べる", &|| drop(a.guess_line()));
    time("線だけ", &|| drop(a.with_cut(Some(Cut::Line { faint: 3.0, strong: 10.0, color: None, even: false }))));
    time("線だけ（むら）", &|| drop(a.with_cut(Some(Cut::Line { faint: 3.0, strong: 10.0, color: Some(Color::BLACK), even: true }))));
    time("背景を調べる", &|| drop(a.guess_back()));
    for all in [false, true] {
        time("背景", &|| drop(a.with_cut(Some(Cut::Back { color: Color::WHITE, limit: 5.0, all, spots: vec![] }))));
    }
}
