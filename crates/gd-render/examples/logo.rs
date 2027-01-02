//! ロゴの飾りを並べて見る。`cargo run -p gd-render --example logo -- 出力.png [文字]`
use std::sync::Arc;

use gd_core::{
    kurbo::{Affine, Shape as _},
    *,
};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let word = a.get(1).map_or("星空ロゴABC", |s| s);
    let fonts = Arc::new(gd_text::Fonts::system());
    let mut r = gd_render::Renderer::new(fonts.clone());
    let (cw, ch) = (760.0, 170.0);
    let (round, sans, mincho) = ("Rounded Mplus 1c", "BIZ UDPGothic", "Shippori Mincho");
    let paper = |l: &[u32]| l.iter().map(|c| Color::hex(*c)).collect::<Vec<_>>();
    let f = |kind, colors: &[u32], count, angle, shade| Some(Facets { kind, colors: paper(colors), count, angle, shade, ..Default::default() });
    let white = |w| vec![Stroke { color: Color::WHITE, width: w, corner: Corner::Round }];
    let list: Vec<(&str, u32, Option<Bones>, Effects)> = vec![
        (round, 0xe8456b, None, Effects { facets: f(FacetKind::Slash, &[0xf25c54, 0xf7b267, 0x2a9d8f], 1, 24.0, 0.3), ..Default::default() }),
        (
            round,
            0xe8456b,
            None,
            Effects {
                facets: f(FacetKind::Slash, &[0x3a86ff, 0x8338ec, 0xff006e, 0xffbe0b], 2, 30.0, 0.0),
                strokes: white(8.0),
                shadow: Some(Shadow::default()),
                ..Default::default()
            },
        ),
        (round, 0xe8456b, None, Effects { facets: f(FacetKind::Fold, &[0xff9aa2, 0xffdac1, 0xb5ead7, 0xc7ceea], 4, 0.0, 0.4), ..Default::default() }),
        (
            round,
            0xe8456b,
            None,
            Effects {
                facets: f(FacetKind::Stripe, &[0xff5d8f, 0xffffff], 9, 35.0, 0.0),
                strokes: vec![Stroke { color: Color::hex(0x5a2a6a), width: 6.0, corner: Corner::Round }],
                ..Default::default()
            },
        ),
        (
            sans,
            0x333333,
            Some(Bones { width: 0.13, round: false, ..Default::default() }),
            Effects { facets: f(FacetKind::Strip, &[0xef476f, 0xffd166, 0x06d6a0, 0x118ab2], 1, 0.0, 0.5), ..Default::default() },
        ),
        (round, 0xe8456b, None, Effects { facets: f(FacetKind::Letter, &[0xef476f, 0xffd166, 0x06d6a0, 0x118ab2], 1, 0.0, 0.6), ..Default::default() }),
        (round, 0x1d3557, None, Effects { inline: Some(Inline { count: 1, width: 2.0, gap: 3.0, ..Default::default() }), ..Default::default() }),
        (round, 0x1d3557, None, Effects { inline: Some(Inline { count: 3, width: 1.2, gap: 2.0, color: Color::hex(0xffd166) }), ..Default::default() }),
        (sans, 0x1d3557, Some(Bones { width: 0.03, ball: 2.8, ..Default::default() }), Default::default()),
        (sans, 0x1d3557, Some(Bones { width: 0.035, gap: 0.05, round: false, ..Default::default() }), Default::default()),
        (
            round,
            0xd62839,
            None,
            Effects {
                rough: Some(Rough { kind: RoughKind::Cut, power: 0.5, size: 14.0, ..Default::default() }),
                strokes: white(7.0),
                shadow: Some(Shadow { dy: 3.0, blur: 4.0, ..Default::default() }),
                ..Default::default()
            },
        ),
        (mincho, 0x7a1f1f, None, Effects { rough: Some(Rough { kind: RoughKind::Print, power: 0.5, size: 10.0, ..Default::default() }), ..Default::default() }),
        (round, 0x111111, None, Effects { rough: Some(Rough { kind: RoughKind::Scratch, power: 0.5, size: 10.0, ..Default::default() }), ..Default::default() }),
        (
            round,
            0xe8456b,
            None,
            Effects {
                facets: f(FacetKind::Fold, &[0xf25c54, 0xf7b267, 0x2a9d8f, 0x264653], 5, 0.0, 0.3),
                rough: Some(Rough { kind: RoughKind::Cut, power: 0.6, size: 16.0, ..Default::default() }),
                shadow: Some(Shadow { dy: 3.0, blur: 4.0, ..Default::default() }),
                ..Default::default()
            },
        ),
    ];
    let mut d = Document::new("", cw as u32 * 2, (ch * list.len().div_ceil(2) as f64) as u32, Some(Color::hex(0xe9e4da)));
    for (i, (font, fill, bones, effects)) in list.into_iter().enumerate() {
        let t = Text { text: word.into(), font: font.into(), weight: 800, size: 120.0, fill: Fill::Solid(Color::hex(fill)), bones, ..Default::default() };
        let b = (Affine::IDENTITY * gd_text::layout(&fonts, &t).outline).bounding_box();
        let id = d.new_id();
        let mut l = Layer::new(id, Content::Text(t));
        l.xf = Xf::at((i % 2) as f64 * cw + 20.0 - b.x0, (i / 2) as f64 * ch + 20.0 - b.y0);
        l.effects = effects;
        d.screens[0].layers.push(l);
    }
    let start = std::time::Instant::now();
    let s = r.scenes(&d).remove(0);
    println!("{:?}", start.elapsed());
    image::save_buffer(&a[0], &s.flatten(), s.width, s.height, image::ColorType::Rgba8).unwrap();
}
