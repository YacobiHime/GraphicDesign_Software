//! 動くイベントCGの計算。1枚絵を層に分けて奥行きを付け、なぞった所を揺らし、カメラを動かす。
//!
//! どれも時刻から決まるので、ソフトの見本と、書き出した動画と、Webのゲームで同じ動きになる。

use std::{collections::BTreeMap, f64::consts::TAU};

use kurbo::{Point, Vec2};
use serde::{Deserialize, Serialize};

use crate::Talk;

/// 画面に付ける、動くイベントCGの設定。長さと場所は、元の絵の画素で数える。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cg {
    /// レイヤーごとの奥行き。-1が一番奥、0が人物、1が一番手前
    pub depths: BTreeMap<u64, f64>,
    /// 奥行きの強さ。1がふつう
    pub deep: f64,
    /// 風の強さ。全部の揺れに掛かる。1がふつう
    pub wind: f64,
    pub sways: Vec<Sway>,
    pub folds: Vec<Fold>,
    pub falls: Vec<Fall>,
    pub shots: Vec<Shot>,
    /// 画面の形ごとの、見せたい範囲。左、上、幅、高さ。なければ自動
    pub views: [Option<[f64; 4]>; 3],
    /// マウスや指の方へ、少しだけ視点を動かす
    pub follow: bool,
    /// Webのゲーム用のフォルダの名前
    pub folder: String,
}
impl Default for Cg {
    fn default() -> Self {
        Cg { depths: BTreeMap::new(), deep: 1.0, wind: 1.0, sways: vec![], folds: vec![], falls: vec![], shots: vec![], views: [None; 3], follow: true, folder: String::new() }
    }
}

/// なぞって揺らす所。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sway {
    pub name: String,
    pub layers: Vec<u64>,
    /// 根元から先へ、なぞった線
    pub line: Vec<[f64; 2]>,
    /// 線から、どこまで一緒に動くか
    pub wide: f64,
    pub power: f64,
    /// 1往復の秒
    pub secs: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FoldKind {
    Eye,
    Mouth,
}
/// 閉じる所。動く側の線（上まつげ、下くちびる）を、閉じる線まで寄せる。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fold {
    pub kind: FoldKind,
    /// 何人目か。同じ人の目は、そろってまばたきする
    pub who: u32,
    pub layers: Vec<u64>,
    /// 動く側の線。端、真ん中、端
    pub edge: [[f64; 2]; 3],
    /// 閉じる線
    pub line: [[f64; 2]; 3],
    /// 動く側の線の太さ。`edge`はその真ん中を通る。つぶさずに運ぶ
    pub thick: f64,
    /// 閉じた目や、開いた口を描いた絵。あれば、曲げずに出したり消したりする
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FallKind {
    Petal,
    Snow,
    /// 光の当たったほこり
    Dust,
    /// またたく光
    Twinkle,
}
impl FallKind {
    pub const ALL: [FallKind; 4] = [FallKind::Petal, FallKind::Snow, FallKind::Dust, FallKind::Twinkle];
    pub fn name(self) -> &'static str {
        ["花びら", "雪", "光るほこり", "またたく光"][self as usize]
    }
    /// 始めの色
    pub fn color(self) -> [u8; 3] {
        [[255, 196, 212], [255, 255, 255], [255, 236, 190], [255, 250, 225]][self as usize]
    }
    /// 光として重ねる物か
    pub fn shines(self) -> bool {
        matches!(self, FallKind::Dust | FallKind::Twinkle)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spread {
    Back,
    Front,
    Both,
}
/// 絵の上を舞う物。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fall {
    pub kind: FallKind,
    pub place: Spread,
    /// 絵の全体での数
    pub count: u32,
    /// 大きさ、速さ、横へ流れる量。大きさと速さは1がふつう
    pub size: f64,
    pub speed: f64,
    pub drift: f64,
    pub color: [u8; 3],
}
impl Fall {
    pub const MAX: u32 = 200;
    pub fn new(kind: FallKind) -> Fall {
        let (place, count, drift) = match kind {
            FallKind::Petal => (Spread::Both, 36, 0.35),
            FallKind::Snow => (Spread::Both, 90, 0.1),
            FallKind::Dust => (Spread::Front, 50, 0.15),
            FallKind::Twinkle => (Spread::Front, 16, 0.0),
        };
        Fall { kind, place, count, size: 1.0, speed: 1.0, drift, color: kind.color() }
    }
}

/// カメラの場所。`at`は画面の中心に来る所。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cam {
    pub at: [f64; 2],
    /// 1で、見せたい範囲がちょうど入る
    pub zoom: f64,
}
impl Cam {
    pub const MAX: f64 = 4.0;
    fn mix(self, to: Cam, k: f64) -> Cam {
        let m = |a: f64, b: f64| a + (b - a) * k;
        Cam { at: [m(self.at[0], to.at[0]), m(self.at[1], to.at[1])], zoom: self.zoom.max(0.1) * (to.zoom.max(0.1) / self.zoom.max(0.1)).powf(k) }
    }
}
/// カメラの動き。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub name: String,
    /// 始めから終わりまでの秒
    pub secs: f64,
    /// 終わりまで行ったら戻り、くり返す
    pub looped: bool,
    pub from: Cam,
    pub to: Cam,
    /// 手に持ったカメラのような揺れ
    pub shake: f64,
}
impl Shot {
    pub const MIN: f64 = 0.5;
    pub const MAX: f64 = 60.0;
    /// くり返す時は、戻ってくるまでの秒
    pub fn whole(&self) -> f64 {
        self.secs * if self.looped { 2.0 } else { 1.0 }
    }
    /// 揺れのない、`t`秒の時のカメラ。
    pub fn cam(&self, t: f64) -> Cam {
        let u = (t / self.secs.max(Self::MIN)).max(0.0);
        let u = if self.looped { u } else { u.min(1.0) };
        self.from.mix(self.to, 0.5 - 0.5 * (u * TAU / 2.0).cos())
    }
}

