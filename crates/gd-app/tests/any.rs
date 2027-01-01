//! でたらめな順番で操作しても、壊れないことの検査。
mod common;

use common::*;
use eframe::egui::Key;
use gd_app::{
    commands::{Cmd, MENUS},
    state::Tool,
    warp::Way,
};
use gd_core::*;

/// 毎回同じ並びになる乱数
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }
}

/// 文字・図形・絵・仕上げ・差分・部品・切り抜きが入った作品
fn full() -> Document {
    let mut d = page(vec![shape(1, 40.0, 40.0, 500.0, 300.0, 0x8090d0), text(2, 80.0, 80.0, 60.0, "はじめる")]);
    d.next_id = 100;
    let px: Vec<u8> = (0..80 * 60u32).flat_map(|i| [(i % 80) as u8 * 3, 90, (i / 80) as u8 * 4, if i % 7 == 0 { 0 } else { 255 }]).collect();
    d.assets
        .insert(50, std::sync::Arc::new(Asset { name: "絵".into(), width: 80, height: 60, cut: None, warp: None, origin: [0, 0], source: None, pixels: std::sync::Arc::new(px) }));
    let mut pic = Layer::new(3, Content::Image { asset: 50, nine: None });
    pic.xf = Xf::at(300.0, 200.0);
    let coat = |id, kind: FinishKind| Layer { blend: kind.blend(), ..Layer::new(id, Content::Finish(Finish::new(kind))) };
    let faces = Folder {
        one: true,
        ..Folder::new(vec![shape(11, 100.0, 220.0, 60.0, 60.0, 0xff0000), Layer { visible: false, ..shape(12, 120.0, 220.0, 50.0, 80.0, 0x00ff00) }, coat(13, FinishKind::Bloom)])
    };
    let set = Folder::new(vec![coat(21, FinishKind::Tint), coat(22, FinishKind::Rays)]);
    let list = [
        Layer::new(10, Content::Folder(faces)),
        Layer { clip: true, ..coat(15, FinishKind::Trace) },
        pic,
        Layer { clip: true, ..Layer::new(20, Content::Folder(set)) },
        coat(30, FinishKind::Shift),
    ];
    d.screens[0].layers.extend(list);
    d.layer_mut(13).unwrap().keep = true;
    d
}

fn check(d: &Document, what: &str) {
    let mut ids = vec![];
    d.screens.iter().for_each(|s| {
        s.layers.iter().for_each(|l| {
            l.visit(&mut |l| {
                ids.push(l.id);
                assert!(l.options().filter(|o| o.visible).count() < 2, "{what}: 差分が2つ見えている");
            })
        })
    });
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "{what}: 番号が重なっている");
}

/// 保存して開き直しても変わらず、PSDにしても同じに見える
fn leaves(d: &Document, what: &str) {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("a.gda");
    gd_io::Saver::default().save(d, &at, None).unwrap();
    let got = gd_io::load(&at).unwrap().document;
    assert_eq!(serde_json::to_value(&got.screens).unwrap(), serde_json::to_value(&d.screens).unwrap(), "{what}: 開き直すと違う");
    let fonts = test_fonts();
    let draw = |d: &Document, i: usize| gd_render::Renderer::new(fonts.clone()).scenes(d).remove(i).flatten();
    for i in 0..d.screens.len() {
        assert!(draw(d, i) == draw(&got, i), "{what}: 開き直すと見た目が違う");
        let at = dir.path().join("a.psd");
        std::fs::write(&at, gd_export::psd(d, i, &fonts).unwrap()).unwrap();
        let c = gd_io::open_psd(&at).unwrap().check(&fonts).unwrap();
        assert!(c.mean < 1.5 && c.percent < 1.0, "{what}: PSDのレイヤーを重ね直すと違う {c:?}");
        gd_export::svg(d, i, &fonts).unwrap();
    }
}

