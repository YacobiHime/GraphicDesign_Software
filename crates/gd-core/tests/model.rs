use gd_core::*;

fn shape(d: &mut Document) -> Id {
    let id = d.new_id();
    let s = Shape { kind: ShapeKind::Rect, w: 10.0, h: 10.0, radius: 0.0, fill: Fill::Solid(Color::WHITE), ..Default::default() };
    d.screens[0].layers.push(Layer::new(id, Content::Shape(s)));
    id
}
fn order(d: &Document) -> Vec<Id> {
    let mut v = vec![];
    d.screens[0].layers.iter().for_each(|l| l.visit(&mut |l| v.push(l.id)));
    v
}

#[test]
fn group_and_ungroup_keep_order() {
    let mut d = Document::new("画面", 100, 100, None);
    let ids: Vec<Id> = (0..4).map(|_| shape(&mut d)).collect();
    let g = d.group(&[ids[2], ids[0]]).unwrap();
    // 一番上にあった物の位置にフォルダができ、中の順番は保たれる
    assert_eq!(order(&d), vec![ids[1], g, ids[0], ids[2], ids[3]]);
    assert_eq!(d.ancestors(ids[0]), vec![g]);
    assert_eq!(d.top_level(&[ids[0], g, ids[3]]), vec![g, ids[3]]);
    assert_eq!(d.ungroup(g).unwrap(), vec![ids[0], ids[2]]);
    assert_eq!(order(&d), vec![ids[1], ids[0], ids[2], ids[3]]);
}

#[test]
fn move_layer_handles_folders() {
    let mut d = Document::new("画面", 100, 100, None);
    let ids: Vec<Id> = (0..3).map(|_| shape(&mut d)).collect();
    let g = d.group(&[ids[2]]).unwrap();
    assert!(d.move_layer(ids[0], g, MoveTo::Inside));
    assert_eq!(order(&d), vec![ids[1], g, ids[2], ids[0]]);
    assert!(!d.move_layer(g, ids[0], MoveTo::Above), "自分の中へは移せない");
    assert!(!d.move_layer(g, ids[1], MoveTo::Inside), "フォルダでない物の中へは移せない");
    assert_eq!(order(&d).len(), 4, "失敗しても消えない");
    assert!(d.move_layer(ids[0], ids[1], MoveTo::Below));
    assert_eq!(order(&d), vec![ids[0], ids[1], g, ids[2]]);
}

#[test]
fn history_merges_and_tracks_saved() {
    let mut d = Document::new("画面", 100, 100, None);
    let mut h = History::new();
    let id = shape(&mut d);
    let set = |d: &mut Document, h: &mut History, x: f64| {
        h.record(d, "移動", Some("drag"));
        d.layer_mut(id).unwrap().xf.x = x;
    };
    (1..=5).for_each(|i| set(&mut d, &mut h, i as f64));
    assert!(h.is_modified());
    h.mark_saved();
    set(&mut d, &mut h, 9.0);
    assert_eq!(h.undo(&mut d).as_deref(), Some("移動"));
    assert_eq!(d.layer(id).unwrap().xf.x, 5.0);
    assert!(!h.is_modified());
    h.undo(&mut d);
    assert_eq!(d.layer(id).unwrap().xf.x, 0.0, "続きの操作は1回で戻る");
    assert!(h.is_modified());
    h.redo(&mut d);
    assert!(!h.is_modified());
    h.undo(&mut d);
    set(&mut d, &mut h, 3.0);
    assert!(h.is_modified(), "保存した状態にはもう戻れない");
}

#[test]
fn document_json_roundtrip() {
    let mut d = Document::new("画面", 100, 100, Some(Color::hex(0x102030)));
    let id = shape(&mut d);
    let l = d.layer_mut(id).unwrap();
    l.blend = BlendMode::LinearDodge;
    l.effects = (STYLES[2].effects)(1.0);
    let s = serde_json::to_string(&d).unwrap();
    assert!(s.contains("#102030"));
    assert_eq!(serde_json::from_str::<Document>(&s).unwrap(), d);
}

