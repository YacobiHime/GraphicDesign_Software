//! 雰囲気のセット。大きくて淡い物、柄、小さくてはっきりした物を、密度に差を付けて1組にする。
//!
//! 人物の後ろに置く組と、手前に置く組に分かれる。色は番号で持ち、絵から拾った色に差し替えられる。

use kurbo::{Point, Vec2};
use serde::{Deserialize, Serialize};

use crate::{
    BlendMode, Color, Fill, Flow, Layer, Made, MadeKind, Scatter, Shape, ShapeKind, Space, Stops, Tile, Way,
    craft::{clear, mixed, piece},
};

/// 色の役割。組の色の、何番目を使うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Main,
    Accent,
    Sub,
    /// 淡い色
    Pale,
    White,
    /// 濃い色
    Deep,
}
impl Role {
    pub const ALL: [Role; 6] = [Role::Main, Role::Accent, Role::Sub, Role::Pale, Role::White, Role::Deep];
    pub fn name(self) -> &'static str {
        ["主な色", "差し色", "そえる色", "淡い色", "光の色", "濃い色"][self as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Part {
    /// 散らす。大きさは、短い辺を1とした割合
    Scatter(Scatter),
    /// 画面全体にかける、色のうつろい。`ends`は両端の濃さ
    Veil { angle: f64, ends: [f64; 2], round: bool },
    /// 画面全体に敷く柄。大きさは、短い辺に対する割合
    Tone { tile: Tile, size: f64, angle: f64 },
    /// しぶき・帯・網点を1つ。`at`は画面に対する[左, 上, 幅, 高さ]
    Made { made: Made, at: [f64; 4], turn: f64 },
    /// 図形を1つ。`at`は[真ん中のx, y]、大きさは短い辺に対する割合
    Figure { name: String, way: Way, at: [f64; 2], size: f64, turn: f64 },
}

/// 組の中の1つ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bit {
    pub part: Part,
    pub colors: Vec<Role>,
    pub opacity: f64,
    #[serde(default)]
    pub blend: BlendMode,
}

/// 画面に置いた、雰囲気のセットの片方。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mood {
    pub name: String,
    /// 人物の手前に置く方
    pub front: bool,
    pub bits: Vec<Bit>,
    /// 数の倍率
    pub amount: f64,
    /// 大きさの倍率
    pub size: f64,
    /// 並べ方。Noneなら、セットで決めた並べ方
    #[serde(default)]
    pub flow: Option<Flow>,
    #[serde(default)]
    pub space: Space,
}

impl Mood {
    pub(crate) fn layers(&self, w: f64, h: f64, seed: u32, colors: &[Color]) -> Vec<Layer> {
        let m = w.min(h);
        if !(m > 0.0 && w.is_finite() && h.is_finite()) {
            return vec![];
        }
        let color = |r: Role| colors.get(r as usize).or(colors.first()).copied().unwrap_or(Color::WHITE);
        let (amount, scale) = (self.amount.clamp(0.0, 4.0), self.size.clamp(0.1, 4.0));
        // 横長や縦長の画面では、広い分だけ数を増やす
        let wide = (w.max(h) / m).clamp(1.0, 3.0).sqrt();
        let mut out = vec![];
        for (i, b) in self.bits.iter().enumerate() {
            let c: Vec<Color> = b.colors.iter().map(|&r| color(r)).collect();
            let Some(&first) = c.first() else { continue };
            let second = c.get(1).copied();
            let mut list = match &b.part {
                Part::Scatter(s) => {
                    let n = (s.count as f64 * amount * wide).round();
                    if n < 1.0 {
                        continue;
                    }
                    let s = Scatter { count: n as u32, size: s.size * m * scale, flow: self.flow.unwrap_or(s.flow), ..s.clone() };
                    s.layers(w, h, seed.wrapping_add(i as u32 * 101), &c, &self.space)
                }
                Part::Veil { angle, ends, round } => {
                    let fill = Fill::Gradient { a: clear(first, ends[0]), b: clear(second.unwrap_or(first), ends[1]), angle: *angle, mid: Stops::NONE, round: *round };
                    vec![piece("色のうつろい", Shape { w, h, fill, ..Default::default() }, 0.0, 0.0)]
                }
                Part::Tone { tile, size, angle } => {
                    let fill = Fill::Pattern { tile: *tile, a: first, b: clear(first, 0.0), size: (size * m * scale).max(2.0), angle: *angle };
                    vec![piece("柄", Shape { w, h, fill, ..Default::default() }, 0.0, 0.0)]
                }
                Part::Made { made, at, turn } => {
                    let mut r = [at[0] * w, at[1] * h, at[2] * w, at[3] * h];
                    if made.kind == MadeKind::Splash {
                        // しぶきは、画面の形に合わせて伸ばさない
                        let side = (at[2] + at[3]) / 2.0 * (w * h).sqrt().min(m * 1.25);
                        r = [r[0] + (r[2] - side) / 2.0, r[1] + (r[3] - side) / 2.0, side, side];
                    }
                    let [x, y, bw, bh] = r;
                    let made = Made { pitch: made.pitch * m * scale, seed: made.seed.wrapping_add(seed), ..*made };
                    let s = Shape { kind: ShapeKind::Made, w: bw, h: bh, fill: Fill::Solid(first), made: Some(made), ..Default::default() };
                    let mut l = piece(made.kind.name(), s, x, y);
                    l.transform(Point::new(x + bw / 2.0, y + bh / 2.0), 1.0, *turn);
                    vec![l]
                }
                Part::Figure { name, way, at, size, turn } => {
                    let Some(f) = crate::stock::figure_named(name) else { continue };
                    let mut s = f.shape();
                    // 集中線は、長い辺に合わせて、画面の外から引く
                    let side = if name == "集中線" { w.max(h) } else { m * scale };
                    s.scale(size * side / s.w.max(s.h).max(1e-9));
                    let c = Vec2::new(s.w, s.h) / 2.0;
                    let mut v = crate::dressed(name, &s, *way, first, second.unwrap_or(first));
                    for l in &mut v {
                        l.transform(c.to_point(), 1.0, *turn);
                        l.translate(Vec2::new(at[0] * w, at[1] * h) - c);
                    }
                    v
                }
            };
            for l in &mut list {
                l.opacity = (l.opacity * b.opacity * 1000.0).round() / 1000.0;
                l.blend = b.blend;
            }
            out.append(&mut list);
        }
        out
    }
}

