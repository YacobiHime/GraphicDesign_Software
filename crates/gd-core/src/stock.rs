//! 最初から入っている見本。色・グラデーション・図形・トーンカーブ。

use kurbo::{Affine, BezPath, Circle, Point, Rect, Shape as _};

use crate::{Color, Curves, Fill, Shape, Stops};

/// 色のまとまり。名前のない色は、色の番号で呼ぶ。
pub struct Colors {
    pub name: &'static str,
    pub list: &'static [(&'static str, u32)],
}

#[rustfmt::skip]
pub const COLORS: &[Colors] = &[
    Colors { name: "ゲーム画面", list: &[
        ("体力", 0xe23b4e), ("体力（少ない）", 0xff8a3c), ("魔力", 0x3f7be8), ("スタミナ", 0x5cc46a), ("経験値", 0xf2c230),
        ("決定", 0x2fa36b), ("注意", 0xf0a020), ("危険", 0xd23434), ("ふつう", 0xb8bec9), ("良い品", 0x58c26c),
        ("めずらしい", 0x3f8cf0), ("とてもめずらしい", 0xa65cf0), ("伝説", 0xf59a23), ("文字枠", 0x141a33), ("枠の縁", 0xd8b66a), ("文字", 0xf5f2e8),
    ] },
    Colors { name: "あざやか", list: &[("", 0xef4444), ("", 0xf97316), ("", 0xfacc15), ("", 0x22c55e), ("", 0x06b6d4), ("", 0x3b82f6), ("", 0xa855f7), ("", 0xec4899)] },
    Colors { name: "パステル", list: &[("", 0xfbcfe8), ("", 0xbfdbfe), ("", 0xbbf7d0), ("", 0xfef3c7), ("", 0xe9d5ff), ("", 0xfed7aa), ("", 0xc7f0ee), ("", 0xfecdd3)] },
    Colors { name: "紙とピンク", list: &[("", 0xf9f8f6), ("", 0xefeceb), ("", 0xebe7e5), ("", 0xdcdcdc), ("", 0xeac3c5), ("", 0x9a928e), ("", 0x6f6863), ("", 0x201c16)] },
    Colors { name: "大地", list: &[("", 0x78350f), ("", 0x92400e), ("", 0xb45309), ("", 0xd9a066), ("", 0x65a30d), ("", 0x3f6212), ("", 0x44403c), ("", 0xe7dcc8)] },
    Colors { name: "肌", list: &[("", 0xffe9de), ("", 0xffe0d1), ("", 0xf1c27d), ("", 0xe0ac69), ("", 0xc68642), ("", 0x8d5524), ("", 0x5c3a21), ("", 0xf2a593)] },
    Colors { name: "夜と星", list: &[("", 0x0f0c29), ("", 0x1b2057), ("", 0x302b63), ("", 0x4a35a8), ("", 0x7c6cf0), ("", 0x8e9eab), ("", 0xffe27a), ("", 0xfff6d6)] },
    Colors { name: "灰色", list: &[
        ("", 0x000000), ("", 0x111111), ("", 0x222222), ("", 0x333333), ("", 0x444444), ("", 0x555555), ("", 0x666666), ("", 0x777777),
        ("", 0x888888), ("", 0x999999), ("", 0xaaaaaa), ("", 0xbbbbbb), ("", 0xcccccc), ("", 0xdddddd), ("", 0xeeeeee), ("", 0xffffff),
    ] },
];

/// グラデーションの見本。色は等しい間隔で並ぶ。
pub struct Ramp {
    pub name: &'static str,
    pub group: &'static str,
    colors: &'static [u32],
    /// 最初と最後の色の濃さ（%）
    ends: [u8; 2],
    round: bool,
}
const fn ramp(name: &'static str, group: &'static str, colors: &'static [u32]) -> Ramp {
    Ramp { name, group, colors, ends: [100, 100], round: false }
}
const fn veil(name: &'static str, colors: &'static [u32], ends: [u8; 2], round: bool) -> Ramp {
    Ramp { name, group: "光と影（透ける）", colors, ends, round }
}

