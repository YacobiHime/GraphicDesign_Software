//! 素材のファイルの読み込み。

use ag_psd::{
    ase::{Ase, AseColor, AseColorType, AseColorValue, AseEntry, AseGroup},
    csh::{Csh, CshShape},
    descriptor::{Descriptor, DescriptorValue as V, write_descriptor_structure},
    psd::{BezierKnot, BezierPath, BooleanOperation, FillRule, LayerVectorMask},
    writer::{create_writer, get_writer_buffer},
};
use gd_core::{Color, Fill, brush::Nib, kurbo::Shape as _};
use gd_io::pack::*;

fn read(name: &str, bytes: &[u8], want: Want) -> gd_io::Result<Pack> {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join(name);
    std::fs::write(&p, bytes).unwrap();
    open_pack(&p, want)
}
fn colors(p: &Pack) -> Vec<(String, String, String)> {
    p.list.iter().map(|f| (f.name.clone(), f.group.clone(), if let Stuff::Color(c) = f.stuff { c.to_hex() } else { panic!() })).collect()
}
fn row(n: &str, g: &str, c: &str) -> (String, String, String) {
    (n.into(), g.into(), c.into())
}
fn utf16(s: &str) -> Vec<u8> {
    let u: Vec<u16> = s.encode_utf16().chain([0]).collect();
    (u.len() as u32).to_be_bytes().into_iter().chain(u.into_iter().flat_map(u16::to_be_bytes)).collect()
}

