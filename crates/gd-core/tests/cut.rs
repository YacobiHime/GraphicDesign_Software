//! 線だけを残す・背景を抜く計算の検査。

use std::sync::Arc;

use gd_core::*;

fn asset(w: u32, h: u32, f: impl Fn(f64, f64) -> [f64; 4]) -> Asset {
    let px = (0..w * h).flat_map(|i| f((i % w) as f64 + 0.5, (i / w) as f64 + 0.5).map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)).collect();
    Asset { name: "絵".into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }
}
fn mix(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 4] {
    let k = k.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k, 1.0]
}
const WHITE: [f64; 3] = [1.0; 3];
/// 中心が(50, 50)の輪の線の濃さ。太さは4、縁は1画素分なめらか。
fn ring(x: f64, y: f64, r: f64) -> f64 {
    2.5 - ((x - 50.0).hypot(y - 50.0) - r).abs()
}
fn at(a: &Asset, x: usize, y: usize) -> [u8; 4] {
    let i = (y * a.width as usize + x) * 4;
    a.pixels[i..i + 4].try_into().unwrap()
}
/// 色の上に重ねた物。
fn over(c: [u8; 4], back: [f64; 3]) -> [f64; 3] {
    let a = c[3] as f64 / 255.0;
    std::array::from_fn(|k| (c[k] as f64 / 255.0 * a + back[k] * (1.0 - a)) * 255.0)
}

#[test]
fn black_lines_become_clear_paper() {
    let a = asset(100, 100, |x, y| mix(WHITE, [0.0; 3], ring(x, y, 30.0)));
    let how = a.guess_line();
    assert_eq!(how, Cut::Line { faint: 0.0, strong: 0.0, color: Some(Color::BLACK), even: false });
    let b = a.with_cut(Some(how.clone()));
    assert_eq!((at(&b, 0, 0), at(&b, 50, 50), at(&b, 80, 50)), ([0; 4], [0; 4], [0, 0, 0, 255]));
    // 白い紙に重ねると、元の絵に戻る
    for (p, q) in b.pixels.chunks_exact(4).zip(a.pixels.chunks_exact(4)) {
        assert!((over(p.try_into().unwrap(), WHITE)[0] - q[0] as f64).abs() <= 1.0);
    }
    // 線の色を変えても、濃さは同じ
    let Cut::Line { faint, strong, even, .. } = how else { panic!() };
    let red = b.with_cut(Some(Cut::Line { faint, strong, even, color: Some(Color::hex(0xff0000)) }));
    assert!(red.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4)).all(|(p, q)| p[3] == q[3] && (p[3] == 0 || p[..3] == [255, 0, 0])));
    assert!(Arc::ptr_eq(red.raw(), &a.pixels));
    let back = red.with_cut(None);
    assert!(back == a && Arc::ptr_eq(&back.pixels, &a.pixels));
}

#[test]
fn colored_lines_keep_their_color() {
    let a = asset(100, 100, |x, y| if x < 50.0 { mix(WHITE, [0.8, 0.1, 0.2], ring(x, y, 30.0)) } else { mix(WHITE, [0.1, 0.2, 0.7], ring(x, y, 30.0)) });
    let how = a.guess_line();
    let Cut::Line { color: None, .. } = how else { panic!("{how:?}") };
    let b = a.with_cut(Some(Cut::Line { faint: 0.0, strong: 0.0, color: None, even: false }));
    for (p, q) in b.pixels.chunks_exact(4).zip(a.pixels.chunks_exact(4)) {
        let o = over(p.try_into().unwrap(), WHITE);
        assert!((0..3).all(|k| (o[k] - q[k] as f64).abs() <= 1.5), "{p:?} {q:?}");
    }
}

