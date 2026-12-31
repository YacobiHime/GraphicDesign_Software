//! 加筆・切り抜き・加工の描画。
use std::sync::Arc;

use gd_core::{
    brush::{self, Tip, Trace},
    kurbo::{Affine, Point, Rect, Shape as _},
    *,
};
use gd_render::{Renderer, Scene, TILE, erase_region, hide_region};
use gd_text::Fonts;

struct Bench {
    doc: Document,
    r: Renderer,
}

fn fonts() -> Arc<Fonts> {
    Arc::new(Fonts::from_files(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../gd-text/tests/fonts/BIZUDPGothic-subset.ttf")]))
}

impl Bench {
    fn new(w: u32, h: u32, bg: Option<Color>) -> Self {
        Bench { doc: Document::new("画面", w, h, bg), r: Renderer::new(fonts()) }
    }
    fn picture(&mut self, w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Content {
        let px: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| f(x, y)).collect();
        let a = self.doc.new_id();
        self.doc.assets.insert(a, Arc::new(Asset { name: "絵".into(), width: w, height: h, cut: None, origin: [0, 0], source: None, pixels: Arc::new(px) }));
        Content::Image { asset: a, nine: None }
    }
    fn push(&mut self, c: Content) -> Id {
        let id = self.doc.new_id();
        self.doc.screens[0].layers.push(Layer::new(id, c));
        id
    }
    fn layer(&mut self, id: Id) -> &mut Layer {
        self.doc.layer_mut(id).unwrap()
    }
    fn scene(&mut self) -> Scene {
        self.r.scenes(&self.doc).remove(0)
    }
    fn at(&mut self, x: usize, y: usize) -> [u8; 4] {
        let w = self.doc.screens[0].width as usize;
        self.scene().flatten()[(y * w + x) * 4..][..4].try_into().unwrap()
    }
    /// 薄く見せるのをやめれば、元どおりになるか。
    fn same_as_ghost_free(&mut self, id: Id) {
        assert_eq!(self.r.ghost.take(), Some(id));
        self.same_as_fresh();
    }
    /// 続きから描いた結果が、初めから描いた結果と同じか。
    fn same_as_fresh(&mut self) {
        let a = self.scene();
        let b = Renderer::new(self.r.fonts.clone()).scenes(&self.doc).remove(0);
        let (p, q) = (a.flatten(), b.flatten());
        let w = self.doc.screens[0].width as usize;
        if let Some(i) = p.iter().zip(&q).position(|(a, b)| a.abs_diff(*b) > 1) {
            panic!("({}, {}) が違う: {:?} / {:?}", i / 4 % w, i / 4 / w, &p[i / 4 * 4..][..4], &q[i / 4 * 4..][..4]);
        }
        for k in 1..4 {
            assert!(a.tile(k, 0, 0).0.iter().zip(&b.tile(k, 0, 0).0).all(|(a, b)| a.abs_diff(*b) <= 1), "縮小版{k}が違う");
        }
    }
}

const ALL: [i32; 4] = [-9000, -9000, 9000, 9000];
fn near(a: [u8; 4], b: [u8; 4]) {
    assert!(a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2), "{a:?} != {b:?}");
}
fn stroke(to: Affine, pts: &[(f64, f64)], size: f64) -> Trace {
    let mut t = Trace::new(to, 0.0, 0.0, ALL);
    pts.iter().for_each(|&(x, y)| t.push(Tip { at: Point::new(x, y), size, flow: 1.0 }));
    t.finish();
    t
}
fn draw(l: &mut Layer, pts: &[(f64, f64)], size: f64, c: Color) {
    let to = l.xf.affine();
    let Content::Paint { px } = &mut l.content else { panic!() };
    let mut now = (**px).clone();
    stroke(to, pts, size).apply(px, &mut now, brush::paint(c, 1.0));
    *px = Arc::new(now);
}
fn hide(l: &mut Layer, pts: &[(f64, f64)], size: f64, back: bool) {
    let to = l.mask_affine().unwrap();
    let m = l.mask.as_mut().unwrap();
    let mut now = (*m.hide).clone();
    let mut t = stroke(to, pts, size);
    if back {
        t.apply(&m.hide, &mut now, brush::show(1.0))
    } else {
        t.apply(&m.hide, &mut now, brush::hide(1.0))
    }
    m.hide = Arc::new(now);
}
const RED: Color = Color::rgb(220, 30, 40);
fn blank() -> Content {
    Content::Paint { px: Arc::default() }
}

#[test]
fn drawing_only_repaints_where_the_brush_went() {
    let mut b = Bench::new(2000, 1000, Some(Color::WHITE));
    let id = b.push(blank());
    let before = b.scene();
    draw(b.layer(id), &[(100.0, 100.0), (180.0, 100.0)], 20.0, RED);
    let after = b.scene();
    // 一筆目は、塗った範囲だけ
    assert_eq!(after.changed(&before), Some([90, 90, 190, 110]));
    near(b.at(140, 100), [220, 30, 40, 255]);
    near(b.at(140, 140), [255, 255, 255, 255]);
    after.tile(1, 0, 0);
    draw(b.layer(id), &[(1500.0, 700.0), (1510.0, 700.0)], 20.0, RED);
    let c = b.scene().changed(&after).unwrap();
    assert!(c[0] >= 1408 && c[1] >= 640 && c[2] <= 1536 && c[3] <= 768, "{c:?}");
    // 何も変えなければ、描き直さない
    let s = b.scene();
    assert_eq!(b.scene().changed(&s), None);
}

#[test]
fn continued_drawing_matches_a_fresh_one() {
    // 大きさ・傾き・マスク・縁取りを変えながら描き足しても、初めから描き直した結果と変わらない
    for (rot, k, edge, blur) in [(0.0, 1.0, false, 0.0), (0.0, 1.7, false, 0.0), (31.0, 0.6, false, 0.0), (0.0, 0.4, true, 0.0), (12.0, 1.0, true, 6.0)] {
        let mut b = Bench::new(700, 420, Some(Color::rgb(240, 240, 250)));
        let pic = b.picture(500, 300, |x, y| [x as u8, y as u8, 90, if (x / 40 + y / 40) % 4 == 0 { 0 } else { 255 }]);
        let (below, id) = (b.push(pic), b.push(blank()));
        for i in [below, id] {
            let l = b.layer(i);
            l.xf = Xf { x: 90.0, y: 60.0, rot, sx: k, sy: k };
            l.mask = Some(l.new_mask());
            l.effects.blur = blur;
            if edge {
                l.effects.strokes = vec![Stroke { width: 5.0, color: Color::WHITE, corner: Corner::Round }];
            }
        }
        for i in 0..5 {
            let y = 80.0 + i as f64 * 60.0;
            draw(b.layer(id), &[(60.0, y), (300.0, y + 40.0), (620.0, y - 20.0)], 18.0, RED);
            hide(b.layer(id), &[(200.0 + i as f64 * 50.0, 20.0), (240.0, 400.0)], 14.0, false);
            hide(b.layer(below), &[(100.0, y), (500.0, y)], 22.0, i % 2 == 1);
            b.scene().tile(2, 0, 0);
            b.same_as_fresh();
        }
    }
}

#[test]
fn a_mask_hides_without_touching_the_picture() {
    let mut b = Bench::new(300, 200, Some(Color::WHITE));
    let pic = b.picture(300, 200, |_, _| [10, 120, 200, 255]);
    let id = b.push(pic);
    let l = b.layer(id);
    l.mask = Some(l.new_mask());
    hide(l, &[(50.0, 50.0), (150.0, 50.0)], 30.0, false);
    near(b.at(100, 50), [255, 255, 255, 255]);
    near(b.at(100, 90), [10, 120, 200, 255]);
    // 隠した所は、押しても選ばれない
    let d = b.doc.clone();
    let l = d.layer(id).unwrap();
    assert!(!b.r.hit(&d, l, Point::new(100.0, 50.0)));
    assert!(b.r.hit(&d, l, Point::new(100.0, 90.0)));
    // 絵を動かすと、消した所も一緒に動く
    b.layer(id).xf.x += 40.0;
    near(b.at(180, 50), [255, 255, 255, 255]);
    near(b.at(60, 50), [10, 120, 200, 255]);
    hide(b.layer(id), &[(90.0, 50.0), (190.0, 50.0)], 40.0, true);
    near(b.at(140, 50), [10, 120, 200, 255]);
}

#[test]
fn strokes_follow_the_cut_shape() {
    let mut b = Bench::new(300, 200, Some(Color::WHITE));
    let pic = b.picture(200, 100, |_, _| [10, 120, 200, 255]);
    let id = b.push(pic);
    let l = b.layer(id);
    (l.xf.x, l.xf.y) = (50.0, 50.0);
    l.effects.strokes = vec![Stroke { width: 6.0, color: Color::BLACK, corner: Corner::Sharp }];
    let limit = [0, 0, 200, 100];
    let cut = Rect::new(20.0, 20.0, 80.0, 80.0).to_path(0.1);
    l.mask = Some(l.new_mask());
    let hide = hide_region(&l.mask.as_ref().unwrap().hide, &cut, 0.0, true, limit);
    l.mask.as_mut().unwrap().hide = hide;
    // 囲んだ所だけが残り、その形に沿って縁取りが付く
    near(b.at(100, 100), [10, 120, 200, 255]);
    near(b.at(67, 100), [0, 0, 0, 255]);
    near(b.at(60, 100), [255, 255, 255, 255]);
    near(b.at(200, 100), [255, 255, 255, 255]);
    let d = b.doc.clone();
    let r = b.r.local_box(&d, d.layer(id).unwrap()).unwrap();
    assert_eq!((r.x0, r.y0, r.x1, r.y1), (20.0, 20.0, 80.0, 80.0));
}

#[test]
fn regions_cut_and_keep() {
    let path = Rect::new(10.0, 10.0, 30.0, 30.0).to_path(0.1);
    let limit = [0, 0, 100, 100];
    let cut = hide_region(&Cells::new(0), &path, 0.0, false, limit);
    assert_eq!((cut.get(20, 20), cut.get(5, 5), cut.get(500, 5)), ([255], [0], [0]));
    let keep = hide_region(&cut, &Rect::new(0.0, 0.0, 25.0, 25.0).to_path(0.1), 0.0, true, limit);
    // 前に消した所は、消えたまま
    assert_eq!((keep.get(20, 20), keep.get(5, 5), keep.get(40, 40), keep.get(500, 5)), ([255], [0], [255], [255]));
    let soft = hide_region(&Cells::new(0), &path, 10.0, false, limit);
    let edge = soft.get(10, 20)[0];
    assert!((100..156).contains(&edge), "縁は半分だけ隠れる: {edge}");

    let full = Cells::<4>::from_flat(0, 0, 0, 100, 100, &[9, 8, 7, 255].repeat(10_000));
    let a = erase_region(&full, &path, 0.0, false);
    let b = erase_region(&full, &path, 0.0, true);
    assert_eq!((a.get(20, 20)[3], a.get(50, 50)[3]), (0, 255));
    assert_eq!((b.get(20, 20)[3], b.get(50, 50)[3]), (255, 0));
    assert_eq!(b.ink(), Some([10, 10, 30, 30]));
}

#[test]
fn curves_and_adjustments_do_not_redraw_the_layer() {
    let mut b = Bench::new(100, 100, None);
    let pic = b.picture(100, 100, |_, _| [128, 64, 200, 255]);
    let id = b.push(pic);
    b.scene();
    let d = b.doc.clone();
    let first = b.r.raster(d.layer(id).unwrap()).unwrap().0;
    b.layer(id).effects.curves.all = vec![[0.0, 1.0], [1.0, 0.0]];
    near(b.at(50, 50), [127, 191, 55, 255]);
    b.layer(id).effects.curves.red = vec![[0.0, 0.0], [1.0, 0.0]];
    near(b.at(50, 50), [0, 191, 55, 255]);
    let d = b.doc.clone();
    assert!(Arc::ptr_eq(&first, &b.r.raster(d.layer(id).unwrap()).unwrap().0));
    // 縁取りがあっても、色は同じになる。縁取りの色は変わらない
    b.layer(id).xf.x = 20.0;
    b.layer(id).effects.strokes = vec![Stroke { width: 8.0, color: Color::rgb(200, 100, 50), corner: Corner::Round }];
    near(b.at(50, 50), [0, 191, 55, 255]);
    near(b.at(15, 50), [200, 100, 50, 255]);
}

#[test]
fn blur_keeps_the_edge_of_a_background() {
    let mut b = Bench::new(400, 300, None);
    let pic = b.picture(400, 300, |x, _| if x < 200 { [0, 0, 0, 255] } else { [255, 255, 255, 255] });
    let id = b.push(pic);
    for blur in [4.0, 30.0, 90.0] {
        b.layer(id).effects.blur = blur;
        // 白と黒の境目は、ちょうど中間の明るさになる
        let (l, r) = (b.at(199, 150)[0] as i32, b.at(200, 150)[0] as i32);
        assert!((l + r - 255).abs() < 8 && r - l < 60, "{l} {r}");
        // 画面の端は透けない
        assert_eq!(b.at(0, 0)[3], 255);
        assert_eq!(b.at(399, 299)[3], 255);
    }
    // 図形は、外へにじむ
    let mut c = Bench::new(200, 200, None);
    let id = c.push(Content::Shape(Shape { w: 60.0, h: 60.0, fill: Fill::Solid(Color::rgb(200, 0, 0)), ..Default::default() }));
    let l = c.layer(id);
    (l.xf.x, l.xf.y, l.effects.blur) = (70.0, 70.0, 12.0);
    let (inside, edge, out) = (c.at(100, 100), c.at(70, 100), c.at(62, 100));
    assert!(inside[3] > 250 && (100..156).contains(&edge[3]) && out[3] > 10 && out[3] < 100, "{inside:?} {edge:?} {out:?}");
    assert!(edge[0] > 195, "にじんだ所の色は濁らない: {edge:?}");
}

#[test]
fn a_folder_can_have_one_outline_around_everything() {
    let mut b = Bench::new(400, 300, Some(Color::rgb(0, 80, 0)));
    let (p, q) = (b.picture(80, 80, |_, _| [200, 0, 0, 255]), b.picture(80, 80, |_, _| [0, 0, 200, 255]));
    let (x, y) = (b.doc.new_id(), b.doc.new_id());
    let (mut one, mut two) = (Layer::new(x, p), Layer::new(y, q));
    (one.xf.x, one.xf.y) = (100.0, 100.0);
    (two.xf.x, two.xf.y) = (140.0, 100.0);
    let f = b.push(Content::Folder(Folder { children: vec![one, two], open: true, psd: None, psd_key: None, part: None }));
    b.layer(f).effects.strokes = vec![Stroke { width: 6.0, color: Color::WHITE, corner: Corner::Round }];
    near(b.at(97, 140), [255, 255, 255, 255]);
    near(b.at(223, 140), [255, 255, 255, 255]);
    // 重なった所には、縁取りが入らない
    near(b.at(137, 140), [200, 0, 0, 255]);
    near(b.at(150, 140), [0, 0, 200, 255]);
    let before = b.scene();
    b.layer(x).xf.x -= 50.0;
    b.layer(y).xf.x -= 50.0;
    assert!(b.scene().changed(&before).is_some());
    near(b.at(47, 140), [255, 255, 255, 255]);
    b.same_as_fresh();
    // マスクは、フォルダの全部に効く
    let l = b.layer(f);
    l.mask = Some(l.new_mask());
    hide(l, &[(0.0, 110.0), (300.0, 110.0)], 40.0, false);
    near(b.at(60, 110), [0, 80, 0, 255]);
    near(b.at(60, 128), [255, 255, 255, 255]);
    b.layer(f).effects.strokes.clear();
    near(b.at(60, 128), [0, 80, 0, 255]);
    near(b.at(60, 150), [200, 0, 0, 255]);
    b.same_as_fresh();
}

#[test]
fn pen_lines_and_shape_borders() {
    let mut b = Bench::new(300, 200, Some(Color::WHITE));
    let mut s = Shape { line: Some(8.0), fill: Fill::Solid(RED), ..Default::default() };
    let at = s.set_nodes(&[Node::corner(Point::new(50.0, 100.0)), Node::corner(Point::new(250.0, 100.0))], false);
    let id = b.push(Content::Shape(s));
    (b.layer(id).xf.x, b.layer(id).xf.y) = (at.x, at.y);
    near(b.at(150, 100), [220, 30, 40, 255]);
    near(b.at(150, 110), [255, 255, 255, 255]);
    let id = b.push(Content::Shape(Shape { w: 100.0, h: 60.0, line: Some(6.0), fill: Fill::Solid(Color::BLACK), ..Default::default() }));
    (b.layer(id).xf.x, b.layer(id).xf.y) = (20.0, 20.0);
    near(b.at(60, 20), [0, 0, 0, 255]);
    near(b.at(60, 50), [255, 255, 255, 255]);
}

#[test]
fn passing_folders_with_masks_and_tones() {
    let mut b = Bench::new(100, 100, Some(Color::rgb(200, 100, 50)));
    let p = b.picture(100, 100, |_, _| [100, 200, 50, 255]);
    let mut l = Layer::new(b.doc.new_id(), p);
    l.blend = BlendMode::Multiply;
    let f = b.push(Content::Folder(Folder { children: vec![l], open: true, psd: None, psd_key: None, part: None }));
    b.layer(f).blend = BlendMode::PassThrough;
    near(b.at(20, 20), [78, 78, 10, 255]);
    let l = b.layer(f);
    l.mask = Some(l.new_mask());
    hide(l, &[(0.0, 80.0), (100.0, 80.0)], 40.0, false);
    // 隠した所は下が見え、残りは「通過」のまま下に掛かる
    near(b.at(50, 80), [200, 100, 50, 255]);
    near(b.at(50, 20), [78, 78, 10, 255]);
}

#[test]
fn tiles_match_the_picture_with_masks() {
    let mut b = Bench::new(600, 300, Some(Color::rgb(20, 40, 60)));
    let p = b.picture(600, 300, |x, y| [(x / 3) as u8, y as u8, 200, 255]);
    let id = b.push(p);
    let l = b.layer(id);
    l.effects.adjust.saturation = 0.3;
    l.mask = Some(l.new_mask());
    hide(l, &[(10.0, 10.0), (590.0, 290.0)], 60.0, false);
    let s = b.scene();
    let (all, t) = (s.flatten(), s.tile(0, 1, 0).0);
    for y in 0..TILE as usize {
        let (a, b) = (&all[(y * 600 + TILE as usize) * 4..][..TILE as usize * 4], &t[y * TILE as usize * 4..][..TILE as usize * 4]);
        assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 1), "{y}行目");
    }
}

