//! 動く立ち絵の、Web用の書き出しの検査。
//! `GD_FIGURE`にフォルダを渡すと、ブラウザーの絵と見比べるための、ソフト側の絵も残す（installer/figure-check.js を見る）。

use std::{path::Path, process::Command, sync::Arc};

use gd_core::*;
use gd_export::{FIGURE_WASM, Progress, WebOptions, web_files, web_guess, write_web};
use gd_render::Puppet;
use gd_text::Fonts;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files::<&str>(&[]))
}

/// 合成モード、薄さ、フォルダ、クリッピングを、一通り混ぜた立ち絵。
fn hard() -> Document {
    let mut d = cast();
    let modes = [
        BlendMode::Overlay,
        BlendMode::LinearDodge,
        BlendMode::ColorBurn,
        BlendMode::SoftLight,
        BlendMode::Luminosity,
        BlendMode::HardMix,
        BlendMode::Difference,
        BlendMode::Divide,
    ];
    let mut made = vec![];
    for (i, m) in modes.into_iter().enumerate() {
        let mut l =
            Layer::new(d.new_id(), Content::Shape(Shape { w: 90.0, h: 150.0, radius: 30.0, fill: Fill::Solid(Color::hex(0xd08040 + i as u32 * 0x1020)), ..Default::default() }));
        (l.name, l.blend, l.opacity, l.fill) = (m.name().into(), m, 0.8, if i % 2 == 0 { 0.7 } else { 1.0 });
        (l.role, l.ps_alpha) = (Some(Role::Body), i % 3 == 0);
        l.xf = Xf::at(280.0 + i as f64 * 60.0, 860.0 + (i % 3) as f64 * 40.0);
        made.push(l);
    }
    // 前髪の上に、クリッピングで色を重ねる
    let mut shade = Layer::new(d.new_id(), Content::Shape(Shape { w: 420.0, h: 120.0, radius: 0.0, fill: Fill::Solid(Color::hex(0x3050ff)), ..Default::default() }));
    (shade.name, shade.clip, shade.blend, shade.opacity) = ("髪の影".into(), true, BlendMode::ColorDodge, 0.6);
    shade.xf = Xf::at(290.0, 300.0);
    // 丸ごと薄くしたフォルダ
    let tail = made.split_off(5);
    let mut f = Layer::new(d.new_id(), Content::Folder(Folder::new(tail)));
    (f.name, f.opacity, f.blend, f.role) = ("飾り".into(), 0.75, BlendMode::Normal, Some(Role::Swing));
    let s = &mut d.screens[0].layers;
    let hair = s.iter().rposition(|l| l.name == "前髪").unwrap();
    s.insert(hair + 1, shade);
    s.extend(made);
    s.push(f);
    d
}

/// 同じ順で場面を呼んだ時の、時刻ごとのコマ。ブラウザーの側も、同じ順で呼ぶ。
fn story(script: &Script) -> Vec<(String, Frame, Worn)> {
    let mut a = Actor::new(script.clone());
    a.step(0.0);
    let mut out = vec![];
    let cue = |a: &mut Actor, n: &str| assert!(a.cue(a.script.cues.iter().position(|c| c.name == n).unwrap()));
    for (i, name) in ["考える", "王手をかけられた", "あいさつ", "勝ち", "負け"].into_iter().enumerate() {
        cue(&mut a, name);
        if i == 3 {
            a.feel(Some(1));
            a.mood(-0.8);
            let s = a.script.switches[1].clone();
            a.wear(s.id, Some(s.options[0].0));
        }
        let mut f = Frame::default();
        for _ in 0..24 {
            f = a.step(1.0 / 30.0);
        }
        out.push((format!("{i}-{name}"), f, a.worn().clone()));
    }
    out
}

fn export(d: &Document, name: &str, dir: &Path, percent: u32) -> gd_export::WebMade {
    write_web(d, d.screens[0].id, name, dir, &WebOptions { percent, back: false }, &fonts(), &Progress::default()).unwrap()
}

