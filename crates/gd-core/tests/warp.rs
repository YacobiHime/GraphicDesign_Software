//! 絵の自由な変形。

use std::sync::Arc;

use gd_core::{
    kurbo::{Affine, BezPath, Point, Rect, Shape as _, Vec2},
    *,
};

fn picture(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Asset {
    let px = (0..w * h).flat_map(|i| f(i % w, i / w)).collect();
    Asset { name: "絵".into(), width: w, height: h, cut: None, warp: None, origin: [10, 20], source: None, pixels: Arc::new(px) }
}
fn smooth(w: u32, h: u32) -> Asset {
    picture(w, h, |x, y| [(x * 200 / w) as u8 + 20, (y * 200 / h) as u8 + 20, 90, 255])
}
fn field(a: &Asset) -> Field {
    let r = a.rect();
    Field::still(r, Affine::IDENTITY, r.width().max(r.height()))
}
fn corners(r: Rect) -> [Point; 4] {
    [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(Point::from)
}
fn at(a: &Asset, p: Point) -> [u8; 4] {
    let (x, y) = ((p.x.floor() as i32 - a.origin[0]) as usize, (p.y.floor() as i32 - a.origin[1]) as usize);
    a.pixels[(y * a.width as usize + x) * 4..][..4].try_into().unwrap()
}

#[test]
fn nothing_moves_and_whole_pixels_stay_sharp() {
    let a = picture(70, 50, |x, y| [(x * 37 % 256) as u8, (y * 91 % 256) as u8, (x * y % 256) as u8, if (x + y) % 3 == 0 { 0 } else { 255 - (x % 4) as u8 * 60 }]);
    let f = field(&a);
    assert!(f.is_still() && a.bent(Some(Arc::new(f.clone()))).warp.is_none());
    // 画素ぴったりの移動では、1つもにじまない
    let b = a.bent(Some(Arc::new(f.then(|_, q| q + Vec2::new(7.0, -3.0)))));
    for y in 0..50 {
        for x in 0..70 {
            let p = Point::new(x as f64 + 10.5, y as f64 + 20.5);
            let (want, got) = (at(&a, p), at(&b, p + Vec2::new(7.0, -3.0)));
            assert!(want == got || (want[3], got[3]) == (0, 0), "{x},{y} {want:?} {got:?}");
        }
    }
    // 元の画素は残り、いつでも戻せる
    assert!(Arc::ptr_eq(&b.flat().pixels, &a.pixels));
    assert_eq!(b.bent(None), a);
}

#[test]
fn the_four_corners_follow_the_perspective() {
    let a = smooth(600, 400);
    let r = a.rect();
    let to = [Point::new(60.0, 90.0), Point::new(590.0, 20.0), Point::new(620.0, 470.0), Point::new(80.0, 330.0)];
    let q = Quad::new(corners(r), to).unwrap();
    for (a, b) in corners(r).iter().zip(to) {
        assert!((q.at(*a) - b).hypot() < 1e-6);
    }
    let f = field(&a).then(|_, p| q.at(p));
    let b = a.bent(Some(Arc::new(f.clone())));
    for i in 1..20 {
        for j in 1..20 {
            let p = Point::new(r.x0 + r.width() * i as f64 / 20.0, r.y0 + r.height() * j as f64 / 20.0);
            assert!((f.at(p) - q.at(p)).hypot() < 0.02, "{p:?}");
            assert!((f.back(f.at(p)) - p).hypot() < 0.1, "{p:?}");
            let (want, got) = (at(&a, p), at(&b, q.at(p)));
            assert!((0..4).all(|i| want[i].abs_diff(got[i]) <= 2), "{p:?} {want:?} {got:?}");
        }
    }
    // 遠くの辺を通る直線も、まっすぐのまま
    let (s, m, e) = (q.at(Point::new(10.0, 20.0)), q.at(Point::new(310.0, 220.0)), q.at(Point::new(610.0, 420.0)));
    assert!((m - s).cross(e - s).abs() / (e - s).hypot() < 1e-6);
    // へこんだ形、裏返った形、つぶれた形は作らない
    let mut bad = to;
    bad[0] = Point::new(500.0, 400.0);
    assert!(Quad::is_fair(corners(r), to) && !Quad::is_fair(corners(r), bad));
    bad = [to[1], to[0], to[3], to[2]];
    assert!(!Quad::is_fair(corners(r), bad) && !Quad::is_fair(corners(r), [to[0]; 4]));
}

#[test]
fn no_holes_open_up_however_it_is_bent() {
    let a = smooth(300, 300);
    for n in 0..4 {
        let mut net = Net::new(4, corners(a.rect()));
        for (i, p) in net.pts.iter_mut().enumerate() {
            let s = (i * 7 + n * 5) as f64;
            *p += Vec2::new(s.sin() * 24.0, (s * 1.7).cos() * 24.0);
        }
        let r = a.rect();
        let f = field(&a).then(|_, p| net.at((p.x - r.x0) / r.width(), (p.y - r.y0) / r.height()));
        let b = a.bent(Some(Arc::new(f.clone())));
        for i in 0..90 {
            for j in 0..90 {
                let p = Point::new(r.x0 + 4.0 + i as f64 * 3.27, r.y0 + 4.0 + j as f64 * 3.27);
                assert_eq!(at(&b, f.at(p))[3], 255, "{n} {p:?}");
            }
        }
    }
}

#[test]
fn the_net_goes_through_its_points() {
    let q = [Point::new(0.0, 0.0), Point::new(90.0, 10.0), Point::new(100.0, 120.0), Point::new(-10.0, 100.0)];
    let mut net = Net::new(4, q);
    // まっすぐな四角では、外側まで同じ傾きで続く
    let flat = Net::new(3, corners(Rect::new(0.0, 0.0, 90.0, 60.0)));
    for (u, v) in [(0.3, 0.8), (-0.2, 0.5), (1.3, 1.1), (0.0, 1.0)] {
        assert!((flat.at(u, v) - Point::new(u * 90.0, v * 60.0)).hypot() < 1e-9, "{u} {v}");
    }
    net.pts[5] += Vec2::new(12.0, -7.0);
    for (i, p) in net.pts.iter().enumerate() {
        assert!((net.at((i % 4) as f64 / 3.0, (i / 4) as f64 / 3.0) - *p).hypot() < 1e-9);
    }
}

#[test]
fn rubbing_redraws_only_what_moved_and_matches_a_full_redraw() {
    let a = picture(500, 400, |x, y| [(x * 13 % 256) as u8, (y * 7 % 256) as u8, 60, if (x / 9 + y / 9) % 5 == 0 { 0 } else { 255 }]);
    let home = field(&a);
    let (mut f, mut now) = (home.clone(), a.clone());
    for (i, rub) in [Rub::Push, Rub::Push, Rub::Grow, Rub::Shrink, Rub::Undo, Rub::Push].into_iter().enumerate() {
        let c = Point::new(60.0 + i as f64 * 70.0, 100.0 + (i % 3) as f64 * 90.0);
        for t in (Touch { rub, at: c, by: Vec2::new(40.0, 25.0), r: 60.0, power: 1.0 }).split() {
            f = f.then(|p, q| t.at(p, q));
        }
        let next = Arc::new(f.clone());
        now = a.bent_from(Some(next.clone()), Some(&now));
        let whole = a.bent(Some(next));
        assert_eq!((now.width, now.height, now.origin), (whole.width, whole.height, whole.origin));
        let far = now.pixels.iter().zip(whole.pixels.iter()).filter(|(a, b)| a != b).count();
        assert_eq!(far, 0, "{i}回目");
    }
    // 元に戻すブラシを続けると、元の形に近づく
    let reach = |f: &Field| (0..400).map(|i| Point::new(20.0 + (i % 20) as f64 * 24.0, 30.0 + (i / 20) as f64 * 18.0)).map(|p| (f.at(p) - p).hypot()).fold(0.0, f64::max);
    let before = reach(&f);
    for _ in 0..80 {
        f = f.then(|p, q| Touch { rub: Rub::Undo, at: Point::new(260.0, 220.0), by: Vec2::ZERO, r: 900.0, power: 1.0 }.at(p, q));
    }
    assert!(before > 10.0 && reach(&f) < 0.5, "{before} {}", reach(&f));
}

#[test]
fn layers_on_different_grids_stay_together() {
    // 線画と塗りのように、範囲の違うレイヤーを同じ動きで変形しても、ずれない
    let q =
        Quad::new(corners(Rect::new(0.0, 0.0, 2000.0, 1500.0)), [Point::new(50.0, 90.0), Point::new(1900.0, 0.0), Point::new(2000.0, 1500.0), Point::new(0.0, 1300.0)]).unwrap();
    let t = Touch { rub: Rub::Push, at: Point::new(900.0, 700.0), by: Vec2::new(30.0, 20.0), r: 160.0, power: 1.0 };
    let go = |r: Rect, m: Affine| {
        let inv = m.inverse();
        let f = Field::still(r, m, 2000.0).then(|p, _| inv * q.at(m * p));
        t.split().fold(f, |f, t| f.then(|p, q| inv * t.at(m * p, m * q)))
    };
    let (a, m) = (go(Rect::new(0.0, 0.0, 2000.0, 1500.0), Affine::IDENTITY), Affine::translate((313.4, 207.7)) * Affine::scale(0.8));
    let b = go(Rect::new(300.0, 200.0, 1100.0, 900.0), m);
    for i in 0..400 {
        let p = Point::new(700.0 + (i % 20) as f64 * 20.0, 500.0 + (i / 20) as f64 * 20.0);
        let d = (a.at(p) - m * b.at(m.inverse() * p)).hypot();
        assert!(d < 0.05, "{p:?} {d}");
    }
}

#[test]
fn it_is_saved_in_a_short_form() {
    let a = smooth(900, 700);
    let f = field(&a).then(|_, p| p + Vec2::new((p.y / 50.0).sin() * 20.0, -p.x * 0.1));
    let s = serde_json::to_string(&f).unwrap();
    let b: Field = serde_json::from_str(&s).unwrap();
    assert!(b.is_whole());
    for i in 0..50 {
        let p = Point::new(10.0 + i as f64 * 17.0, 20.0 + i as f64 * 13.0);
        assert!((f.at(p) - b.at(p)).hypot() < 0.03);
    }
    assert!(s.len() < 120_000, "{}", s.len());
    assert!(serde_json::from_str::<Field>(&s.replace("\"d\":\"", "\"d\":\"!")).is_err());
    assert!(serde_json::from_str::<Field>(&s.replace("\"d\":\"", "\"d\":\"AA")).is_ok_and(|f| !f.is_whole()));
}

#[test]
fn masks_and_lines_bend_too() {
    let m = Cells::<1>::from_flat(0, 100, 100, 80, 60, &[255; 4800]);
    let f = Field::still(Rect::new(0.0, 0.0, 400.0, 400.0), Affine::IDENTITY, 400.0).then(|_, p| Point::new(p.x * 1.5, p.y + 50.0));
    let b = m.bent(&f);
    assert_eq!([b.get(151, 151)[0], b.get(268, 208)[0], b.get(140, 180)[0], b.get(275, 180)[0], b.get(200, 140)[0]], [255, 255, 0, 0, 0]);
    // 外側を隠すマスクは、外側も隠したまま
    let m = Cells::<1>::from_flat(255, 100, 100, 80, 60, &[0; 4800]);
    let b = m.bent(&f);
    assert_eq!((b.base(), b.get(200, 180)[0], b.get(20, 20)[0], b.get(140, 180)[0]), (255, 0, 255, 255));

    let path: BezPath = Rect::new(20.0, 20.0, 220.0, 120.0).to_path(0.1);
    let wave = Field::still(Rect::new(0.0, 0.0, 240.0, 240.0), Affine::IDENTITY, 240.0).then(|_, p| p + Vec2::new(0.0, (p.x / 30.0).sin() * 10.0));
    let bent = wave.path(&path);
    assert!(bent.elements().len() > 6 && bent.elements().len() < 60, "{}", bent.elements().len());
    for i in 0..=20 {
        let p = wave.at(Point::new(20.0 + i as f64 * 10.0, 20.0));
        let near = bent.segments().map(|s| kurbo::ParamCurveNearest::nearest(&s, p, 1e-6).distance_sq.sqrt()).fold(f64::MAX, f64::min);
        assert!(near < 0.2, "{i} {near}");
    }
}

#[test]
fn clearing_the_background_and_repainting_keep_the_shape() {
    let draw = |w: u32, h: u32| picture(w, h, move |x, y| if x > w / 4 && x < w * 3 / 4 && y > h / 4 && y < h * 3 / 4 { [200, 30, 30, 255] } else { [255, 255, 255, 255] });
    let a = draw(120, 120);
    let f = Arc::new(field(&a).then(|_, p| p + Vec2::new(30.0, (p.x - 70.0) * 0.3)));
    let b = a.bent(Some(f.clone())).with_cut(Some(a.guess_back().how));
    let (inside, outside) = (f.at(Point::new(70.0, 80.0)), f.at(Point::new(20.0, 30.0)));
    assert_eq!((at(&b, inside), at(&b, outside)[3]), ([200, 30, 30, 255], 0));
    assert!(b.flat().cut.is_some() && b.cut.is_none() && b.raw() == a.raw() && b.guess_back().plain);
    // 透明にするのをやめても、変形は残る
    let c = b.with_cut(None);
    assert_eq!((at(&c, outside), c.field()), ([255, 255, 255, 255], Some(&f)));
    // 変形を外しても、透明にした所は残る
    assert!(b.bent(None).cut.is_some() && b.bent(None).warp.is_none());
    // 2倍の大きさで描き直されても、同じ割合で変形する
    let big = draw(240, 240);
    let d = b.renew(240, 240, big.pixels.clone());
    let p = d.field().unwrap().at(Point::new(140.0, 160.0));
    assert_eq!((at(&d, p), d.flat().width), ([200, 30, 30, 255], 240));
    assert!((p - Point::new(inside.x * 2.0, inside.y * 2.0)).hypot() < 0.5);
}

#[test]
#[ignore = "速さを測る"]
fn speed() {
    let a = smooth(4000, 4000);
    let time = |s: &str, f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        (0..3).for_each(|_| f());
        println!("{s} {:.1?}", t.elapsed() / 3);
    };
    let r = a.rect();
    let q = Quad::new(corners(r), [Point::new(300.0, 90.0), Point::new(3900.0, 20.0), Point::new(4000.0, 4000.0), Point::new(80.0, 3300.0)]).unwrap();
    let f = Arc::new(field(&a).then(|_, p| q.at(p)));
    time("4000×4000の全体", &mut || drop(a.bent(Some(f.clone()))));
    let old = a.bent(Some(f.clone()));
    let t = Touch { rub: Rub::Push, at: Point::new(2000.0, 2000.0), by: Vec2::new(20.0, 0.0), r: 200.0, power: 1.0 };
    time("なぞって一部だけ", &mut || drop(a.bent_from(Some(Arc::new(f.then(|p, q| t.at(p, q)))), Some(&old))));
    time("場だけ", &mut || drop(f.then(|p, q| t.at(p, q))));
}
