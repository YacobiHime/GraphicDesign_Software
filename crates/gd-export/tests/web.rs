//! Webゲームで使うCSSと、くり返す模様の書き出しの検査。
//! `GD_WEB`にフォルダを渡すと、ブラウザで開いて確かめるための見本を残す。

use std::{path::PathBuf, sync::Arc};

use gd_core::{work::PieceKind, *};
use gd_export::{Options, class_name, files, items, svg, write};
use gd_render::Renderer;
use gd_text::Fonts;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")]))
}
fn shape(d: &mut Document, w: f64, h: f64, radius: f64, c: u32) -> Layer {
    Layer::new(d.new_id(), Content::Shape(Shape { w, h, radius, fill: Fill::Solid(Color::hex(c)), ..Default::default() }))
}
fn screen(d: &mut Document, name: &str, w: u32, h: u32, piece: PieceKind) -> usize {
    let id = d.new_id();
    let s = Screen {
        id,
        name: name.into(),
        pos: [d.screens.len() as i32 * 900, 0],
        width: w,
        height: h,
        layers: vec![],
        background: None,
        piece: Some(piece),
        wrap: piece == PieceKind::Pattern,
        ..d.screens[0].clone()
    };
    d.screens.push(s);
    d.screens.len() - 1
}

/// ボタン、すりガラスの枠、アイコン、模様。
fn kit() -> Document {
    let mut d = Document::new("素材", 300, 120, None);
    d.screens[0].piece = Some(PieceKind::Button);
    let mut l = shape(&mut d, 200.0, 60.0, 30.0, 0x3060e0);
    l.xf = Xf::at(50.0, 30.0);
    l.effects.shadow = Some(Shadow { dx: 0.0, dy: 4.0, blur: 4.0, color: Color::BLACK, opacity: 0.5 });
    let id = l.id;
    d.screens[0].layers.push(l);
    let t = Text {
        text: "はじめる".into(),
        font: "BIZ UDPGothic".into(),
        weight: 400,
        size: 24.0,
        fill: Fill::Solid(Color::WHITE),
        align: Align::Center,
        line_height: 1.25,
        ..Default::default()
    };
    let t = Layer { xf: Xf::at(150.0, 45.0), ..Layer::new(d.new_id(), Content::Text(t)) };
    let words = t.id;
    d.screens[0].layers.push(t);
    let part = d.make_part(&[id, words]).unwrap();
    d.set_export_name(part, "btn_start").unwrap();
    let p = d.layer_mut(part).unwrap().part_mut().unwrap();
    (p.states, p.slice, p.no_text) = (Some(States::default()), Some(Slice { left: 32.0, top: 28.0, right: 32.0, bottom: 28.0 }), true);

    let n = screen(&mut d, "枠", 300, 200, PieceKind::Frame);
    let mut l = shape(&mut d, 240.0, 140.0, 16.0, 0xffffff);
    l.xf = Xf::at(30.0, 30.0);
    l.effects.glass = Some(12.0);
    if let Content::Shape(s) = &mut l.content {
        s.fill = Fill::Solid(Color([255, 255, 255, 90]));
    }
    let id = l.id;
    d.screens[n].layers.push(l);
    let part = d.make_part(&[id]).unwrap();
    d.set_export_name(part, "枠 1").unwrap();
    d.layer_mut(part).unwrap().part_mut().unwrap().slice = Some(Slice::even(20.0));

    let n = screen(&mut d, "dot", 16, 16, PieceKind::Dots);
    let flat: Vec<u8> = (0..256).flat_map(|i| if (i % 16 + i / 16) % 2 == 0 { [230, 60, 60, 255] } else { [255, 220, 90, 255] }).collect();
    let mut l = Layer::new(d.new_id(), Content::Paint { px: Arc::new(Cells::from_flat(0, 0, 0, 16, 16, &flat)) });
    l.crisp = true;
    l.export = Some("2dot".into());
    d.screens[n].layers.push(l);

    let n = screen(&mut d, "pattern", 64, 48, PieceKind::Pattern);
    d.screens[n].background = Some(Color::hex(0xf4efe4));
    let mut l = shape(&mut d, 20.0, 20.0, 10.0, 0xe07a5f);
    l.xf = Xf::at(54.0, 38.0);
    d.screens[n].layers.push(l);
    d
}

