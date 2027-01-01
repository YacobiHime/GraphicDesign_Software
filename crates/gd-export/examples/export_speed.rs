//! 大きな絵を書き出す速さ。`cargo run --release -p gd-export --example export_speed`

use std::{sync::Arc, time::Instant};

use gd_core::*;

fn main() {
    let mut d = Document::new("大きな絵", 4000, 4000, Some(Color::WHITE));
    for n in 0..20u32 {
        let (w, h) = (3000u32, 3000u32);
        let px: Vec<u8> = (0..h)
            .flat_map(|y| {
                (0..w).flat_map(move |x| {
                    let v = (x * 7 + y * 13 + n * 40) ^ (x * y >> 9);
                    [v as u8, (v >> 3) as u8, (v >> 5) as u8, if (x / 200 + y / 200 + n).is_multiple_of(3) { 255 } else { 90 }]
                })
            })
            .collect();
        let id = d.new_id();
        d.assets.insert(id, Arc::new(Asset { name: "絵".into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }));
        let l = d.new_id();
        let mut l = Layer::new(l, Content::Image { asset: id, nine: None });
        l.xf = Xf::at(n as f64 * 50.0, n as f64 * 40.0);
        d.screens[0].layers.push(l);
    }
    let fonts = Arc::new(gd_text::Fonts::from_files::<&str>(&[]));
    let t = Instant::now();
    let b = gd_export::psd(&d, 0, &fonts).unwrap();
    println!("PSD {:.1}秒 {}MB", t.elapsed().as_secs_f64(), b.len() >> 20);
    let t = Instant::now();
    let s = gd_export::svg(&d, 0, &fonts).unwrap();
    println!("SVG {:.1}秒 {}MB", t.elapsed().as_secs_f64(), s.text.len() >> 20);
}
