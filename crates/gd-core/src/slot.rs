//! 絵を入れる枠。形になる図形と、その形で切り抜いた絵をまとめた部品。

use kurbo::Point;

use crate::{BlendMode, Content, Corner, Document, Effects, Fill, Folder, Id, Layer, Part, Shape, Stroke, Xf};

impl Layer {
    /// 絵を入れる枠なら、その形。
    pub fn slot(&self) -> Option<(&Layer, &Shape)> {
        self.part().filter(|p| p.slot)?;
        self.children().iter().find_map(|l| if let Content::Shape(s) = &l.content { Some((l, s)) } else { None })
    }
    /// 枠に入れた絵。PSDのレイヤーを分けて、フォルダになっていることもある。
    pub fn slot_picture(&self) -> Option<&Layer> {
        let (shape, _) = self.slot()?;
        self.children().iter().skip_while(|l| l.id != shape.id).find(|l| l.clip && l.craft().is_none() && matches!(l.content, Content::Image { .. } | Content::Folder(_)))
    }
    /// 枠の形に重ねてある「枠の線」。
    fn slot_edge(&self) -> Option<&Layer> {
        let (shape, _) = self.slot()?;
        let line = |l: &&Layer| l.id != shape.id && !l.effects.strokes.is_empty() && matches!(&l.content, Content::Shape(s) if s.fill == Fill::None);
        let mut all = self.children().iter().filter(line).filter(|l| same_outline(shape, l, 1.0));
        // いくつも重ねてある時は、わざと分けているとみなす
        all.next().filter(|_| all.next().is_none())
    }
}

/// 形と場所が同じか。大きさは`slack`までの違いを許す。
fn same_outline(a: &Layer, b: &Layer, slack: f64) -> bool {
    let (Content::Shape(s), Content::Shape(t)) = (&a.content, &b.content) else { return false };
    let near = |a: f64, b: f64, by: f64| (a - b).abs() <= by.max(1e-6);
    let place = near(a.xf.x, b.xf.x, slack) && near(a.xf.y, b.xf.y, slack) && near(a.xf.sx, b.xf.sx, 0.0) && near(a.xf.sy, b.xf.sy, 0.0) && near(a.xf.rot, b.xf.rot, 0.0);
    let size = near(s.w, t.w, slack) && near(s.h, t.h, slack) && near(s.radius, t.radius, 0.0);
    place && size && s.kind == t.kind && s.closed == t.closed && s.nodes == t.nodes && s.more == t.more
}

impl Document {
    /// 図形を、絵を入れる枠にする。枠を選んでいれば、ただの部品に戻す。
    pub fn make_slot(&mut self, id: Id) -> Option<Id> {
        if self.layer(id)?.slot().is_some() {
            self.layer_mut(id)?.part_mut()?.slot = false;
            return Some(id);
        }
        if !matches!(self.layer(id)?.content, Content::Shape(_)) {
            return None;
        }
        // 既に図形だけの部品の中にあれば、それを使う
        let part = self.make_part(&[id])?;
        // 縁取りや影は、枠の外側に付ける。形に付けたままだと、入れた絵がその上にはみ出す
        let shape = self.layer_mut(id)?;
        let Effects { strokes, shadow, glow, inner, bevel, rim, inline, .. } = &mut shape.effects;
        let (strokes, shadow, glow, inner, bevel, rim, inline) = (std::mem::take(strokes), shadow.take(), glow.take(), inner.take(), bevel.take(), rim.take(), inline.take());
        let sharp = strokes.iter().any(|s| s.corner == Corner::Sharp).then(|| self.sharp_edge(id, strokes.clone())).flatten();
        let l = self.layer_mut(part)?;
        l.effects = Effects { shadow, glow, inner, bevel, rim, inline, ..std::mem::take(&mut l.effects) };
        match (sharp, &mut l.content) {
            (Some(s), Content::Folder(f)) => f.children.push(s),
            _ => l.effects.strokes = strokes,
        }
        l.part_mut()?.slot = true;
        Some(part)
    }

    /// 図形`id`と同じ形の、線だけの図形。部品の縁取りは角が丸くなるので、とがらせたい時に、絵の上へ重ねる。
    pub fn sharp_edge(&mut self, id: Id, strokes: Vec<Stroke>) -> Option<Layer> {
        let l = self.layer(id)?;
        let Content::Shape(s) = &l.content else { return None };
        let (xf, s) = (l.xf, Shape { fill: Fill::None, ..s.clone() });
        let mut new = Layer { xf, name: "枠の線".into(), ..Layer::new(self.new_id(), Content::Shape(s)) };
        new.effects.strokes = strokes;
        Some(new)
    }

