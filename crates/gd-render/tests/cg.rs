//! 動くイベントCGの描画の検査。

use std::sync::Arc;

use gd_core::{Fall, FallKind, vista};
use gd_render::Diorama;
use gd_text::Fonts;

/// 奥行きや揺れだけを変えた時の、速い入れ替えが、全部を作り直した時と同じ絵になる。
#[test]
fn a_quick_change_equals_a_full_rebuild() {
    let fonts = Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")]));
    let mut d = vista();
    let id = d.screens[0].id;
    let mut quick = Diorama::new(&d, id, 0.25, fonts.clone()).unwrap();
    let layer = d.screens[0].layers[3].id;
    let before = {
        let (f, v) = quick.still();
        quick.draw(&f, v, (480, 270))
    };
    let steps: [&dyn Fn(&mut gd_core::Cg); 5] = [
        &|c| c.depths.values_mut().for_each(|v| *v *= 0.5),
        &|c| {
            c.depths.insert(layer, -0.3);
        },
        &|c| {
            c.sways.remove(0);
            c.sways[0].wide *= 2.0;
        },
        &|c| {
            c.folds.remove(0);
            c.folds[0].line[1][1] += 15.0;
        },
        &|c| c.falls.push(Fall::new(FallKind::Snow)),
    ];
    for (i, step) in steps.iter().enumerate() {
        step(d.screens[0].cg.as_mut().unwrap());
        quick.revise(&d, id);
        let mut full = Diorama::new(&d, id, 0.25, fonts.clone()).unwrap();
        let cg = d.screens[0].cg.clone().unwrap();
        let mut player = gd_rig::Player::new(cg);
        player.shot(0);
        for n in 0..3 {
            let f = player.step(0.9);
            let (_, v) = full.still();
            let (a, b) = (quick.draw(&f, v, (480, 270)), full.draw(&f, v, (480, 270)));
            assert!(a == b, "変更{i}の{n}コマ目が違う");
            assert!(a != before);
        }
    }
}
