//! ロゴの飾り。線で組む文字、面の塗り分け、内側の線、縁の荒れ、スタイルの見本。

mod common;

use common::*;
use eframe::egui::{Key, Modifiers};
use gd_app::{commands::Cmd, library::Page, state::Target};
use gd_core::*;

fn logo() -> Window {
    let mut s = start(None);
    s.open("a", page(vec![text(1, 120.0, 120.0, 120.0, "ABC")]));
    s.tab().select(vec![1]);
    s.steps(2);
    s
}
fn words(s: &mut Window) -> Text {
    let Content::Text(t) = &s.doc().layer(1).unwrap().content else { panic!() };
    t.clone()
}
fn fx(s: &mut Window) -> Effects {
    s.doc().layer(1).unwrap().effects.clone()
}

#[test]
fn faces_can_be_split_and_recolored() {
    let mut s = logo();
    s.run(Cmd::Facets);
    assert_eq!(fx(&mut s).facets, Some(Facets::default()));
    s.press("折り紙");
    let f = fx(&mut s).facets.unwrap();
    assert_eq!((f.kind, f.count), (FacetKind::Fold, 4));
    s.press("面2の色");
    assert_eq!(s.tab().target, Target::Facet(1));
    s.app().apply_color(Color::hex(0x123456));
    assert_eq!(fx(&mut s).facets.unwrap().colors[1], Color::hex(0x123456));
    s.press("選んだ面の色を外す");
    assert_eq!(fx(&mut s).facets.unwrap().colors.len(), 2);
    s.press("面の色を足す");
    assert_eq!((fx(&mut s).facets.unwrap().colors.len(), s.tab().target), (3, Target::Facet(2)));
    s.press("色の組 夜空");
    assert_eq!(fx(&mut s).facets.unwrap().colors[0], Color::hex(0x1b2a6b));
    let seed = fx(&mut s).facets.unwrap().seed;
    s.press("別の割り方にする");
    assert_eq!(fx(&mut s).facets.unwrap().seed, seed + 1);
    // テープは、線に分けた文字になる
    assert_eq!(words(&mut s).bones, None);
    s.press("テープを重ねる");
    assert!(words(&mut s).bones.is_some() && fx(&mut s).facets.unwrap().kind == FacetKind::Strip);
    s.run(Cmd::Undo);
    assert!(words(&mut s).bones.is_none() && fx(&mut s).facets.unwrap().kind == FacetKind::Fold, "1回で戻る");
    s.run(Cmd::Facets);
    assert_eq!((fx(&mut s).facets, s.tab().target), (None, Target::Fill));
}

#[test]
fn letters_built_from_lines_stay_editable() {
    let mut s = logo();
    s.run(Cmd::Bones);
    let b = words(&mut s).bones.unwrap();
    assert!(b.round && b.ball == 0.0);
    s.press("平らな端");
    assert!(!words(&mut s).bones.unwrap().round);
    s.run(Cmd::EditText);
    s.key(Modifiers::CTRL, Key::A);
    s.ime(&["XYZ"], "XYZ");
    s.key(Modifiers::NONE, Key::Escape);
    let t = words(&mut s);
    assert!(t.text == "XYZ" && t.bones.is_some(), "打ち直しても、線で組んだまま");
    s.run(Cmd::Bones);
    assert_eq!(words(&mut s).bones, None);
}

