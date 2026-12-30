use gd_core::*;

fn shape(d: &mut Document) -> Id {
    let id = d.new_id();
    let s = Shape { kind: ShapeKind::Rect, w: 10.0, h: 10.0, radius: 0.0, fill: Fill::Solid(Color::WHITE) };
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
        let mut l = Layer::new(id, Content::Shape(Shape { kind: ShapeKind::Rect, w: 10.0, h: 10.0, radius: 2.0, fill: Fill::None }));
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