fn ase() -> Vec<u8> {
    let c = |name: &str, color| AseColor { name: name.into(), color };
    let type_ = AseColorType::Normal;
    ag_psd::write_ase(&Ase {
        colors: vec![
            AseEntry::Color(c("赤", AseColorValue::Rgb { r: 1.0, g: 0.0, b: 0.0, type_ })),
            AseEntry::Group(AseGroup {
                name: "印刷".into(),
                colors: vec![
                    c("青緑", AseColorValue::Cmyk { c: 1.0, m: 0.0, y: 0.0, k: 0.0, type_ }),
                    c("灰", AseColorValue::Gray { k: 0.5, type_ }),
                    c("白", AseColorValue::Lab { l: 1.0, a: 0.0, b: 0.0, type_ }),
                ],
            }),
        ],
    })
}
fn aco() -> Vec<u8> {
    let list: [(u16, [u16; 4], &str); 4] = [(0, [65535, 0, 0, 0], "赤"), (1, [21845, 65535, 65535, 0], "緑"), (2, [65535, 65535, 65535, 0], "黒"), (8, [0, 0, 0, 0], "白")];
    let mut b = vec![];
    for v in [1u16, 2] {
        b.extend([v, list.len() as u16].into_iter().flat_map(u16::to_be_bytes));
        for (space, c, name) in list {
            b.extend([space, c[0], c[1], c[2], c[3]].into_iter().flat_map(u16::to_be_bytes));
            if v == 2 {
                b.extend(utf16(name));
            }
        }
    }
    b
}
/// 名前と、色の種類と値から作る
fn raw_ase(list: &[(&str, &[u8; 4], &[f32])]) -> Vec<u8> {
    let mut b = [b"ASEF".as_slice(), &[0, 1, 0, 0], &(list.len() as u32).to_be_bytes()].concat();
    for (name, space, v) in list {
        let u: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut one = (u.len() as u16).to_be_bytes().to_vec();
        one.extend(u.into_iter().flat_map(u16::to_be_bytes));
        one.extend(*space);
        one.extend(v.iter().flat_map(|v| v.to_be_bytes()));
        one.extend([0, 2]);
        b.extend([0, 1]);
        b.extend((one.len() as u32).to_be_bytes());
        b.extend(one);
    }
    b
}
/// 新しい形のブラシ。先端の絵は1つ
fn new_abr() -> Vec<u8> {
    let unit = |units: &str, value| V::UnitDouble(ag_psd::descriptor::UnitDoubleValue { units: units.into(), value });
    let shape = |class: &str, size: f64, spacing: f64, more: &[(&str, V)]| {
        let mut d = Descriptor::new("", class);
        d.set("Dmtr", unit("Pixels", size)).set("Angl", unit("Angle", 30.0)).set("Spcn", unit("Percent", spacing)).set("Intr", V::Boolean(true));
        for (k, v) in more {
            d.set(*k, v.clone());
        }
        d
    };
    let pc = |v| unit("Percent", v);
    let shapes = [
        ("右向き", shape("sampledBrush", 6.0, 150.0, &[("Rndn", pc(40.0)), ("Nm  ", V::Text("x".into())), ("sampledData", V::Text("tip".into()))])),
        ("左向き", shape("sampledBrush", 6.0, 25.0, &[("Rndn", pc(100.0)), ("flipX", V::Boolean(true)), ("sampledData", V::Text("tip".into()))])),
        ("行方不明", shape("sampledBrush", 6.0, 25.0, &[("Rndn", pc(100.0)), ("sampledData", V::Text("none".into()))])),
        (
            "毛",
            shape(
                "dBrush",
                36.0,
                2.0,
                &[("Shp ", V::Integer(6))]
                    .map(|(k, v)| (k, v))
                    .into_iter()
                    .chain(["Dnst", "Lngt", "clumping", "thickness", "stiffness"].map(|k| (k, pc(50.0))))
                    .collect::<Vec<_>>(),
            ),
        ),
    ];
    let list = shapes.map(|(name, s)| {
        let mut d = Descriptor::new("", "brushPreset");
        d.set("Nm  ", V::Text(name.into())).set("Brsh", V::Descriptor(s)).set("useTipDynamics", V::Boolean(false));
        V::Descriptor(d)
    });
    let mut top = Descriptor::new("", "null");
    top.set("Brsh", V::List(list.into()));
    let mut w = create_writer(4096);
    write_descriptor_structure(&mut w, &top);
    let desc = [16u32.to_be_bytes().to_vec(), get_writer_buffer(&w)].concat();
    let mut tip = b"\x03tip".to_vec();
    tip.extend([0; 10]);
    tip.extend([0i32, 0, 1, 3].into_iter().flat_map(i32::to_be_bytes));
    tip.extend([0, 8, 0, 10, 20, 30]);
    let mut samp = (tip.len() as u32).to_be_bytes().to_vec();
    samp.extend(&tip);
    samp.resize(samp.len().next_multiple_of(4), 0);
    let mut b = [0, 6, 0, 1].to_vec();
    for (k, v) in [(b"samp", samp), (b"desc", desc)] {
        b.extend(b"8BIM");
        b.extend(k);
        b.extend((v.len() as u32).to_be_bytes());
        b.extend(v);
    }
    b
}
const GPL: &str = "\u{feff}GIMP Palette\r\nName: 肌\r\nColumns: 4\r\n# 説明\r\n255 224 189\t明るい肌\r\n 32  28  22 Untitled\r\n300 0 0 だめ\r\n";

