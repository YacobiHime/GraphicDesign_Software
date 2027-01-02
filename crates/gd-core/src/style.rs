//! 色・塗り・効果。

use kurbo::Rect;
use serde::{Deserialize, Serialize};

use crate::{Bones, FacetKind, Facets, Id, Inline, Rough, RoughKind, Tile};

/// sRGBのRGBA（アルファは掛けていない）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Color(pub [u8; 4]);

impl Color {
    pub const WHITE: Color = Color([255; 4]);
    pub const BLACK: Color = Color([0, 0, 0, 255]);
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color([r, g, b, 255])
    }
    pub const fn hex(v: u32) -> Self {
        Color([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255])
    }
    pub fn to_hex(self) -> String {
        let [r, g, b, a] = self.0;
        if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
    }
    /// `#rgb`、`#rrggbb`、`#rrggbbaa`を読む。`#`はなくてもよい。
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if !s.is_ascii() {
            return None;
        }
        let h = |i: usize, n: usize| u8::from_str_radix(&s[i..i + n], 16).ok();
        Some(Color(match s.len() {
            3 => [h(0, 1)? * 17, h(1, 1)? * 17, h(2, 1)? * 17, 255],
            6 => [h(0, 2)?, h(2, 2)?, h(4, 2)?, 255],
            8 => [h(0, 2)?, h(2, 2)?, h(4, 2)?, h(6, 2)?],
            _ => return None,
        }))
    }
}

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}
impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Color::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("色として読めません: {s}")))
    }
}

/// グラデーションの、途中の色。場所（0〜1）の順に並ぶ。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stops {
    n: u8,
    list: [(f32, Color); Stops::MAX],
}

impl Stops {
    pub const NONE: Stops = Stops { n: 0, list: [(0.0, Color([0; 4])); Stops::MAX] };
    pub const MAX: usize = 6;
    /// 端の0と1にある色は含めない。多すぎる分は捨てる。
    pub fn new(list: &[(f32, Color)]) -> Self {
        let mut v: Vec<(f32, Color)> = list.iter().map(|&(t, c)| (if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.5 }, c)).take(Self::MAX).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut s = Stops { n: v.len() as u8, ..Self::NONE };
        s.list[..v.len()].copy_from_slice(&v);
        s
    }
    pub fn as_slice(&self) -> &[(f32, Color)] {
        &self.list[..self.n as usize]
    }
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
}
impl Serialize for Stops {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(s)
    }
}
impl<'de> Deserialize<'de> for Stops {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Stops::new(&Vec::deserialize(d)?))
    }
}

/// 塗り。グラデーションは物の箱の上から下へ、`angle`度で向きを変える。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fill {
    None,
    Solid(Color),
    Gradient {
        a: Color,
        b: Color,
        #[serde(default)]
        angle: f64,
        #[serde(default, skip_serializing_if = "Stops::is_empty")]
        mid: Stops,
        /// 真ん中（`a`）から外（`b`）へ広がる
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        round: bool,
    },
    /// 柄。`a`が柄の色、`b`が下の色（透明にもできる）
    Pattern {
        tile: Tile,
        a: Color,
        b: Color,
        /// 1ますの幅
        size: f64,
        #[serde(default)]
        angle: f64,
    },
}

