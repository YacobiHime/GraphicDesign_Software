use gd_core::{
    Align, Color, Fill, Text,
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