fn grd() -> Vec<u8> {
    let color = |r: f64, g: f64, b: f64| {
        let mut d = Descriptor::new("", "RGBC");
        d.set("Rd  ", V::Double(r)).set("Grn ", V::Double(g)).set("Bl  ", V::Double(b));
        V::Descriptor(d)
    };
    let stop = |c, at: i32, mid: i32| {
        let mut d = Descriptor::new("", "Clrt");
        d.set("Clr ", c).set("Type", V::Enum("Clry.UsrS".into())).set("Lctn", V::Integer(at)).set("Mdpn", V::Integer(mid));
        V::Descriptor(d)
    };
    let clear = |o: f64, at: i32| {
        let mut d = Descriptor::new("", "TrnS");
        d.set("Opct", V::UnitDouble(ag_psd::descriptor::UnitDoubleValue { units: "Percent".into(), value: o })).set("Lctn", V::Integer(at)).set("Mdpn", V::Integer(50));
        V::Descriptor(d)
    };
    let ramp = |name: &str, colors: Vec<V>, clears: Vec<V>| {
        let mut g = Descriptor::new("Gradient", "Grdn");
        g.set("Nm  ", V::Text(name.into())).set("GrdF", V::Enum("GrdF.CstS".into())).set("Intr", V::Double(4096.0)).set("Clrs", V::List(colors)).set("Trns", V::List(clears));
        let mut d = Descriptor::new("", "Grdn");
        d.set("Grad", V::Descriptor(g));
        V::Descriptor(d)
    };
    let mut top = Descriptor::new("", "null");
    top.set(
        "GrdL",
        V::List(vec![
            ramp(
                "$$$/Presets/Gradients/RedBlue=赤から青",
                vec![stop(color(255.0, 0.0, 0.0), 0, 50), stop(color(0.0, 0.0, 255.0), 4096, 50)],
                vec![clear(100.0, 0), clear(0.0, 4096)],
            ),
            ramp("3色", vec![stop(color(255.0, 0.0, 0.0), 0, 50), stop(color(0.0, 255.0, 0.0), 1024, 50), stop(color(0.0, 0.0, 255.0), 4096, 50)], vec![]),
            ramp("にじ", (0..12).map(|i| stop(color(i as f64 * 20.0, 255.0 - i as f64 * 20.0, (i % 2) as f64 * 255.0), i * 372, 50)).collect(), vec![]),
        ]),
    );
    let mut w = create_writer(4096);
    write_descriptor_structure(&mut w, &top);
    let mut b = b"8BGR".to_vec();
    b.extend(5u16.to_be_bytes());
    b.extend(16u32.to_be_bytes());
    b.extend(get_writer_buffer(&w));
    b
}
fn pat() -> Vec<u8> {
    // 2×2で、赤・緑・青・白。同じ物を2つ続ける
    let planes = [[255u8, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]];
    let mut b = b"8BPT".to_vec();
    b.extend(1u16.to_be_bytes());
    b.extend(2u32.to_be_bytes());
    for name in ["市松", "その2"] {
        b.extend([1u32, 3].into_iter().flat_map(u32::to_be_bytes));
        b.extend([0, 2, 0, 2]);
        b.extend(utf16(name));
        b.extend(b"\x03abc");
        let mut body: Vec<u8> = [0u32, 0, 2, 2, 24].into_iter().flat_map(u32::to_be_bytes).collect();
        for p in planes {
            body.extend([1u32, 4 + 16 + 3 + 4, 8, 0, 0, 2, 2].into_iter().flat_map(u32::to_be_bytes));
            body.extend([0, 8, 0]);
            body.extend(p);
        }
        // 使っていない分
        body.extend([0; 4 * 23]);
        b.extend([3, body.len() as u32].into_iter().flat_map(u32::to_be_bytes));
        b.extend(body);
    }
    b
}
fn csh() -> Vec<u8> {
    let square = |a: f64, b: f64, operation| BezierPath {
        open: false,
        operation,
        knots: [(a, a), (b, a), (b, b), (a, b)].into_iter().map(|(x, y)| BezierKnot { linked: false, points: vec![x, y, x, y, x, y] }).collect(),
        fill_rule: FillRule::EvenOdd,
    };
    let shape = |name: &str, paths| CshShape { name: name.into(), id: "id".into(), width: 100, height: 100, mask: LayerVectorMask { paths, ..Default::default() } };
    ag_psd::write_csh(&Csh {
        shapes: vec![
            shape("枠", vec![square(0.0, 100.0, Some(BooleanOperation::Combine)), square(25.0, 75.0, Some(BooleanOperation::Subtract))]),
            // 同じ所に足す物は、内側にあっても穴にしない
            shape("べた", vec![square(0.0, 100.0, Some(BooleanOperation::Combine)), square(25.0, 75.0, Some(BooleanOperation::Combine))]),
        ],
    })
}
/// 丸と、絵の先端を1つずつ持つ、古い形のブラシ
fn abr(version: u16) -> Vec<u8> {
    let mut b: Vec<u8> = [version, 2, 1].into_iter().flat_map(u16::to_be_bytes).collect();
    b.extend(14u32.to_be_bytes());
    b.extend([0; 4]);
    b.extend([40i16, 20, 50, 30, 80].into_iter().flat_map(i16::to_be_bytes));
    b.extend(2u16.to_be_bytes());
    let mut one = vec![0; 4];
    one.extend(25i16.to_be_bytes());
    if version == 2 {
        one.extend(utf16("草"));
    }
    one.push(1);
    one.extend([0; 8]);
    one.extend([0i32, 0, 3, 8].into_iter().flat_map(i32::to_be_bytes));
    one.extend(8u16.to_be_bytes());
    one.push(1);
    // 1段目は空、2段目は同じ値の続き、3段目はそのままの値
    let rows: [&[u8]; 3] = [&[249, 0], &[249, 200], &[7, 1, 2, 3, 4, 5, 6, 7, 255]];
    one.extend(rows.iter().flat_map(|r| (r.len() as u16).to_be_bytes()));
    one.extend(rows.concat());
    b.extend((one.len() as u32).to_be_bytes());
    b.extend(one);
    b
}

