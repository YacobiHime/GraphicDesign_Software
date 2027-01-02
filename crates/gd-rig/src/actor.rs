//! 場面に合わせて動く役者。ゲームから場面や形勢を伝えると、なめらかにつないで動く。

use serde::{Deserialize, Serialize};

use crate::{Frame, Pose, Sim, Take, Tune, Worn, presets};

/// 表情。差分の選び方と、顔の少しの動き。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feel {
    pub name: String,
    /// 差分の番号と、見せる物。書いていない差分は変えない
    pub pick: Worn,
    /// 眉を上げる量
    pub brow: f64,
    /// 目を細める量。0〜1
    pub squint: f64,
    /// 口を開く量
    pub mouth: f64,
}

/// 場面。ゲームから名前で呼ぶ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub name: String,
    /// 動きの名前
    pub take: String,
    /// 表情の名前。空なら、そのまま
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feel: String,
    /// 次の場面を呼ぶまで続ける。続けない場面は、1回動いたら待機に戻る
    #[serde(default)]
    pub stay: bool,
}

/// 将棋のゲームでよくある場面。
pub fn cues() -> Vec<Cue> {
    [
        ("待機", "待機", true),
        ("相手の番", "待機", true),
        ("あいさつ", "礼", false),
        ("考える", "考える", true),
        ("指す", "うなずく", false),
        ("王手をかけた", "喜ぶ", false),
        ("王手をかけられた", "驚く", false),
        ("意外な手", "首をかしげる", false),
        ("勝ち", "喜ぶ", true),
        ("負け", "しょんぼり", true),
        ("投了", "礼", false),
        ("話す", "話す", true),
    ]
    .map(|(name, take, stay)| Cue { name: name.into(), take: take.into(), feel: String::new(), stay })
    .into()
}

/// 差分の絵がなくても使える、眉と目と口だけの表情。
pub fn plain_feels() -> Vec<Feel> {
    let f = |name: &str, brow, squint, mouth| Feel { name: name.into(), brow, squint, mouth, ..Default::default() };
    vec![f("ふつう", 0.0, 0.0, 0.0), f("うれしい", 0.5, 0.15, 0.3), f("困った", -0.7, 0.2, 0.0), f("びっくり", 1.0, 0.0, 0.6), f("眠い", 0.1, 0.55, 0.0)]
}

/// 切り替えられる差分。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Switch {
    pub id: u64,
    pub name: String,
    pub options: Vec<(u64, String)>,
    /// 初めに見せる物
    pub now: Option<u64>,
    /// 顔の差分か。表情で切り替えるので、服などとは分けて出す
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub face: bool,
}

/// 役者が使う、動きと表情と場面の一式。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Script {
    pub takes: Vec<Take>,
    pub feels: Vec<Feel>,
    pub cues: Vec<Cue>,
    #[serde(default)]
    pub switches: Vec<Switch>,
    pub tune: Tune,
}
impl Default for Script {
    fn default() -> Self {
        Script { takes: presets(), feels: plain_feels(), cues: cues(), switches: vec![], tune: Tune::default() }
    }
}

/// 話す時の口。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Talk {
    #[default]
    Off,
    /// 声がない時の、自動の口の動き
    Auto,
    /// 声の大きさ。0〜1
    Level(f64),
}

/// 動きから次の動きへつなぐ秒
const JOIN: f64 = 0.35;
/// 表情を変える時の、まばたきで隠す秒。閉じるまでと、開くまで
const SHUT: f64 = 0.07;
const OPEN: f64 = 0.12;

/// 目標へ、`secs`秒くらいで近づける。
fn near(v: &mut f64, to: f64, dt: f64, secs: f64) {
    *v += (to - *v) * (1.0 - (-dt / secs).exp());
    if (to - *v).abs() < 1e-4 {
        *v = to;
    }
}