#[test]
fn colors_parse() {
    assert_eq!(Color::parse("#fff"), Some(Color::WHITE));
    assert_eq!(Color::parse("10203040"), Some(Color([16, 32, 48, 64])));
    assert_eq!(Color::parse("あいう"), None);
    assert_eq!(Color::parse("#12"), None);
}

#[test]
fn turning_a_folder_moves_everything_around_its_center() {
    let mut d = Document::new("画面", 100, 100, None);
    let mut add = |x: f64| {
        let id = d.new_id();
        let mut l = Layer::new(id, Content::Shape(Shape { kind: ShapeKind::Rect, w: 10.0, h: 10.0, radius: 2.0, fill: Fill::None, ..Default::default() }));
        l.xf = Xf::at(x, 0.0);
        l.effects.strokes.push(Stroke { color: Color::WHITE, width: 3.0, corner: Corner::Round });
        d.screens[0].layers.push(l);
        id
    };
    let (a, b) = (add(0.0), add(20.0));
    let f = d.group(&[a, b]).unwrap();
    d.layer_mut(f).unwrap().transform(kurbo::Point::new(10.0, 0.0), 2.0, 90.0);
    let get = |id| d.layer(id).unwrap();
    let near = |l: &Layer, x: f64, y: f64| assert!((l.xf.x - x).abs() < 1e-9 && (l.xf.y - y).abs() < 1e-9, "{:?}", l.xf);
    near(get(a), 10.0, -20.0);
    near(get(b), 10.0, 20.0);
    let Content::Shape(s) = &get(b).content else { panic!() };
    assert_eq!((s.w, s.radius, get(b).effects.strokes[0].width, get(b).xf.rot), (20.0, 4.0, 6.0, 90.0));
}

fn place(d: &mut Document, r: [f64; 4]) -> Id {
    let id = shape(d);
    let l = d.layer_mut(id).unwrap();
    l.xf = Xf::at(r[0], r[1]);
    let Content::Shape(s) = &mut l.content else { unreachable!() };
    (s.w, s.h) = (r[2], r[3]);
    id
}
fn boxed(l: &Layer) -> Option<kurbo::Rect> {
    match &l.content {
        Content::Shape(s) => Some(l.xf.affine().transform_rect_bbox(kurbo::Rect::new(0.0, 0.0, s.w, s.h))),
        _ => l.children().iter().filter_map(boxed).reduce(|a, b| a.union(b)),
    }
}

#[test]
fn part_keeps_corners_when_stretched() {
    let mut d = Document::new("画面", 400, 200, None);
    let back = place(&mut d, [10.0, 10.0, 100.0, 40.0]);
    let left = place(&mut d, [14.0, 14.0, 8.0, 8.0]);
    let right = place(&mut d, [98.0, 38.0, 8.0, 8.0]);
    let line = place(&mut d, [40.0, 28.0, 40.0, 4.0]);
    let id = d.make_part(&[back, left, right, line]).unwrap();
    let l = d.layer_mut(id).unwrap();
    l.part_mut().unwrap().slice = Some(Slice::even(16.0));
    let from = boxed(l).unwrap();
    l.stretch(from, kurbo::Rect::new(10.0, 10.0, 210.0, 90.0), &mut boxed);
    let r = |id| boxed(d.layer(id).unwrap()).unwrap();
    assert_eq!(r(back), kurbo::Rect::new(10.0, 10.0, 210.0, 90.0));
    // 角の飾りは、大きさも角からの距離も変わらない
    assert_eq!(r(left), kurbo::Rect::new(14.0, 14.0, 22.0, 22.0));
    assert_eq!(r(right), kurbo::Rect::new(198.0, 78.0, 206.0, 86.0));
    // 真ん中の線は、真ん中のまま伸びる
    assert!((r(line).center() - r(back).center()).hypot() < 1e-9);
    assert!(r(line).width() > 90.0);
}

#[test]
fn stretching_is_reversible_and_shrinks_corners_only_when_needed() {
    assert_eq!(stretched(10.0, 16.0, 16.0, 100.0, 300.0), 10.0);
    assert_eq!(stretched(95.0, 16.0, 16.0, 100.0, 300.0), 295.0);
    assert_eq!(stretched(50.0, 16.0, 16.0, 100.0, 300.0), 150.0);
    assert_eq!(stretched(8.0, 16.0, 16.0, 100.0, 16.0), 4.0);
    let s = Slice { left: 80.0, right: 80.0, top: 5.0, bottom: 5.0 }.fit(101.0, 40.0);
    assert_eq!((s.left, s.right, s.top), (50.0, 50.0, 5.0));
}

