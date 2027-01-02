//! ロゴの飾り。面の塗り分け、内側の線、線で組む文字、縁の荒れ。

use std::{sync::Arc, time::Instant};

use gd_core::{kurbo::Shape as _, *};
use gd_render::{Renderer, Scene};
use gd_text::{Fonts, layout};

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")]))
}
fn block(w: f64, h: f64, fx: Effects) -> Document {
    let mut d = Document::new("", 200, 120, None);
    let id = d.new_id();
    let mut l = Layer::new(id, Content::Shape(Shape { w, h, fill: Fill::Solid(Color::BLACK), ..Default::default() }));
    (l.xf, l.effects) = (Xf::at(20.0, 20.0), fx);
    d.screens[0].layers.push(l);
    d
}
fn draw(d: &Document) -> Scene {
    Renderer::new(fonts()).scenes(d).remove(0)
}
fn at(s: &Scene, x: usize, y: usize) -> [u8; 4] {
    s.flatten()[(y * s.width as usize + x) * 4..][..4].try_into().unwrap()
}

#[test]
fn faces_cover_the_whole_shape_without_gaps() {
    let colors = [0xff0000, 0x00ff00, 0x0000ff].map(Color::hex).to_vec();
    for kind in FacetKind::ALL {
        for seed in 1..6 {
            let f = Facets { kind, colors: colors.clone(), count: 5, shade: 0.0, seed, ..Default::default() };
            let s = draw(&block(160.0, 80.0, Effects { facets: Some(f), ..Default::default() }));
            let (mut seen, px) = (std::collections::BTreeSet::new(), s.flatten());
            for y in 21..99 {
                for x in 21..179 {
                    let p = &px[(y * 200 + x) * 4..][..4];
                    assert_eq!(p[3], 255);
                    // 下の塗り（黒）が透けて見えない
                    assert!(p[0] as u32 + p[1] as u32 + p[2] as u32 > 200, "{kind:?} {seed} ({x},{y}) {p:?}");
                    seen.insert(p.iter().take(3).position(|v| *v > 200));
                }
            }
            assert_eq!(at(&s, 10, 60)[3], 0, "形の外は塗らない");
            assert!(seen.len() >= if kind.has_count() { 2 } else { 1 }, "{kind:?}");
        }
    }
}

#[test]
fn inner_lines_follow_the_edge() {
    let line = Inline { color: Color::WHITE, count: 2, width: 2.0, gap: 4.0 };
    let s = draw(&block(160.0, 80.0, Effects { inline: Some(line), ..Default::default() }));
    // 縁から4〜6画素と、10〜12画素
    let row: Vec<bool> = (20..40).map(|x| at(&s, x, 60)[0] > 128).collect();
    assert_eq!(row.iter().enumerate().filter(|v| *v.1).map(|v| v.0).collect::<Vec<_>>(), [4, 5, 10, 11]);
    assert_eq!((20..40).map(|y| at(&s, 100, y)[0] > 128).collect::<Vec<_>>(), row, "上の縁でも同じ");
}

#[test]
fn worn_edges_lose_ink_but_keep_the_shape() {
    let full = draw(&block(160.0, 80.0, Effects::default())).flatten();
    let ink = |p: &[u8]| p.chunks(4).map(|p| p[3] as u64).sum::<u64>() as f64;
    for kind in [RoughKind::Print, RoughKind::Scratch] {
        let mut last = 1.0;
        for power in [0.2, 0.5, 0.9] {
            let fx = Effects { rough: Some(Rough { kind, power, size: 8.0, ..Default::default() }), ..Default::default() };
            let s = draw(&block(160.0, 80.0, fx.clone())).flatten();
            let left = ink(&s) / ink(&full);
            assert!(left < last && left > 0.1, "{kind:?} {power} {left}");
            last = left;
            assert!(s.chunks(4).zip(full.chunks(4)).all(|(a, b)| a[3] <= b[3]), "外へはみ出さない");
            // 置く場所を変えても、荒れ方は物に付いていく
            let mut d = block(160.0, 80.0, fx);
            d.screens[0].layers[0].xf.x += 7.0;
            let m = draw(&d).flatten();
            assert!((0..120 * 200).filter(|i| i % 200 < 190).all(|i| s[i * 4 + 3].abs_diff(m[(i + 7) * 4 + 3]) <= 1));
        }
    }
}

#[test]
fn cut_edges_stay_near_the_shape() {
    let p = gd_core::kurbo::Circle::new((100.0, 60.0), 50.0).to_path(0.1);
    let r = Rough { power: 1.0, size: 12.0, ..Default::default() };
    let c = r.cut(&p, 1.0);
    assert_eq!(c, r.cut(&p, 1.0), "いつも同じ切り方");
    assert_ne!(c, Rough { seed: 2, ..r }.cut(&p, 1.0));
    assert!(c.segments().count() > 12 && c.segments().all(|s| matches!(s, gd_core::kurbo::PathSeg::Line(_))));
    assert!((c.area().abs() / p.area().abs() - 1.0).abs() < 0.12);
    // 2倍の大きさの物では、元の座標で半分の細かさになる
    assert!(r.cut(&p, 2.0).segments().count() > c.segments().count() * 3 / 2);
}

