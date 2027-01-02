//! Webのゲームに入れる、動く立ち絵の計算。`figure.js`から呼ぶ。
//!
//! 動きと曲げ方は、ソフトの見本と同じ`gd-rig`を使う。作り直し方は`installer/figure.py`を見る。

use gd_rig::{Actor, Anchors, Frame, Has, Script, Skin, Talk};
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

/// JavaScriptとの受け渡し。1つのモジュールが、1人を受け持つ。
mod gate {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Hold {
        text: Vec<u8>,
        show: Option<Show>,
    }
    thread_local!(static HOLD: RefCell<Hold> = RefCell::default());

    fn show<T: Default>(f: impl FnOnce(&mut Show) -> T) -> T {
        HOLD.with_borrow_mut(|h| h.show.as_mut().map(f).unwrap_or_default())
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
            h.show = Show::read(&text).ok();
            h.show.as_ref().map_or(-1, |s| (s.points.len() / 2) as i32)
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_step(dt: f64) -> i32 {
        show(|s| s.step(dt) as i32)
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_points() -> *const f32 {
        HOLD.with_borrow(|h| h.show.as_ref().map_or(std::ptr::null(), |s| s.points.as_ptr()))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_texels() -> *const f32 {
        HOLD.with_borrow(|h| h.show.as_ref().map_or(std::ptr::null(), |s| s.texels.as_ptr()))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_shown() -> *const u8 {
        HOLD.with_borrow(|h| h.show.as_ref().map_or(std::ptr::null(), |s| s.shown.as_ptr()))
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
        show(|s| s.actor.look((on != 0).then_some([x, y])))
    }
    /// 0：話さない、1：自動、2：声の大きさ`v`
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_talk(kind: i32, v: f64) {
        show(|s| {
            s.actor.talk(match kind {
                1 => Talk::Auto,
                2 => Talk::Level(v),
                _ => Talk::Off,
            })
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_calm(on: i32) {
        show(|s| s.actor.calm(on != 0))
    }
    /// 今の場面の番号。動きだけを出している時は-1。
    #[unsafe(no_mangle)]
    pub extern "C" fn fig_now() -> i32 {
        HOLD.with_borrow(|h| h.show.as_ref().and_then(|s| s.actor.now()).map_or(-1, |i| i as i32))
    }
}
