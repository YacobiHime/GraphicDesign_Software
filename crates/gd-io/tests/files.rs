use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use ag_psd::psd as raw;
use gd_core::{
    kurbo::{Affine, Point},
    *,
};
use gd_io::*;
use gd_render::Renderer;
use gd_text::Fonts;

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")]))
}
fn fill(w: u32, h: u32, c: [u8; 4]) -> Vec<u8> {
    c.repeat((w * h) as usize)
}
fn pixels(w: u32, h: u32, c: [u8; 4]) -> raw::PixelData {
    raw::PixelData { width: w, height: h, data: fill(w, h, c) }
}

fn layer(name: &str, x: i32, y: i32, w: u32, h: u32, c: [u8; 4]) -> raw::Layer {
    let mut l = raw::Layer { left: Some(x as f64), top: Some(y as f64), ..Default::default() };
    (l.right, l.bottom) = (Some((x + w as i32) as f64), Some((y + h as i32) as f64));
    l.additional_info.name = Some(name.into());
    l.image_data = Some(pixels(w, h, c));
    l
}
fn folder(name: &str, children: Vec<raw::Layer>) -> raw::Layer {
    let mut l = raw::Layer { children: Some(children), opened: Some(true), blend_mode: Some(raw::BlendMode::PassThrough), ..Default::default() };
    l.additional_info.name = Some(name.into());
    l
}
fn write(path: &Path, children: Vec<raw::Layer>, merged: raw::PixelData) {
    let p = raw::Psd { width: merged.width as f64, height: merged.height as f64, children: Some(children), image_data: Some(merged), ..Default::default() };
    std::fs::write(path, ag_psd::write_psd(&p, &raw::WriteOptions::default())).unwrap();
}

fn names(l: &[Layer]) -> Vec<String> {
    l.iter().flat_map(|l| std::iter::once(l.name.clone()).chain(names(l.children()).into_iter().map(|n| format!("  {n}")))).collect()
}

#[test]
fn psd_layers_come_in_with_their_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("絵.psd");
    let mut glow = layer("発光", 10, 0, 10, 20, [100, 100, 100, 255]);
    glow.blend_mode = Some(raw::BlendMode::LinearDodge);
    glow.additional_info.fill_opacity = Some(0.5);
    glow.additional_info.transparency_shapes_layer = Some(false);
    let mut masked = layer("半分", 0, 10, 20, 10, [255, 0, 0, 255]);
    masked.additional_info.mask = Some(raw::LayerMaskData {
        left: Some(0.0),
        top: Some(10.0),
        right: Some(5.0),
        bottom: Some(20.0),
        default_color: Some(0.0),
        image_data: Some(pixels(5, 10, [255; 4])),
        ..Default::default()
    });
    let mut hidden = layer("下描き", 0, 0, 20, 20, [0, 0, 0, 255]);
    hidden.hidden = Some(true);
    let mut clip = layer("影", 0, 0, 20, 20, [128, 128, 128, 255]);
    (clip.clipping, clip.blend_mode, clip.opacity) = (Some(true), Some(raw::BlendMode::Multiply), Some(0.5));
    let kids = vec![layer("肌", 0, 0, 20, 20, [200, 100, 0, 255]), clip, glow, masked, hidden];

    // 完成画像は、同じ計算を手で書いたもの
    let mut merged = pixels(20, 20, [150, 75, 0, 255]);
    for (i, p) in merged.data.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 20, i / 20);
        if x >= 10 {
            p.copy_from_slice(&[200, 125, 50, 255]);
        }
        if x < 5 && y >= 10 {
            p.copy_from_slice(&[255, 0, 0, 255]);
        }
    }
    write(&path, vec![folder("キャラ", kids)], merged);

    let f = open_psd(&path).unwrap();
    assert_eq!((f.width, f.height, f.layer_count()), (20, 20, 6));
    assert!(f.notes.is_empty(), "{:?}", f.notes);
    let Kind::Folder { children, .. } = &f.layers[0].kind else { panic!("フォルダのはず") };
    let look = |n: &str| children.iter().find(|l| l.name == n).unwrap();
    // sai2は不透明度を「塗り」に書く。PSDの中では0〜255の整数になっている
    assert_eq!((look("発光").blend, look("発光").fill, look("発光").ps_alpha), (BlendMode::LinearDodge, 1.0, false));
    assert!((look("発光").opacity - 0.5).abs() < 0.01);
    assert!((look("影").opacity - 0.5).abs() < 0.01 && look("影").clip);
    assert_eq!((look("影").key.as_str(), look("下描き").visible), ("キャラ/影", false));

    let c = f.check(&fonts()).unwrap();
    assert!(c.looks_same() && c.mean < 0.8, "完成画像と違う: {c:?}");

    // 1枚の絵としては、完成画像がそのまま出る
    let p = open_picture(&path).unwrap();
    assert_eq!((p.width, &p.pixels[..4]), (20, &[150, 75, 0, 255][..]));
}

