//! 動く立ち絵。パーツの役割、姿勢、動き、揺れの計算。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Document, Id, Layer};

/// 動かす範囲。要るパーツが変わる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goal {
    /// 顔だけ
    Face,
    /// 体も
    #[default]
    Bust,
}

/// どのくらい要るパーツか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// ないと動かせない
    Must,
    /// あると、ずっと良くなる
    Good,
    /// あれば使う
    Free,
}

macro_rules! roles {
    ($($id:ident $group:literal $name:literal $hint:literal)*) => {
        /// パーツの役割。絵のどこかで、動き方が決まる。
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Role { $($id),* }
        impl Role {
            /// 絵の上にある順ではなく、案内に出す順
            pub const ALL: &[Role] = &[$(Role::$id),*];
            pub fn name(self) -> &'static str {
                match self { $(Role::$id => $name),* }
            }
            pub fn group(self) -> &'static str {
                match self { $(Role::$id => $group),* }
            }
            /// sai2で描く時の手引き
            pub fn hint(self) -> &'static str {
                match self { $(Role::$id => $hint),* }
            }
        }
    };
}
roles! {
    Face "顔" "顔（輪郭）" "目や口を消した、のっぺらぼうの顔。前髪で隠れるおでこも描く"
    White "顔" "白目" "白目だけ。瞳の下も塗りつぶす。両目を1枚に描いてよい"
    Iris "顔" "瞳" "黒目とハイライト。まぶたで隠れる上の方も、丸く描く。白目にクリッピングするときれいに動く"
    Lash "顔" "上まつ毛" "上のまつ毛とまぶたの線。まばたきで下がる"
    Eye "顔" "目（まとめて1枚）" "目を分けない時だけ使う。まばたきで縦につぶれる"
    EyeShut "顔" "閉じた目" "目を閉じた時の線。ふだんは隠しておいてよい。なければ、開いた目をつぶして閉じる"
    Brow "顔" "眉" "両方の眉。前髪で隠れる所も描く"
    Nose "顔" "鼻" "鼻の線や影"
    Mouth "顔" "閉じた口" "ふだんの口"
    MouthOpen "顔" "開いた口" "大きく開けた口。ふだんは隠しておいてよい。話す動きに使う"
    Mark "顔" "頬・顔の模様" "頬の赤み、下まつ毛、ほくろ、涙など、顔に付いて動く物"
    Glasses "顔" "めがね" "顔より少し手前で動く"
    HairFront "髪" "前髪" "前髪だけ。下のおでこと眉は、別に描いておく"
    HairSide "髪" "横髪" "顔の横に垂れる髪。根元は前髪の下まで描く"
    HairBack "髪" "後ろ髪" "頭の後ろの髪。顔や首で隠れる所も塗りつぶす"
    HairPin "髪" "髪飾り・帽子" "頭に付いて動く物"
    Ear "髪" "耳" "髪で隠れる所も描く"
    Neck "体" "首" "首だけ。あごの下に隠れる所まで、上に長めに描く"
    Body "体" "体・服" "胴と服。首や腕で隠れる所も描く"
    Arm "体" "腕" "腕と手。左右は場所で見分ける。肩の付け根は、体に隠れる所まで描く"
    Swing "体" "揺れる飾り" "リボン、ネクタイ、マント、しっぽなど"
    Still "ほか" "動かさない" "背景など"
}

impl Role {
    pub fn need(self, goal: Goal) -> Need {
        match self {
            Role::Face => Need::Must,
            Role::White | Role::Iris | Role::Lash | Role::Mouth | Role::HairFront | Role::HairBack => Need::Good,
            Role::MouthOpen | Role::Brow => Need::Good,
            Role::Neck | Role::Body if goal == Goal::Bust => Need::Good,
            _ => Need::Free,
        }
    }
    /// 顔の向きに付いて動く物か
    pub fn on_head(self) -> bool {
        !matches!(self, Role::Neck | Role::Body | Role::Arm | Role::Swing | Role::Still)
    }
    /// ふだんは隠してあっても、動きの中で見せる物か
    pub fn hides(self) -> bool {
        matches!(self, Role::EyeShut | Role::MouthOpen | Role::Mouth)
    }

