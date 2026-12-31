//! 動く立ち絵の書き出しの検査。作ったファイルを読み直して確かめる。

use std::sync::{Arc, atomic::Ordering::Relaxed};

use gd_core::*;
use gd_export::*;
use gd_text::Fonts;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files::<&str>(&[]))
}
fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}
fn takes() -> Vec<Take> {
    let all = presets();
    let mut a = all[0].clone();
    a.stretch(1.0);
    let mut b = all.iter().find(|t| !t.looped).unwrap().clone();
    b.stretch(0.8);
    vec![a, b]
}
fn write(d: &std::path::Path, opt: MotionOptions) -> usize {
    let doc = figure();
    let p = Progress::default();
    let n = write_motion(&doc, doc.screens[0].id, "立ち絵", &takes(), d, &opt, &fonts(), &p).unwrap();
    assert!(p.done.load(Relaxed) == p.all.load(Relaxed) && p.all.load(Relaxed) > 0);
    // 書きかけのファイルを残さない
    assert!(std::fs::read_dir(d).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().ends_with(".tmp")));
    n
}
/// 動くPNGを、見る側と同じ決まりで1コマずつ組み立てる
fn play(path: &std::path::Path) -> (usize, usize, u32, Vec<Vec<u8>>, f64) {
    let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap())).read_info().unwrap();
    let (w, h) = (r.info().width as usize, r.info().height as usize);
    let a = *r.info().animation_control().unwrap();
    let (mut canvas, mut shots, mut secs) = (vec![0u8; w * h * 4], vec![], 0.0);
    for _ in 0..a.num_frames {
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut buf).unwrap();
        let f = *r.info().frame_control().unwrap();
        secs += f.delay_num as f64 / f.delay_den as f64;
        for y in 0..f.height as usize {
            let (s, d, n) = (y * f.width as usize * 4, ((y + f.y_offset as usize) * w + f.x_offset as usize) * 4, f.width as usize * 4);
            canvas[d..d + n].copy_from_slice(&buf[s..s + n]);
        }
        shots.push(canvas.clone());
    }
    (w, h, a.num_plays, shots, secs)
}

#[test]
fn moving_png_and_frames_show_the_same_thing() {
    let (a, b) = (dir(), dir());
    let (a, b) = (a.path(), b.path());
    let opt = MotionOptions { fps: 10, percent: 20, ..Default::default() };
    std::thread::scope(|s| {
        s.spawn(|| assert_eq!(write(a, opt.clone()), 2));
        s.spawn(|| assert_eq!(write(b, MotionOptions { format: MotionFormat::Frames, ..opt.clone() }), 18));
    });
    let files = motion_files("立ち絵", &takes(), MotionFormat::Apng);
    let folders = motion_files("立ち絵", &takes(), MotionFormat::Frames);
    for (i, (f, d)) in files.iter().zip(&folders).enumerate() {
        let (w, h, plays, shots, secs) = play(&a.join(f));
        assert_eq!((shots.len(), plays), ([10, 8][i], [0, 1][i]));
        assert!((secs - [1.0, 0.8][i]).abs() < 0.02, "{secs}");
        // 余白を切り取ってある
        assert!(w < 200 && h < 240);
        for (n, s) in shots.iter().enumerate() {
            let p = gd_io::open_picture(&b.join(d).join(format!("{:04}.png", n + 1))).unwrap();
            assert_eq!((p.width as usize, p.height as usize), (w, h));
            assert!(*p.pixels == *s, "{f} {n}コマ目が違う");
        }
        assert!(shots[0] != shots[4]);
    }
}

#[test]
fn gif_and_sheet_can_be_read_back() {
    let (a, b) = (dir(), dir());
    let (a, b) = (a.path(), b.path());
    let opt = MotionOptions { fps: 15, percent: 15, ..Default::default() };
    std::thread::scope(|s| {
        s.spawn(|| write(a, MotionOptions { format: MotionFormat::Gif, ..opt.clone() }));
        s.spawn(|| assert_eq!(write(b, MotionOptions { format: MotionFormat::Sheet, ..opt.clone() }), 4));
    });
    let gifs = motion_files("立ち絵", &takes(), MotionFormat::Gif);
    let sheets = motion_files("立ち絵", &takes(), MotionFormat::Sheet);
    let mut o = gif::DecodeOptions::new();
    o.set_color_output(gif::ColorOutput::RGBA);
    let mut r = o.read_info(std::fs::File::open(a.join(&gifs[0])).unwrap()).unwrap();
    let (gw, gh) = (r.width() as usize, r.height() as usize);
    let (mut n, mut time) = (0, 0);
    while let Some(f) = r.read_next_frame().unwrap() {
        (n, time) = (n + 1, time + f.delay as i32);
        assert_eq!(f.dispose, gif::DisposalMethod::Background);
    }
    assert_eq!((n, time, r.repeat()), (15, 100, gif::Repeat::Infinite));
    let j: serde_json::Value = serde_json::from_slice(&std::fs::read(b.join(&sheets[0]).with_extension("json")).unwrap()).unwrap();
    let p = gd_io::open_picture(&b.join(&sheets[0])).unwrap();
    let at = |k: &str| j[k].as_u64().unwrap() as usize;
    let (fw, fh) = (j["frame"][0].as_u64().unwrap() as usize, j["frame"][1].as_u64().unwrap() as usize);
    assert_eq!((fw, fh), (gw, gh));
    assert_eq!((at("count"), j["loop"].as_bool(), j["image"].as_str()), (15, Some(true), Some(&*sheets[0])));
    assert_eq!((p.width as usize, p.height as usize), (fw * at("columns"), fh * 15usize.div_ceil(at("columns"))));
    // 2つ目の動きも、1コマの大きさは同じ
    let k: serde_json::Value = serde_json::from_slice(&std::fs::read(b.join(&sheets[1]).with_extension("json")).unwrap()).unwrap();
    assert_eq!(k["frame"], j["frame"]);
}