/// 用意してあるカメラの動き。`focus`は、寄る先。
pub fn shots(art: [f64; 2], focus: [f64; 2]) -> Vec<Shot> {
    let mid = [art[0] / 2.0, art[1] / 2.0];
    let cam = |at, zoom| Cam { at, zoom };
    let shot = |name: &str, secs, looped, from, to, shake| Shot { name: name.into(), secs, looped, from, to, shake };
    vec![
        shot("ゆっくり寄る", 12.0, false, cam(mid, 1.0), cam(focus, 1.3), 0.0),
        shot("静かに漂う", 7.0, true, cam([art[0] * 0.47, mid[1]], 1.08), cam([art[0] * 0.53, mid[1]], 1.12), 0.0),
        shot("引いて全体を見せる", 8.0, false, cam(focus, 1.6), cam(mid, 1.0), 0.0),
        shot("横に流す", 10.0, false, cam([art[0] * 0.3, mid[1]], 1.4), cam([art[0] * 0.7, mid[1]], 1.4), 0.0),
        shot("一気に迫る", 0.7, false, cam(mid, 1.0), cam(focus, 1.7), 1.0),
    ]
}

/// 画面の形。横（PC）、4:3に近い（タブレット）、縦（スマートフォン）
pub const SHAPES: [f64; 3] = [16.0 / 9.0, 4.0 / 3.0, 9.0 / 19.5];

/// 今の画面で見せる範囲。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub mid: [f64; 2],
    pub size: [f64; 2],
}

impl Cg {
    /// レイヤーの番号を付け替える。画面を写した時に使う。
    pub fn renumber(&mut self, to: impl Fn(u64) -> u64) {
        self.depths = std::mem::take(&mut self.depths).into_iter().map(|(i, v)| (to(i), v)).collect();
        let folds = self.folds.iter_mut().flat_map(|f| f.layers.iter_mut().chain(&mut f.show));
        self.sways.iter_mut().flat_map(|s| &mut s.layers).chain(folds).for_each(|i| *i = to(*i));
    }
    /// 長さと場所を`k`倍にする。
    pub fn scaled(&self, k: f64) -> Cg {
        let mut c = self.clone();
        let at = |p: &mut [f64; 2]| p.iter_mut().for_each(|v| *v *= k);
        for s in &mut c.sways {
            s.line.iter_mut().for_each(at);
            s.wide *= k;
        }
        for f in &mut c.folds {
            f.edge.iter_mut().chain(&mut f.line).for_each(at);
            f.thick *= k;
        }
        c.shots.iter_mut().for_each(|s| [&mut s.from, &mut s.to].into_iter().for_each(|c| at(&mut c.at)));
        c.views.iter_mut().flatten().flatten().for_each(|v| *v *= k);
        c
    }
    /// 寄る先。目があれば、その真ん中。
    pub fn focus(&self, art: [f64; 2]) -> [f64; 2] {
        let eyes: Vec<[f64; 2]> = self.folds.iter().filter(|f| f.kind == FoldKind::Eye).map(|f| f.line[1]).collect();
        if eyes.is_empty() {
            return [art[0] / 2.0, art[1] * 0.42];
        }
        [0, 1].map(|i| eyes.iter().map(|e| e[i]).sum::<f64>() / eyes.len() as f64)
    }
    /// 画面の形`i`で、見せたい範囲。
    pub fn wanted(&self, i: usize, art: [f64; 2]) -> [f64; 4] {
        if let Some(v) = self.views[i] {
            return v;
        }
        let w = art[0].min(art[1] * SHAPES[i]);
        let h = w / SHAPES[i];
        let f = if i == 2 { self.focus(art) } else { [art[0] / 2.0, art[1] / 2.0] };
        // 幅がちょうど同じ時、計算の誤差で、余りがわずかに負になる
        [(f[0] - w / 2.0).clamp(0.0, (art[0] - w).max(0.0)), ((art[1] - h) / 2.0).max(0.0), w, h]
    }
    /// 横÷縦が`aspect`の画面で見せる範囲。見せたい所を全部入れ、絵の外は見せない。
    pub fn view(&self, aspect: f64, art: [f64; 2]) -> View {
        let a = aspect.clamp(0.1, 10.0);
        let far = |i: &usize| (a.ln() - SHAPES[*i].ln()).abs();
        let i = (0..3).min_by(|x, y| far(x).total_cmp(&far(y))).unwrap_or(0);
        let [x, y, w, h] = self.wanted(i, art);
        let wide = w.max(h * a).min(art[0]).min(art[1] * a).max(1.0);
        let size = [wide, wide / a];
        let mid = [x + w / 2.0, y + h / 2.0];
        View { mid: [0, 1].map(|i| mid[i].clamp((size[i] / 2.0).min(art[i] / 2.0), (art[i] - size[i] / 2.0).max(art[i] / 2.0))), size }
    }
}

/// 0〜1の、いつも同じ乱数。
fn hash(a: u64, b: u64) -> f64 {
    let mut x = (a.wrapping_mul(0x9E3779B97F4A7C15) ^ b.wrapping_add(0x632BE59BD9B4E019)).wrapping_mul(0xBF58476D1CE4E5B9);
    x ^= x >> 29;
    x = x.wrapping_mul(0x94D049BB133111EB);
    x ^= x >> 32;
    (x >> 11) as f64 / (1u64 << 53) as f64
}
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 時刻と、あれば、くり返しの長さ。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beat {
    pub t: f64,
    pub whole: Option<f64>,
}
impl Beat {
    /// `secs`秒に1回の物が、何回目か。くり返す時は、ちょうど戻るように速さを少し変える。
    fn turns(self, secs: f64) -> f64 {
        match self.whole {
            Some(l) => self.t / l * (l / secs).round().max(1.0),
            None => self.t / secs,
        }
    }
    /// 何回目かの番号。くり返しの中では、同じ番号に戻る。
    fn count(self, secs: f64, n: f64) -> u64 {
        let all = self.whole.map(|l| (l / secs).round().max(1.0));
        all.map_or(n.floor(), |a| n.floor().rem_euclid(a)) as u64
    }
}