/// 影のある紙に鉛筆で描いた写真。紙は透明になり、線は残る。
#[test]
fn shadows_on_paper_are_taken_away() {
    let noise = |x: f64, y: f64| ((x * 12.9898 + y * 78.233).sin() * 43758.5453).fract() * 0.03;
    let a = asset(400, 300, |x, y| {
        let shade = 0.95 - 0.35 * (x / 400.0);
        let line = 1.0 - 0.55 * (2.0 - ((x / 3.0 + y / 3.0) % 30.0 - 15.0).abs()).clamp(0.0, 1.0);
        let v = (shade + noise(x, y)) * line;
        [v, v * 0.97, v * 0.9, 1.0]
    });
    let how = a.guess_line();
    let Cut::Line { faint, strong, color, even } = how else { panic!() };
    assert!(even && color == Some(Color::BLACK) && (1.0..20.0).contains(&faint) && (20.0..70.0).contains(&strong), "{faint} {strong}");
    let b = a.with_cut(Some(how));
    let (mut paper, mut line, mut np, mut nl) = (0u64, 0u64, 0, 0);
    for y in 0..300 {
        for x in 0..400 {
            let d = ((x as f64 / 3.0 + y as f64 / 3.0) % 30.0 - 15.0).abs();
            let v = at(&b, x, y)[3] as u64;
            if d < 0.7 {
                (line, nl) = (line + v, nl + 1);
            } else if d > 3.0 {
                (paper, np) = (paper + v, np + 1);
            }
        }
    }
    assert!((paper as f64 / np as f64) < 1.0, "紙 {}", paper as f64 / np as f64);
    assert!(line as f64 / nl as f64 > 215.0, "線 {}", line as f64 / nl as f64);
}

/// 線で囲まれた肌色の丸。中には、背景と同じ白い目がある。
fn face() -> Asset {
    asset(100, 100, |x, y| {
        let r = (x - 50.0).hypot(y - 50.0);
        let eye = 5.5 - (x - 50.0).hypot(y - 50.0);
        let skin = mix([1.0, 0.86, 0.78], WHITE, eye);
        let skin = [skin[0], skin[1], skin[2]];
        mix(if r < 30.0 { skin } else { WHITE }, [0.0; 3], ring(x, y, 30.0) - 0.5)
    })
}
fn how(limit: f64, all: bool, spots: Vec<Spot>) -> Option<Cut> {
    Some(Cut::Back { color: Color::WHITE, limit, all, spots })
}

#[test]
fn the_back_goes_without_a_white_fringe() {
    let a = face();
    let g = a.guess_back();
    assert!(g.plain && !g.clear && g.how == how(3.0, false, vec![]).unwrap(), "{:?}", g.how);
    let b = a.with_cut(Some(g.how));
    // 囲まれた白は残り、外は抜ける
    assert_eq!((at(&b, 2, 2), at(&b, 50, 50), at(&b, 65, 50)), ([0; 4], [255; 4], [255, 219, 199, 255]));
    let green = [0.0, 0.5, 0.0];
    for y in 0..100 {
        for x in 0..100 {
            let r = (x as f64 + 0.5 - 50.0).hypot(y as f64 + 0.5 - 50.0);
            let c = at(&b, x, y);
            // 白い紙に置けば元と同じ。緑の上でも、線の外側に明るいふちが出ない
            let (w, g) = (over(c, WHITE), over(c, green));
            assert!((0..3).all(|k| (w[k] - at(&a, x, y)[k] as f64).abs() <= 4.0), "{x} {y} {c:?} {:?}", at(&a, x, y));
            assert!(r < 29.0 || (g[0] < 6.0 && g[2] < 6.0), "{x} {y} {c:?}");
            // 線の内側は、透けない
            assert!(r > 29.0 || c[3] == 255, "{x} {y} {c:?}");
        }
    }
}