pub const RAMPS: &[Ramp] = &[
    ramp("夕焼け", "空", &[0x2b1055, 0x7597de, 0xff7e5f, 0xfeb47b]),
    ramp("青空", "空", &[0x2f80ed, 0x8fd0ff, 0xeaf7ff]),
    ramp("朝焼け", "空", &[0x5b7fd6, 0xf6c1d0, 0xffe3b0]),
    ramp("夜空", "空", &[0x0f0c29, 0x302b63, 0x24243e, 0x8e9eab]),
    ramp("深い海", "自然", &[0x0f2027, 0x203a43, 0x2c5364, 0x43cea2]),
    ramp("森", "自然", &[0x134e5e, 0x71b280, 0xd4fc79]),
    ramp("桜", "自然", &[0xfff1f2, 0xfbcfe8, 0xf9a8d4, 0xeac3c5]),
    ramp("炎", "自然", &[0xfff3b0, 0xffb02e, 0xf4511e, 0x7a1408]),
    ramp("金", "金属", &[0xfff3b8, 0xe9b84a, 0xb38728, 0xfcf0b0]),
    ramp("金の光沢", "金属", &[0xbf953f, 0xfcf6ba, 0xb38728, 0xfbf5b7]),
    ramp("銀", "金属", &[0xffffff, 0xb9c2cc, 0x76808c, 0xe8edf2]),
    ramp("銅", "金属", &[0xffe0c2, 0xc77b43, 0x7d3f1c, 0xe8a877]),
    ramp("水色のボタン", "ボタン", &[0x6fd0ff, 0x2a86e0]),
    ramp("緑のボタン", "ボタン", &[0x8fe07a, 0x2f9a4a]),
    ramp("赤のボタン", "ボタン", &[0xff8f7a, 0xd2334a]),
    ramp("紺のボタン", "ボタン", &[0x5a6bd8, 0x26306f]),
    ramp("体力の棒", "ボタン", &[0xff9a8a, 0xe23b4e, 0xa31c30]),
    ramp("虹", "カラフル", &[0xff5f6d, 0xffc371, 0xf9f871, 0x5ee7a0, 0x5aa9ff, 0xb07cff]),
    ramp("オーロラ", "カラフル", &[0xa8edea, 0xfed6e3, 0xd299c2, 0xfef9d7]),
    ramp("桃", "カラフル", &[0xffecd2, 0xfcb69f]),
    ramp("ミント", "カラフル", &[0xa8ff78, 0x78ffd6]),
    ramp("ぶどう", "カラフル", &[0xe0c3fc, 0x8e6bd8, 0x3a1c71]),
    ramp("白黒", "カラフル", &[0x000000, 0x808080, 0xffffff]),
    veil("下を暗く", &[0x000000, 0x000000], [0, 75], false),
    veil("上を暗く", &[0x000000, 0x000000], [75, 0], false),
    veil("周りを暗く", &[0x000000, 0x000000, 0x000000], [0, 80], true),
    veil("中心の光", &[0xffffff, 0xfff6d0], [90, 0], true),
    veil("夕日の光", &[0xffc36a, 0xff7a4a], [85, 0], true),
    veil("霧", &[0xffffff, 0xffffff], [0, 85], false),
];

impl Ramp {
    pub fn fill(&self) -> Fill {
        let n = self.colors.len();
        let at = |i: usize| i as f32 / (n - 1) as f32;
        let k = |i: usize| (self.ends[0] as f32 + (self.ends[1] as f32 - self.ends[0] as f32) * at(i)) / 100.0;
        // 周りを暗くする物は、真ん中を広く残す
        let k = |i: usize| if self.round && self.ends[0] == 0 && i + 1 < n { 0.0 } else { k(i) };
        let c = |i: usize| {
            let [r, g, b, _] = Color::hex(self.colors[i]).0;
            Color([r, g, b, (k(i) * 255.0).round() as u8])
        };
        let mid: Vec<_> = (1..n - 1).map(|i| (at(i), c(i))).collect();
        Fill::Gradient { a: c(0), b: c(n - 1), angle: 0.0, mid: Stops::new(&mid), round: self.round }
    }
}

/// 図形の見本。
pub struct Figure {
    pub name: &'static str,
    pub group: &'static str,
    path: fn() -> BezPath,
}
impl Figure {
    /// 幅と高さの大きい方が100の図形。
    pub fn shape(&self) -> Shape {
        Shape::from_path(&(self.path)())
    }
}

