//! 動く立ち絵の、見本の人。sai2で描く時の下書きと、試す時の絵に使う。

use kurbo::{BezPath, Shape as _};

use crate::{BlendMode, Color, Content, Document, Fill, Folder, Layer, Motion, Role, Shape, Xf};

/// 見本の人。1000×1200の、透明な画面に描く。どのレイヤーにも役割が付いている。
pub fn figure() -> Document {
    let mut d = Document::new("立ち絵", 1000, 1200, None);
    let c = Color::hex;
    let mut out: Vec<Layer> = vec![];
    let mut add = |role: Role, name: &str, svg: &str, fill: Fill| -> usize {
        let p = BezPath::from_svg(svg).expect("見本の線は正しい");
        let s = Shape { fill, ..Shape::from_path(&p) };
        let o = p.bounding_box().origin();
        let mut l = Layer::new(d.new_id(), Content::Shape(s));
        (l.xf, l.name, l.role) = (Xf::at(o.x, o.y), name.into(), Some(role));
        out.push(l);
        out.len() - 1
    };
    let solid = |v| Fill::Solid(c(v));
    let ink = solid(0x3a2238);
    use Role::*;
    add(HairBack, "後ろ髪", "M300 400C250 620 240 820 290 960C420 1000 580 1000 710 960C760 820 750 620 700 400C680 180 320 180 300 400Z", Fill::grad(c(0x4b3566), c(0x7b558f)));
    add(Arm, "腕 左", "M330 760C270 780 240 860 222 980C212 1060 208 1130 206 1200H300C304 1110 316 1000 350 900Z", Fill::grad(c(0xe9edf8), c(0xbfc9e6)));
    add(Arm, "腕 右", "M670 760C730 780 760 860 778 980C788 1060 792 1130 794 1200H700C696 1110 684 1000 650 900Z", Fill::grad(c(0xe9edf8), c(0xbfc9e6)));
    add(Neck, "首", "M448 540H552V770C520 800 480 800 448 770Z", Fill::grad(c(0xe9b39c), c(0xf8d0bb)));
    add(
        Body,
        "体",
        "M440 720C390 736 330 744 306 790C300 920 326 1060 318 1200H682C674 1060 700 920 694 790C670 744 610 736 560 720C545 770 455 770 440 720Z",
        Fill::grad(c(0xf7f9ff), c(0xcfd8f0)),
    );
    add(Swing, "リボン（揺れる飾り）", "M500 790L418 752L424 850ZM500 790L582 752L576 850ZM492 796L462 930L500 905L538 930L508 796Z", solid(0xe2465f));
    add(Face, "顔", "M330 390C328 540 420 640 500 656C580 640 672 540 670 390C668 180 332 180 330 390Z", solid(0xffe3d3));
    let cheek = add(Mark, "頬", "M362 506a34 18 0 1 0 68 0a34 18 0 1 0 -68 0ZM570 506a34 18 0 1 0 68 0a34 18 0 1 0 -68 0Z", solid(0xf58f8b));
    add(Nose, "鼻", "M497 512L503 512L500 522Z", solid(0xd98f7e));
    add(Mouth, "閉じた口", "M464 562C484 584 516 584 536 562C516 576 484 576 464 562Z", solid(0x9c3b48));
    let open = add(MouthOpen, "開いた口", "M462 560C486 566 514 566 538 560C540 596 522 616 500 616C478 616 460 596 462 560Z", Fill::grad(c(0x8f2c3d), c(0xe2747f)));
    add(White, "白目", "M368 452C374 416 446 414 456 452C452 492 378 494 368 452ZM544 452C554 414 626 416 632 452C622 494 548 492 544 452Z", solid(0xffffff));
    let iris = add(Iris, "瞳", "M385 450a29 36 0 1 0 58 0a29 36 0 1 0 -58 0ZM557 450a29 36 0 1 0 58 0a29 36 0 1 0 -58 0Z", Fill::grad(c(0x2a2f6b), c(0x66b5ec)));
    let light = add(Iris, "瞳の光", "M392 434a10 11 0 1 0 20 0a10 11 0 1 0 -20 0ZM564 434a10 11 0 1 0 20 0a10 11 0 1 0 -20 0Z", solid(0xffffff));
    add(Lash, "上まつ毛", "M360 456C372 408 446 404 462 450C444 420 388 422 360 456ZM538 450C554 404 628 408 640 456C612 422 556 420 538 450Z", ink);
    let shut = add(EyeShut, "閉じた目", "M364 462C388 488 436 488 460 462C436 478 388 478 364 462ZM540 462C564 488 612 488 636 462C612 478 564 478 540 462Z", ink);
    add(Brow, "眉", "M368 392C392 366 432 364 456 380C430 374 396 378 368 392ZM544 380C568 364 608 366 632 392C604 378 570 374 544 380Z", solid(0x5b3a63));
    add(
        HairSide,
        "横髪",
        "M344 330C300 420 300 560 318 720C330 740 344 730 348 700C352 580 350 480 384 360ZM656 330C700 420 700 560 682 720C670 740 656 730 652 700C648 580 650 480 616 360Z",
        Fill::grad(c(0x5a3f78), c(0x9a6fae)),
    );
    add(
        HairFront,
        "前髪",
        "M308 420C290 250 370 170 500 170C630 170 710 250 692 420C680 372 660 340 632 318C626 356 606 376 586 384C588 356 582 334 570 316C554 356 520 384 484 396C492 366 490 340 480 318C462 360 426 392 388 402C394 372 392 350 384 330C352 350 326 380 308 420Z",
        Fill::grad(c(0x5a3f78), c(0x8a62a2)),
    );
    add(HairFront, "前髪のつや", "M386 246C440 214 560 214 614 246C560 236 440 236 386 246Z", solid(0xe3c8f2));
    out[cheek].opacity = 0.55;
    out[cheek].blend = BlendMode::Multiply;
    (out[open].visible, out[shut].visible) = (false, false);
    (out[iris].clip, out[light].clip) = (true, true);
    d.screens[0].layers = out;
    d.screens[0].motion = Some(Motion::default());
    d
}