/// 消した所を戻す間は、隠れている部分が薄く見える。縁取りのある物も、フォルダも同じ。
#[test]
fn hidden_parts_can_be_seen_faintly() {
    let red = Color::hex(0xff0000);
    for (edge, folder) in [(false, false), (true, false), (true, true)] {
        let mut b = Bench::new(120, 100, Some(Color::WHITE));
        let mut id = b.push(Content::Shape(Shape { w: 80.0, h: 60.0, fill: Fill::Solid(red), ..Default::default() }));
        b.layer(id).xf = Xf::at(20.0, 20.0);
        if folder {
            id = b.doc.group(&[id]).unwrap();
        }
        if edge {
            b.layer(id).effects.strokes.push(Stroke { width: 4.0, color: Color::BLACK, corner: Default::default() });
        }
        let l = b.layer(id);
        l.mask = Some(l.new_mask());
        hide(l, &[(60.0, 0.0), (60.0, 100.0)], 30.0, false);
        near(b.at(60, 50), [255; 4]);
        near(b.at(30, 50), [255, 0, 0, 255]);
        b.r.ghost = Some(id);
        near(b.at(60, 50), [255, 166, 166, 255]);
        near(b.at(30, 50), [255, 0, 0, 255]);
        b.same_as_ghost_free(id);
    }
}