fn svg(d: &str) -> BezPath {
    BezPath::from_svg(d).expect("書いてある形は正しい")
}
fn poly(points: impl IntoIterator<Item = (f64, f64)>) -> BezPath {
    let mut p = BezPath::new();
    points.into_iter().enumerate().for_each(|(i, q)| if i == 0 { p.move_to(q) } else { p.line_to(q) });
    p.close_path();
    p
}
fn around(n: usize, turn: f64, r: impl Fn(usize) -> f64) -> BezPath {
    poly((0..n).map(|i| {
        let a = (i as f64 / n as f64 * 360.0 + turn - 90.0).to_radians();
        (50.0 + a.cos() * r(i), 50.0 + a.sin() * r(i))
    }))
}
/// `a`から`b`をくり抜く。
fn minus(a: BezPath, b: BezPath) -> BezPath {
    let mut a = a;
    // 回る向きを逆にすると、穴になる
    let b = if a.area().signum() == b.area().signum() { b.reverse_subpaths() } else { b };
    a.extend(b.elements().iter().copied());
    a
}
fn circle(x: f64, y: f64, r: f64) -> BezPath {
    Circle::new((x, y), r).to_path(0.01)
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> BezPath {
    if r > 0.0 { Rect::new(x0, y0, x1, y1).to_rounded_rect(r).to_path(0.01) } else { Rect::new(x0, y0, x1, y1).to_path(0.01) }
}
/// 四角い枠の角を、内側へ丸くえぐった形。
fn notched(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> BezPath {
    let k = r * 0.5523;
    let mut p = BezPath::new();
    p.move_to((x0 + r, y0));
    p.line_to((x1 - r, y0));
    p.curve_to((x1 - r, y0 + k), (x1 - k, y0 + r), (x1, y0 + r));
    p.line_to((x1, y1 - r));
    p.curve_to((x1 - k, y1 - r), (x1 - r, y1 - k), (x1 - r, y1));
    p.line_to((x0 + r, y1));
    p.curve_to((x0 + r, y1 - k), (x0 + k, y1 - r), (x0, y1 - r));
    p.line_to((x0, y0 + r));
    p.curve_to((x0 + k, y0 + r), (x0 + r, y0 + k), (x0 + r, y0));
    p.close_path();
    p
}
fn stroke(p: &BezPath, w: f64) -> BezPath {
    kurbo::stroke(p.iter(), &kurbo::Stroke::new(w).with_join(kurbo::Join::Round).with_caps(kurbo::Cap::Round), &Default::default(), 0.01)
}
fn wavy(n: usize) -> BezPath {
    let mut p = BezPath::new();
    let w = 88.0 / n as f64;
    p.move_to((6.0, 50.0));
    for i in 0..n {
        let x = 6.0 + i as f64 * w;
        p.curve_to((x + w * 0.18, 30.0), (x + w * 0.32, 30.0), (x + w * 0.5, 50.0));
        p.curve_to((x + w * 0.68, 70.0), (x + w * 0.82, 70.0), (x + w, 50.0));
    }
    p
}
/// 決まった並びの、ばらついた数（0〜1）。
fn uneven(i: usize) -> f64 {
    ((i as f64 * 12.9898).sin() * 43758.5453).rem_euclid(1.0)
}

pub const FIGURES: &[Figure] = &[
    Figure { name: "右矢印", group: "矢印", path: || svg("M10 40H70V20L95 50L70 80V60H10Z") },
    Figure { name: "細い矢印", group: "矢印", path: || svg("M5 47H78L64 33L69 28L91 50L69 72L64 67L78 53H5Z") },
    Figure { name: "山形", group: "矢印", path: || svg("M20 10L45 10L80 50L45 90L20 90L55 50Z") },
    Figure { name: "両向き矢印", group: "矢印", path: || svg("M5 50L28 28V42H72V28L95 50L72 72V58H28V72Z") },
    Figure { name: "まわる矢印", group: "矢印", path: || svg("M50 12A38 38 0 1 0 88 50H76A26 26 0 1 1 50 24V36L72 18L50 0Z") },
    Figure { name: "ふきだし", group: "ふきだし", path: || svg("M20 10H88A8 8 0 0 1 96 18V58A8 8 0 0 1 88 66H48L26 90V66H20A8 8 0 0 1 12 58V18A8 8 0 0 1 20 10Z") },
    Figure {
        name: "丸いふきだし",
        group: "ふきだし",
        path: || svg("M50 8C76 8 96 22 96 41C96 60 76 74 50 74C45 74 41 73.500 37 72.600L18 90L23 67.500C11 62 4 52 4 41C4 22 24 8 50 8Z"),
    },
    Figure { name: "叫び", group: "ふきだし", path: || around(32, 0.0, |i| if i % 2 == 0 { 42.0 + uneven(i) * 8.0 } else { 30.0 + uneven(i) * 4.0 }) },
    Figure {
        name: "考えごと",
        group: "ふきだし",
        path: || {
            let mut p = svg("M26 66C12 66 4 57 5 46C6 37 13 32 20 32C20 18 32 9 45 11C52 3 70 4 75 15C88 14 97 24 95 36C99 46 93 59 80 61C76 70 63 74 54 68C46 75 32 74 26 66Z");
            p.extend(circle(24.0, 82.0, 6.0).elements().iter().copied());
            p.extend(circle(11.0, 93.0, 3.5).elements().iter().copied());
            p
        },
    },
    Figure { name: "ハート", group: "記号", path: || svg("M50 88C20 62 5 44 5 28C5 12 18 4 31 4C41 4 48 10 50 16C52 10 59 4 69 4C82 4 95 12 95 28C95 44 80 62 50 88Z") },
    Figure { name: "丸", group: "記号", path: || circle(50.0, 50.0, 50.0) },
    Figure { name: "きらめき", group: "記号", path: || svg("M50 0C53 32 68 47 100 50C68 53 53 68 50 100C47 68 32 53 0 50C32 47 47 32 50 0Z") },
    Figure { name: "チェック", group: "記号", path: || svg("M12 55L38 80L88 18L76 8L38 56L24 42Z") },
    Figure { name: "バツ", group: "記号", path: || svg("M22 10L50 38L78 10L90 22L62 50L90 78L78 90L50 62L22 90L10 78L38 50L10 22Z") },
    Figure { name: "プラス", group: "記号", path: || svg("M40 10H60V40H90V60H60V90H40V60H10V40H40Z") },
    Figure { name: "三日月", group: "記号", path: || svg("M62 6A46 46 0 1 0 94 70A38 38 0 1 1 62 6Z") },
    Figure { name: "稲妻", group: "記号", path: || svg("M58 0L18 56H46L36 100L82 38H53Z") },
    Figure { name: "しずく", group: "記号", path: || svg("M50 2C62 24 82 44 82 65A32 32 0 0 1 18 65C18 44 38 24 50 2Z") },
    Figure {
        name: "歯車",
        group: "記号",
        path: || {
            let gear = poly((0..8).flat_map(|i| {
                [(-15.0, 36.0), (-9.0, 48.0), (9.0, 48.0), (15.0, 36.0)].into_iter().map(move |(d, r)| {
                    let a = (i as f64 * 45.0 + d - 90.0f64).to_radians();
                    (50.0 + a.cos() * r, 50.0 + a.sin() * r)
                })
            }));
            minus(gear, circle(50.0, 50.0, 16.0))
        },
    },
    Figure { name: "音符", group: "記号", path: || svg("M36 12L86 2V68A15 12 0 1 1 78 57V24L44 31V80A15 12 0 1 1 36 69Z") },
    Figure { name: "丸枠", group: "枠", path: || minus(circle(50.0, 50.0, 48.0), circle(50.0, 50.0, 41.0)) },
    Figure { name: "四角枠", group: "枠", path: || minus(rect(0.0, 15.0, 100.0, 85.0, 0.0), rect(5.0, 20.0, 95.0, 80.0, 0.0)) },
    Figure { name: "角丸枠", group: "枠", path: || minus(rect(0.0, 15.0, 100.0, 85.0, 14.0), rect(5.0, 20.0, 95.0, 80.0, 9.0)) },
    Figure { name: "飾り枠", group: "枠", path: || minus(notched(0.0, 15.0, 100.0, 85.0, 14.0), notched(4.0, 19.0, 96.0, 81.0, 13.0)) },
    Figure { name: "えぐれた札", group: "枠", path: || notched(0.0, 25.0, 100.0, 75.0, 14.0) },
    Figure { name: "ひし形", group: "枠", path: || svg("M50 0L100 50L50 100L0 50Z") },
    Figure { name: "六角形", group: "枠", path: || around(6, 30.0, |_| 50.0) },
    Figure { name: "八角形", group: "枠", path: || around(8, 22.5, |_| 50.0) },
    Figure { name: "平行四辺形", group: "枠", path: || svg("M22 25H100L78 75H0Z") },
    Figure { name: "盾", group: "枠", path: || svg("M50 2C64 12 78 16 92 16V50C92 74 74 90 50 98C26 90 8 74 8 50V16C22 16 36 12 50 2Z") },
    Figure { name: "リボン", group: "帯", path: || svg("M0 32H100L88 50L100 68H0L12 50Z") },
    Figure { name: "折れたリボン", group: "帯", path: || svg("M14 30H86V38H100L91 52L100 66H78V60H22V66H0L9 52L0 38H14Z") },
    Figure { name: "名札", group: "帯", path: || svg("M0 30H78L100 50L78 70H0Z") },
    Figure { name: "しおり", group: "帯", path: || svg("M28 0H72V100L50 78L28 100Z") },
    Figure { name: "ギザギザの丸", group: "帯", path: || around(40, 0.0, |i| if i % 2 == 0 { 50.0 } else { 44.0 }) },
    Figure { name: "爆発", group: "効果", path: || around(24, 0.0, |i| if i % 2 == 0 { 50.0 - if i % 4 == 0 { 0.0 } else { 10.0 } } else { 26.0 }) },
    Figure {
        name: "集中線",
        group: "効果",
        path: || {
            // 外の四角い枠から、真ん中へ向かう細い三角を並べる
            let mut p = BezPath::new();
            const N: usize = 64;
            for i in 0..N {
                let a = (i as f64 + uneven(i) * 0.7) / N as f64 * 360.0;
                let edge = |a: f64| {
                    let (s, c) = a.to_radians().sin_cos();
                    let k = 50.0 / s.abs().max(c.abs());
                    (50.0 + c * k, 50.0 + s * k)
                };
                let (s, c) = a.to_radians().sin_cos();
                let (r, w) = (24.0 + uneven(i + 100) * 14.0, 0.9 + uneven(i + 200) * 1.3);
                p.extend(poly([edge(a - w), edge(a + w), (50.0 + c * r, 50.0 + s * r)]).elements().iter().copied());
            }
            p
        },
    },
    Figure {
        name: "流れる線",
        group: "効果",
        path: || {
            let mut p = BezPath::new();
            for i in 0..18 {
                let (y, w) = (i as f64 / 17.0 * 60.0 + 20.0, 0.4 + uneven(i) * 1.2);
                let (x0, x1) = (uneven(i + 50) * 30.0 * (i % 5).min(1) as f64, 100.0 - uneven(i + 90) * 40.0 * ((i + 2) % 5).min(1) as f64);
                p.extend(poly([(x0, y), (x0 + (x1 - x0) * 0.4, y - w), (x1, y), (x0 + (x1 - x0) * 0.4, y + w)]).elements().iter().copied());
            }
            p
        },
    },
    Figure { name: "細い光", group: "効果", path: || svg("M0 50C30 49.6 44 49.2 50 48.9C56 49.2 70 49.6 100 50C70 50.4 56 50.8 50 51.1C44 50.8 30 50.4 0 50Z") },
    Figure { name: "葉", group: "自然", path: || svg("M90 10C46 8 10 40 12 84L4 92L8 96L16 88C60 90 92 54 90 10Z") },
    Figure {
        name: "花",
        group: "自然",
        path: || {
            let petal = svg("M50 50C30 34 32 6 50 2C68 6 70 34 50 50Z");
            let mut p = BezPath::new();
            for i in 0..5 {
                let turn = Affine::rotate_about((i as f64 * 72.0).to_radians(), Point::new(50.0, 50.0));
                p.extend((turn * petal.clone()).elements().iter().copied());
            }
            p
        },
    },
    Figure {
        name: "桜",
        group: "自然",
        path: || {
            let petal = svg("M50 50C30 36 30 14 43 3L50 11L57 3C70 14 70 36 50 50Z");
            let mut p = BezPath::new();
            for i in 0..5 {
                let turn = Affine::rotate_about((i as f64 * 72.0).to_radians(), Point::new(50.0, 50.0));
                p.extend((turn * petal.clone()).elements().iter().copied());
            }
            p
        },
    },
    Figure { name: "雲", group: "自然", path: || svg("M24 76C10 76 2 67 3 57C4 47 12 42 20 43C20 28 33 19 46 23C53 12 74 13 79 29C91 28 99 39 97 51C97 66 88 76 76 76Z") },
    Figure { name: "炎", group: "自然", path: || svg("M52 0C56 20 82 34 82 64A32 34 0 0 1 18 64C18 50 26 40 32 30C34 40 38 44 42 44C50 34 44 16 52 0Z") },
    Figure {
        name: "細いきらめき", group: "飾り", path: || svg("M50 0C51.500 40 60 48.500 100 50C60 51.500 51.500 60 50 100C48.500 60 40 51.500 0 50C40 48.500 48.500 40 50 0Z")
    },
    Figure {
        name: "八つのきらめき",
        group: "飾り",
        path: || {
            let long = svg("M50 0C51.800 38 62 48.200 100 50C62 51.800 51.800 62 50 100C48.200 62 38 51.800 0 50C38 48.200 48.200 38 50 0Z");
            let mut p = long.clone();
            p.extend(
                (Affine::rotate_about(std::f64::consts::FRAC_PI_4, Point::new(50.0, 50.0)) * Affine::translate((15.0, 15.0)) * Affine::scale(0.7) * long)
                    .elements()
                    .iter()
                    .copied(),
            );
            p
        },
    },
    Figure {
        name: "丸い星",
        group: "飾り",
        path: || {
            svg(
                "M50 6C53 6 55 8 56.500 11L66 30.500C67 32.500 68.500 33.500 70.500 33.800L91.500 37C98 38 100 44.500 95.500 49L80.500 64C79 65.500 78.500 67 78.800 69L82.300 90C83.300 96.500 78 100 72.300 97L53.500 87.300C51 86 49 86 46.500 87.300L27.700 97C22 100 16.700 96.500 17.700 90L21.200 69C21.500 67 21 65.500 19.500 64L4.500 49C0 44.500 2 38 8.500 37L29.500 33.800C31.500 33.500 33 32.500 34 30.500L43.500 11C45 8 47 6 50 6Z",
            )
        },
    },
    Figure { name: "丸い三角", group: "飾り", path: || svg("M43 16C46 10.500 54 10.500 57 16L92 78C95 84 91 90 84.500 90H15.500C9 90 5 84 8 78Z") },
    Figure { name: "とがった破片", group: "飾り", path: || svg("M8 62L92 6L58 94Z") },
    Figure { name: "細い破片", group: "飾り", path: || svg("M4 58L97 32L40 72Z") },
    Figure { name: "割れた破片", group: "飾り", path: || svg("M12 30L60 4L94 42L66 60L78 92L26 78Z") },
    Figure { name: "半円", group: "飾り", path: || svg("M2 72A48 48 0 0 1 98 72Z") },
    Figure { name: "四分の輪", group: "飾り", path: || svg("M6 94A88 88 0 0 1 94 6V34A60 60 0 0 0 34 94Z") },
    Figure {
        name: "三重の輪",
        group: "飾り",
        path: || {
            [(48.0, 44.0), (34.0, 28.0), (16.0, 0.0)].into_iter().fold(BezPath::new(), |mut p, (a, b)| {
                let ring = if b > 0.0 { minus(circle(50.0, 50.0, a), circle(50.0, 50.0, b)) } else { circle(50.0, 50.0, a) };
                p.extend(ring.elements().iter().copied());
                p
            })
        },
    },
    Figure {
        name: "泡",
        group: "飾り",
        path: || {
            let mut p = minus(circle(50.0, 50.0, 48.0), circle(50.0, 50.0, 44.5));
            p.extend(svg("M19 42C21 29 30 20 42 17.500C44 17 45.500 20 43.500 21C34 25 27 32 24 43C23 46 18.500 45 19 42Z").elements().iter().copied());
            p.extend(circle(19.5, 54.0, 2.8).elements().iter().copied());
            p
        },
    },
    Figure {
        name: "丸い六角",
        group: "飾り",
        path: || {
            svg(
                "M43 4.500C47.500 2 52.500 2 57 4.500L86 21C90.500 23.500 93 28 93 33V67C93 72 90.500 76.500 86 79L57 95.500C52.500 98 47.500 98 43 95.500L14 79C9.500 76.500 7 72 7 67V33C7 28 9.500 23.500 14 21Z",
            )
        },
    },
    Figure {
        name: "蜂の巣",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            for (x, y) in [(50.0, 50.0), (50.0, 17.0), (78.6, 33.5), (78.6, 66.5), (21.4, 66.5)] {
                let hex = |r: f64| poly((0..6).map(move |i| ((i as f64 * 60.0).to_radians().cos() * r + x, (i as f64 * 60.0).to_radians().sin() * r + y)));
                p.extend(if y < 20.0 || x < 30.0 { minus(hex(17.0), hex(13.6)) } else { hex(17.0) }.elements().iter().copied());
            }
            p
        },
    },
    Figure { name: "波線", group: "飾り", path: || stroke(&wavy(4), 9.0) },
    Figure {
        name: "ギザギザ線",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            (0..9).for_each(|i| {
                let q = (i as f64 * 11.0 + 6.0, if i % 2 == 0 { 62.0 } else { 40.0 });
                if i == 0 { p.move_to(q) } else { p.line_to(q) }
            });
            stroke(&p, 8.0)
        },
    },
    Figure {
        name: "うずまき",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            (0..=150).for_each(|i| {
                let (a, r) = (i as f64 * 7.2f64.to_radians(), 2.0 + i as f64 * 0.28);
                let q = (50.0 + a.cos() * r, 50.0 + a.sin() * r);
                if i == 0 { p.move_to(q) } else { p.line_to(q) }
            });
            stroke(&p, 6.0)
        },
    },
    Figure {
        name: "斜めの三本線",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            for (x, w, a, b) in [(18.0, 5.0, 92.0, 24.0), (38.0, 9.0, 96.0, 4.0), (60.0, 5.0, 78.0, 10.0)] {
                let at = |y: f64| x + (100.0 - y) * 0.36;
                p.extend(poly([(at(a), a), (at(a) + w, a), (at(b) + w, b), (at(b), b)]).elements().iter().copied());
            }
            p
        },
    },
    Figure {
        name: "はじける線",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            for i in 0..12 {
                let (long, a) = (if i % 2 == 0 { (26.0, 49.0) } else { (30.0, 42.0) }, i as f64 * 30.0);
                let bar = svg("M-1.400 0L-3 1C-3 1.600 3 1.600 3 1L1.400 0Z");
                let m =
                    Affine::translate((50.0, 50.0)) * Affine::rotate(a.to_radians()) * Affine::translate((0.0, long.0)) * Affine::scale_non_uniform(1.0, (long.1 - long.0) / 1.45);
                p.extend((m * bar).elements().iter().copied());
            }
            p
        },
    },
    Figure {
        name: "点の三角",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            for j in 0..6 {
                for i in 0..=j {
                    p.extend(circle(50.0 + (i as f64 - j as f64 / 2.0) * 17.0, 8.0 + j as f64 * 15.0, 2.6 + j as f64 * 0.75).elements().iter().copied());
                }
            }
            p
        },
    },
    Figure {
        name: "点のます目",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            (0..25).for_each(|i| p.extend(circle(10.0 + (i % 5) as f64 * 20.0, 10.0 + (i / 5) as f64 * 20.0, 4.2).elements().iter().copied()));
            p
        },
    },
    Figure {
        name: "照準",
        group: "飾り",
        path: || {
            let mut p = minus(circle(50.0, 50.0, 36.0), circle(50.0, 50.0, 33.0));
            p.extend(minus(circle(50.0, 50.0, 13.0), circle(50.0, 50.0, 11.0)).elements().iter().copied());
            for i in 0..4 {
                let m = Affine::rotate_about(std::f64::consts::FRAC_PI_2 * i as f64, Point::new(50.0, 50.0));
                p.extend((m * rect(48.5, 0.0, 51.5, 27.0, 0.0)).elements().iter().copied());
            }
            p
        },
    },
    Figure {
        name: "目盛りの輪",
        group: "飾り",
        path: || {
            let mut p = minus(circle(50.0, 50.0, 38.0), circle(50.0, 50.0, 36.6));
            for i in 0..60 {
                let m = Affine::rotate_about((i as f64 * 6.0).to_radians(), Point::new(50.0, 50.0));
                let (w, top) = if i % 5 == 0 { (0.9, 1.0) } else { (0.45, 5.0) };
                p.extend((m * rect(50.0 - w, top, 50.0 + w, 11.0, 0.0)).elements().iter().copied());
            }
            p
        },
    },
    Figure { name: "角の金具", group: "飾り", path: || svg("M4 4H96L84 14H30L14 30V84L4 96ZM22 22H52L46 28H28V46L22 52ZM62 20H74V24H62ZM20 62H24V74H20Z") },
    Figure {
        name: "回路",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            for (d, x, y) in [("M6 30H40L58 48H84", 88.0, 48.0), ("M6 46H30L52 68H70", 74.0, 68.0), ("M30 14H56L72 30H90", 94.0, 30.0), ("M14 62H24L44 82H56", 60.0, 82.0)] {
                p.extend(stroke(&svg(d), 3.0).elements().iter().copied());
                p.extend(minus(circle(x, y, 5.0), circle(x, y, 2.4)).elements().iter().copied());
            }
            p
        },
    },
    Figure { name: "王冠", group: "飾り", path: || svg("M8 28L30 48L50 14L70 48L92 28L82 76H18ZM18 81H82V90H18Z") },
    Figure {
        name: "羽",
        group: "飾り",
        path: || svg("M90 8C60 8 34 24 22 50C16 62 14 76 10 92L15 93C17 84 20 76 24 70C32 70 40 68 46 64L40 62C52 62 62 56 68 48L60 47C74 44 86 30 90 8Z"),
    },
    Figure {
        name: "雪の結晶",
        group: "飾り",
        path: || {
            let mut p = BezPath::new();
            for i in 0..6 {
                let m = Affine::rotate_about((i as f64 * 60.0).to_radians(), Point::new(50.0, 50.0));
                for d in ["M50 50V3", "M50 30L39 19M50 30L61 19", "M50 16L42.500 8.500M50 16L57.500 8.500"] {
                    p.extend((m * stroke(&svg(d), 4.4)).elements().iter().copied());
                }
            }
            p
        },
    },
    Figure {
        name: "梅",
        group: "飾り",
        path: || {
            let mut p = circle(50.0, 50.0, 4.6);
            for i in 0..5 {
                let a = (i as f64 * 72.0 - 90.0).to_radians();
                let at = |a: f64, r: f64| (50.0 + a.cos() * r, 50.0 + a.sin() * r);
                let petal = circle(at(a, 30.0).0, at(a, 30.0).1, 17.0);
                // 花びらの根元に、しべの形を抜く
                let stem = poly([at(a - 0.10, 9.0), at(a - 0.05, 21.0), at(a + 0.05, 21.0), at(a + 0.10, 9.0)]);
                let tip = circle(at(a, 23.0).0, at(a, 23.0).1, 2.4);
                p.extend(crate::Join::Cut.of(&[petal, stem, tip]).unwrap_or_default().elements().iter().copied());
            }
            p
        },
    },
    Figure { name: "花びら", group: "飾り", path: || svg("M50 96C22 78 12 46 32 12C34 8 38 8 40 11L50 24L60 11C62 8 66 8 68 12C88 46 78 78 50 96Z") },
    Figure {
        name: "もみじ",
        group: "飾り",
        path: || {
            svg(
                "M48 97L48.500 72C40 78 32 81 24 81L29 73C18 72 9 67 3 58L15 56C8 48 4 39 4 29L16 36L20 42C22 35 21 28 17 20L27 26L36 41C40 28 44 14 50 3C56 14 60 28 64 41L73 26L83 20C79 28 78 35 80 42L84 36L96 29C96 39 92 48 85 56L97 58C91 67 82 72 71 73L76 81C68 81 60 78 51.500 72L52 97Z",
            )
        },
    },
    Figure {
        name: "いちょう",
        group: "飾り",
        path: || svg("M48 98C49 84 49 76 47 66C34 64 16 54 4 34C14 20 30 11 46 10L50 30L54 10C70 11 86 20 96 34C84 54 66 64 53 66C52 76 52 84 53 98Z"),
    },
    Figure {
        name: "扇",
        group: "飾り",
        path: || {
            let at = |a: f64, r: f64| (50.0 + a.to_radians().sin() * r, 88.0 - a.to_radians().cos() * r);
            let mut p = BezPath::new();
            for i in 0..9 {
                let (a, b) = (-62.0 + i as f64 * 13.8, -62.0 + i as f64 * 13.8 + 12.4);
                let m = (a + b) / 2.0;
                p.extend(poly([at(a, 34.0), at(a, 82.0), at(m, 85.0), at(b, 82.0), at(b, 34.0)]).elements().iter().copied());
                p.extend(poly([at(m - 1.3, 4.0), at(m - 2.2, 32.0), at(m + 2.2, 32.0), at(m + 1.3, 4.0)]).elements().iter().copied());
            }
            Affine::scale(0.67) * p
        },
    },
    Figure {
        name: "波紋",
        group: "飾り",
        path: || {
            [(48.0, 2.2), (35.0, 3.0), (21.0, 3.8), (8.0, 5.0)].into_iter().fold(BezPath::new(), |mut p, (r, w)| {
                let squash = Affine::translate((50.0, 50.0)) * Affine::scale_non_uniform(1.0, 0.42) * Affine::translate((-50.0, -50.0));
                p.extend((squash * minus(circle(50.0, 50.0, r), circle(50.0, 50.0, r - w))).elements().iter().copied());
                p
            })
        },
    },
    Figure {
        name: "雲の帯",
        group: "飾り",
        path: || {
            svg("M20 34H72A8 8 0 0 1 72 50H92A7 7 0 0 1 92 64H58A6 6 0 0 0 58 76H76A5 5 0 0 1 76 86H30A8 8 0 0 1 30 70H10A8 8 0 0 1 10 54H34A4 4 0 0 0 34 48H20A7 7 0 0 1 20 34Z")
        },
    },
];