#[test]
fn inner_lines_and_rough_edges_fit_the_size() {
    let mut s = logo();
    s.run(Cmd::Inline);
    s.press("3本");
    let i = fx(&mut s).inline.unwrap();
    assert!(i.count == 3 && i.width > Inline::default().width, "120pxの文字に合わせて太くなる");
    s.press("内側の線の色");
    s.app().apply_color(Color::hex(0xffcc00));
    assert_eq!(fx(&mut s).inline.unwrap().color, Color::hex(0xffcc00));
    s.run(Cmd::Rough);
    s.press("印刷のかすれ");
    let r = fx(&mut s).rough.unwrap();
    assert_eq!((r.kind, r.size), (RoughKind::Print, 18.0));
    // 大きさを変えると、一緒に変わる
    s.tab().edit("", None, |d| d.layer_mut(1).unwrap().transform(Default::default(), 2.0, 0.0));
    let e = fx(&mut s);
    assert_eq!((e.rough.unwrap().size, e.inline.unwrap().width), (36.0, i.width * 2.0));
    // 図形にも付けられるが、絵やフォルダには付けられない
    s.open("b", page(vec![shape(1, 100.0, 100.0, 200.0, 200.0, 0xff0000)]));
    s.tab().select(vec![1]);
    s.steps(2);
    s.run(Cmd::Facets);
    assert!(fx(&mut s).facets.is_some() && !s.app().enabled(Cmd::Bones));
    s.run(Cmd::Group);
    assert!(!s.app().enabled(Cmd::Rough));
}

#[test]
fn logo_styles_change_lines_but_keep_what_was_made_by_hand() {
    let mut s = logo();
    s.run(Cmd::Book(Page::Style));
    let put = |s: &mut Window, name: &str| {
        let i = STYLES.iter().position(|x| x.name == name).unwrap();
        s.run(Cmd::Style(i));
    };
    put(&mut s, "線と玉");
    assert!(words(&mut s).bones.unwrap().ball > 1.0);
    put(&mut s, "白フチ");
    assert_eq!(words(&mut s).bones, None, "スタイルの線は、次のスタイルで元の字に戻る");
    s.run(Cmd::Bones);
    let own = words(&mut s).bones;
    put(&mut s, "白フチ");
    assert_eq!(words(&mut s).bones, own, "自分で組んだ線は残る");
    // どの見本も、文字が見える
    let plain = s.doc().clone();
    for x in STYLES.iter().filter(|x| x.group == "ロゴ") {
        s.tab().doc = plain.clone();
        s.tab().select(vec![1]);
        put(&mut s, x.name);
        let t = s.tab();
        let c = t.renderer.scenes(&t.doc).remove(0).flatten();
        let first = &c[..4];
        let n = c.chunks(4).filter(|p| *p != first).count();
        assert!(n > 2000, "{} {n}", x.name);
    }
    // 自分で作った見た目を、見本帳に残せる
    put(&mut s, "紙テープ");
    s.app().keep(Page::Style);
    let e = s.app().library.entries.last().unwrap().clone();
    s.run(Cmd::Undo);
    s.app().use_entry(&e);
    assert!(words(&mut s).bones.is_some() && fx(&mut s).facets.unwrap().kind == FacetKind::Strip);
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_ornaments() {
    let Ok(dir) = std::env::var("GD_SHOTS") else { return };
    let fonts = std::sync::Arc::new(gd_text::Fonts::system());
    for (n, font) in ["Rounded Mplus 1c", "BIZ UDPGothic", "Shippori Mincho"].into_iter().enumerate() {
        let list: Vec<&Style> = STYLES.iter().filter(|s| s.group == "ロゴ").collect();
        let mut d = Document::new("", 1500, 170 * list.len().div_ceil(3) as u32, Some(Color::hex(0xefeae0)));
        for (i, s) in list.into_iter().enumerate() {
            let mut l = text(i as Id + 1, 20.0 + 500.0 * (i % 3) as f64, 10.0 + 170.0 * (i / 3) as f64, 100.0, "月夜の将棋");
            let Content::Text(t) = &mut l.content else { continue };
            (t.font, t.weight, t.bones, t.fill) = (font.into(), 800, s.bones, s.fill.unwrap());
            l.effects = (s.effects)(1.25);
            d.screens[0].layers.push(l);
            d.next_id = 100;
        }
        let s = gd_render::Renderer::new(fonts.clone()).scenes(&d).remove(0);
        gd_io::write_png(&std::path::Path::new(&dir).join(format!("style-{n}.png")), s.width, s.height, &s.flatten()).unwrap();
    }
}
