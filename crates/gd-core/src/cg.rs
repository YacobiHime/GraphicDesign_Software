//! 動くイベントCGの、レイヤーとの結び付きと、見本の1枚絵。

use std::collections::BTreeSet;

use gd_rig::{Cg, Fall, FallKind, Fold, FoldKind, Sway, shots};
use kurbo::{Affine, BezPath, Point, Shape as _, Vec2};

use crate::{BlendMode, Color, Content, Document, Fill, Folder, Id, Layer, Role, Shape, Xf, figure};

/// 名前から決めた奥行き。
pub fn depth_named(name: &str) -> Option<f64> {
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

/// 層になっている所。PSDを読んだ時のように、全部が1つのフォルダに入っていれば、その中を見る。
fn planes(list: &[Layer]) -> Vec<&Layer> {
    let real: Vec<&Layer> = list.iter().filter(|l| l.finish().is_none() && !l.clip).collect();
    match real[..] {
        [l] if l.part().is_none() && !l.children().is_empty() => planes(l.children()),
        _ => real,
    }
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
    /// 奥行きを決める層。下から順に並ぶ。
    pub fn planes(&self, screen: Id) -> Vec<Id> {
        self.screen(screen).map_or(vec![], |s| planes(&s.layers).iter().map(|l| l.id).collect())
    }
    /// まだ決めていない層の奥行きを、名前と重なりの順から決める。
    pub fn guess_depths(&mut self, screen: Id) -> usize {
        let list: Vec<(Id, String)> = self.planes(screen).into_iter().filter_map(|i| Some((i, self.layer_name(self.layer(i)?)))).collect();
        let Some(cg) = self.screen_mut(screen).and_then(|s| s.cg.as_mut()) else { return 0 };
        let mut n = 0;
        for (i, (id, name)) in list.iter().enumerate() {
            if !cg.depths.contains_key(id) {
                // 一番下の絵は、背景であることが多い
                let d = depth_named(name).unwrap_or(if i == 0 && list.len() > 1 { -0.8 } else { 0.0 });
                cg.depths.insert(*id, d);
                n += 1;
            }
        }
        n
    }
    /// `from`の画面を写した`to`の画面へ、動くCGの設定も写す。レイヤーの並びは同じ。
    pub fn copy_cg(&mut self, from: Id, to: Id) {
        let ids = |d: &Document, s: Id| {
            let mut out = vec![];
            d.screen(s).into_iter().flat_map(|s| &s.layers).for_each(|l| l.visit(&mut |l| out.push(l.id)));
            out
        };
        let (a, b) = (ids(self, from), ids(self, to));
        let Some(mut cg) = self.screen(from).and_then(|s| s.cg.clone()) else { return };
        if a.len() == b.len() {
            cg.renumber(|i| a.iter().position(|x| *x == i).map_or(i, |n| b[n]));
            self.screen_mut(to).into_iter().for_each(|s| s.cg = Some(cg.clone()));
        }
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

/// sai2で描き始めるための下書き。層ごとの空のレイヤーの上に、どこまで見えるかの薄い枠を重ねる。
pub fn cg_draft(width: u32, height: u32) -> Document {
    let mut d = Document::new("イベントCG", width, height, None);
    let (w, h) = (width as f64, height as f64);
    let mut list: Vec<Layer> = vec![];
    for name in ["背景（奥）", "中景", "人物", "人物の髪（揺らす所）", "手前"] {
        let mut l = Layer::new(d.new_id(), Content::Paint { px: Default::default() });
        l.name = name.into();
        list.push(l);
    }
    let frame = |d: &mut Document, name: &str, x: f64, y: f64, fw: f64, fh: f64, c: u32| {
        let t = 6.0 * h / 1440.0;
        let svg = format!("M{x} {y}h{fw}v{fh}h-{fw}ZM{} {}v{}h{}v-{}Z", x + t, y + t, fh - 2.0 * t, fw - 2.0 * t, fh - 2.0 * t);
        let p = BezPath::from_svg(&svg).expect("枠の線は正しい");
        let o = p.bounding_box().origin();
        let mut l = Layer::new(d.new_id(), Content::Shape(Shape { fill: Fill::Solid(Color::hex(c)), ..Shape::from_path(&p) }));
        (l.xf, l.name) = (Xf::at(o.x, o.y), name.into());
        l
    };
    let phone = h * gd_rig::SHAPES[2];
    let guide = vec![
        frame(&mut d, "大事な物はこの中（外も絵の端まで描く）", w * 0.05, h * 0.05, w * 0.9, h * 0.9, 0x3a8cff),
        frame(&mut d, "スマホの縦で見える所", (w - phone) / 2.0, 0.0, phone, h, 0xff7a30),
    ];
    let mut f = Layer::new(d.new_id(), Content::Folder(Folder::new(guide)));
    (f.name, f.opacity) = ("見える範囲の目安（描き終えたら消す）".into(), 0.5);
    list.push(f);
    d.screens[0].layers = list;
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named_layer(d: &mut Document, name: &str) -> Layer {
        let mut l = Layer::new(d.new_id(), Content::Paint { px: Default::default() });
        l.name = name.into();
        l
    }

    #[test]
    fn depths_come_from_the_names_and_the_order() {
        let mut d = Document::new("", 100, 100, None);
        let list: Vec<Layer> = ["レイヤー1", "山（中景）", "女の子", "手前の枝"].iter().map(|n| named_layer(&mut d, n)).collect();
        let ids: Vec<Id> = list.iter().map(|l| l.id).collect();
        // PSDのように、全部が1つのフォルダに入っていても同じ
        let whole = Layer::new(d.new_id(), Content::Folder(Folder::new(list)));
        let id = d.screens[0].id;
        d.screens[0].layers = vec![whole];
        assert_eq!(d.guess_depths(id), 0, "始めていない画面は変えない");
        d.screens[0].cg = Some(Cg::default());
        assert_eq!((d.planes(id), d.guess_depths(id)), (ids.clone(), 4));
        let cg = d.cg_of(id);
        assert_eq!(ids.iter().map(|i| d.depth_of(&cg, *i)).collect::<Vec<_>>(), [-0.8, -0.45, 0.0, 0.8]);
        // 決めた物は変えない。足した物だけを決める
        d.screens[0].cg.as_mut().unwrap().depths.insert(ids[2], 0.3);
        let more = named_layer(&mut d, "前ボケ");
        let new = more.id;
        if let Content::Folder(f) = &mut d.screens[0].layers[0].content {
            f.children.push(more);
        }
        assert_eq!(d.guess_depths(id), 1);
        let cg = d.cg_of(id);
        assert_eq!((d.depth_of(&cg, ids[2]), d.depth_of(&cg, new)), (0.3, 0.8));
    }

    #[test]
    fn a_layer_takes_the_depth_of_its_folder_and_base() {
        let d = vista();
        let cg = d.cg_of(d.screens[0].id);
        let branch = d.screens[0].layers[3].children()[0].id;
        assert_eq!(d.depth_of(&cg, branch), 0.9);
        let mut d = Document::new("", 10, 10, None);
        let (base, mut over) = (named_layer(&mut d, "下"), named_layer(&mut d, "上"));
        over.clip = true;
        let (a, b) = (base.id, over.id);
        d.screens[0].layers = vec![base, over];
        assert_eq!(d.depth_of(&Cg { depths: [(a, -0.5)].into(), ..Default::default() }, b), -0.5);
    }

    #[test]
    fn only_a_moving_picture_saves_the_settings() {
        let plain = serde_json::to_string(&Document::new("", 10, 10, None)).unwrap();
        assert!(!plain.contains("\"cg\""));
        assert_eq!(serde_json::from_str::<Document>(&plain).unwrap().screens[0].cg, None);
        let d = vista();
        assert_eq!(serde_json::from_str::<Document>(&serde_json::to_string(&d).unwrap()).unwrap(), d);
    }

    #[test]
    fn the_draft_guesses_every_depth() {
        let mut d = cg_draft(2560, 1440);
        let id = d.screens[0].id;
        d.screens[0].cg = Some(Cg::default());
        d.guess_depths(id);
        let cg = d.cg_of(id);
        let v: Vec<f64> = d.screens[0].layers[..5].iter().map(|l| d.depth_of(&cg, l.id)).collect();
        assert_eq!(v, [-0.8, -0.45, 0.0, 0.0, 0.8]);
    }
}
