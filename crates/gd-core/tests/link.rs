//! 連動する部品の検査。

use gd_core::{kurbo::Vec2, *};

fn rect(d: &mut Document, x: f64, y: f64, w: f64, h: f64, c: u32) -> Layer {
    let mut l = Layer::new(d.new_id(), Content::Shape(Shape { w, h, radius: 10.0, fill: Fill::Solid(Color::hex(c)), ..Default::default() }));
    l.xf = Xf::at(x, y);
    l.effects.strokes = vec![Stroke { color: Color::BLACK, width: 4.0, corner: Corner::Round }];
    l
}
fn words(d: &mut Document, x: f64, y: f64, s: &str) -> Layer {
    let t = Text {
        text: s.into(),
        font: "a".into(),
        weight: 400,
        size: 20.0,
        fill: Fill::Solid(Color::WHITE),
        align: Align::Center,
        vertical: false,
        line_height: 1.25,
        spacing: 0.0,
        ..Default::default()
    };
    let mut l = Layer::new(d.new_id(), Content::Text(t));
    l.xf = Xf::at(x, y);
    l
}
/// ボタンと、(300, 0)だけずらした連動する写し
fn two() -> (Document, Id, Id) {
    let mut d = Document::new("a", 1000, 1000, None);
    let (a, b) = (rect(&mut d, 100.0, 100.0, 200.0, 60.0, 0x3050d0), words(&mut d, 200.0, 120.0, "はじめる"));
    let ids = [a.id, b.id];
    d.screens[0].layers = vec![a, b];
    let a = d.make_part(&ids).unwrap();
    d.layer_mut(a).unwrap().part_mut().unwrap().states = Some(States::default());
    let b = twin_of(&mut d, a, 300.0);
    (d, a, b)
}
fn twin_of(d: &mut Document, a: Id, x: f64) -> Id {
    d.share(a);
    let l = d.layer(a).unwrap().clone();
    let mut n = d.duplicate(&l);
    n.translate(Vec2::new(x, 0.0));
    let (id, p) = (n.id, d.place(a).unwrap());
    d.insert(Place { index: p.index + 1, ..p }, n);
    id
}
fn kid(d: &Document, part: Id, n: usize) -> &Layer {
    &d.layer(part).unwrap().children()[n]
}
fn kid_mut(d: &mut Document, part: Id, n: usize) -> &mut Layer {
    &mut d.layer_mut(part).unwrap().children_mut().unwrap()[n]
}
fn shape(l: &Layer) -> &Shape {
    let Content::Shape(s) = &l.content else { panic!() };
    s
}
fn text(l: &Layer) -> &Text {
    let Content::Text(t) = &l.content else { panic!() };
    t
}
fn text_mut(l: &mut Layer) -> &mut Text {
    let Content::Text(t) = &mut l.content else { panic!() };
    t
}
/// 部品`inside`の中で直した時と同じように、変えてから反映する
fn edit(d: &mut Document, inside: &[Id], f: impl FnOnce(&mut Document)) -> usize {
    let before = d.clone();
    f(d);
    let n = d.sync(&before, inside);
    let mut ids = vec![];
    d.screens.iter().for_each(|s| s.layers.iter().for_each(|l| l.visit(&mut |l| ids.push(l.id))));
    let all = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), all, "同じ番号がある");
    n
}