/// まばたき。1で閉じる。
fn blink(b: Beat, who: u32) -> f64 {
    const EVERY: f64 = 3.6;
    let n = b.turns(EVERY);
    let k = b.count(EVERY, n);
    let secs = b.whole.map_or(EVERY, |l| l / (l / EVERY).round().max(1.0));
    let one = |start: f64| {
        let t = (n.fract() - start) * secs;
        // すばやく閉じて、少し止まり、ゆっくり開く
        if t < 0.0 {
            0.0
        } else if t < 0.07 {
            smooth(t / 0.07)
        } else if t < 0.11 {
            1.0
        } else {
            1.0 - smooth((t - 0.11) / 0.15)
        }
    };
    let at = 0.15 + 0.5 * hash(k, who as u64 + 7);
    let twice = hash(k, who as u64 + 91) < 0.18;
    one(at).max(if twice { one(at + 0.34 / secs) } else { 0.0 })
}

/// 1コマ分の、計算し終えた動き。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CgFrame {
    pub beat: Beat,
    pub cam: Option<Cam>,
    /// 視点を動かす量。-1〜1
    pub look: [f64; 2],
    pub shake: f64,
    /// 閉じる所ごとの、動いた量。1で、いっぱいに動く
    pub shut: Vec<f64>,
    /// 舞う物ごとの濃さ
    pub fade: Vec<f64>,
}
impl Cg {
    /// カメラ`shot`の、`t`秒の時の姿。`whole`は、くり返しの長さ。
    pub fn frame(&self, shot: Option<usize>, t: f64, whole: Option<f64>) -> CgFrame {
        let b = Beat { t, whole };
        let s = shot.and_then(|i| self.shots.get(i));
        CgFrame {
            beat: b,
            cam: s.map(|s| s.cam(t)),
            look: [0.0; 2],
            shake: s.map_or(0.0, |s| s.shake),
            shut: self.folds.iter().map(|f| if f.kind == FoldKind::Eye { blink(b, f.who) } else { 0.0 }).collect(),
            fade: vec![1.0; self.falls.len()],
        }
    }
}

// ---------------------------------------------------------------- 絵の曲げ方

/// 曲げる絵1枚の形。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Flat {
    pub layer: u64,
    /// 絵の左上の、画面での場所
    pub at: [i32; 2],
    pub w: usize,
    pub h: usize,
    /// 格子の縦線と横線の、絵の中での場所
    pub xs: Vec<u32>,
    pub ys: Vec<u32>,
    pub depth: f64,
    /// 一緒に動く揺れと、閉じる所
    pub sways: Vec<usize>,
    pub folds: Vec<usize>,
    /// 閉じる所のうち、線を描いた絵がほかにあって、この絵は下に隠れる物
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unders: Vec<usize>,
    /// 閉じた時や、開いた時だけ見せる絵なら、その番号
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<usize>,
}

/// 線のうち、`p`に一番近い所。どこまで進んだか（先を過ぎると1より大きい）と、離れ具合。
fn near(line: &[[f64; 2]], p: Point) -> (f64, f64) {
    let pts: Vec<Point> = line.iter().map(|p| Point::new(p[0], p[1])).collect();
    let all: f64 = pts.windows(2).map(|w| (w[1] - w[0]).hypot()).sum::<f64>().max(1e-6);
    let (mut best, mut gone) = ((0.0, f64::MAX), 0.0);
    for (i, w) in pts.windows(2).enumerate() {
        let (d, len) = (w[1] - w[0], (w[1] - w[0]).hypot());
        if len < 1e-9 {
            continue;
        }
        let last = i + 2 == pts.len();
        let u = ((p - w[0]).dot(d) / (len * len)).clamp(0.0, if last { 1.0 + 0.4 * all / len } else { 1.0 });
        let far = (p - (w[0] + d * u)).hypot();
        if far < best.1 {
            best = ((gone + len * u) / all, far);
        }
        gone += len;
    }
    best
}
fn length(line: &[[f64; 2]]) -> f64 {
    line.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
}

impl Sway {
    /// 点`p`が、どれだけ先の方か（0〜1.4）と、どれだけ一緒に動くか（0〜1）。
    fn pull(&self, p: Point) -> (f64, f64) {
        let (s, far) = near(&self.line, p);
        (s, smooth((self.wide - far) / (self.wide * 0.65).max(1e-6)))
    }
    /// 揺れる向き。
    fn side(&self) -> Vec2 {
        let (Some(a), Some(b)) = (self.line.first(), self.line.last()) else { return Vec2::ZERO };
        let d = Vec2::new(b[0] - a[0], b[1] - a[1]);
        if d.hypot() < 1e-9 { Vec2::ZERO } else { Vec2::new(-d.y, d.x) / d.hypot() }
    }
}

impl Fold {
    /// 線の真ん中が、両端の間に来るように作る。
    fn curve(pts: &[[f64; 2]; 3], o: Point, ux: Vec2, uy: Vec2) -> [(f64, f64); 3] {
        let mut q = pts.map(|p| {
            let d = Point::new(p[0], p[1]) - o;
            (d.dot(ux), d.dot(uy))
        });
        if q[0].0 > q[2].0 {
            q.swap(0, 2);
        }
        let w = (q[2].0 - q[0].0).max(1e-3);
        q[1].0 = q[1].0.clamp(q[0].0 + w * 0.2, q[2].0 - w * 0.2);
        q
    }
    fn height(q: &[(f64, f64); 3], x: f64) -> f64 {
        let x = x.clamp(q[0].0, q[2].0.max(q[0].0));
        let l = |i: usize, j: usize, k: usize| q[i].1 * (x - q[j].0) * (x - q[k].0) / ((q[i].0 - q[j].0) * (q[i].0 - q[k].0));
        if q[2].0 - q[0].0 < 1e-3 { q[1].1 } else { l(0, 1, 2) + l(1, 0, 2) + l(2, 0, 1) }
    }
    /// いっぱいに閉じた時の、点`p`の動く量。
    fn pull(&self, p: Point, under: bool) -> Vec2 {
        let (a, b) = (self.edge[0], self.edge[2]);
        let d = Vec2::new(b[0] - a[0], b[1] - a[1]);
        let len = d.hypot();
        if len < 1e-6 {
            return Vec2::ZERO;
        }
        let (ux, o) = (d / len, Point::new(a[0], a[1]));
        let uy = Vec2::new(-ux.y, ux.x);
        let (edge, line) = (Self::curve(&self.edge, o, ux, uy), Self::curve(&self.line, o, ux, uy));
        let (x, y) = ((p - o).dot(ux), (p - o).dot(uy));
        let way = (edge[1].1 - Self::height(&line, edge[1].0)).signum();
        let base = Self::height(&line, x);
        let h = ((Self::height(&edge, x) - base) * way).max(0.0);
        let y = (y - base) * way;
        // 線までの間はつぶし、線の太さはそのまま運び、その先の肌を伸ばす。
        // 閉じる線の少し下から寄せて、目の色を残さない
        let low = self.thick * 0.4;
        let (top, carry) = if under { (h + self.thick / 2.0, 0.0) } else { ((h - self.thick / 2.0).max(0.0), self.thick) };
        let all = (top + low) * smooth(h / (self.thick * 0.6).max(1e-6));
        let y = y + low;
        let g = if y <= 0.0 {
            0.0
        } else if y <= top + low {
            y * all / (top + low).max(1e-6)
        } else {
            all * (1.0 - (y - top - low - carry).max(0.0) / (all * 1.4).max(1e-6)).max(0.0)
        };
        let out = (-x).max(x - len).max(0.0) / len;
        uy * (-g * way * smooth(1.0 - out / 0.2))
    }
    /// 曲げると動く範囲。左、上、右、下。
    fn reach(&self) -> [f64; 4] {
        let all = self.edge.iter().chain(&self.line);
        let b = all.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
        let m = (b[2] - b[0]).max(b[3] - b[1]) * 0.25 + self.thick;
        let tall = ((self.edge[1][0] - self.line[1][0]).hypot(self.edge[1][1] - self.line[1][1])) * 1.5;
        [b[0] - m, b[1] - m - tall, b[2] + m, b[3] + m + tall]
    }
}

