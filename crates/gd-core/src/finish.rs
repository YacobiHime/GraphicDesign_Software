//! 絵の仕上げ。下にある絵の全体に掛けて、色味や光を変える。元の絵は変えない。

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Adjust, BlendMode, Color, Fill, Lut, Stops};

/// 仕上げの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FinishKind {
    /// 暗い所と明るい所に、別々の色を掛ける。時間帯の色など
    Tint,
    /// 明るさごとに、並べた色へ置き換える（グラデーションマップ）
    Map,
    /// 色やグラデーションを重ねる（パラ）
    Wash,
    /// 明るい所の光を、周りへにじませる
    Bloom,
    /// 全体を、ふんわりと光らせる（ディフュージョン）
    Soft,
    /// 赤と青を、少しずらす（色収差）
    Shift,
    /// フィルムのようなざらつき
    Grain,
    /// 画面の端を暗くする
    Edge,
    /// 差し込む光の筋
    Rays,
    /// レンズに入った光
    Flare,
    /// 線の色を、下の塗りになじませる。線画をクリッピングの下地にして使う
    Trace,
    /// 色の変換表（3D LUT）で、色を置き換える
    Lut,
}

impl FinishKind {
    /// それだけで使える物。変換表は、ファイルを読み込んで使うので入れない
    pub const ALL: [FinishKind; 11] = {
        use FinishKind::*;
        [Tint, Map, Wash, Bloom, Soft, Shift, Grain, Edge, Rays, Flare, Trace]
    };
    pub fn name(self) -> &'static str {
        use FinishKind::*;
        match self {
            Tint => "色味",
            Map => "明るさごとの色",
            Wash => "色を重ねる",
            Bloom => "光のにじみ",
            Soft => "ふんわり光らせる",
            Shift => "色のずれ",
            Grain => "粒子",
            Edge => "周りを暗く",
            Rays => "差し込む光",
            Flare => "レンズの光",
            Trace => "線の色をなじませる",
            Lut => "色の変換表",
        }
    }
    /// 足した時の合成モード。光は明るく重ねる。
    pub fn blend(self) -> BlendMode {
        use FinishKind::*;
        match self {
            Bloom | Rays | Flare => BlendMode::Screen,
            Wash => BlendMode::Screen,
            Soft => BlendMode::Lighten,
            Grain => BlendMode::Overlay,
            _ => BlendMode::Normal,
        }
    }
    /// 色を選べるか。
    pub fn has_color(self) -> bool {
        use FinishKind::*;
        matches!(self, Tint | Map | Wash | Bloom | Edge | Rays | Flare)
    }
    /// 画面の中に、中心の位置があるか。
    pub fn has_spot(self) -> bool {
        matches!(self, FinishKind::Edge | FinishKind::Rays | FinishKind::Flare)
    }
    /// 下の絵をぼかした物を使うか。
    pub fn needs_blur(self) -> bool {
        matches!(self, FinishKind::Bloom | FinishKind::Soft | FinishKind::Trace)
    }
    /// `size`が画素の長さか。違えば、画面に対する割合。
    fn in_px(self) -> bool {
        !self.has_spot()
    }
}

/// 仕上げの設定。使う値は、種類ごとに決まっている。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finish {
    pub kind: FinishKind,
    /// 光や影の色。`Tint`と`Map`では、暗い所の色から明るい所の色への並び
    pub fill: Fill,
    /// `Tint`の、明るさなど
    pub adjust: Adjust,
    /// 強さ。0〜1
    pub power: f64,
    /// 広がり。画素の長さか、画面に対する割合
    pub size: f64,
    /// 中心の、画面での位置。左上が0、右下が1。画面の外にも置ける
    pub at: [f64; 2],
    /// 向き（度）。`Rays`では0で真下、`Shift`では0で真横
    pub angle: f64,
    /// `Bloom`: 光らせる明るさ。`Edge`: ぼかしの幅。`Rays`: 筋の開き（度を180で割った物）。`Trace`: 暗くする割合
    pub from: f64,
    /// `Rays`: 筋のむら。`Shift`: 1なら周りほど強く、0なら全体を同じだけ。`Trace`: あざやかさ
    pub vary: f64,
    /// `Lut`の表
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "table", deserialize_with = "own_table")]
    pub lut: Option<Arc<Lut>>,
}
fn table<S: Serializer>(l: &Option<Arc<Lut>>, s: S) -> Result<S::Ok, S::Error> {
    l.as_deref().serialize(s)
}
fn own_table<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Arc<Lut>>, D::Error> {
    Option::<Lut>::deserialize(d).map(|l| l.map(Arc::new))
}

impl Default for Finish {
    fn default() -> Self {
        Finish::new(FinishKind::Tint)
    }
}