#[test]
fn problems_are_told_and_old_files_stay() {
    let d = dir();
    let d = d.path();
    let doc = figure();
    let id = doc.screens[0].id;
    let opt = MotionOptions { fps: 10, percent: 10, trim: false, ..Default::default() };
    let file = d.join(&motion_files("a", &takes(), opt.format)[0]);
    std::fs::write(&file, b"old").unwrap();
    // 途中でやめる
    let p = Progress::default();
    p.stop.store(true, Relaxed);
    assert!(write_motion(&doc, id, "a", &takes(), d, &opt, &fonts(), &p).unwrap_err().0.contains("やめました"));
    assert_eq!(std::fs::read(&file).unwrap(), b"old");
    assert_eq!(std::fs::read_dir(d).unwrap().count(), 1);
    // 動かせる物がない
    let mut none = doc.clone();
    none.screens[0].layers.iter_mut().for_each(|l| l.role = None);
    assert!(write_motion(&none, id, "a", &takes(), d, &opt, &fonts(), &Progress::default()).unwrap_err().0.contains("パーツ"));
    // 並べると大きすぎる
    assert_eq!(columns(600, 1000, 1200), None);
    assert!(columns(24, 500, 600).is_some_and(|c| c * 500 <= SHEET_MAX));
    // 同じ名前の動きは、別のファイルになる
    let t = vec![takes()[0].clone(), takes()[0].clone()];
    let f = motion_files("a", &t, MotionFormat::Gif);
    assert!(f[0] != f[1]);
}

#[test]
fn the_sai2_draft_has_an_empty_layer_for_each_part() {
    let parts: Vec<Role> = Role::ALL.iter().copied().filter(|r| r.need(Goal::Bust) != Need::Free).collect();
    let b = draft_psd(&parts, 1500, 1800, &fonts()).unwrap();
    let f = ag_psd::read_psd(&b, &Default::default()).unwrap();
    let list = f.children.unwrap();
    let names: Vec<String> = list.iter().map(|l| l.additional_info.name.clone().unwrap()).collect();
    assert_eq!((f.width, f.height, names.len()), (1500.0, 1800.0, parts.len() + 1));
    for r in &parts {
        let l = list.iter().find(|l| l.additional_info.name.as_deref() == Some(r.name())).unwrap_or_else(|| panic!("{}がない: {names:?}", r.name()));
        assert!(l.image_data.as_ref().is_none_or(|i| i.width == 0 || i.height == 0));
        // 描き終えて読み込むと、名前から同じ役割になる
        assert_eq!(Role::guess(r.name()), Some(*r));
    }
    let at = |r: Role| names.iter().position(|n| n == r.name()).unwrap();
    assert!(at(Role::HairBack) < at(Role::Face) && at(Role::Face) < at(Role::White) && at(Role::White) < at(Role::HairFront));
    let guide = list.last().unwrap();
    assert!(guide.children.as_ref().is_some_and(|c| c.len() > 10) && guide.opacity.unwrap() < 0.5);
}

#[test]
#[ignore = "人が見るためのファイルを作る"]
fn samples_to_look_at() {
    let Some(d) = std::env::var_os("GD_OUT").map(std::path::PathBuf::from) else { return };
    let parts: Vec<Role> = Role::ALL.to_vec();
    let b = draft_psd(&parts, 2000, 2400, &fonts()).unwrap();
    std::fs::write(d.join("draft.psd"), &b).unwrap();
    let doc = figure();
    let t = presets();
    let some: Vec<Take> = t.iter().filter(|t| ["待機", "話す", "喜ぶ"].contains(&&*t.name)).cloned().collect();
    for format in [MotionFormat::Apng, MotionFormat::Gif] {
        let start = std::time::Instant::now();
        write_motion(&doc, 1, "見本", &some, &d, &MotionOptions { format, ..Default::default() }, &fonts(), &Progress::default()).unwrap();
        println!("{format:?} {:.1?}", start.elapsed());
    }
}