#[test]
fn swatches() {
    let p = read("印刷用.ase", &ase(), Want::Tile).unwrap();
    assert_eq!(colors(&p), [row("赤", "", "#ff0000"), row("青緑", "印刷", "#00ffff"), row("灰", "印刷", "#808080"), row("白", "印刷", "#ffffff")]);
    let p = read("a.aco", &aco(), Want::Tile).unwrap();
    assert_eq!(colors(&p), [row("赤", "", "#ff0000"), row("緑", "", "#00ff00"), row("黒", "", "#000000"), row("白", "", "#ffffff")]);
    let p = read("a.GPL", GPL.as_bytes(), Want::Tile).unwrap();
    assert_eq!(colors(&p), [row("明るい肌", "", "#ffe0bd"), row("#201c16", "", "#201c16")]);
}

/// 実物で見つかった、書き方の違い。
#[test]
fn swatches_as_other_programs_write_them() {
    let p = read(
        "a.ase",
        &raw_ase(&[("明", b"GRAY", &[0.8]), ("赤", b"LAB ", &[0.5429, 80.81, 69.89]), ("謎", b"HSV ", &[1.0]), ("明", b"Gray", &[0.8]), ("明", b"RGB ", &[1.0, 0.8, 0.0])]),
        Want::Tile,
    )
    .unwrap();
    // 同じ物は1つにする
    assert_eq!((colors(&p), p.missed), (vec![row("明", "", "#cccccc"), row("赤", "", "#ff0000"), row("明", "", "#ffcc00")], 1));
    let aco = |list: &[[u16; 5]]| [1, list.len() as u16].into_iter().chain(list.iter().flatten().copied()).flat_map(u16::to_be_bytes).collect::<Vec<_>>();
    let all = |b: &[u8]| colors(&read("a.aco", b, Want::Tile).unwrap()).into_iter().map(|c| c.2).collect::<Vec<_>>();
    // グレーは、インクの量
    assert_eq!(all(&aco(&[[8, 0, 0, 0, 0], [8, 1000, 0, 0, 0], [8, 10000, 0, 0, 0]])), ["#ffffff", "#e6e6e6", "#000000"]);
    assert_eq!(all(&aco(&[[7, 5429, 8081, 6989, 0], [7, 0, 0, 0, 0]])), ["#ff0000", "#000000"]);
    // Kritaの書いた物
    assert_eq!(all(&aco(&[[7, 50660, 53455, 35579, 0], [7, 32768, 32768, 0, 0]])), ["#ff0000", "#000000"]);
    let e = read("a.ase", &[9, 0, 0, 0, 0xe0, 0xa5, 1, 0], Want::Tile).unwrap_err();
    assert!(e.0.contains("Aseprite"), "{e}");
}

#[test]
fn gradients() {
    let p = read("a.grd", &grd(), Want::Tile).unwrap();
    let get = |i: usize| {
        let Stuff::Ramp(Fill::Gradient { a, b, mid, .. }) = p.list[i].stuff else { panic!() };
        (p.list[i].name.clone(), a, b, mid.as_slice().to_vec())
    };
    assert_eq!(get(0), ("赤から青".into(), Color([255, 0, 0, 255]), Color([0, 0, 255, 0]), vec![]));
    assert_eq!(get(1), ("3色".into(), Color([255, 0, 0, 255]), Color([0, 0, 255, 255]), vec![(0.25, Color([0, 255, 0, 255]))]));
    // 色が多すぎる物は、使える数まで減らす
    assert_eq!(get(2).3.len(), 6);
}