impl Finish {
    /// 種類ごとの、始めの形。画素の長さは、短い辺が1000pxの画面に合わせてある。
    pub fn new(kind: FinishKind) -> Self {
        use FinishKind::*;
        let base = Finish { kind, fill: Fill::Solid(Color::WHITE), adjust: Adjust::default(), power: 0.6, size: 24.0, at: [0.5, 0.5], angle: 0.0, from: 0.0, vary: 0.0, lut: None };
        match kind {
            Tint => Finish { fill: Fill::grad(Color::hex(0x8f9fd0), Color::WHITE), power: 1.0, ..base },
            Map => Finish { fill: Fill::ramp(&[0x1c1e4a, 0xb0567a, 0xffe6b8].map(Color::hex)), power: 0.5, ..base },
            Wash => {
                let mut f = Finish { power: 0.6, ..base };
                f.set_fade(Color::hex(0xffd9a0), 0.6, 0.0);
                f
            }
            Bloom => Finish { from: 0.75, size: 30.0, ..base },
            Soft => Finish { power: 0.45, ..base },
            Shift => Finish { size: 5.0, vary: 1.0, power: 1.0, ..base },
            Grain => Finish { size: 1.5, power: 0.25, ..base },
            Edge => Finish { fill: Fill::Solid(Color::hex(0x0b0a1e)), size: 0.55, from: 0.8, power: 0.5, ..base },
            Rays => Finish { fill: Fill::Solid(Color::hex(0xfff0cc)), at: [0.0, -0.35], angle: -32.0, from: 0.3, vary: 0.6, size: 1.2, ..base },
            Flare => Finish { fill: Fill::Solid(Color::hex(0xffe2b0)), at: [0.8, 0.15], size: 0.5, ..base },
            Trace => Finish { size: 8.0, from: 0.55, vary: 0.35, power: 0.85, ..base },
            Lut => Finish { power: 1.0, ..base },
        }
    }
    /// 物を`k`倍にした時に、一緒に変わる長さ。
    pub fn scale(&mut self, k: f64) {
        if self.kind.in_px() {
            self.size *= k;
        }
        self.fill.scale(k);
    }
    /// 端から消えていく色か。`(色, 消える所, 向き)`
    pub fn fade(&self) -> Option<(Color, f64, f64)> {
        let Fill::Gradient { a, b, angle, mid, round: false } = &self.fill else { return None };
        match mid.as_slice() {
            [(t, m)] if m.0[3] == 0 && b.0[3] == 0 && a.0[3] > 0 => Some((*a, *t as f64, *angle)),
            [] if b.0[3] == 0 && a.0[3] > 0 => Some((*a, 1.0, *angle)),
            _ => None,
        }
    }
    pub fn set_fade(&mut self, c: Color, reach: f64, angle: f64) {
        let end = Color([c.0[0], c.0[1], c.0[2], 0]);
        self.fill = Fill::Gradient { a: c, b: end, angle, mid: Stops::new(&[(reach.clamp(0.02, 0.98) as f32, end)]), round: false };
    }
    /// 主な色を変える。消えていく色は、消えた先の色も合わせる。
    pub fn recolor(&mut self, c: Color) {
        match (self.fade(), &mut self.fill) {
            (Some((_, reach, angle)), _) => self.set_fade(c, reach, angle),
            (_, Fill::Gradient { a, .. } | Fill::Pattern { a, .. }) => *a = c,
            (_, f) => *f = Fill::Solid(c),
        }
    }
    /// 読み込んだ値などを、使える範囲に収める。
    pub fn tidy(&self) -> Self {
        let fit = |v: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        Finish {
            power: fit(self.power, 0.0, 1.0),
            size: fit(self.size, 0.0, if self.kind.in_px() { 2000.0 } else { 4.0 }),
            at: self.at.map(|v| fit(v, -4.0, 5.0)),
            angle: fit(self.angle, -3600.0, 3600.0),
            from: fit(self.from, 0.0, 1.0),
            vary: fit(self.vary, 0.0, 1.0),
            ..self.clone()
        }
    }
}

/// 仕上げと、その重ね方。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Coat {
    pub name: String,
    pub finish: Finish,
    #[serde(default)]
    pub blend: BlendMode,
    #[serde(default = "full")]
    pub opacity: f64,
}
fn full() -> f64 {
    1.0
}

/// 見本の仕上げ。何枚か重ねて1つの雰囲気を作る物もある。
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub name: &'static str,
    pub group: &'static str,
    pub coats: Vec<Coat>,
}

