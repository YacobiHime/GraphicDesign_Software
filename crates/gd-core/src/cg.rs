//! 動くイベントCGの、レイヤーとの結び付きと、見本の1枚絵。

use std::collections::BTreeSet;

use gd_rig::{Cg, Fall, FallKind, Fold, FoldKind, Sway, shots};
use kurbo::{Affine, BezPath, Point, Shape as _, Vec2};

use crate::{BlendMode, Color, Content, Document, Fill, Folder, Id, Layer, Role, Shape, Xf, figure};

/// 名前から決めた奥行き。
fn named(name: &str) -> Option<f64> {
    let n = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
    Some(match () {
        _ if has(&["手前", "前景", "前ボケ", "前ぼけ", "foreground", "front"]) => 0.8,
        _ if has(&["遠景", "空", "星", "月", "sky"]) => -1.0,
        _ if has(&["中景", "middle"]) => -0.45,
        _ if has(&["背景", "奥", "後ろの景色", "background"]) || n == "bg" => -0.8,
        _ if has(&["人物", "キャラ", "人", "chara", "顔", "髪", "体"]) => 0.0,
        _ => return None,
    })
}

impl Document {
    /// 自分、クリッピングの土台、外側のフォルダの順に並べた番号。
    pub fn lineage(&self, id: Id) -> Vec<Id> {
        let (mut out, mut at) = (vec![], Some(id));
        while let Some(i) = at {
            out.push(i);
            let (Some(l), Some(p)) = (self.layer(i), self.place(i)) else { break };
            let list = match p.parent {
                Some(i) => self.layer(i).map_or(&[][..], |l| l.children()),
                None => self.screen(p.screen).map_or(&[][..], |s| &s.layers),
            };
            if l.clip {
                out.extend(list[..p.index].iter().rev().find(|b| !b.clip).map(|b| b.id));
            }
            at = p.parent;
        }
        out
    }
    /// 奥行き。決めていなければ、外側のフォルダと同じ。
    pub fn depth_of(&self, cg: &Cg, id: Id) -> f64 {
        self.lineage(id).iter().find_map(|i| cg.depths.get(i)).copied().unwrap_or(0.0)
    }
    /// まだ決めていない一番外側のレイヤーの奥行きを、名前と重なりの順から決める。
    pub fn guess_depths(&mut self, screen: Id) -> usize {
        let Some(s) = self.screen_mut(screen) else { return 0 };
        let Some(cg) = &mut s.cg else { return 0 };
        let list: Vec<&Layer> = s.layers.iter().filter(|l| l.finish().is_none() && !l.clip).collect();
        let mut n = 0;
        for (i, l) in list.iter().enumerate() {
            if !cg.depths.contains_key(&l.id) {
                // 一番下の絵は、背景であることが多い
                let d = named(&l.name).unwrap_or(if i == 0 && list.len() > 1 { -0.8 } else { 0.0 });
                cg.depths.insert(l.id, d);
                n += 1;
            }
        }
        n
    }
    /// 別々の1枚にしておくレイヤー。
    pub fn apart(&self, cg: &Cg) -> BTreeSet<Id> {
        let moved = cg.sways.iter().flat_map(|s| &s.layers).chain(cg.folds.iter().flat_map(|f| f.layers.iter().chain(&f.show)));
        cg.depths.keys().chain(moved).copied().collect()
    }
    pub fn cg_of(&self, screen: Id) -> Cg {
        self.screen(screen).and_then(|s| s.cg.clone()).unwrap_or_default()
    }
}