impl Flat {
    pub fn grid(&self) -> (usize, usize) {
        (self.xs.len().max(2) - 1, self.ys.len().max(2) - 1)
    }
    /// 動きに合わせて、細かく曲げる所だけ格子を詰める。
    pub fn weave(&mut self, cg: &Cg) {
        let base = (self.w.max(self.h) as f64 / 10.0).max(16.0);
        let mut want: Vec<([f64; 4], f64)> = vec![];
        for s in self.sways.iter().filter_map(|i| cg.sways.get(*i)) {
            let b = s.line.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
            let m = s.wide + length(&s.line) * 0.4;
            want.push(([b[0] - m, b[1] - m, b[2] + m, b[3] + m], (s.wide / 3.5).min(length(&s.line) / 7.0).max(6.0)));
        }
        for f in self.folds.iter().filter_map(|i| cg.folds.get(*i)) {
            let wide = (f.edge[2][0] - f.edge[0][0]).hypot(f.edge[2][1] - f.edge[0][1]);
            want.push((f.reach(), (wide / 24.0).min(f.thick / 3.0).max(1.5)));
        }
        let lines = |n: usize, at: i32, axis: usize| {
            let last = (n - 1) as f64;
            let (mut out, mut x) = (vec![0u32], 0.0);
            while x < last {
                let here = x + at as f64;
                let mut step = base;
                for (b, s) in &want {
                    let (from, to) = (b[axis], b[axis + 2]);
                    if here >= from - 1e-6 && here < to {
                        step = step.min(*s);
                    } else if here < from {
                        // 詰める所の始まりを、飛び越さない
                        step = step.min((from - here).max(*s));
                    }
                }
                x = (x + step.max(1.0)).round().min(last);
                out.push(x as u32);
            }
            if out.len() < 2 {
                out.push(last as u32);
            }
            out
        };
        self.xs = lines(self.w, self.at[0], 0);
        self.ys = lines(self.h, self.at[1], 1);
    }
    /// 格子の点の、絵の中での場所。
    pub fn texels(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.ys.iter().flat_map(|y| self.xs.iter().map(move |x| (*x as f64, *y as f64)))
    }
}

/// 曲げ方を先に調べておいた絵。
#[derive(Clone, Debug)]
pub struct Cloth {
    pub flat: Flat,
    base: Vec<Point>,
    /// 点、揺れの番号、どれだけ先か、強さ
    sways: Vec<(u32, u32, f64, f64)>,
    folds: Vec<(u32, u32, Vec2)>,
}
impl Cloth {
    pub fn new(flat: Flat, cg: &Cg) -> Cloth {
        let base: Vec<Point> = flat.texels().map(|(x, y)| Point::new(x + flat.at[0] as f64 + 0.5, y + flat.at[1] as f64 + 0.5)).collect();
        let (mut sways, mut folds) = (vec![], vec![]);
        for (i, s) in flat.sways.iter().filter_map(|i| Some((*i, cg.sways.get(*i)?))) {
            sways.extend(base.iter().enumerate().map(|(n, p)| (n, s.pull(*p))).filter(|(_, v)| v.1 > 0.0 && v.0 > 0.0).map(|(n, v)| (n as u32, i as u32, v.0, v.1)));
        }
        // 描いた絵を出す所は、曲げない
        for (i, f) in flat.folds.iter().filter_map(|i| Some((*i, cg.folds.get(*i)?))).filter(|f| f.1.show.is_none()) {
            folds.extend(base.iter().enumerate().map(|(n, p)| (n as u32, i as u32, f.pull(*p, flat.unders.contains(&i)))).filter(|v| v.2.hypot2() > 1e-9));
        }
        Cloth { flat, base, sways, folds }
    }
    pub fn len(&self) -> usize {
        self.base.len()
    }
    pub fn is_empty(&self) -> bool {
        self.base.is_empty()
    }
    /// 今のコマで見えるか。
    pub fn seen(&self, f: &CgFrame) -> bool {
        self.flat.shown.is_none_or(|i| f.shut.get(i).is_some_and(|v| *v > 0.45))
    }
    /// 格子の点の、画面に出す場所。
    pub fn points(&self, cg: &Cg, f: &CgFrame, lens: &Lens) -> Vec<Point> {
        let mut out = self.base.clone();
        for &(n, i, v) in &self.folds {
            out[n as usize] += v * f.shut.get(i as usize).copied().unwrap_or(0.0);
        }
        let waves: Vec<(f64, f64, Vec2)> =
            cg.sways.iter().enumerate().map(|(i, s)| (f.beat.turns(s.secs.max(0.3)) * TAU + i as f64 * 1.9, length(&s.line) * 0.085 * s.power * cg.wind, s.side())).collect();
        for &(n, i, s, k) in &self.sways {
            let (w, size, side) = waves[i as usize];
            // 風は、強くなったり弱くなったりする。先ほど遅れて、大きく動く
            let v = (w - s * 1.5).sin() + 0.32 * (2.0 * w - s * 2.4 + 1.1).sin();
            let x = v * size * s.powf(1.6) * k;
            let down = Vec2::new(side.y, -side.x);
            out[n as usize] += side * x - down * (x * x / (size.abs() * 24.0).max(1.0));
        }
        let (a, b) = lens.at(self.flat.depth);
        out.iter_mut().for_each(|p| *p = Point::new(p.x * a + b.x, p.y * a + b.y));
        out
    }
}

