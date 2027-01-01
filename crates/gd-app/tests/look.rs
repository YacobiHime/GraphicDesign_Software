//! 画面を絵にして見る。`GD_SHOTS=フォルダ cargo test -p gd-app --test look -- --ignored`

mod common;

use std::sync::Arc;

use common::*;
use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use gd_app::{App, commands::Cmd, library::Page};
use gd_core::*;
use gd_text::Fonts;

fn begin() -> Option<(Window, std::path::PathBuf)> {
    let dir = std::path::PathBuf::from(std::env::var_os("GD_SHOTS")?);
    // 小さい窓での見え方は「GD_SIZE=1280x640」で調べる
    let size = std::env::var("GD_SIZE").ok().and_then(|v| v.split_once('x').map(|(w, h)| [w.parse().unwrap(), h.parse().unwrap()]));
    let h = Harness::builder().with_size(size.unwrap_or([1360.0f32, 860.0])).with_step_dt(1.0 / 60.0).allow_missing_glyphs().wgpu().build_eframe(|cc| {
        let mut a = App::new(cc, Arc::new(Fonts::system()), None, vec![]);
        a.headless = true;
        a
    });
    Some((Window { h, mods: Modifiers::NONE }, dir))
}
impl Window {
    fn shot(&mut self, dir: &std::path::Path, name: &str) {
        self.steps(12);
        self.h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
    }
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_the_main_screens() {
    let Some((mut s, d)) = begin() else { return };
    s.steps(3);
    s.shot(&d, "1-home");
    s.run(Cmd::New);
    s.shot(&d, "2-new");
    s.app().dialog = None;
    s.run(Cmd::Practice);
    s.shot(&d, "3-practice");
    let logo = s.doc().screens[0].layers.iter().find(|l| matches!(&l.content, Content::Text(t) if t.text.starts_with("月夜"))).unwrap().id;
    let c = s.tab().bounds(logo).unwrap().center();
    s.click(c.x, c.y);
    s.shot(&d, "4-text");
    s.steps(40);
    s.double(c.x, c.y);
    s.shot(&d, "5-typing");
    s.key(Modifiers::NONE, Key::Escape);
    s.app().set.pro = true;
    s.app().set.layers_left = true;
    s.app().set.dark = false;
    s.shot(&d, "6-light");
    s.app().set.dark = true;
    s.app().set.layers_left = false;
    s.run(Cmd::Export);
    s.shot(&d, "7-export");
    s.press("画面をまるごと");
    s.press("PSD");
    s.shot(&d, "7b-export-psd");
    s.app().dialog = None;
    s.run(Cmd::Find);
    s.shot(&d, "8-find");
    s.app().dialog = None;
    s.run(Cmd::Keys);
    s.shot(&d, "9-keys");
    s.press("ブラシのキー");
    s.hold(Modifiers::COMMAND | Modifiers::SHIFT);
    s.shot(&d, "9b-keys-wait");
    s.hold(Modifiers::NONE);
    s.key(Modifiers::NONE, Key::T);
    s.shot(&d, "9c-keys-done");
    s.app().set.keys = Default::default();
    s.app().dialog = None;
    s.run(Cmd::Settings);
    s.shot(&d, "10-settings");
    s.app().dialog = None;
    s.run(Cmd::Inspect);
    s.shot(&d, "11-inspect");
    s.app().dialog = None;
    s.run(Cmd::Licenses);
    s.shot(&d, "12-licenses");
}

/// 手で試すための、レイヤーのあるPSD。
#[test]
#[ignore = "人が試すための絵を作る"]
fn sample_psd() {
    use ag_psd::psd as raw;
    let Some(dir) = std::env::var_os("GD_SHOTS") else { return };
    let (w, h) = (1200u32, 900u32);
    let paint = |f: &dyn Fn(f32, f32) -> Option<[u8; 3]>| -> Vec<u8> {
        (0..h).flat_map(|y| (0..w).flat_map(move |x| f(x as f32, y as f32).map_or([0; 4], |c| [c[0], c[1], c[2], 255]))).collect()
    };
    let ball = |x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32| ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) < 1.0;
    let list = [
        ("空", paint(&|_, y| Some([120 + (y / 9.0) as u8, 190, 235]))),
        ("髪", paint(&|x, y| (ball(x, y, 600.0, 430.0, 230.0, 250.0) || ball(x, y, 600.0, 640.0, 250.0, 260.0)).then_some([74, 58, 120]))),
        ("服", paint(&|x, y| ball(x, y, 600.0, 900.0, 260.0, 230.0).then_some([245, 245, 250]))),
        ("肌", paint(&|x, y| ball(x, y, 600.0, 470.0, 165.0, 185.0).then_some([255, 226, 208]))),
        ("目", paint(&|x, y| (ball(x, y, 535.0, 480.0, 24.0, 38.0) || ball(x, y, 665.0, 480.0, 24.0, 38.0)).then_some([60, 90, 170]))),
    ];
    let px = |data: Vec<u8>| raw::PixelData { width: w, height: h, data };
    let mut merged = vec![0u8; (w * h * 4) as usize];
    for (_, l) in &list {
        merged.chunks_exact_mut(4).zip(l.chunks_exact(4)).filter(|(_, s)| s[3] > 0).for_each(|(d, s)| d.copy_from_slice(s));
    }
    let children = list.map(|(n, data)| {
        let mut l = raw::Layer { left: Some(0.0), top: Some(0.0), right: Some(w as f64), bottom: Some(h as f64), image_data: Some(px(data)), ..Default::default() };
        l.additional_info.name = Some(n.into());
        l
    });
    let p = raw::Psd { width: w as f64, height: h as f64, children: Some(children.into()), image_data: Some(px(merged)), ..Default::default() };
    std::fs::write(std::path::Path::new(&dir).join("立ち絵.psd"), ag_psd::write_psd(&p, &raw::WriteOptions::default())).unwrap();
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_details() {
    let Some((mut s, d)) = begin() else { return };
    s.steps(3);
    s.run(Cmd::Practice);
    let logo = s.doc().screens[0].layers.iter().find(|l| matches!(&l.content, Content::Text(t) if t.text.starts_with("月夜"))).unwrap().id;
    let c = s.tab().bounds(logo).unwrap().center();
    s.click(c.x, c.y);
    s.run(Cmd::Vertical);
    s.run(Cmd::Style(3));
    s.app().set.pro = true;
    s.shot(&d, "20-vertical");
    let p = eframe::egui::pos2(100.0, 20.0);
    s.click_at(p);
    s.shot(&d, "21-menu");
    s.click_at(eframe::egui::pos2(1200.0, 846.0));
    s.steps(30);
    let p = s.at(1000.0, 200.0);
    s.h.event(eframe::egui::Event::PointerMoved(p));
    s.button(p, eframe::egui::PointerButton::Secondary, true);
    s.button(p, eframe::egui::PointerButton::Secondary, false);
    s.shot(&d, "22-context");
}

/// ボタン・枠・素材の書き出しの画面。
#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_game_parts() {
    let Some((mut s, d)) = begin() else { return };
    s.steps(3);
    s.run(Cmd::Practice);
    s.app().practice = None;
    s.steps(3);
    let id = s.doc().screens[0].layers.iter().find(|l| l.export.as_deref() == Some("btn_start")).unwrap().id;
    let c = s.tab().bounds(id).unwrap().center();
    s.click(c.x - 130.0, c.y);
    s.shot(&d, "g1-button");
    s.press("押した時");
    s.shot(&d, "g2-press");
    s.run(Cmd::Slice);
    s.app().toast = None;
    s.shot(&d, "g3-slice");
    s.run(Cmd::EnterPart);
    s.click(c.x, c.y);
    s.shot(&d, "g4-inside");
    s.key(Modifiers::NONE, Key::Escape);
    s.run(Cmd::ExportGame);
    s.steps(10);
    s.shot(&d, "g5-export");
    // 実際に書き出した物も、一緒に見られるように置く
    s.app().set_game_dir(d.join("ui"));
    s.app().export_game(&[]);
    s.wait("書き出し", |_| d.join("ui/layout.json").exists());
    s.app().set.dark = false;
    s.shot(&d, "g6-export-light");
    s.app().set.dark = true;
    s.app().dialog = None;
    s.key(Modifiers::NONE, Key::Escape);
    s.run(Cmd::DuplicateScreen);
    s.shot(&d, "g7-screens");
    // 図形を選んだ時
    s.open("ui", page(vec![shape(2, 250.0, 200.0, 300.0, 90.0, 0x3050d0)]));
    s.click(300.0, 220.0);
    s.shot(&d, "g8-shape");
    // 右の欄を下まで
    s.run(Cmd::MakeButton);
    s.run(Cmd::Slice);
    s.app().toast = None;
    s.h.set_size(eframe::egui::vec2(1360.0, 1500.0));
    s.shot(&d, "g9-props");
}