#[test]
fn a_change_inside_reaches_the_other_and_words_stay() {
    let (mut d, a, b) = two();
    edit(&mut d, &[b], |d| text_mut(kid_mut(d, b, 1)).text = "つづきから".into());
    assert_eq!((text(kid(&d, a, 1)).text.as_str(), text(kid(&d, b, 1)).text.as_str()), ("はじめる", "つづきから"));
    // 写しの方を直しても、元の方へ移る
    assert_eq!(edit(&mut d, &[b], |d| *kid_mut(d, b, 0).fill_mut().unwrap() = Fill::Gradient { a: Color::WHITE, b: Color::BLACK, angle: 30.0, mid: Stops::NONE, round: false }), 1);
    assert_eq!(kid(&d, a, 0).fill_ref(), kid(&d, b, 0).fill_ref());
    edit(&mut d, &[a], |d| {
        text_mut(kid_mut(d, a, 1)).size = 30.0;
        kid_mut(d, a, 1).xf.x += 7.0;
        kid_mut(d, a, 0).effects.strokes[0].width = 9.0;
    });
    assert_eq!((text(kid(&d, b, 1)).size, kid(&d, b, 1).xf.x, kid(&d, b, 0).effects.strokes[0].width), (30.0, 507.0, 9.0));
    assert_eq!(text(kid(&d, b, 1)).text, "つづきから");
    // 状態の見た目も同じになるが、今見ている状態は別
    edit(&mut d, &[], |d| {
        let p = d.layer_mut(a).unwrap().part_mut().unwrap();
        (p.states.as_mut().unwrap().hover.dy, p.state) = (3.0, State::Hover);
    });
    let p = d.layer(b).unwrap().part().unwrap();
    assert_eq!((p.states.unwrap().hover.dy, p.state), (3.0, State::Normal));
}

#[test]
fn place_size_and_visibility_are_each_ones_own() {
    let (mut d, a, b) = two();
    let was = d.layer(a).unwrap().clone();
    edit(&mut d, &[], |d| {
        let l = d.layer_mut(b).unwrap();
        l.translate(Vec2::new(5.0, 80.0));
        l.transform(kurbo::Point::new(400.0, 200.0), 2.0, 90.0);
        (l.visible, l.name) = (false, "写し".into());
        l.export = Some("btn_b".into());
    });
    assert_eq!(d.layer(a).unwrap(), &was);
    // 2倍にした写しでは、縁も動かした幅も2倍になる
    let (x, y) = (kid(&d, b, 0).xf.x, kid(&d, b, 0).xf.y);
    edit(&mut d, &[a], |d| {
        let l = kid_mut(d, a, 0);
        (l.xf.x, l.effects.strokes[0].width) = (l.xf.x + 10.0, 5.0);
    });
    let l = kid(&d, b, 0);
    assert_eq!(l.effects.strokes[0].width, 10.0);
    assert!((l.xf.x - x).abs() < 1e-6 && (l.xf.y - y - 20.0).abs() < 1e-6, "90度回っているので、下へ動く {:?}", l.xf);
    // 2倍の方で直すと、元の方は半分になる
    edit(&mut d, &[b], |d| kid_mut(d, b, 0).effects.strokes[0].width = 30.0);
    assert_eq!(kid(&d, a, 0).effects.strokes[0].width, 15.0);
    assert!(!d.layer(b).unwrap().visible && d.layer(a).unwrap().visible);
}

#[test]
fn stretched_copies_keep_their_size() {
    let (mut d, a, b) = two();
    edit(&mut d, &[], |d| {
        let Content::Shape(s) = &mut kid_mut(d, b, 0).content else { panic!() };
        s.w = 340.0;
    });
    edit(&mut d, &[a], |d| {
        let Content::Shape(s) = &mut kid_mut(d, a, 0).content else { panic!() };
        (s.w, s.h, s.radius) = (210.0, 50.0, 22.0);
    });
    let s = shape(kid(&d, b, 0));
    assert_eq!((s.w, s.h, s.radius), (350.0, 50.0, 22.0));
}

