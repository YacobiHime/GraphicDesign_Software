//! 差分。フォルダの中身を1つだけ見せて、表情や衣装を切り替える。

use std::collections::HashSet;

use crate::{Content, Document, Folder, Id, Layer};

/// 切り替える物のまとまり。
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub folder: Id,
    pub name: String,
    /// 切り替える物の番号と名前。一覧と同じ、上から下の順
    pub options: Vec<(Id, String)>,
    /// 今見えている物
    pub now: Option<Id>,
    /// ほかの差分の中にある時、それが見えている時だけ使われる
    pub within: Option<Id>,
}

/// 差分ごとに見せる物。`None`は、何も見せない。
pub type Pick = Vec<(Id, Option<Id>)>;

/// まとめて書き出す組み合わせの選び方。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mix {
    /// 使わない物。1つも残らない差分は、今の見え方のままにする
    pub off: HashSet<Id>,
    /// 「なし」も使う差分
    pub none: HashSet<Id>,
}

impl Layer {
    /// 中身を1つだけ見せるフォルダか。
    pub fn is_variant(&self) -> bool {
        matches!(&self.content, Content::Folder(f) if f.one)
    }
    /// 差分のフォルダの中で、切り替える物か。
    pub fn is_option(&self) -> bool {
        !self.keep && !self.clip
    }
    /// 差分のフォルダなら、切り替える物。
    pub fn options(&self) -> impl DoubleEndedIterator<Item = &Layer> {
        let on = self.is_variant();
        self.children().iter().filter(move |l| on && l.is_option())
    }
    /// 差分にできるフォルダか。
    pub fn can_vary(&self) -> bool {
        let Content::Folder(f) = &self.content else { return false };
        f.one || f.part.is_none() && f.children.iter().filter(|l| l.is_option() && l.finish().is_none()).count() > 1
    }
}

/// 名前の頭に付いた、PSDToolの記号を除く。
pub fn plain_name(s: &str) -> &str {
    let t = s.trim_start_matches(['*', '!']).trim();
    if t.is_empty() { s } else { t }
}

fn cross(a: Vec<Pick>, b: &[Pick], cap: usize) -> Vec<Pick> {
    if let [one] = b
        && one.is_empty()
    {
        return a;
    }
    a.into_iter().flat_map(|a| b.iter().map(move |b| [&a[..], &b[..]].concat())).take(cap).collect()
}

impl Mix {
    fn list<'a>(&self, l: impl Iterator<Item = &'a Layer>, cap: usize) -> Vec<Pick> {
        l.fold(vec![vec![]], |out, l| cross(out, &self.layer(l, cap), cap))
    }
    fn layer(&self, l: &Layer, cap: usize) -> Vec<Pick> {
        if !l.is_variant() {
            return self.list(l.children().iter().filter(|c| c.visible), cap);
        }
        let rest = self.list(l.children().iter().filter(|c| c.visible && !c.is_option()), cap);
        let used: Vec<&Layer> = l.options().rev().filter(|o| !self.off.contains(&o.id)).collect();
        if used.is_empty() && !self.none.contains(&l.id) {
            return cross(self.list(l.options().filter(|o| o.visible), cap), &rest, cap);
        }
        let mut v: Vec<Pick> = vec![];
        for o in used {
            v.extend(self.layer(o, cap).into_iter().map(|p| [&[(l.id, Some(o.id))][..], &p[..]].concat()));
            v.truncate(cap);
        }
        if self.none.contains(&l.id) {
            v.push(vec![(l.id, None)]);
        }
        cross(v, &rest, cap)
    }
    /// 組み合わせの数。
    fn count(&self, l: &Layer) -> usize {
        let all = |l: &mut dyn Iterator<Item = &Layer>| l.fold(1usize, |n, l| n.saturating_mul(self.count(l)));
        if !l.is_variant() {
            return all(&mut l.children().iter().filter(|c| c.visible));
        }
        let rest = all(&mut l.children().iter().filter(|c| c.visible && !c.is_option()));
        let used: Vec<&Layer> = l.options().filter(|o| !self.off.contains(&o.id)).collect();
        let none = self.none.contains(&l.id);
        let n = if used.is_empty() && !none { all(&mut l.options().filter(|o| o.visible)) } else { used.iter().fold(none as usize, |n, o| n.saturating_add(self.count(o))) };
        n.saturating_mul(rest)
    }
}

