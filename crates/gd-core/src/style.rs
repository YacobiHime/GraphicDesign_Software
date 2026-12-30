//! 色・塗り・効果。

use serde::{Deserialize, Serialize};

/// sRGBのRGBA（アルファは掛けていない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    },
}

impl Fill {
    pub fn first(&self) -> Option<Color> {
        match *self {
            Fill::None => None,
            Fill::Solid(c) | Fill::Gradient { a: c, .. } => Some(c),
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub strokes: Vec<Stroke>,
    pub shadow: Option<Shadow>,
    pub glow: Option<Glow>,
    pub adjust: Adjust,
}

impl Effects {
    /// 縁取りの幅の合計
    pub fn stroke_width(&self) -> f64 {
        self.strokes.iter().map(|s| s.width.max(0.0)).sum()
    }
}

/// 1回押すだけで付けられる見た目の組。
pub struct Style {
    pub name: &'static str,
    pub fill: Option<Fill>,
    pub effects: fn(f64) -> Effects,
}

const fn grad(a: u32, b: u32) -> Option<Fill> {
    Some(Fill::Gradient { a: Color::hex(a), b: Color::hex(b), angle: 0.0 })
}
fn strokes(k: f64, list: &[(u32, f64)]) -> Vec<Stroke> {
    list.iter().map(|&(c, w)| Stroke { color: Color::hex(c), width: (w * k).round().max(1.0), corner: Corner::Round }).collect()
}
fn shadow(k: f64, color: u32, opacity: f64, dy: f64, blur: f64) -> Option<Shadow> {
    Some(Shadow { color: Color::hex(color), opacity, dx: 0.0, dy: dy * k, blur: blur * k })
}

/// 引数は大きさの倍率（文字80pxを1とする）。小さい文字に太い縁が付くのを防ぐ。
pub const STYLES: &[Style] = &[
    Style { name: "なし", fill: None, effects: |_| Effects::default() },
    Style {
        name: "白フチ",
        fill: Some(Fill::Solid(Color::hex(0xe8456b))),
        effects: |k| Effects { strokes: strokes(k, &[(0xffffff, 7.0)]), shadow: shadow(k, 0x000000, 0.35, 4.0, 6.0), ..Default::default() },
    },
    Style {
        name: "二重フチ",
        fill: grad(0xffffff, 0xffe08a),
        effects: |k| Effects { strokes: strokes(k, &[(0x4a35a8, 6.0), (0xffffff, 5.0)]), shadow: shadow(k, 0x0a0a28, 0.6, 6.0, 8.0), ..Default::default() },
    },
    Style {
        name: "金",
        fill: grad(0xfff3b8, 0xd9962a),
        effects: |k| Effects { strokes: strokes(k, &[(0x5a3208, 5.0)]), shadow: shadow(k, 0x000000, 0.5, 4.0, 4.0), ..Default::default() },
    },
    Style {
        name: "ネオン",
        fill: Some(Fill::Solid(Color::WHITE)),
        effects: |k| Effects { strokes: strokes(k, &[(0xff4fa3, 2.0)]), glow: Some(Glow { color: Color::hex(0xff2f95), blur: 18.0 * k }), ..Default::default() },
    },
    Style {
        name: "ポップ",
        fill: Some(Fill::Solid(Color::hex(0xffe03a))),
        effects: |k| Effects { strokes: strokes(k, &[(0x1b2057, 7.0)]), shadow: shadow(k, 0x1b2057, 1.0, 7.0, 0.0), ..Default::default() },
    },
];
