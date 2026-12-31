use gd_core::{
    Align, Bend, Color, Curve, Fill, Mark, Text,
    kurbo::{Point, Shape},
};
use gd_text::{Fonts, layout};

fn fonts() -> Fonts {
    Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fonts/BIZUDPGothic-subset.ttf")])
}
fn text(s: &str) -> Text {
    Text {
        text: s.into(),
        font: "BIZ UDPGothic".into(),
        weight: 400,
        size: 100.0,
        fill: Fill::Solid(Color::BLACK),
        align: Align::Start,
        vertical: false,
        line_height: 1.2,
        spacing: 0.0,
        ..Default::default()
    }
}

#[test]
fn japanese_name_and_fallback() {
    let f = fonts();
    let fam = f.family("BIZ UDPゴシック").expect("日本語名でも見つかる");
    assert_eq!((fam.name.as_str(), fam.label.as_str(), fam.japanese), ("BIZ UDPGothic", "BIZ UDPゴシック", true));
    let l = layout(&f, &Text { font: "ない書体".into(), ..text("あ") });
    assert!(l.substituted);
    assert!(l.outline.area().abs() > 100.0, "代わりの書体で描かれる");
}

#[test]
fn horizontal_lines_and_alignment() {
    let f = fonts();
    let l = layout(&f, &text("月夜の\n魔法使い"));
    assert_eq!(l.lines.len(), 2);
    assert_eq!((l.bounds.x0, l.bounds.y0, l.bounds.y1), (0.0, 0.0, 240.0));
    let ink = l.outline.bounding_box();
    assert!(ink.y0 > 0.0 && ink.y1 < 240.0 && ink.x0 >= -1.0 && ink.x1 <= l.bounds.x1 + 1.0, "{ink:?}");
    // 中央・右そろえは、原点を基準に広がる
    let c = layout(&f, &Text { align: Align::Center, ..text("月夜") });
    assert!((c.bounds.x0 + c.bounds.x1).abs() < 1e-6);
    let e = layout(&f, &Text { align: Align::End, ..text("月夜") });
    assert!(e.bounds.x1.abs() < 1e-6 && e.bounds.x0 < -150.0);
}

#[test]
fn spacing_is_not_added_after_the_last_letter() {
    let f = fonts();
    let w = |s| layout(&f, &Text { spacing: s, ..text("月夜魔") }).bounds.width();
    assert!((w(0.1) - w(0.0) - 20.0).abs() < 1e-6);
}

#[test]
fn vertical_goes_down_and_left_with_vertical_glyphs() {
    let f = fonts();
    let v = |s: &str| layout(&f, &Text { vertical: true, ..text(s) });
    let l = v("月夜\n魔法");
    assert_eq!((l.bounds.x0, l.bounds.x1, l.bounds.y0), (-240.0, 0.0, 0.0));
    assert!(l.bounds.height() > 190.0);
    let ink = l.outline.bounding_box();
    assert!(ink.x0 > -240.0 && ink.x1 < 0.0 && ink.y0 >= -1.0 && ink.y1 <= l.bounds.y1 + 1.0, "{ink:?}");
    // 長音は縦の棒になる
    let bar = v("ー").outline.bounding_box();
    assert!(bar.height() > bar.width() * 2.0, "{bar:?}");
    // 読点は列の右上に来る
    let comma = v("、").outline.bounding_box();
    assert!(comma.center().x > -60.0 && comma.center().y < 50.0, "{comma:?}");
}

#[test]
fn vertical_digits_and_latin() {
    let f = fonts();
    let v = |s: &str| layout(&f, &Text { vertical: true, ..text(s) });
    let l = v("月12月");
    assert_eq!(l.lines[0].stops.len(), 4, "2桁の数字は1文字分にまとまる");
    assert!((l.lines[0].stops[2].1 - l.lines[0].stops[1].1 - 100.0).abs() < 1e-6);
    let abc = v("ABCabc").outline.bounding_box();
    assert!(abc.height() > abc.width() * 2.0, "英単語は右へ倒れる: {abc:?}");
    assert_eq!(v("0123").lines[0].stops.len(), 5, "長い数字はまとめない");
}