impl Document {
    pub fn has_variants(&self) -> bool {
        let mut any = false;
        self.screens.iter().for_each(|s| s.layers.iter().for_each(|l| l.visit(&mut |l| any |= l.is_variant())));
        any
    }

    /// 画面にある差分を、一覧と同じ上から下の順に並べる。隠してあるフォルダの物は除く。
    pub fn variants(&self, screen: Id) -> Vec<Variant> {
        fn go(d: &Document, l: &Layer, within: Option<Id>, out: &mut Vec<Variant>) {
            if l.is_variant() {
                let options: Vec<(Id, String)> = l.options().rev().map(|o| (o.id, plain_name(&d.layer_name(o)).to_owned())).collect();
                let now = l.options().rev().find(|o| o.visible).map(|o| o.id);
                out.push(Variant { folder: l.id, name: plain_name(&d.layer_name(l)).to_owned(), options, now, within });
            }
            for c in l.children().iter().rev() {
                let option = l.is_variant() && c.is_option();
                if option || c.visible {
                    go(d, c, if option { Some(c.id) } else { within }, out);
                }
            }
        }
        let mut out = vec![];
        if let Some(s) = self.screen(screen) {
            s.layers.iter().rev().filter(|l| l.visible).for_each(|l| go(self, l, None, &mut out));
        }
        out
    }

    /// 差分`folder`で、`option`だけを見せる。
    pub fn show_option(&mut self, folder: Id, option: Option<Id>) {
        if let Some(c) = self.layer_mut(folder).filter(|l| l.is_variant()).and_then(Layer::children_mut) {
            c.iter_mut().filter(|l| l.is_option()).for_each(|l| l.visible = Some(l.id) == option);
        }
    }
    pub fn show_pick(&mut self, pick: &Pick) {
        pick.iter().for_each(|&(f, o)| self.show_option(f, o));
    }

    /// 差分の中身が2つ以上見えていたら、1つにする。`before`から新しく見えるようになった物を残す。
    pub fn settle_variants(&mut self, before: &Document) {
        fn go(l: &mut Layer, before: &Document) {
            let seen: Vec<Id> = l.options().filter(|o| o.visible).map(|o| o.id).collect();
            if seen.len() > 1 {
                let old = |i: Id| before.layer(l.id).is_some_and(|f| f.is_variant() && f.options().any(|o| o.id == i && o.visible));
                let stay = seen.iter().rev().find(|&&i| !old(i)).or(seen.last()).copied();
                if let Some(c) = l.children_mut() {
                    c.iter_mut().filter(|c| c.is_option()).for_each(|c| c.visible = Some(c.id) == stay);
                }
            }
            l.children_mut().into_iter().flatten().for_each(|c| go(c, before));
        }
        for s in &mut self.screens {
            s.layers.iter_mut().for_each(|l| go(l, before));
        }
    }

    /// 組み合わせの数。
    pub fn count_mix(&self, screen: Id, m: &Mix) -> usize {
        self.screen(screen).map_or(0, |s| s.layers.iter().filter(|l| l.visible).fold(1usize, |n, l| n.saturating_mul(m.count(l))))
    }
    /// 全部の組み合わせ。多すぎる時は、`cap`個で止める。
    pub fn mixes(&self, screen: Id, m: &Mix, cap: usize) -> Vec<Pick> {
        self.screen(screen).map_or(vec![], |s| m.list(s.layers.iter().filter(|l| l.visible), cap))
    }
    /// 組み合わせの名前。下にある差分から順に並べる。
    pub fn pick_names(&self, p: &Pick) -> Vec<(String, String)> {
        let name = |i: Id| self.layer(i).map(|l| plain_name(&self.layer_name(l)).to_owned()).unwrap_or_default();
        p.iter().map(|&(f, o)| (name(f), o.map_or("なし".into(), name))).collect()
    }
}

impl Folder {
    /// PSDToolの書き方（切り替える物の名前の頭に「*」）なら、差分にする。
    pub fn read_marks(&mut self) {
        if !self.children.iter().any(|l| l.name.starts_with('*') && !l.clip) {
            return;
        }
        self.one = true;
        self.children.iter_mut().for_each(|l| l.keep = !l.name.starts_with('*'));
        // 2つ以上見えたまま保存してあったら、一番上の物を見せる
        let top = self.children.iter().rev().find(|l| l.is_option() && l.visible).map(|l| l.id);
        self.children.iter_mut().filter(|l| l.is_option()).for_each(|l| l.visible = Some(l.id) == top);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Shape, Xf};