/// 最初からある、仕上げの見本。
pub fn recipes() -> Vec<Recipe> {
    use BlendMode::{Multiply, Normal, Screen, SoftLight};
    use FinishKind::*;
    // 「通常」と書いた物は、種類ごとの始めの合成モードにする
    let coat = |name: &str, blend: BlendMode, finish: Finish| Coat { name: name.into(), blend: if blend == Normal { finish.kind.blend() } else { blend }, finish, opacity: 1.0 };
    // 暗い所の色、明るい所の色、明るさ、コントラスト、あざやかさ
    let tint = |shade: u32, light: u32, brightness: f64, contrast: f64, saturation: f64| Finish {
        fill: Fill::grad(Color::hex(shade), Color::hex(light)),
        adjust: Adjust { brightness, contrast, saturation, hue: 0.0 },
        ..Finish::new(Tint)
    };
    let map = |colors: &[u32], power: f64| Finish { fill: Fill::ramp(&colors.iter().map(|&c| Color::hex(c)).collect::<Vec<_>>()), power, ..Finish::new(Map) };
    // 夕焼けの、影から光までの色
    const SUNSET: [u32; 5] = [0x24163f, 0x7d3c6c, 0xd8695a, 0xffae68, 0xfff0c8];
    // 上から下へ薄くなる色。`angle`が180なら下から
    let wash = |c: u32, angle: f64, reach: f32, power: f64| {
        let [r, g, b, _] = Color::hex(c).0;
        let end = Color([r, g, b, 0]);
        Finish { fill: Fill::Gradient { a: Color::hex(c), b: end, angle, mid: Stops::new(&[(reach, end)]), round: false }, power, ..Finish::new(Wash) }
    };
    let solid = |kind: FinishKind, c: u32| Finish { fill: Fill::Solid(Color::hex(c)), ..Finish::new(kind) };
    let soft = |power: f64, size: f64| Finish { power, size, ..Finish::new(Soft) };
    let edge = |c: u32, power: f64| Finish { power, ..solid(Edge, c) };
    let rays = |c: u32, x: f64, angle: f64, power: f64| Finish { at: [x, -0.35], angle, power, ..solid(Rays, c) };
    let one = |group: &'static str, name: &'static str, blend: BlendMode, f: Finish| Recipe { name, group, coats: vec![coat(name, blend, f)] };
    let set = |name: &'static str, coats: Vec<Coat>| Recipe { name, group: "ひと組の仕上げ", coats };

    vec![
        set(
            "アニメの夕方",
            vec![
                coat("夕焼けの色", Normal, map(&SUNSET, 0.5)),
                coat("影の色", Normal, tint(0xa07aa8, 0xffecd0, 1.04, 1.04, 1.12)),
                coat("下からの影", Multiply, wash(0x7a5a98, 180.0, 0.7, 0.5)),
                coat("夕日の光", Screen, wash(0xff8a45, 40.0, 0.75, 0.4)),
                coat("ふんわり", Normal, soft(0.4, 26.0)),
            ],
        ),
        set(
            "アニメの夜",
            vec![
                coat("夜の色", Normal, tint(0x26306e, 0x93a6e0, 0.98, 1.0, 0.8)),
                coat("月の光", Screen, wash(0x4d7fd6, -30.0, 0.8, 0.45)),
                coat("光のにじみ", Normal, Finish { from: 0.55, power: 0.5, ..Finish::new(Bloom) }),
                coat("周りを暗く", Normal, edge(0x070a20, 0.45)),
            ],
        ),
        set(
            "晴れた日の撮影",
            vec![
                coat("日なたの色", Normal, tint(0xc3cdf0, 0xfffaf0, 1.05, 1.02, 1.06)),
                coat("差し込む光", Normal, rays(0xfff3d0, 0.02, -32.0, 0.45)),
                coat("ふんわり", Normal, soft(0.4, 24.0)),
            ],
        ),
        set(
            "決め場面",
            vec![
                coat("強い色", Normal, tint(0x9a9ad0, 0xffffff, 1.02, 1.16, 1.12)),
                coat("光のにじみ", Normal, Finish { from: 0.7, power: 0.7, size: 36.0, ..Finish::new(Bloom) }),
                coat("色のずれ", Normal, Finish { size: 4.0, ..Finish::new(Shift) }),
                coat("周りを暗く", Normal, edge(0x120818, 0.5)),
            ],
        ),
        set(
            "回想",
            vec![
                coat("あせた色", Normal, tint(0xb9a58c, 0xfff2da, 1.08, 0.88, 0.45)),
                coat("ふんわり", Normal, soft(0.65, 34.0)),
                coat("周りを白く", Normal, edge(0xfffaf0, 0.75)),
                coat("粒子", Normal, Finish { power: 0.12, ..Finish::new(Grain) }),
            ],
        ),
        one("時間帯", "朝の光", Normal, tint(0xa9bdec, 0xfff6e0, 1.06, 0.98, 0.98)),
        one("時間帯", "昼の日差し", Normal, tint(0xb7c4ee, 0xfffdf4, 1.07, 1.06, 1.08)),
        one("時間帯", "夕焼け", Normal, map(&SUNSET, 0.55)),
        one("時間帯", "日が沈む頃", Normal, tint(0x4d4a92, 0xf0b2c4, 0.98, 1.02, 0.95)),
        one("時間帯", "夜", Normal, tint(0x26306e, 0x8c9fdc, 0.95, 1.0, 0.78)),
        one("時間帯", "月明かり", Normal, tint(0x1f3a70, 0xb4d4f0, 0.95, 1.08, 0.6)),
        one("時間帯", "くもり・雨", Normal, tint(0x7f8da6, 0xdde4ea, 0.97, 0.9, 0.66)),
        one("時間帯", "明かりのついた部屋", Normal, tint(0x7a5560, 0xffe2b4, 1.0, 1.04, 1.0)),
        one("色味", "あざやかに", Normal, tint(0xffffff, 0xffffff, 1.0, 1.08, 1.28)),
        one("色味", "やわらかい色", Normal, tint(0xe6ddf6, 0xfffdf8, 1.08, 0.86, 0.88)),
        one("色味", "冷たい空気", Normal, tint(0x7fa6cc, 0xeefaff, 1.02, 1.02, 0.8)),
        one("色味", "不気味", Normal, tint(0x3d4a3a, 0xc8d8a4, 0.92, 1.12, 0.6)),
        one("色味", "セピア", Normal, map(&[0x2a1a10, 0x9c7350, 0xfff0d6], 1.0)),
        one("色味", "白黒", Normal, map(&[0x000000, 0xffffff], 1.0)),
        one("明るさごとの色", "紺から金", SoftLight, map(&[0x151a52, 0xa3527c, 0xffe9ad], 0.75)),
        one("明るさごとの色", "紫から桃", SoftLight, map(&[0x2b1457, 0xd0588f, 0xffe4dc], 0.75)),
        one("明るさごとの色", "緑から黄", SoftLight, map(&[0x0c3340, 0x4f9a6c, 0xfff6b8], 0.75)),
        one("明るさごとの色", "青から白", SoftLight, map(&[0x0a1f4f, 0x5a9fd8, 0xf6fdff], 0.75)),
        one("光", "ふんわり光らせる", Normal, soft(0.5, 26.0)),
        one("光", "光のにじみ", Normal, Finish::new(Bloom)),
        one("光", "差し込む光", Normal, rays(0xfff0cc, 0.0, -32.0, 0.65)),
        one("光", "天からの光", Normal, Finish { from: 0.42, ..rays(0xfffae8, 0.5, 0.0, 0.55) }),
        one("光", "レンズの光", Normal, Finish::new(Flare)),
        one("光", "夕日のレンズの光", Normal, Finish { at: [0.2, 0.35], size: 0.7, power: 0.75, ..solid(Flare, 0xffb072) }),
        one("パラ", "上から光のパラ", Screen, wash(0xffe0a8, 0.0, 0.6, 0.6)),
        one("パラ", "左上から青い光", Screen, wash(0x6fb4ff, -40.0, 0.65, 0.5)),
        one("パラ", "下から影のパラ", Multiply, wash(0x55427e, 180.0, 0.65, 0.6)),
        one("パラ", "上から影のパラ", Multiply, wash(0x3c3d70, 0.0, 0.6, 0.6)),
        one("レンズとフィルム", "色のずれ", Normal, Finish::new(Shift)),
        one("レンズとフィルム", "横に色ずれ", Normal, Finish { vary: 0.0, size: 6.0, ..Finish::new(Shift) }),
        one("レンズとフィルム", "周りを暗く", Normal, Finish::new(Edge)),
        one("レンズとフィルム", "周りを白く", Normal, edge(0xffffff, 0.7)),
        one("レンズとフィルム", "粒子", Normal, Finish::new(Grain)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_have_their_own_names() {
        let all = recipes();
        for (i, l) in all.iter().enumerate() {
            assert!(!l.coats.is_empty());
            assert!(all[..i].iter().all(|o| o.name != l.name), "{}", l.name);
            assert!(l.coats.iter().all(|c| c.finish == c.finish.tidy()), "{}", l.name);
        }
    }

    #[test]
    fn broken_numbers_are_made_usable() {
        let f = Finish { power: f64::NAN, size: 1e12, at: [f64::INFINITY, -9.0], ..Finish::new(FinishKind::Bloom) }.tidy();
        assert_eq!((f.power, f.size, f.at), (0.0, 2000.0, [-4.0, -4.0]));
    }
}