/// 見本の人に、表情と服の差分を付けた物。
pub fn cast() -> Document {
    let mut d = figure();
    let on_face = |l: &Layer| matches!(l.role, Some(Role::White | Role::Iris | Role::Lash | Role::EyeShut | Role::Brow | Role::Mouth | Role::MouthOpen));
    let id = d.screens[0].id;
    let all = std::mem::take(&mut d.screens[0].layers);
    let at = all.iter().position(on_face).unwrap();
    let (face, mut rest): (Vec<Layer>, Vec<Layer>) = all.into_iter().partition(on_face);
    // 笑顔は、閉じた目だけで描く。口は、ふだんの口を大きくする
    let mut smile: Vec<Layer> = face.iter().filter(|l| matches!(l.role, Some(Role::EyeShut | Role::Brow | Role::MouthOpen))).cloned().collect();
    smile.iter_mut().for_each(|l| {
        (l.id, l.visible) = (d.new_id(), true);
        if l.role == Some(Role::Brow) {
            l.xf.y -= 30.0;
        }
    });
    let group = |d: &mut Document, name: &str, one: bool, visible: bool, list: Vec<Layer>| {
        let mut l = Layer::new(d.new_id(), Content::Folder(Folder { one, ..Folder::new(list) }));
        (l.name, l.visible) = (name.into(), visible);
        l
    };
    let (a, b) = (group(&mut d, "ふつう", false, true, face), group(&mut d, "笑顔", false, false, smile));
    let faces = group(&mut d, "表情", true, true, vec![a, b]);
    rest.insert(at.min(rest.len()), faces);
    // リボンの色違い
    let i = rest.iter().position(|l| l.role == Some(Role::Swing)).unwrap();
    let red = rest.remove(i);
    let mut blue = red.clone();
    (blue.id, blue.visible, blue.name) = (d.new_id(), false, "青".into());
    if let Content::Shape(s) = &mut blue.content {
        s.fill = Fill::Solid(Color::hex(0x2060e0));
    }
    let mut wear = group(&mut d, "リボン", true, true, vec![Layer { name: "赤".into(), ..red }, blue]);
    wear.role = Some(Role::Swing);
    rest.insert(i, wear);
    d.screen_mut(id).unwrap().layers = rest;
    d
}

/// sai2で描き始めるための下書き。`parts`の名前の付いた空のレイヤーの一番上に、薄い見本を重ねる。
pub fn draft(parts: &[Role], width: u32, height: u32) -> Document {
    let mut d = figure();
    let k = (width as f64 / 1000.0).min(height as f64 / 1200.0);
    let (dx, dy) = ((width as f64 - 1000.0 * k) / 2.0, height as f64 - 1200.0 * k);
    let s = &mut d.screens[0];
    (s.width, s.height) = (width, height);
    s.motion = None;
    // 下から上への順番
    let order: Vec<Role> = [Role::Still].into_iter().chain(s.layers.iter().filter_map(|l| l.role)).chain([Role::Glasses, Role::HairPin]).collect();
    let mut guide = std::mem::take(&mut s.layers);
    guide.iter_mut().for_each(|l| {
        l.transform(Default::default(), k, 0.0);
        l.translate(kurbo::Vec2::new(dx, dy));
        l.role = None;
    });
    let mut list: Vec<Layer> = vec![];
    let mut done: Vec<Role> = vec![];
    for r in order.into_iter().chain([Role::Ear, Role::Eye]) {
        if parts.contains(&r) && !done.contains(&r) {
            done.push(r);
            let mut l = Layer::new(d.new_id(), Content::Paint { px: Default::default() });
            (l.name, l.role) = (r.name().into(), Some(r));
            // 耳は顔の下、まとめた目は顔のすぐ上
            let at = match r {
                Role::Ear => done.iter().position(|r| *r == Role::Face),
                Role::Eye => done.iter().position(|r| *r == Role::Face).map(|i| i + 1),
                _ => None,
            };
            let at = at.unwrap_or(list.len()).min(list.len());
            list.insert(at, l);
        }
    }
    let mut f = Layer::new(d.new_id(), Content::Folder(crate::Folder::new(guide)));
    (f.name, f.opacity, f.blend) = ("見本（描き終えたら消す）".into(), 0.3, BlendMode::Normal);
    list.push(f);
    d.screens[0].layers = list;
    d
}