#[test]
fn caret_moves_by_letter_and_line() {
    let f = fonts();
    let s = "あいう\nえお";
    let l = layout(&f, &text(s));
    let mut b = 0;
    let mut seen = vec![0];
    while l.step(b, true) != b {
        b = l.step(b, true);
        seen.push(b);
    }
    assert_eq!(seen, vec![0, 3, 6, 9, 10, 13, 16]);
    assert_eq!(l.step(10, false), 9);
    assert_eq!(l.step_line(3, true), 13);
    assert_eq!(l.step_line(13, true), 16);
    assert_eq!(l.line_range(12), 10..16);
    assert_eq!(l.hit(Point::new(-50.0, -50.0)), 0);
    assert_eq!(l.hit(Point::new(9999.0, 130.0)), 16);
    assert_eq!(l.selection(3..13).len(), 2);
    // 空の文字でも、書き始めの位置を示せる
    let e = layout(&f, &text(""));
    assert_eq!(e.lines.len(), 1);
    assert_eq!(e.caret(0).p1.y, 120.0);
}

fn with_ruby(s: &str, list: &[(&str, &str)]) -> Text {
    let mut t = text(s);
    for (on, r) in list {
        let i = s.find(on).unwrap();
        t.set_ruby(i, i + on.len(), r);
    }
    t
}

#[test]
fn ruby_sits_above_without_moving_the_text() {
    let f = fonts();
    let plain = layout(&f, &text("月夜の魔法"));
    let l = layout(&f, &with_ruby("月夜の魔法", &[("月夜", "あい")]));
    // 本文の位置は変わらず、箱だけが上へ広がる
    assert_eq!(l.lines[0].stops, plain.lines[0].stops);
    assert_eq!((l.bounds.y0, l.bounds.y1), (-40.0, 120.0));
    let ink = l.outline.bounding_box();
    assert!(ink.y0 < 5.0 && ink.y0 > -40.0, "{ink:?}");
    // 行の間は、ルビが入るだけ空く
    let two = layout(&f, &with_ruby("月夜の\n魔法", &[("魔法", "あい")]));
    assert_eq!(two.lines[1].pos, 155.0);
    assert_eq!(two.hit(Point::new(0.0, 130.0)), 10, "行の間は、次の行として選ぶ");
    assert_eq!(two.hit(Point::new(0.0, 60.0)), 0);
    // ルビのない行との間は、ふだんのまま
    let first = layout(&f, &with_ruby("月夜の\n魔法", &[("月夜", "あい")]));
    assert_eq!(first.lines[1].pos, 120.0);
}

#[test]
fn long_ruby_hangs_over_and_then_widens_the_text() {
    let f = fonts();
    let w = |s: &str, on: &str, r: &str| layout(&f, &with_ruby(s, &[(on, r)])).lines[0].stops.last().unwrap().1;
    // 仮名の隣なら、片側に本文の1/4文字分まではみ出せる
    assert!((w("の月の", "月", "あいう") - w("の月の", "月", "あ")).abs() < 1.0);
    // もっと長ければ、本文の間が空く
    assert!(w("の月の", "月", "あいうえおあいう") > w("の月の", "月", "あ") + 100.0);
    // 漢字の隣へははみ出さない
    assert!(w("夜月夜", "月", "あいう") > w("夜月夜", "月", "あ") + 20.0);
    // 隣り合うルビは、重ならない
    let l = layout(&f, &with_ruby("月夜", &[("月", "あいうえ"), ("夜", "あいうえ")]));
    assert!(l.lines[0].stops[1].1 > 150.0 && l.bounds.width() > 340.0, "{:?}", l.lines[0].stops);
}