/// 描く道具と加工。
#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_drawing() {
    use eframe::egui::{Event, PointerButton};
    use gd_app::state::Tool;
    use {Color, Content};
    let Some((mut s, d)) = begin() else { return };
    s.run(Cmd::Practice);
    s.app().practice = None;
    let find = |s: &mut Window, f: &dyn Fn(&Layer) -> bool| s.doc().screens[0].layers.iter().find(|l| f(l)).unwrap().id;
    let logo = find(&mut s, &|l| matches!(&l.content, Content::Text(t) if t.text.starts_with("月夜")));
    s.app().set.region_shape = 2;
    // ブラシ
    s.run(Cmd::Tool(Tool::Brush));
    s.app().color = Color::hex(0xff9db0);
    s.app().set.brush.size = 26.0;
    let wave = |s: &mut Window, x: f64, y: f64, w: f64| {
        let pts: Vec<_> = (0..=40).map(|i| i as f64 / 40.0).map(|k| s.at(x + w * k, y + 60.0 * (k * 9.0).sin())).collect();
        s.h.event(Event::PointerMoved(pts[0]));
        s.steps(1);
        s.button(pts[0], PointerButton::Primary, true);
        for p in &pts {
            s.h.event(Event::PointerMoved(*p));
            s.steps(1);
        }
        s.button(pts[40], PointerButton::Primary, false);
    };
    wave(&mut s, 200.0, 620.0, 900.0);
    s.app().set.use_air = true;
    s.app().color = Color::hex(0xc8f1ff);
    wave(&mut s, 400.0, 760.0, 700.0);
    s.shot(&d, "d1-brush");
    // 消しゴムで戻す
    s.tab().select(vec![logo]);
    s.run(Cmd::Tool(Tool::Eraser));
    let b = s.tab().bounds(logo).unwrap();
    s.drag([b.x0, b.y0 + 70.0], [b.x1, b.y0 + 70.0]);
    s.shot(&d, "d2-eraser");
    s.app().back = true;
    s.shot(&d, "d3-back");
    s.run(Cmd::Restore);
    // 範囲選択
    s.run(Cmd::Tool(Tool::Region));
    s.app().set.region_shape = 1;
    s.drag([b.x0 + 100.0, b.y0 - 30.0], [b.x1 - 100.0, b.y1 + 30.0]);
    s.shot(&d, "d4-region");
    s.key(Modifiers::NONE, Key::Escape);
    // ペン
    s.run(Cmd::Tool(Tool::Pen));
    s.app().color = Color::hex(0xffd978);
    s.app().set.line_width = 10.0;
    s.tab().select(vec![]);
    s.click(250.0, 300.0);
    s.drag([500.0, 160.0], [620.0, 160.0]);
    s.drag([800.0, 420.0], [900.0, 470.0]);
    let p = s.at(1100.0, 300.0);
    s.h.event(Event::PointerMoved(p));
    s.shot(&d, "d5-pen");
    s.key(Modifiers::NONE, Key::Enter);
    s.click(500.0, 160.0);
    s.shot(&d, "d6-nodes");
    s.run(Cmd::Tool(Tool::Select));
    // ルビ
    s.tab().select(vec![logo]);
    s.run(Cmd::Ruby);
    s.tab().edit_text_in_place("ルビ", |t| {
        let r = t.kanji()[0].clone();
        t.set_ruby(r.start, r.end, "つきよ");
    });
    s.shot(&d, "d7-ruby");
    // トーンカーブとぼかし
    s.app().set.pro = true;
    let picture = find(&mut s, &|l| matches!(l.content, Content::Paint { .. }));
    s.tab().select(vec![picture]);
    s.run(Cmd::Blur);
    s.tab().edit_sel("", None, |l| l.effects.curves.all = vec![[0.0, 0.0], [0.4, 0.6], [1.0, 1.0]]);
    s.steps(3);
    use egui_kittest::kittest::Queryable;
    s.h.get_all_by_label("トーンカーブ").last().unwrap().scroll_to_me();
    s.shot(&d, "d8-curves");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_links() {
    let Some((mut s, d)) = begin() else { return };
    s.steps(3);
    s.run(Cmd::Practice);
    s.run(Cmd::AddScreen);
    s.tab().doc.screens[1].name = "設定画面".into();
    let to = s.tab().screen;
    let id = s.doc().screens[0].layers.iter().find(|l| l.export.as_deref() == Some("btn_start")).unwrap().id;
    s.tab().select(vec![id]);
    s.run(Cmd::LinkCopyTo(to));
    s.shot(&d, "l1-copied");
    s.tab().select(vec![id]);
    s.run(Cmd::EnterPart);
    let base = s.doc().layer(id).unwrap().children()[0].id;
    s.tab().select(vec![base]);
    s.tab().edit_sel("色", None, |l| *l.fill_mut().unwrap() = Fill::Solid(Color::hex(0xc23a6b)));
    s.shot(&d, "l3-inside");
    s.run(Cmd::LeavePart);
    let copy = s.doc().screens[1].layers[0].id;
    s.tab().select(vec![copy]);
    s.app().toast = None;
    s.app().practice = None;
    s.shot(&d, "l2-changed");
    let two: Vec<_> = s.doc().screens[0].layers.iter().filter(|l| l.part().is_some()).map(|l| l.id).take(2).collect();
    s.tab().select(two);
    s.app().set.dark = false;
    s.shot(&d, "l4-several");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_the_book() {
    use gd_app::library::Page;
    let Some((mut s, d)) = begin() else { return };
    s.steps(3);
    s.run(Cmd::Practice);
    s.app().practice = None;
    let id = s.doc().screens[0].layers.iter().find(|l| l.export.as_deref() == Some("btn_start")).unwrap().children()[0].id;
    s.tab().doc.layer_mut(id).unwrap();
    for (n, (p, ..)) in Page::ALL.iter().enumerate() {
        s.run(Cmd::Book(*p));
        s.shot(&d, &format!("b{n}"));
    }
    s.app().book = None;
    let mut doc = common::page(vec![common::shape(2, 80.0, 80.0, 300.0, 200.0, 0x3a6fd8), common::shape(3, 430.0, 80.0, 300.0, 200.0, 0xe86f8f)]);
    let ramp = stock::RAMPS[0].fill();
    *doc.layer_mut(2).unwrap().fill_mut().unwrap() = ramp;
    s.open("塗り", doc);
    s.tab().select(vec![2]);
    s.tab().target = gd_app::state::Target::Mid(0);
    s.shot(&d, "b8-ramp");
    s.tab().select(vec![3]);
    s.run(Cmd::FillKind(2));
    s.app().set.dark = false;
    s.shot(&d, "b9-tile");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_new_works() {
    let Some((mut s, d)) = begin() else { return };
    for (i, c) in gd_app::start::CATS.iter().enumerate().skip(2) {
        s.app().open_new(c);
        s.steps(2);
        s.wait("見本", |a| a.jobs.busy == 0);
        s.shot(&d, &format!("n{i}"));
    }
    s.app().dialog = None;
    let art = d.join("art.png");
    let px: Vec<u8> = (0..900 * 900).flat_map(|i| [(i % 900 / 4) as u8, (i / 900 / 4) as u8, 200, 255]).collect();
    gd_io::write_png(&art, 900, 900, &px).unwrap();
    for (n, name) in ["動画の表紙", "漫画のコマ割り", "メニュー画面"].into_iter().enumerate() {
        let t = gd_app::templates::TEMPLATES.iter().find(|t| t.name == name).unwrap();
        let doc = t.build(&s.app().family());
        s.open(name, doc);
        s.run(Cmd::Fit);
        s.shot(&d, &format!("t{n}-empty"));
        let slot = s.doc().slots(1)[0];
        s.tab().select(vec![slot]);
        let how = s.app().how_to_place(false);
        s.app().read_files(vec![art.clone()], how);
        s.wait("読み込み", |a| !a.tabs[a.cur].doc.assets.is_empty());
        s.shot(&d, &format!("t{n}-full"));
    }
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_brushes() {
    let Some((mut s, d)) = begin() else { return };
    let app = s.app();
    let mut sheet = image::RgbaImage::from_pixel(1500, 1400, image::Rgba([255, 255, 255, 255]));
    for (i, (name, _, b)) in gd_app::brushes::stock().into_iter().enumerate() {
        let img = app.draw_line(&b, [700, 130], Color::rgb(30, 40, 90));
        let px: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
        let img = image::RgbaImage::from_raw(700, 130, px).unwrap();
        image::imageops::overlay(&mut sheet, &img, (i % 2 * 750 + 20) as i64, (i / 2 * 140) as i64);
        eprintln!("{i} {name}");
    }
    sheet.save(d.join("brushes.png")).unwrap();

    s.open("絵", page(vec![]));
    s.run(Cmd::Tool(gd_app::state::Tool::Brush));
    s.run(Cmd::Book(gd_app::library::Page::Brush));
    for (i, (name, c)) in [("筆ペン", 0x2a3560), ("チョーク", 0xd86a50), ("平筆", 0x4a90d0), ("花びら", 0xf08aa8), ("木の葉", 0x4a9a58), ("星", 0xe8b020)].into_iter().enumerate()
    {
        s.app().apply_color(Color::hex(c));
        let b = gd_app::brushes::stock().into_iter().find(|b| b.0 == name).unwrap().2;
        s.app().pick_brush(name, b);
        let y = 60.0 + i as f64 * 85.0;
        s.drag([80.0, y], [420.0, y + 30.0]);
    }
    s.shot(&d, "page");
    s.app().set.pro = true;
    s.run(Cmd::Tool(gd_app::state::Tool::Eraser));
    if let Some(b) = &mut s.app().book {
        b.query = "かすれ".into();
    }
    s.steps(2);
    s.press("ブラシ かすれ筆");
    s.drag([120.0, 40.0], [300.0, 560.0]);
    s.shot(&d, "rub");
}

#[test]
#[ignore = "手元の素材を読み込んで、人が見るための絵を作る"]
fn pictures_of_packs() {
    let Some((mut s, d)) = begin() else { return };
    let Ok(list) = std::env::var("GD_PACKS") else { return };
    let all: Vec<std::path::PathBuf> = list.split(':').filter(|s| !s.is_empty()).map(Into::into).collect();
    s.open("絵", page(vec![]));
    use gd_app::library::Page;
    for (name, page, kinds) in [
        ("color", Page::Color, &["ase", "aco", "gpl"][..]),
        ("ramp", Page::Ramp, &["grd"]),
        ("tile", Page::Tile, &["pat"]),
        ("figure", Page::Figure, &["csh", "svg"]),
        ("brush", Page::Brush, &["abr", "png"]),
    ] {
        s.app().book = None;
        s.app().toggle_book(Some(page));
        s.app().read_packs(all.iter().filter(|p| kinds.iter().any(|k| p.extension().is_some_and(|e| e == *k))).cloned().collect());
        s.steps(1);
        s.wait("読み込み", |a| a.jobs.busy == 0);
        s.steps(3);
        s.shot(&d, name);
    }
    let brushes: Vec<_> = s.app().library.entries.iter().filter(|e| matches!(e.item, gd_app::library::Item::Brush(_))).cloned().collect();
    s.app().apply_color(Color::hex(0x202028));
    for (i, e) in brushes.iter().take(14).enumerate() {
        s.app().use_entry(e);
        let y = 30.0 + (i / 2) as f64 * 80.0;
        let x = 30.0 + (i % 2) as f64 * 270.0;
        s.drag([x, y], [x + 220.0, y + 20.0]);
    }
    s.shot(&d, "strokes");
}

/// 白い紙に描いた、髪の長い人の顔。線は3倍の大きさで描いて縮め、なめらかにする。
fn girl(ink: u32, paint: bool) -> gd_io::Picture {
    let line = |w: f64| Stroke { color: Color::hex(ink), width: w, corner: Corner::Round };
    let mut id = 10;
    let mut add = |svg: &str, c: u32, w: f64| {
        id += 1;
        let p = kurbo::BezPath::from_svg(svg).unwrap();
        let b = kurbo::Shape::bounding_box(&p);
        let fill = if paint { Fill::Solid(Color::hex(c)) } else { Fill::Solid(Color::WHITE) };
        let mut l = Layer::new(id, Content::Shape(Shape { fill, ..Shape::from_path(&p) }));
        l.xf = Xf::at(b.x0, b.y0);
        l.effects.strokes.push(line(w));
        l
    };
    let list = vec![
        add("M190 170C120 260 110 420 90 560C140 600 190 590 215 560L225 380L375 380L385 560C410 590 460 600 510 560C490 420 480 260 410 170Z", 0x6b4a8f, 5.0),
        add("M250 380L245 470C180 490 150 540 140 640L460 640C450 540 420 490 355 470L350 380Z", 0xffe3d3, 5.0),
        add("M200 230C195 330 235 420 300 430C365 420 405 330 400 230C380 150 220 150 200 230Z", 0xffe3d3, 5.0),
        add("M185 260C170 130 240 80 300 80C360 80 430 130 415 260C390 250 380 220 370 190C340 230 290 235 260 195C250 235 215 255 185 260Z", 0x7d5aa6, 5.0),
        add("M232 285A18 26 0 1 0 268 285A18 26 0 1 0 232 285Z", 0xffffff, 4.0),
        add("M332 285A18 26 0 1 0 368 285A18 26 0 1 0 332 285Z", 0xffffff, 4.0),
        add("M243 290A8 13 0 1 0 259 290A8 13 0 1 0 243 290Z", 0x3a6fd8, 3.0),
        add("M343 290A8 13 0 1 0 359 290A8 13 0 1 0 343 290Z", 0x3a6fd8, 3.0),
        add("M285 372C295 382 307 382 316 372C306 377 295 377 285 372Z", 0xe06a78, 3.0),
        // 髪のすき間。中は白い
        add("M150 420C140 470 135 510 140 540C160 520 170 470 172 420Z", 0xffffff, 4.0),
    ];
    let mut d = Document::new("顔", 600, 640, Some(Color::WHITE));
    (d.next_id, d.screens[0].layers) = (1000, list);
    let s = gd_render::Renderer::new(test_fonts()).scenes(&d).remove(0);
    gd_io::Picture { width: s.width, height: s.height, pixels: std::sync::Arc::new(s.flatten()) }
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_cut_outs() {
    let Some((mut s, d)) = begin() else { return };
    let mut doc = Document::new("画面", 1280, 720, None);
    let mut back = shape(2, 0.0, 0.0, 1280.0, 720.0, 0);
    if let Content::Shape(q) = &mut back.content {
        q.fill = Fill::grad(Color::hex(0x2a3f8f), Color::hex(0x2fa58c));
    }
    (doc.next_id, doc.screens[0].layers) = (100, vec![back]);
    s.open("a", doc);
    s.run(Cmd::Fit);
    let p = girl(0x2b1b3a, true);
    s.app().place_picture("顔.png", None, p.width, p.height, p.pixels);
    s.steps(3);
    s.shot(&d, "1-placed");
    s.run(Cmd::ClearBack);
    s.steps(3);
    s.shot(&d, "2-clear");
    s.run(Cmd::CutSpot);
    s.steps(3);
    s.click(340.0 + 155.0, 40.0 + 480.0);
    s.steps(3);
    s.shot(&d, "3-spot");
    s.run(Cmd::Deselect);
    s.app().tool = gd_app::state::Tool::Select;
    let p = girl(0x5a5a62, false);
    s.app().place_picture("線画.png", None, p.width, p.height, p.pixels);
    s.tab().edit_sel("", None, |l| l.xf.x = 640.0);
    s.run(Cmd::LineOnly);
    s.steps(3);
    s.shot(&d, "4-line");
    s.app().apply_color(Color::hex(0xffe08a));
    s.steps(3);
    s.shot(&d, "5-color");
    // 縁を大きくして見る
    let p = s.at(690.0, 230.0);
    s.tab().view.change(p, |v| v.zoom *= 9.0);
    s.steps(3);
    s.shot(&d, "6-near");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_logos() {
    let Some((mut s, d)) = begin() else { return };
    let mut doc = Document::new("画面", 1280, 720, None);
    let mut back = shape(2, 0.0, 0.0, 1280.0, 720.0, 0);
    *back.fill_mut().unwrap() = Fill::grad(Color::hex(0x1b2057), Color::hex(0x6d4bb0));
    let mut t = text(3, 200.0, 180.0, 150.0, "月夜の魔法");
    if let Content::Text(x) = &mut t.content {
        x.font = "Dela Gothic One".into();
    }
    *t.fill_mut().unwrap() = Fill::ramp(&[0xffe9a0, 0xe0a42c, 0xf4cf6a].map(Color::hex));
    let style = STYLES.iter().find(|s| s.name == "金の浮き彫り").unwrap();
    t.effects = (style.effects)(1.8);
    (doc.next_id, doc.screens[0].layers) = (100, vec![back, t]);
    s.open("a", doc);
    s.run(Cmd::Fit);
    s.click(400.0, 260.0);
    s.shot(&d, "1-plain");
    s.run(Cmd::Bend);
    s.shot(&d, "2-bend");
    s.run(Cmd::Letters);
    s.press("次の字");
    s.app().run(Cmd::Bounce, &Default::default());
    s.press("選んだ文字の色");
    s.app().apply_color(Color::hex(0xff6f91));
    s.shot(&d, "3-letters");
    s.key(Modifiers::NONE, Key::Escape);
    s.run(Cmd::ToShape(false));
    s.shot(&d, "4-shape");
    let p = s.at(330.0, 260.0);
    s.tab().view.change(p, |v| v.zoom *= 3.0);
    s.shot(&d, "5-nodes");
    s.run(Cmd::Fit);
    s.app().tool = gd_app::state::Tool::Select;
    s.tab().doc.screens[0].layers.push(shape(50, 300.0, 520.0, 260.0, 120.0, 0xff8fb0));
    s.tab().doc.screens[0].layers.push(shape(51, 460.0, 560.0, 200.0, 120.0, 0x4fc3a1));
    s.tab().select(vec![50, 51]);
    s.shot(&d, "6-join");
    s.press("重なりを抜く");
    s.run(Cmd::Bevel);
    s.run(Cmd::Inner);
    s.shot(&d, "7-joined");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_finishes() {
    let Some((mut s, d)) = begin() else { return };
    let mut doc = Document::new("一枚絵", 1280, 720, Some(Color::WHITE));
    let art = art::art(&mut doc, 1.0);
    let (line, paint): (Vec<_>, Vec<_>) = art.into_iter().partition(|l| l.name.contains('線') || l.name == "口" || l.name == "まつげ");
    let folder = |d: &mut Document, name: &str, list| Layer { name: name.into(), ..Layer::new(d.new_id(), Content::Folder(Folder { open: false, ..Folder::new(list) })) };
    let (a, b) = (folder(&mut doc, "塗り", paint), folder(&mut doc, "線画", line));
    let (paint, lines) = (a.id, b.id);
    doc.screens[0].layers = vec![a, b];
    s.open("一枚絵", doc);
    s.run(Cmd::Fit);
    s.press("絵に仕上げを掛ける");
    s.steps(30);
    s.shot(&d, "1-book");
    s.press("仕上げ アニメの夕方");
    s.steps(30);
    s.shot(&d, "2-set");
    s.app().book.as_mut().unwrap().query = "差し込む".into();
    s.press("仕上げ 差し込む光");
    s.steps(30);
    s.shot(&d, "3-rays");
    s.run(Cmd::Book(Page::Finish));
    s.tab().select(vec![lines]);
    s.run(Cmd::LineTone);
    s.shot(&d, "4-trace");
    s.run(Cmd::Finish(FinishKind::Tint));
    s.shot(&d, "5-tint");
    s.run(Cmd::Finish(FinishKind::Wash));
    s.shot(&d, "6-wash");
    s.run(Cmd::Finish(FinishKind::Map));
    s.shot(&d, "7-map");
    s.run(Cmd::Finish(FinishKind::Flare));
    s.shot(&d, "8-flare");
    s.tab().select(vec![paint]);
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_variants() {
    let Some((mut s, d)) = begin() else { return };
    let mut doc = Document::new("立ち絵", 1280, 720, None);
    let mut art = art::art(&mut doc, 1.0);
    art.iter().for_each(|l| println!("{}", l.name));
    let mut take = |names: &[&str]| {
        let (a, b): (Vec<_>, Vec<_>) = std::mem::take(&mut art).into_iter().partition(|l| names.iter().any(|n| l.name.contains(n)));
        art = b;
        a
    };
    let back = take(&["空", "雲", "山", "丘", "家", "壁", "屋根", "窓", "草", "地面"]);
    drop(back);
    let mouth = take(&["口"]);
    let folder =
        |d: &mut Document, name: &str, one: bool, list| Layer { name: name.into(), ..Layer::new(d.new_id(), Content::Folder(Folder { one, open: one, ..Folder::new(list) })) };
    let mut list = vec![];
    for (i, (name, bend)) in [("笑顔", 1.0), ("びっくり", 1.6), ("むっとする", 0.6)].into_iter().enumerate() {
        let mut m = mouth.clone();
        for l in &mut m {
            (l.id, l.name, l.visible) = (doc.new_id(), name.into(), i == 0);
            l.xf.sy = bend;
        }
        list.append(&mut m);
    }
    let face = folder(&mut doc, "表情", true, list);
    let mut ribbons = take(&["リボン"]);
    ribbons.iter_mut().for_each(|l| l.name = "赤いリボン".into());
    let mut blue = ribbons.clone();
    for l in &mut blue {
        (l.id, l.visible, l.name) = (doc.new_id(), false, "青いリボン".into());
        l.fill_mut().into_iter().for_each(|f| *f = Fill::Solid(Color::hex(0x3b6fd8)));
    }
    ribbons.extend(blue);
    let ribbon = folder(&mut doc, "リボン", true, ribbons);
    let rest = std::mem::take(&mut art);
    let mut body = folder(&mut doc, "体", false, rest);
    body.effects.rim = Some(Rim { width: 9.0, blur: 4.0, ..Default::default() });
    let ids = (body.id, face.id);
    doc.screens[0].layers = vec![body, ribbon, face];
    s.open("立ち絵", doc);
    s.run(Cmd::Fit);
    s.shot(&d, "v1-screen");
    s.tab().select(vec![ids.1]);
    s.shot(&d, "v2-folder");
    s.tab().select(vec![ids.0]);
    s.shot(&d, "v3-rim");
    s.run(Cmd::ExportVariants);
    s.shot(&d, "v4-export");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_the_moving_figure() {
    let Some((mut s, d)) = begin() else { return };
    let settle = |s: &mut Window| {
        s.steps(2);
        s.wait("準備", |a| a.stage.as_ref().is_some_and(|s| s.settled()))
    };
    s.shot(&d, "m0-home");
    s.run(Cmd::Motion);
    s.shot(&d, "m1-ready");
    s.run(Cmd::MotionSample);
    settle(&mut s);
    s.wait("コマ", |a| a.stage.as_ref().unwrap().clock > 1.0);
    s.shot(&d, "m4-move");
    s.app().stage.as_mut().unwrap().go(1);
    settle(&mut s);
    s.shot(&d, "m2-parts");
    s.app().stage.as_mut().unwrap().go(4);
    s.shot(&d, "m5-out");
    s.app().stage.as_mut().unwrap().go(3);
    s.press("喜ぶ");
    s.press("この動きを手直しする");
    s.app().stage.as_mut().unwrap().clock = 0.6;
    settle(&mut s);
    s.press("中心を直すつまみを出す");
    s.app().stage.as_mut().unwrap().clock = 0.6;
    settle(&mut s);
    s.shot(&d, "m6-own");
    s.tab().edit("x", None, |d| {
        let l = &mut d.screens[0].layers;
        l.retain(|l| l.role != Some(Role::Brow));
        l.iter_mut().filter(|l| l.role == Some(Role::Swing)).for_each(|l| l.role = None);
        let f = l.iter_mut().find(|l| l.role == Some(Role::Face)).unwrap();
        if let Content::Shape(s) = &mut f.content {
            (f.xf.y, s.h) = (f.xf.y + s.h * 0.37, s.h * 0.63);
        }
    });
    s.app().stage.as_mut().unwrap().go(2);
    settle(&mut s);
    s.shot(&d, "m3-check");
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_warps() {
    use gd_app::{state::Tool, warp::Way};
    let Some((mut s, d)) = begin() else { return };
    let mut doc = Document::new("一枚絵", 1280, 720, Some(Color::WHITE));
    let art = art::art(&mut doc, 1.0);
    let (line, paint): (Vec<_>, Vec<_>) = art.into_iter().partition(|l| l.name.contains('線') || l.name == "口" || l.name == "まつげ");
    let folder = |d: &mut Document, name: &str, list| Layer { name: name.into(), ..Layer::new(d.new_id(), Content::Folder(Folder { open: false, ..Folder::new(list) })) };
    let (a, b) = (folder(&mut doc, "塗り", paint), folder(&mut doc, "線画", line));
    let all = folder(&mut doc, "キャラ", vec![a, b]);
    let id = all.id;
    doc.screens[0].layers = vec![all];
    s.open("一枚絵", doc);
    s.run(Cmd::Fit);
    s.tab().select(vec![id]);
    s.shot(&d, "0-select");
    s.run(Cmd::Tool(Tool::Warp));
    s.shot(&d, "1-corners");
    let o = s.doc().screens[0].origin();
    let q = s.tab().quad(&[id]).unwrap().map(|p| p - o);
    s.drag([q[1].x, q[1].y], [q[1].x - 160.0, q[1].y + 110.0]);
    s.shot(&d, "2-pulled");
    s.key(CTRL, Key::Z);
    s.app().set.warp.way = Way::Net;
    s.app().set.warp.knots = 4;
    s.steps(2);
    let c = q[0].midpoint(q[2]);
    s.drag([c.x, c.y], [c.x + 120.0, c.y - 60.0]);
    s.shot(&d, "3-net");
    s.key(CTRL, Key::Z);
    s.app().set.warp.way = Way::Rub;
    s.app().set.warp.brush.size = 200.0;
    for i in 0..3 {
        s.drag([c.x - 60.0, c.y - 40.0 + i as f64 * 30.0], [c.x + 20.0, c.y - 70.0 + i as f64 * 30.0]);
    }
    let p = s.at(c.x, c.y);
    s.h.event(eframe::egui::Event::PointerMoved(p));
    s.steps(2);
    s.shot(&d, "4-rub");
}

/// まとめて加工の画面。
#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_batches() {
    use gd_app::{Dialog, batch::From};
    let Some((mut s, d)) = begin() else { return };
    let dir = tempfile::tempdir().unwrap();
    let mut files = vec![];
    for (i, (w, h)) in [(1280, 720), (720, 1280), (1000, 1000), (1600, 900)].into_iter().enumerate() {
        let mut doc = Document::new("絵", 1280, 720, Some(Color::WHITE));
        doc.screens[0].layers = art::art(&mut doc, 1.0);
        (doc.screens[0].width, doc.screens[0].height) = if h > w {
            (405, 720)
        } else if h == w {
            (720, 720)
        } else {
            (1280, 720)
        };
        let x = (doc.screens[0].width as f64 - 1280.0) / 2.0;
        doc.screens[0].layers.iter_mut().for_each(|l| l.translate(gd_core::kurbo::Vec2::new(x, 0.0)));
        let mut r = gd_render::Renderer::new(Arc::new(Fonts::system()));
        let scene = r.scenes(&doc).remove(0);
        let p = dir.path().join(format!("イラスト{}.png", i + 1));
        gd_io::write_picture(&p, doc.screens[0].width, doc.screens[0].height, scene.flatten(), Some((w, h)), None, gd_io::Format::Png).unwrap();
        files.push(p);
    }
    s.app().read_files(vec![files[0].clone()], gd_app::jobs::How::Open);
    s.wait("開く", |a| !a.tabs.is_empty());
    let id = s.doc().screens[0].layers[0].id;
    s.tab().select(vec![id]);
    s.run(Cmd::Record);
    s.run(Cmd::Finish(gd_core::FinishKind::Edge));
    s.run(Cmd::Finish(gd_core::FinishKind::Soft));
    s.shot(&d, "0-record");
    s.run(Cmd::Record);
    if let Some(Dialog::Batch(b)) = &mut s.app().dialog {
        b.files = files.clone();
        b.dir = Some("D:/絵/加工した絵".into());
    }
    s.wait("見本", |a| matches!(&a.dialog, Some(Dialog::Batch(b)) if b.has_sample()));
    s.shot(&d, "1-steps");
    s.app().open_batch(From::Stock(3));
    if let Some(Dialog::Batch(b)) = &mut s.app().dialog {
        b.files = files;
    }
    s.wait("見本", |a| matches!(&a.dialog, Some(Dialog::Batch(b)) if b.has_sample()));
    s.shot(&d, "2-stock");
    s.press("4枚を加工して書き出す");
    s.steps(200);
    s.shot(&d, "3-done");
}

/// ガイド線と、色の変換表。
#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_guides() {
    use gd_app::guides::Lay;
    let Some((mut s, d)) = begin() else { return };
    let mut doc = Document::new("一枚絵", 1280, 720, Some(Color::WHITE));
    doc.screens[0].layers = art::art(&mut doc, 1.0);
    s.open("一枚絵", doc);
    s.run(Cmd::Fit);
    s.run(Cmd::Guide(Lay::Thirds));
    s.run(Cmd::Guide(Lay::Margin));
    s.shot(&d, "4-guides");
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("青い夜.cube");
    let mut text = String::from("LUT_3D_SIZE 9\n");
    for i in 0..729 {
        let [r, g, b] = [i % 9, i / 9 % 9, i / 81].map(|v| v as f32 / 8.0);
        text += &format!("{} {} {}\n", r * 0.45, g * 0.6, 0.15 + b * 0.8);
    }
    std::fs::write(&at, text).unwrap();
    s.app().read_packs(vec![at]);
    s.wait("読み込み", |a| !a.library.entries.is_empty());
    let gd_app::library::Item::Finish(c) = s.app().library.entries[0].item.clone() else { panic!() };
    s.app().put_finish("青い夜", &c);
    s.steps(20);
    s.shot(&d, "5-lut");
}