fn folder(name: &str) -> PathBuf {
    let base = std::env::var_os("GD_WEB").map_or_else(|| std::env::temp_dir().join(format!("gd-web-{}", std::process::id())), PathBuf::from);
    base.join(name)
}

#[test]
fn a_kit_becomes_a_style_sheet() {
    let (d, dir) = (kit(), folder("kit"));
    let opt = Options { scales: vec![1, 2, 3], css: true, svg: true, ..Default::default() };
    let list = items(&d, &dir, &opt, &[]);
    assert_eq!(list.iter().map(|i| &*i.name).collect::<Vec<_>>(), ["btn_start", "枠 1", "2dot", "pattern"]);
    let done = write(&d, "素材", &list, &dir, &opt, &fonts()).unwrap();
    assert!(done.empty.is_empty());
    for f in files(&list, "素材", &opt) {
        assert!(dir.join(&f).is_file(), "{f}");
    }
    let css = std::fs::read_to_string(dir.join("ui.css")).unwrap();
    for part in [
        ".btn-start {",
        ".btn-start:active::before",
        ".btn-start:disabled::before",
        "@media (hover: hover) {\n  .btn-start:hover::before",
        "image-set(url(\"btn_start_hover.png\") 1x",
        ".枠-1 {",
        "backdrop-filter: blur(6px)",
        "border-radius: 16px",
        ".ui-2dot {",
        "image-rendering: pixelated",
        ".pattern {",
        "background-size: 64px 48px",
        "background-repeat: repeat",
        "color: #ffffff",
    ] {
        assert!(css.contains(part), "{part}\n{css}");
    }
    // 括弧の数が合い、重ねた時の見た目は、重ねられる機器だけに出る
    assert_eq!(css.matches('{').count(), css.matches('}').count());
    assert_eq!(css.matches(":hover").count(), css.matches("(hover: hover)").count());
    let page = std::fs::read_to_string(dir.join("sample.html")).unwrap();
    assert!(page.contains("<button type=\"button\" class=\"btn-start\">はじめる</button>"), "{page}");
    assert!(page.contains("href=\"ui.css\""));
    // 模様は、左右と上下がつながる。角からはみ出した丸が、4つの角に出る
    let px = image::open(dir.join("pattern@2x.png")).unwrap().into_rgba8();
    assert_eq!(px.dimensions(), (128, 96));
    for (x, y) in [(0, 0), (127, 95), (0, 95), (127, 0)] {
        assert_eq!(px.get_pixel(x, y).0, [0xe0, 0x7a, 0x5f, 255]);
    }
    // ドット絵は、拡大しても2色のまま
    let px = image::open(dir.join("2dot@3x.png")).unwrap().into_rgba8();
    assert!(px.dimensions() == (48, 48) && px.pixels().all(|p| [[230, 60, 60, 255], [255, 220, 90, 255]].contains(&p.0)));
    if std::env::var_os("GD_WEB").is_none() {
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }
}

#[test]
fn names_become_classes() {
    for (a, b) in [("btn_start", "btn-start"), ("Btn Start!", "btn-start"), ("2倍", "ui-2倍"), ("  ", "ui"), ("枠・窓", "枠-窓"), ("-a--b-", "a-b")] {
        assert_eq!(class_name(a), b);
    }
}

#[test]
fn a_pattern_keeps_its_look_as_plain_layers() {
    let d = kit();
    let n = d.screens.len() - 1;
    let px = Renderer::new(fonts()).scenes(&d).remove(n).flatten();
    // PSDには、はみ出した分を写したレイヤーが入る
    let bytes = gd_export::psd(&d, n, &fonts()).unwrap();
    let dir = folder("psd");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("p.psd");
    std::fs::write(&file, bytes).unwrap();
    let p = gd_io::open_psd(&file).unwrap();
    assert_eq!(p.layer_count(), 5);
    let mut back = Document::new("", 64, 48, None);
    let f = p.to_folder(&mut back, &file);
    back.screens[0].layers.push(f);
    let again = Renderer::new(fonts()).scenes(&back).remove(0).flatten();
    assert!(px.iter().zip(&again).all(|(a, b)| a.abs_diff(*b) <= 1));
    let s = svg(&d, n, &fonts()).unwrap();
    assert_eq!(s.text.matches("<path").count(), 4, "{}", s.text);
    if std::env::var_os("GD_WEB").is_none() {
        let _ = std::fs::remove_dir_all(dir);
    }
}
