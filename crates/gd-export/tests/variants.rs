//! 差分の書き出しと、PSDとの受け渡しの検査。

use std::{path::PathBuf, sync::Arc};

use gd_core::*;
use gd_export::{VariantOptions, variant_files, write_variants};
use gd_io::Refresh;
use gd_render::Renderer;
use gd_text::Fonts;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files::<&str>(&[]))
}
fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("gd-variants-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn block(id: Id, name: &str, r: [f64; 4], c: u32, visible: bool) -> Layer {
    let mut l = Layer::new(id, Content::Shape(Shape { w: r[2], h: r[3], fill: Fill::Solid(Color::hex(c)), ..Default::default() }));
    (l.name, l.visible, l.xf) = (name.into(), visible, Xf::at(r[0], r[1]));
    l
}
fn one(id: Id, name: &str, list: Vec<Layer>) -> Layer {
    Layer { name: name.into(), ..Layer::new(id, Content::Folder(Folder { one: true, ..Folder::new(list) })) }
}
/// 体と、大きさの違う服2つ、顔2つ
fn girl() -> Document {
    let mut d = Document::new("立ち絵", 120, 100, None);
    let body = block(5, "体", [40.0, 20.0, 30.0, 70.0], 0xffe0c0, true);
    let wear = one(10, "服", vec![block(11, "制服", [38.0, 50.0, 34.0, 30.0], 0x203070, true), block(12, "ドレス", [20.0, 50.0, 70.0, 45.0], 0xc03060, false)]);
    let face = one(20, "顔", vec![block(21, "笑顔", [45.0, 30.0, 20.0, 5.0], 0xff0000, true), block(22, "泣き", [45.0, 30.0, 5.0, 15.0], 0x0000ff, false)]);
    (d.next_id, d.screens[0].layers) = (100, vec![body, wear, face]);
    d
}

#[test]
fn every_combination_has_the_same_frame() {
    let (d, out) = (girl(), dir("all"));
    let s = d.screens[0].id;
    let picks = d.mixes(s, &Mix::default(), 100);
    let files = variant_files(&d, "少女", &picks);
    assert_eq!(files, ["少女_ドレス_泣き.png", "少女_ドレス_笑顔.png", "少女_制服_泣き.png", "少女_制服_笑顔.png"]);
    assert_eq!(write_variants(&d, s, "少女", &picks, &out, &VariantOptions::default(), &fonts()).unwrap(), 4);
    for (p, f) in picks.iter().zip(&files) {
        let got = gd_io::open_picture(&out.join(f)).unwrap();
        assert_eq!((got.width, got.height), (70, 75), "ドレスと体が収まる範囲");
        // 1つずつ切り替えて描いた絵と同じ
        let mut one = d.clone();
        one.show_pick(p);
        let want = Renderer::new(fonts()).scenes(&one).remove(0).cut([20, 20, 90, 95]);
        assert_eq!(*got.pixels, want, "{f}");
    }
    let list: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join("少女_variants.json")).unwrap()).unwrap();
    assert_eq!(list["rect"], serde_json::json!([20, 20, 70, 75]));
    assert_eq!(list["images"][3], serde_json::json!({"file": "少女_制服_笑顔.png", "choices": {"服": "制服", "顔": "笑顔"}}));
    // 余白を残して、半分の大きさで
    let opt = VariantOptions { trim: false, json: false, percent: 50 };
    write_variants(&d, s, "半分", &picks[..1], &out, &opt, &fonts()).unwrap();
    let half = gd_io::open_picture(&out.join("半分_ドレス_泣き.png")).unwrap();
    assert_eq!((half.width, half.height, out.join("半分_variants.json").exists()), (60, 50, false));
    std::fs::remove_dir_all(out).unwrap();
}

#[test]
fn same_names_do_not_overwrite() {
    let mut d = girl();
    d.layer_mut(22).unwrap().name = "笑顔".into();
    let picks = d.mixes(d.screens[0].id, &Mix::default(), 100);
    assert_eq!(variant_files(&d, "a:b", &picks)[..2], ["a_b_ドレス_笑顔.png", "a_b_ドレス_笑顔_2.png"]);
}

/// PSDに書き出すとPSDToolの名前になり、読み直すと差分に戻る。描き直しても、選んでいる物は変わらない。
#[test]
fn psd_carries_variants_both_ways() {
    let (d, out) = (girl(), dir("psd"));
    let path = out.join("少女.psd");
    std::fs::write(&path, gd_export::psd(&d, 0, &fonts()).unwrap()).unwrap();
    let file = gd_io::open_psd(&path).unwrap();
    let mut new = Document::new("", 120, 100, None);
    let f = file.to_folder(&mut new, &path);
    new.screens[0].layers.push(f);
    let s = new.screens[0].id;
    let v = new.variants(s);
    assert_eq!(
        v.iter().map(|v| (&*v.name, v.options.iter().map(|o| &*o.1).collect::<Vec<_>>())).collect::<Vec<_>>(),
        [("顔", vec!["泣き", "笑顔"]), ("服", vec!["ドレス", "制服"])]
    );
    let (face, cry) = (v[0].folder, v[0].options[0].0);
    assert_eq!(new.layer(cry).unwrap().name, "*泣き");
    // こちらで泣き顔に切り替えてから、PSDを描き直す
    new.show_option(face, Some(cry));
    let mut d2 = d.clone();
    *d2.layer_mut(22).unwrap().fill_mut().unwrap() = Fill::Solid(Color::hex(0x00ff00));
    let Content::Folder(g) = &mut d2.layer_mut(20).unwrap().content else { panic!() };
    g.children.push(block(23, "怒り", [45.0, 30.0, 9.0, 9.0], 0x111111, false));
    std::fs::write(&path, gd_export::psd(&d2, 0, &fonts()).unwrap()).unwrap();
    let done = Refresh::layers(&mut new, &path, &gd_io::open_psd(&path).unwrap());
    assert_eq!((done.updated, done.added.len()), (1, 1));
    let v = new.variants(s);
    assert_eq!((v[0].now, v[0].options.len()), (Some(cry), 3));
    let px = Renderer::new(fonts()).scenes(&new).remove(0);
    assert_eq!(px.pixel(47, 42), [0, 255, 0, 255]);
    std::fs::remove_dir_all(out).unwrap();
}