#[test]
fn parts_scale_with_their_looks_and_copies_get_new_names() {
    let mut d = Document::new("画面", 400, 200, None);
    let a = shape(&mut d);
    let id = d.make_part(&[a]).unwrap();
    let l = d.layer_mut(id).unwrap();
    l.export = Some("btn_start".into());
    *l.part_mut().unwrap() = Part { state: State::Press, states: Some(States::default()), slice: Some(Slice::even(4.0)), no_text: false, ..Default::default() };
    l.transform(kurbo::Point::ZERO, 2.0, 0.0);
    let p = l.part().unwrap();
    assert_eq!((p.shown().unwrap().dy, p.slice.unwrap().left), (8.0, 8.0));
    for name in ["btn_start_2", "btn_start_3"] {
        let l = d.layer(id).unwrap().clone();
        let c = d.duplicate(&l);
        assert_eq!(c.export.as_deref(), Some(name));
        d.screens[0].layers.push(c);
    }
    assert_eq!(d.marked().len(), 3);
    // 切り取ってから貼った時のように、空いている名前は変えない
    let last = d.screens[0].layers.pop().unwrap();
    assert_eq!(d.duplicate(&last).export.as_deref(), Some("btn_start_3"));
    assert_eq!(d.set_export_name(id, "BTN_start_2").as_deref(), Some("BTN_start_3"));
    // 部品の解除で、中身は残る
    assert_eq!(d.ungroup(id).unwrap(), vec![a]);
}

#[test]
fn old_files_without_parts_still_load() {
    let mut d = Document::new("画面", 100, 100, None);
    let a = shape(&mut d);
    d.group(&[a]).unwrap();
    let mut v = serde_json::to_value(&d).unwrap();
    // 部品のない版の保存ファイルにする
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                ["part", "export", "nine"].iter().for_each(|k| drop(m.remove(*k)));
                m.values_mut().for_each(strip);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut v);
    assert!(!v.to_string().contains("part"));
    assert_eq!(serde_json::from_value::<Document>(v).unwrap(), d);
}

fn text(s: &str) -> Text {
    Text { text: s.into(), font: "".into(), weight: 400, size: 40.0, fill: Fill::None, align: Align::Start, vertical: false, line_height: 1.0, spacing: 0.0, ..Default::default() }
}

#[test]
fn ruby_follows_its_letters() {
    let mut t = text("今夜は月夜です");
    let range = |t: &Text, s: &str| t.text.find(s).map(|i| (i, i + s.len())).unwrap();
    let (a, b) = range(&t, "月夜");
    t.set_ruby(a, b, "つきよ");
    let (a, b) = range(&t, "今夜");
    t.set_ruby(a, b, "こんや");
    assert_eq!(t.ruby.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["こんや", "つきよ"]);
    let write = |t: &mut Text, s: &str| {
        let old = std::mem::replace(&mut t.text, s.into());
        t.follow(&old);
        t.ruby.iter().map(|r| (t.text[r.start..r.end].to_owned(), r.text.clone())).collect::<Vec<_>>()
    };
    let (kon, tsuki) = (("今夜".to_owned(), "こんや".to_owned()), ("月夜".to_owned(), "つきよ".to_owned()));
    assert_eq!(write(&mut t, "今夜はきれいな月夜です"), [kon.clone(), tsuki.clone()]);
    assert_eq!(write(&mut t, "ああ今夜はきれいな月夜です"), [kon.clone(), tsuki.clone()]);
    assert_eq!(write(&mut t, "ああ今夜は\n月夜です"), [kon.clone(), tsuki.clone()]);
    // 漢字のすぐ後ろに足した文字には、ルビは広がらない
    assert_eq!(write(&mut t, "ああ今夜は\n月夜空です"), [kon, tsuki.clone()]);
    // 消した文字のルビは、一緒になくなる
    assert_eq!(write(&mut t, "ああ\n月夜空です"), [tsuki]);
    assert_eq!(write(&mut t, "ああ\n夜空です"), [("夜".to_owned(), "つきよ".to_owned())]);
    assert_eq!(write(&mut t, ""), []);
    assert_eq!(text("月夜の魔法使い、時々").kanji().iter().map(|r| r.len() / 3).collect::<Vec<_>>(), [2, 3, 2]);
}