#[test]
fn same_names_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.psd");
    let l = |x| layer("レイヤー1", x, 0, 2, 2, [x as u8, 0, 0, 255]);
    write(&path, vec![l(0), l(2), folder("f", vec![l(4)])], pixels(8, 2, [0, 0, 0, 255]));
    let f = open_psd(&path).unwrap();
    assert_eq!((f.layers[0].key.as_str(), f.layers[1].key.as_str()), ("レイヤー1", "レイヤー1#2"));
}

#[test]
fn broken_files_give_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let put = |n: &str, b: &[u8]| {
        let p = dir.path().join(n);
        std::fs::write(&p, b).unwrap();
        p
    };
    let good = dir.path().join("good.psd");
    write(&good, vec![layer("a", 0, 0, 40, 40, [1, 2, 3, 255])], pixels(40, 40, [1, 2, 3, 255]));
    let bytes = std::fs::read(&good).unwrap();
    // どこで切れていても、止まらずに戻ってくること
    for n in (0..bytes.len()).step_by(bytes.len() / 40 + 1).skip(1) {
        let _ = open_psd(&put("cut.psd", &bytes[..n]));
    }
    assert!(open_psd(&put("x.psd", b"8BPS broken")).is_err());
    assert!(open_picture(&put("x.png", b"not a picture")).err().unwrap().0.contains("x.png"));
    assert!(open_picture(&put("x.sai2", b"SAI")).err().unwrap().0.contains("PSD"));
    assert!(open_picture(&dir.path().join("none.png")).err().unwrap().0.contains("見つかりません"));
    assert!(load(&put("x.gda", b"zip?")).err().unwrap().0.contains("x.gda"));
}

#[test]
fn updating_keeps_what_the_user_added() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.psd");
    let red = [255, 0, 0, 255];
    write(
        &path,
        vec![layer("背景", 0, 0, 20, 20, red), folder("キャラ", vec![layer("体", 0, 0, 10, 10, red), layer("髪", 0, 0, 5, 5, red)]), layer("手前", 0, 0, 5, 5, red)],
        pixels(20, 20, red),
    );
    let mut doc = Document::new("画面", 100, 100, None);
    let f = open_psd(&path).unwrap().to_folder(&mut doc, &path);
    let root = f.id;
    doc.screens[0].layers.push(f);
    let find = |doc: &Document, name: &str| {
        let mut id = None;
        doc.layer(root).unwrap().visit(&mut |l| {
            if l.name == name {
                id = Some(l.id)
            }
        });
        id
    };
    let body = find(&doc, "体").unwrap();
    // 体を動かして影を付け、体の上と、背景の上に文字などを挟む
    let l = doc.layer_mut(body).unwrap();
    l.xf.x = 30.0;
    l.effects.glow = Some(Glow { color: Color::WHITE, blur: 4.0 });
    for (name, under) in [("文字A", "体"), ("文字B", "体"), ("枠", "背景")] {
        let id = doc.new_id();
        let mut n = Layer::new(id, Content::Shape(Shape { kind: ShapeKind::Rect, w: 5.0, h: 5.0, radius: 0.0, fill: Fill::Solid(Color::WHITE), ..Default::default() }));
        n.name = name.into();
        let to = find(&doc, under).unwrap();
        doc.screens[0].layers.push(n);
        doc.move_layer(id, to, MoveTo::Above);
    }
    assert_eq!(names(doc.layer(root).unwrap().children()), ["背景", "枠", "キャラ", "  体", "  文字B", "  文字A", "  髪", "手前"]);

    // sai2で、体を塗り直し、髪を消し、帽子を足し、手前を隠した
    let green = [0, 255, 0, 255];
    let mut front = layer("手前", 0, 0, 5, 5, red);
    front.hidden = Some(true);
    write(&path, vec![layer("背景", 0, 0, 20, 20, red), folder("キャラ", vec![layer("体", 2, 2, 12, 12, green), layer("帽子", 0, 0, 5, 5, green)]), front], pixels(20, 20, red));
    let r = Refresh::layers(&mut doc, &path, &open_psd(&path).unwrap());
    assert_eq!((r.updated, r.added, r.removed), (1, vec!["帽子".to_string()], vec!["髪".to_string()]));
    assert_eq!(names(doc.layer(root).unwrap().children()), ["背景", "枠", "キャラ", "  体", "  文字B", "  文字A", "  帽子", "手前"]);
    let l = doc.layer(body).expect("体は同じレイヤーのまま");
    assert_eq!((l.xf.x, l.effects.glow.is_some()), (30.0, true));
    let Content::Image { asset, .. } = l.content else { panic!() };
    assert_eq!((doc.assets[&asset].origin, doc.assets[&asset].width, doc.assets[&asset].pixels[1]), ([2, 2], 12, 255));
    assert!(!doc.layer(find(&doc, "手前").unwrap()).unwrap().visible);
}