#[test]
fn patterns_and_pictures() {
    let p = read("a.pat", &pat(), Want::Tile).unwrap();
    assert_eq!(p.list.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["市松", "その2"]);
    for f in &p.list {
        let Stuff::Tile { width, height, pixels } = &f.stuff else { panic!() };
        assert_eq!((*width, *height, pixels.as_slice()), (2, 2, [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255].as_slice()));
    }
    // GIMPの柄。灰色と透明度の2つを持つ物
    let mut b: Vec<u8> = [28u32, 1, 2, 1, 2].into_iter().flat_map(u32::to_be_bytes).collect();
    b.extend(b"GPATabc\0\x10\xff\x20\x80");
    let p = read("a.pat", &b, Want::Tile).unwrap();
    assert!(matches!(&p.list[0].stuff, Stuff::Tile { width: 2, height: 1, pixels } if pixels == &[16, 16, 16, 255, 32, 32, 32, 128]) && p.list[0].name == "abc");
    // 黒地に白、白地に黒、透明な絵の、どれも形の所が濃くなる
    let png = |back: [u8; 4], ink: [u8; 4]| {
        let px: Vec<u8> = (0..400).flat_map(|i| if (5..9).contains(&(i % 20)) && (5..15).contains(&(i / 20)) { ink } else { back }).collect();
        gd_io::png(20, 20, &px, true).unwrap()
    };
    for (back, ink) in [([0, 0, 0, 255], [255; 4]), ([255; 4], [0, 0, 0, 255]), ([0; 4], [90, 200, 90, 255])] {
        let p = read("先.png", &png(back, ink), Want::Tip).unwrap();
        let Stuff::Brush(b) = &p.list[0].stuff else { panic!() };
        assert_eq!((p.list[0].name.as_str(), b.size), ("先", 10.0));
        assert_eq!(b.tip, Some((4, 10, vec![255; 40])));
    }
    assert!(read("空.png", &png([0; 4], [0; 4]), Want::Tip).is_err());
}