/// 初めから入れておくセット。
pub struct MoodKit {
    pub name: &'static str,
    pub group: &'static str,
    /// 絵の色を使わない時の色。`Role`の順
    pub colors: [Color; 6],
    pub back: Vec<Bit>,
    pub front: Vec<Bit>,
}
impl MoodKit {
    pub fn half(&self, front: bool) -> Mood {
        let bits = if front { &self.front } else { &self.back }.clone();
        Mood { name: self.name.into(), front, bits, amount: 1.0, size: 1.0, flow: None, space: Space::default() }
    }
}

fn scatter(figures: &[&str], ways: &[Way], count: u32, size: f64, [vary, turn, depth]: [f64; 3], flow: Flow) -> Part {
    Part::Scatter(Scatter { figures: figures.iter().map(|s| s.to_string()).collect(), ways: ways.to_vec(), count, size, vary, turn, depth, flow, lean: 0.0 })
}
fn leaning(part: Part, deg: f64) -> Part {
    match part {
        Part::Scatter(s) => Part::Scatter(Scatter { lean: deg, ..s }),
        p => p,
    }
}
fn bit(part: Part, colors: &[Role], opacity: f64) -> Bit {
    Bit { part, colors: colors.to_vec(), opacity, blend: BlendMode::Normal }
}
fn lit(part: Part, colors: &[Role], opacity: f64) -> Bit {
    Bit { blend: BlendMode::Screen, ..bit(part, colors, opacity) }
}
fn veil(angle: f64, a: f64, b: f64) -> Part {
    Part::Veil { angle, ends: [a, b], round: false }
}
fn tone(tile: Tile, size: f64, angle: f64) -> Part {
    Part::Tone { tile, size, angle }
}
fn made(kind: MadeKind, seed: u32, knobs: [f64; 4], at: [f64; 4], turn: f64) -> Part {
    Part::Made { made: Made { seed, knobs, pitch: 0.03, ..Made::new(kind) }, at, turn }
}
fn fade(way: u8, form: u8, pitch: f64, at: [f64; 4]) -> Part {
    Part::Made { made: Made { way, form, pitch, ..Made::new(MadeKind::Fade) }, at, turn: 0.0 }
}
fn figure(name: &str, way: Way, at: [f64; 2], size: f64, turn: f64) -> Part {
    Part::Figure { name: name.into(), way, at, size, turn }
}

pub fn mood_named(name: &str) -> Option<&'static MoodKit> {
    moods().iter().find(|m| m.name == name)
}

/// 最初から入っている、雰囲気のセット。
pub fn moods() -> &'static [MoodKit] {
    static LIST: std::sync::OnceLock<Vec<MoodKit>> = std::sync::OnceLock::new();
    LIST.get_or_init(build)
}

