//! 絵の効果。下にある絵の全体に掛けて、色味や光を変える。元の絵は変えない。

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Adjust, BlendMode, Color, Curves, Fill, Lut, Stops};

/// 効果の種類。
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
    /// 一番暗い所・明るい所と、真ん中の明るさを決め直す（レベル補正）
    Levels,
    /// トーンカーブ
    Curve,
    /// 白黒にする。赤・緑・青をどれだけ明るくするかを決める
    Mono,
    /// 色の反転
    Invert,
    /// 二値化
    Thresh,
    /// 階調を減らす
    Post,
    /// 網点
    Dots,
    Mosaic,
    /// 線画抽出
    Lines,
    /// 線を太く・細く
    Weight,
    /// ごみ取り
    Clean,
    Blur,
    /// 1つの向きに流れるぼかし
    Streak,
    /// 放射状・回転のぼかし
    Burst,
    Sharp,
    /// ざらつきを減らす
    Smooth,
    /// 紙や布の質感
    Paper,
    /// 水彩のにじみ
    Water,
    /// 走査線
    Scan,
    /// 画面の乱れ
    Glitch,
}

/// Webへ書き出した時の、仕上げの見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnWeb {
    /// 同じに見える
    Same,
    /// 少し変わる
    Near,
    /// 出ない
    Gone,
}

impl FinishKind {
    /// それだけで使える物。変換表は、ファイルを読み込んで使うので入れない
    pub const ALL: [FinishKind; 31] = {
        use FinishKind::*;
        [
            Tint, Map, Wash, Bloom, Soft, Shift, Grain, Edge, Rays, Flare, Trace, Levels, Curve, Mono, Invert, Thresh, Post, Dots, Mosaic, Lines, Weight, Clean, Blur, Streak,
            Burst, Sharp, Smooth, Paper, Water, Scan, Glitch,
        ]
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
            Levels => "レベル補正",
            Curve => "トーンカーブ",
            Mono => "白黒にする",
            Invert => "色の反転",
            Thresh => "二値化",
            Post => "階調を減らす",
            Dots => "網点",
            Mosaic => "モザイク",
            Lines => "線画抽出",
            Weight => "線の太さ",
            Clean => "ごみ取り",
            Blur => "ぼかし",
            Streak => "流れるぼかし",
            Burst => "放射状のぼかし",
            Sharp => "くっきり",
            Smooth => "ざらつきを減らす",
            Paper => "紙と布",
            Water => "水彩のにじみ",
            Scan => "走査線",
            Glitch => "画面の乱れ",
        }
    }
    /// 動く立ち絵をWebへ書き出す時に、パーツごとに焼き込めるか。
    pub fn on_web(self) -> OnWeb {
        use FinishKind::*;
        match self {
            Tint | Map | Levels | Curve | Mono | Invert | Lut => OnWeb::Same,
            // 画面の場所で決まる光や線は、パーツと一緒に動くとおかしい
            Edge | Rays | Flare | Scan | Glitch => OnWeb::Gone,
            _ => OnWeb::Near,
        }
    }
    /// やり方の選び方。1つしかなければ空。
    pub fn ways(self) -> &'static [&'static str] {
        use FinishKind::*;
        match self {
            Invert => &["色も反転", "明るさだけ"],
            Thresh => &["手動", "自動", "影のある紙"],
            Post => &["色ごと", "明るさごと"],
            Dots => &["丸", "線", "四角"],
            Weight => &["太く", "細く"],
            Clean => &["黒い点", "白い抜け", "両方"],
            Burst => &["放射状", "回転"],
            Paper => &["画用紙", "布", "和紙"],
            Water => &["絵の色から", "選んだ色"],
            Shift => &["赤と青", "色ごとに"],
            Scan => &["横の線", "ブラウン管"],
            _ => &[],
        }
    }
    /// 絵の全体を見て、先に計算しておく物か。
    pub fn is_plate(self) -> bool {
        use FinishKind::*;
        matches!(self, Thresh | Post | Dots | Mosaic | Lines | Weight | Clean | Blur | Streak | Burst | Sharp | Smooth | Paper | Water | Scan | Glitch)
    }
    /// 下の絵の透け方まで変える物か。「通常」で重ねる時は、下の絵と入れ替わる。
    pub fn swaps(self) -> bool {
        self.is_plate()
    }
    /// 下の絵をまとめた物が要るか。
    pub fn needs_under(self) -> bool {
        self.needs_blur() || self.is_plate()
    }
    /// 並べ方を変えられるか。
    pub fn has_seed(self) -> bool {
        matches!(self, FinishKind::Water | FinishKind::Glitch | FinishKind::Paper)
    }
    /// 暗い所と明るい所の、2色を選べるか。
    pub fn has_two(self) -> bool {
        matches!(self, FinishKind::Tint | FinishKind::Thresh | FinishKind::Dots | FinishKind::Lines)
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
        matches!(self, Tint | Map | Wash | Bloom | Edge | Rays | Flare | Thresh | Dots | Lines | Water)
    }
    /// 画面の中に、中心の位置があるか。
    pub fn has_spot(self) -> bool {
        matches!(self, FinishKind::Edge | FinishKind::Rays | FinishKind::Flare | FinishKind::Burst)
    }
    /// 下の絵をぼかした物を使うか。
    pub fn needs_blur(self) -> bool {
        matches!(self, FinishKind::Bloom | FinishKind::Soft | FinishKind::Trace)
    }
    /// `size`が画素の長さか。違えば、画面に対する割合。
    fn in_px(self) -> bool {
        !self.has_spot() && !matches!(self, FinishKind::Levels | FinishKind::Post)
    }
}