fn sample(dir: &Path) -> (Document, PathBuf) {
    let art = dir.join("絵.png");
    write_png(&art, 3, 2, &fill(3, 2, [9, 8, 7, 128])).unwrap();
    let p = open_picture(&art).unwrap();
    let mut doc = Document::new("画面1", 64, 48, Some(Color::hex(0x112233)));
    let a = doc.new_id();
    let source = Some(Source { path: art.clone(), layer: None });
    doc.assets.insert(a, Arc::new(Asset { name: "絵".into(), width: p.width, height: p.height, cut: None, warp: None, origin: [0, 0], source, pixels: p.pixels }));
    let id = doc.new_id();
    doc.screens[0].layers.push(Layer::new(id, Content::Image { asset: a, nine: None }));
    // 動く立ち絵の役割と動き
    doc.screens[0].layers[0].role = Some(Role::HairFront);
    let mut m = Motion { goal: Goal::Face, takes: presets(), skip: vec![Role::Nose], ..Default::default() };
    m.tune.wind = 1.25;
    m.joints.insert(Joint::Neck, [12.5, 30.0]);
    doc.screens[0].motion = Some(m);
    let id = doc.new_id();
    let mut t = Layer::new(
        id,
        Content::Text(Text {
            text: "月夜の\n魔法".into(),
            font: "BIZ UDPGothic".into(),
            weight: 400,
            size: 12.0,
            fill: Fill::Solid(Color::WHITE),
            align: Align::Start,
            vertical: true,
            line_height: 1.2,
            spacing: 0.0,
            ..Default::default()
        }),
    );
    t.effects = (STYLES[2].effects)(0.2);
    // 1文字ずつの見た目と、曲げ方も
    if let Content::Text(x) = &mut t.content {
        x.set_mark(0..3, |m| (m.size, m.rot, m.color) = (1.3, 12.0, Some(Color::hex(0xff8800))));
        x.bend = Bend { curve: Curve::Arc, amount: 0.4, slant: 0.1, ..Default::default() };
    }
    t.effects.inner = Some(Shadow::INNER);
    t.effects.rim = Some(Rim { angle: -30.0, ..Default::default() });
    t.effects.bevel = Some(Bevel::default());
    doc.screens[0].layers.push(t);
    // 絵の仕上げと、差分のフォルダ
    for kind in [FinishKind::Tint, FinishKind::Rays, FinishKind::Trace] {
        let id = doc.new_id();
        let mut l = Layer::new(id, Content::Finish(Finish { power: 0.4, angle: 12.0, ..Finish::new(kind) }));
        l.blend = kind.blend();
        doc.screens[0].layers.push(l);
    }
    let list: Vec<Layer> =
        (0..3).map(|i| Layer { visible: i != 1, keep: i == 2, ..Layer::new(doc.new_id(), Content::Shape(Shape { w: 4.0, h: 4.0, ..Default::default() })) }).collect();
    let id = doc.new_id();
    doc.screens[0].layers.push(Layer::new(id, Content::Folder(Folder { one: true, ..Folder::new(list) })));
    (doc, art)
}