#[derive(Clone, Debug)]
pub struct Actor {
    pub script: Script,
    take: usize,
    cue: Option<usize>,
    stay: bool,
    clock: f64,
    /// つなぐ前の姿勢と、つなぎ始めてからの秒
    from: Pose,
    join: f64,
    /// 飾りを足す前の、今の姿勢
    base: Pose,
    sim: Option<Sim>,
    /// 始まってからの秒と、息と風が何回目か
    age: f64,
    breath: f64,
    wave: f64,
    /// ゲームが決めた表情と、場面が決めた表情
    own: Option<usize>,
    cast: Option<usize>,
    /// 出している表情と、切り替えの途中の秒
    feel: Option<usize>,
    swap: Option<f64>,
    /// 眉、目、口の、今の効き目
    face: [f64; 3],
    wear: Worn,
    worn: Worn,
    mood: f64,
    want: f64,
    look: [f64; 2],
    to: Option<[f64; 2]>,
    gaze: f64,
    talk: Talk,
    mouth: f64,
    calm: bool,
}

impl Actor {
    pub fn new(script: Script) -> Actor {
        let mut a = Actor {
            script,
            take: 0,
            cue: None,
            stay: true,
            clock: 0.0,
            from: Pose::default(),
            join: JOIN,
            base: Pose::default(),
            sim: None,
            age: 0.0,
            breath: 0.0,
            wave: 0.0,
            own: None,
            cast: None,
            feel: None,
            swap: None,
            face: [0.0; 3],
            wear: vec![],
            worn: vec![],
            mood: 0.0,
            want: 0.0,
            look: [0.0; 2],
            to: None,
            gaze: 0.0,
            talk: Talk::Off,
            mouth: 0.0,
            calm: false,
        };
        a.rest();
        (a.base, a.join) = (a.pose(), JOIN);
        (a.feel, a.swap) = (a.cast, None);
        a.dress();
        a
    }

    /// 直した表に差し替える。動きを止めずに、同じ場面を続ける。
    pub fn revise(&mut self, script: Script) {
        let old = std::mem::replace(&mut self.script, script);
        let s = &self.script;
        // 名前を変えた物は、同じ順番の物とみなす
        let same = |name: Option<&String>, list: &[&String], i: usize| name.and_then(|n| list.iter().position(|m| *m == n)).or((i < list.len()).then_some(i));
        let feels: Vec<&String> = s.feels.iter().map(|f| &f.name).collect();
        let feel = |i: usize| same(old.feels.get(i).map(|f| &f.name), &feels, i);
        (self.own, self.feel) = (self.own.and_then(feel), self.feel.and_then(feel));
        let cues: Vec<&String> = s.cues.iter().map(|c| &c.name).collect();
        self.cue = self.cue.and_then(|i| same(old.cues.get(i).map(|c| &c.name), &cues, i));
        let now = old.takes.get(self.take).map(|t| &t.name);
        let cue = self.cue.and_then(|i| s.cues.get(i)).cloned();
        let want = cue.as_ref().map(|c| &c.take).or(now);
        let take = want.and_then(|n| s.takes.iter().position(|t| t.name == *n)).unwrap_or(0);
        if now != s.takes.get(take).map(|t| &t.name) {
            self.start(take);
        }
        self.take = take;
        if let Some(c) = cue {
            (self.stay, self.cast) = (c.stay, self.script.feels.iter().position(|f| f.name == c.feel));
        } else {
            self.cast = None;
        }
        let ids: Vec<u64> = self.script.switches.iter().map(|s| s.id).collect();
        self.wear.retain(|w| ids.contains(&w.0));
        self.turn_face();
        self.dress();
    }

    // ---- ゲームから伝えること

