//! 連動する部品。同じ部品の写しをいくつも置き、どれか1つの中を直すと、ほかも同じように変わる。
//!
//! 写しはどれも中身を丸ごと持つので、描画や書き出しは、ふつうの部品と同じに扱える。
//! 直した後に`sync`が、直す前との違いだけをほかの写しへ移す。
//! 場所・大きさ・向き・文字の内容は、それぞれの写しが自分で持つ。

use std::collections::{HashMap, HashSet};

use kurbo::{Affine, Point, Vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Content, Document, Id, Layer};

/// 連動の印。`key`が同じ部品どうしが連動する。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub key: Id,
    /// 印を付けた時からの倍率。写しごとに大きさが違っても、縁の太さなどを合わせられる
    #[serde(default = "one")]
    pub scale: f64,
    /// 文字の内容も同じにする
    #[serde(default)]
    pub words: bool,
}
fn one() -> f64 {
    1.0
}

impl Layer {
    pub fn link(&self) -> Option<&Link> {
        self.part()?.link.as_ref()
    }
    fn link_mut(&mut self) -> Option<&mut Link> {
        self.part_mut()?.link.as_mut()
    }

    /// この部品の中身を順に訪ねる。中にある別の連動する部品は1つと数え、その中へは入らない。
    fn scope<'a>(&'a self, f: &mut dyn FnMut(&'a Layer)) {
        for c in self.children() {
            f(c);
            if c.link().is_none() {
                c.scope(f);
            }
        }
    }
    fn scope_mut(&mut self, f: &mut dyn FnMut(&mut Layer)) {
        for c in self.children_mut().into_iter().flatten() {
            f(c);
            if c.link().is_none() {
                c.scope_mut(f);
            }
        }
    }
    fn twin_in(&self, twin: Id) -> Option<&Layer> {
        let mut out = None;
        self.scope(&mut |l| {
            if l.twin == Some(twin) {
                out = Some(l);
            }
        });
        out
    }

    /// 拡大・回転・裏返し・移動を合わせた`m`で、中身ごと置き直す。
    fn put(&mut self, m: Affine) {
        let [a, b, ..] = m.as_coeffs();
        let flip = m.determinant() < 0.0;
        if flip {
            let mirror = Affine::scale_non_uniform(-1.0, 1.0);
            self.visit_mut(&mut |l| {
                l.move_mask(mirror);
                if !l.is_folder() {
                    (l.xf.x, l.xf.rot, l.xf.sx) = (-l.xf.x, -l.xf.rot, -l.xf.sx);
                }
            });
        }
        let turn = if flip { (-b).atan2(-a) } else { b.atan2(a) };
        self.transform(Point::ZERO, m.determinant().abs().sqrt(), turn.to_degrees());
        self.translate(m.translation());
    }
    fn pos(&self) -> Vec2 {
        Vec2::new(self.xf.x, self.xf.y)
    }
    fn first_leaf(&self) -> Option<&Layer> {
        if self.is_folder() { self.children().iter().find_map(Layer::first_leaf) } else { Some(self) }
    }
}

/// 直した写しの1点の近くが、相手の写しのどこにあたるか。
struct Near(Vec<(Vec2, Affine)>);

impl Near {
    fn new(a: &Layer, b: &Layer, k: f64) -> Self {
        fn walk(a: &Layer, b: &Layer, k: f64, out: &mut Vec<(Vec2, Affine)>) {
            a.scope(&mut |x| {
                let Some(y) = x.twin.and_then(|t| b.twin_in(t)) else { return };
                if x.is_folder() {
                    if x.link().is_some() {
                        walk(x, y, k, out);
                    }
                } else {
                    out.push((x.pos(), between(x, y, k)));
                }
            });
        }
        let mut out = vec![];
        walk(a, b, k, &mut out);
        out.retain(|(_, m)| m.is_finite());
        if out.is_empty() {
            out.push((Vec2::ZERO, Affine::scale(k)));
        }
        Near(out)
    }
    fn at(&self, p: Vec2) -> Affine {
        self.0.iter().min_by(|x, y| (x.0 - p).hypot2().total_cmp(&(y.0 - p).hypot2())).map_or(Affine::IDENTITY, |x| x.1)
    }
}
/// `a`のある所を、対になる`b`のある所へ移す変形。縦横の比は変えない。
fn between(a: &Layer, b: &Layer, k: f64) -> Affine {
    let lin = |l: &Layer| l.xf.affine().with_translation(Vec2::ZERO);
    let m = if a.xf.sx * a.xf.sy == 0.0 { Affine::IDENTITY } else { lin(b) * lin(a).inverse() };
    let size = m.determinant().abs().sqrt();
    let m = if size > 0.0 { m * Affine::scale(k / size) } else { Affine::scale(k) };
    Affine::translate(b.pos()) * m * Affine::translate(-a.pos())
}