#[test]
fn pen_lines_stretch_with_their_box() {
    let mut s = Shape { fill: Fill::Solid(Color::WHITE), line: Some(4.0), ..Default::default() };
    let nodes = [Node { after: [0.0, -50.0], ..Node::corner((10.0, 100.0).into()) }, Node { before: [0.0, -50.0], ..Node::corner((110.0, 100.0).into()) }];
    let at = s.set_nodes(&nodes, false);
    // 曲線のふくらみまで箱に入る
    assert_eq!((at.x, s.w), (10.0, 100.0));
    assert!((s.h - 37.5).abs() < 0.01 && (at.y - 62.5).abs() < 0.01, "{at:?} {}", s.h);
    let back = s.nodes();
    assert!((back[1].at[0] - 100.0).abs() < 1e-9 && (back[0].after[1] + 50.0).abs() < 1e-9);
    s.w = 200.0;
    assert!((s.path().bounding_box().width() - 200.0).abs() < 1e-6);
    // 真横の線でも壊れない
    s.set_nodes(&[Node::corner((0.0, 5.0).into()), Node::corner((80.0, 5.0).into())], false);
    assert_eq!((s.w, s.h), (80.0, 1.0));
    assert!((s.outline().bounding_box().height() - 4.0).abs() < 0.1);
    use gd_core::kurbo::Shape as _;
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<Shape>(&json).unwrap(), s);
}

#[test]
fn masks_go_with_their_layer() {
    let mut d = Document::new("", 500, 500, None);
    let near = |a: kurbo::Point, b: (f64, f64)| assert!((a.x - b.0).abs() < 1e-6 && (a.y - b.1).abs() < 1e-6, "{a:?} {b:?}");
    let id = d.new_id();
    let mut l = Layer::new(id, Content::Text(text("あ")));
    l.xf = Xf::at(100.0, 50.0);
    l.mask = Some(l.new_mask());
    near(l.mask_affine().unwrap() * kurbo::Point::new(40.0, 0.0), (140.0, 50.0));
    // 文字を大きくすると、消した所も一緒に大きくなる
    let Content::Text(t) = &mut l.content else { unreachable!() };
    t.size *= 2.0;
    near(l.mask_affine().unwrap() * kurbo::Point::new(40.0, 0.0), (180.0, 50.0));
    l.transform((100.0, 50.0).into(), 0.5, 90.0);
    near(l.mask_affine().unwrap() * kurbo::Point::new(40.0, 0.0), (100.0, 90.0));
    d.screens[0].layers.push(l);
    // フォルダは自分の位置を持たないので、マスクの側が動く
    let f = d.group(&[id]).unwrap();
    let l = d.layer_mut(f).unwrap();
    l.mask = Some(l.new_mask());
    l.translate((10.0, 20.0).into());
    near(l.mask_affine().unwrap() * kurbo::Point::new(1.0, 1.0), (11.0, 21.0));
    l.transform((10.0, 20.0).into(), 3.0, 0.0);
    near(l.mask_affine().unwrap() * kurbo::Point::new(1.0, 1.0), (13.0, 23.0));
}

#[test]
fn curves_do_not_overshoot() {
    let straight = curve_steps(&[], 256);
    assert!((straight[128] - 128.0 / 255.0).abs() < 1e-6);
    let c = curve_steps(&[[0.0, 0.0], [0.25, 0.1], [0.3, 0.9], [1.0, 1.0]], 256);
    assert!(c.windows(2).all(|w| w[0] <= w[1]), "明るい所が暗くなってはいけない");
    assert!((c[0], c[255]) == (0.0, 1.0));
    // 点をちょうど通る
    let c = curve_steps(&[[0.0, 0.2], [0.5, 0.7], [1.0, 0.8]], 257);
    assert!((c[128] - 0.7).abs() < 1e-6 && (c[0] - 0.2).abs() < 1e-6);
}