#[test]
fn adding_removing_and_reordering_are_shared() {
    let (mut d, a, b) = two();
    edit(&mut d, &[], |d| d.layer_mut(b).unwrap().transform(kurbo::Point::ZERO, 2.0, 0.0));
    edit(&mut d, &[a], |d| {
        let mut l = rect(d, 110.0, 105.0, 10.0, 10.0, 0xffffff);
        l.export = Some("dot".into());
        d.layer_mut(a).unwrap().children_mut().unwrap().insert(1, l);
    });
    let l = kid(&d, b, 1);
    assert_eq!((l.xf.x, l.xf.y, shape(l).w, l.effects.strokes[0].width, l.export.clone()), (820.0, 210.0, 20.0, 8.0, None));
    // 増えた物も、続けて連動する
    edit(&mut d, &[b], |d| *kid_mut(d, b, 1).fill_mut().unwrap() = Fill::Solid(Color::hex(0x123456)));
    assert_eq!(kid(&d, a, 1).fill_ref(), Some(&Fill::Solid(Color::hex(0x123456))));
    // 中で複製すると、別々の物として増える
    edit(&mut d, &[a], |d| {
        let l = kid(d, a, 1).clone();
        let l = d.duplicate(&l);
        d.layer_mut(a).unwrap().children_mut().unwrap().push(l);
    });
    edit(&mut d, &[a], |d| *kid_mut(d, a, 3).fill_mut().unwrap() = Fill::None);
    assert_eq!((kid(&d, b, 3).fill_ref(), kid(&d, b, 1).fill_ref()), (Some(&Fill::None), Some(&Fill::Solid(Color::hex(0x123456)))));
    // まとめる、並べ替える、消す
    edit(&mut d, &[b], |d| {
        let ids = [kid(d, b, 0).id, kid(d, b, 1).id];
        d.group(&ids);
    });
    assert_eq!((d.layer(a).unwrap().children().len(), kid(&d, a, 0).children().len()), (3, 2));
    let first = kid(&d, a, 1).id;
    edit(&mut d, &[a], |d| drop(d.remove(first)));
    assert_eq!(d.layer(b).unwrap().children().len(), 2);
    assert!(kid(&d, b, 0).is_folder());
    // 片方を丸ごと消しても、もう片方は残る
    edit(&mut d, &[], |d| drop(d.remove(b)));
    assert_eq!((d.layer(a).unwrap().children().len(), d.linked_with(a)), (2, vec![a]));
}

#[test]
fn moving_a_piece_from_one_copy_to_the_other_keeps_one() {
    let (mut d, a, b) = two();
    let from = kid(&d, a, 1).id;
    let to = kid(&d, b, 0).id;
    edit(&mut d, &[a], |d| assert!(d.move_layer(from, to, MoveTo::Above)));
    assert_eq!((d.layer(a).unwrap().children().len(), d.layer(b).unwrap().children().len()), (2, 2));
    edit(&mut d, &[b], |d| text_mut(d.layer_mut(from).unwrap()).size = 44.0);
    let n = d.layer(a).unwrap().children().iter().position(|l| matches!(l.content, Content::Text(_))).unwrap();
    assert_eq!(text(kid(&d, a, n)).size, 44.0);
}

#[test]
fn nested_links_work_and_never_contain_themselves() {
    // 2つの連動するボタンが入った、連動するメニュー
    let (mut d, a, b) = two();
    let menu = d.group(&[a, b]).unwrap();
    d.make_part(&[menu]);
    let copy = twin_of(&mut d, menu, 100.0);
    assert_eq!(d.linked_with(a).len(), 4);
    let inner = kid(&d, copy, 1).id;
    let x: Vec<f64> = d.linked_with(a).iter().map(|&i| kid(&d, i, 0).xf.x).collect();
    // 一番内側を直すと、4つとも1回ずつ変わる
    edit(&mut d, &[inner, copy], |d| {
        let l = kid_mut(d, inner, 0);
        (l.xf.x, l.opacity) = (l.xf.x + 3.0, 0.5);
    });
    let now: Vec<(f64, f64)> = d.linked_with(a).iter().map(|&i| (kid(&d, i, 0).xf.x, kid(&d, i, 0).opacity)).collect();
    assert_eq!(now, x.iter().map(|x| (x + 3.0, 0.5)).collect::<Vec<_>>());
    // メニューの中でボタンを動かして大きくすると、もう1つのメニューの、対になるボタンだけが変わる
    let (a1, b1) = (kid(&d, copy, 0).id, inner);
    let still = kid(&d, b1, 0).clone();
    edit(&mut d, &[menu], |d| {
        let l = d.layer_mut(a).unwrap();
        l.translate(Vec2::new(0.0, 50.0));
        l.transform(kurbo::Point::ZERO, 2.0, 0.0);
    });
    let (p, q) = (kid(&d, a, 0), kid(&d, a1, 0));
    assert_eq!((shape(q).w, q.effects.strokes[0].width, d.layer(a1).unwrap().link().unwrap().scale), (400.0, 8.0, 2.0));
    assert!((q.xf.y - p.xf.y).abs() < 1e-6);
    assert_eq!(kid(&d, b1, 0), &still);
    // 自分の中へ自分を入れると、入れた方の連動が外れる
    edit(&mut d, &[a, menu], |d| {
        let l = d.layer(copy).unwrap().clone();
        let l = d.duplicate(&l);
        d.layer_mut(a).unwrap().children_mut().unwrap().push(l);
    });
    let mut count = 0;
    d.screens[0].layers.iter().for_each(|l| l.visit(&mut |_| count += 1));
    assert!(count < 80, "{count}");
    let before = d.clone();
    assert_eq!(d.sync(&before, &[]), 0);
}