#[test]
fn a_saved_work_opens_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let (mut doc, art) = sample(dir.path());
    // 使っていない絵は、保存に入れない
    let extra = doc.new_id();
    doc.assets.insert(extra, Arc::new(Asset { name: "余り".into(), width: 1, height: 1, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(vec![0; 4]) }));
    let path = dir.path().join("作品.gda");
    let saver = Saver::default();
    saver.save(&doc, &path, Some((1, 1, &[1, 2, 3, 255]))).unwrap();
    saver.save(&doc, &path, None).unwrap();
    let got = load(&path).unwrap();
    assert!(got.missing.is_empty());
    assert_eq!(got.document.assets.len(), 1);
    assert_eq!(got.document.screens, doc.screens);
    let r = |d: &Document| Renderer::new(fonts()).scenes(d).remove(0).flatten();
    assert_eq!(r(&got.document), r(&doc), "開き直しても同じ見た目");
    assert!(std::fs::read_dir(dir.path()).unwrap().all(|f| !f.unwrap().file_name().to_string_lossy().ends_with(".tmp")));

    // フォルダごと移しても、元の絵とのつながりが切れない
    let to = tempfile::tempdir().unwrap();
    for f in ["作品.gda", "絵.png"] {
        std::fs::rename(dir.path().join(f), to.path().join(f)).unwrap();
    }
    let got = load(&to.path().join("作品.gda")).unwrap();
    assert!(got.missing.is_empty());
    let a = got.document.assets.values().next().unwrap();
    assert_eq!(a.source.as_ref().unwrap().path.canonicalize().unwrap(), to.path().join("絵.png").canonicalize().unwrap());
    // 元の絵がなくなっても、作品は開ける
    std::fs::remove_file(to.path().join("絵.png")).unwrap();
    assert_eq!(load(&to.path().join("作品.gda")).unwrap().missing, [art]);
}

#[test]
fn drawings_masks_and_ruby_are_saved() {
    use gd_core::brush::{Tip, Trace, hide, paint};
    let dir = tempfile::tempdir().unwrap();
    let (mut doc, _) = sample(dir.path());
    let stroke = |x: f64, y: f64| {
        let mut t = Trace::new(Affine::IDENTITY, 0.5, 0.0, [-500, -500, 500, 500]);
        t.push(Tip { at: Point::new(x, y), size: 9.0, flow: 0.7 });
        t
    };
    // 画面の左上より外まで描いた絵
    let mut px = Cells::<4>::new(0);
    stroke(-3.0, 2.0).apply(&Cells::new(0), &mut px, paint(Color::rgb(200, 30, 90), 1.0));
    let id = doc.new_id();
    doc.screens[0].layers.push(Layer::new(id, Content::Paint { px: Arc::new(px) }));
    // 消しゴムで一部を隠した絵と、囲んだ所だけを残した文字と、全部を隠した空の絵
    for (i, base) in [(0, 0), (1, 255)] {
        let l = &mut doc.screens[0].layers[i];
        let mut m = l.new_mask();
        let mut h = Cells::<1>::new(base);
        if base == 0 {
            stroke(1.0, 1.0).apply(&Cells::new(0), &mut h, hide(1.0));
        } else {
            h.edit([-30, 0, 2, 20], |_, _, row| row.fill(0));
        }
        m.hide = Arc::new(h);
        l.mask = Some(m);
    }
    let id = doc.new_id();
    let mut l = Layer::new(id, Content::Paint { px: Arc::default() });
    l.mask = Some(Mask { hide: Arc::new(Cells::new(255)), ..l.new_mask() });
    doc.screens[0].layers.push(l);
    if let Content::Text(t) = &mut doc.screens[0].layers[1].content {
        t.set_ruby(0, 6, "つきよ");
    }

    let path = dir.path().join("作品.gda");
    let saver = Saver::default();
    saver.save(&doc, &path, None).unwrap();
    saver.save(&doc, &path, None).unwrap();
    let got = load(&path).unwrap().document;
    let (a, b) = (&doc.screens[0].layers, &got.screens[0].layers);
    let whole = [-256, -256, 256, 256];
    for (a, b) in a.iter().zip(b) {
        assert_eq!((a.xf, &a.effects), (b.xf, &b.effects));
        match (a.paint(), b.paint()) {
            (Some(a), Some(b)) => assert!(a.ink() == b.ink() && a.flat(whole) == b.flat(whole)),
            (a, b) => assert!(a.is_none() && b.is_none()),
        }
        match (&a.mask, &b.mask) {
            (Some(a), Some(b)) => assert!(a.at == b.at && a.hide.base() == b.hide.base() && a.hide.flat(whole) == b.hide.flat(whole)),
            (a, b) => assert!(a.is_none() && b.is_none()),
        }
    }
    assert!(matches!(&b[1].content, Content::Text(t) if t.ruby_of(0, 6) == Some("つきよ")));
    let r = |d: &Document| Renderer::new(fonts()).scenes(d).remove(0).flatten();
    assert_eq!(r(&got), r(&doc), "開き直しても同じ見た目");
}