    /// レイヤーの名前から当てる。
    pub fn guess(name: &str) -> Option<Role> {
        let n: String = name.trim_start_matches(['*', '!']).to_lowercase().chars().filter(|c| !c.is_whitespace() && !matches!(c, '_' | '-' | '・')).collect();
        let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
        let eye = has(&["目", "眼", "瞼", "まぶた", "eye"]);
        // 上から順に、当てはまった物に決める。まぎらわしい名前ほど先に調べる
        Some(match () {
            _ if has(&["背景", "background", "動かさない"]) || n == "bg" => Role::Still,
            _ if has(&["揺れる", "首飾", "ネックレス", "ネクタイ", "マント", "しっぽ", "尻尾", "スカート", "マフラー", "tail", "necktie", "skirt", "cape"]) => {
                Role::Swing
            }
            _ if has(&["めがね", "眼鏡", "メガネ", "glasses"]) => Role::Glasses,
            _ if has(&["髪飾", "ヘアピン", "帽子", "カチューシャ", "ピアス", "イヤリング", "耳飾", "ヘッド", "hat", "hairpin"]) => Role::HairPin,
            _ if has(&["下まつ", "下睫", "頬", "ほほ", "ほお", "チーク", "涙", "照れ", "ほくろ", "模様", "blush", "cheek", "汗"]) => Role::Mark,
            _ if eye && has(&["閉", "close", "shut", "つぶ", "つむ"]) => Role::EyeShut,
            _ if has(&["まつげ", "まつ毛", "睫", "lash", "アイライン", "二重", "まぶた", "瞼"]) => Role::Lash,
            _ if has(&["眉", "まゆ", "brow"]) => Role::Brow,
            _ if has(&["白目", "しろめ", "eyewhite", "sclera"]) => Role::White,
            _ if has(&["瞳", "黒目", "ひとみ", "虹彩", "iris", "pupil", "eyeball", "目の光", "目ハイライト"]) => Role::Iris,
            _ if has(&["口", "くち", "mouth", "歯", "舌", "唇"]) => {
                if has(&["開", "open", "歯", "舌", "口の中", "口中", "口あ", "口a"]) {
                    Role::MouthOpen
                } else {
                    Role::Mouth
                }
            }
            _ if has(&["鼻", "はな", "nose"]) => Role::Nose,
            _ if has(&["横髪", "もみあげ", "サイド", "触角", "sidehair", "hairside"]) => Role::HairSide,
            _ if has(&["後ろ髪", "後髪", "うしろ髪", "後ろの髪", "ツインテ", "ポニテ", "ポニーテ", "三つ編み", "backhair", "hairback"]) => {
                Role::HairBack
            }
            _ if has(&["前髪", "まえがみ", "髪", "アホ毛", "bang", "hair"]) => Role::HairFront,
            _ if has(&["リボン", "ribbon"]) => Role::Swing,
            _ if has(&["手首", "腕", "手", "袖", "arm", "hand", "sleeve"]) => Role::Arm,
            _ if has(&["首", "neck"]) => Role::Neck,
            _ if has(&["耳"]) || n == "ear" || n == "ears" => Role::Ear,
            _ if has(&["顔", "輪郭", "face", "おでこ"]) => Role::Face,
            _ if eye => Role::Eye,
            _ if has(&["体", "身体", "からだ", "胴", "服", "胸", "body", "肩", "上半身", "衣装"]) => Role::Body,
            _ => return None,
        })
    }
}

