//! Webのゲームに入れる、動く立ち絵と、動くイベントCGの計算。`figure.js`から呼ぶ。
//!
//! 動きと曲げ方は、ソフトの見本と同じ`gd-rig`を使う。作り直し方は`installer/figure.py`を見る。

use gd_rig::{Actor, Anchors, Cg, CgFrame, Cloth, Flat, Frame, Has, Lens, Player, Script, Skin, Talk, View};
use serde::Deserialize;

/// `figure.json`のうち、計算に使う所。
#[derive(Deserialize)]
pub struct Figure {
    pub anchors: Anchors,
    pub parts: Vec<Skin>,
    pub script: Script,
}

/// 1人分の立ち絵。
pub struct Show {
    fig: Figure,
    actor: Actor,
    /// 格子の点の、動いた後の場所
    pub points: Vec<f32>,
    /// 格子の点の、パーツの絵の中での場所
    pub texels: Vec<f32>,
    /// パーツごとに、今見えるか
    pub shown: Vec<u8>,
    last: Option<Frame>,
}

impl Show {
    pub fn read(json: &[u8]) -> Result<Show, serde_json::Error> {
        let fig: Figure = serde_json::from_slice(json)?;
        let mut texels = vec![];
        for p in &fig.parts {
            let (nx, ny) = p.grid();
            for (i, j) in (0..=ny).flat_map(|j| (0..=nx).map(move |i| (i, j))) {
                let (x, y) = p.src(i, j);
                texels.extend([x as f32 + 0.5, y as f32 + 0.5]);
            }
        }
        Ok(Show { actor: Actor::new(fig.script.clone()), points: texels.clone(), shown: vec![0; fig.parts.len()], texels, fig, last: None })
    }
    /// `dt`秒進める。前のコマから何か変わったら`true`。
    pub fn step(&mut self, dt: f64) -> bool {
        let f = self.actor.step(dt);
        let worn = self.actor.worn();
        let has = Has::of(self.fig.parts.iter(), worn);
        let mut changed = self.last != Some(f);
        for (p, s) in self.fig.parts.iter().zip(&mut self.shown) {
            let on = (p.shown(worn) && !has.hides(p.role, &f.pose)) as u8;
            changed |= *s != on;
            *s = on;
        }
        self.last = Some(f);
        if changed {
            let mut at = 0;
            for (p, s) in self.fig.parts.iter().zip(&self.shown) {
                let (nx, ny) = p.grid();
                let n = (nx + 1) * (ny + 1) * 2;
                if *s > 0 {
                    for (to, q) in self.points[at..at + n].chunks_exact_mut(2).zip(p.points(&self.fig.anchors, &f, has)) {
                        (to[0], to[1]) = (q.x as f32, q.y as f32);
                    }
                }
                at += n;
            }
        }
        changed
    }
    pub fn actor(&mut self) -> &mut Actor {
        &mut self.actor
    }
}

/// イベントCGの`figure.json`のうち、計算に使う所。
#[derive(Deserialize)]
pub struct Picture {
    pub size: [f64; 2],
    pub cg: Cg,
    pub parts: Vec<Scrap>,
}
/// 層の絵か、舞う物の一組。
#[derive(Deserialize)]
pub struct Scrap {
    /// 舞う物なら、何番目か
    #[serde(default)]
    pub fall: Option<usize>,
    #[serde(default)]
    pub front: bool,
    #[serde(flatten)]
    pub flat: Flat,
}
enum Piece {
    Cloth(Cloth),
    Fall { fall: usize, front: bool, many: usize },
}

/// 動くイベントCG。
pub struct Scene {
    art: [f64; 2],
    view: View,
    pub player: Player,
    pieces: Vec<Piece>,
    pub points: Vec<f32>,
    pub texels: Vec<f32>,
    /// 点ごとの濃さ
    pub alphas: Vec<f32>,
    pub shown: Vec<u8>,
    last: Option<CgFrame>,
}