/// 計算を変えたのに、ゲームに入れる方を作り直していなければ、ここで分かる。
#[test]
fn the_game_uses_the_same_rules_as_the_editor() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for c in ["gd-rig", "gd-figure"] {
        let mut list: Vec<_> = std::fs::read_dir(root.join(c).join("src")).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "rs")).collect();
        list.sort();
        for f in list {
            std::fs::read(f).unwrap().into_iter().filter(|b| *b != b'\r').for_each(|b| h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        }
    }
    let mark = include_str!("../src/web/figure.mark").trim();
    assert_eq!(mark, format!("{h:016x}"), "動きの計算が変わりました。python3 installer/figure.py を動かしてください");
    assert_eq!(&FIGURE_WASM[..4], b"\0asm");
}

#[test]
fn everything_for_a_game_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("mina");
    let d = cast();
    let made = export(&d, "ミナ<1>", &dir, 50);
    let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    assert!(names.len() == made.files && names.iter().all(|n| web_files().contains(&n.as_str())), "{names:?}");
    assert!(made.percent == 50 && made.bytes > 100_000);
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("figure.json")).unwrap()).unwrap();
    assert_eq!(json["name"], "ミナ<1>");
    let n = json["parts"].as_array().unwrap().len();
    for s in json["sheets"].as_array().unwrap() {
        let image = image::open(dir.join(s["image"].as_str().unwrap())).unwrap();
        assert_eq!([image.width(), image.height()], [s["size"][0].as_u64().unwrap() as u32, s["size"][1].as_u64().unwrap() as u32]);
        assert_eq!(s["spots"].as_array().unwrap().len(), n);
    }
    // 名前の型と、見本の場所
    let types = std::fs::read_to_string(dir.join("figure.d.ts")).unwrap();
    assert!(types.contains(r#"export type FaceName = "ふつう" | "笑顔";"#) && types.contains(r#""リボン": "青" | "赤";"#) && !types.contains(r#""表情":"#), "{types}");
    let text = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap();
    for n in ["figure.d.ts", "README.md", "index.html"] {
        assert!(!text(n).contains('@') || n == "README.md" || text(n).matches('@').count() == text(n).matches("@media").count(), "{n}に、埋めていない所がある");
    }
    assert!(text("README.md").contains("./mina/figure.js") && !text("README.md").contains("@NAME@"));
    assert!(text("index.html").contains("ミナ&lt;1&gt;"));
    assert!(text("LICENSES.txt").contains("kurbo") && !text("LICENSES.txt").contains("GNU"));
    // もう一度、小さく書き出すと、いらなくなった絵を残さない
    let old = dir.join("parts-small.png");
    std::fs::write(&old, b"old").unwrap();
    export(&d, "ミナ", &dir, 20);
    assert!(!old.exists());
    // ゲームのページがある場所には、書かない
    let game = tmp.path().join("game");
    std::fs::create_dir(&game).unwrap();
    std::fs::write(game.join("index.html"), b"my game").unwrap();
    let e = write_web(&d, d.screens[0].id, "ミナ", &game, &WebOptions::default(), &fonts(), &Progress::default()).unwrap_err();
    assert!(e.0.contains("index.html") && std::fs::read(game.join("index.html")).unwrap() == b"my game");
    assert_eq!(std::fs::read_dir(&game).unwrap().count(), 1);
}

#[test]
fn heavy_figures_are_told_before_writing() {
    let mut d = hard();
    let id = d.screens[0].id;
    for k in [FinishKind::Rays, FinishKind::Grain, FinishKind::Tint] {
        let n = d.new_id();
        d.screens[0].layers.push(Layer::new(n, Content::Finish(Finish::new(k))));
    }
    let p = Puppet::new(&d, id, 0.5, fonts()).unwrap();
    let g = web_guess(&d, id, &p, &WebOptions { percent: 100, back: false });
    let all = g.notes.join("\n");
    assert!(all.contains("差し込む光") && all.contains("粒子") && !all.contains("色味") && all.contains("特別な合成モード"), "{all}");
    assert!(g.percent == 100 && g.memory[0] >= g.memory[1]);
    // 目安は、実際の大きさから大きく外れない
    let tmp = tempfile::tempdir().unwrap();
    let g = web_guess(&d, id, &p, &WebOptions { percent: 50, back: false });
    let made = export(&d, "a", tmp.path(), 50);
    let k = g.bytes as f64 / made.bytes as f64;
    assert!((0.4..3.5).contains(&k), "{} {}", g.bytes, made.bytes);
}

/// `figure.wasm`を本当に動かして、ソフトと同じ場所に点が来るか見る。Nodeのない所では飛ばす。
#[test]
fn the_module_moves_like_the_editor() {
    if Command::new("node").arg("--version").output().is_err() {
        return eprintln!("Nodeがないので飛ばす");
    }
    let tmp = tempfile::tempdir().unwrap();
    let d = hard();
    export(&d, "a", tmp.path(), 50);
    let code = r#"
      const fs = require("fs"), dir = process.argv[1];
      const info = JSON.parse(fs.readFileSync(dir + "/figure.json"));
      const w = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(dir + "/figure.wasm")), {}).exports;
      const text = fs.readFileSync(dir + "/figure.json");
      const to = w.fig_text(text.length);
      new Uint8Array(w.memory.buffer, to, text.length).set(text);
      const n = w.fig_load();
      const at = (k) => info.script.cues.findIndex((c) => c.name === k);
      w.fig_step(0);
      const out = ["考える", "王手をかけられた", "あいさつ", "勝ち", "負け"].map((k, i) => {
        w.fig_scene(at(k));
        if (i === 3) { w.fig_face(1); w.fig_mood(-0.8); w.fig_wear(1, 0); }
        for (let t = 0; t < 24; t++) w.fig_step(1 / 30);
        const shown = [...new Uint8Array(w.memory.buffer, w.fig_shown(), info.parts.length)];
        return { shown, points: [...new Float32Array(w.memory.buffer, w.fig_points(), n * 2)] };
      });
      console.log(JSON.stringify(out));
    "#;
    let out = Command::new("node").args(["-e", code]).arg(tmp.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let got: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    let p = {
        let mut p = Puppet::for_web(&d, d.screens[0].id, 0.5, fonts()).unwrap();
        p.hide_still();
        p
    };
    for ((name, f, worn), got) in story(&d.script(d.screens[0].id)).iter().zip(&got) {
        let has = Has::of(p.sprites().map(|s| s.part), worn);
        let (mut at, mut seen) = (0, 0);
        for (i, s) in p.sprites().enumerate() {
            let on = s.part.shown(worn) && !has.hides(s.part.role, &f.pose);
            assert_eq!(got["shown"][i].as_u64().unwrap() == 1, on, "{name} {i}");
            for q in s.part.points(&p.anchors, f, has) {
                if on {
                    let (x, y) = (got["points"][at].as_f64().unwrap(), got["points"][at + 1].as_f64().unwrap());
                    assert!((x - q.x).abs() < 1e-3 && (y - q.y).abs() < 1e-3, "{name} {i}：{x},{y} {q:?}");
                    seen += 1;
                }
                at += 2;
            }
        }
        assert!(seen > 500, "{name}");
    }
}