fn bones(s: &str, font: &str, b: Bones) -> gd_text::Layout {
    layout(&fonts(), &Text { text: s.into(), font: font.into(), size: 100.0, bones: Some(b), ..Default::default() })
}

#[test]
fn letters_can_be_built_from_lines() {
    let fonts = fonts();
    let font = fonts.default_family().to_owned();
    let plain = layout(&fonts, &Text { text: "AC7x".into(), font: font.clone(), size: 100.0, ..Default::default() });
    let (thin, thick) = (bones("AC7x", &font, Bones { width: 0.03, ..Default::default() }), bones("AC7x", &font, Bones { width: 0.06, ..Default::default() }));
    assert_eq!((plain.pieces.len(), thin.pieces.len()), (4, 4));
    for (a, b) in plain.pieces.iter().zip(&thin.pieces) {
        let (p, q) = (a.path.bounding_box(), b.path.bounding_box());
        assert!((p.x0 - q.x0).abs() < 8.0 && (p.x1 - q.x1).abs() < 8.0 && (p.y0 - q.y0).abs() < 8.0 && (p.y1 - q.y1).abs() < 8.0, "元の字と同じ大きさ {p:?} {q:?}");
        assert_eq!(a.range, b.range, "打ち直す時の場所は変わらない");
    }
    // Aは折れた1本と横の1本、Cと7は1本、xは交わる2本
    let n: Vec<usize> = thin.pieces.iter().map(|p| p.parts.len()).collect();
    assert_eq!(n, [2, 1, 1, 2]);
    let ink = |l: &gd_text::Layout| l.pieces.iter().flat_map(|p| &p.parts).map(|p| p.area().abs()).sum::<f64>();
    assert!((ink(&thick) / ink(&thin) - 2.0).abs() < 0.15, "太さに比例する {}", ink(&thick) / ink(&thin));
    // 玉は、ほかの線に触れていない端だけに付く
    let balls = bones("A", &font, Bones { width: 0.03, ball: 3.0, ..Default::default() });
    let round = std::f64::consts::PI * 4.5 * 4.5;
    let extra = ink(&balls) - ink(&bones("A", &font, Bones { width: 0.03, ..Default::default() }));
    assert!((extra / round - 2.0).abs() < 0.6, "{}", extra / round);
    // 切れ目を入れると、横の線が縦の線から離れる
    let gap = bones("A", &font, Bones { width: 0.03, gap: 0.05, ..Default::default() });
    let long = |l: &gd_text::Layout| l.pieces[0].parts.iter().map(|p| p.bounding_box().width()).fold(f64::MAX, f64::min);
    assert!(long(&bones("A", &font, Bones { width: 0.03, ..Default::default() })) - long(&gap) > 8.0);
}

#[test]
fn every_letter_survives_being_built_from_lines() {
    // PCにある、よく使う書体で確かめる
    const NAMES: [&str; 10] = ["BIZ UDPGothic", "BIZ UDGothic", "Yu Gothic", "Meiryo", "MS Gothic", "Yu Mincho", "Shippori Mincho", "IPAGothic", "Arial", "Times New Roman"];
    let fonts = Fonts::system();
    let text = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789!?&.,あいうえおきさぬめるんアガパヴ永遠魔法使月夜星空龍鬱。、ー・";
    for f in NAMES.iter().filter_map(|n| fonts.family(n)) {
        let t = Text { text: text.into(), font: f.name.clone(), weight: 100, size: 100.0, ..Default::default() };
        let (plain, lines) = (layout(&fonts, &t), layout(&fonts, &Text { bones: Some(Bones::default()), ..t.clone() }));
        for (a, b) in plain.pieces.iter().zip(&lines.pieces) {
            let (p, q, c) = (a.path.bounding_box().inflate(14.0, 14.0), b.path.bounding_box(), &text[b.range.clone()]);
            assert!(!b.parts.is_empty() && q.is_finite(), "{} {c}", f.name);
            assert!(p.union(q) == p, "{} {c}：元の字からはみ出さない {p:?} {q:?}", f.name);
        }
    }
    // 一度組んだ字は、太さを変えてもすぐ出る
    let t = Text { text: text.into(), font: fonts.default_family().into(), size: 100.0, bones: Some(Bones { width: 0.1, ..Default::default() }), ..Default::default() };
    let now = Instant::now();
    layout(&fonts, &t);
    assert!(now.elapsed().as_millis() < 1500, "{:?}", now.elapsed());
}