    /// 場面を始める。続く場面をもう一度呼んでも、途中から続ける。
    pub fn cue(&mut self, i: usize) -> bool {
        let Some(c) = self.script.cues.get(i).cloned() else { return false };
        if self.cue == Some(i) && c.stay {
            return true;
        }
        let Some(t) = self.script.takes.iter().position(|t| t.name == c.take) else { return false };
        // 同じ動きを続ける時は、始めからにしない
        if !(self.take == t && c.stay && self.stay && self.cue.is_some()) {
            self.start(t);
        }
        (self.cue, self.stay) = (Some(i), c.stay);
        self.cast = self.script.feels.iter().position(|f| f.name == c.feel);
        self.turn_face();
        true
    }
    /// 動きだけを始める。
    pub fn play(&mut self, i: usize) -> bool {
        let Some(t) = self.script.takes.get(i) else { return false };
        (self.cue, self.stay, self.cast) = (None, t.looped, None);
        self.start(i);
        self.turn_face();
        true
    }
    /// 待機に戻る。
    pub fn rest(&mut self) {
        let i = self.script.cues.iter().position(|c| c.name == "待機").unwrap_or(0);
        if !self.cue(i) {
            (self.cue, self.stay) = (None, true);
            self.start(0);
        }
    }
    /// 表情を決める。`None`なら、場面に合わせる。
    pub fn feel(&mut self, i: Option<usize>) {
        self.own = i.filter(|i| *i < self.script.feels.len());
        self.turn_face();
    }
    /// 服などの差分を決める。
    pub fn wear(&mut self, switch: u64, option: Option<u64>) {
        self.wear.retain(|w| w.0 != switch);
        self.wear.push((switch, option));
        self.dress();
    }
    /// 形勢。-1（苦しい）〜1（良い）
    pub fn mood(&mut self, v: f64) {
        self.want = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
    }
    /// 見る先。右と下が正で、-1〜1。`None`なら、動きに任せる。
    pub fn look(&mut self, to: Option<[f64; 2]>) {
        self.to = to.map(|v| v.map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }));
    }
    pub fn talk(&mut self, t: Talk) {
        self.talk = t;
    }
    /// 「動きを減らす」設定。表情だけを変える。
    pub fn calm(&mut self, on: bool) {
        self.calm = on;
    }

    // ---- 今の様子

    pub fn now(&self) -> Option<usize> {
        self.cue
    }
    pub fn take(&self) -> usize {
        self.take
    }
    pub fn feeling(&self) -> Option<usize> {
        self.feel
    }
    /// 差分ごとに見せる物。
    pub fn worn(&self) -> &Worn {
        &self.worn
    }

    // ---- 中の仕組み

    fn start(&mut self, i: usize) {
        (self.from, self.join) = (self.base, 0.0);
        (self.take, self.clock) = (i, 0.0);
    }
    fn turn_face(&mut self) {
        let next = self.own.or(self.cast);
        // 絵が変わらない表情では、まばたきしない
        if next != self.feel && self.swap.is_none_or(|t| t >= SHUT) {
            let before = self.outfit(self.feel);
            if self.calm || before == self.outfit(next) {
                self.feel = next;
                self.dress();
            } else {
                self.swap = Some(0.0);
            }
        }
    }
    fn outfit(&self, feel: Option<usize>) -> Worn {
        let mut w: Worn = self.script.switches.iter().map(|s| (s.id, s.now)).collect();
        let mut put = |list: &Worn| {
            for (g, o) in list {
                match w.iter_mut().find(|w| w.0 == *g) {
                    Some(x) => x.1 = *o,
                    None => w.push((*g, *o)),
                }
            }
        };
        put(&self.wear);
        if let Some(f) = feel.and_then(|i| self.script.feels.get(i)) {
            put(&f.pick);
        }
        w
    }
    fn dress(&mut self) {
        self.worn = self.outfit(self.feel);
    }
    fn pose(&self) -> Pose {
        let Some(t) = self.script.takes.get(self.take) else { return Pose::default() };
        if self.calm {
            let p = t.pose(t.secs * 0.35);
            return Pose { eyes: p.eyes, brow: p.brow, mouth: p.mouth, ..Pose::default() };
        }
        let at = self.clock.min(t.secs);
        let p = t.pose(at);
        let k = (self.join / JOIN).clamp(0.0, 1.0);
        self.from.mix(&p, k * k * (3.0 - 2.0 * k))
    }

    /// `dt`秒進めて、次に見せるコマを作る。
    pub fn step(&mut self, dt: f64) -> Frame {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        self.clock += dt;
        self.join += dt;
        self.age += dt;
        let (secs, looped) = self.script.takes.get(self.take).map_or((1.0, true), |t| (t.secs.max(0.05), t.looped));
        if self.clock >= secs {
            if !self.stay {
                self.rest();
            } else if looped {
                self.clock %= secs;
            }
        }
        self.base = self.pose();
        let mut p = self.base;
        if !self.calm {
            let lid = self.script.takes.get(self.take).map_or(1.0, |t| t.lid(self.clock.min(t.secs)));
            p.eyes = p.eyes.min(lid);
        }
        self.turn_face();
        if let Some(t) = &mut self.swap {
            *t += dt;
            let t = *t;
            if t >= SHUT && self.feel != self.own.or(self.cast) {
                self.feel = self.own.or(self.cast);
                self.dress();
            }
            p.eyes *= if t < SHUT { 1.0 - t / SHUT } else { ((t - SHUT) / OPEN).min(1.0) };
            if t >= SHUT + OPEN {
                self.swap = None;
            }
        }
        // 表情の、眉と目と口
        let to = self.feel.and_then(|i| self.script.feels.get(i)).map_or([0.0; 3], |f| [f.brow, f.squint, f.mouth]);
        let quick = if self.calm { 1e-6 } else { 0.12 };
        (0..3).for_each(|i| near(&mut self.face[i], to[i], dt, quick));
        // 形勢は、数手で表情が跳ねないよう、ゆっくり効かせる
        near(&mut self.mood, self.want, dt, if self.calm { 1e-6 } else { 1.5 });
        let (good, bad) = (self.mood.max(0.0), (-self.mood).max(0.0));
        p.brow = (p.brow + self.face[0] + good * 0.30 - bad * 0.45).clamp(-1.0, 1.0);
        p.eyes = (p.eyes * (1.0 - self.face[1].clamp(0.0, 1.0)) * (1.0 - bad * 0.16)).clamp(0.0, 1.0);
        p.mouth = p.mouth.max(self.face[2]).clamp(0.0, 1.0);
        if !self.calm {
            p.nod = (p.nod + good * 0.08 - bad * 0.16).clamp(-1.0, 1.0);
            p.jump = (p.jump + good * 0.10 - bad * 0.25).clamp(-1.0, 1.0);
        }
        // 見る先
        if let Some(to) = self.to {
            (0..2).for_each(|i| near(&mut self.look[i], to[i], dt, 0.11));
        }
        near(&mut self.gaze, if self.to.is_some() && !self.calm { 1.0 } else { 0.0 }, dt, 0.2);
        if self.gaze > 0.0 {
            let [x, y] = self.look;
            let q = Pose { turn: x * 0.9, nod: -y * 0.9, tilt: p.tilt * 0.5 + x * 0.15, look_x: x, look_y: -y, ..p };
            p = p.mix(&q, self.gaze);
        }
        // 口。声に合わせる時は、動きの口より先に決まる
        let m = match self.talk {
            Talk::Off => 0.0,
            Talk::Auto => (0.42 + 0.34 * (self.age * 17.3).sin() + 0.28 * (self.age * 10.7 + 1.0).sin()).clamp(0.0, 1.0),
            Talk::Level(v) if v.is_finite() => v.clamp(0.0, 1.0),
            Talk::Level(_) => 0.0,
        };
        let quick = if m > self.mouth { 0.03 } else { 0.06 };
        near(&mut self.mouth, m, dt, quick);
        if self.talk != Talk::Off || self.mouth > 0.02 {
            p.mouth = self.mouth;
        }
        let tune = if self.calm { Tune { sway: 0.0, wind: 0.0, breath: 0.0, size: 0.0 } } else { self.script.tune };
        // 苦しい時は、息が速くなる
        self.breath += dt / 3.4 * (1.0 + bad * 0.6);
        self.wave += dt / 2.6;
        let mut sim = self.sim.unwrap_or_else(|| Sim::new(&p, &tune));
        let mut f = sim.step(dt, &p, self.breath, self.wave, &tune);
        self.sim = Some(sim);
        if self.calm {
            (f.wave, f.breath) = (0.0, 0.0);
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script() -> Script {
        let pick = |n: &str, o| Feel { name: n.into(), pick: vec![(7, Some(o))], ..Default::default() };
        Script {
            feels: vec![pick("ふつう", 1), pick("笑顔", 2), Feel { name: "困った".into(), brow: -0.7, ..Default::default() }],
            switches: vec![Switch { id: 7, name: "表情".into(), options: vec![(1, "ふつう".into()), (2, "笑顔".into())], now: Some(1), face: true }],
            ..Default::default()
        }
    }
    fn cue(a: &mut Actor, n: &str) {
        let i = a.script.cues.iter().position(|c| c.name == n).unwrap();
        assert!(a.cue(i));
    }
    fn run(a: &mut Actor, secs: f64) -> Vec<Frame> {
        (0..(secs * 30.0).round() as usize).map(|_| a.step(1.0 / 30.0)).collect()
    }
    fn name(a: &Actor) -> String {
        a.now().map_or(String::new(), |i| a.script.cues[i].name.clone())
    }

    #[test]
    fn every_cue_has_its_take() {
        let s = Script::default();
        for c in &s.cues {
            assert!(s.takes.iter().any(|t| t.name == c.take), "{}", c.name);
        }
    }

    #[test]
    fn scenes_join_without_a_jump_and_come_back() {
        let mut a = Actor::new(script());
        let mut last = a.step(1.0 / 60.0);
        let far = |a: &Frame, b: &Frame| {
            crate::Dial::ALL.iter().filter(|d| !matches!(d, crate::Dial::Eyes | crate::Dial::Mouth)).map(|&d| (a.pose.get(d) - b.pose.get(d)).abs()).fold(0.0, f64::max)
        };
        for n in ["考える", "王手をかけられた", "勝ち", "負け", "あいさつ", "待機"] {
            cue(&mut a, n);
            for _ in 0..25 {
                let f = a.step(1.0 / 60.0);
                assert!(far(&f, &last) < 0.2, "{n}：跳ぶ {}", far(&f, &last));
                last = f;
            }
        }
        // 1回だけの場面は、終わると待機に戻る。続く場面は戻らない
        cue(&mut a, "指す");
        run(&mut a, 1.0);
        assert_eq!(name(&a), "指す");
        run(&mut a, 1.0);
        assert_eq!(name(&a), "待機");
        cue(&mut a, "勝ち");
        run(&mut a, 20.0);
        assert_eq!(name(&a), "勝ち");
        // 続く場面を何度呼んでも、始めに戻らない
        let t = a.clock;
        cue(&mut a, "勝ち");
        assert_eq!(a.clock, t);
        // 知らない番号は、何も起こさない
        assert!(!a.cue(99) && name(&a) == "勝ち");
    }

    #[test]
    fn faces_change_behind_a_blink() {
        let mut a = Actor::new(script());
        a.step(0.03);
        a.feel(Some(1));
        let mut low = 1.0f64;
        let mut seen = false;
        for _ in 0..30 {
            let was = a.worn()[0].1;
            let f = a.step(0.01);
            low = low.min(f.pose.eyes);
            if a.worn()[0].1 != was {
                assert!(f.pose.eyes < 0.2, "目が開いたまま替わった");
                seen = true;
            }
        }
        assert!(seen && low < 0.2 && a.worn()[0].1 == Some(2));
        // 途中で選び直しても、最後に選んだ物になる
        a.feel(Some(0));
        a.step(0.02);
        a.feel(Some(1));
        a.step(0.02);
        a.feel(Some(0));
        run(&mut a, 1.0);
        assert_eq!(a.worn()[0].1, Some(1));
        // 場面の表情は、ゲームが決めた表情がない時に使う
        let i = a.script.cues.iter().position(|c| c.name == "勝ち").unwrap();
        a.script.cues[i].feel = "笑顔".into();
        a.cue(i);
        run(&mut a, 1.0);
        assert_eq!(a.worn()[0].1, Some(1));
        a.feel(None);
        run(&mut a, 1.0);
        assert_eq!(a.worn()[0].1, Some(2));
        a.rest();
        run(&mut a, 1.0);
        assert_eq!(a.worn()[0].1, Some(1));
    }

    #[test]
    fn mood_moves_slowly_and_calm_stops_the_sway() {
        let mut a = Actor::new(script());
        run(&mut a, 1.0);
        a.mood(-1.0);
        let f = run(&mut a, 6.0);
        assert!(f.windows(2).all(|w| (w[0].pose.brow - w[1].pose.brow).abs() < 0.03));
        assert!(f.last().unwrap().pose.brow < -0.35);
        a.mood(f64::NAN);
        run(&mut a, 20.0);
        assert!(a.step(0.03).pose.brow.abs() < 0.2);
        // 動きを減らす時は、同じコマが続く
        a.calm(true);
        run(&mut a, 2.0);
        let (x, y) = (a.step(0.03), a.step(0.5));
        assert_eq!(x, y);
        a.feel(Some(2));
        a.step(0.03);
        assert_ne!(a.step(0.03), y);
    }

    #[test]
    fn it_looks_and_talks() {
        let mut a = Actor::new(script());
        a.look(Some([1.0, 0.0]));
        run(&mut a, 2.0);
        assert!(a.step(0.03).pose.turn > 0.8);
        a.look(None);
        run(&mut a, 3.0);
        assert!(a.step(0.03).pose.turn.abs() < 0.3);
        a.talk(Talk::Auto);
        let f = run(&mut a, 2.0);
        let m: Vec<f64> = f.iter().map(|f| f.pose.mouth).collect();
        assert!(m.iter().cloned().fold(0.0, f64::max) > 0.6 && m[10..].iter().cloned().fold(1.0, f64::min) < 0.2);
        a.talk(Talk::Level(1.0));
        run(&mut a, 0.5);
        assert!(a.step(0.03).pose.mouth > 0.95);
        a.talk(Talk::Off);
        run(&mut a, 1.0);
        assert!(a.step(0.03).pose.mouth < 0.02);
    }

    #[test]
    fn a_changed_table_does_not_stop_the_motion() {
        let mut a = Actor::new(Script::default());
        let think = a.script.cues.iter().position(|c| c.name == "考える").unwrap();
        a.cue(think);
        for _ in 0..40 {
            a.step(1.0 / 30.0);
        }
        let clock = a.clock;
        // 名前を変えても、強さを変えても、始めに戻らない
        let mut s = a.script.clone();
        s.cues[think].name = "長考".into();
        s.tune.size = 0.5;
        a.revise(s.clone());
        assert!(a.now() == Some(think) && a.clock == clock);
        // 動きを替えると、その場で替わる
        s.cues[think].take = "喜ぶ".into();
        a.revise(s.clone());
        assert!(a.script.takes[a.take()].name == "喜ぶ" && a.clock == 0.0);
        // 今の場面や表情が無くなっても、止まらない
        a.feel(Some(4));
        s.cues.truncate(1);
        s.feels.clear();
        a.revise(s);
        assert!(a.feeling().is_none() && a.now().is_none());
        assert!(a.step(0.03).pose.eyes.is_finite());
    }
}
