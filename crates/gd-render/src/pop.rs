//! 枠から飛び出す絵。枠で切り抜いた絵のうち、選んだ側だけを、枠の上にもう一度重ねる。

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

use gd_core::{BlendMode, Cells, Content, Document, Folder, Id, Layer, Mask, ShapeKind, kurbo::Affine};

/// 枠の1辺を、この数の画素で表す
const UNIT: f64 = 512.0;
/// 枠の外へ、枠の大きさの何倍まで出せるか
const ROOM: f64 = 1.5;

/// 見せる所。割合は、枠の箱に対するもの。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Window {
    /// 左、上、右、下
    sides: [bool; 4],
    /// 枠の線の幅（1/512単位）
    inset: [u16; 2],
    /// 角の丸みを避けるために、内側まで重ねる幅
    deep: [u16; 2],
}

fn window(w: Window) -> Arc<Cells<1>> {
    static MADE: OnceLock<Mutex<HashMap<Window, Arc<Cells<1>>>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if made.len() > 64 {
        made.clear();
    }
    made.entry(w)
        .or_insert_with(|| {
            let n = ((1.0 + ROOM * 2.0) * UNIT) as usize;
            let (o, u) = ((ROOM * UNIT) as i32, UNIT as i32);
            let [l, t, r, b] = w.sides;
            let [ix, iy] = w.inset.map(i32::from);
            let [dx, dy] = w.deep.map(i32::from);
            let mut px = vec![255u8; n * n];
            for (y, row) in px.chunks_exact_mut(n).enumerate() {
                let y = y as i32 - o;
                let across = (t || y > iy) && (b || y < u - iy);
                for (x, v) in row.iter_mut().enumerate() {
                    let x = x as i32 - o;
                    let along = (l || x > ix) && (r || x < u - ix);
                    if t && y < dy && along || b && y > u - dy && along || l && x < dx && across || r && x > u - dx && across {
                        *v = 0;
                    }
                }
            }
            Arc::new(Cells::from_flat(255, 0, 0, n as u32, n as u32, &px))
        })
        .clone()
}

fn lid(l: &Layer, next: &mut Id) -> Option<Layer> {
    let part = l.part().filter(|p| p.pop.contains(&true))?;
    let ((shape, s), picture) = (l.slot()?, l.slot_picture()?);
    if s.w <= 0.0 || s.h <= 0.0 || !l.visible {
        return None;
    }
    // 枠の線は、形の内側に半分までかかる
    let mut edge: f64 = 0.0;
    for c in l.children() {
        if let Content::Shape(e) = &c.content {
            edge = edge.max(e.line.unwrap_or(0.0) / 2.0);
        }
    }
    let part_of = |v: f64, len: f64| ((v / len).clamp(0.0, 0.5) * UNIT).ceil() as u16;
    let round = match s.kind {
        ShapeKind::Rect => s.radius,
        _ => s.w.max(s.h),
    };
    let inset = [part_of(edge + 0.5, s.w), part_of(edge + 0.5, s.h)];
    let deep = [part_of(edge + round + 1.0, s.w), part_of(edge + round + 1.0, s.h)];
    let hide = window(Window { sides: part.pop, inset, deep });
    let at = shape.xf.affine() * Affine::scale_non_uniform(s.w / UNIT, s.h / UNIT) * Affine::translate((-ROOM * UNIT, -ROOM * UNIT));
    let mut p = picture.clone();
    p.clip = false;
    p.visit_mut(&mut |l| {
        *next -= 1;
        l.id = *next;
    });
    *next -= 1;
    let held = Layer { mask: Some(Mask { hide, at }), blend: BlendMode::Normal, ..Layer::new(*next, Content::Folder(Folder::new(vec![p]))) };
    *next -= 1;
    let mut part = part.clone();
    (part.slot, part.pop, part.slice, part.link) = (false, [false; 4], None, None);
    let blend = if l.blend == BlendMode::PassThrough { BlendMode::Normal } else { l.blend };
    let mut out =
        Layer { name: "飛び出した所".into(), blend, opacity: l.opacity, ..Layer::new(*next, Content::Folder(Folder { part: Some(part), ..Folder::new(vec![held]) })) };
    (out.effects.adjust, out.effects.curves) = (l.effects.adjust, l.effects.curves.clone());
    Some(out)
}

fn walk(list: &mut Vec<Layer>, next: &mut Id) {
    let mut i = 0;
    while i < list.len() {
        if let Some(lid) = lid(&list[i], next).filter(|_| !list[i].clip) {
            // 枠にクリッピングした物は、枠と離さない
            let after = i + 1 + list[i + 1..].iter().take_while(|l| l.clip).count();
            list.insert(after, lid);
            i = after + 1;
            continue;
        }
        if let Some(c) = list[i].children_mut() {
            walk(c, next);
        }
        i += 1;
    }
}

/// 枠から飛び出す絵があれば、飛び出した所をレイヤーとして足した作品を返す。
pub fn pop_out(doc: &Document) -> Option<Document> {
    let mut any = false;
    doc.screens.iter().flat_map(|s| &s.layers).for_each(|l| l.visit(&mut |l| any |= l.part().is_some_and(|p| p.pop.contains(&true))));
    if !any {
        return None;
    }
    let mut doc = doc.clone();
    let mut next = Id::MAX - 16;
    doc.screens.iter_mut().for_each(|s| walk(&mut s.layers, &mut next));
    Some(doc)
}