/// 1つの写し`a`の変更を、もう1つの写し`b`へ移す仕事。
struct Copying<'a> {
    next: &'a mut Id,
    /// 中を編集している部品と、その外側
    inside: &'a [Id],
    /// 直す前と後の`a`から見た、`b`の倍率
    before: f64,
    after: f64,
    words: bool,
}

/// 相手の写しから外した中身と、元の場所。
struct Slot {
    layer: Layer,
    parent: Option<Id>,
    index: usize,
}

impl Copying<'_> {
    fn part(&mut self, a0: &Layer, a1: &Layer, b: &mut Layer, geo: bool, top: bool) {
        let near = Near::new(a0, b, self.before);
        self.fields(a0, a1, b, &near, geo, top);
        let mut old = HashMap::new();
        a0.scope(&mut |l| old.extend(l.twin.map(|t| (t, l))));
        let mut pool = vec![];
        fn take(list: Vec<Layer>, parent: Option<Id>, pool: &mut Vec<Slot>) {
            for (index, mut layer) in list.into_iter().enumerate() {
                let kids = if layer.link().is_none() { layer.children_mut().map(std::mem::take) } else { None };
                let twin = layer.twin;
                pool.push(Slot { layer, parent, index });
                take(kids.unwrap_or_default(), twin, pool);
            }
        }
        take(b.children_mut().map(std::mem::take).unwrap_or_default(), None, &mut pool);
        let list = self.list(a1.children(), &old, &mut pool, &near, geo);
        b.children_mut().into_iter().for_each(|c| *c = list.clone());
        // 残ったのは、`a`で消した物か、`b`の方で同時に増やした物
        for s in pool {
            if s.layer.twin.is_some_and(|t| old.contains_key(&t)) {
                continue;
            }
            let mut one = Some(s.layer);
            b.scope_mut(&mut |l| {
                if l.twin.is_some()
                    && l.twin == s.parent
                    && let Some(c) = l.children_mut()
                    && let Some(one) = one.take()
                {
                    c.insert(s.index.min(c.len()), one);
                }
            });
            if let (Some(one), Some(c)) = (one, b.children_mut()) {
                c.insert(s.index.min(c.len()), one);
            }
        }
    }

    /// `a`と同じ並びの中身を作る。
    fn list(&mut self, list: &[Layer], old: &HashMap<Id, &Layer>, pool: &mut Vec<Slot>, near: &Near, geo: bool) -> Vec<Layer> {
        let mut out = vec![];
        for a in list {
            let Some(at) = pool.iter().position(|s| s.layer.twin.is_some() && s.layer.twin == a.twin) else {
                // 前はどちらにもあった物なら、相手の方で同時に消している
                if !a.twin.is_some_and(|t| old.contains_key(&t)) {
                    out.push(self.copy(a, near));
                }
                continue;
            };
            let mut b = pool.remove(at).layer;
            let nested = b.link().is_some();
            if let Some(a0) = a.twin.and_then(|t| old.get(&t)) {
                if nested && !self.inside.contains(&a.id) {
                    self.part(a0, a, &mut b, geo, false);
                } else {
                    // 中の部品を編集している時、その中身は、その部品どうしの連動で変わる
                    self.fields(a0, a, &mut b, near, geo, false);
                }
            }
            if !nested && a.is_folder() {
                let kids = self.list(a.children(), old, pool, near, geo);
                b.children_mut().into_iter().for_each(|c| *c = kids.clone());
            }
            out.push(b);
        }
        out
    }

    /// 増えた物の写し。
    fn copy(&mut self, a: &Layer, near: &Near) -> Layer {
        let mut c = a.clone();
        c.put(near.at(a.first_leaf().map_or(Vec2::ZERO, Layer::pos)));
        c.visit_mut(&mut |l| {
            l.id = *self.next;
            *self.next += 1;
            // 素材の印と名前は、写しごとに付ける
            l.export = None;
        });
        c
    }

    /// `b`の倍率に直した、`a`の見た目。それぞれで持つ物は、`b`と同じにする。
    fn look(&self, a: &Layer, b: &Layer, k: f64, top: bool) -> Layer {
        let mut x = bare(a);
        x.transform(Point::ZERO, k, 0.0);
        (x.id, x.twin, x.xf) = (b.id, b.twin, b.xf);
        x.export.clone_from(&b.export);
        if top {
            (x.visible, x.locked, x.clip) = (b.visible, b.locked, b.clip);
            x.name.clone_from(&b.name);
        }
        match (&mut x.content, &b.content) {
            (Content::Shape(p), Content::Shape(q)) => (p.w, p.h) = (q.w, q.h),
            (Content::Text(p), Content::Text(q)) if !self.words => {
                p.text.clone_from(&q.text);
                p.ruby.clone_from(&q.ruby);
                p.marks.clone_from(&q.marks);
            }
            (Content::Image { nine: p, .. }, Content::Image { nine: q, .. }) => *p = *q,
            (Content::Folder(p), Content::Folder(q)) => {
                p.open = q.open;
                if let Some(p) = &mut p.part {
                    (p.state, p.link) = (q.part.as_ref().map(|q| q.state).unwrap_or_default(), None);
                }
            }
            _ => {}
        }
        x
    }

    /// 1つの物の、中身を除いた変更を移す。
    fn fields(&mut self, a0: &Layer, a1: &Layer, b: &mut Layer, near: &Near, geo: bool, top: bool) {
        let same_kind = |x: &Layer, y: &Layer| std::mem::discriminant(&x.content) == std::mem::discriminant(&y.content);
        if !same_kind(a1, b) {
            let (id, export) = (b.id, b.export.take());
            *b = self.copy(a1, near);
            (b.id, b.export) = (id, export);
            return;
        }
        let map = if a0.is_folder() { near.at(a0.first_leaf().map_or(Vec2::ZERO, Layer::pos)) } else { between(a0, b, self.before) };

        let (x0, x1) = (self.look(a0, b, self.before, top), self.look(a1, b, self.after, top));
        if x0 != x1 {
            let mut new = patched(b, &x0, &x1).filter(|n| same_kind(n, b)).unwrap_or(x1);
            new.mask = b.mask.take();
            match (&mut new.content, &mut b.content) {
                (Content::Paint { px }, Content::Paint { px: q }) => *px = q.clone(),
                (Content::Folder(n), Content::Folder(q)) => {
                    n.children = std::mem::take(&mut q.children);
                    if let (Some(n), Some(q)) = (&mut n.part, &q.part) {
                        n.link = q.link;
                    }
                }
                _ => {}
            }
            *b = new;
        }

        if let (Content::Paint { px: p }, Content::Paint { px: q }, Content::Paint { px }) = (&a0.content, &a1.content, &mut b.content)
            && p != q
        {
            *px = q.clone();
        }
        let drawn = match (&a0.mask, &a1.mask) {
            (Some(p), Some(q)) => p.hide != q.hide,
            (p, q) => p.is_some() != q.is_some(),
        };
        if drawn || (geo && a0.mask != a1.mask) {
            b.mask.clone_from(&a1.mask);
            // フォルダと仕上げのマスクは、画面の座標で持つ。ほかは、自分の形に対する場所で持つ
            if let Some(m) = b.mask.as_mut().filter(|_| a1.floats()) {
                m.at = map * m.at;
            }
        }

        // 連動の印
        let (l0, l1) = (a0.link().copied(), a1.link().copied());
        if let Some(p) = b.part_mut() {
            match (l0, l1, &mut p.link) {
                (_, Some(q), Some(l)) if top => l.words = q.words,
                _ if top => {}
                (Some(o), Some(q), Some(l)) if o.key == q.key => {
                    l.scale *= q.scale / o.scale * self.after / self.before;
                    l.words = q.words;
                }
                (_, Some(q), l) => *l = Some(Link { scale: q.scale * self.after, ..q }),
                (_, None, l) => *l = None,
            }
        }

        if self.words
            && let (Content::Text(p), Content::Text(q)) = (&a1.content, &mut b.content)
        {
            q.text.clone_from(&p.text);
            q.ruby.clone_from(&p.ruby);
            q.marks.clone_from(&p.marks);
        }

        if !geo || a1.is_folder() {
            return;
        }
        let d = map.with_translation(Vec2::ZERO) * (a1.pos() - a0.pos()).to_point();
        (b.xf.x, b.xf.y) = (b.xf.x + d.x, b.xf.y + d.y);
        if a0.xf.rot != a1.xf.rot {
            let turn = (a1.xf.rot - a0.xf.rot) * map.determinant().signum();
            b.xf.rot = (b.xf.rot + turn + 540.0).rem_euclid(360.0) - 180.0;
        }
        let times = |b: &mut f64, x: f64, y: f64| {
            if x != y && x != 0.0 {
                *b *= y / x;
            }
        };
        times(&mut b.xf.sx, a0.xf.sx, a1.xf.sx);
        times(&mut b.xf.sy, a0.xf.sy, a1.xf.sy);
        match (&a0.content, &a1.content, &mut b.content) {
            // 伸ばした写しもあるので、同じ長さだけ増やす
            (Content::Shape(p), Content::Shape(q), Content::Shape(s)) => {
                (s.w, s.h) = ((s.w + (q.w - p.w) * self.before).max(1.0), (s.h + (q.h - p.h) * self.before).max(1.0));
            }
            (Content::Image { nine: p, .. }, Content::Image { nine: q, .. }, Content::Image { nine, .. }) if p != q => {
                let mut n = *q;
                if let (Some(p), Some(q), Some(b), Some(n)) = (p, q, *nine, &mut n) {
                    let add = |b: u32, p: u32, q: u32| (b as i64 + q as i64 - p as i64).clamp(1, 16384) as u32;
                    (n.width, n.height) = (add(b.width, p.width, q.width), add(b.height, p.height, q.height));
                }
                *nine = n;
            }
            _ => {}
        }
    }
}