/// 飾りのページに並べる形。大きさの差を付けて使うので、小さくしても分かる物だけを選ぶ。
#[rustfmt::skip]
pub const DECOS: &[(&str, &[&str])] = &[
    ("きらきら", &["きらめき", "細いきらめき", "八つのきらめき", "丸い星", "はじける線", "雪の結晶", "三日月", "稲妻"]),
    ("破片と図形", &["とがった破片", "細い破片", "割れた破片", "丸い三角", "丸い六角", "蜂の巣", "半円", "四分の輪"]),
    ("丸と水", &["泡", "三重の輪", "しずく", "波紋", "うずまき", "点のます目", "点の三角", "雲"]),
    ("線", &["波線", "ギザギザ線", "斜めの三本線", "流れる線", "集中線", "照準", "目盛りの輪", "回路"]),
    ("花と和", &["花", "桜", "花びら", "梅", "もみじ", "いちょう", "扇", "雲の帯"]),
    ("かわいい物", &["ハート", "王冠", "羽", "音符", "葉", "プラス", "バツ", "角の金具"]),
];

/// 細い線や点でできた形。線だけにしたり、柄で塗ったりすると、つぶれて見えなくなる。
pub fn is_thin(name: &str) -> bool {
    const THIN: [&str; 16] = [
        "はじける線",
        "雪の結晶",
        "泡",
        "三重の輪",
        "波紋",
        "うずまき",
        "点のます目",
        "点の三角",
        "波線",
        "ギザギザ線",
        "斜めの三本線",
        "流れる線",
        "集中線",
        "照準",
        "目盛りの輪",
        "回路",
    ];
    THIN.contains(&name)
}