macro_rules! dials {
    ($($id:ident $field:ident $name:literal $low:literal $high:literal $rest:literal)*) => {
        /// 姿勢を決めるつまみ。
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Dial { $($id),* }
        impl Dial {
            pub const ALL: &[Dial] = &[$(Dial::$id),*];
            pub fn name(self) -> &'static str {
                match self { $(Dial::$id => $name),* }
            }
            pub fn range(self) -> (f64, f64) {
                match self { $(Dial::$id => ($low, $high)),* }
            }
            pub fn rest(self) -> f64 {
                match self { $(Dial::$id => $rest),* }
            }
        }
        /// 一瞬の姿勢。
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Pose { $(pub $field: f64),* }
        impl Default for Pose {
            fn default() -> Self {
                Pose { $($field: $rest),* }
            }
        }
        impl Pose {
            pub fn get(&self, d: Dial) -> f64 {
                match d { $(Dial::$id => self.$field),* }
            }
            pub fn set(&mut self, d: Dial, v: f64) {
                let (a, b) = d.range();
                let v = v.clamp(a, b);
                match d { $(Dial::$id => self.$field = v),* }
            }
        }
    };
}
dials! {
    Turn turn "顔の向き（左右）" -1.0 1.0 0.0
    Nod nod "顔の向き（上下）" -1.0 1.0 0.0
    Tilt tilt "首のかしげ" -1.0 1.0 0.0
    Lean lean "体を傾ける" -1.0 1.0 0.0
    Jump jump "体の上下" -1.0 1.0 0.0
    Eyes eyes "目を開く" 0.0 1.0 1.0
    LookX look_x "視線（左右）" -1.0 1.0 0.0
    LookY look_y "視線（上下）" -1.0 1.0 0.0
    Brow brow "眉の上下" -1.0 1.0 0.0
    Mouth mouth "口を開く" 0.0 1.0 0.0
    ArmL arm_l "左側の腕" -1.0 1.0 0.0
    ArmR arm_r "右側の腕" -1.0 1.0 0.0
}

impl Pose {
    pub fn mix(&self, to: &Pose, k: f64) -> Pose {
        let mut p = *self;
        Dial::ALL.iter().for_each(|&d| p.set(d, self.get(d) + (to.get(d) - self.get(d)) * k));
        p
    }
}

/// 動きの中の、決めた姿勢。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// 始まりからの秒
    pub at: f64,
    pub pose: Pose,
}

/// 1つの動き。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Take {
    pub name: String,
    pub secs: f64,
    /// 終わりと始まりをつないで、くり返す
    pub looped: bool,
    /// 時刻の順に並ぶ
    pub keys: Vec<Key>,
    /// まばたきを自動で足す
    #[serde(default = "yes")]
    pub blink: bool,
}
fn yes() -> bool {
    true
}

impl Take {
    pub const MIN: f64 = 0.5;
    pub const MAX: f64 = 20.0;

    /// 時刻`t`の姿勢。姿勢と姿勢の間は、ゆっくり始まってゆっくり止まる。
    pub fn pose(&self, t: f64) -> Pose {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else { return Pose::default() };
        let t = if self.looped { t.rem_euclid(self.secs.max(1e-3)) } else { t };
        let ease = |a: &Key, b: &Key, t: f64| {
            let k = ((t - a.at) / (b.at - a.at).max(1e-6)).clamp(0.0, 1.0);
            a.pose.mix(&b.pose, k * k * (3.0 - 2.0 * k))
        };
        if let Some(w) = self.keys.windows(2).find(|w| t >= w[0].at && t < w[1].at) {
            return ease(&w[0], &w[1], t);
        }
        if !self.looped {
            return if t < first.at { first.pose } else { last.pose };
        }
        // 最後の姿勢から、次の回の最初の姿勢へ
        let t = if t < first.at { t + self.secs } else { t };
        ease(last, &Key { at: first.at + self.secs, ..*first }, t)
    }
    /// `t`の近くの姿勢を置き換えるか、新しく足す。何番目かを返す。
    pub fn put(&mut self, t: f64, pose: Pose) -> usize {
        let t = t.clamp(0.0, self.secs);
        if let Some(i) = self.keys.iter().position(|k| (k.at - t).abs() < 0.04) {
            self.keys[i].pose = pose;
            return i;
        }
        let i = self.keys.iter().take_while(|k| k.at < t).count();
        self.keys.insert(i, Key { at: t, pose });
        i
    }
    /// 長さを変える。姿勢の間隔も一緒に伸び縮みする。
    pub fn stretch(&mut self, secs: f64) {
        let k = secs / self.secs;
        self.keys.iter_mut().for_each(|x| x.at *= k);
        self.secs = secs;
    }