#[test]
fn words_follow_only_when_asked() {
    let (mut d, a, b) = two();
    let (ta, tb) = (kid(&d, a, 1).id, kid(&d, b, 1).id);
    text_mut(d.layer_mut(ta).unwrap()).text = "設定".into();
    d.sync_words(ta, false);
    assert_eq!(text(d.layer(tb).unwrap()).text, "はじめる");
    // 切り替えると、すぐに揃う
    edit(&mut d, &[], |d| d.layer_mut(a).unwrap().part_mut().unwrap().link.as_mut().unwrap().words = true);
    assert_eq!(text(d.layer(tb).unwrap()).text, "設定");
    assert!(d.layer(b).unwrap().link().unwrap().words);
    text_mut(d.layer_mut(tb).unwrap()).text = "終わる".into();
    d.sync_words(tb, false);
    assert_eq!(text(d.layer(ta).unwrap()).text, "終わる");
}

#[test]
fn separate_buttons_can_be_made_alike() {
    let (mut d, a, b) = two();
    d.unshare(a);
    d.unshare(b);
    text_mut(kid_mut(&mut d, b, 1)).text = "設定".into();
    *kid_mut(&mut d, b, 0).fill_mut().unwrap() = Fill::None;
    d.layer_mut(b).unwrap().export = Some("btn_set".into());
    edit(&mut d, &[], |d| assert!(d.link_to(b, a, Vec2::new(300.0, 0.0))));
    assert_eq!((kid(&d, b, 0).fill_ref(), kid(&d, b, 0).xf.x, text(kid(&d, b, 1)).text.as_str()), (kid(&d, a, 0).fill_ref(), 400.0, "設定"));
    assert_eq!(d.layer(b).unwrap().export.as_deref(), Some("btn_set"));
    edit(&mut d, &[b], |d| kid_mut(d, b, 0).opacity = 0.3);
    assert_eq!(kid(&d, a, 0).opacity, 0.3);
    edit(&mut d, &[], |d| d.unshare(b));
    edit(&mut d, &[b], |d| kid_mut(d, b, 0).opacity = 0.8);
    assert_eq!(kid(&d, a, 0).opacity, 0.3);
}