#[test]
fn a_failed_save_leaves_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = sample(dir.path());
    let err = Saver::default().save(&doc, &dir.path().join("ない/作品.gda"), None).unwrap_err();
    assert!(err.0.contains("作品.gda"), "{err}");
}

#[test]
fn works_from_a_newer_version_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.gda");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    z.start_file("document.json", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut z, br#"{"version": 99, "document": {}}"#).unwrap();
    z.finish().unwrap();
    assert!(load(&path).err().unwrap().0.contains("更新"));
}

#[test]
fn saving_over_a_picture_is_noticed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut doc, art) = sample(dir.path());
    let (tx, rx) = mpsc::channel();
    let mut w = Watcher::new(move |p| drop(tx.send(p)));
    w.set(sources(&doc));
    let wait = |what: &str| {
        let end = Instant::now() + Duration::from_secs(10);
        assert_eq!(rx.recv_timeout(end - Instant::now()).unwrap_or_else(|_| panic!("{what}に気づかない")), art);
        while rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
    };
    std::fs::write(&art, png(5, 5, &fill(5, 5, [1, 2, 3, 255]), true).unwrap()).unwrap();
    wait("直接の上書き");
    let r = Refresh::picture(&mut doc, &art, &open_picture(&art).unwrap());
    assert_eq!((r.updated, doc.assets.values().next().unwrap().width), (1, 5));
    assert_eq!(Refresh::picture(&mut doc, &art, &open_picture(&art).unwrap()).updated, 0, "同じ内容なら何もしない");
    // 別名で書いてから置き換える保存
    write_png(&art, 6, 6, &fill(6, 6, [1, 2, 3, 255])).unwrap();
    wait("置き換え");
    w.set(vec![]);
    std::fs::write(&art, b"x").unwrap();
    assert!(rx.recv_timeout(Duration::from_millis(400)).is_err(), "見張りをやめたら知らせない");
}

#[test]
fn exported_pictures_have_the_asked_size() {
    let dir = tempfile::tempdir().unwrap();
    // 左半分が赤、右半分が透明
    let px: Vec<u8> = (0..40 * 20).flat_map(|i| if i % 40 < 20 { [255, 0, 0, 255] } else { [0, 255, 0, 0] }).collect();
    let png = dir.path().join("a.png");
    write_picture(&png, 40, 20, px.clone(), Some((20, 10)), Some(300.0), Format::Png).unwrap();
    let p = open_picture(&png).unwrap();
    assert_eq!((p.width, p.height), (20, 10));
    assert!(p.pixels.chunks_exact(4).all(|p| p[1] == 0), "透明な所の緑がにじまない");
    // 半分に縮めたので、300dpiの絵は150dpi（1mあたり5906画素）になる
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(bytes[37..41], *b"pHYs");
    assert_eq!(bytes[41..50], [0, 0, 23, 18, 0, 0, 23, 18, 1]);
    let jpg = dir.path().join("a.jpg");
    write_picture(&jpg, 40, 20, px, None, Some(350.0), Format::Jpeg).unwrap();
    // JFIFの、細かさの単位（1＝インチ）と値
    assert_eq!(std::fs::read(&jpg).unwrap()[13..18], [1, 1, 94, 1, 94]);
    let p = open_picture(&jpg).unwrap();
    assert!(p.pixels[39 * 4 + 1] > 240, "透明な所は白になる");
}