    /// 自動のまばたき。1で開いている。
    pub fn lid(&self, t: f64) -> f64 {
        if !self.blink || self.secs < 1.5 {
            return 1.0;
        }
        let at = [0.42, 0.86];
        let n = if self.secs >= 5.0 { 2 } else { 1 };
        at[..n].iter().map(|k| k * self.secs).fold(1.0, |e, c| {
            let d = t - c;
            // 閉じる方が速い
            let v = if d < 0.0 { -d / 0.08 } else { (d - 0.05) / 0.14 };
            e.min(v.clamp(0.0, 1.0))
        })
    }

    /// 動きの全部のコマ。くり返す動きは、揺れも最初と最後がつながる。
    pub fn frames(&self, fps: f64, tune: &Tune) -> Vec<Frame> {
        let secs = self.secs.max(0.05);
        let n = ((secs * fps).round() as usize).max(1);
        let dt = secs / n as f64;
        // 息と風は、ちょうど何回かで始まりに戻る
        let breaths = (secs / 3.4).round().max(1.0);
        let waves = (secs / 2.6).round().max(1.0);
        let at = |t: f64| {
            let mut p = self.pose(t);
            p.eyes = p.eyes.min(self.lid(t));
            (p, t / secs * breaths, t / secs * waves)
        };
        let mut sim = Sim::new(&self.pose(0.0), tune);
        if self.looped {
            // 揺れが落ち着くまで、先に何回か動かしておく
            let warm = (6.0 / secs).ceil().max(2.0) as usize * n;
            for i in 0..warm {
                let (p, b, w) = at((i % n) as f64 * dt);
                sim.step(dt, &p, b, w, tune);
            }
        }
        (0..n)
            .map(|i| {
                let (p, b, w) = at(i as f64 * dt);
                sim.step(dt, &p, b, w, tune)
            })
            .collect()
    }
}

/// 自動の動きの強さ。どれも1がふつう。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tune {
    /// 髪や飾りの揺れ
    pub sway: f64,
    /// 風
    pub wind: f64,
    pub breath: f64,
    /// 顔や体の動きの大きさ
    pub size: f64,
}
impl Default for Tune {
    fn default() -> Self {
        Tune { sway: 1.0, wind: 0.5, breath: 1.0, size: 1.0 }
    }
}

/// 動きの中心。自動で決めた場所を、手で直せる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Joint {
    Neck,
    ArmL,
    ArmR,
}
impl Joint {
    pub const ALL: [Joint; 3] = [Joint::Neck, Joint::ArmL, Joint::ArmR];
    pub fn name(self) -> &'static str {
        match self {
            Joint::Neck => "首の付け根",
            Joint::ArmL => "左側の肩",
            Joint::ArmR => "右側の肩",
        }
    }
}

/// 画面に付ける、動く立ち絵の設定。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    pub goal: Goal,
    pub tune: Tune,
    /// 自分で作った動き
    pub takes: Vec<Take>,
    /// 手で直した中心。画面の座標
    pub joints: BTreeMap<Joint, [f64; 2]>,
    /// 「この絵にはない」と決めたパーツ
    pub skip: Vec<Role>,
}

/// 1コマ分の、計算し終えた動き。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub pose: Pose,
    /// 息の深さ。0〜1
    pub breath: f64,
    /// 遅れて付いてくる量。軽い髪、中くらい、重い髪、体の飾り
    pub lag: [f64; 4],
    /// 風の、何回目か
    pub wave: f64,
    pub wind: f64,
}

/// 揺れの計算。ばねでつないだおもりのように、頭の動きに遅れて付いてくる。
#[derive(Clone, Copy, Debug)]
pub struct Sim {
    /// 位置と速さ
    at: [[f64; 2]; 4],
}
impl Sim {
    /// 1秒あたりの揺れの速さ（角速度）
    const RATE: [f64; 4] = [13.0, 9.5, 7.0, 9.0];