#[test]
fn drawn_pictures_and_masks_are_shared() {
    let (mut d, a, b) = two();
    let px = |v: u8| std::sync::Arc::new(Cells::<4>::from_flat(0, 0, 0, 2, 1, &[v, 0, 0, 255, 0, v, 0, 255]));
    let hide = |v: u8| std::sync::Arc::new(Cells::<1>::from_flat(0, 0, 0, 2, 1, &[v, v]));
    let (p9, p50, h80) = (px(9), px(50), hide(80));
    edit(&mut d, &[a], |d| {
        let mut l = Layer::new(d.new_id(), Content::Paint { px: p9.clone() });
        l.xf = Xf::at(120.0, 110.0);
        l.mask = Some(Mask { hide: h80.clone(), ..l.new_mask() });
        d.layer_mut(a).unwrap().children_mut().unwrap().push(l);
        // 部品全体のマスク
        let l = d.layer_mut(a).unwrap();
        l.mask = Some(Mask { hide: hide(200), at: kurbo::Affine::translate((100.0, 100.0)) });
    });
    assert_eq!(kid(&d, b, 2).paint(), Some(&p9));
    assert_eq!(kid(&d, b, 2).mask.as_ref().unwrap().hide, h80);
    assert_eq!(d.layer(b).unwrap().mask.as_ref().unwrap().at.translation(), Vec2::new(400.0, 100.0));
    edit(&mut d, &[b], |d| {
        kid_mut(d, b, 2).content = Content::Paint { px: p50.clone() };
        d.layer_mut(b).unwrap().mask = None;
    });
    assert_eq!((kid(&d, a, 2).paint(), d.layer(a).unwrap().mask.is_none()), (Some(&p50), true));
}

#[test]
fn a_flipped_copy_moves_the_other_way() {
    let (mut d, a, b) = two();
    edit(&mut d, &[], |d| {
        d.layer_mut(b).unwrap().visit_mut(&mut |l| {
            if !l.is_folder() {
                (l.xf.x, l.xf.sx) = (1000.0 - l.xf.x, -1.0);
            }
        })
    });
    let x = kid(&d, b, 0).xf.x;
    edit(&mut d, &[a], |d| {
        let l = kid_mut(d, a, 0);
        (l.xf.x, l.xf.rot) = (l.xf.x + 4.0, 10.0);
        let l = rect(d, 110.0, 100.0, 5.0, 5.0, 0);
        d.layer_mut(a).unwrap().children_mut().unwrap().push(l);
    });
    assert_eq!((kid(&d, b, 0).xf.x, kid(&d, b, 0).xf.rot), (x - 4.0, -10.0));
    assert_eq!((kid(&d, b, 2).xf.sx, kid(&d, b, 2).xf.x, kid(&d, b, 2).xf.y), (-1.0, x - 10.0, 100.0));
}

#[test]
fn links_from_another_work_get_new_marks() {
    let (d, a, b) = two();
    let (mut other, c, _) = two();
    let mut list = vec![d.layer(a).unwrap().clone(), d.layer(b).unwrap().clone()];
    other.adopt_links(&mut list);
    let ids: Vec<Id> = list
        .iter()
        .map(|l| {
            let l = other.duplicate(l);
            let id = l.id;
            other.screens[0].layers.push(l);
            id
        })
        .collect();
    assert_eq!((other.linked_with(ids[0]), other.linked_with(c).len()), (ids, 2));
}

#[test]
fn variants_switch_in_every_copy() {
    let (mut d, a, b) = two();
    let one = |on: bool| {
        move |d: &mut Document, id: Id| {
            if let Content::Folder(f) = &mut d.layer_mut(id).unwrap().content {
                f.one = on;
            }
        }
    };
    edit(&mut d, &[a], |d| {
        one(true)(d, a);
        d.settle_variants(&d.clone());
    });
    let seen = |d: &Document, i: Id| d.layer(i).unwrap().children().iter().map(|l| l.visible).collect::<Vec<_>>();
    assert!(d.layer(b).unwrap().is_variant());
    assert_eq!((seen(&d, a), seen(&d, b)), (vec![false, true], vec![false, true]));
    let first = kid(&d, b, 0).id;
    edit(&mut d, &[b], |d| d.show_option(b, Some(first)));
    assert_eq!((seen(&d, a), seen(&d, b)), (vec![true, false], vec![true, false]));
    edit(&mut d, &[a], |d| d.layer_mut(a).unwrap().children_mut().unwrap()[0].keep = true);
    assert!(kid(&d, b, 0).keep);
    edit(&mut d, &[a], |d| {
        d.layer_mut(a).unwrap().children_mut().unwrap()[0].keep = false;
        one(false)(d, a);
    });
    assert!(!kid(&d, b, 0).keep && !d.layer(b).unwrap().is_variant());
}