impl Scene {
    pub fn read(json: &[u8]) -> Result<Scene, serde_json::Error> {
        let pic: Picture = serde_json::from_slice(json)?;
        let (mut texels, mut alphas, mut pieces) = (vec![], vec![], vec![]);
        for p in pic.parts {
            let (w, h) = (p.flat.w as f32, p.flat.h as f32);
            match p.fall {
                Some(fall) => {
                    let many = pic.cg.falls.get(fall).map_or(0, |f| f.many(p.front));
                    (0..many).for_each(|_| texels.extend([0.0, 0.0, w, 0.0, 0.0, h, w, h]));
                    alphas.resize(texels.len() / 2, 0.0);
                    pieces.push(Piece::Fall { fall, front: p.front, many });
                }
                None => {
                    texels.extend(p.flat.texels().flat_map(|(x, y)| [x as f32 + 0.5, y as f32 + 0.5]));
                    alphas.resize(texels.len() / 2, 1.0);
                    pieces.push(Piece::Cloth(Cloth::new(p.flat, &pic.cg)));
                }
            }
        }
        let view = pic.cg.view(pic.size[0] / pic.size[1].max(1.0), pic.size);
        Ok(Scene { art: pic.size, view, player: Player::new(pic.cg), points: texels.clone(), shown: vec![0; pieces.len()], pieces, texels, alphas, last: None })
    }
    /// 画面の縦横比に合わせて、見せる範囲を決める。
    pub fn fit(&mut self, aspect: f64) {
        self.view = self.player.cg.view(if aspect.is_finite() { aspect.clamp(0.1, 10.0) } else { 1.0 }, self.art);
        self.place();
    }
    pub fn view(&self) -> View {
        self.view
    }
    pub fn step(&mut self, dt: f64) -> bool {
        let f = self.player.step(dt);
        let changed = self.last.as_ref() != Some(&f);
        if changed {
            self.last = Some(f);
            self.place();
        }
        changed
    }
    fn place(&mut self) {
        let Some(f) = &self.last else { return };
        let cg = &self.player.cg;
        let lens = Lens::new(cg, f, self.view, self.art);
        let mut at = 0;
        for (p, on) in self.pieces.iter().zip(&mut self.shown) {
            match p {
                Piece::Cloth(c) => {
                    *on = c.seen(f) as u8;
                    if *on > 0 {
                        for (to, q) in self.points[at * 2..].chunks_exact_mut(2).zip(c.points(cg, f, &lens)) {
                            (to[0], to[1]) = (q.x as f32, q.y as f32);
                        }
                    }
                    at += c.len();
                }
                Piece::Fall { fall, front, many } => {
                    let pale = f.fade.get(*fall).copied().unwrap_or(1.0);
                    *on = (pale > 0.0) as u8;
                    for i in 0..if pale > 0.0 { *many } else { 0 } {
                        let q = cg.falls[*fall].flake(i, *front, self.art, f, &lens);
                        for (k, p) in q.at.iter().enumerate() {
                            let n = at + i * 4 + k;
                            (self.points[n * 2], self.points[n * 2 + 1], self.alphas[n]) = (p.x as f32, p.y as f32, (q.alpha * pale) as f32);
                        }
                    }
                    at += many * 4;
                }
            }
        }
    }
}

/// JavaScriptとの受け渡し。1つのモジュールが、1人か1枚を受け持つ。
mod gate {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Hold {
        text: Vec<u8>,
        show: Option<Show>,
        scene: Option<Scene>,
    }
    thread_local!(static HOLD: RefCell<Hold> = RefCell::default());

    fn show<T: Default>(f: impl FnOnce(&mut Show) -> T) -> T {
        HOLD.with_borrow_mut(|h| h.show.as_mut().map(f).unwrap_or_default())
    }
    fn scene<T: Default>(f: impl FnOnce(&mut Scene) -> T) -> T {
        HOLD.with_borrow_mut(|h| h.scene.as_mut().map(f).unwrap_or_default())
    }
    /// どちらか、読んである方。
    fn either<T: Copy>(a: impl FnOnce(&Show) -> *const T, b: impl FnOnce(&Scene) -> *const T) -> *const T {
        HOLD.with_borrow(|h| match (&h.show, &h.scene) {
            (Some(s), _) => a(s),
            (_, Some(s)) => b(s),
            _ => std::ptr::null(),
        })
    }
    fn index(i: i32) -> Option<usize> {
        usize::try_from(i).ok()
    }