impl Fill {
    /// 2色を、上から下へ
    pub const fn grad(a: Color, b: Color) -> Self {
        Fill::Gradient { a, b, angle: 0.0, mid: Stops::NONE, round: false }
    }
    /// 等しい間隔で並ぶ色を、上から下へ。
    pub fn ramp(colors: &[Color]) -> Self {
        match *colors {
            [] => Fill::None,
            [c] => Fill::Solid(c),
            [a, .., b] => {
                let last = (colors.len() - 1) as f32;
                let mid: Vec<_> = colors.iter().enumerate().skip(1).take(colors.len() - 2).map(|(i, &c)| (i as f32 / last, c)).collect();
                Fill::Gradient { a, b, angle: 0.0, mid: Stops::new(&mid), round: false }
            }
        }
    }
    pub fn pattern(tile: Tile, a: Color, b: Color) -> Self {
        Fill::Pattern { tile, a, b, size: tile.start(), angle: if tile == Tile::Halftone { 45.0 } else { 0.0 } }
    }
    pub fn first(&self) -> Option<Color> {
        match *self {
            Fill::None => None,
            Fill::Solid(c) | Fill::Gradient { a: c, .. } | Fill::Pattern { a: c, .. } => Some(c),
        }
    }
    /// 色の並び（場所と色）。グラデーションでなければ、空。
    pub fn stops(&self) -> Vec<(f32, Color)> {
        let Fill::Gradient { a, b, mid, .. } = self else { return vec![] };
        [(0.0, *a)].into_iter().chain(mid.as_slice().iter().copied()).chain([(1.0, *b)]).collect()
    }
    /// 全部の色が同じグラデーションなら、1色にする。
    pub fn or_solid(self) -> Self {
        match self {
            Fill::Gradient { a, .. } if self.stops().iter().all(|s| s.1 == a) => Fill::Solid(a),
            f => f,
        }
    }
    /// 物を`k`倍にした時に、一緒に変わる物。
    pub fn scale(&mut self, k: f64) {
        if let Fill::Pattern { size, .. } = self {
            *size *= k;
        }
    }
    /// 箱`from`に塗っていた色が、`from`の一部の`to`でも同じ場所に来るようにする。円形のグラデーションと柄は、そのまま。
    pub fn moved(&self, from: Rect, to: Rect) -> Self {
        let Fill::Gradient { angle, round: false, .. } = *self else { return *self };
        let (s, c) = angle.to_radians().sin_cos();
        let long = |r: Rect| (r.width() * s.abs() + r.height() * c.abs()).max(1e-6);
        let d = to.center() - from.center();
        // `to`の中の場所tは、`from`の中では k * t + b
        let k = long(to) / long(from);
        let b = (d.y * c - d.x * s) / long(from) + 0.5 - k / 2.0;
        let stops = self.stops();
        let color = |t: f64| {
            let t = (k * t + b).clamp(0.0, 1.0) as f32;
            let i = stops.partition_point(|s| s.0 <= t).clamp(1, stops.len() - 1);
            let ((t0, p), (t1, q)) = (stops[i - 1], stops[i]);
            let r = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
            Color(std::array::from_fn(|i| (p.0[i] as f32 + (q.0[i] as f32 - p.0[i] as f32) * r).round() as u8))
        };
        let inner: Vec<(f32, Color)> = stops.iter().map(|&(t, c)| (((t as f64 - b) / k) as f32, c)).filter(|s| s.0 > 1e-3 && s.0 < 0.999).collect();
        Fill::Gradient { a: color(0.0), b: color(1.0), angle, mid: Stops::new(&inner), round: false }.or_solid()
    }
    /// 柄に使っている絵
    pub fn asset(&self) -> Option<Id> {
        if let Fill::Pattern { tile: Tile::Image(id), .. } = self { Some(*id) } else { None }
    }
    /// 透けている所がないか。
    pub fn is_solid(&self) -> bool {
        let full = |c: &Color| c.0[3] == 255;
        match self {
            Fill::None => false,
            Fill::Solid(c) => full(c),
            Fill::Gradient { .. } => self.stops().iter().all(|(_, c)| full(c)),
            Fill::Pattern { tile, a, b, .. } => !matches!(tile, Tile::Image(_)) && full(a) && full(b),
        }
    }
}

/// 縁取りの角。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    #[default]
    Round,
    Sharp,
}

/// 縁取り。並んだ順に、内側から外へ重なる。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: Color,
    pub width: f64,
    #[serde(default)]
    pub corner: Corner,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub color: Color,
    /// 0〜1
    pub opacity: f64,
    pub dx: f64,
    pub dy: f64,
    pub blur: f64,
}