#[test]
fn drawing_shares_what_did_not_change() {
    let mut d = Document::new("", 2000, 2000, None);
    let id = d.new_id();
    let full = Cells::<4>::from_flat(0, 0, 0, 1280, 1280, &[1, 2, 3, 255].repeat(1280 * 1280));
    d.screens[0].layers.push(Layer::new(id, Content::Paint { px: std::sync::Arc::new(full) }));
    let mut h = History::new();
    let before = d.clone();
    h.record(&d, "描く", None);
    if let Content::Paint { px } = &mut d.layer_mut(id).unwrap().content {
        std::sync::Arc::make_mut(px).edit([0, 0, 10, 10], |_, _, r| r.fill(9));
    }
    assert_ne!(d, before);
    // 1筆で増えるのは、触ったます1つ分だけ
    assert_eq!(d.bytes_apart(&before), 128 * 128 * 4);
    let after = d.clone();
    h.undo(&mut d);
    assert_eq!(d, before);
    h.redo(&mut d);
    assert_eq!(d, after);
}

#[test]
fn fills_of_older_files_can_be_read() {
    let old = r##"{"Gradient":{"a":"#ff0000","b":"#0000ff","angle":30.0}}"##;
    let f: Fill = serde_json::from_str(old).unwrap();
    assert_eq!(f, Fill::Gradient { a: Color([255, 0, 0, 255]), b: Color([0, 0, 255, 255]), angle: 30.0, mid: Stops::NONE, round: false });
    // 使っていない物は書かないので、前の版でも読める
    assert_eq!(serde_json::to_string(&f).unwrap(), old);
    let f = Fill::ramp(&[1, 2, 3, 4, 5].map(Color::hex));
    assert_eq!(serde_json::from_str::<Fill>(&serde_json::to_string(&f).unwrap()).unwrap(), f);
    assert_eq!(f.stops().iter().map(|s| s.0).collect::<Vec<_>>(), [0.0, 0.25, 0.5, 0.75, 1.0]);
    let f = Fill::pattern(Tile::Hemp, Color::BLACK, Color::WHITE);
    assert_eq!(serde_json::from_str::<Fill>(&serde_json::to_string(&f).unwrap()).unwrap(), f);
    // 多すぎる色や、変な場所でも落ちない
    let s = Stops::new(&[(f32::NAN, Color::BLACK), (9.0, Color::BLACK), (-1.0, Color::BLACK), (0.5, Color::BLACK), (0.5, Color::BLACK), (0.5, Color::BLACK), (0.5, Color::BLACK)]);
    assert_eq!(s.as_slice().len(), Stops::MAX);
}

#[test]
fn a_shape_with_holes_keeps_them_while_nodes_move() {
    use kurbo::{BezPath, Shape as _};
    let ring = BezPath::from_svg("M10 10H90V90H10ZM30 30V70H70V30Z").unwrap();
    let mut s = Shape::from_path(&ring);
    assert_eq!((s.w, s.h, s.nodes.len(), s.more.len(), s.closed), (80.0, 80.0, 4, 1, true));
    let area = |s: &Shape| s.path().area().abs();
    assert!((area(&s) - (6400.0 - 1600.0)).abs() < 1e-6);
    // 右下の点を外へ引いても、穴は同じ場所に同じ大きさで残る
    let mut n = s.nodes();
    let i = n.iter().position(|n| n.at == [80.0, 80.0]).unwrap();
    n[i].at = [120.0, 100.0];
    let at = s.set_nodes(&n, true);
    assert_eq!((at.x, at.y, s.w, s.h), (0.0, 0.0, 120.0, 100.0));
    let hole = BezPath::from_vec(s.path().elements()[6..].to_vec()).bounding_box();
    assert!((hole.x0 - 20.0).abs() < 1e-9 && (hole.x1 - 60.0).abs() < 1e-9 && (hole.y1 - 60.0).abs() < 1e-9, "{hole:?}");
    // 伸ばすと、穴も一緒に伸びる
    (s.w, s.h) = (240.0, 200.0);
    let hole = BezPath::from_vec(s.path().elements()[6..].to_vec()).bounding_box();
    assert!((hole.width() - 80.0).abs() < 1e-9);
    // 曲線も同じ形のまま
    let drop = BezPath::from_svg("M50 2C62 24 82 44 82 65A32 32 0 0 1 18 65Q18 44 50 2Z").unwrap();
    assert!((Shape::from_path(&drop).path().area().abs() - drop.area().abs()).abs() < 1e-6);
    assert_eq!(Shape::from_path(&BezPath::new()), Shape::default());
}

