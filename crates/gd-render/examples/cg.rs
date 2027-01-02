//! 動くイベントCGの見本を、目で見るための絵にする。`cargo run -p gd-render --example cg -- 出力フォルダ`
use std::{sync::Arc, time::Instant};

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("出力フォルダ"));
    std::fs::create_dir_all(&dir).unwrap();
    let d = gd_core::vista();
    let fonts = Arc::new(gd_text::Fonts::system());
    let mut v = gd_render::Diorama::new(&d, 1, 0.5, fonts).unwrap();
    for (n, (shot, t, aspect)) in [(0, 0.0, 16.0 / 9.0), (0, 12.0, 16.0 / 9.0), (0, 12.0, 9.0 / 19.5), (3, 5.0, 4.0 / 3.0)].into_iter().enumerate() {
        let view = v.cg.view(aspect, v.art);
        let f = v.cg.frame(Some(shot), t, None);
        let h = 540u32;
        let size = ((h as f64 * aspect) as u32, h);
        let now = Instant::now();
        let px = v.draw(&f, view, size);
        println!("{n} {size:?} {:?}", now.elapsed());
        image::save_buffer(dir.join(format!("{n}.png")), &px, size.0, size.1, image::ColorType::Rgba8).unwrap();
    }
    let view = v.cg.view(16.0 / 9.0, v.art);
    for (n, shut) in [0.0, 0.5, 1.0].into_iter().enumerate() {
        let mut f = v.cg.frame(None, 1.0, None);
        f.shut = vec![shut; 2];
        f.cam = Some(gd_core::Cam { at: [v.art[0] * 0.48, v.art[1] * 0.38], zoom: 2.6 });
        let px = v.draw(&f, view, (960, 540));
        image::save_buffer(dir.join(format!("eye{n}.png")), &px, 960, 540, image::ColorType::Rgba8).unwrap();
    }
}