#[test]
fn shapes() {
    let area =
        |f: &Found| if let Stuff::Figure(s) = &f.stuff { (s.w, s.h, s.path().winding((50.0, 50.0).into()) != 0, s.path().winding((10.0, 10.0).into()) != 0) } else { panic!() };
    let p = read("a.csh", &csh(), Want::Tile).unwrap();
    assert_eq!((p.list[0].name.as_str(), p.list[1].name.as_str()), ("枠", "べた"));
    assert_eq!((area(&p.list[0]), area(&p.list[1])), ((100.0, 100.0, false, true), (100.0, 100.0, true, true)));
    let svg = |body: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 50 50">{body}</svg>"#);
    let p = read("輪.svg", svg(r#"<path fill-rule="evenodd" d="M0 0H50V50H0Z M10 10H40V40H10Z"/>"#).as_bytes(), Want::Tile).unwrap();
    assert_eq!((p.list[0].name.as_str(), area(&p.list[0])), ("輪", (100.0, 100.0, false, true)));
    // 回る向きの違う形が重なっても、打ち消し合わない
    let p = read("a.svg", svg(r#"<path d="M0 0H50V50H0Z"/><path d="M10 10V40H40V10Z"/>"#).as_bytes(), Want::Tile).unwrap();
    assert_eq!(area(&p.list[0]), (100.0, 100.0, true, true));
    assert!(read("a.svg", svg("").as_bytes(), Want::Tile).is_err());
}

#[test]
fn old_brushes() {
    for v in [1, 2] {
        let p = read("筆.abr", &abr(v), Want::Tip).unwrap();
        let get = |i: usize| if let Stuff::Brush(b) = &p.list[i].stuff { (**b).clone() } else { panic!() };
        let (round, grass) = (get(0), get(1));
        let s = round.stamp.unwrap();
        assert_eq!((p.list[0].name.as_str(), round.size, s.gap, s.flat, s.angle), ("筆 1", 20.0, 0.4, 0.5, -30.0));
        assert!((round.soft - 0.2).abs() < 1e-9);
        assert_eq!((p.list[1].name.as_str(), grass.size, grass.stamp.unwrap().gap), (if v == 1 { "筆 2" } else { "草" }, 8.0, 0.25));
        assert_eq!(grass.tip, Some((8, 2, [vec![200; 8], vec![1, 2, 3, 4, 5, 6, 7, 255]].concat())));
    }
}

#[test]
fn brushes() {
    let p = read("筆.abr", &new_abr(), Want::Tip).unwrap();
    let all: Vec<_> = p
        .list
        .iter()
        .map(|f| {
            let Stuff::Brush(b) = &f.stuff else { panic!() };
            let s = b.stamp.unwrap();
            (f.name.as_str(), b.size, s.nib, s.gap, s.flat, s.angle, b.tip.clone())
        })
        .collect();
    let tip = |a: [u8; 3]| Some((3, 1, a.to_vec()));
    assert_eq!(
        all,
        [
            ("右向き", 6.0, Nib::Round, 1.5, 0.4, -30.0, tip([10, 20, 30])),
            ("左向き", 6.0, Nib::Round, 0.25, 1.0, -30.0, tip([30, 20, 10])),
            ("毛", 36.0, Nib::Bristle, 0.02, 0.35, -30.0, None),
        ]
    );
    assert_eq!((p.missed, p.near), (1, 1));
}

/// 途中で切れた物や、でたらめに書き換わった物を読んでも、止まらない。
#[test]
fn broken_files_do_not_stop_the_program() {
    std::panic::set_hook(Box::new(|_| {}));
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 50 50"><path d="M0 0H50V50H0Z M10 10H40V40H10Z"/></svg>"#.to_vec();
    let files = [
        ("a.ase", ase()),
        ("a.aco", aco()),
        ("a.gpl", GPL.into()),
        ("a.grd", grd()),
        ("a.pat", pat()),
        ("a.csh", csh()),
        ("a.abr", abr(1)),
        ("a.abr", abr(2)),
        ("a.abr", new_abr()),
        ("a.svg", svg),
    ];
    let mut seed = 9u64;
    let mut any = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n.max(1)
    };
    let dir = tempfile::tempdir().unwrap();
    for (name, good) in &files {
        for i in 0..150 {
            let mut b = good.clone();
            if i % 3 == 0 {
                b.truncate(any(b.len()));
            }
            for _ in 0..any(6) {
                let at = any(b.len());
                if let Some(v) = b.get_mut(at) {
                    *v = [0, 255, 127, any(256) as u8][any(4)];
                }
            }
            let p = dir.path().join(name);
            std::fs::write(&p, b).unwrap();
            let _ = open_pack(&p, Want::Tip);
        }
    }
    let _ = std::panic::take_hook();
}

#[test]
#[ignore = "手元のファイルを調べる"]
fn look() {
    for p in std::env::var("GD_PACKS").unwrap().split(':').filter(|s| !s.is_empty()) {
        for want in [Want::Tile, Want::Tip] {
            match open_pack(p.as_ref(), want) {
                Ok(k) => {
                    eprintln!("== {p} {}個 除いた{}", k.list.len(), k.missed);
                    for f in &k.list {
                        match &f.stuff {
                            Stuff::Brush(b) => eprintln!(
                                "{} / {} {:?} tip {:?}",
                                f.name,
                                f.group,
                                gd_core::brush::Stamp::clone(&b.stamp.unwrap_or_default()),
                                (b.size, b.opacity, b.soft, b.grain, b.by_size, b.by_flow, b.tip.as_ref().map(|t| (t.0, t.1)))
                            ),
                            Stuff::Tile { width, height, .. } => eprintln!("{} {width}x{height}", f.name),
                            Stuff::Figure(s) => eprintln!("{} {}x{} {}", f.name, s.w, s.h, s.nodes().len()),
                            o => eprintln!("{} / {} {o:?}", f.name, f.group),
                        }
                    }
                }
                Err(e) => eprintln!("== {p} だめ {e}"),
            }
        }
    }
}
