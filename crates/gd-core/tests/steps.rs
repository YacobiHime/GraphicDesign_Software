//! 手順を作って、ほかの絵に当てる。

use std::sync::Arc;

use gd_core::{
    kurbo::{Point, Rect},
    steps::*,
    *,
};

/// 文字は、1文字の幅を大きさと同じとみなす。
fn bounds(d: &Document, l: &Layer) -> Option<Rect> {
    let b = match &l.content {
        Content::Image { asset, .. } => d.assets[asset].rect(),
        Content::Shape(s) => s.rect(),
        Content::Text(t) => Rect::new(0.0, 0.0, t.text.chars().count() as f64 * t.size, t.size),
        Content::Folder(f) => return f.children.iter().filter_map(|c| bounds(d, c)).reduce(|a, b| a.union(b)),
        _ => return None,
    };
    Some(l.xf.affine().transform_rect_bbox(b))
}
/// 白い紙の真ん中に、色の付いた四角がある絵。
fn picture(w: u32, h: u32, paper: [u8; 3]) -> Document {
    let mut d = Document::new("絵", w, h, None);
    let ink = |x: u32, y: u32| x > w / 4 && x < w * 3 / 4 && y > h / 4 && y < h * 3 / 4;
    let px = (0..w * h).flat_map(|i| if ink(i % w, i / w) { [200, 30, 60, 255] } else { [paper[0], paper[1], paper[2], 255] }).collect();
    let (a, l) = (d.new_id(), d.new_id());
    d.assets.insert(a, Arc::new(Asset { name: "絵.png".into(), width: w, height: h, cut: None, warp: None, origin: [0, 0], source: None, pixels: Arc::new(px) }));
    d.screens[0].layers.push(Layer::new(l, Content::Image { asset: a, nine: None }));
    d
}
const PIC: Id = 3;
fn text(d: &mut Document, s: &str, size: f64, x: f64, y: f64) -> Id {
    let id = d.new_id();
    let mut l = Layer::new(id, Content::Text(Text { text: s.into(), size, ..Default::default() }));
    l.xf = Xf::at(x, y);
    d.screens[0].layers.push(l);
    id
}
fn rect(d: &mut Document, r: Rect, c: u32) -> Id {
    let id = d.new_id();
    let mut l = Layer::new(id, Content::Shape(Shape { w: r.width(), h: r.height(), fill: Fill::Solid(Color::hex(c)), ..Default::default() }));
    l.xf = Xf::at(r.x0, r.y0);
    d.screens[0].layers.push(l);
    id
}
fn made(from: &Document, to: &Document) -> Found {
    Steps::between(from, to, 1, &[PIC], &mut bounds).unwrap()
}
fn names(s: &Steps) -> Vec<String> {
    s.list.iter().map(|x| s.label(x)).collect()
}
fn play(s: &Steps, d: &mut Document) -> Played {
    s.play(d, 1, &[PIC], &mut bounds)
}

#[test]
fn the_same_picture_ends_up_the_same() {
    let from = picture(400, 300, [250, 250, 250]);
    let mut to = from.clone();
    let how = to.assets[&2].guess_back().how;
    let new = to.assets[&2].with_cut(Some(how));
    to.assets.insert(2, Arc::new(new));
    let l = to.layer_mut(PIC).unwrap();
    l.effects.strokes.push(Stroke { color: Color::WHITE, width: 8.0, corner: Default::default() });
    l.effects.adjust.brightness = 20.0;
    l.opacity = 0.9;
    rect(&mut to, Rect::new(0.0, 240.0, 400.0, 300.0), 0x223344);
    text(&mut to, "サイン", 20.0, 330.0, 270.0);
    let back = rect(&mut to, Rect::new(0.0, 0.0, 400.0, 300.0), 0xffeedd);
    let b = to.remove(back).unwrap();
    to.insert(Place { screen: 1, parent: None, index: 0 }, b);
    let id = to.new_id();
    to.screens[0].layers.push(Layer::new(id, Content::Finish(Finish::new(FinishKind::Bloom))));

    let f = made(&from, &to);
    assert!(f.left.is_empty(), "{:?}", f.left);
    assert_eq!(
        names(&f.steps),
        [
            "背景を透明にする",
            "不透明度：90%",
            "縁取り",
            "色の調整",
            "「四角」を画面いっぱいに敷く",
            "「四角」を下の端に足す",
            "文字「サイン」を右下に足す",
            "仕上げ「光のにじみ」を掛ける"
        ]
    );
    let mut d = from.clone();
    let p = play(&f.steps, &mut d);
    assert_eq!((p.notes.len(), p.made.len()), (0, 4));
    assert_eq!(d.screens[0].layers.len(), to.screens[0].layers.len());
    for (a, b) in d.screens[0].layers.iter().zip(&to.screens[0].layers) {
        assert_eq!(Layer { id: 0, ..a.clone() }, Layer { id: 0, ..b.clone() });
    }
    assert_eq!(d.assets[&2].pixels, to.assets[&2].pixels);
}