    /// 枠の形と、同じ形で重ねた「枠の線」の、片方だけを変えた時に、もう片方も合わせる。
    pub fn follow_edges(&mut self, before: &Document) {
        let mut todo = vec![];
        for s in &self.screens {
            s.layers.iter().for_each(|l| {
                l.visit(&mut |l| {
                    let Some(old) = l.slot().and_then(|_| before.layer(l.id)).filter(|old| *old != l) else { return };
                    let Some((id, edge)) = old.slot().and_then(|(s, _)| Some((s.id, old.slot_edge()?.id))) else { return };
                    let find = |l: &Layer, id: Id| l.children().iter().find(|c| c.id == id).cloned();
                    let (Some(s0), Some(e0), Some(s1), Some(e1)) = (find(old, id), find(old, edge), find(l, id), find(l, edge)) else { return };
                    match (same_outline(&s0, &s1, 0.0), same_outline(&e0, &e1, 0.0)) {
                        (false, true) => todo.push((edge, s1)),
                        (true, false) => todo.push((id, e1)),
                        _ => {}
                    }
                })
            });
        }
        for (id, from) in todo {
            let (Some(to), Content::Shape(s)) = (self.layer_mut(id), from.content) else { continue };
            to.xf = from.xf;
            if let Content::Shape(t) = &mut to.content {
                *t = Shape { fill: std::mem::replace(&mut t.fill, Fill::None), line: t.line, ..s };
            }
        }
    }

    /// 枠に絵を入れる。もう入っていれば、入れ替える。
    pub fn fill_slot(&mut self, slot: Id, asset: Id) -> Option<Id> {
        let old = self.layer(slot)?.slot_picture().map(|l| l.id);
        let id = match old {
            Some(id) => {
                let l = self.layer_mut(id)?;
                // 前の絵を消した跡や隠した印は、新しい絵には合わない
                (l.content, l.name, l.mask, l.visible) = (Content::Image { asset, nine: None }, String::new(), None, true);
                if l.blend == BlendMode::PassThrough {
                    l.blend = BlendMode::Normal;
                }
                id
            }
            None => {
                let id = self.new_id();
                let shape = self.layer(slot)?.slot()?.0.id;
                let Content::Folder(f) = &mut self.layer_mut(slot)?.content else { return None };
                let mut at = f.children.iter().position(|l| l.id == shape)? + 1;
                // 枠の中に敷いた飾りより、手前に入れる
                at += f.children[at..].iter().take_while(|l| l.clip && l.craft().is_some()).count();
                f.children.insert(at, Layer { clip: true, ..Layer::new(id, Content::Image { asset, nine: None }) });
                id
            }
        };
        self.fit_slot(slot, true);
        Some(id)
    }

    /// 枠の中の絵の大きさを、枠に合わせる。`cover`なら、すき間ができないように広げる。
    pub fn fit_slot(&mut self, slot: Id, cover: bool) -> bool {
        let Some(l) = self.layer(slot) else { return false };
        let (Some((shape, s)), Some(p)) = (l.slot(), l.slot_picture()) else { return false };
        let Some(a) = p.asset().and_then(|a| self.assets.get(&a)).filter(|a| a.width > 0 && a.height > 0) else { return false };
        let (w, h) = (a.width as f64, a.height as f64);
        let mut k = if cover { (s.w / w).max(s.h / h) } else { (s.w / w).min(s.h / h) };
        if cover && k != 1.0 {
            // 大きさを変えた絵の縁は、1画素分ほど薄くなる。枠の縁に下の色がにじまないよう、少しだけはみ出させる
            let past = |len: f64, n: f64| (len + 1.0) / (n - 1.0).max(1.0);
            k = past(s.w, w).max(past(s.h, h)).min(k * 2.0);
        }
        let o = a.origin.map(f64::from);
        let at = shape.xf.affine() * Point::new((s.w - w * k) / 2.0 - o[0] * k, (s.h - h * k) / 2.0 - o[1] * k);
        let xf = Xf { x: at.x, y: at.y, sx: shape.xf.sx * k, sy: shape.xf.sy * k, ..shape.xf };
        let id = p.id;
        self.layer_mut(id).into_iter().for_each(|l| l.xf = xf);
        true
    }

    pub fn has_slots(&self) -> bool {
        self.screens.iter().any(|s| !self.slots(s.id).is_empty())
    }
    /// 画面にある、絵を入れる枠。上から見て手前の物から順に並べる。
    pub fn slots(&self, screen: Id) -> Vec<Id> {
        let mut out = vec![];
        if let Some(s) = self.screen(screen) {
            s.layers.iter().for_each(|l| l.visit(&mut |l| out.extend(l.slot().map(|_| l.id))));
        }
        out.reverse();
        out
    }

    /// 枠を新しく作る。
    pub fn new_slot(&mut self, shape: Shape, xf: Xf) -> Layer {
        let inner = Layer { xf, name: "枠の形".into(), ..Layer::new(self.new_id(), Content::Shape(shape)) };
        let part = Part { slot: true, ..Default::default() };
        let mut l = Layer::new(self.new_id(), Content::Folder(Folder { part: Some(part), open: false, ..Folder::new(vec![inner]) }));
        l.blend = crate::BlendMode::Normal;
        l.name = "絵の枠".into();
        l
    }
}