/// 見本の1枚絵。1920×1080で、奥・人物・手前に分けてある。
pub fn vista() -> Document {
    let c = Color::hex;
    let mut d = Document::new("月夜の一枚", 1920, 1080, None);
    let add = |d: &mut Document, name: &str, svg: &str, fill: Fill, opacity: f64| {
        let p = BezPath::from_svg(svg).expect("見本の線は正しい");
        let o = p.bounding_box().origin();
        let mut l = Layer::new(d.new_id(), Content::Shape(Shape { fill, ..Shape::from_path(&p) }));
        (l.xf, l.name, l.opacity) = (Xf::at(o.x, o.y), name.into(), opacity);
        l
    };
    let disc = |x: f64, y: f64, r: f64| format!("M{} {y}a{r} {r} 0 1 0 {} 0a{r} {r} 0 1 0 {} 0Z", x - r, r * 2.0, -r * 2.0);
    let group = |d: &mut Document, name: &str, list: Vec<Layer>| {
        let mut l = Layer::new(d.new_id(), Content::Folder(Folder::new(list)));
        l.name = name.into();
        l
    };
    // 奥
    let mut stars = String::new();
    for i in 0..90u32 {
        let h = |n: u32| {
            let mut x = (i * 4 + n + 1).wrapping_mul(2654435761);
            x = (x ^ x >> 15).wrapping_mul(2246822519);
            ((x ^ x >> 13).wrapping_mul(3266489917) >> 8) as f64 / 16777216.0
        };
        stars += &disc(h(1) * 1920.0, h(2) * 620.0, 1.0 + 2.2 * h(3) * h(3));
    }
    let sky = vec![
        add(&mut d, "空", "M0 0H1920V1080H0Z", Fill::grad(c(0x1a2150), c(0x7d6aa8)), 1.0),
        add(&mut d, "星", &stars, Fill::Solid(c(0xfff6dc)), 0.9),
        add(&mut d, "月の光", &disc(1440.0, 270.0, 210.0), Fill::Solid(c(0xfff0c4)), 0.14),
        add(&mut d, "月", &disc(1440.0, 270.0, 128.0), Fill::grad(c(0xfffbea), c(0xffe2a0)), 1.0),
    ];
    let sky = group(&mut d, "空（奥）", sky);
    let hill = vec![
        add(
            &mut d,
            "遠い山",
            "M0 760C200 640 330 700 480 660C700 560 860 700 1060 640C1280 570 1460 690 1620 640C1760 600 1860 650 1920 620V1080H0Z",
            Fill::grad(c(0x4c4a86), c(0x2f2f62)),
            1.0,
        ),
        add(&mut d, "近い丘", "M0 880C260 800 480 860 760 830C1060 800 1300 880 1560 840C1740 812 1840 840 1920 826V1080H0Z", Fill::grad(c(0x2e3366), c(0x191c40)), 1.0),
    ];
    let hill = group(&mut d, "山（中景）", hill);
    // 人物。少し首をかしげて、画面の右を見る
    let tilt = Affine::translate((470.0, -70.0)) * Affine::rotate_about(-0.16, (500.0, 1150.0));
    let person = figure();
    let mut list: Vec<Layer> = vec![];
    let mut ids = vec![];
    for mut l in person.screens[0].layers.clone() {
        if matches!(l.role, Some(Role::EyeShut | Role::MouthOpen)) {
            continue;
        }
        l.transform(Point::new(500.0, 1150.0), 1.0, -0.16f64.to_degrees());
        l.translate(Vec2::new(470.0, -70.0));
        (l.id, l.role) = (d.new_id(), None);
        if let Content::Shape(s) = &mut l.content
            && l.name == "体"
        {
            s.fill = Fill::grad(c(0x6c5fb0), c(0x2e2b63));
        }
        ids.push((l.name.clone(), l.id));
        list.push(l);
    }
    let person = group(&mut d, "人物", list);
    // 手前
    let branch = "M1920 96C1700 120 1560 80 1400 150C1300 190 1240 176 1180 214C1260 168 1330 150 1400 122C1550 60 1720 90 1920 40ZM1620 104C1580 170 1560 220 1500 262C1540 214 1560 166 1586 100Z";
    let mut flowers = String::new();
    for (x, y, r) in [
        (1200.0, 208.0, 30.0),
        (1290.0, 168.0, 36.0),
        (1400.0, 130.0, 40.0),
        (1502.0, 250.0, 34.0),
        (1560.0, 176.0, 30.0),
        (1640.0, 90.0, 44.0),
        (1760.0, 92.0, 40.0),
        (1870.0, 66.0, 46.0),
    ] {
        for k in 0..5 {
            let a = k as f64 * std::f64::consts::TAU / 5.0 + x;
            flowers += &disc(x + a.cos() * r * 0.62, y + a.sin() * r * 0.62, r * 0.52);
        }
    }
    let front = vec![add(&mut d, "枝", branch, Fill::Solid(c(0x3a2436)), 1.0), add(&mut d, "花", &flowers, Fill::grad(c(0xffd9e4), c(0xf39bb8)), 1.0)];
    let front = group(&mut d, "枝（手前）", front);
    let mut light = add(&mut d, "月明かり", "M0 0H1920V1080H0Z", Fill::grad(c(0x8fa4ff), c(0x000020)), 0.28);
    light.blend = BlendMode::Overlay;

    let at = |x: f64, y: f64| {
        let p = tilt * Point::new(x, y);
        [p.x, p.y]
    };
    let id = |n: &str| ids.iter().find(|i| i.0 == n).map_or(0, |i| i.1);
    let eye = |x: f64| Fold {
        kind: FoldKind::Eye,
        who: 1,
        layers: ["白目", "瞳", "瞳の光", "上まつ毛"].map(id).into(),
        edge: [at(x - 50.0, 452.0), at(x, 424.0), at(x + 50.0, 450.0)],
        line: [at(x - 48.0, 464.0), at(x, 482.0), at(x + 48.0, 464.0)],
        thick: 12.0,
        show: None,
    };
    let sway = |name: &str, layer: &str, line: &[(f64, f64)], wide, secs| Sway {
        name: name.into(),
        layers: vec![id(layer)],
        line: line.iter().map(|p| at(p.0, p.1)).collect(),
        wide,
        power: 1.0,
        secs,
    };
    let mut cg = Cg {
        sways: vec![
            sway("横髪 左", "横髪", &[(346.0, 400.0), (326.0, 560.0), (334.0, 730.0)], 90.0, 3.2),
            sway("横髪 右", "横髪", &[(654.0, 400.0), (674.0, 560.0), (668.0, 730.0)], 90.0, 2.9),
            sway("後ろ髪", "後ろ髪", &[(500.0, 560.0), (500.0, 780.0), (500.0, 980.0)], 330.0, 4.2),
            sway("リボン", "リボン（揺れる飾り）", &[(500.0, 790.0), (500.0, 930.0)], 110.0, 2.4),
            Sway { name: "枝".into(), layers: vec![front.id], line: vec![[1920.0, 70.0], [1560.0, 120.0], [1180.0, 210.0]], wide: 220.0, power: 0.35, secs: 4.8 },
        ],
        folds: vec![eye(412.0), eye(588.0)],
        falls: vec![Fall::new(FallKind::Petal), Fall { count: 24, ..Fall::new(FallKind::Dust) }],
        ..Default::default()
    };
    cg.shots = shots([1920.0, 1080.0], cg.focus([1920.0, 1080.0]));
    let s = &mut d.screens[0];
    for (l, v) in [(&sky, -1.0), (&hill, -0.5), (&person, 0.0), (&front, 0.9), (&light, 0.0)] {
        cg.depths.insert(l.id, v);
    }
    s.layers = vec![sky, hill, person, front, light];
    s.cg = Some(cg);
    d
}