#[test]
fn a_picture_fills_its_slot() {
    let mut d = Document::new("a", 400, 300, None);
    for (id, w, h) in [(50, 100, 50), (51, 30, 60)] {
        let px = std::sync::Arc::new(vec![255; w as usize * h as usize * 4]);
        d.assets.insert(id, std::sync::Arc::new(Asset { name: "絵".into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: px }));
    }
    let mut shape = Layer::new(d.new_id(), Content::Shape(Shape { w: 80.0, h: 80.0, ..Default::default() }));
    shape.xf = Xf::at(20.0, 10.0);
    let shape_id = shape.id;
    d.screens[0].layers.push(shape);
    let slot = d.make_slot(shape_id).unwrap();
    assert_eq!(d.slots(1), [slot]);
    assert!(d.layer(slot).unwrap().slot_picture().is_none());
    // 高さに合わせて1.6倍より少し大きくし、左右がはみ出す
    let p = d.fill_slot(slot, 50).unwrap();
    let l = d.layer(p).unwrap();
    assert!(l.clip);
    let k = 81.0 / 49.0;
    assert_eq!((l.xf.sx, l.xf.sy, l.xf.x, l.xf.y), (k, k, 60.0 - 50.0 * k, 50.0 - 25.0 * k));
    d.fit_slot(slot, false);
    assert_eq!((d.layer(p).unwrap().xf.sx, d.layer(p).unwrap().xf.y), (0.8, 30.0));
    // 入れ替えても、見た目の設定と順番は変わらない
    d.layer_mut(p).unwrap().opacity = 0.5;
    assert_eq!(d.fill_slot(slot, 51), Some(p));
    let l = d.layer(p).unwrap();
    assert_eq!((l.asset(), l.opacity, d.layer(slot).unwrap().children().len()), (Some(51), 0.5, 2));
    // 回した枠にも、傾きをそろえて入る
    d.layer_mut(slot).unwrap().transform(kurbo::Point::new(60.0, 50.0), 2.0, 90.0);
    d.fill_slot(slot, 50);
    let (l, s) = (d.layer(p).unwrap(), d.layer(shape_id).unwrap());
    let (c, q) = (l.xf.affine() * kurbo::Point::new(50.0, 25.0), s.xf.affine() * kurbo::Point::new(80.0, 80.0));
    assert!((c - q).hypot() < 1e-9 && l.xf.rot == 90.0 && (l.xf.sx - 161.0 / 49.0).abs() < 1e-9);
    // ぴったりの大きさの絵は、ぼけないように等倍のまま入る
    let px = std::sync::Arc::new(vec![255; 160 * 160 * 4]);
    d.assets.insert(52, std::sync::Arc::new(Asset { name: "絵".into(), width: 160, height: 160, cut: None, warp: None, origin: [0, 0], source: None, pixels: px }));
    d.fill_slot(slot, 52);
    assert_eq!(d.layer(p).unwrap().xf.sx, 1.0);
    // もう一度で、ただの部品に戻る
    d.make_slot(slot);
    assert!(d.slots(1).is_empty() && d.is_part(slot));
}

#[test]
fn print_size_and_bleed() {
    let mut d = Document::new("a", 100, 100, None);
    d.screens[0].print = Some(Print { dpi: 254.0, bleed: 1.0, spine: 0.0 });
    assert_eq!(d.screens[0].trim(), Some(kurbo::Rect::new(10.0, 10.0, 90.0, 90.0)));
    d.screens[0].print = Some(Print { dpi: 254.0, bleed: 9.0, spine: 0.0 });
    assert_eq!(d.screens[0].trim(), None);
}