    /// 設定の文字を書き込む場所を作る。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_text(len: usize) -> *mut u8 {
        HOLD.with_borrow_mut(|h| {
            h.text = vec![0; len];
            h.text.as_mut_ptr()
        })
    }
    /// 書き込んだ設定を読む。返すのは点の数。読めなければ-1。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_load() -> i32 {
        HOLD.with_borrow_mut(|h| {
            let text = std::mem::take(&mut h.text);
            (h.show, h.scene) = (Show::read(&text).ok(), None);
            if h.show.is_none() {
                h.scene = Scene::read(&text).ok();
            }
            let n = h.show.as_ref().map(|s| s.points.len()).or(h.scene.as_ref().map(|s| s.points.len()));
            n.map_or(-1, |n| (n / 2) as i32)
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_step(dt: f64) -> i32 {
        show(|s| s.step(dt) as i32) + scene(|s| s.step(dt) as i32)
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_points() -> *const f32 {
        either(|s| s.points.as_ptr(), |s| s.points.as_ptr())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_texels() -> *const f32 {
        either(|s| s.texels.as_ptr(), |s| s.texels.as_ptr())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_shown() -> *const u8 {
        either(|s| s.shown.as_ptr(), |s| s.shown.as_ptr())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_scene(i: i32) -> i32 {
        show(|s| index(i).is_some_and(|i| s.actor.cue(i)) as i32)
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_play(i: i32) -> i32 {
        show(|s| index(i).is_some_and(|i| s.actor.play(i)) as i32)
    }
    /// 負の番号は、場面に合わせる。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_face(i: i32) {
        show(|s| s.actor.feel(index(i)))
    }
    /// 差分`s`番目の、`o`番目を見せる。負なら何も見せない。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_wear(s: i32, o: i32) {
        show(|x| {
            let Some(w) = index(s).and_then(|s| x.fig.script.switches.get(s)) else { return };
            let o = index(o).and_then(|o| w.options.get(o)).map(|o| o.0);
            x.actor.wear(w.id, o)
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_mood(v: f64) {
        show(|s| s.actor.mood(v))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_look(on: i32, x: f64, y: f64) {
        show(|s| s.actor.look((on != 0).then_some([x, y])));
        scene(|s| s.player.look((on != 0).then_some([x, y])))
    }
    /// 0：話さない、1：自動、2：声の大きさ`v`。`who`はイベントCGの人の番号で、0なら全員。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_talk(kind: i32, v: f64, who: i32) {
        let t = match kind {
            1 => Talk::Auto,
            2 => Talk::Level(v),
            _ => Talk::Off,
        };
        show(|s| s.actor.talk(t));
        scene(|s| s.player.talk(who.max(0) as u32, t))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_calm(on: i32) {
        show(|s| s.actor.calm(on != 0));
        scene(|s| s.player.calm(on != 0))
    }
    /// 点ごとの濃さ。立ち絵には無い。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_alphas() -> *const f32 {
        either(|_| std::ptr::null(), |s| s.alphas.as_ptr())
    }
    /// 画面の縦横比を伝える。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_view(aspect: f64) {
        scene(|s| s.fit(aspect))
    }
    /// 見せる範囲の幅（0）と高さ（1）。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_side(i: i32) -> f64 {
        scene(|s| s.view().size[(i == 1) as usize])
    }
    /// カメラの動きを始める。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_shot(i: i32) -> i32 {
        scene(|s| index(i).is_some_and(|i| s.player.shot(i)) as i32)
    }
    /// 舞う物を、出すか止めるか。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_fall(i: i32, on: i32) {
        scene(|s| index(i).into_iter().for_each(|i| s.player.fall(i, on != 0)))
    }
    /// 今のカメラの番号の2倍。1回だけの物が終わっていれば、1を足す。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_camera() -> i32 {
        HOLD.with_borrow(|h| h.scene.as_ref().and_then(|s| s.player.now()).map_or(-1, |(i, end)| i as i32 * 2 + end as i32))
    }
    /// 今の場面の番号。動きだけを出している時は-1。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_now() -> i32 {
        HOLD.with_borrow(|h| h.show.as_ref().and_then(|s| s.actor.now()).map_or(-1, |i| i as i32))
    }
}