    fn goals(p: &Pose) -> [f64; 4] {
        let head = p.turn * 0.55 + p.tilt * 0.75 + p.lean * 0.8;
        let body = p.lean + p.turn * 0.15;
        [head, head, head, body]
    }
    fn posed(p: &Pose, tune: &Tune) -> Pose {
        let mut p = *p;
        for d in [Dial::Turn, Dial::Nod, Dial::Tilt, Dial::Lean, Dial::Jump, Dial::ArmL, Dial::ArmR] {
            p.set(d, p.get(d) * tune.size);
        }
        p
    }
    pub fn new(p: &Pose, tune: &Tune) -> Self {
        Sim { at: Self::goals(&Self::posed(p, tune)).map(|v| [v, 0.0]) }
    }
    /// `dt`秒進める。`breath`と`wave`は、息と風が何回目か。
    pub fn step(&mut self, dt: f64, pose: &Pose, breath: f64, wave: f64, tune: &Tune) -> Frame {
        let pose = Self::posed(pose, tune);
        let goals = Self::goals(&pose);
        let n = (dt * 240.0).ceil().clamp(1.0, 240.0) as usize;
        let h = (dt / n as f64).min(1.0 / 120.0);
        for ((x, goal), w) in self.at.iter_mut().zip(goals).zip(Self::RATE) {
            for _ in 0..n {
                x[1] += ((goal - x[0]) * w * w - x[1] * w * 0.5) * h;
                x[0] += x[1] * h;
            }
        }
        let mut lag = [0.0; 4];
        lag.iter_mut().zip(self.at).zip(goals).for_each(|((l, x), g)| *l = ((x[0] - g) * tune.sway).clamp(-1.6, 1.6));
        let b = 0.5 - 0.5 * (breath * std::f64::consts::TAU).cos();
        Frame { pose, breath: b * tune.breath, lag, wave: wave.fract(), wind: tune.wind }
    }
}