#[test]
fn enclosed_places_go_when_asked() {
    let a = face();
    let b = a.with_cut(how(4.0, true, vec![]));
    assert_eq!((at(&b, 50, 50), at(&b, 65, 50)), ([0; 4], [255, 219, 199, 255]));
    // 押した所だけを抜く。違う色でもよい
    let b = a.with_cut(how(4.0, false, vec![a.spot(50, 50)]));
    assert_eq!((at(&b, 50, 50), at(&b, 65, 50), at(&b, 2, 2)), ([0; 4], [255, 219, 199, 255], [0; 4]));
    let b = a.with_cut(how(4.0, false, vec![a.spot(65, 50), Spot { at: [999, 0], color: [0; 3] }, Spot { at: [-1, 5], color: [0; 3] }]));
    assert_eq!((at(&b, 50, 50), at(&b, 65, 50)), ([255; 4], [0; 4]));
    // 描き直しても、同じやり方が残る
    let c = b.renew(200, 50, Arc::new([255, 255, 255, 255].repeat(200 * 50)));
    assert!(c.pixels.iter().all(|&v| v == 0) && c.cut.as_ref().unwrap().how == b.cut.as_ref().unwrap().how && c.raw().len() == 40000);
}

#[test]
fn only_plain_edges_are_called_plain() {
    let scene = asset(100, 60, |x, y| [x / 100.0, y / 60.0, 0.5, 1.0]);
    assert!(!scene.guess_back().plain);
    let clear = asset(100, 60, |x, y| if (x - 50.0).hypot(y - 30.0) < 20.0 { [1.0, 0.0, 0.0, 1.0] } else { [0.0; 4] });
    let g = clear.guess_back();
    assert!(g.clear && !g.plain);
    // 透けている所は、背景とみなして通り抜ける
    let b = clear.with_cut(Some(g.how));
    assert_eq!((at(&b, 0, 0)[3], at(&b, 50, 30)), (0, [255, 0, 0, 255]));
    // 人物が下で切れている絵も、背景は1色とみなす
    let bust = asset(100, 100, |x, y| if y > 60.0 && (x - 50.0).abs() < 45.0 { [0.2, 0.2, 0.6, 1.0] } else { [0.9, 0.95, 1.0, 1.0] });
    let g = bust.guess_back();
    assert!(g.plain && matches!(g.how, Cut::Back { color, .. } if color == Color([230, 242, 255, 255])), "{:?}", g.how);
    // とても小さい絵でも止まらない
    for (w, h) in [(1, 1), (1, 9), (7, 2)] {
        let a = asset(w, h, |x, _| [x / 9.0, 0.5, 1.0, 1.0]);
        a.with_cut(Some(a.guess_line()));
        a.with_cut(Some(Cut::Line { faint: 5.0, strong: 100.0, color: None, even: true }));
        a.with_cut(Some(a.guess_back().how));
    }
}

/// クリックで消した所に別の色を描いたら、描いた物を消さない。
#[test]
fn a_repainted_place_is_not_cut_again() {
    let a = face();
    let b = a.with_cut(how(4.0, false, vec![a.spot(50, 50)]));
    assert_eq!((at(&b, 50, 50), b.kept_spots()), ([0; 4], 0));
    // 目の所を青く塗った
    let blue = asset(100, 100, |x, y| if (x - 50.0).hypot(y - 50.0) < 12.0 { [0.0, 0.0, 1.0, 1.0] } else { at(&a, x as usize, y as usize).map(|v| v as f64 / 255.0) });
    let c = b.renew(100, 100, blue.pixels.clone());
    assert_eq!((at(&c, 50, 50), at(&c, 2, 2), c.kept_spots()), ([0, 0, 255, 255], [0; 4], 1));
    // 元の絵に戻れば、また消える
    let d = c.renew(100, 100, a.pixels.clone());
    assert_eq!((at(&d, 50, 50), d.kept_spots()), ([0; 4], 0));
    // 消す色の幅を0にしても、押した所は消える
    assert_eq!(at(&a.with_cut(how(0.0, false, vec![a.spot(50, 50)])), 50, 50), [0; 4]);
}