fn play(seed: u64, steps: usize) {
    let cmds: Vec<Cmd> = MENUS
        .iter()
        .flat_map(|m| m.1.iter().flatten().copied())
        // ファイルを選ぶ窓や、ほかのソフトを開く物は除く
        .filter(|c| {
            !matches!(
                c,
                Cmd::New
                    | Cmd::Open
                    | Cmd::Home
                    | Cmd::Place
                    | Cmd::LoadPack
                    | Cmd::Save
                    | Cmd::SaveAs
                    | Cmd::SaveTemplate
                    | Cmd::CloseTab
                    | Cmd::Sai
                    | Cmd::Reload
                    | Cmd::Settings
                    | Cmd::Practice
                    | Cmd::MotionSample
                    | Cmd::Inspect
                    | Cmd::Find
                    | Cmd::Keys
            )
        })
        .collect();
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut s = start(None);
    s.open("a", full());
    let first = s.doc().clone();
    let mut log: Vec<String> = vec![];
    for _ in 0..steps {
        let what = match dice.roll(12) {
            0 | 1 => {
                let (x, y) = (dice.roll(640) as f64, dice.roll(400) as f64);
                s.click(x, y);
                format!("クリック {x},{y}")
            }
            2 => {
                let p: Vec<f64> = (0..4).map(|_| dice.roll(600) as f64).collect();
                s.drag([p[0], p[1] * 0.6], [p[2], p[3] * 0.6]);
                format!("ドラッグ {p:?}")
            }
            3 | 4 => {
                let mut ids = vec![];
                s.doc().screens[0].layers.iter().for_each(|l| l.visit(&mut |l| ids.push(l.id)));
                let mut pick: Vec<Id> = (0..=dice.roll(3)).filter_map(|_| ids.get(dice.roll(ids.len())).copied()).collect();
                pick.dedup();
                s.tab().select(pick.clone());
                s.steps(1);
                format!("選ぶ {pick:?}")
            }
            5 => {
                let c = Color::hex(dice.roll(0xffffff) as u32);
                s.app().apply_color(c);
                "色".into()
            }
            6 => {
                let k = [Key::Z, Key::Y, Key::Z][dice.roll(3)];
                s.key(CTRL, k);
                format!("{k:?}")
            }
            7 => {
                // 変形の道具で、選んだ物の角やまん中を引く
                s.app().set.warp.way = [Way::Corners, Way::Net, Way::Rub][dice.roll(3)];
                s.run(Cmd::Tool(Tool::Warp));
                let t = s.tab();
                let ids = t.sel.clone();
                let q = t.quad(&ids).unwrap_or([kurbo::Point::new(200.0, 200.0); 4]);
                let a = if dice.roll(2) == 0 { q[dice.roll(4)] } else { q[0].midpoint(q[2]) };
                let b = a + kurbo::Vec2::new(dice.roll(120) as f64 - 60.0, dice.roll(120) as f64 - 60.0);
                let (p, r) = (s.tab().view.to_screen(a), s.tab().view.to_screen(b));
                s.drag_at(p, r);
                if dice.roll(2) == 0 {
                    s.run(Cmd::Tool(Tool::Select));
                }
                format!("変形 {a:?} {b:?}")
            }
            8 => {
                // 用意した手順を、選んだ物に使う
                let all = steps::stock("");
                let one = &all[dice.roll(all.len())];
                s.app().play_here(one);
                s.steps(1);
                format!("手順「{}」", one.name)
            }
            _ => {
                let c = cmds[dice.roll(cmds.len())];
                let on = s.app().enabled(c);
                if on {
                    s.run(c);
                }
                format!("{c:?}{}", if on { "" } else { "（使えない）" })
            }
        };
        s.app().dialog = None;
        s.app().ask = None;
        log.push(what);
        let recent = format!("{seed}: {}", log[log.len().saturating_sub(12)..].join(" → "));
        check(s.doc(), &recent);
    }
    let done = log.iter().filter(|l| !l.contains("使えない")).count();
    assert!(done > steps / 3, "ほとんど操作できていない {done}");
    s.key(eframe::egui::Modifiers::NONE, Key::Escape);
    leaves(s.doc(), &format!("{seed}: {}", log.join(" → ")));
    // 全部戻すと、始めの作品になる
    for _ in 0..steps * 2 {
        if !s.app().enabled(Cmd::Undo) {
            break;
        }
        s.run(Cmd::Undo);
    }
    let bare = |d: &Document| {
        let mut d = d.clone();
        // 開いているかどうかは、戻す物に入らない
        d.screens.iter_mut().for_each(|s| {
            s.layers.iter_mut().for_each(|l| {
                l.visit_mut(&mut |l| {
                    if let Content::Folder(f) = &mut l.content {
                        f.open = true
                    }
                })
            })
        });
        serde_json::to_value(&d.screens).unwrap()
    };
    assert_eq!(bare(s.doc()), bare(&first), "{seed}: 戻しきれない\n{}", log.join(" → "));
}

/// 試す回数。`GD_SEEDS=30`のようにすると、もっと試す
fn seeds() -> u64 {
    std::env::var("GD_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2)
}
macro_rules! plays { ($($name:ident $from:literal)*) => { $(#[test] fn $name() { ($from..$from + seeds()).for_each(|i| play(i, 60)); })* } }
plays! { any_order_1 1 any_order_2 101 any_order_3 201 any_order_4 301 }