/// 用意してある動き。
pub fn presets() -> Vec<Take> {
    let p = Pose::default();
    let take = |name: &str, secs: f64, looped: bool, blink: bool, keys: &[(f64, Pose)]| Take {
        name: name.into(),
        secs,
        looped,
        blink,
        keys: keys.iter().map(|&(at, pose)| Key { at, pose }).collect(),
    };
    let talk: Vec<(f64, Pose)> = [0.0, 0.9, 0.25, 0.75, 0.1, 1.0, 0.4, 0.8, 0.0, 0.7, 0.2, 0.9, 0.5, 0.0, 0.0, 0.8, 0.3, 0.9, 0.1, 0.0]
        .iter()
        .enumerate()
        .map(|(i, m)| (i as f64 * 0.15, Pose { mouth: *m, nod: (i as f64 * 0.66).sin() * 0.16, tilt: (i as f64 * 0.33).sin() * 0.18, brow: 0.15, ..p }))
        .collect();
    vec![
        take("待機", 6.0, true, true, &[(0.0, Pose { tilt: -0.10, turn: -0.08, ..p }), (3.0, Pose { tilt: 0.10, turn: 0.10, nod: 0.06, ..p })]),
        take("話す", 3.0, true, true, &talk),
        take("うなずく", 1.6, false, false, &[(0.0, p), (0.3, Pose { nod: 0.15, ..p }), (0.6, Pose { nod: -0.85, eyes: 0.35, ..p }), (0.95, Pose { nod: 0.1, ..p }), (1.6, p)]),
        take(
            "首を横に振る",
            2.0,
            false,
            false,
            &[
                (0.0, p),
                (0.3, Pose { turn: -0.75, eyes: 0.6, brow: -0.3, ..p }),
                (0.7, Pose { turn: 0.75, eyes: 0.5, brow: -0.3, ..p }),
                (1.1, Pose { turn: -0.55, eyes: 0.6, brow: -0.2, ..p }),
                (1.5, Pose { turn: 0.25, ..p }),
                (2.0, p),
            ],
        ),
        take(
            "首をかしげる",
            2.6,
            false,
            true,
            &[(0.0, p), (0.5, Pose { tilt: 0.85, turn: 0.2, brow: 0.5, look_x: -0.2, ..p }), (1.9, Pose { tilt: 0.8, turn: 0.2, brow: 0.5, look_x: -0.2, ..p }), (2.6, p)],
        ),
        take(
            "喜ぶ",
            2.4,
            true,
            false,
            &[
                (0.0, Pose { eyes: 0.0, mouth: 0.9, brow: 0.6, tilt: -0.35, ..p }),
                (0.3, Pose { eyes: 0.0, mouth: 1.0, brow: 0.7, tilt: -0.1, jump: 0.8, arm_l: 0.4, arm_r: 0.4, ..p }),
                (0.6, Pose { eyes: 0.0, mouth: 0.9, brow: 0.6, tilt: 0.35, ..p }),
                (1.2, Pose { eyes: 0.0, mouth: 0.9, brow: 0.6, tilt: 0.35, ..p }),
                (1.5, Pose { eyes: 0.0, mouth: 1.0, brow: 0.7, tilt: 0.1, jump: 0.8, arm_l: 0.4, arm_r: 0.4, ..p }),
                (1.8, Pose { eyes: 0.0, mouth: 0.9, brow: 0.6, tilt: -0.35, ..p }),
            ],
        ),
        take(
            "驚く",
            1.8,
            false,
            false,
            &[
                (0.0, p),
                (0.12, Pose { eyes: 0.5, jump: -0.3, nod: -0.2, ..p }),
                (0.3, Pose { brow: 1.0, mouth: 0.8, jump: 0.9, nod: 0.45, lean: -0.15, ..p }),
                (0.6, Pose { brow: 1.0, mouth: 0.7, nod: 0.3, lean: -0.1, ..p }),
                (1.3, Pose { brow: 0.9, mouth: 0.6, nod: 0.25, lean: -0.1, ..p }),
                (1.8, p),
            ],
        ),
        take(
            "しょんぼり",
            4.0,
            true,
            true,
            &[
                (0.0, Pose { nod: -0.7, tilt: -0.3, eyes: 0.6, look_y: -0.7, brow: -0.4, jump: -0.5, ..p }),
                (2.0, Pose { nod: -0.85, tilt: -0.2, eyes: 0.5, look_y: -0.8, brow: -0.5, jump: -0.7, ..p }),
            ],
        ),
        take(
            "見回す",
            5.0,
            true,
            true,
            &[
                (0.0, p),
                (0.8, Pose { turn: -0.8, look_x: -0.9, tilt: -0.1, ..p }),
                (1.8, Pose { turn: -0.8, look_x: -0.7, tilt: -0.1, ..p }),
                (2.8, Pose { turn: 0.8, look_x: 0.9, tilt: 0.1, ..p }),
                (4.0, Pose { turn: 0.8, look_x: 0.7, tilt: 0.1, ..p }),
            ],
        ),
        take(
            "手を振る",
            2.0,
            true,
            true,
            &[
                (0.0, Pose { arm_r: 0.9, tilt: 0.25, mouth: 0.6, brow: 0.4, ..p }),
                (0.5, Pose { arm_r: 0.4, tilt: 0.3, mouth: 0.5, brow: 0.4, ..p }),
                (1.0, Pose { arm_r: 0.9, tilt: 0.2, mouth: 0.6, brow: 0.4, ..p }),
                (1.5, Pose { arm_r: 0.4, tilt: 0.25, mouth: 0.5, brow: 0.4, ..p }),
            ],
        ),
    ]
}

/// 役割を決める相手になるレイヤーか。仕上げは、絵の全体に掛かるので除く。
fn takes_role(l: &Layer) -> bool {
    l.finish().is_none()
}

impl Document {
    /// 自分か、クリッピングの土台か、外側のフォルダに付けた役割。
    pub fn role_of(&self, id: Id) -> Option<Role> {
        let l = self.layer(id)?;
        if l.role.is_some() {
            return l.role;
        }
        let p = self.place(id)?;
        let list = match p.parent {
            Some(i) => self.layer(i)?.children(),
            None => &self.screen(p.screen)?.layers,
        };
        let base = list[..p.index].iter().rev().find(|b| !b.clip).filter(|_| l.clip).and_then(|b| b.role);
        base.or_else(|| self.role_of(p.parent?))
    }