/// 透明にした絵は、開き直しても、元の絵から調整し直せる。
#[test]
fn a_cut_picture_keeps_its_original() {
    let dir = tempfile::tempdir().unwrap();
    let (mut doc, art) = sample(dir.path());
    let px: Vec<u8> = (0..400).flat_map(|i| if (5..15).contains(&(i % 20)) && (5..15).contains(&(i / 20)) { [200, 30, 40, 255] } else { [255; 4] }).collect();
    write_png(&art, 20, 20, &px).unwrap();
    let id = *doc.assets.keys().next().unwrap();
    Refresh::picture(&mut doc, &art, &open_picture(&art).unwrap());
    let how = doc.assets[&id].guess_back().how;
    let a = doc.assets[&id].with_cut(Some(how.clone()));
    doc.assets.insert(id, Arc::new(a));
    let path = dir.path().join("作品.gda");
    Saver::default().save(&doc, &path, None).unwrap();
    let got = load(&path).unwrap().document;
    let (a, b) = (&doc.assets[&id], &got.assets[&id]);
    assert_eq!((b.raw(), &b.pixels, &b.cut.as_ref().unwrap().how), (a.raw(), &a.pixels, &how));
    assert_eq!((b.pixels[3], b.raw()[3]), (0, 255));
    // 同じ絵なら読み直さない。変わっていれば、同じやり方で透明にし直す
    let mut got = got;
    assert_eq!(Refresh::picture(&mut got, &art, &open_picture(&art).unwrap()).updated, 0);
    write_png(&art, 20, 10, &px[..800]).unwrap();
    assert_eq!(Refresh::picture(&mut got, &art, &open_picture(&art).unwrap()).updated, 1);
    let c = &got.assets[&id];
    assert_eq!((c.height, c.pixels[3], c.pixels[(9 * 20 + 9) * 4 + 3], c.cut.as_ref().unwrap().raw.len()), (10, 0, 255, 800));
    // 透明にする前の絵が抜けていても、今の見た目で開ける
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut out = zip::ZipWriter::new(std::fs::File::create(dir.path().join("欠け.gda")).unwrap());
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i).unwrap();
        if !f.name().unwrap().ends_with(".raw.png") {
            out.raw_copy_file(f).unwrap();
        }
    }
    out.finish().unwrap();
    let got = load(&dir.path().join("欠け.gda")).unwrap().document;
    assert!(got.assets[&id].cut.is_none() && got.assets[&id].pixels == a.pixels);
}

/// レイヤーを分けた絵で、左上に描き足して範囲が変わっても、クリックで消した所はずれない。
#[test]
fn cut_spots_stay_when_a_layer_grows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.psd");
    let (skin, white, ink) = ([250, 210, 190, 255], [255; 4], [0, 0, 0, 255]);
    // 画面の(8,8)から4×4が白い穴、(1,1)から3×3が別の白。残りは肌色
    let put = |x0: i32, y0: i32, hole: [u8; 4]| {
        let (w, h) = ((20 - x0) as u32, (20 - y0) as u32);
        let mut l = layer("体", x0, y0, w, h, skin);
        for (i, c) in l.image_data.as_mut().unwrap().data.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as i32 % w as i32 + x0, i as i32 / w as i32 + y0);
            let within = |a: i32, n: i32| (a..a + n).contains(&x) && (a..a + n).contains(&y);
            if within(8, 4) {
                c.copy_from_slice(&hole);
            } else if within(1, 3) {
                c.copy_from_slice(&white);
            }
        }
        write(&path, vec![l], pixels(20, 20, skin));
    };
    put(6, 6, white);
    let mut doc = Document::new("画面", 100, 100, None);
    let f = open_psd(&path).unwrap().to_folder(&mut doc, &path);
    let root = f.id;
    doc.screens[0].layers.push(f);
    let body = |doc: &Document| doc.assets[&doc.layer(root).unwrap().children()[0].asset().unwrap()].clone();
    // 画面の座標の画素が透明か
    let gone = |doc: &Document, x: i32, y: i32| {
        let a = body(doc);
        a.pixels[(((y - a.origin[1]) * a.width as i32 + x - a.origin[0]) * 4 + 3) as usize] == 0
    };
    let a = body(&doc);
    let id = doc.layer(root).unwrap().children()[0].asset().unwrap();
    let how = Cut::Back { color: Color([255, 255, 255, 0]), limit: 4.0, all: false, spots: vec![a.spot(3, 3)] };
    doc.assets.insert(id, Arc::new(a.with_cut(Some(how))));
    assert!(gone(&doc, 9, 9) && !gone(&doc, 7, 7));

    put(0, 0, white);
    let r = Refresh::layers(&mut doc, &path, &open_psd(&path).unwrap());
    assert_eq!((r.updated, r.kept, body(&doc).origin), (1, 0, [0, 0]));
    assert!(gone(&doc, 9, 9) && !gone(&doc, 2, 2) && !gone(&doc, 7, 7));
    // 穴に別の色を描いたら、そこは消さずに知らせる。続けて保存しても、知らせるのは1回
    for kept in [1, 0] {
        put(0, 0, if kept == 1 { ink } else { [0, 0, 90, 255] });
        let r = Refresh::layers(&mut doc, &path, &open_psd(&path).unwrap());
        assert_eq!((r.kept, gone(&doc, 9, 9), gone(&doc, 2, 2)), (kept, false, false));
    }
}