#[test]
fn it_fits_a_picture_of_another_size_and_paper() {
    let from = picture(400, 300, [250, 250, 250]);
    let mut to = from.clone();
    let how = to.assets[&2].guess_back().how;
    let new = to.assets[&2].with_cut(Some(how));
    to.assets.insert(2, Arc::new(new));
    to.layer_mut(PIC).unwrap().effects.strokes.push(Stroke { color: Color::WHITE, width: 8.0, corner: Default::default() });
    let band = rect(&mut to, Rect::new(0.0, 240.0, 400.0, 300.0), 0x223344);
    text(&mut to, "サイン", 20.0, 330.0, 270.0);
    let mut s = made(&from, &to).steps;

    let mut d = picture(800, 600, [120, 200, 120]);
    let p = play(&s, &mut d);
    assert_eq!(p.notes, Vec::<String>::new());
    // 別の色の紙も抜ける
    let px = &d.assets[&2].pixels;
    assert_eq!((px[3], px[(300 * 800 + 400) * 4 + 3]), (0, 255));
    assert_eq!(d.layer(PIC).unwrap().effects.strokes[0].width, 16.0);
    let boxes: Vec<Rect> = p.made.iter().map(|&i| bounds(&d, d.layer(i).unwrap()).unwrap()).collect();
    assert_eq!(boxes, [Rect::new(0.0, 480.0, 800.0, 600.0), Rect::new(660.0, 540.0, 780.0, 580.0)]);

    // 縦長の絵でも、帯は端まで届き、文字ははみ出さない
    let mut d = picture(300, 1600, [255; 3]);
    let p = play(&s, &mut d);
    let boxes: Vec<Rect> = p.made.iter().map(|&i| bounds(&d, d.layer(i).unwrap()).unwrap()).collect();
    assert_eq!((boxes[0].x0, boxes[0].x1, boxes[0].y1), (0.0, 300.0, 1600.0));
    assert!(boxes[1].x0 >= 0.0 && boxes[1].x1 <= 300.0 && boxes[1].y1 < 1600.0);

    // 大きさを合わせない時は、画素の数のまま
    s.fit = false;
    let mut d = picture(800, 600, [255; 3]);
    let p = play(&s, &mut d);
    assert_eq!(d.layer(PIC).unwrap().effects.strokes[0].width, 8.0);
    assert_eq!(bounds(&d, d.layer(p.made[1]).unwrap()).unwrap(), Rect::new(730.0, 570.0, 790.0, 590.0));

    // 外した手順は当てない。上に重ねる相手がなくても、残りは当たる
    let i = s.list.iter().position(|x| matches!(x.act, Act::Add { id, .. } if id == band)).unwrap();
    s.list[i].on = false;
    let mut d = picture(400, 300, [255; 3]);
    assert_eq!(play(&s, &mut d).made.len(), 1);
    assert_eq!(d.screens[0].layers.len(), 2);
}

#[test]
fn the_screen_and_the_picture_are_laid_out_again() {
    // 決まった大きさの画面の、左下に収める
    let from = picture(1000, 1000, [255; 3]);
    let mut to = from.clone();
    (to.screens[0].width, to.screens[0].height, to.screens[0].background) = (1280, 720, Some(Color::hex(0x112233)));
    to.layer_mut(PIC).unwrap().xf = Xf { sx: 0.5, sy: 0.5, ..Xf::at(0.0, 220.0) };
    let s = made(&from, &to).steps;
    assert_eq!(names(&s), ["画面を1280×720にする", "画面の背景を#112233にする", "絵を画面に収める、左下に置く"]);
    let mut d = picture(2000, 1000, [255; 3]);
    play(&s, &mut d);
    assert_eq!((d.screens[0].width, d.screens[0].height), (1280, 720));
    assert_eq!(bounds(&d, d.layer(PIC).unwrap()).unwrap(), Rect::new(0.0, 470.0, 500.0, 720.0));

    // 絵はそのままで、下に余白を足す
    let mut to = from.clone();
    to.screens[0].height = 1200;
    let s = made(&from, &to).steps;
    assert_eq!(names(&s), ["画面を広げる（幅+0、高さ+200）"]);
    let mut d = picture(500, 500, [255; 3]);
    play(&s, &mut d);
    assert_eq!((d.screens[0].width, d.screens[0].height), (500, 600));
}

