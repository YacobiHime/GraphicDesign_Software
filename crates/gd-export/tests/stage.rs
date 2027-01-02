//! 動くイベントCGの書き出しの検査。
//! `GD_FIGURE`にフォルダを渡すと、ブラウザーの絵と見比べるための、ソフト側の絵も残す（installer/scene-check.js を見る）。

use std::{path::Path, process::Command, sync::Arc};

use gd_core::*;
use gd_export::{ClipOptions, MotionFormat, Progress, WebOptions, scene_clips, scene_guess, scene_web_files, write_scene, write_web};
use gd_render::{Diorama, Scrap};
use gd_text::Fonts;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files::<&str>(&[]))
}
/// 合成モードと、塗り重ねたようなざらつき、開いた口の絵、雪ときらめきを足した物。JPEGになる。
fn hard() -> Document {
    let mut d = vista();
    let (w, h) = (1920u32, 1080u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let mut x = 7u32;
    for (i, c) in px.chunks_exact_mut(4).enumerate() {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let (u, v) = (i as u32 % w, i as u32 / w);
        let n = (x >> 27) as u8;
        c.copy_from_slice(&[40 + n + (u * 90 / w) as u8, 60 + n + (v * 120 / h) as u8, 120 + n, 255]);
    }
    let asset = Asset { name: "空".into(), width: w, height: h, origin: [0, 0], source: None, cut: None, warp: None, pixels: Arc::new(px) };
    let (a, l) = (d.new_id(), d.new_id());
    d.assets.insert(a, Arc::new(asset));
    let mut sky = Layer::new(l, Content::Image { asset: a, nine: None });
    (sky.name, sky.blend, sky.opacity) = ("塗り".into(), BlendMode::SoftLight, 0.7);
    let Content::Folder(f) = &mut d.screens[0].layers[0].content else { unreachable!() };
    f.children.insert(1, sky);
    let mut cg = d.screens[0].cg.take().unwrap();
    // 手前の枝に、特別な合成モードを掛ける
    d.screens[0].layers[3].blend = BlendMode::HardLight;
    let p = |x: f64, y: f64| [x, y];
    let open = {
        let mut l = Layer::new(d.new_id(), Content::Shape(Shape { w: 50.0, h: 40.0, radius: 20.0, fill: Fill::Solid(Color::hex(0x7a2030)), ..Default::default() }));
        (l.name, l.visible, l.xf) = ("開いた口".into(), false, Xf::at(850.0, 480.0));
        l
    };
    cg.folds.push(Fold {
        kind: FoldKind::Mouth,
        who: 1,
        layers: vec![],
        edge: [p(840.0, 490.0), p(870.0, 500.0), p(910.0, 486.0)],
        line: [p(840.0, 490.0), p(870.0, 500.0), p(910.0, 486.0)],
        thick: 6.0,
        show: Some(open.id),
    });
    let Content::Folder(f) = &mut d.screens[0].layers[2].content else { unreachable!() };
    f.children.push(open);
    cg.falls.extend([Fall::new(FallKind::Snow), Fall::new(FallKind::Twinkle)]);
    d.screens[0].cg = Some(cg);
    d
}

const SIZES: [(u32, u32); 3] = [(960, 540), (800, 600), (300, 650)];
/// 同じ順で呼んだ時の、時刻ごとのコマ。ブラウザーの側も、同じ順で呼ぶ。
fn story(cg: &Cg) -> Vec<CgFrame> {
    let mut p = Player::new(cg.clone());
    p.step(0.0);
    (0..5)
        .map(|i| {
            p.shot(i);
            match i {
                1 => p.talk(0, Talk::Level(0.8)),
                2 => p.fall(0, false),
                3 => p.look(Some([0.8, -0.5])),
                _ => {}
            }
            (0..40).map(|_| p.step(1.0 / 20.0)).last().unwrap()
        })
        .collect()
}
fn export(d: &Document, dir: &Path, percent: u32) -> gd_export::WebMade {
    write_scene(d, d.screens[0].id, "月<夜>", dir, &WebOptions { percent, back: false }, &fonts(), &Progress::default()).unwrap()
}

#[test]
fn a_scene_is_written_for_a_game() {
    let tmp = tempfile::tempdir().unwrap();
    for (d, name, jpeg) in [(vista(), "a", false), (hard(), "b", true)] {
        let dir = tmp.path().join(name);
        let made = export(&d, &dir, 50);
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        assert!(names.len() == made.files && names.iter().all(|n| scene_web_files().contains(&n.as_str())), "{names:?}");
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("figure.json")).unwrap()).unwrap();
        for s in json["sheets"].as_array().unwrap() {
            assert_eq!(s["alpha"].is_string(), jpeg, "{name}");
            for f in [&s["image"], &s["alpha"]].into_iter().filter_map(|v| v.as_str()) {
                let i = image::open(dir.join(f)).unwrap();
                assert_eq!([i.width(), i.height()], [s["size"][0].as_u64().unwrap() as u32, s["size"][1].as_u64().unwrap() as u32]);
            }
            assert_eq!(s["spots"].as_array().unwrap().len(), json["parts"].as_array().unwrap().len());
        }
        let text = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap();
        let types = text("scene.d.ts");
        assert!(types.contains(r#"export type ShotName = "ゆっくり寄る" | "静かに漂う""#) && types.contains(r#"export type EffectName = "花びら""#), "{types}");
        assert!(types.contains(if jpeg { "export type Person = 1;" } else { "export type Person = never;" }));
        assert!(!text("README.md").contains('@') && !types.contains('@') && text("index.html").contains("月&lt;夜&gt;"));
        // 目安は、実際の大きさから大きく外れない
        let s = Diorama::new(&d, d.screens[0].id, 0.4, fonts()).unwrap();
        let g = scene_guess(&d, d.screens[0].id, &s, &WebOptions { percent: 50, back: false });
        let k = g.bytes as f64 / made.bytes as f64;
        assert!((0.3..4.0).contains(&k), "{name} {} {}", g.bytes, made.bytes);
    }
    // 立ち絵のフォルダには書かず、その逆もしない
    let other = tmp.path().join("mina");
    let c = cast();
    write_web(&c, c.screens[0].id, "ミナ", &other, &WebOptions { percent: 15, back: false }, &fonts(), &Progress::default()).unwrap();
    let d = vista();
    let e = write_scene(&d, d.screens[0].id, "a", &other, &WebOptions::default(), &fonts(), &Progress::default()).unwrap_err();
    assert!(e.0.contains("動く立ち絵"), "{}", e.0);
    let e = write_web(&c, c.screens[0].id, "ミナ", &tmp.path().join("a"), &WebOptions::default(), &fonts(), &Progress::default()).unwrap_err();
    assert!(e.0.contains("イベントCG"), "{}", e.0);
}

/// くり返しの動画は、最後のコマの次に、最初のコマへ自然につながる。
#[test]
fn clips_loop_without_a_seam() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = vista();
    let cg = d.screens[0].cg.as_mut().unwrap();
    cg.shots.retain(|s| s.looped);
    cg.shots.truncate(1);
    cg.shots[0].secs = 2.0;
    let opt = ClipOptions { format: MotionFormat::Frames, fps: 12, shape: 2, height: 300 };
    let n = scene_clips(&d, d.screens[0].id, "月", &[0], tmp.path(), &opt, &fonts(), &Progress::default()).unwrap();
    assert_eq!(n, opt.frames(&d.screens[0].cg.as_ref().unwrap().shots[0]));
    let dir = std::fs::read_dir(tmp.path()).unwrap().next().unwrap().unwrap().path();
    let open = |i: usize| image::open(dir.join(format!("{i:04}.png"))).unwrap().to_rgba8();
    let far = |a: usize, b: usize| {
        let (a, b) = (open(a), open(b));
        assert_eq!((a.width(), a.height()), opt.size());
        a.iter().zip(b.iter()).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / a.len() as f64
    };
    let (seam, usual) = (far(n, 1), (1..n).map(|i| far(i, i + 1)).fold(0.0, f64::max));
    assert!(seam > 0.0 && seam <= usual * 1.3, "{seam} {usual}");
}

