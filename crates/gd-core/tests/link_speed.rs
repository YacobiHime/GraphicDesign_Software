//! 写しがたくさんある時の速さ。`cargo test --release -p gd-core --test link_speed -- --ignored --nocapture`

use gd_core::{kurbo::Vec2, *};

#[test]
#[ignore = "速さを測る"]
fn many_copies() {
    let mut d = Document::new("a", 1000, 1000, None);
    let kids: Vec<Layer> = (0..10)
        .map(|i| {
            let mut l = Layer::new(d.new_id(), Content::Shape(Shape { w: 20.0, h: 20.0, ..Default::default() }));
            l.xf = Xf::at(i as f64 * 30.0, 0.0);
            l
        })
        .collect();
    let ids: Vec<Id> = kids.iter().map(|l| l.id).collect();
    d.screens[0].layers = kids;
    let a = d.make_part(&ids).unwrap();
    d.share(a);
    for i in 1..100 {
        let l = d.layer(a).unwrap().clone();
        let mut n = d.duplicate(&l);
        n.translate(Vec2::new(0.0, i as f64 * 30.0));
        d.screens[0].layers.push(n);
    }
    let t = std::time::Instant::now();
    for i in 0..20 {
        let before = d.clone();
        d.layer_mut(ids[3]).unwrap().opacity = i as f64 / 40.0;
        assert_eq!(d.sync(&before, &[a]), 99);
    }
    println!("写し100個・中に10個ずつ: 1回 {:?}", t.elapsed() / 20);
}
