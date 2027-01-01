//! 素材1つを、縁取りや影のはみ出しまで含めて切り出す。

use std::sync::Arc;

use gd_core::{
    BlendMode, Content, Document, Effects, Id, Layer, Slice, State,
    kurbo::{Point, Rect},
    work::PieceKind,
};
use gd_render::Renderer;
use gd_text::Fonts;

use crate::{Item, NineSlice};

/// 1辺の限度。これより大きい画像は、多くのゲームとソフトで開けない
const LIMIT: i64 = 16384;
/// ぼかしが見えなくなるまでの幅
const SPREAD: f64 = 1.6;

#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// 切り出した素材。
pub struct Cut {
    /// 画面の左上から数えた、1倍での範囲 [左, 上, 右, 下]
    pub rect: [i32; 4],
    /// 画像の端から数えた、1倍での幅
    pub nine: Option<NineSlice>,
    /// 画像に入れなかった文字。レイヤーの番号と、画面での範囲
    pub texts: Vec<(Id, Rect)>,
    /// `images[倍率の順][状態の順]`
    pub images: Vec<Vec<Pixels>>,
    /// 影などを除いた、形の範囲
    pub shape: Rect,
    /// 書き出す時の姿にした素材
    layer: Layer,
}

impl Cut {
    /// 状態`s`の時の姿。
    pub(crate) fn shown(&self, s: State) -> Layer {
        with_state(&self.layer, s)
    }
}
fn with_state(l: &Layer, s: State) -> Layer {
    let mut l = l.clone();
    l.part_mut().into_iter().for_each(|p| p.state = s);
    l
}

/// 書き出す時の姿にする。中にある別の素材は抜き、中の部品は通常の状態に戻す。
fn tidy(list: &mut Vec<Layer>, no_text: bool, texts: &mut Vec<Layer>) {
    let mut gone = false;
    list.retain(|l| {
        // 抜いた物で切り抜いていた物は、一緒に抜く
        if l.clip && gone {
            return false;
        }
        let text = no_text && matches!(l.content, Content::Text(_));
        gone = l.export.is_some() || text;
        if text && l.export.is_none() && l.visible {
            texts.push(l.clone());
        }
        !gone
    });
    for l in list {
        l.part_mut().into_iter().for_each(|p| p.state = State::Normal);
        l.children_mut().into_iter().for_each(|c| tidy(c, no_text, texts));
    }
}

/// 影と光彩の角が、形の角よりどれだけ内側まで続くか。[左, 上, 右, 下]
fn reach(l: &Layer) -> [f64; 4] {
    let mut r = [0.0f64; 4];
    l.visit(&mut |l| {
        let Effects { shadow, glow, .. } = &l.effects;
        if let Some(s) = shadow {
            let b = s.blur * SPREAD;
            let e = [s.dx + b, s.dy + b, b - s.dx, b - s.dy];
            (0..4).for_each(|i| r[i] = r[i].max(e[i]));
        }
        for b in glow.iter().map(|g| g.blur).chain([l.effects.blur]) {
            r.iter_mut().for_each(|v| *v = v.max(b * SPREAD));
        }
    });
    r
}

fn union(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// 透明でない画素が収まる範囲
pub(crate) fn trim(px: &[u8], [x0, y0, x1, y1]: [i32; 4]) -> Option<[i32; 4]> {
    let w = (x1 - x0) as usize;
    let mut out: Option<[i32; 4]> = None;
    for (y, row) in px.chunks_exact(w * 4).enumerate().take((y1 - y0) as usize) {
        let mut on = row.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 0).map(|(x, _)| x);
        let Some(a) = on.next() else { continue };
        let b = on.next_back().unwrap_or(a);
        let line = [x0 + a as i32, y0 + y as i32, x0 + b as i32 + 1, y0 + y as i32 + 1];
        out = Some(out.map_or(line, |o| union(o, line)));
    }
    out
}

/// くり返す模様の1ますを、画面ごと描く。
fn tile(doc: &Document, item: &Item, scales: &[u32], fonts: &Arc<Fonts>) -> Option<Cut> {
    let s = doc.screen(item.id)?;
    let mut work = Document::new("", 1, 1, None);
    work.assets.clone_from(&doc.assets);
    let images = scales
        .iter()
        .map(|&k| {
            let mut s = s.clone();
            (s.width, s.height) = (s.width.saturating_mul(k), s.height.saturating_mul(k));
            if s.width as i64 > LIMIT || s.height as i64 > LIMIT {
                return None;
            }
            if k != 1 {
                s.layers.iter_mut().for_each(|l| l.transform(Point::ZERO, k as f64, 0.0));
            }
            let (width, height) = (s.width, s.height);
            work.screens = vec![s];
            Some(vec![Pixels { width, height, pixels: Renderer::new(fonts.clone()).scenes(&work).remove(0).flatten() }])
        })
        .collect::<Option<Vec<_>>>()?;
    let layer = Layer::new(0, Content::Folder(gd_core::Folder::new(vec![])));
    Some(Cut { rect: [0, 0, s.width as i32, s.height as i32], nine: None, texts: vec![], images, shape: Rect::new(0.0, 0.0, s.width as f64, s.height as f64), layer })
}