impl Default for Shadow {
    fn default() -> Self {
        Shadow { color: Color::BLACK, opacity: 0.5, dx: 0.0, dy: 6.0, blur: 8.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Glow {
    pub color: Color,
    pub blur: f64,
}

impl Default for Glow {
    fn default() -> Self {
        Glow { color: Color::hex(0xffe27a), blur: 14.0 }
    }
}

impl Shadow {
    /// 内側に付ける影の、始めの形
    pub const INNER: Shadow = Shadow { color: Color::BLACK, opacity: 0.45, dx: 0.0, dy: 4.0, blur: 6.0 };
}

/// 後ろや横からの光が、形の縁だけに当たった見え方（リムライト）。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rim {
    pub color: Color,
    pub opacity: f64,
    /// 光が来る向き（度）。0で上、90で右
    pub angle: f64,
    pub width: f64,
    pub blur: f64,
}
impl Default for Rim {
    fn default() -> Self {
        Rim { color: Color::hex(0xfff2cc), opacity: 0.9, angle: 50.0, width: 8.0, blur: 3.0 }
    }
}
impl Rim {
    /// 形をこれだけずらして、はみ出した所が光る。
    pub fn shift(&self) -> [f64; 2] {
        let a = self.angle.to_radians();
        [-a.sin() * self.width, a.cos() * self.width]
    }
}

/// 縁を斜めに削って、盛り上がって見せる。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bevel {
    /// 斜めにする縁の幅
    pub size: f64,
    /// 光の来る向き（度）。0で真上、90で右から
    pub angle: f64,
    /// 0でくっきりした面、1でなめらかな丸み
    pub soft: f64,
    /// 明暗の強さ
    pub power: f64,
    pub light: Color,
    pub shade: Color,
}

impl Default for Bevel {
    fn default() -> Self {
        Bevel { size: 8.0, angle: -30.0, soft: 0.3, power: 0.7, light: Color::WHITE, shade: Color::BLACK }
    }
}

/// 色合いの調整。元の絵は変えない。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Adjust {
    /// 1が元のまま
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    /// 度
    pub hue: f64,
}

impl Default for Adjust {
    fn default() -> Self {
        Adjust { brightness: 1.0, contrast: 1.0, saturation: 1.0, hue: 0.0 }
    }
}

/// トーンカーブ。点は（元の明るさ, 変えた後の明るさ）で、どちらも0〜1。空なら元のまま。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Curves {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub all: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub red: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub green: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blue: Vec<[f64; 2]>,
}

impl Curves {
    pub fn is_default(&self) -> bool {
        *self == Curves::default()
    }
}