/// 中身・画素・マスクを除いた写し。
fn bare(l: &Layer) -> Layer {
    let content = match &l.content {
        Content::Folder(f) => Content::Folder(crate::Folder {
            children: vec![],
            open: f.open,
            psd: f.psd.clone(),
            psd_key: f.psd_key.clone(),
            part: f.part.clone(),
            one: f.one,
            craft: f.craft.clone(),
        }),
        Content::Paint { .. } => Content::Paint { px: Default::default() },
        c => c.clone(),
    };
    Layer {
        name: l.name.clone(),
        visible: l.visible,
        locked: l.locked,
        opacity: l.opacity,
        blend: l.blend,
        fill: l.fill,
        ps_alpha: l.ps_alpha,
        clip: l.clip,
        xf: l.xf,
        effects: l.effects.clone(),
        export: l.export.clone(),
        twin: l.twin,
        keep: l.keep,
        role: l.role,
        crisp: l.crisp,
        ..Layer::new(l.id, content)
    }
}

/// `x0`から`x1`で変わった所だけを、`b`に当てはめる。
fn patched(b: &Layer, x0: &Layer, x1: &Layer) -> Option<Layer> {
    let json = |l: &Layer| serde_json::to_value(l).ok();
    let mut v = json(&bare(b))?;
    patch(&mut v, &json(x0)?, &json(x1)?);
    serde_json::from_value(v).ok()
}
fn patch(b: &mut Value, x0: &Value, x1: &Value) {
    if same(x0, x1) {
        return;
    }
    match (b, x0, x1) {
        (Value::Object(b), Value::Object(p), Value::Object(q)) => {
            p.keys().filter(|k| !q.contains_key(*k)).for_each(|k| drop(b.remove(k)));
            for (k, q) in q {
                match (b.get_mut(k), p.get(k)) {
                    (Some(b), Some(p)) => patch(b, p, q),
                    (None, Some(p)) if same(p, q) => {}
                    _ => drop(b.insert(k.clone(), q.clone())),
                }
            }
        }
        (Value::Array(b), Value::Array(p), Value::Array(q)) if b.len() == q.len() && p.len() == q.len() => {
            b.iter_mut().zip(p.iter().zip(q)).for_each(|(b, (p, q))| patch(b, p, q));
        }
        (b, _, q) => *b = q.clone(),
    }
}
/// 倍率を掛けた時の、計算の端数は無視する。
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (Some(p), Some(q)) = (x.as_f64(), y.as_f64()) else { return x == y };
            (p - q).abs() <= 1e-7 * p.abs().max(1.0)
        }
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w)),
        _ => a == b,
    }
}