fn build() -> Vec<MoodKit> {
    use {Flow::*, Role::*, Way::*};
    let kit = |name, group, colors: [u32; 6], back, front| MoodKit { name, group, colors: colors.map(Color::hex), back, front };
    vec![
        kit(
            "淡い水彩",
            "やわらかい",
            [0xa9c8ef, 0xf3b6c8, 0xc8b8ec, 0xe8f0fb, 0xffffff, 0x6f86b8],
            vec![
                bit(veil(0.0, 0.55, 0.15), &[Pale, Main], 1.0),
                bit(scatter(&["丸"], &[Soft], 9, 0.62, [0.7, 0.0, 0.3], Corners), &[Main, Accent, Sub], 0.42),
                bit(made(MadeKind::Splash, 3, [0.35, 0.15, 0.0, 0.8], [0.52, -0.10, 0.62, 0.58], 0.0), &[Main], 0.30),
                bit(made(MadeKind::Splash, 8, [0.4, 0.1, 0.0, 0.9], [-0.18, 0.55, 0.60, 0.56], 0.0), &[Accent], 0.28),
                bit(scatter(&["丸"], &[Solid], 26, 0.035, [1.0, 0.0, 0.5], Corners), &[Main, Accent, White], 0.7),
            ],
            vec![bit(scatter(&["丸"], &[Solid], 16, 0.024, [1.0, 0.0, 0.4], Corners), &[White, Accent, Main], 0.9)],
        ),
        kit(
            "光の玉",
            "やわらかい",
            [0xffc27a, 0xf58fb0, 0x9fd0ff, 0xfff0d2, 0xffffff, 0x8a5f8c],
            vec![bit(veil(20.0, 0.62, 0.95), &[Deep, Accent], 1.0), lit(scatter(&["丸"], &[Soft], 18, 0.34, [0.8, 0.0, 0.5], Around), &[Main, Accent, Sub], 0.42)],
            vec![
                lit(scatter(&["丸"], &[Soft], 10, 0.20, [0.8, 0.0, 0.5], Corners), &[Main, White, Sub], 0.55),
                lit(scatter(&["細いきらめき"], &[Solid], 9, 0.13, [0.9, 0.0, 0.1], Around), &[White, Main], 0.95),
                lit(scatter(&["丸"], &[Solid], 26, 0.014, [0.9, 0.0, 0.5], Near), &[White, Main], 0.95),
            ],
        ),
        kit(
            "しゃぼん玉",
            "やわらかい",
            [0x8fd3f4, 0xf6b3d9, 0xb6a7f2, 0xe6f7ff, 0xffffff, 0x4d78a8],
            vec![
                bit(veil(0.0, 0.5, 0.05), &[Pale, Sub], 1.0),
                bit(scatter(&["丸"], &[Soft], 7, 0.5, [0.6, 0.0, 0.3], Corners), &[Main, Accent], 0.35),
                bit(scatter(&["泡"], &[Solid], 16, 0.30, [1.0, 0.04, 0.4], Around), &[White, Main, Accent], 0.85),
            ],
            vec![bit(scatter(&["泡"], &[Solid], 10, 0.14, [0.95, 0.04, 0.2], Corners), &[White, Main], 0.9)],
        ),
        kit(
            "ハートと水玉",
            "かわいい",
            [0xf58fb0, 0xffd166, 0xc9a7f5, 0xffeaf1, 0xffffff, 0xa84a72],
            vec![
                bit(veil(0.0, 0.85, 0.6), &[Pale, White], 1.0),
                bit(tone(Tile::Dots, 0.07, 0.0), &[Main], 0.16),
                bit(scatter(&["ハート"], &[Solid, Dots, Stripes, Duo], 12, 0.26, [0.85, 0.10, 0.1], Corners), &[Main, White, Sub], 0.95),
                bit(scatter(&["丸", "丸い星", "ハート"], &[Solid], 24, 0.05, [0.9, 0.12, 0.0], Around), &[Accent, Main, White], 0.95),
            ],
            vec![bit(scatter(&["ハート", "丸い星"], &[Solid, Duo], 7, 0.10, [0.8, 0.12, 0.0], Corners), &[Main, White, Accent], 1.0)],
        ),
        kit(
            "ポップな図形",
            "元気",
            [0xff6f61, 0xffd23f, 0x3bb4c1, 0xfff3d6, 0xffffff, 0x2f4858],
            vec![
                bit(veil(0.0, 1.0, 1.0), &[Pale, Pale], 1.0),
                bit(figure("丸", Solid, [0.86, 0.16], 0.62, 0.0), &[Accent], 1.0),
                bit(figure("丸", Dots, [0.08, 0.86], 0.52, 0.0), &[Sub, White], 1.0),
                bit(scatter(&["丸い三角", "四分の輪", "半円"], &[Solid, Stripes, Duo], 11, 0.20, [0.7, 1.0, 0.0], Around), &[Main, White, Sub, Accent], 1.0),
                bit(scatter(&["波線", "ギザギザ線", "点のます目"], &[Solid], 9, 0.17, [0.5, 1.0, 0.0], Around), &[Deep, Main, Sub], 1.0),
            ],
            vec![bit(scatter(&["丸い三角", "バツ", "丸"], &[Solid, Line], 9, 0.055, [0.7, 1.0, 0.0], Corners), &[Main, Deep, Accent], 1.0)],
        ),
        kit(
            "星の花火",
            "元気",
            [0xffc93c, 0xff6b9d, 0x5aa9ff, 0xfff6d8, 0xffffff, 0x35427a],
            vec![
                bit(veil(0.0, 0.8, 0.35), &[Sub, Pale], 0.45),
                bit(figure("集中線", Solid, [0.5, 0.46], 1.35, 0.0), &[Pale], 0.75),
                bit(scatter(&["丸い星"], &[Solid, Duo, Stripes], 12, 0.25, [0.85, 0.16, 0.1], Corners), &[Main, White, Accent, Sub], 1.0),
                bit(scatter(&["丸い星", "丸", "はじける線"], &[Solid], 30, 0.07, [0.9, 0.3, 0.1], Near), &[Main, Accent, Sub, White], 1.0),
            ],
            vec![bit(scatter(&["丸い星", "きらめき"], &[Solid], 10, 0.085, [0.9, 0.16, 0.0], Corners), &[Main, White, Accent], 1.0)],
        ),
        kit(
            "砕ける破片",
            "かっこいい",
            [0x25c2d8, 0xf0509a, 0x3a5fe0, 0xd6f6fb, 0xffffff, 0x161c3f],
            vec![
                bit(veil(35.0, 0.95, 0.35), &[Pale, Main], 1.0),
                bit(leaning(scatter(&["細い光"], &[Solid], 22, 1.5, [0.6, 0.0, 0.5], All), -42.0), &[Main, Pale], 0.55),
                bit(scatter(&["とがった破片", "割れた破片"], &[Solid, Stripes, Line], 20, 0.36, [0.9, 1.0, 0.5], Stream), &[Main, Sub, Accent], 0.9),
                bit(scatter(&["細い破片", "とがった破片"], &[Solid], 46, 0.10, [1.0, 1.0, 0.2], Stream), &[White, Main, Accent], 1.0),
            ],
            vec![
                bit(scatter(&["とがった破片", "細い破片"], &[Solid], 16, 0.12, [1.0, 1.0, 0.3], Corners), &[White, Main, Accent], 1.0),
                bit(scatter(&["割れた破片"], &[Soft], 4, 0.30, [0.4, 1.0, 0.2], Corners), &[Main, Accent], 0.8),
            ],
        ),
        kit(
            "電子の輪",
            "かっこいい",
            [0x22d3ee, 0xf472b6, 0x818cf8, 0xcffafe, 0xffffff, 0x0b1534],
            vec![
                bit(veil(0.0, 0.9, 0.72), &[Deep, Deep], 1.0),
                bit(tone(Tile::Grid, 0.06, 0.0), &[Main], 0.13),
                lit(Part::Veil { angle: 0.0, ends: [0.55, 0.0], round: true }, &[Main], 1.0),
                lit(figure("目盛りの輪", Solid, [0.5, 0.45], 1.12, 12.0), &[Main], 0.75),
                lit(figure("照準", Solid, [0.5, 0.45], 0.84, 0.0), &[Pale], 0.35),
                lit(scatter(&["回路", "点のます目"], &[Solid], 9, 0.30, [0.6, 0.0, 0.5], Corners), &[Main, Sub, Accent], 0.8),
            ],
            vec![
                lit(scatter(&["丸い六角", "バツ", "照準"], &[Line, Solid], 9, 0.06, [0.7, 0.0, 0.3], Corners), &[Main, Accent, White], 0.95),
                lit(leaning(scatter(&["細い光"], &[Solid], 7, 0.9, [0.6, 0.0, 0.2], Around), 0.0), &[White, Main], 0.9),
            ],
        ),
        kit(
            "六角の結晶",
            "かっこいい",
            [0x4fb7f5, 0x9a8cf7, 0x53e0cf, 0xe3f3ff, 0xffffff, 0x1f3d73],
            vec![
                bit(veil(30.0, 0.75, 0.25), &[Pale, Main], 1.0),
                bit(scatter(&["丸い六角"], &[Solid, Line, Stripes], 20, 0.34, [0.9, 0.0, 0.8], Corners), &[Main, Sub, Accent], 0.75),
                bit(scatter(&["蜂の巣"], &[Solid], 5, 0.44, [0.3, 0.0, 0.3], Corners), &[White], 0.5),
            ],
            vec![
                bit(scatter(&["丸い六角"], &[Solid, Line], 10, 0.085, [0.9, 0.0, 0.4], Corners), &[White, Main, Accent], 0.95),
                bit(leaning(scatter(&["細い光"], &[Solid], 6, 0.8, [0.5, 0.0, 0.2], Stream), -42.0), &[White], 0.9),
            ],
        ),
        kit(
            "街のしぶき",
            "かっこいい",
            [0xe83f5b, 0x1e1e24, 0xf7c52d, 0xf1eee8, 0xffffff, 0x1e1e24],
            vec![
                bit(veil(0.0, 1.0, 1.0), &[Pale, Pale], 1.0),
                bit(made(MadeKind::Band, 3, [0.85, 0.8, 0.2, 0.4], [-0.15, 0.20, 1.30, 0.34], -16.0), &[Main], 1.0),
                bit(made(MadeKind::Splash, 4, [0.9, 0.8, 0.0, 0.9], [0.50, -0.06, 0.60, 0.60], 0.0), &[Deep], 1.0),
                bit(made(MadeKind::Splash, 9, [0.7, 0.6, 0.5, 0.8], [-0.14, 0.50, 0.56, 0.56], 0.0), &[Sub], 1.0),
                bit(fade(2, 0, 0.026, [0.0, 0.52, 0.48, 0.48]), &[Deep], 0.9),
            ],
            vec![bit(made(MadeKind::Splash, 21, [1.0, 0.3, 0.0, 1.0], [0.60, 0.66, 0.42, 0.36], 0.0), &[Main], 1.0)],
        ),
        kit(
            "漫画の勢い",
            "かっこいい",
            [0x30343f, 0xe83f5b, 0x8c93a3, 0xf4f4f2, 0xffffff, 0x17191f],
            vec![
                bit(veil(0.0, 1.0, 1.0), &[White, White], 1.0),
                bit(fade(0, 0, 0.022, [0.0, 0.30, 1.0, 0.70]), &[Sub], 0.8),
                bit(figure("集中線", Solid, [0.5, 0.44], 1.28, 0.0), &[Deep], 1.0),
            ],
            vec![],
        ),
        kit(
            "斜めの帯",
            "かっこいい",
            [0x3d6df2, 0xffc23d, 0x8fb2ff, 0xeaf0ff, 0xffffff, 0x17245c],
            vec![
                bit(veil(0.0, 1.0, 1.0), &[Pale, Pale], 1.0),
                bit(tone(Tile::Pinstripe, 0.022, 0.0), &[Main], 0.14),
                bit(leaning(scatter(&["平行四辺形"], &[Solid, Stripes, Line], 13, 0.55, [0.8, 0.0, 0.3], Stream), -42.0), &[Main, Sub, White, Accent], 0.92),
                bit(leaning(scatter(&["細い光"], &[Solid], 12, 1.3, [0.5, 0.0, 0.3], Stream), -42.0), &[White, Accent], 1.0),
            ],
            vec![bit(leaning(scatter(&["平行四辺形"], &[Solid], 9, 0.11, [0.8, 0.0, 0.2], Corners), -42.0), &[Accent, Main, White], 1.0)],
        ),
        kit(
            "桜ふぶき",
            "季節",
            [0xf7a8c4, 0xf27aa5, 0xfbd3e0, 0xfff1f6, 0xffffff, 0xa8486f],
            vec![
                bit(veil(0.0, 0.85, 0.35), &[Pale, Sub], 1.0),
                bit(scatter(&["丸"], &[Soft], 8, 0.5, [0.6, 0.0, 0.3], Corners), &[Sub, Main, White], 0.5),
                bit(scatter(&["桜"], &[Solid], 15, 0.24, [0.85, 1.0, 0.5], Corners), &[Main, Sub, White], 0.95),
                bit(scatter(&["花びら"], &[Solid], 34, 0.055, [0.8, 1.0, 0.4], Stream), &[Main, Accent, White], 0.95),
            ],
            vec![
                bit(scatter(&["花びら"], &[Solid], 13, 0.065, [0.8, 1.0, 0.1], Stream), &[Main, White, Accent], 1.0),
                bit(scatter(&["花びら"], &[Soft], 5, 0.21, [0.4, 1.0, 0.1], Corners), &[Main, Sub], 0.85),
            ],
        ),
        kit(
            "水しぶき",
            "季節",
            [0x38b6e8, 0x7fe3e0, 0x3f7be8, 0xdff6ff, 0xffffff, 0x1b4f8f],
            vec![
                bit(veil(0.0, 0.7, 0.3), &[Pale, Main], 1.0),
                bit(scatter(&["波紋"], &[Solid], 7, 0.44, [0.7, 0.0, 0.4], Bottom), &[White, Main], 0.6),
                bit(made(MadeKind::Splash, 5, [0.8, 0.7, 0.0, 0.9], [0.44, -0.08, 0.66, 0.60], 0.0), &[Main], 0.5),
                bit(scatter(&["しずく", "丸"], &[Solid], 34, 0.085, [1.0, 0.06, 0.4], Around), &[Main, White, Accent], 0.9),
            ],
            vec![bit(scatter(&["しずく", "丸", "泡"], &[Solid], 18, 0.06, [0.95, 0.06, 0.2], Corners), &[White, Main, Accent], 0.95)],
        ),
        kit(
            "秋の葉",
            "季節",
            [0xd9532c, 0xeaa12d, 0x8f3a2f, 0xfdf1dc, 0xffffff, 0x5e2a1f],
            vec![
                bit(veil(0.0, 0.9, 0.55), &[Pale, Accent], 1.0),
                bit(scatter(&["丸"], &[Soft], 7, 0.44, [0.6, 0.0, 0.3], Corners), &[Accent, White], 0.5),
                bit(scatter(&["もみじ", "いちょう"], &[Solid], 20, 0.24, [0.85, 1.0, 0.4], Corners), &[Main, Accent, Sub], 0.95),
                bit(scatter(&["もみじ", "いちょう"], &[Solid], 16, 0.08, [0.6, 1.0, 0.2], Stream), &[Accent, Main], 0.95),
            ],
            vec![bit(scatter(&["もみじ", "いちょう"], &[Solid], 7, 0.14, [0.7, 1.0, 0.0], Corners), &[Main, Accent], 1.0)],
        ),
        kit(
            "雪の夜",
            "季節",
            [0xa9cdf5, 0xd8c8ff, 0x6f9be0, 0xeaf4ff, 0xffffff, 0x1d2f63],
            vec![
                bit(veil(0.0, 0.92, 0.45), &[Deep, Sub], 1.0),
                lit(scatter(&["丸"], &[Soft], 14, 0.24, [0.8, 0.0, 0.5], All), &[Main, Accent], 0.5),
                bit(scatter(&["雪の結晶"], &[Solid], 13, 0.26, [0.85, 1.0, 0.5], Corners), &[White, Pale], 0.9),
                bit(scatter(&["丸"], &[Solid], 60, 0.020, [0.9, 0.0, 0.5], All), &[White], 0.95),
            ],
            vec![
                bit(scatter(&["丸"], &[Soft], 9, 0.07, [0.7, 0.0, 0.2], Corners), &[White], 0.9),
                bit(scatter(&["雪の結晶"], &[Solid], 6, 0.11, [0.6, 1.0, 0.0], Corners), &[White, Pale], 1.0),
            ],
        ),
        kit(
            "星空",
            "季節",
            [0x7f8df5, 0xffd98a, 0xc58bf0, 0xe9e6ff, 0xffffff, 0x171b47],
            vec![
                bit(veil(0.0, 1.0, 0.85), &[Deep, Sub], 1.0),
                lit(scatter(&["丸"], &[Soft], 7, 0.7, [0.5, 0.0, 0.3], Stream), &[Main, Sub], 0.4),
                lit(scatter(&["丸"], &[Solid], 90, 0.011, [0.9, 0.0, 0.5], All), &[White, Accent, Pale], 0.95),
                lit(scatter(&["細いきらめき", "八つのきらめき"], &[Solid], 15, 0.12, [0.9, 0.0, 0.3], Around), &[White, Accent], 0.95),
            ],
            vec![lit(scatter(&["細いきらめき"], &[Solid], 7, 0.13, [0.8, 0.0, 0.0], Corners), &[White, Accent], 1.0)],
        ),
        kit(
            "梅と扇",
            "和",
            [0xc9363e, 0xd9a441, 0xf0b7b0, 0xfbf4e6, 0xffffff, 0x6b1f2a],
            vec![
                bit(veil(0.0, 1.0, 1.0), &[Pale, Pale], 1.0),
                bit(tone(Tile::Washi, 0.5, 0.0), &[Accent], 0.30),
                bit(figure("丸", Solid, [0.5, 0.40], 0.92, 0.0), &[Main], 1.0),
                bit(scatter(&["雲の帯"], &[Solid], 7, 0.48, [0.5, 0.0, 0.0], Around), &[Accent, White], 0.95),
                bit(scatter(&["梅", "扇"], &[Solid, Solid, Duo], 10, 0.19, [0.7, 0.2, 0.0], Corners), &[Main, Accent, Sub], 1.0),
            ],
            vec![bit(scatter(&["梅"], &[Solid], 8, 0.12, [0.7, 1.0, 0.0], Corners), &[Main, White, Sub], 1.0)],
        ),
        kit(
            "青海波",
            "和",
            [0x2f6f9f, 0xd9a441, 0x8fc1d4, 0xf3f6f2, 0xffffff, 0x163b5c],
            vec![
                bit(veil(0.0, 1.0, 1.0), &[Pale, Pale], 1.0),
                bit(tone(Tile::Scales, 0.16, 0.0), &[Main], 0.34),
                bit(figure("丸", Solid, [0.70, 0.28], 0.60, 0.0), &[Accent], 1.0),
                bit(scatter(&["雲の帯"], &[Solid], 8, 0.52, [0.5, 0.0, 0.0], Around), &[White, Sub], 0.96),
            ],
            vec![bit(scatter(&["丸"], &[Solid], 26, 0.012, [0.9, 0.0, 0.0], Stream), &[Accent], 1.0)],
        ),
        kit(
            "音符のリズム",
            "元気",
            [0x7b61ff, 0xff8a5c, 0x35c9c0, 0xf1edff, 0xffffff, 0x2b2358],
            vec![
                bit(veil(25.0, 0.95, 0.75), &[Pale, White], 1.0),
                bit(figure("三重の輪", Solid, [0.82, 0.20], 0.70, 0.0), &[Sub], 0.35),
                bit(figure("三重の輪", Solid, [0.12, 0.84], 0.52, 0.0), &[Main], 0.35),
                bit(scatter(&["音符"], &[Solid, Duo], 12, 0.20, [0.7, 0.10, 0.1], Around), &[Main, Accent, Sub], 1.0),
                bit(scatter(&["丸", "波線"], &[Solid], 20, 0.06, [0.8, 0.3, 0.0], Around), &[Accent, Main, Sub], 1.0),
            ],
            vec![bit(scatter(&["音符", "丸"], &[Solid], 8, 0.085, [0.7, 0.12, 0.0], Corners), &[Main, Accent, White], 1.0)],
        ),
        kit(
            "静かな金",
            "上品",
            [0xc9a45c, 0x8d7a5b, 0xe6d3a8, 0xfaf6ee, 0xffffff, 0x3f3524],
            vec![
                bit(veil(0.0, 1.0, 1.0), &[Pale, Pale], 1.0),
                bit(scatter(&["丸"], &[Soft], 6, 0.5, [0.5, 0.0, 0.3], Corners), &[Sub], 0.5),
                bit(scatter(&["葉", "羽"], &[Solid], 12, 0.26, [0.6, 1.0, 0.5], Corners), &[Sub, Main], 0.75),
                bit(scatter(&["丸"], &[Solid], 46, 0.011, [0.9, 0.0, 0.3], Near), &[Main, Accent], 0.95),
            ],
            vec![bit(scatter(&["細いきらめき", "丸"], &[Solid], 12, 0.045, [0.9, 0.0, 0.1], Corners), &[Main, White], 1.0)],
        ),
    ]
}