#[test]
fn a_look_goes_to_other_things_and_what_cannot_is_told() {
    let mut from = picture(400, 300, [255; 3]);
    let a = text(&mut from, "はじめる", 20.0, 40.0, 40.0);
    let b = rect(&mut from, Rect::new(200.0, 40.0, 260.0, 80.0), 0x00ff00);
    let mut to = from.clone();
    let l = to.layer_mut(a).unwrap();
    *l.fill_mut().unwrap() = Fill::grad(Color::hex(0xff0000), Color::hex(0x0000ff));
    l.effects.glow = Some(Glow::default());
    if let Content::Text(t) = &mut l.content {
        (t.size, t.text) = (30.0, "つづける".into());
    }
    l.xf.x += 12.0;
    to.layer_mut(PIC).unwrap().visible = false;
    let f = Steps::between(&from, &to, 1, &[a], &mut bounds).unwrap();
    let list = names(&f.steps);
    assert_eq!(list, ["「絵.png」を隠す", "絵を動かす", "色", "光彩", "文字の大きさ", "文字の中身"]);
    // 文字の中身は、始めは揃えない
    assert_eq!(f.steps.list.iter().map(|s| s.on).collect::<Vec<_>>(), [true, true, true, true, true, false]);

    let mut d = from.clone();
    let p = f.steps.play(&mut d, 1, &[b], &mut bounds);
    assert_eq!(p.notes, ["「文字の大きさ」は、種類の違う物には使えないので飛ばしました"]);
    assert_eq!(d.layer(b).unwrap().fill_ref(), to.layer(a).unwrap().fill_ref());
    assert!(d.layer(b).unwrap().effects.glow.is_some() && !d.layer(PIC).unwrap().visible);
    // 名前で指した相手がいない時
    d.layer_mut(PIC).unwrap().name = "別の名前".into();
    assert!(f.steps.play(&mut d, 1, &[b], &mut bounds).notes[0].contains("「絵.png」という名前"));
}

#[test]
fn a_folder_moves_as_one() {
    let mut from = Document::new("画面", 400, 300, None);
    let (a, b) = (rect(&mut from, Rect::new(10.0, 10.0, 30.0, 30.0), 1), rect(&mut from, Rect::new(50.0, 10.0, 70.0, 30.0), 2));
    let f = from.group(&[a, b]).unwrap();
    let mut to = from.clone();
    to.layer_mut(f).unwrap().transform(Point::new(40.0, 20.0), 2.0, 0.0);
    to.layer_mut(a).unwrap().opacity = 0.5;
    let s = Steps::between(&from, &to, 1, &[f], &mut bounds).unwrap();
    assert_eq!(names(&s.steps), ["絵を大きさ200%", "「四角」の不透明度：50%"]);
    let mut d = from.clone();
    s.steps.play(&mut d, 1, &[f], &mut bounds);
    assert_eq!(d, to);
}

#[test]
fn a_finished_work_can_be_taken_apart() {
    let mut d = picture(400, 300, [255; 3]);
    d.layer_mut(PIC).unwrap().effects.shadow = Some(Shadow::default());
    text(&mut d, "題名", 40.0, 160.0, 20.0);
    d.screens[0].name = "表紙".into();
    assert_eq!(d.main_picture(1), Some(PIC));
    let from = d.bare(1, PIC).unwrap();
    let s = made(&from, &d).steps;
    assert_eq!(names(&s), ["影", "文字「題名」を上に足す"]);
    // 保存して開き直しても同じ（足す物は別に残す）
    let mut t: Steps = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    t.stock = s.stock.clone();
    assert_eq!(t, s);
}
