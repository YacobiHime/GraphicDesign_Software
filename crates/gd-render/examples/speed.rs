//! 大きな絵での速さと、見た目の確認。`cargo run --release -p gd-render --example speed -- 出力先 書体...`
use std::{sync::Arc, time::Instant};

use gd_core::*;
use gd_render::Renderer;
use gd_text::Fonts;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("出力先のフォルダ");
    let files: Vec<String> = args.collect();
    let fonts = Arc::new(Fonts::from_files(&files));
    let mut d = Document::new("画面", 4000, 4000, Some(Color::hex(0x1b2057)));
    for i in 0..18u32 {
        let px: Vec<u8> = (0..4000u32 * 4000)
            .flat_map(|p| {
                let (x, y) = (p % 4000, p / 4000);
                [(x / 16) as u8, (y / 16) as u8, (i * 14) as u8, if (x / 200 + y / 200 + i) % 3 == 0 { 200 } else { 0 }]
            })
            .collect();
        let a = d.new_id();
        d.assets.insert(a, Arc::new(Asset { name: format!("絵{i}"), width: 4000, height: 4000, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }));
        let id = d.new_id();
        let mut l = Layer::new(id, Content::Image { asset: a, nine: None });
        l.blend = BlendMode::ALL[(i as usize * 2 + 2) % 12];
        d.screens[0].layers.push(l);
    }
    let mut text = |s: &str, font: &str, style: usize, x: f64, y: f64, vertical: bool| {
        let id = d.new_id();
        let fill = STYLES[style].fill.unwrap_or(Fill::Solid(Color::WHITE));
        let t = Text { text: s.into(), font: font.into(), weight: 700, size: 300.0, fill, align: Align::Start, vertical, line_height: 1.15, spacing: 0.0, ..Default::default() };
        let mut l = Layer::new(id, Content::Text(t));
        (l.xf, l.effects) = (Xf::at(x, y), (STYLES[style].effects)(300.0 / 80.0));
        d.screens[0].layers.push(l);
        id
    };
    let logo = text("月夜の\n魔法使い", "Dela Gothic One", 2, 200.0, 200.0, false);
    for (i, s) in ["白フチ", "金色の", "ネオン", "ポップ"].iter().enumerate() {
        text(s, "M PLUS Rounded 1c", [1, 3, 4, 5][i], 200.0 + (i % 2) as f64 * 1300.0, 1300.0 + (i / 2) as f64 * 500.0, false);
    }
    text("「縦書き」は、\n12月のABC…\nラーメンー！？", "Shippori Mincho", 1, 3700.0, 300.0, true);
    let mut r = Renderer::new(fonts);
    let t = Instant::now();
    let s0 = r.scenes(&d).remove(0);
    println!("全レイヤーを画素にする {:?}", t.elapsed());
    let t = Instant::now();
    s0.tile(2, 0, 0);
    println!("縮小版を作る {:?}", t.elapsed());
    let t = Instant::now();
    let px = s0.flatten();
    println!("4000x4000を24レイヤー合成 {:?}", t.elapsed());
    for (name, id) in [("ロゴ", logo), ("全面の絵", d.screens[0].layers[0].id)] {
        let before = r.scenes(&d).remove(0);
        let t = Instant::now();
        d.layer_mut(id).unwrap().xf.x += 37.0;
        let s = r.scenes(&d).remove(0);
        let c = s.changed(&before).unwrap();
        let tiles: Vec<(u32, u32)> = (0..4).flat_map(|y| (0..4).map(move |x| (x, y))).filter(|(x, y)| ((*x * 1024) as i32) < c[2] && ((*y * 1024) as i32) < c[3]).collect();
        use rayon::prelude::*;
        tiles.par_iter().for_each(|&(x, y)| drop(s.tile(2, x, y)));
        println!("{name}を動かして、画面分{}枚を描き直す {:?}", tiles.len(), t.elapsed());
    }
    // 描いた絵を足して、ブラシで描く速さを測る
    let id = d.new_id();
    d.screens[0].layers.push(Layer::new(id, Content::Paint { px: Arc::default() }));
    let mut before = r.scenes(&d).remove(0);
    before.tile(2, 0, 0);
    let mut trace = brush::Trace::new(kurbo::Affine::IDENTITY, 0.0, 0.3, [0, 0, 4000, 4000]);
    let blank = Arc::new(Cells::<4>::new(0));
    let (mut now, mut worst, t) = ((*blank).clone(), 0.0f64, Instant::now());
    for i in 0..120 {
        let t = Instant::now();
        let a = i as f64 * 0.11;
        trace.push(brush::Tip { at: kurbo::Point::new(2000.0 + a.cos() * a * 110.0, 2000.0 + a.sin() * a * 110.0), size: 40.0, flow: 1.0 });
        trace.apply(&blank, &mut now, brush::paint(Color::WHITE, 1.0));
        d.layer_mut(id).unwrap().content = Content::Paint { px: Arc::new(now.clone()) };
        let s = r.scenes(&d).remove(0);
        if let Some(c) = s.changed(&before) {
            use rayon::prelude::*;
            let tiles: Vec<(u32, u32)> = gd_core::cells_in(c.map(|v| v / 8)).map(|(y, x)| (x as u32, y as u32)).collect();
            tiles.par_iter().for_each(|&(x, y)| drop(s.tile(2, x / 2, y / 2)));
        }
        before = s;
        worst = worst.max(t.elapsed().as_secs_f64());
    }
    println!("ブラシの1コマ 平均{:?} 最も遅い時{:.1}ms", t.elapsed() / 120, worst * 1000.0);
    for (name, blur) in [("弱い", 8.0), ("強い", 200.0)] {
        let t = Instant::now();
        let id = d.screens[0].layers[0].id;
        d.layer_mut(id).unwrap().effects.blur = blur;
        r.scenes(&d);
        println!("4000x4000の絵の{name}ぼかし {:?}", t.elapsed());
    }
    let img = image::RgbaImage::from_raw(4000, 4000, px).unwrap();
    image::imageops::resize(&img, 1400, 1400, image::imageops::Triangle).save(format!("{out}/speed.png")).unwrap();
}