/// カメラの向いている所から、奥行きごとの大きさと場所を出す。
///
/// 奥の物ほど小さく動くので、絵と同じ大きさの層は、どこへ動かしても端が見えない。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    view: View,
    /// 中心からのずれと、大きさ
    off: Vec2,
    zoom: f64,
    deep: f64,
}
impl Lens {
    pub fn new(cg: &Cg, f: &CgFrame, view: View, art: [f64; 2]) -> Lens {
        let n = Point::new(view.mid[0], view.mid[1]);
        // 揺らしたり、視点を動かしたりする余裕
        let floor = if f.shake > 0.0 || cg.follow { 1.035 } else { 1.0 };
        // 端の1画素が、半分透けないようにする
        let floor = f64::max(floor, 1.0 + 4.0 / view.size[0].min(view.size[1]).max(40.0));
        let (at, zoom) = match f.cam {
            Some(c) => {
                // 縦の画面では、寄っていない間は見せたい所から離れない
                let whole = [art[0] / 2.0, art[1] / 2.0];
                let free = (n - Point::new(whole[0], whole[1])).hypot() < 1.0 && view.size[0] > art[0] * 0.9;
                let stay = if free { 0.0 } else { (2.0 - c.zoom).clamp(0.0, 1.0) };
                let to = Point::new(c.at[0], c.at[1]);
                (to + (n - to) * stay, c.zoom.clamp(1.0, Cam::MAX))
            }
            None => (n, 1.0),
        };
        let zoom = zoom.max(floor);
        let t = |k: f64, s: f64| (f.beat.turns(k) * TAU + s).sin();
        let size = view.size[0].min(view.size[1]);
        let shake = Vec2::new(t(1.3, 0.0) + 0.6 * t(0.55, 2.0), t(1.7, 1.0) + 0.6 * t(0.47, 4.0)) * (f.shake * size * 0.006);
        let off = at - n + shake + Vec2::new(f.look[0], f.look[1]) * (size * 0.05);
        let fit = |v: f64, mid: f64, size: f64, art: f64| {
            let half = size / 2.0 / zoom;
            v.clamp((half - mid).min(0.0), (art - half - mid).max(0.0))
        };
        Lens { view, off: Vec2::new(fit(off.x, n.x, view.size[0], art[0]), fit(off.y, n.y, view.size[1], art[1])), zoom, deep: cg.deep }
    }
    /// 奥行き`depth`の点を、`a * p + b`で動かす。
    pub fn at(&self, depth: f64) -> (f64, Vec2) {
        let f = (1.0 + 0.4 * depth * self.deep).clamp(0.05, 3.0);
        let z = self.zoom.powf(f);
        let (n, s) = (self.view.mid, self.view.size);
        (z, Vec2::new(s[0] / 2.0 - (n[0] + self.off.x * f) * z, s[1] / 2.0 - (n[1] + self.off.y * f) * z))
    }
}

// ---------------------------------------------------------------- 舞う物

/// 舞う物1つの、四隅と濃さ。四隅は、左上、右上、左下、右下。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flake {
    pub at: [Point; 4],
    pub alpha: f64,
}
impl Fall {
    /// 手前か奥に出す数。
    pub fn many(&self, front: bool) -> usize {
        let n = self.count.min(Self::MAX) as usize;
        match (self.place, front) {
            (Spread::Both, true) => n / 2,
            (Spread::Both, false) => n - n / 2,
            (Spread::Front, true) | (Spread::Back, false) => n,
            _ => 0,
        }
    }
    /// `i`番目の、今の姿。
    pub fn flake(&self, i: usize, front: bool, art: [f64; 2], f: &CgFrame, lens: &Lens) -> Flake {
        let key = i as u64 * 2 + front as u64 + self.kind as u64 * 1_000_003;
        let r = |n: u64| hash(key, n);
        let depth = if front { 0.15 + 0.85 * r(0) * r(0) } else { -0.75 + 0.65 * r(0) };
        let unit = art[0].min(art[1]);
        let (size, secs) = match self.kind {
            FallKind::Petal => (0.016, 11.0),
            FallKind::Snow => (0.009, 15.0),
            FallKind::Dust => (0.006, 16.0),
            FallKind::Twinkle => (0.030, 2.6),
        };
        let size = size * unit * self.size * (1.0 + 0.9 * depth) * (0.75 + 0.5 * r(1));
        let every = secs * (0.75 + 0.5 * r(2)) / (self.speed.max(0.05) * (1.0 + 0.3 * depth));
        let n = f.beat.turns(every) + r(3);
        let (u, k) = (n.fract(), f.beat.count(every, n));
        let wave = |secs: f64, s: u64| (f.beat.turns(secs) * TAU + r(s) * TAU).sin();
        let (mut x, y, turn, mut squash, alpha);
        match self.kind {
            FallKind::Petal | FallKind::Snow => {
                let d = self.drift * 1.2;
                // 横へ流れる分だけ、広く用意する
                x = -0.05 - d.max(0.0) + (1.1 + d.abs()) * hash(key, 40 + k) + d * u;
                y = -0.08 + 1.16 * u;
                let soft = if self.kind == FallKind::Petal { 1.0 } else { 0.5 };
                x += 0.022 * soft * wave(3.1 + 1.5 * r(5), 6);
                turn = if self.kind == FallKind::Petal { TAU * (r(7) + u * (1.0 + 2.0 * r(8)) * if r(9) < 0.5 { 1.0 } else { -1.0 }) } else { 0.0 };
                squash = if self.kind == FallKind::Petal { 0.25 + 0.75 * wave(1.9 + r(10), 11).abs() } else { 1.0 };
                alpha = if self.kind == FallKind::Petal { 0.95 } else { 0.9 };
            }
            FallKind::Dust => {
                let way = TAU * r(12);
                x = -0.02 + 1.04 * hash(key, 40 + k) + (0.05 * way.cos() + self.drift * 0.4) * (u - 0.5);
                y = -0.02 + 1.04 * hash(key, 90 + k) + (0.05 * way.sin() - 0.06) * (u - 0.5);
                (turn, squash) = (0.0, 1.0);
                alpha = smooth(u / 0.25) * smooth((1.0 - u) / 0.25) * (0.55 + 0.35 * wave(1.3 + r(13), 14));
            }
            FallKind::Twinkle => {
                x = hash(key, 40 + k);
                y = hash(key, 90 + k);
                turn = 0.0;
                squash = 1.0;
                alpha = (u * TAU / 2.0).sin().powi(3);
            }
        }
        let grow = if self.kind == FallKind::Twinkle { 0.5 + 0.5 * alpha } else { 1.0 };
        squash *= grow;
        let (a, b) = lens.at(depth);
        let c = Point::new(x * art[0] * a + b.x, y * art[1] * a + b.y);
        let (ux, uy) = (Vec2::from_angle(turn) * (size * a * grow), Vec2::from_angle(turn + TAU / 4.0) * (size * a * squash));
        Flake { at: [c - ux - uy, c + ux - uy, c - ux + uy, c + ux + uy], alpha: alpha.clamp(0.0, 1.0) }
    }
}