#[test]
fn vertical_ruby_goes_to_the_right() {
    let f = fonts();
    let mut t = with_ruby("月夜の\n魔法", &[("月夜", "あい"), ("魔法", "あいう")]);
    t.vertical = true;
    let l = layout(&f, &t);
    assert_eq!((l.bounds.x1, l.bounds.x0), (40.0, -155.0 - 120.0));
    let ink = l.outline.bounding_box();
    assert!(ink.x1 > 0.0 && ink.x1 < 40.0, "{ink:?}");
    // 行をまたぐルビや、範囲の壊れたルビは無視する
    t.ruby = vec![gd_core::Ruby { start: 3, end: 13, text: "あ".into() }, gd_core::Ruby { start: 1, end: 2, text: "あ".into() }];
    layout(&f, &t);
}

#[test]
fn one_letter_is_changed_in_place() {
    let f = fonts();
    let plain = layout(&f, &text("月夜の"));
    let with = |g: &dyn Fn(&mut Mark)| {
        let mut t = text("月夜の");
        t.set_mark(3..6, g);
        layout(&f, &t)
    };
    let ink = |l: &gd_text::Layout, i: usize| l.pieces[i].path.bounding_box();
    // 動かしても、ほかの字の場所は変わらない
    let up = with(&|m| m.dy = -0.2);
    assert!((ink(&up, 1).y0 - ink(&plain, 1).y0 + 20.0).abs() < 1e-6);
    assert_eq!((ink(&up, 0), ink(&up, 2)), (ink(&plain, 0), ink(&plain, 2)));
    // 大きくすると、字の下の線をそろえたまま、次の字が離れる
    let big = with(&|m| m.size = 1.5);
    assert!((ink(&big, 1).width() / ink(&plain, 1).width() - 1.5).abs() < 0.01);
    assert!((ink(&big, 2).x0 - ink(&plain, 2).x0 - 50.0).abs() < 1.0, "{:?} {:?}", ink(&big, 2), ink(&plain, 2));
    assert!((big.lines[0].stops[2].1 - big.lines[0].stops[1].1 - 150.0).abs() < 1e-6, "カーソルの場所も合う");
    // 向きを変えても、字の中心はほぼ動かない
    let turned = with(&|m| m.rot = 90.0);
    let d = ink(&turned, 1).center() - ink(&plain, 1).center();
    assert!(d.hypot() < 12.0, "{d:?}");
    // 色は、形とは別に取り出せる
    assert!(plain.tints().is_none());
    let red = with(&|m| m.color = Some(Color::hex(0xff0000)));
    let (rest, own) = red.tints().unwrap();
    assert_eq!((own.len(), own[0].1.bounding_box()), (1, ink(&plain, 1)));
    assert_eq!(rest.elements().len() + own[0].1.elements().len(), plain.outline.elements().len());
}

#[test]
fn bent_text_keeps_its_carets() {
    let f = fonts();
    for vertical in [false, true] {
        let t = Text { vertical, ..text("月夜の魔法\n使い") };
        let flat = layout(&f, &t);
        for curve in [Curve::Arc, Curve::Arch, Curve::Top, Curve::Bottom, Curve::Bulge, Curve::Wave, Curve::Rise] {
            for amount in [-1.0, -0.4, 0.4, 1.0] {
                let bend = Bend { curve, amount, slant: 0.3, side: 0.4, depth: -0.4 };
                let l = layout(&f, &Text { bend, ..t.clone() });
                let ink = l.outline.bounding_box();
                assert!(ink.is_finite() && l.bounds.inflate(3.0, 3.0).union(ink) == l.bounds.inflate(3.0, 3.0), "{curve:?} {amount}: {ink:?} {:?}", l.bounds);
                assert_eq!(l.lines.len(), flat.lines.len());
                // 描いてある字を押すと、その字の前か後ろにカーソルが来る
                for p in &l.pieces {
                    let at = l.hit(p.path.bounding_box().center());
                    assert!(at == p.range.start || at == p.range.end, "{vertical} {curve:?} {amount}: {:?} → {at}", p.range);
                }
            }
        }
    }
    // 曲げる強さが0なら、何も変わらない
    let t = Text { bend: Bend { curve: Curve::Arc, ..Default::default() }, ..text("月夜") };
    assert_eq!(layout(&f, &t).outline, layout(&f, &text("月夜")).outline);
}