/// 効果の設定。使う値は、種類ごとに決まっている。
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
    /// 広がり。画素の長さか、画面に対する割合。`Levels`では真ん中の明るさ（1が元のまま）、`Post`では段の数
    pub size: f64,
    /// 中心の、画面での位置。左上が0、右下が1。画面の外にも置ける
    pub at: [f64; 2],
    /// 向き（度）。`Rays`では0で真下、`Shift`では0で真横
    pub angle: f64,
    /// `Bloom`: 光らせる明るさ。`Edge`: ぼかしの幅。`Rays`: 筋の開き（度を180で割った物）。`Trace`: 暗くする割合。
    /// `Levels`: 黒にする明るさ。`Thresh`: 境目の明るさ。`Lines`: 拾う濃さ。`Clean`: 周りとどれだけ違えばごみとみなすか。`Burst`: 中心に残す広さ。
    /// `Sharp`: 残すざらつき。`Smooth`: 残す縁の強さ。`Water`: 掛かる広さ。`Glitch`: 乱れる広さ
    pub from: f64,
    /// `Rays`: 筋のむら。`Shift`: 1なら周りほど強く、0なら全体を同じだけ。`Trace`: あざやかさ。
    /// `Levels`: 白にする明るさ。`Post`: 粗い粒で混ぜる割合。`Dots`: 0.5以上なら印刷の4色。`Lines`: 黒い所を残す割合。`Sharp`: 効き方。
    /// `Water`: 縁の濃さ。`Scan`: 線の濃さ。`Glitch`: 色の変わり方
    pub vary: f64,
    /// やり方の番号（`FinishKind::ways`）
    #[serde(skip_serializing_if = "zero")]
    pub way: u32,
    /// 境目のなめらかさ。`Water`: ざらつき。`Glitch`: 四角く崩れる割合
    pub soft: f64,
    /// 並べ方の番号
    #[serde(skip_serializing_if = "zero")]
    pub seed: u32,
    /// `Mono`の、赤・緑・青の明るさ
    #[serde(skip_serializing_if = "plain_mix")]
    pub mix: [f64; 3],
    /// `Shift`で色ごとにずらす時の、赤・緑・青の長さ
    #[serde(skip_serializing_if = "still")]
    pub moves: [[f64; 2]; 3],
    /// `Curve`の形
    #[serde(skip_serializing_if = "Curves::is_default")]
    pub curves: Curves,
    /// `Lut`の表
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "table", deserialize_with = "own_table")]
    pub lut: Option<Arc<Lut>>,
}
const MIX: [f64; 3] = [0.3, 0.59, 0.11];
fn zero(v: &u32) -> bool {
    *v == 0
}
fn plain_mix(v: &[f64; 3]) -> bool {
    *v == MIX
}
fn still(v: &[[f64; 2]; 3]) -> bool {
    *v == [[0.0; 2]; 3]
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
        let base = Finish {
            kind,
            fill: Fill::Solid(Color::WHITE),
            adjust: Adjust::default(),
            power: 0.6,
            size: 24.0,
            at: [0.5, 0.5],
            angle: 0.0,
            from: 0.0,
            vary: 0.0,
            way: 0,
            soft: 0.0,
            seed: 0,
            mix: MIX,
            moves: [[0.0; 2]; 3],
            curves: Curves::default(),
            lut: None,
        };
        // 黒と白の2色
        let ink = Fill::grad(Color::BLACK, Color::WHITE);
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
            Lut | Invert => Finish { power: 1.0, ..base },
            Mono => Finish { power: 1.0, ..base },
            Levels => Finish { power: 1.0, size: 1.0, from: 0.05, vary: 0.95, ..base },
            Curve => Finish { power: 1.0, curves: Curves { all: vec![[0.0, 0.0], [0.25, 0.18], [0.75, 0.82], [1.0, 1.0]], ..Default::default() }, ..base },
            Thresh => Finish { power: 1.0, fill: ink, size: 60.0, from: 0.5, soft: 0.15, ..base },
            Post => Finish { power: 1.0, size: 5.0, ..base },
            Dots => Finish { power: 1.0, fill: ink, size: 9.0, angle: 45.0, ..base },
            Mosaic => Finish { power: 1.0, size: 20.0, ..base },
            Lines => Finish { power: 1.0, fill: ink, size: 3.0, from: 0.25, soft: 0.5, vary: 0.45, ..base },
            Weight => Finish { power: 1.0, size: 1.0, ..base },
            Clean => Finish { power: 1.0, size: 6.0, from: 0.3, ..base },
            Blur => Finish { power: 1.0, size: 12.0, ..base },
            Streak => Finish { power: 1.0, size: 40.0, ..base },
            Burst => Finish { power: 1.0, size: 0.3, from: 0.15, ..base },
            Sharp => Finish { power: 1.0, size: 3.0, from: 0.1, vary: 0.35, ..base },
            Smooth => Finish { power: 1.0, size: 6.0, from: 0.3, ..base },
            Paper => Finish { power: 0.5, size: 4.0, ..base },
            Water => {
                Finish { power: 0.8, fill: Fill::ramp(&[0x1b5c48, 0x73dbbd, 0xccdb61, 0x9e7099, 0xccf7db].map(Color::hex)), size: 300.0, from: 0.5, vary: 0.6, soft: 0.4, ..base }
            }
            Scan => Finish { power: 1.0, size: 4.0, vary: 0.3, ..base },
            Glitch => Finish { power: 1.0, size: 40.0, from: 0.4, vary: 0.5, soft: 0.3, ..base },
        }
    }
    /// 物を`k`倍にした時に、一緒に変わる長さ。
    pub fn scale(&mut self, k: f64) {
        if self.kind.in_px() {
            self.size *= k;
        }
        self.moves.iter_mut().flatten().for_each(|v| *v *= k);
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
            size: match self.kind {
                FinishKind::Post => fit(self.size, 2.0, 64.0),
                FinishKind::Levels => fit(self.size, 0.1, 10.0),
                k if k.in_px() => fit(self.size, 0.0, 2000.0),
                _ => fit(self.size, 0.0, 4.0),
            },
            at: self.at.map(|v| fit(v, -4.0, 5.0)),
            angle: fit(self.angle, -3600.0, 3600.0),
            from: fit(self.from, 0.0, 1.0),
            vary: fit(self.vary, 0.0, 1.0),
            way: self.way.min(self.kind.ways().len().saturating_sub(1) as u32),
            soft: fit(self.soft, 0.0, 1.0),
            mix: self.mix.map(|v| fit(v, -2.0, 3.0)),
            moves: self.moves.map(|m| m.map(|v| fit(v, -2000.0, 2000.0))),
            ..self.clone()
        }
    }
}