/// ブラウザーで見比べるための物を作る。
#[test]
#[ignore]
fn save_for_the_browser() {
    let out = std::path::PathBuf::from(std::env::var_os("GD_FIGURE").expect("GD_FIGUREにフォルダを渡す"));
    for (name, d, percent) in [("mina", cast(), 60), ("hard", hard(), 60)] {
        let dir = out.join(name);
        export(&d, name, &dir, percent);
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("figure.json")).unwrap()).unwrap();
        let v: Vec<usize> = json["view"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
        let mut p = Puppet::new(&d, d.screens[0].id, percent as f64 / 100.0, fonts()).unwrap();
        p.set_background(None);
        let w = p.size().0 as usize;
        std::fs::create_dir_all(out.join("soft")).unwrap();
        for (shot, f, worn) in story(&d.script(d.screens[0].id)) {
            p.set_worn(&worn);
            let px = p.draw(&f);
            let cut: Vec<u8> = (v[1]..v[1] + v[3]).flat_map(|y| px[(y * w + v[0]) * 4..(y * w + v[0] + v[2]) * 4].iter().copied()).collect();
            gd_io::write_png(&out.join("soft").join(format!("{name}-{}.png", &shot[..1])), v[2] as u32, v[3] as u32, &cut).unwrap();
        }
    }
}