    fn leaf(id: Id, name: &str, visible: bool) -> Layer {
        Layer { name: name.into(), visible, xf: Xf::default(), ..Layer::new(id, Content::Shape(Shape::default())) }
    }
    fn folder(id: Id, name: &str, one: bool, list: Vec<Layer>) -> Layer {
        Layer { name: name.into(), ..Layer::new(id, Content::Folder(Folder { one, ..Folder::new(list) })) }
    }
    /// 服（制服・私服〔私服の中に帽子の差分〕）と、顔（笑顔・泣き・いつも見せる鼻）
    fn girl() -> Document {
        let mut d = Document::new("立ち絵", 100, 100, None);
        let hat = folder(13, "帽子", true, vec![leaf(14, "赤", true), leaf(15, "青", false)]);
        let casual = Layer { visible: false, ..folder(12, "*私服", false, vec![leaf(16, "服", true), hat]) };
        let wear = folder(10, "服", true, vec![leaf(11, "*制服", true), casual]);
        let nose = Layer { keep: true, ..leaf(23, "鼻", true) };
        let face = folder(20, "顔", true, vec![nose, leaf(21, "笑顔", true), leaf(22, "泣き", false)]);
        (d.next_id, d.screens[0].layers) = (100, vec![leaf(5, "体", true), wear, face]);
        d
    }

    #[test]
    fn combinations_follow_the_nesting() {
        let d = girl();
        let s = d.screens[0].id;
        let v = d.variants(s);
        assert_eq!(v.iter().map(|v| (v.folder, v.now, v.within)).collect::<Vec<_>>(), [(20, Some(21), None), (10, Some(11), None), (13, Some(14), Some(12))]);
        assert_eq!(v[1].options, [(12, "私服".to_owned()), (11, "制服".to_owned())]);
        let mut m = Mix::default();
        // 私服（赤・青）と制服の3通りに、顔が2通り
        assert_eq!(d.count_mix(s, &m), 6);
        let all = d.mixes(s, &m, 1000);
        assert_eq!(all.len(), 6);
        let names: Vec<String> = all.iter().map(|p| d.pick_names(p).into_iter().map(|n| n.1).collect::<Vec<_>>().join("_")).collect();
        assert_eq!(names[0], "私服_青_泣き");
        assert_eq!(names[5], "制服_笑顔");
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), 6);
        // 「なし」を足す。使わない物を除く
        m.none.insert(20);
        assert_eq!((d.count_mix(s, &m), d.mixes(s, &m, 1000).len()), (9, 9));
        m.off.extend([11, 12]);
        assert_eq!((d.count_mix(s, &m), d.mixes(s, &m, 1000).len()), (3, 3), "服は今のまま");
        assert_eq!(d.mixes(s, &Mix::default(), 4).len(), 4);
    }

    #[test]
    fn only_one_stays_visible() {
        let before = girl();
        let mut d = before.clone();
        d.layer_mut(22).unwrap().visible = true;
        d.settle_variants(&before);
        assert_eq!([21, 22, 23].map(|i| d.layer(i).unwrap().visible), [false, true, true]);
        d.show_pick(&vec![(10, Some(12)), (20, None)]);
        assert_eq!([11, 12, 21, 22, 23].map(|i| d.layer(i).unwrap().visible), [false, true, false, false, true]);
        // 全部隠すこともできる
        let b = d.clone();
        d.settle_variants(&b);
        assert_eq!(d, b);
    }

    #[test]
    fn marks_of_psdtool_are_read() {
        let mut f = Folder::new(vec![leaf(1, "!体", true), leaf(2, "*笑顔", true), leaf(3, "*泣き", true), leaf(4, "*怒り", false)]);
        f.read_marks();
        assert!(f.one);
        assert_eq!(f.children.iter().map(|l| (l.keep, l.visible)).collect::<Vec<_>>(), [(true, true), (false, false), (false, true), (false, false)]);
        let mut g = Folder::new(vec![leaf(1, "a", true), leaf(2, "b", true)]);
        g.read_marks();
        assert!(!g.one && g.children.iter().all(|l| l.visible && !l.keep));
    }
}