/// 素材を、それぞれの倍率と状態で描く。何も見えない素材はNone。
pub fn cut(doc: &Document, item: &Item, scales: &[u32], fonts: &Arc<Fonts>) -> Option<Cut> {
    if doc.screen(item.id).is_some() {
        return tile(doc, item, scales, fonts);
    }
    let mut l = doc.layer(item.id)?.clone();
    let mut r = Renderer::new(fonts.clone());
    // 緑の線と同じ基準。中身を抜く前の外枠で決める
    let outer = r.bounds(doc, &l)?;
    (l.visible, l.clip, l.export) = (true, false, None);
    if l.blend != BlendMode::PassThrough {
        l.blend = BlendMode::Normal;
    }
    let no_text = l.part().is_some_and(|p| p.no_text);
    let mut texts = vec![];
    if let Some(c) = l.children_mut() {
        tidy(c, no_text, &mut texts);
    }
    let texts = texts.iter().filter_map(|t| Some((t.id, r.bounds(doc, t)?))).collect();

    // 中の仕上げは画面の大きさで計算するので、元の画面と同じ大きさの紙に描く
    let size = doc.place(item.id).and_then(|p| doc.screen(p.screen)).map_or([1, 1], |s| [s.width, s.height]);
    let mut work = Document::new("", 1, 1, None);
    let mut assets = vec![];
    l.visit(&mut |l| {
        assets.extend(l.asset());
    });
    work.assets = assets.into_iter().filter_map(|a| Some((a, doc.assets.get(&a)?.clone()))).collect();
    let mut scenes = |l: &Layer, k: u32| -> Vec<gd_render::Scene> {
        (work.screens[0].width, work.screens[0].height) = (size[0].saturating_mul(k), size[1].saturating_mul(k));
        item.states
            .iter()
            .map(|&s| {
                work.screens[0].layers = vec![with_state(l, s)];
                r.scenes(&work).remove(0)
            })
            .collect()
    };

    // どの状態でも同じ大きさと位置になるよう、全部が入る範囲にする
    let plain = scenes(&l, 1);
    let all = plain.iter().filter_map(|s| s.bounds()).reduce(union)?;
    if (all[2] as i64 - all[0] as i64) > LIMIT || (all[3] as i64 - all[1] as i64) > LIMIT {
        return None;
    }
    let mut rect = plain.iter().filter_map(|s| trim(&s.cut(all), all)).reduce(union)?;
    let mut outer = outer;
    // ドット絵は、並べた時に大きさがそろうよう、紙の余白も残す
    let paper = [0, 0, size[0] as i32, size[1] as i32];
    if l.crisp && union(rect, paper) == paper && doc.place(item.id).and_then(|p| doc.screen(p.screen)).is_some_and(|s| s.piece == Some(PieceKind::Dots)) {
        rect = paper;
        outer = Rect::new(0.0, 0.0, size[0] as f64, size[1] as f64);
    }
    let [w, h] = [rect[2] - rect[0], rect[3] - rect[1]];

    let slice = l.part().and_then(|p| p.slice);
    let nine = slice.map(|s| {
        let part = l.part().expect("9スライスがあれば部品");
        let e = reach(&l);
        // 押した時に下がるボタンでも、どの状態の角も切れない幅にする
        let mut f = Slice::default();
        for &st in &item.states {
            let [dx, dy] = part.look(st).map_or([0.0; 2], |k| [k.dx.round(), k.dy.round()]);
            f.left = f.left.max(outer.x0 + dx + s.left - rect[0] as f64).ceil();
            f.top = f.top.max(outer.y0 + dy + s.top - rect[1] as f64).ceil();
            f.right = f.right.max(rect[2] as f64 - outer.x1 - dx + s.right).ceil();
            f.bottom = f.bottom.max(rect[3] as f64 - outer.y1 - dy + s.bottom).ceil();
        }
        // 影の角も入れる。狭くて入り切らない時は、形の角を残した上で、入るだけ入れる
        let more = |a: &mut f64, b: &mut f64, ea: f64, eb: f64, len: i32| {
            let spare = len as f64 - 1.0 - *a - *b;
            let k = (spare / (ea + eb).max(1e-9)).clamp(0.0, 1.0);
            (*a, *b) = (*a + (ea * k).floor(), *b + (eb * k).floor());
        };
        more(&mut f.left, &mut f.right, e[0], e[2], w);
        more(&mut f.top, &mut f.bottom, e[1], e[3], h);
        let f = f.fit(w as f64, h as f64);
        NineSlice { left: f.left as u32, top: f.top as u32, right: f.right as u32, bottom: f.bottom as u32 }
    });

    let images = scales
        .iter()
        .map(|&k| {
            let big;
            let list = if k == 1 {
                &plain
            } else {
                let mut l = l.clone();
                l.transform(Point::ZERO, k as f64, 0.0);
                big = scenes(&l, k);
                &big
            };
            let q = rect.map(|v| v * k as i32);
            let (w, h) = (w as u32 * k, h as u32 * k);
            (w as i64 <= LIMIT && h as i64 <= LIMIT).then(|| list.iter().map(|s| Pixels { width: w, height: h, pixels: s.cut(q) }).collect())
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Cut { rect, nine, texts, images, shape: outer, layer: l })
}

/// 画面に出す1倍の見本。`states`の最初の状態を描く。大きさは、全部の状態を書き出した時と同じになる。
pub fn render(doc: &Document, id: Id, states: &[State], fonts: &Arc<Fonts>) -> Option<(Pixels, Option<NineSlice>)> {
    let c = cut(doc, &Item { id, screen: 0, name: String::new(), states: states.to_vec() }, &[1], fonts)?;
    Some((c.images.into_iter().next()?.into_iter().next()?, c.nine))
}
