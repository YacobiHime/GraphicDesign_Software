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
    *l.part_mut().unwrap() = Part { state: State::Press, states: Some(States::default()), slice: Some(Slice::even(4.0)), no_text: false };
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