    /// 役割がまだないレイヤーを、名前から決める。決めた数を返す。
    pub fn guess_roles(&mut self, screen: Id) -> usize {
        let Some(s) = self.screen_mut(screen) else { return 0 };
        let mut n = 0;
        s.layers.iter_mut().for_each(|l| {
            l.visit_mut(&mut |l| {
                if l.role.is_none() && !l.name.is_empty() && takes_role(l) {
                    l.role = Role::guess(&l.name);
                    n += l.role.is_some() as usize;
                }
            })
        });
        n
    }

    /// 役割が決まっていない、見えている絵のレイヤー。下から順に並ぶ。
    pub fn unassigned(&self, screen: Id) -> Vec<Id> {
        let mut out = vec![];
        fn walk(d: &Document, list: &[Layer], out: &mut Vec<Id>) {
            for l in list.iter().filter(|l| l.visible && takes_role(l)) {
                if l.is_folder() {
                    walk(d, l.children(), out);
                } else if d.role_of(l.id).is_none() {
                    out.push(l.id);
                }
            }
        }
        if let Some(s) = self.screen(screen) {
            walk(self, &s.layers, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_the_roles() {
        use Role::*;
        for (n, r) in [
            ("前髪", HairFront),
            ("後ろ髪", HairBack),
            ("髪飾り", HairPin),
            ("右目 白目", White),
            ("瞳", Iris),
            ("*閉じ目", EyeShut),
            ("目", Eye),
            ("上まつげ", Lash),
            ("下まつ毛", Mark),
            ("口_開", MouthOpen),
            ("口", Mouth),
            ("首", Neck),
            ("手首", Arm),
            ("首飾り", Swing),
            ("Eye Closed", EyeShut),
            ("Front Hair", HairFront),
            ("back hair", HairBack),
            ("体", Body),
            ("眼鏡", Glasses),
            ("眉", Brow),
        ] {
            assert_eq!(Role::guess(n), Some(r), "{n}");
        }
        for n in ["レイヤー1", "線画", "", "影"] {
            assert_eq!(Role::guess(n), None, "{n}");
        }
        // 案内に出す名前は、そのままレイヤーの名前にできる
        for r in Role::ALL {
            assert_eq!(Role::guess(r.name()), Some(*r), "{}", r.name());
        }
    }

    #[test]
    fn loops_join_and_stay_calm() {
        let tune = Tune { sway: 2.0, size: 1.0, ..Default::default() };
        for t in presets() {
            assert!(t.keys.windows(2).all(|w| w[0].at < w[1].at) && t.keys.iter().all(|k| k.at <= t.secs), "{}", t.name);
            let f = t.frames(30.0, &tune);
            assert_eq!(f.len(), (t.secs * 30.0).round() as usize);
            assert!(f.iter().all(|f| f.lag.iter().all(|v| v.is_finite() && v.abs() <= 1.6)));
            let gap = |a: &Frame, b: &Frame| a.lag.iter().zip(b.lag).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            let most = f.windows(2).map(|w| gap(&w[0], &w[1])).fold(0.0, f64::max);
            if t.looped {
                assert!(gap(&f[f.len() - 1], &f[0]) <= most * 1.3 + 0.01, "{}：つなぎ目で跳ぶ", t.name);
            } else {
                assert_eq!(f[0].lag, [0.0; 4], "{}", t.name);
            }
        }
        // コマの数が違っても、揺れはほぼ同じ
        let t = &presets()[0];
        let (a, b) = (t.frames(12.0, &tune), t.frames(60.0, &tune));
        assert!((a[30].lag[1] - b[150].lag[1]).abs() < 0.08);
    }

    #[test]
    fn keys_can_be_put_and_stretched() {
        let mut t = Take { name: "a".into(), secs: 2.0, looped: false, keys: vec![], blink: false };
        assert_eq!(t.pose(1.0), Pose::default());
        let up = Pose { nod: 1.0, ..Default::default() };
        assert_eq!((t.put(1.0, up), t.put(0.0, Pose::default()), t.put(1.02, up)), (0, 0, 1));
        assert_eq!(t.keys.len(), 2);
        assert!((t.pose(0.5).nod - 0.5).abs() < 1e-9 && t.pose(9.0).nod == 1.0);
        t.stretch(4.0);
        assert_eq!((t.keys[1].at, t.secs), (2.0, 4.0));
    }
}