// ---- 色

/// 見た目に近い、明るさと色みの3つの数（Oklab）。
fn lab(c: Color) -> [f64; 3] {
    let f = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let [r, g, b] = [f(c.0[0]), f(c.0[1]), f(c.0[2])];
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s]
}
fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    // 明るさの違いは、色みの違いより軽く見る
    ((a[0] - b[0]) * 0.5).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}

/// 選んだ2色から、`Role`の順の6色を作る。
pub fn two_colors(a: Color, b: Color) -> [Color; 6] {
    [a, b, mixed(a, b, 0.5), mixed(a, Color::WHITE, 0.84), Color::WHITE, mixed(a, Color::hex(0x10142a), 0.72)]
}

/// 背景が透明な人物の絵から、人物と顔のだいたいの場所を見つける。`px`は幅`w`のRGBA。
pub fn find_person(px: &[u8], w: usize) -> Space {
    if w == 0 {
        return Space::default();
    }
    let h = px.len() / 4 / w;
    // 1行ごとの、絵のある左端と右端
    let rows: Vec<Option<[usize; 2]>> = px
        .chunks_exact(w * 4)
        .map(|r| {
            let on = |p: &[u8]| p[3] > 128;
            let n = r.chunks_exact(4).filter(|p| on(p)).count();
            (n > w / 100).then(|| Some([r.chunks_exact(4).position(on)?, r.chunks_exact(4).rposition(on)?]))?
        })
        .collect();
    let (Some(top), Some(end)) = (rows.iter().position(Option::is_some), rows.iter().rposition(Option::is_some)) else { return Space::default() };
    let (x0, x1) = rows.iter().flatten().fold((w, 0), |a, r| (a.0.min(r[0]), a.1.max(r[1] + 1)));
    let (fw, fh) = (w as f64, h as f64);
    let (tall, wide) = ((end + 1 - top) as f64, x1.saturating_sub(x0) as f64);
    if tall < fh * 0.1 || wide < fw * 0.05 {
        return Space::default();
    }
    let person = [(x0 + x1) as f64 / 2.0 / fw, (top as f64 + tall / 2.0) / fh, wide * 0.5 / fw, tall * 0.5 / fh];
    // 上から見ていって、幅と同じくらいの高さになった所までを、頭とみなす
    let (mut most, mut sum, mut n, mut head) = (0.0f64, 0.0, 0.0, tall * 0.5);
    for (i, r) in rows[top..=end].iter().enumerate() {
        if let Some(r) = r {
            most = most.max((r[1] + 1 - r[0]) as f64);
            (sum, n) = (sum + (r[0] + r[1]) as f64 / 2.0, n + 1.0);
        }
        if i as f64 > tall * 0.06 && i as f64 >= most * 0.95 {
            head = i as f64;
            break;
        }
    }
    let head = head.min(tall * 0.6);
    let face = [sum / f64::max(n, 1.0) / fw, (top as f64 + head * 0.56) / fh, head * 0.42 / fw, head * 0.42 / fh];
    Space { face: Some(face), person: Some(person) }
}