/// 効果と、その重ね方。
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

/// 見本の効果。何枚か重ねて1つの雰囲気を作る物もある。
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub name: &'static str,
    pub group: &'static str,
    pub coats: Vec<Coat>,
}

/// 最初からある、効果の見本。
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
    let set = |name: &'static str, coats: Vec<Coat>| Recipe { name, group: "ひと組の効果", coats };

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
    .into_iter()
    .chain(processes())
    .collect()
}

/// 画像処理の見本。まとまりの名前は「処理：」で始める。
fn processes() -> Vec<Recipe> {
    use FinishKind::*;
    let hex = Color::hex;
    let clear = Color([255, 255, 255, 0]);
    let of = Finish::new;
    let list = [
        ("処理：色", "レベル補正", of(Levels)),
        ("処理：色", "トーンカーブ", of(Curve)),
        ("処理：色", "白黒にする", of(Mono)),
        ("処理：色", "色の反転", of(Invert)),
        ("処理：単純にする", "二値化", of(Thresh)),
        ("処理：単純にする", "二値化（影やむらのある紙）", Finish { way: 2, ..of(Thresh) }),
        ("処理：単純にする", "二値化して紙を透明に", Finish { way: 2, fill: Fill::grad(Color::BLACK, clear), ..of(Thresh) }),
        ("処理：単純にする", "階調を減らす", of(Post)),
        ("処理：単純にする", "ドット絵風の階調", Finish { size: 4.0, vary: 1.0, ..of(Post) }),
        ("処理：単純にする", "網点", of(Dots)),
        ("処理：単純にする", "色刷りの網点", Finish { size: 7.0, vary: 1.0, angle: 0.0, ..of(Dots) }),
        ("処理：単純にする", "斜線のトーン", Finish { way: 1, ..of(Dots) }),
        ("処理：単純にする", "モザイク", of(Mosaic)),
        ("処理：線", "線画抽出", of(Lines)),
        ("処理：線", "線画抽出（紙を透明に）", Finish { fill: Fill::grad(Color::BLACK, clear), ..of(Lines) }),
        ("処理：線", "青焼きの線", Finish { fill: Fill::grad(hex(0xeaf6ff), hex(0x1f4f94)), ..of(Lines) }),
        ("処理：線", "線を太く", of(Weight)),
        ("処理：線", "線を細く", Finish { way: 1, ..of(Weight) }),
        ("処理：線", "ごみ取り", of(Clean)),
        ("処理：ぼかし・くっきり", "ぼかし", of(Blur)),
        ("処理：ぼかし・くっきり", "流れるぼかし", of(Streak)),
        ("処理：ぼかし・くっきり", "放射状のぼかし", of(Burst)),
        ("処理：ぼかし・くっきり", "回転のぼかし", Finish { way: 1, ..of(Burst) }),
        ("処理：ぼかし・くっきり", "くっきり", of(Sharp)),
        ("処理：ぼかし・くっきり", "ざらつきを減らす", of(Smooth)),
        ("処理：質感", "画用紙", of(Paper)),
        ("処理：質感", "布", Finish { way: 1, ..of(Paper) }),
        ("処理：質感", "和紙", Finish { way: 2, ..of(Paper) }),
        ("処理：質感", "水彩のにじみ", of(Water)),
        ("処理：質感", "緑の水彩のにじみ", Finish { way: 1, ..of(Water) }),
        ("処理：信号", "走査線", of(Scan)),
        ("処理：信号", "ブラウン管", Finish { way: 1, size: 6.0, ..of(Scan) }),
        ("処理：信号", "画面の乱れ", of(Glitch)),
        ("処理：信号", "色ごとにずらす", Finish { way: 1, moves: [[-6.0, 0.0], [0.0, 3.0], [6.0, -2.0]], ..of(Shift) }),
    ];
    list.into_iter().map(|(group, name, f)| Recipe { name, group, coats: vec![Coat { name: name.into(), blend: f.kind.blend(), finish: f, opacity: 1.0 }] }).collect()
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