/// 点を通るなめらかな曲線の、`n`等分した高さ。点の間で行き過ぎて、明暗が逆になることはない。
pub fn curve_steps(points: &[[f64; 2]], n: usize) -> Vec<f32> {
    let line = |i: usize| i as f64 / (n - 1).max(1) as f64;
    let mut p: Vec<[f64; 2]> = points.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    p.dedup_by(|b, a| b[0] - a[0] < 1e-6);
    if p.len() < 2 {
        let up = p.first().map_or(0.0, |p| p[1] - p[0]);
        return (0..n).map(|i| (line(i) + up).clamp(0.0, 1.0) as f32).collect();
    }
    // 単調な3次の曲線（Fritsch–Carlsonの方法）
    let slope: Vec<f64> = p.windows(2).map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0])).collect();
    let mut m: Vec<f64> = (0..p.len())
        .map(|i| match i {
            0 => slope[0],
            i if i == p.len() - 1 => slope[i - 1],
            i if slope[i - 1] * slope[i] <= 0.0 => 0.0,
            i => (slope[i - 1] + slope[i]) / 2.0,
        })
        .collect();
    for (i, &s) in slope.iter().enumerate() {
        if s == 0.0 {
            (m[i], m[i + 1]) = (0.0, 0.0);
            continue;
        }
        let r = (m[i] / s).hypot(m[i + 1] / s);
        if r > 3.0 {
            (m[i], m[i + 1]) = (m[i] * 3.0 / r, m[i + 1] * 3.0 / r);
        }
    }
    (0..n)
        .map(|i| {
            let x = line(i);
            let k = p.windows(2).position(|w| x <= w[1][0]).unwrap_or(p.len() - 2);
            let (a, b) = (p[k], p[k + 1]);
            let y = if x <= a[0] {
                a[1]
            } else if x >= b[0] {
                b[1]
            } else {
                let h = b[0] - a[0];
                let t = (x - a[0]) / h;
                let (t2, t3) = (t * t, t * t * t);
                (2.0 * t3 - 3.0 * t2 + 1.0) * a[1] + (t3 - 2.0 * t2 + t) * h * m[k] + (3.0 * t2 - 2.0 * t3) * b[1] + (t3 - t2) * h * m[k + 1]
            };
            y.clamp(0.0, 1.0) as f32
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub strokes: Vec<Stroke>,
    pub shadow: Option<Shadow>,
    pub glow: Option<Glow>,
    /// 内側の影。塗りの上に重なる
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inner: Option<Shadow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bevel: Option<Bevel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rim: Option<Rim>,
    /// 面ごとの塗り分け。文字と図形だけに効く
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facets: Option<Facets>,
    /// 縁に沿った、内側の線
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline: Option<Inline>,
    /// 縁の荒れやかすれ
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rough: Option<Rough>,
    pub adjust: Adjust,
    #[serde(skip_serializing_if = "Curves::is_default")]
    pub curves: Curves,
    /// ぼかしの強さ（画素）
    pub blur: f64,
    /// すりガラス。この形の後ろに見える物を、この強さ（画素）でぼかす
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glass: Option<f64>,
}

impl Effects {
    /// 外側の形を使う効果があるか。あれば、画素を作り直さないと描けない。
    pub fn has_edge(&self) -> bool {
        self.stroke_width() > 0.0 || self.shadow.is_some() || self.glow.is_some() || self.facets.is_some() || self.rough.is_some() || self.has_inside()
    }
    /// 塗りの上に重なる効果があるか。
    pub fn has_inside(&self) -> bool {
        self.inner.is_some() || self.bevel.is_some() || self.rim.is_some() || self.inline.is_some()
    }
    /// 縁取りの幅の合計
    pub fn stroke_width(&self) -> f64 {
        self.strokes.iter().map(|s| s.width.max(0.0)).sum()
    }
}

/// 1回押すだけで付けられる見た目の組。
pub struct Style {
    pub name: &'static str,
    pub group: &'static str,
    pub fill: Option<Fill>,
    /// 線で組む文字にする時の、組み方
    pub bones: Option<Bones>,
    pub effects: fn(f64) -> Effects,
}

const fn grad(a: u32, b: u32) -> Option<Fill> {
    Some(Fill::grad(Color::hex(a), Color::hex(b)))
}
const fn grad3([a, m, b]: [u32; 3]) -> Option<Fill> {
    let mut mid = Stops::NONE;
    (mid.n, mid.list[0]) = (1, (0.5, Color::hex(m)));
    Some(Fill::Gradient { a: Color::hex(a), b: Color::hex(b), angle: 0.0, mid, round: false })
}
fn strokes(k: f64, list: &[(u32, f64)]) -> Vec<Stroke> {
    list.iter().map(|&(c, w)| Stroke { color: Color::hex(c), width: (w * k).round().max(1.0), corner: Corner::Round }).collect()
}
fn shadow(k: f64, color: u32, opacity: f64, dy: f64, blur: f64) -> Option<Shadow> {
    Some(Shadow { color: Color::hex(color), opacity, dx: 0.0, dy: dy * k, blur: blur * k })
}

fn bevel(k: f64, size: f64, soft: f64, power: f64, light: u32, shade: u32) -> Option<Bevel> {
    Some(Bevel { size: size * k, angle: -30.0, soft, power, light: Color::hex(light), shade: Color::hex(shade) })
}

fn facets(kind: FacetKind, colors: &[u32], count: u8, angle: f64, shade: f64) -> Option<Facets> {
    Some(Facets { kind, colors: colors.iter().map(|c| Color::hex(*c)).collect(), count, angle, shade, ..Default::default() })
}
fn rough(kind: RoughKind, power: f64, size: f64) -> Option<Rough> {
    Some(Rough { kind, power, size, ..Default::default() })
}

/// 引数は大きさの倍率（文字80pxを1とする）。小さい文字に太い縁が付くのを防ぐ。
pub const STYLES: &[Style] = &[
    Style { name: "なし", group: "", fill: None, bones: None, effects: |_| Effects::default() },
    Style {
        name: "白フチ",
        group: "基本",
        fill: Some(Fill::Solid(Color::hex(0xe8456b))),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0xffffff, 7.0)]), shadow: shadow(k, 0x000000, 0.35, 4.0, 6.0), ..Default::default() },
    },
    Style {
        name: "二重フチ",
        group: "基本",
        fill: grad(0xffffff, 0xffe08a),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x4a35a8, 6.0), (0xffffff, 5.0)]), shadow: shadow(k, 0x0a0a28, 0.6, 6.0, 8.0), ..Default::default() },
    },
    Style {
        name: "金",
        group: "金属",
        fill: grad(0xfff3b8, 0xd9962a),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x5a3208, 5.0)]), shadow: shadow(k, 0x000000, 0.5, 4.0, 4.0), ..Default::default() },
    },
    Style {
        name: "ネオン",
        group: "光る",
        fill: Some(Fill::Solid(Color::WHITE)),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0xff4fa3, 2.0)]), glow: Some(Glow { color: Color::hex(0xff2f95), blur: 18.0 * k }), ..Default::default() },
    },
    Style {
        name: "ポップ",
        group: "基本",
        fill: Some(Fill::Solid(Color::hex(0xffe03a))),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x1b2057, 7.0)]), shadow: shadow(k, 0x1b2057, 1.0, 7.0, 0.0), ..Default::default() },
    },
    Style {
        name: "黒フチ",
        group: "基本",
        fill: Some(Fill::Solid(Color::WHITE)),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x141414, 6.0)]), ..Default::default() },
    },
    Style { name: "影だけ", group: "基本", fill: None, bones: None, effects: |k| Effects { shadow: shadow(k, 0x000000, 0.5, 5.0, 10.0), ..Default::default() } },
    Style {
        name: "三重フチ",
        group: "基本",
        fill: Some(Fill::Solid(Color::hex(0xfff27a))),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0xe2467b, 5.0), (0xffffff, 5.0), (0x3a2a78, 4.0)]), ..Default::default() },
    },
    Style {
        name: "銀",
        group: "金属",
        fill: grad3([0xffffff, 0x9aa6b4, 0xe8eef4]),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x2c3542, 5.0)]), shadow: shadow(k, 0x000000, 0.5, 4.0, 4.0), ..Default::default() },
    },
    Style {
        name: "銅",
        group: "金属",
        fill: grad3([0xffe0c2, 0xb8683a, 0xf0b288]),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x43210f, 5.0)]), shadow: shadow(k, 0x000000, 0.5, 4.0, 4.0), ..Default::default() },
    },
    Style {
        name: "金の二重フチ",
        group: "金属",
        fill: grad3([0xfffbe0, 0xe8b23c, 0xfff0a8]),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x4a2606, 4.0), (0xf6d878, 3.0), (0x2a1503, 2.0)]), shadow: shadow(k, 0x000000, 0.6, 5.0, 8.0), ..Default::default() },
    },
    Style {
        name: "青い光",
        group: "光る",
        fill: grad(0xffffff, 0xbfe6ff),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x2a7bd8, 2.0)]), glow: Some(Glow { color: Color::hex(0x35a8ff), blur: 20.0 * k }), ..Default::default() },
    },
    Style {
        name: "神々しい",
        group: "光る",
        fill: grad(0xffffff, 0xffe9a8),
        bones: None,
        effects: |k| Effects { glow: Some(Glow { color: Color::hex(0xffc845), blur: 24.0 * k }), ..Default::default() },
    },
    Style {
        name: "氷",
        group: "自然",
        fill: grad3([0xffffff, 0x9fdcff, 0x3f8fe0]),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0xffffff, 3.0), (0x1c4f94, 4.0)]), glow: Some(Glow { color: Color::hex(0x8fd8ff), blur: 14.0 * k }), ..Default::default() },
    },
    Style {
        name: "炎",
        group: "自然",
        fill: grad3([0xfff7b8, 0xffa21f, 0xe0310f]),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x5a0f05, 4.0)]), glow: Some(Glow { color: Color::hex(0xff6a1a), blur: 20.0 * k }), ..Default::default() },
    },
    Style {
        name: "桜",
        group: "自然",
        fill: grad(0xffffff, 0xffb7cf),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0xe0608c, 4.0), (0xffffff, 4.0)]), shadow: shadow(k, 0x8a2a50, 0.35, 4.0, 6.0), ..Default::default() },
    },
    Style {
        name: "怪しい夜",
        group: "自然",
        fill: grad3([0xf3d9ff, 0xa766e8, 0x4a1f8c]),
        bones: None,
        effects: |k| Effects { strokes: strokes(k, &[(0x1a0833, 5.0)]), glow: Some(Glow { color: Color::hex(0x8f3dff), blur: 18.0 * k }), ..Default::default() },
    },
    Style {
        name: "金の浮き彫り",
        group: "金属",
        fill: grad3([0xffe9a0, 0xe0a42c, 0xf4cf6a]),
        bones: None,
        effects: |k| Effects {
            strokes: strokes(k, &[(0x5a3208, 4.0)]),
            shadow: shadow(k, 0x000000, 0.5, 4.0, 5.0),
            bevel: bevel(k, 7.0, 0.35, 0.8, 0xfffbe6, 0x6b3a00),
            ..Default::default()
        },
    },
    Style {
        name: "銀の浮き彫り",
        group: "金属",
        fill: grad3([0xe8edf3, 0x9aa8b8, 0xd4dce5]),
        bones: None,
        effects: |k| Effects {
            strokes: strokes(k, &[(0x2c3542, 4.0)]),
            shadow: shadow(k, 0x000000, 0.5, 4.0, 5.0),
            bevel: bevel(k, 7.0, 0.35, 0.85, 0xffffff, 0x243040),
            ..Default::default()
        },
    },
    Style {
        name: "ぷっくり",
        group: "立体",
        fill: Some(Fill::Solid(Color::hex(0xff7fa8))),
        bones: None,
        effects: |k| Effects {
            strokes: strokes(k, &[(0xffffff, 5.0)]),
            shadow: shadow(k, 0x8a2a50, 0.4, 4.0, 6.0),
            bevel: bevel(k, 16.0, 1.0, 0.65, 0xffffff, 0xb0184f),
            ..Default::default()
        },
    },
    Style {
        name: "押せるボタン",
        group: "立体",
        fill: grad(0x6fb4ff, 0x2f6fd8),
        bones: None,
        effects: |k| Effects {
            strokes: strokes(k, &[(0x17397a, 3.0)]),
            shadow: shadow(k, 0x000000, 0.4, 5.0, 6.0),
            bevel: bevel(k, 6.0, 0.2, 0.55, 0xffffff, 0x0b2456),
            ..Default::default()
        },
    },
    Style {
        name: "宝石",
        group: "立体",
        fill: grad3([0x8ff0ff, 0x1f9bd6, 0x57d3f2]),
        bones: None,
        effects: |k| Effects {
            strokes: strokes(k, &[(0x0b3b66, 3.0)]),
            inner: Some(Shadow { color: Color::hex(0x06305c), opacity: 0.6, dx: 0.0, dy: 0.0, blur: 14.0 * k }),
            bevel: bevel(k, 11.0, 0.0, 0.7, 0xffffff, 0x04355f),
            ..Default::default()
        },
    },
    Style {
        name: "くぼみ",
        group: "立体",
        fill: Some(Fill::Solid(Color::hex(0x3b4256))),
        bones: None,
        effects: |k| Effects { inner: Some(Shadow { color: Color::BLACK, opacity: 0.75, dx: 0.0, dy: 5.0 * k, blur: 10.0 * k }), ..Default::default() },
    },
    Style {
        name: "斜めの塗り分け",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0xf25c54))),
        bones: None,
        effects: |_| Effects { facets: facets(FacetKind::Slash, &[0xf25c54, 0xf7b267, 0x2a9d8f], 1, 24.0, 0.30), ..Default::default() },
    },
    Style {
        name: "ステッカー",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0x3a86ff))),
        bones: None,
        effects: |k| Effects {
            facets: facets(FacetKind::Slash, &[0x3a86ff, 0x8338ec, 0xff006e, 0xffbe0b], 2, 30.0, 0.00),
            strokes: strokes(k, &[(0xffffff, 6.0)]),
            shadow: shadow(k, 0x000000, 0.4, 3.0, 5.0),
            ..Default::default()
        },
    },
    Style {
        name: "折り紙",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0xff9aa2))),
        bones: None,
        effects: |k| Effects {
            facets: facets(FacetKind::Fold, &[0xff8fa3, 0xffc9a9, 0x9fdcc4, 0xb4bdf0], 4, 0.0, 0.35),
            shadow: shadow(k, 0x3a2a40, 0.4, 2.0, 3.0),
            ..Default::default()
        },
    },
    Style {
        name: "宝石",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0x2f6fd6))),
        bones: None,
        effects: |k| Effects {
            facets: facets(FacetKind::Fold, &[0x1746a2, 0x2f7de0, 0x6fc3ff, 0xcfeeff], 6, 0.0, 0.45),
            strokes: strokes(k, &[(0x0c1f4f, 4.0)]),
            bevel: bevel(k, 3.0, 0.1, 0.5, 0xffffff, 0x081a44),
            ..Default::default()
        },
    },
    Style {
        name: "キャンディ",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0xff5d8f))),
        bones: None,
        effects: |k| Effects { facets: facets(FacetKind::Stripe, &[0xff5d8f, 0xffffff], 9, 35.0, 0.00), strokes: strokes(k, &[(0x5a2a6a, 4.0)]), ..Default::default() },
    },
    Style {
        name: "紙テープ",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0xef476f))),
        bones: Some(Bones { width: 0.125, round: false, ball: 0.0, gap: 0.0 }),
        effects: |_| Effects { facets: facets(FacetKind::Strip, &[0xef476f, 0xffd166, 0x06d6a0, 0x118ab2], 1, 0.0, 0.50), ..Default::default() },
    },
    Style {
        name: "内側に白い線",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0x1d3557))),
        bones: None,
        effects: |k| Effects { inline: Some(Inline { color: Color::WHITE, count: 1, width: 1.5 * k, gap: 2.5 * k }), ..Default::default() },
    },
    Style {
        name: "金の三本線",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0x17233f))),
        bones: None,
        effects: |k| Effects {
            inline: Some(Inline { color: Color::hex(0xe9c46a), count: 3, width: k, gap: 1.6 * k }),
            strokes: strokes(k, &[(0xe9c46a, 2.0)]),
            ..Default::default()
        },
    },
    Style {
        name: "線と玉",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0x1d3557))),
        bones: Some(Bones { width: 0.03, round: true, ball: 2.8, gap: 0.0 }),
        effects: |_| Effects::default(),
    },
    Style {
        name: "切れ目の細い線",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0x1d3557))),
        bones: Some(Bones { width: 0.032, round: false, ball: 0.0, gap: 0.05 }),
        effects: |_| Effects::default(),
    },
    Style {
        name: "ネオン管",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0xfff0f8))),
        bones: Some(Bones { width: 0.045, round: true, ball: 0.0, gap: 0.045 }),
        effects: |k| Effects { strokes: strokes(k, &[(0xff4fa3, 1.0)]), glow: Some(Glow { color: Color::hex(0xff2f95), blur: 16.0 * k }), ..Default::default() },
    },
    Style {
        name: "切り絵",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0xd62839))),
        bones: None,
        effects: |k| Effects {
            rough: rough(RoughKind::Cut, 0.5, 10.0 * k),
            strokes: strokes(k, &[(0xffffff, 5.0)]),
            shadow: shadow(k, 0x000000, 0.45, 2.0, 3.0),
            ..Default::default()
        },
    },
    Style {
        name: "色紙の文字",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0xef476f))),
        bones: None,
        effects: |k| Effects {
            facets: facets(FacetKind::Letter, &[0xef476f, 0xf2a541, 0x2a9d8f, 0x3d5a98], 1, 0.0, 0.50),
            rough: rough(RoughKind::Cut, 0.5, 12.0 * k),
            shadow: shadow(k, 0x000000, 0.4, 2.0, 3.0),
            ..Default::default()
        },
    },
    Style {
        name: "版画",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0x7a1f1f))),
        bones: None,
        effects: |k| Effects { rough: rough(RoughKind::Print, 0.5, 8.0 * k), ..Default::default() },
    },
    Style {
        name: "ひっかき傷",
        group: "ロゴ",
        fill: Some(Fill::Solid(Color::hex(0x151515))),
        bones: None,
        effects: |k| Effects { rough: rough(RoughKind::Scratch, 0.5, 8.0 * k), ..Default::default() },
    },
];