/// `figure.wasm`を本当に動かして、ソフトと同じ場所に点が来るか見る。Nodeのない所では飛ばす。
#[test]
fn the_module_moves_like_the_editor() {
    if Command::new("node").arg("--version").output().is_err() {
        return eprintln!("Nodeがないので飛ばす");
    }
    let tmp = tempfile::tempdir().unwrap();
    let d = hard();
    export(&d, tmp.path(), 50);
    let code = r#"
      const fs = require("fs"), dir = process.argv[1];
      const { size, cg, parts } = JSON.parse(fs.readFileSync(dir + "/figure.json"));
      const w = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(dir + "/figure.wasm")), {}).exports;
      const text = new TextEncoder().encode(JSON.stringify({ size, cg, parts }));
      const to = w.fig_text(text.length);
      new Uint8Array(w.memory.buffer, to, text.length).set(text);
      const n = w.fig_load();
      w.fig_view(360 / 780);
      w.fig_step(0);
      const out = [0, 1, 2, 3, 4].map((i) => {
        w.fig_shot(i);
        if (i === 1) w.fig_talk(2, 0.8, 0);
        if (i === 2) w.fig_fall(0, 0);
        if (i === 3) w.fig_look(1, 0.8, -0.5);
        for (let t = 0; t < 40; t++) w.fig_step(1 / 20);
        return { shown: [...new Uint8Array(w.memory.buffer, w.fig_shown(), parts.length)], points: [...new Float32Array(w.memory.buffer, w.fig_points(), n * 2)], camera: w.fig_camera() };
      });
      console.log(JSON.stringify(out));
    "#;
    let out = Command::new("node").args(["-e", code]).arg(tmp.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let got: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    let s = Diorama::for_web(&d, d.screens[0].id, 0.5, fonts()).unwrap();
    let view = s.cg.view(360.0 / 780.0, s.art);
    for (i, (f, got)) in story(&s.cg).iter().zip(&got).enumerate() {
        assert_eq!(got["camera"].as_i64().unwrap() / 2, i as i64);
        let lens = Lens::new(&s.cg, f, view, s.art);
        let mut at = 0;
        for (k, (_, scrap)) in s.scraps().enumerate() {
            let pts: Vec<kurbo::Point> = match scrap {
                Scrap::Flat { flat, .. } => {
                    let c = Cloth::new(flat.clone(), &s.cg);
                    assert_eq!(got["shown"][k].as_u64().unwrap() == 1, c.seen(f), "{i} {k}");
                    if c.seen(f) { c.points(&s.cg, f, &lens) } else { vec![kurbo::Point::new(f64::NAN, 0.0); c.len()] }
                }
                Scrap::Fall { fall, front, .. } => (0..s.cg.falls[fall].many(front))
                    .flat_map(|n| if f.fade[fall] > 0.0 { s.cg.falls[fall].flake(n, front, s.art, f, &lens).at } else { [kurbo::Point::new(f64::NAN, 0.0); 4] })
                    .collect(),
            };
            for q in pts {
                let (x, y) = (got["points"][at].as_f64().unwrap(), got["points"][at + 1].as_f64().unwrap());
                assert!(q.x.is_nan() || ((x - q.x).abs() < 2e-3 && (y - q.y).abs() < 2e-3), "{i} {k}：{x},{y} {q:?}");
                at += 2;
            }
        }
        assert_eq!(at, got["points"].as_array().unwrap().len());
    }
}

/// ブラウザーで見比べるための物を作る。
#[test]
#[ignore]
fn save_for_the_browser() {
    let out = std::path::PathBuf::from(std::env::var_os("GD_FIGURE").expect("GD_FIGUREにフォルダを渡す"));
    std::fs::create_dir_all(out.join("soft")).unwrap();
    for (name, d) in [("vista", vista()), ("hard", hard())] {
        export(&d, &out.join(name), 50);
        let mut s = Diorama::new(&d, d.screens[0].id, 0.5, fonts()).unwrap();
        for (k, size) in SIZES.into_iter().enumerate() {
            let view = s.cg.view(size.0 as f64 / size.1 as f64, s.art);
            for (i, f) in story(&s.cg.clone()).iter().enumerate() {
                gd_io::write_png(&out.join("soft").join(format!("{name}-{k}-{i}.png")), size.0, size.1, &s.draw(f, view, size)).unwrap();
            }
        }
    }
}