impl Document {
    fn linked(&self) -> Vec<&Layer> {
        fn walk<'a>(list: &'a [Layer], out: &mut Vec<&'a Layer>) {
            for l in list {
                if l.link().is_some() {
                    out.push(l);
                }
                walk(l.children(), out);
            }
        }
        let mut out = vec![];
        self.screens.iter().for_each(|s| walk(&s.layers, &mut out));
        out
    }
    pub fn has_links(&self) -> bool {
        !self.linked().is_empty()
    }
    /// `id`と連動している部品。自分も含み、画面の順に並ぶ。連動していなければ空。
    pub fn linked_with(&self, id: Id) -> Vec<Id> {
        let Some(key) = self.layer(id).and_then(Layer::link).map(|l| l.key) else { return vec![] };
        self.linked().into_iter().filter(|l| l.link().is_some_and(|l| l.key == key)).map(|l| l.id).collect()
    }

    /// 部品に連動の印を付ける。もう付いていれば何もしない。
    pub fn share(&mut self, id: Id) -> bool {
        let mut next = self.next_id;
        let Some(l) = self.layer_mut(id) else { return false };
        let Some(p) = l.part_mut() else { return false };
        if p.link.is_none() {
            // ボタンの文字は1つずつ違うことが多く、メニューや枠の文字は同じことが多い
            p.link = Some(Link { key: next, scale: 1.0, words: p.states.is_none() });
            next += 1;
            l.scope_mut(&mut |l| {
                l.twin = Some(next);
                next += 1;
            });
        }
        self.next_id = next;
        true
    }
    pub fn unshare(&mut self, id: Id) {
        self.layer_mut(id).and_then(Layer::part_mut).into_iter().for_each(|p| p.link = None);
    }

    /// 部品`id`を`model`と同じ見た目にして連動させる。`d`は`model`の中身を置く所までの移動。
    /// 文字の内容は、並び順で対応する物を引き継ぐ。
    pub fn link_to(&mut self, id: Id, model: Id, d: Vec2) -> bool {
        if id == model || !self.is_part(id) || self.ancestors(id).contains(&model) || self.ancestors(model).contains(&id) || !self.share(model) {
            return false;
        }
        let Some(m) = self.layer(model).cloned() else { return false };
        let mut new = self.duplicate(&m);
        new.visit_mut(&mut |l| l.export = None);
        new.translate(d);
        let Some(old) = self.layer_mut(id) else { return false };
        let mut words = vec![];
        old.visit(&mut |l| {
            if let Content::Text(t) = &l.content {
                words.push((t.text.clone(), t.ruby.clone()));
            }
        });
        if !new.link().is_some_and(|l| l.words) {
            let mut words = words.into_iter();
            new.visit_mut(&mut |l| {
                if let Content::Text(t) = &mut l.content
                    && let Some((text, ruby)) = words.next()
                {
                    (t.text, t.ruby) = (text, ruby);
                }
            });
        }
        (new.id, new.visible, new.locked, new.clip, new.twin) = (old.id, old.visible, old.locked, old.clip, old.twin);
        new.name.clone_from(&old.name);
        new.export.clone_from(&old.export);
        *old = new;
        true
    }

    /// 別の作品から持ってきた中身の、連動の印を付け替える。持ってきた物どうしの連動は残る。
    pub fn adopt_links(&mut self, layers: &mut [Layer]) {
        let mut keys = HashMap::new();
        for l in layers {
            l.visit_mut(&mut |l| {
                if let Some(k) = l.link_mut() {
                    k.key = *keys.entry(k.key).or_insert_with(|| self.new_id());
                }
            });
        }
    }

    /// `before`からの変更を、連動する写しへ移す。変えた写しの数を返す。
    /// `inside`は、中を編集している部品とその外側。中を編集していない部品は、動かしても伸ばしても、ほかの写しは変わらない。
    pub fn sync(&mut self, before: &Document, inside: &[Id]) -> usize {
        if !self.has_links() {
            return 0;
        }
        self.tidy_links(before);
        let changed: Vec<(Layer, Layer)> = self
            .linked()
            .into_iter()
            .filter_map(|l| {
                let old = before.layer(l.id)?;
                (old.link()?.key == l.link()?.key && old != l).then(|| (old.clone(), l.clone()))
            })
            .collect();
        let mut done = HashSet::new();
        for (a0, a1) in changed {
            let (Some(&l0), Some(&l1)) = (a0.link(), a1.link()) else { continue };
            for id in self.linked_with(a1.id) {
                let Some(old) = self.layer(id).filter(|_| id != a1.id) else { continue };
                let Some(scale) = old.link().map(|l| l.scale) else { continue };
                let mut b = old.clone();
                let mut next = self.next_id;
                Copying { next: &mut next, inside, before: scale / l0.scale, after: scale / l1.scale, words: l1.words }.part(&a0, &a1, &mut b, inside.contains(&a1.id), true);
                self.next_id = next;
                if let Some(old) = self.layer_mut(id)
                    && *old != b
                {
                    *old = b;
                    done.insert(id);
                }
            }
        }
        done.len()
    }

    /// 打ち終わった文字を、対になる文字へ移す。文字も同じにする設定か、新しく置いた文字の時だけ。
    pub fn sync_words(&mut self, id: Id, fresh: bool) {
        let Some(Content::Text(text)) = self.layer(id).map(|l| l.content.clone()) else { return };
        // 外側の連動する部品から順にたどれば、入れ子でも対になる文字が見つかる
        let mut up: Vec<Id> = self.ancestors(id).into_iter().filter(|&a| self.layer(a).is_some_and(|l| l.link().is_some())).collect();
        up.push(id);
        let twins: Vec<Option<Id>> = up.iter().map(|&i| self.layer(i).and_then(|l| l.twin)).collect();
        let mut to = vec![];
        for (n, &part) in up[..up.len() - 1].iter().enumerate() {
            if !(fresh || self.layer(part).and_then(Layer::link).is_some_and(|l| l.words)) {
                continue;
            }
            for other in self.linked_with(part) {
                let found = twins[n + 1..].iter().try_fold(self.layer(other), |at, t| Some(at.zip(*t).and_then(|(l, t)| l.twin_in(t)))).flatten();
                to.extend(found.map(|l| l.id));
            }
        }
        for i in to {
            if let Some(Content::Text(t)) = self.layer_mut(i).filter(|l| l.id != id).map(|l| &mut l.content) {
                t.text.clone_from(&text.text);
                t.ruby.clone_from(&text.ruby);
                t.marks.clone_from(&text.marks);
            }
        }
    }

    /// 元の絵の更新などで、どの写しにも同じように増えた物を、互いの対にする。
    pub fn match_twins(&mut self) {
        let mut models: HashMap<Id, Layer> = HashMap::new();
        fn walk(a: &[Layer], b: &mut [Layer]) {
            if a.len() != b.len() {
                return;
            }
            for (a, b) in a.iter().zip(b) {
                b.twin = a.twin;
                if let Some(c) = b.children_mut().filter(|_| a.link().is_none()) {
                    walk(a.children(), c);
                }
            }
        }
        self.tidy_links(&self.clone());
        for id in self.linked().iter().map(|l| l.id).collect::<Vec<_>>() {
            let Some(l) = self.layer_mut(id) else { continue };
            let Some(key) = l.link().map(|l| l.key) else { continue };
            match models.get(&key) {
                Some(m) => l.children_mut().into_iter().for_each(|c| walk(m.children(), c)),
                None => drop(models.insert(key, l.clone())),
            }
        }
    }

    /// 自分の中に自分が入るような連動を外し、増えた物に対の番号を付ける。
    fn tidy_links(&mut self, before: &Document) {
        // 取り消した後に貼り付けた物などの番号と、これから作る番号が重ならないようにする
        let mut top = 0;
        self.screens.iter().flat_map(|s| &s.layers).for_each(|l| l.visit(&mut |l| top = top.max(l.twin.unwrap_or(0)).max(l.link().map_or(0, |l| l.key))));
        self.next_id = self.next_id.max(top + 1);

        // どの連動する部品の中に、どの連動する部品があるか（外, 中, 中の番号）
        fn nests(d: &Document) -> Vec<(Id, Id, Id)> {
            fn walk(list: &[Layer], up: &mut Vec<Id>, out: &mut Vec<(Id, Id, Id)>) {
                for l in list {
                    let key = l.link().map(|l| l.key);
                    if let Some(k) = key {
                        out.extend(up.iter().map(|&u| (u, k, l.id)));
                        up.push(k);
                    }
                    walk(l.children(), up, out);
                    if key.is_some() {
                        up.pop();
                    }
                }
            }
            let mut out = vec![];
            d.screens.iter().for_each(|s| walk(&s.layers, &mut vec![], &mut out));
            out
        }
        let now = nests(self);
        let was: HashSet<(Id, Id)> = nests(before).into_iter().map(|(a, b, _)| (a, b)).collect();
        let mut known: HashSet<(Id, Id)> = now.iter().map(|&(a, b, _)| (a, b)).filter(|p| was.contains(p)).collect();
        let mut cut = HashSet::new();
        for (outer, inner, id) in now {
            if cut.contains(&id) || known.contains(&(outer, inner)) {
                continue;
            }
            let (mut seen, mut todo) = (HashSet::new(), vec![inner]);
            while let Some(k) = todo.pop() {
                if seen.insert(k) {
                    todo.extend(known.iter().filter(|(a, _)| *a == k).map(|(_, b)| *b));
                }
            }
            if seen.contains(&outer) {
                cut.insert(id);
            } else {
                known.insert((outer, inner));
            }
        }
        cut.into_iter().for_each(|id| self.unshare(id));

        for id in self.linked().iter().map(|l| l.id).collect::<Vec<_>>() {
            let mut old = HashSet::new();
            before.layer(id).into_iter().for_each(|l| l.scope(&mut |l| old.extend([l.id])));
            let mut next = self.next_id;
            let Some(part) = self.layer_mut(id) else { continue };
            let mut used = HashSet::new();
            // 前からあった物の番号を優先し、複製した物や外から入れた物には、新しい番号を付ける
            part.scope(&mut |l| {
                if old.contains(&l.id) {
                    used.extend(l.twin);
                }
            });
            let mut taken = HashSet::new();
            part.scope_mut(&mut |l| {
                let keep = l.twin.is_some_and(|t| (old.contains(&l.id) || !used.contains(&t)) && taken.insert(t));
                if !keep {
                    l.twin = Some(next);
                    taken.insert(next);
                    next += 1;
                }
            });
            self.next_id = next;
        }
    }
}