// ---------------------------------------------------------------- ゲームの中での進み方

/// 切り替えた時に、なめらかにつなぐ秒
const LINK: f64 = 0.9;

/// ゲームから言われた通りに進める係。
pub struct Player {
    pub cg: Cg,
    t: f64,
    shot: Option<usize>,
    /// 今のカメラになってからの秒
    gone: f64,
    /// 前のカメラの最後と、残りの秒
    last: Option<(Cam, f64)>,
    now: Option<Cam>,
    look: [[f64; 2]; 2],
    /// 人ごとの声と、口の開きと、話している度合い
    talk: BTreeMap<u32, (Talk, f64, f64)>,
    fade: Vec<(f64, f64)>,
    calm: bool,
}
impl Player {
    pub fn new(cg: Cg) -> Player {
        let (shot, fade) = ((!cg.shots.is_empty()).then_some(0), vec![(1.0, 1.0); cg.falls.len()]);
        Player { cg, t: 0.0, shot, gone: 0.0, last: None, now: None, look: [[0.0; 2]; 2], talk: BTreeMap::new(), fade, calm: false }
    }
    /// 設定を差し替える。動きは続ける。
    pub fn revise(&mut self, cg: Cg) {
        self.shot = self.shot.filter(|i| *i < cg.shots.len()).or((!cg.shots.is_empty()).then_some(0));
        self.fade.resize(cg.falls.len(), (1.0, 1.0));
        self.cg = cg;
    }
    /// カメラの動きを始める。同じ物を呼ぶと、始めからやり直す。
    pub fn shot(&mut self, i: usize) -> bool {
        if i >= self.cg.shots.len() {
            return false;
        }
        self.last = self.now.map(|c| (c, LINK));
        (self.shot, self.gone) = (Some(i), 0.0);
        true
    }
    /// 今のカメラ。1回だけの物が終わっていれば、2つ目が`true`。
    pub fn now(&self) -> Option<(usize, bool)> {
        let i = self.shot?;
        let s = self.cg.shots.get(i)?;
        Some((i, !s.looped && (self.calm || self.gone >= s.secs)))
    }
    pub fn look(&mut self, to: Option<[f64; 2]>) {
        self.look[1] = to.map_or([0.0; 2], |v| v.map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }));
    }
    /// `who`番目の人が話す。0なら全員。
    pub fn talk(&mut self, who: u32, t: Talk) {
        let all: Vec<u32> = self.cg.folds.iter().filter(|f| f.kind == FoldKind::Mouth && (who == 0 || f.who == who)).map(|f| f.who).collect();
        all.into_iter().for_each(|w| self.talk.entry(w).or_insert((Talk::Off, 0.0, 0.0)).0 = t);
    }
    /// 舞う物を出すか。
    pub fn fall(&mut self, i: usize, on: bool) {
        if let Some(f) = self.fade.get_mut(i) {
            f.1 = on as u8 as f64;
        }
    }
    pub fn calm(&mut self, on: bool) {
        self.calm = on;
    }
    /// `dt`秒進める。
    pub fn step(&mut self, dt: f64) -> CgFrame {
        let dt = if dt.is_finite() { dt.clamp(0.0, 1.0) } else { 0.0 };
        if !self.calm {
            self.t += dt;
            self.gone += dt;
        }
        let near = |from: &mut f64, to: f64, secs: f64| {
            *from += (to - *from) * (1.0 - (-dt / secs).exp());
            // 着いたら止める。描き直しも止まる
            if (to - *from).abs() < 1e-3 {
                *from = to;
            }
        };
        let to = if self.calm { [0.0; 2] } else { self.look[1] };
        (0..2).for_each(|i| near(&mut self.look[0][i], to[i], 0.35));
        for f in &mut self.fade {
            f.0 += (f.1 - f.0).clamp(-dt / 1.2, dt / 1.2);
        }
        for (v, mouth, on) in self.talk.values_mut() {
            let to = match v {
                Talk::Off => 0.0,
                // 音節ごとに、開き方を変える
                Talk::Auto => {
                    let n = self.t / 0.13;
                    let (a, b) = (hash(n as u64, 3), hash(n as u64 + 1, 3));
                    (a + (b - a) * smooth(n.fract())) * 1.15 - 0.1
                }
                Talk::Level(l) => *l,
            };
            near(mouth, to.clamp(0.0, 1.0), 0.035);
            near(on, (*v != Talk::Off) as u8 as f64, 0.06);
        }
        let mut f = self.cg.frame(self.shot, self.gone, None);
        if self.calm {
            // 動きを減らす時は、1回だけの動きは終わりの所で、ほかは真ん中で止める
            f.cam = self.shot.and_then(|i| self.cg.shots.get(i)).map(|s| s.cam(if s.looped { s.secs / 2.0 } else { s.secs }));
            (f.shake, self.last) = (0.0, None);
        }
        f.beat.t = self.t;
        if let (Some((from, left)), Some(to)) = (self.last, f.cam) {
            f.cam = Some(from.mix(to, smooth(1.0 - left / LINK)));
            self.last = Some((from, left - dt)).filter(|l| l.1 > 0.0);
        }
        self.now = f.cam;
        f.look = self.look[0];
        for (s, x) in f.shut.iter_mut().zip(&self.cg.folds) {
            *s = match x.kind {
                FoldKind::Eye if self.calm => 0.0,
                FoldKind::Eye => blink(f.beat, x.who),
                FoldKind::Mouth => self.talk.get(&x.who).map_or(0.0, |(_, v, on)| match x.show {
                    Some(_) => *v,
                    // 開いて描いた口を、声に合わせて閉じる
                    None if *on < 0.01 => 0.0,
                    None => (1.0 - v) * 0.94 * on,
                }),
            };
        }
        f.fade = self.fade.iter().map(|f| smooth(f.0)).collect();
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ART: [f64; 2] = [1600.0, 900.0];
    fn eye() -> Fold {
        Fold {
            kind: FoldKind::Eye,
            who: 1,
            layers: vec![1],
            edge: [[400.0, 300.0], [440.0, 270.0], [480.0, 310.0]],
            line: [[402.0, 306.0], [442.0, 322.0], [478.0, 314.0]],
            thick: 8.0,
            show: None,
        }
    }
    fn cg() -> Cg {
        let hair = Sway { name: "髪".into(), layers: vec![1], line: vec![[600.0, 200.0], [610.0, 320.0], [590.0, 450.0]], wide: 60.0, power: 1.0, secs: 2.8 };
        let mut c = Cg { folds: vec![eye()], sways: vec![hair], falls: FallKind::ALL.map(Fall::new).into(), ..Default::default() };
        c.shots = shots(ART, c.focus(ART));
        c
    }
    fn flat(depth: f64) -> Flat {
        let mut f = Flat { layer: 1, w: 1600, h: 900, depth, sways: vec![0], folds: vec![0], ..Default::default() };
        f.weave(&cg());
        f
    }

    /// どのカメラでも、どの画面の形でも、絵の端が見えない。
    #[test]
    fn the_edge_of_the_picture_is_never_seen() {
        let c = cg();
        for (i, s) in c.shots.iter().enumerate() {
            for aspect in [0.42, 0.75, 1.0, 1.33, 1.78, 2.4] {
                let view = c.view(aspect, ART);
                assert!((view.size[0] / view.size[1] - aspect).abs() < 1e-6);
                for n in 0..=12 {
                    let mut f = c.frame(Some(i), s.whole() * n as f64 / 12.0, None);
                    f.look = [[-1.0, 1.0], [1.0, -1.0], [0.0, 0.0]][n % 3];
                    for depth in [-1.0, -0.5, 0.0] {
                        let (a, b) = Lens::new(&c, &f, view, ART).at(depth);
                        assert!(b.x <= 1e-6 && b.y <= 1e-6, "{} {aspect} {depth} {b:?}", s.name);
                        assert!(ART[0] * a + b.x >= view.size[0] - 1e-6 && ART[1] * a + b.y >= view.size[1] - 1e-6, "{} {aspect} {depth}", s.name);
                    }
                }
            }
        }
    }

    /// 動かさなければ、描いた絵のまま重なる。手前ほど、カメラに合わせて大きく動く。
    #[test]
    fn nearer_layers_move_more() {
        let mut c = cg();
        c.follow = false;
        let view = c.view(16.0 / 9.0, ART);
        let still = CgFrame::default();
        for d in [-1.0, 0.0, 1.0] {
            let (a, b) = Lens::new(&c, &still, view, ART).at(d);
            // 端が透けないための、ごくわずかな拡大だけを認める。真ん中は動かない
            let spare = (1.0 + 4.0 / ART[1]).powf(1.4);
            assert!((1.0..=spare + 1e-9).contains(&a), "{a}");
            assert!((800.0 * a + b.x - 800.0).abs() < 1e-6 && (450.0 * a + b.y - 450.0).abs() < 1e-6, "{b:?}");
        }
        let moved = |d: f64| {
            let at = |x: f64| Lens::new(&c, &CgFrame { cam: Some(Cam { at: [x, 450.0], zoom: 1.5 }), ..Default::default() }, view, ART).at(d);
            let (p, q) = (at(700.0), at(900.0));
            (800.0 * p.0 + p.1.x) - (800.0 * q.0 + q.1.x)
        };
        assert!(moved(-1.0) * 1.3 < moved(0.0) && moved(0.0) * 1.3 < moved(1.0));
    }

    /// どんな大きさの絵でも、見せる範囲が決まり、絵の中に収まる。
    #[test]
    fn any_size_of_picture_has_a_view() {
        let c = cg();
        for w in (1..4000).step_by(7) {
            for h in [1, 3, 90, 333, 720, 900, 1081, 1440, 2999] {
                let art = [w as f64, h as f64];
                for i in 0..3 {
                    let [x, y, a, b] = c.wanted(i, art);
                    assert!(x >= 0.0 && y >= 0.0 && x + a <= art[0] + 1e-6 && y + b <= art[1] + 1e-6, "{art:?} {i}");
                    c.view(SHAPES[i], art);
                }
            }
        }
    }

    /// 縦の画面でも、見せたい所が全部入る。
    #[test]
    fn what_to_show_fits_every_screen() {
        let mut c = cg();
        c.views[2] = Some([300.0, 50.0, 380.0, 820.0]);
        for aspect in [0.45, 0.5, 0.6] {
            let v = c.view(aspect, ART);
            let [x, y, w, h] = c.views[2].unwrap();
            assert!(v.mid[0] - v.size[0] / 2.0 <= x + 1.0 && v.mid[0] + v.size[0] / 2.0 >= x + w - 1.0, "{aspect} {v:?}");
            if v.size[1] < 899.0 {
                assert!(v.mid[1] - v.size[1] / 2.0 <= y + 1.0 && v.mid[1] + v.size[1] / 2.0 >= y + h - 1.0);
            }
        }
    }

    /// 閉じた目は、閉じる線の上に集まる。肌は裏返らず、離れた所は動かない。
    #[test]
    fn a_slanted_eye_closes_on_the_drawn_line() {
        let e = eye();
        let mid = Point::new(441.0, 270.5);
        let to = mid + e.pull(mid, false);
        assert!((to.y - 322.0).abs() < 5.0, "{to:?}");
        for under in [false, true] {
            let mut last = f64::MIN;
            for y in 150..400 {
                let p = Point::new(440.0, y as f64);
                let q = p + e.pull(p, under);
                assert!(q.y >= last - 1e-6, "裏返った {y}");
                last = q.y;
            }
        }
        for p in [(440.0, 360.0), (440.0, 120.0), (520.0, 300.0), (360.0, 300.0)] {
            assert!(e.pull(Point::new(p.0, p.1), false).hypot() < 1e-6, "{p:?}");
        }
    }

    /// 根元は動かず、先ほど動く。なぞった線から離れた所は動かない。
    #[test]
    fn a_traced_lock_swings_from_its_root() {
        let c = cg();
        let cloth = Cloth::new(flat(0.0), &c);
        let view = c.view(16.0 / 9.0, ART);
        let most = |x: f64, y: f64| {
            let n = cloth.base.iter().enumerate().min_by(|a, b| a.1.distance(Point::new(x, y)).total_cmp(&b.1.distance(Point::new(x, y)))).unwrap().0;
            let lens = Lens::new(&Cg { follow: false, ..c.clone() }, &CgFrame::default(), view, ART);
            let (a, b) = lens.at(0.0);
            let rest = Point::new(cloth.base[n].x * a + b.x, cloth.base[n].y * a + b.y);
            (0..40).map(|t| cloth.points(&c, &c.frame(None, t as f64 * 0.1, None), &lens)[n].distance(rest)).fold(0.0, f64::max)
        };
        assert!(most(600.0, 200.0) < 1.5);
        assert!(most(590.0, 445.0) > 15.0, "{}", most(590.0, 445.0));
        assert!(most(1200.0, 450.0) < 1e-9);
    }

    /// 細かい所だけ格子を詰めるので、点の数は増えすぎない。
    #[test]
    fn the_net_is_fine_only_where_needed() {
        let f = flat(0.0);
        assert_eq!((f.xs[0], *f.xs.last().unwrap(), *f.ys.last().unwrap()), (0, 1599, 899));
        assert!(f.xs.windows(2).all(|w| w[0] < w[1]) && f.ys.windows(2).all(|w| w[0] < w[1]));
        let near: Vec<u32> = f.xs.windows(2).filter(|w| w[0] >= 400 && w[1] <= 480).map(|w| w[1] - w[0]).collect();
        assert!(near.len() >= 10 && near.iter().all(|s| *s <= 7), "{near:?}");
        assert!(f.xs.len() * f.ys.len() < 10000, "{}", f.xs.len() * f.ys.len());
    }

    /// くり返す書き出しは、最初と最後がつながる。
    #[test]
    fn a_loop_ends_where_it_began() {
        let c = cg();
        let view = c.view(16.0 / 9.0, ART);
        let cloth = Cloth::new(flat(0.0), &c);
        let s = c.shots.iter().position(|s| s.looped).unwrap();
        let all = c.shots[s].whole();
        let at = |t: f64| {
            let f = c.frame(Some(s), t, Some(all));
            let lens = Lens::new(&c, &f, view, ART);
            let mut out: Vec<Point> = cloth.points(&c, &f, &lens);
            let mut pale = vec![];
            for (fall, front) in c.falls.iter().flat_map(|f| [(f, true), (f, false)]) {
                for i in 0..fall.many(front) {
                    let k = fall.flake(i, front, ART, &f, &lens);
                    // 見えない所で先頭に戻る物は、場所を問わない
                    let seen = k.alpha > 0.02 && k.at.iter().all(|p| p.y > 0.0 && p.y < view.size[1]);
                    out.extend(k.at.map(|p| if seen { p } else { Point::ZERO }));
                    pale.push(if seen { k.alpha } else { 0.0 });
                }
            }
            (out, pale, f.shut)
        };
        let (a, b) = (at(0.0), at(all - 1e-7));
        let worst = a.0.iter().zip(&b.0).map(|(p, q)| p.distance(*q)).fold(0.0, f64::max);
        assert!(worst < 0.01, "{worst}");
        assert!(a.1.iter().zip(&b.1).chain(a.2.iter().zip(&b.2)).all(|(x, y)| (x - y).abs() < 1e-3));
    }

    /// 場面を切り替えても、カメラは飛ばない。話せば口が動き、「動きを減らす」では止まる。
    #[test]
    fn a_game_can_steer_it() {
        let mut c = cg();
        c.folds.push(Fold { kind: FoldKind::Mouth, who: 2, ..eye() });
        let mut p = Player::new(c);
        let mut last = p.step(1.0 / 30.0).cam.unwrap();
        let mut blinks = 0;
        for n in 0..1200 {
            if n % 100 == 50 {
                assert!(p.shot(n / 100 % 4));
            }
            let f = p.step(1.0 / 30.0);
            let now = f.cam.unwrap();
            assert!((now.at[0] - last.at[0]).hypot(now.at[1] - last.at[1]) < 60.0 && (now.zoom - last.zoom).abs() < 0.12, "{n}");
            last = now;
            blinks += (f.shut[0] > 0.9) as usize;
            assert_eq!(f.shut[1], 0.0);
        }
        assert!(blinks > 8, "{blinks}");
        p.talk(2, Talk::Auto);
        let mouth: Vec<f64> = (0..60).map(|_| p.step(1.0 / 30.0).shut[1]).collect();
        assert!(mouth.iter().any(|v| *v > 0.6) && mouth[20..].iter().any(|v| *v < 0.5), "{mouth:?}");
        p.fall(0, false);
        (0..60).for_each(|_| drop(p.step(1.0 / 30.0)));
        assert_eq!(p.step(0.03).fade[0], 0.0);
        p.calm(true);
        (0..90).for_each(|_| drop(p.step(1.0 / 30.0)));
        let a = p.step(1.0 / 30.0);
        assert_eq!(CgFrame { look: a.look, ..p.step(1.0) }, a);
        assert!(!p.shot(99));
    }
}