/// 名前で図形を探す。
pub fn figure_named(name: &str) -> Option<&'static Figure> {
    FIGURES.iter().find(|f| f.name == name)
}

/// トーンカーブの見本。
pub struct Tone {
    pub name: &'static str,
    /// 全体・赤・緑・青
    curves: [&'static [[f64; 2]]; 4],
}
impl Tone {
    pub fn curves(&self) -> Curves {
        let [all, red, green, blue] = self.curves.map(<[_]>::to_vec);
        Curves { all, red, green, blue }
    }
}
const fn tone(name: &'static str, all: &'static [[f64; 2]]) -> Tone {
    Tone { name, curves: [all, &[], &[], &[]] }
}
pub const TONES: &[Tone] = &[
    tone("元のまま", &[]),
    tone("明るく", &[[0.0, 0.0], [0.45, 0.58], [1.0, 1.0]]),
    tone("暗く", &[[0.0, 0.0], [0.55, 0.42], [1.0, 1.0]]),
    tone("くっきり（弱）", &[[0.0, 0.0], [0.25, 0.21], [0.75, 0.79], [1.0, 1.0]]),
    tone("くっきり（中）", &[[0.0, 0.0], [0.25, 0.17], [0.75, 0.83], [1.0, 1.0]]),
    tone("くっきり（強）", &[[0.0, 0.0], [0.25, 0.11], [0.75, 0.89], [1.0, 1.0]]),
    tone("やわらかく", &[[0.0, 0.12], [0.25, 0.31], [0.75, 0.76], [1.0, 0.94]]),
    tone("色あせ", &[[0.0, 0.18], [0.5, 0.54], [1.0, 0.9]]),
    tone("明暗を逆に", &[[0.0, 1.0], [1.0, 0.0]]),
    Tone { name: "夕方", curves: [&[], &[[0.0, 0.03], [0.5, 0.62], [1.0, 1.0]], &[[0.0, 0.0], [0.5, 0.49], [1.0, 0.94]], &[[0.0, 0.08], [0.5, 0.4], [1.0, 0.8]]] },
    Tone {
        name: "夜",
        curves: [&[[0.0, 0.0], [0.5, 0.38], [1.0, 0.82]], &[[0.0, 0.0], [0.5, 0.4], [1.0, 0.86]], &[[0.0, 0.0], [0.5, 0.47], [1.0, 0.95]], &[[0.0, 0.08], [0.5, 0.6], [1.0, 1.0]]],
    },
    Tone {
        name: "フィルム風",
        curves: [&[], &[[0.0, 0.0], [0.25, 0.18], [0.75, 0.86], [1.0, 1.0]], &[[0.0, 0.0], [0.25, 0.22], [0.75, 0.8], [1.0, 1.0]], &[[0.0, 0.16], [0.5, 0.5], [1.0, 0.84]]],
    },
];