/// 絵の画素（RGBA、乗算していない色）から、飾りに使う色を拾う。`Role`の順。色の少ない絵なら`None`。
pub fn palette(px: &[u8]) -> Option<[Color; 6]> {
    // 近い色をまとめて数える
    let mut bins = std::collections::BTreeMap::<u16, ([u64; 3], u64)>::new();
    let step = (px.len() / 4 / 60_000).max(1);
    for p in px.chunks_exact(4).step_by(step).filter(|p| p[3] > 200) {
        let key = (p[0] as u16 >> 4) << 8 | (p[1] as u16 >> 4) << 4 | p[2] as u16 >> 4;
        let b = bins.entry(key).or_default();
        (0..3).for_each(|i| b.0[i] += p[i] as u64);
        b.1 += 1;
    }
    let all: u64 = bins.values().map(|b| b.1).sum();
    if all == 0 {
        return None;
    }
    // 広さと鮮やかさで、使いたい順に並べる。線の黒や、紙の白、肌の色は主役にしない
    let mut list: Vec<(f64, Color, [f64; 3])> = bins
        .values()
        .map(|(sum, n)| {
            let c = Color::rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8);
            let v = lab(c);
            let chroma = v[1].hypot(v[2]);
            let hue = v[2].atan2(v[1]).to_degrees().rem_euclid(360.0);
            let skin = if (25.0..85.0).contains(&hue) && chroma < 0.10 && v[0] > 0.68 { 0.15 } else { 1.0 };
            let light = if (0.30..0.93).contains(&v[0]) { 1.0 } else { 0.25 };
            ((*n as f64 / all as f64).sqrt() * (chroma * 10.0).min(2.0).powf(1.4) * skin * light, c, v)
        })
        .collect();
    list.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (_, main, v) = *list.first().filter(|l| l.2[1].hypot(l.2[2]) > 0.03 && l.0 > 0.004)?;
    let mut got = vec![(main, v)];
    for want in [0.16, 0.10] {
        // もう拾った色と、はっきり違う物
        let next = list.iter().filter(|l| l.0 > 0.01 && got.iter().all(|g| apart(g.1, l.2) > want)).max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some(l) = next {
            got.push((l.1, l.2));
        }
    }
    let accent = got.get(1).map_or_else(|| mixed(main, Color::WHITE, 0.45), |g| g.0);
    let sub = got.get(2).map_or_else(|| mixed(main, accent, 0.5), |g| g.0);
    Some([main, accent, sub, mixed(main, Color::WHITE, 0.84), Color::WHITE, mixed(main, Color::hex(0x10142a), 0.72)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Craft, Document, Make, Xf};

    fn craft(m: Mood, colors: &[Color]) -> Craft {
        Craft { make: Make::Mood(m), seed: 1, at: Xf::default(), w: 1200.0, h: 1600.0, colors: colors.to_vec() }
    }

    #[test]
    fn every_mood_can_be_made() {
        let mut names = std::collections::BTreeSet::new();
        for k in moods() {
            assert!(names.insert(k.name), "{}は同じ名前", k.name);
            assert!(!k.back.is_empty(), "{}", k.name);
            for front in [false, true] {
                let m = k.half(front);
                // 書いた物は、どれも形になる
                for (i, b) in m.bits.iter().enumerate() {
                    let one = Mood { bits: vec![b.clone()], ..m.clone() };
                    assert!(!craft(one, &k.colors).layers().is_empty(), "{} {front} {i}", k.name);
                }
                let c = craft(m, &k.colors);
                let n = c.layers().len();
                assert!(n < 400, "{} {n}", k.name);
                // 保存して開いても同じ
                let s = serde_json::to_string(&c).unwrap();
                assert_eq!(serde_json::from_str::<Craft>(&s).unwrap(), c);
            }
        }
    }

    #[test]
    fn the_face_is_kept_clear() {
        let face = [0.5, 0.3, 0.2, 0.15];
        for k in moods() {
            for flow in [None, Some(Flow::Near), Some(Flow::All)] {
                let m = Mood { space: Space { face: Some(face), person: None }, flow, amount: 2.0, ..k.half(true) };
                let m = Mood { bits: m.bits.iter().filter(|b| matches!(b.part, Part::Scatter(_))).cloned().collect(), ..m };
                for l in craft(m, &k.colors).layers() {
                    let Content::Shape(s) = &l.content else { continue };
                    let c = l.xf.affine() * Point::new(s.w / 2.0, s.h / 2.0);
                    let d = ((c.x / 1200.0 - face[0]) / face[2]).hypot((c.y / 1600.0 - face[1]) / face[3]);
                    assert!(d >= 0.95, "{} {} {d}", k.name, l.name);
                }
            }
        }
    }

    #[test]
    fn a_mood_scales_and_remakes_in_place() {
        let k = &moods()[0];
        let mut d = Document::new("", 1200, 1600, None);
        let l = craft(k.half(false), &k.colors).folder(&mut d, k.name, "x");
        let id = l.id;
        d.screens[0].layers.push(l);
        d.screens[0].scale(0.5);
        let was = d.layer(id).unwrap().clone();
        d.remake(id, |_| {});
        for (a, b) in was.children().iter().zip(d.layer(id).unwrap().children()) {
            assert_eq!(was.children().len(), d.layer(id).unwrap().children().len());
            assert!((a.xf.x - b.xf.x).abs() < 1e-6 && (a.xf.y - b.xf.y).abs() < 1e-6, "{:?} {:?}", a.xf, b.xf);
        }
    }

    #[test]
    fn a_person_is_found_by_shape() {
        // 直径100の頭と、幅60・高さ300の体
        let (w, h) = (400usize, 600usize);
        let mut px = vec![0u8; w * h * 4];
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i % w) as f64, (i / w) as f64);
            let on = (x - 150.0).hypot(y - 110.0) < 50.0 || ((x - 150.0).abs() < 30.0 && (150.0..450.0).contains(&y));
            p[3] = if on { 255 } else { 0 };
        }
        let s = find_person(&px, w);
        let (f, p) = (s.face.unwrap(), s.person.unwrap());
        assert!((f[0] * 400.0 - 150.0).abs() < 5.0 && (f[1] * 600.0 - 115.0).abs() < 15.0, "{f:?}");
        assert!((35.0..60.0).contains(&(f[2] * 400.0)), "{f:?}");
        assert!((p[1] * 600.0 - 255.0).abs() < 5.0 && (p[3] * 600.0 - 195.0).abs() < 5.0, "{p:?}");
        assert_eq!(find_person(&[0; 400], 10), Space::default());
        assert_eq!(find_person(&[], 0), Space::default());
    }

    #[test]
    fn colors_come_from_the_picture() {
        let paint = |list: &[(u32, usize)]| -> Vec<u8> { list.iter().flat_map(|&(c, n)| std::iter::repeat_n(Color::hex(c).0, n)).flatten().collect() };
        // 肌が一番広くても、髪と服の色を使う
        let p = palette(&paint(&[(0xffe2d0, 9000), (0x3f6fd8, 4000), (0xe2465f, 1500), (0x101010, 800), (0xffffff, 5000)])).unwrap();
        assert_eq!(p[0], Color::hex(0x3f6fd8));
        assert_eq!(p[1], Color::hex(0xe2465f));
        assert_eq!(palette(&paint(&[(0x808080, 4000), (0xffffff, 4000), (0x000000, 100)])), None);
        assert_eq!(palette(&[]), None);
        // 1色だけの絵でも、6色そろう
        let p = palette(&paint(&[(0x40a060, 100)])).unwrap();
        assert!(p.iter().enumerate().all(|(i, c)| p[..i].iter().all(|o| o != c)), "{p:?}");
    }
}
