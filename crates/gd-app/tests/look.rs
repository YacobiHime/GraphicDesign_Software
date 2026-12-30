//! 画面を絵にして見る。`GD_SHOTS=フォルダ cargo test -p gd-app --test look -- --ignored`

mod common;

use std::sync::Arc;

use common::*;
use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use gd_app::{App, commands::Cmd};
use gd_text::Fonts;

fn begin() -> Option<(Window, std::path::PathBuf)> {
    let dir = std::path::PathBuf::from(std::env::var_os("GD_SHOTS")?);
    let h = Harness::builder().with_size([1360.0, 860.0]).with_step_dt(1.0 / 60.0).allow_missing_glyphs().wgpu().build_eframe(|cc| {
        let mut a = App::new(cc, Arc::new(Fonts::system()), None, vec![]);
        a.headless = true;
        a
    });
    Some((Window { h, mods: Modifiers::NONE }, dir))
}
impl Window {
    fn shot(&mut self, dir: &std::path::Path, name: &str) {
        self.steps(12);
        self.h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
    }
}

#[test]
#[ignore = "人が見るための絵を作る"]
fn pictures_of_the_main_screens() {
    let Some((mut s, d)) = begin() else { return };
    s.steps(3);
    s.shot(&d, "1-home");
    s.run(Cmd::New);
    s.shot(&d, "2-new");
    s.app().dialog = None;
    s.run(Cmd::Practice);
    s.shot(&d, "3-practice");
    let logo = s.doc().screens[0].layers.iter().find(|l| matches!(&l.content, gd_core::Content::Text(t) if t.text.starts_with("月夜"))).unwrap().id;
    let c = s.tab().bounds(logo).unwrap().center();
    s.click(c.x, c.y);
    s.shot(&d, "4-text");
    s.steps(40);
    s.double(c.x, c.y);
    s.shot(&d, "5-typing");
    s.key(Modifiers::NONE, Key::Escape);
    s.app().set.pro = true;
    s.app().set.layers_left = true;
    s.app().set.dark = false;
    s.shot(&d, "6-light");
    s.app().set.dark = true;
    s.app().set.layers_left = false;
    s.run(Cmd::Export);
    s.shot(&d, "7-export");
    s.app().dialog = None;
    s.run(Cmd::Find);
    s.shot(&d, "8-find");
    s.app().dialog = None;
    s.run(Cmd::Keys);
    s.shot(&d, "9-keys");
    s.app().dialog = None;
    s.run(Cmd::Settings);
    s.shot(&d, "10-settings");
    s.app().dialog = None;
    s.run(Cmd::Inspect);
    s.shot(&d, "11-inspect");
}