/// PSDのレイヤーを分けて、枠の中の絵がフォルダになっても、枠には絵が入っている。
#[test]
fn a_folder_in_a_slot_counts_as_its_picture() {
    let mut d = Document::new("画面", 100, 100, None);
    let shape = Shape { w: 40.0, h: 20.0, ..Default::default() };
    let l = d.new_slot(shape, Xf::default());
    let slot = l.id;
    d.screens[0].layers.push(l);
    let px = std::sync::Arc::new(vec![255; 4 * 4 * 4]);
    let a = d.new_id();
    d.assets.insert(a, std::sync::Arc::new(Asset { name: "絵".into(), width: 4, height: 4, cut: None, warp: None, origin: [0, 0], source: None, pixels: px }));
    let pic = d.fill_slot(slot, a).unwrap();
    d.layer_mut(pic).unwrap().content = Content::Folder(Folder::new(vec![]));
    d.layer_mut(pic).unwrap().blend = BlendMode::PassThrough;
    assert_eq!(d.layer(slot).unwrap().slot_picture().unwrap().id, pic);
    // 入れ替えると、1枚の絵に戻る
    assert_eq!(d.fill_slot(slot, a), Some(pic));
    let l = d.layer(pic).unwrap();
    assert!(matches!(l.content, Content::Image { .. }) && l.blend == BlendMode::Normal && l.clip);
}

/// 枠の形と「枠の線」は、片方を変えると、もう片方も合う。
#[test]
fn the_line_of_a_frame_follows_its_shape() {
    let mut d = Document::new("a", 400, 300, None);
    let mut shape = Layer::new(d.new_id(), Content::Shape(Shape { w: 80.0, h: 80.0, fill: Fill::Solid(Color::WHITE), ..Default::default() }));
    shape.effects.strokes.push(Stroke { color: Color::BLACK, width: 4.0, corner: Corner::Sharp });
    let id = shape.id;
    d.screens[0].layers.push(shape);
    let slot = d.make_slot(id).unwrap();
    let edge = d.layer(slot).unwrap().children().last().unwrap().id;
    let look = |d: &Document, i: Id| {
        let l = d.layer(i).unwrap();
        let Content::Shape(s) = &l.content else { panic!() };
        (l.xf.x, s.w, s.fill.clone(), l.effects.strokes.len())
    };
    let size = |d: &mut Document, i: Id, x: f64, w: f64| {
        let l = d.layer_mut(i).unwrap();
        l.xf.x = x;
        if let Content::Shape(s) = &mut l.content {
            s.w = w;
        }
    };
    let white = Fill::Solid(Color::WHITE);
    for (changed, x, w) in [(id, 30.0, 120.0), (edge, 10.0, 60.0)] {
        let before = d.clone();
        size(&mut d, changed, x, w);
        d.follow_edges(&before);
        assert_eq!((look(&d, id), look(&d, edge)), ((x, w, white.clone(), 0), (x, w, Fill::None, 1)));
    }
    // 部品ごと動かした時は、二重に動かさない
    let before = d.clone();
    d.layer_mut(slot).unwrap().translate(kurbo::Vec2::new(5.0, 0.0));
    d.follow_edges(&before);
    assert_eq!((look(&d, id).0, look(&d, edge).0), (15.0, 15.0));
    // 別々の形にしてあれば、合わせない
    size(&mut d, edge, 0.0, 200.0);
    let before = d.clone();
    size(&mut d, id, 50.0, 90.0);
    d.follow_edges(&before);
    assert_eq!((look(&d, edge).0, look(&d, edge).1), (0.0, 200.0));
}

#[test]
fn old_looks_are_saved_as_before() {
    let s = serde_json::to_string(&Effects::default()).unwrap() + &serde_json::to_string(&Text::default()).unwrap();
    assert!(!s.contains("facets") && !s.contains("inline") && !s.contains("rough") && !s.contains("bones"), "使っていなければ、書かない");
    let fx = Effects { facets: Some(Facets::default()), inline: Some(Inline::default()), rough: Some(Rough::default()), ..Default::default() };
    assert_eq!(serde_json::from_str::<Effects>(&serde_json::to_string(&fx).unwrap()).unwrap(), fx);
}