/// 変形した絵は、開き直しても元の画素から直せる。sai2で描き直しても、変形は残る。
#[test]
fn a_bent_picture_keeps_its_original_and_follows_updates() {
    use gd_core::{
        Field,
        kurbo::{Affine, Vec2},
    };
    let dir = tempfile::tempdir().unwrap();
    let (mut doc, art) = sample(dir.path());
    let px: Vec<u8> = (0..1600).flat_map(|i| if (10..30).contains(&(i % 40)) && (10..30).contains(&(i / 40)) { [200, 30, 40, 255] } else { [255; 4] }).collect();
    write_png(&art, 40, 40, &px).unwrap();
    let id = *doc.assets.keys().next().unwrap();
    Refresh::picture(&mut doc, &art, &open_picture(&art).unwrap());
    let a = doc.assets[&id].clone();
    let f = Field::still(a.rect(), Affine::IDENTITY, 40.0).then(|_, p| p + Vec2::new(12.0, p.x * 0.25));
    let a = a.with_cut(Some(a.guess_back().how)).bent(Some(Arc::new(f)));
    doc.assets.insert(id, Arc::new(a));
    let path = dir.path().join("作品.gda");
    Saver::default().save(&doc, &path, None).unwrap();
    let mut got = load(&path).unwrap().document;
    let (a, b) = (&doc.assets[&id], &got.assets[&id]);
    assert_eq!((&a.pixels, a.origin, &a.flat().pixels, a.raw()), (&b.pixels, b.origin, &b.flat().pixels, b.raw()));
    assert_eq!((b.flat().width, b.flat().cut.is_some(), b.cut.is_some()), (40, true, false));
    // 同じ絵なら読み直さない
    assert_eq!(Refresh::picture(&mut got, &art, &open_picture(&art).unwrap()).updated, 0);
    let blue: Vec<u8> = px.chunks(4).flat_map(|p| if p[1] == 30 { [20, 30, 220, 255] } else { [255; 4] }).collect();
    write_png(&art, 40, 40, &blue).unwrap();
    assert_eq!(Refresh::picture(&mut got, &art, &open_picture(&art).unwrap()).updated, 1);
    let c = &got.assets[&id];
    assert_eq!((c.field().is_some(), c.width, c.origin, c.flat().cut.is_some()), (true, b_width(&doc, id), doc.assets[&id].origin, true));
    let p = c.field().unwrap().at(gd_core::kurbo::Point::new(20.0, 20.0));
    let i = ((p.y as i32 - c.origin[1]) as usize * c.width as usize + (p.x as i32 - c.origin[0]) as usize) * 4;
    assert_eq!(c.pixels[i..i + 4], [20, 30, 220, 255]);
    // 元の絵が抜けていても、今の見た目で開ける
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut out = zip::ZipWriter::new(std::fs::File::create(dir.path().join("欠け.gda")).unwrap());
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i).unwrap();
        if !f.name().unwrap().ends_with(".flat.png") {
            out.raw_copy_file(f).unwrap();
        }
    }
    out.finish().unwrap();
    let got = load(&dir.path().join("欠け.gda")).unwrap().document;
    assert!(got.assets[&id].warp.is_none() && got.assets[&id].pixels == doc.assets[&id].pixels);
}
fn b_width(d: &Document, id: u64) -> u32 {
    d.assets[&id].width
}
