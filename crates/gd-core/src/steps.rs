//! 手順。1枚の絵にしたことを取り出して、ほかの絵にも同じことをする。
//!
//! 命令を録音するのではなく、始めと今の作品の違いを並べる。やり直した操作や、つまみを動かした途中は残らない。

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use kurbo::{Point, Rect, Vec2};
use serde::{Deserialize, Serialize};

use crate::{Color, Content, Cut, Document, Folder, Id, Layer, Place, ShapeKind, Xf};

/// 手順の相手。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Who {
    /// 選んだ物。まとめて処理する時は、読み込んだ絵
    Picked,
    /// この手順で足した物
    Made(Id),
    /// 同じ名前の物
    Named(String),
}

/// 揃える性質。値は、手順が持つ写しから取る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trait {
    Opacity,
    Blend,
    Strength,
    Clip,
    Visible,
    Paint,
    Strokes,
    Shadow,
    Glow,
    Inner,
    Bevel,
    Rim,
    Facets,
    Inline,
    Rough,
    Adjust,
    Curves,
    Blur,
    Font,
    Size,
    Setting,
    Bend,
    Bones,
    Words,
    Shape,
    Finish,
}

/// 横か縦の、置き場所。長さは画素。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Axis {
    /// 左（上）の端からの、すき間
    Start(f64),
    /// 真ん中からのずれ
    Center(f64),
    /// 右（下）の端からの、すき間
    End(f64),
    /// 端から端まで
    Fill,
    /// 今の場所からのずれ
    Shift(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Size {
    /// 今の大きさの何倍か
    Times(f64, f64),
    /// この大きさに収める
    Inside(f64, f64),
    /// 画面を覆う
    Cover,
}

/// 足す物の重なり順。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Near {
    /// 下にある物。近い順
    pub under: Vec<Who>,
    /// 入っているフォルダ
    pub inside: Option<Who>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Act {
    /// 背景を透明にするなど。`guess`なら、背景の色などを絵ごとに調べ直す
    Cut {
        how: Option<Cut>,
        guess: bool,
    },
    /// 画面を決まった大きさにする
    Resize {
        width: u32,
        height: u32,
    },
    /// 画面を、今の大きさから広げる・縮める
    Grow {
        width: i32,
        height: i32,
    },
    /// 画面の背景
    Back(Option<Color>),
    /// 写し`like`と同じにする
    Set {
        who: Who,
        like: Id,
        what: Trait,
    },
    Move {
        who: Who,
        x: Axis,
        y: Axis,
        size: Size,
        turn: f64,
    },
    Add {
        id: Id,
        near: Near,
        x: Axis,
        y: Axis,
    },
    Remove(Who),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub on: bool,
    pub act: Act,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Steps {
    pub name: String,
    pub list: Vec<Step>,
    /// 手順を作った時の、始めの画面の大きさ
    pub base: [u32; 2],
    /// 画面の大きさが違う時に、文字や飾りの大きさも合わせるか
    pub fit: bool,
    /// PSDを、レイヤーを分けて開いてから始めるか
    pub split: bool,
    /// 足す物と、見た目の写し。ファイルには別に残す
    #[serde(skip, default = "empty")]
    pub stock: Document,
}
fn empty() -> Document {
    Document::new("手順", 1, 1, None)
}

type Bounds<'a> = &'a mut dyn FnMut(&Document, &Layer) -> Option<Rect>;

/// 始めと今の作品の違い。
pub struct Found {
    pub steps: Steps,
    /// 手順にできなかった操作
    pub left: Vec<&'static str>,
}

/// 当てた結果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Played {
    /// 足した物
    pub made: Vec<Id>,
    /// できなかったこと
    pub notes: Vec<String>,
}

const TRAITS: [(Trait, &str); 26] = {
    use Trait::*;
    [
        (Opacity, "不透明度"),
        (Blend, "合成モード"),
        (Strength, "塗りの濃さ"),
        (Clip, "クリッピング"),
        (Visible, "見せる・隠す"),
        (Paint, "色"),
        (Strokes, "縁取り"),
        (Shadow, "影"),
        (Glow, "光彩"),
        (Inner, "内側の影"),
        (Bevel, "立体的な縁"),
        (Rim, "リムライト"),
        (Facets, "面ごとの塗り分け"),
        (Inline, "内側の線"),
        (Rough, "縁の荒れ"),
        (Adjust, "色の調整"),
        (Curves, "トーンカーブ"),
        (Blur, "ぼかし"),
        (Font, "書体"),
        (Size, "文字の大きさ"),
        (Setting, "文字の並べ方"),
        (Bend, "文字の曲げ方"),
        (Bones, "線で組む文字"),
        (Words, "文字の中身"),
        (Shape, "図形の形"),
        (Finish, "効果の設定"),
    ]
};

impl Trait {
    pub fn name(self) -> &'static str {
        TRAITS.iter().find(|t| t.0 == self).map_or("", |t| t.1)
    }
    /// `from`から`to`へ写す。種類が違って写せなければfalse。
    fn copy(self, from: &Layer, to: &mut Layer) -> bool {
        use Trait::*;
        let (e, f) = (&mut to.effects, &from.effects);
        match self {
            Opacity => to.opacity = from.opacity,
            Blend => to.blend = from.blend,
            Strength => to.fill = from.fill,
            Clip => to.clip = from.clip,
            Visible => to.visible = from.visible,
            Strokes => e.strokes.clone_from(&f.strokes),
            Shadow => e.shadow = f.shadow,
            Glow => e.glow = f.glow,
            Inner => e.inner = f.inner,
            Bevel => e.bevel = f.bevel,
            Rim => e.rim = f.rim,
            Facets => e.facets.clone_from(&f.facets),
            Inline => e.inline = f.inline,
            Rough => e.rough = f.rough,
            Adjust => e.adjust = f.adjust,
            Curves => e.curves = f.curves.clone(),
            Blur => e.blur = f.blur,
            Paint => match (from.fill_ref(), to.fill_mut()) {
                (Some(a), Some(b)) => *b = *a,
                _ => return false,
            },
            Font | Size | Setting | Bend | Bones | Words => {
                let (Content::Text(a), Content::Text(b)) = (&from.content, &mut to.content) else { return false };
                match self {
                    Font => (b.font, b.weight) = (a.font.clone(), a.weight),
                    Size => b.size = a.size,
                    Setting => (b.align, b.vertical, b.line_height, b.spacing) = (a.align, a.vertical, a.line_height, a.spacing),
                    Bend => b.bend = a.bend,
                    Bones => b.bones = a.bones,
                    _ => (b.text, b.ruby, b.marks) = (a.text.clone(), a.ruby.clone(), a.marks.clone()),
                }
            }
            Shape => {
                let (Content::Shape(a), Content::Shape(b)) = (&from.content, &mut to.content) else { return false };
                let fill = b.fill;
                *b = crate::Shape { fill, ..a.clone() };
            }
            Finish => {
                let (Content::Finish(a), Content::Finish(b)) = (&from.content, &mut to.content) else { return false };
                let fill = b.fill;
                *b = crate::Finish { fill, ..a.clone() };
            }
        }
        true
    }
    /// 画面に出す値。
    fn value(self, l: &Layer) -> String {
        use Trait::*;
        let e = &l.effects;
        let had = |on: bool| if on { "" } else { "を外す" }.to_owned();
        match self {
            Opacity => format!("：{}%", (l.opacity * 100.0).round()),
            Strength => format!("：{}%", (l.fill * 100.0).round()),
            Blend => format!("：{}", l.blend.name()),
            Clip => if l.clip { "する" } else { "をやめる" }.into(),
            Strokes if e.strokes.len() > 1 => format!("（{}本）", e.strokes.len()),
            Strokes => had(!e.strokes.is_empty()),
            Shadow => had(e.shadow.is_some()),
            Glow => had(e.glow.is_some()),
            Inner => had(e.inner.is_some()),
            Bevel => had(e.bevel.is_some()),
            Rim => had(e.rim.is_some()),
            Facets => had(e.facets.is_some()),
            Inline => had(e.inline.is_some()),
            Rough => had(e.rough.is_some()),
            Blur => had(e.blur > 0.0),
            Adjust => had(e.adjust != Default::default()),
            Curves => had(e.curves != Default::default()),
            _ => String::new(),
        }
    }
}

/// 箱が、画面の端から端まで届いているか。
fn spans(a: f64, b: f64, size: f64) -> bool {
    a <= 1.0 && b >= size - 1.0
}
/// 箱の置き場所を、近い端か真ん中から測る。
fn axis(a: f64, b: f64, size: f64) -> Axis {
    if spans(a, b, size) {
        return Axis::Fill;
    }
    let (before, after) = (a, size - b);
    let off = (before - after) / 2.0;
    if off.abs() <= size * 0.08 {
        Axis::Center(if off.abs() < 0.75 { 0.0 } else { off })
    } else if before < after {
        Axis::Start(before)
    } else {
        Axis::End(after)
    }
}
fn place(x: Axis, y: Axis) -> Option<&'static str> {
    let n = |a: Axis| match a {
        Axis::Start(_) => Some(0),
        Axis::Center(_) => Some(1),
        Axis::End(_) => Some(2),
        Axis::Fill => Some(3),
        Axis::Shift(_) => None,
    };
    Some([["左上", "上", "右上", "上の端"], ["左", "真ん中", "右", "真ん中"], ["左下", "下", "右下", "下の端"], ["左の端", "真ん中", "右の端", "全体"]][n(y)?][n(x)?])
}

/// 大きさ`w`×`h`の箱の左上を、`size`の画面のどこに置くか。
fn spot(a: Axis, now: f64, len: f64, size: f64, k: f64) -> f64 {
    match a {
        Axis::Start(v) => v * k,
        Axis::Center(v) => (size - len) / 2.0 + v * k,
        Axis::End(v) => size - len - v * k,
        Axis::Fill => (size - len) / 2.0,
        Axis::Shift(v) => now + v * k,
    }
}

struct Maker<'a> {
    from: &'a Document,
    to: &'a Document,
    picked: &'a [Id],
    size: [f64; 2],
    resized: bool,
    old: HashMap<Id, Layer>,
    bounds: Bounds<'a>,
    steps: Vec<Act>,
    adds: Vec<Act>,
    stock: Vec<Layer>,
    left: Vec<&'static str>,
}

impl Maker<'_> {
    fn who(&self, l: &Layer) -> Who {
        if self.picked.contains(&l.id) {
            Who::Picked
        } else if let Some(o) = self.old.get(&l.id) {
            Who::Named(self.from.layer_name(o))
        } else {
            Who::Made(l.id)
        }
    }
    fn miss(&mut self, s: &'static str) {
        if !self.left.contains(&s) {
            self.left.push(s);
        }
    }
    fn walk(&mut self, list: &[Layer], inside: Option<&Who>) {
        for (i, l) in list.iter().enumerate() {
            if self.old.contains_key(&l.id) {
                self.compare(l);
                let who = self.who(l);
                self.walk(l.children(), Some(&who));
                continue;
            }
            let mut mixed = false;
            l.visit(&mut |c| mixed |= self.old.contains_key(&c.id));
            if mixed {
                self.miss("前からある物をフォルダにまとめる操作");
                self.walk(l.children(), inside);
                continue;
            }
            let under = list[..i].iter().rev().map(|l| self.who(l)).collect();
            let b = (self.bounds)(self.to, l);
            let (x, y) = b.map_or((Axis::Fill, Axis::Fill), |b| (axis(b.x0, b.x1, self.size[0]), axis(b.y0, b.y1, self.size[1])));
            self.stock.push(l.clone());
            self.adds.push(Act::Add { id: l.id, near: Near { under, inside: inside.cloned() }, x, y });
        }
    }
    fn compare(&mut self, l: &Layer) {
        let was = self.old[&l.id].clone();
        let who = self.who(l);
        let was = self.moved(&was, l, &who);
        if let (Content::Image { asset: a, .. }, Content::Image { asset: b, .. }) = (&was.content, &l.content)
            && let (Some(a), Some(b)) = (self.from.assets.get(a), self.to.assets.get(b))
            && !Arc::ptr_eq(a, b)
        {
            if a.source.as_ref().map(|s| &s.path) != b.source.as_ref().map(|s| &s.path) {
                self.miss("絵の入れ替え");
            }
            if a.field() != b.field() {
                self.miss("絵の変形");
            }
            let how = |a: &crate::Asset| a.flat().cut.as_ref().map(|c| c.how.clone());
            let (was, mut now) = (how(a), how(b));
            if was != now {
                if who != Who::Picked {
                    self.miss("選んでいない絵の背景を透明にする操作");
                } else {
                    if let Some(Cut::Back { spots, .. }) = &mut now
                        && !std::mem::take(spots).is_empty()
                    {
                        self.miss("クリックした所を透明にする操作");
                    }
                    let guess = match &now {
                        Some(Cut::Back { color, .. }) => color.0[3] > 0,
                        Some(Cut::Line { .. }) => b.guess_line() == *now.as_ref().expect("すぐ上で確かめた"),
                        None => false,
                    };
                    let nothing = matches!(&now, Some(Cut::Back { color, .. }) if color.0[3] == 0);
                    if !nothing {
                        self.steps.push(Act::Cut { how: now, guess });
                    }
                }
            }
        }
        if was.mask != l.mask {
            self.miss("消しゴムや範囲選択で隠した所");
        }
        if let (Some(a), Some(b)) = (was.paint(), l.paint())
            && !Arc::ptr_eq(a, b)
        {
            self.miss("前からある絵への描き足し");
        }
        if was.part() != l.part() {
            self.miss("部品やボタンの設定");
        }
        // 写しを当ててみて、変わる物だけを手順にする
        let mut all = vec![];
        for (t, _) in TRAITS {
            let mut c = was.clone();
            if t.copy(l, &mut c) && c != was {
                all.push(t);
            }
        }
        if all.is_empty() {
            return;
        }
        let mut like = l.clone();
        (like.mask, like.twin, like.export, like.role) = (None, None, None, None);
        if matches!(like.content, Content::Image { .. } | Content::Paint { .. } | Content::Folder(_)) {
            like.content = Content::Folder(Folder::new(vec![]));
        }
        self.stock.push(like);
        self.steps.extend(all.into_iter().map(|what| Act::Set { who: who.clone(), like: l.id, what }));
    }
    /// 動かした分を手順にして、動かした後の形の、前の姿を返す。
    fn moved(&mut self, was: &Layer, l: &Layer, who: &Who) -> Layer {
        if was.floats() && !was.is_folder() {
            return was.clone();
        }
        let (Some(a), Some(b)) = ((self.bounds)(self.from, was), (self.bounds)(self.to, l)) else { return was.clone() };
        let before = self.from.place(l.id).and_then(|p| self.from.screen(p.screen)).map_or([1.0; 2], |s| [s.width as f64, s.height as f64]);
        let whole = spans(a.x0, a.x1, before[0]) && spans(a.y0, a.y1, before[1]);
        let (times, turn, next) = if was.is_folder() {
            // 中身が全部同じだけ動いたかを調べる
            let k = if a.width() > 1.0 { b.width() / a.width() } else { 1.0 };
            let mut c = was.clone();
            c.transform(a.center(), k, 0.0);
            c.translate(b.center() - a.center());
            let mut list: HashMap<Id, Xf> = HashMap::new();
            l.visit(&mut |l| {
                list.insert(l.id, l.xf);
            });
            let close = |a: &Xf, b: &Xf| [(a.x, b.x), (a.y, b.y), (a.rot, b.rot)].iter().all(|(a, b)| (a - b).abs() < 1.0) && (a.sx - b.sx).abs() + (a.sy - b.sy).abs() < 0.01;
            let (mut same, mut still) = (true, true);
            c.visit(&mut |c| same &= c.is_folder() || list.get(&c.id).is_none_or(|x| close(x, &c.xf)));
            was.visit(&mut |c| still &= c.is_folder() || list.get(&c.id).is_none_or(|x| *x == c.xf));
            if still || !same {
                return was.clone();
            }
            // 中身は動かした後の姿と比べる
            c.visit(&mut |c| drop(self.old.insert(c.id, Layer { xf: list.get(&c.id).copied().unwrap_or(c.xf), ..c.clone() })));
            ((k, k), 0.0, c)
        } else {
            if was.xf == l.xf {
                return was.clone();
            }
            let ratio = |a: f64, b: f64| if a.abs() > 1e-9 { b / a } else { 1.0 };
            ((ratio(was.xf.sx, l.xf.sx), ratio(was.xf.sy, l.xf.sy)), l.xf.rot - was.xf.rot, was.clone())
        };
        let now = [axis(b.x0, b.x1, self.size[0]), axis(b.y0, b.y1, self.size[1])];
        let d = b.center() - a.center();
        // 絵の全体を動かした時と、端や真ん中へ揃えた時は、画面のどこにあるかを残す
        let pick = |now: Axis, d: f64| match now {
            _ if !whole && d.abs() < 0.5 => Axis::Shift(d),
            Axis::Start(v) | Axis::End(v) | Axis::Center(v) if whole || v.abs() < 0.75 => now,
            Axis::Fill => now,
            _ => Axis::Shift(d),
        };
        let (x, y) = (pick(now[0], d.x), pick(now[1], d.y));
        let size = if !(whole && self.resized) {
            Size::Times(times.0, times.1)
        } else if now == [Axis::Fill; 2] {
            Size::Cover
        } else {
            Size::Inside(b.width(), b.height())
        };
        self.steps.push(Act::Move { who: who.clone(), x, y, size, turn });
        next
    }
}

impl Steps {
    /// `from`から`to`までにしたことを並べる。画面がどちらかになければNone。
    pub fn between(from: &Document, to: &Document, screen: Id, picked: &[Id], bounds: Bounds) -> Option<Found> {
        let (a, b) = (from.screen(screen)?, to.screen(screen)?);
        let mut old = HashMap::new();
        a.layers.iter().for_each(|l| l.visit(&mut |l| drop(old.insert(l.id, l.clone()))));
        let resized = (a.width, a.height) != (b.width, b.height);
        let mut m = Maker { from, to, picked, size: [b.width as f64, b.height as f64], resized, old, bounds, steps: vec![], adds: vec![], stock: vec![], left: vec![] };
        if resized {
            // 絵をそのままにして画面だけを広げたなら、ほかの絵でも同じだけ広げる
            let still = |id: &Id| {
                let (Some(p), Some(q)) = (from.layer(*id), to.layer(*id)) else { return false };
                p.xf == q.xf && (m.bounds)(from, p).is_some_and(|r| spans(r.x0, r.x1, a.width as f64) && spans(r.y0, r.y1, a.height as f64))
            };
            m.steps.push(if !picked.is_empty() && picked.iter().all(still) {
                Act::Grow { width: b.width as i32 - a.width as i32, height: b.height as i32 - a.height as i32 }
            } else {
                Act::Resize { width: b.width, height: b.height }
            });
        }
        if a.background != b.background {
            m.steps.push(Act::Back(b.background));
        }
        m.walk(&b.layers, None);
        let mut gone: Vec<&Layer> = vec![];
        fn lost<'a>(list: &'a [Layer], to: &Document, out: &mut Vec<&'a Layer>) {
            for l in list {
                if to.layer(l.id).is_none() { out.push(l) } else { lost(l.children(), to, out) }
            }
        }
        lost(&a.layers, to, &mut gone);
        for l in gone {
            // まとまりを解除しただけなら、中身は残っている
            let mut left = false;
            l.visit(&mut |c| left |= to.layer(c.id).is_some());
            if left {
                m.miss("フォルダのまとまりを解除する操作");
            } else {
                let who = m.who(l);
                m.steps.push(Act::Remove(who));
            }
        }
        if from.screens.len() != to.screens.len() {
            m.miss("画面を増やす・減らす操作");
        }
        // 透明にするのは、縁取りなどより先
        m.steps.sort_by_key(|a| !matches!(a, Act::Cut { .. }));
        let Maker { steps, adds, stock: layers, left, .. } = m;
        let mut stock = Document::new("手順", b.width, b.height, None);
        (stock.next_id, stock.screens[0].layers, stock.assets) = (to.next_id, layers, to.assets.clone());
        stock.assets = stock.used_assets();
        // 文字の中身まで揃えると、ほかの文字が消えるので、始めは外しておく
        let on = |a: &Act| !matches!(a, Act::Set { what: Trait::Words, .. });
        let list = steps.into_iter().chain(adds).map(|act| Step { on: on(&act), act }).collect();
        let split = picked.iter().any(|&i| matches!(from.layer(i).map(|l| &l.content), Some(Content::Folder(f)) if f.psd.is_some()));
        Some(Found { steps: Steps { name: String::new(), list, base: [a.width, a.height], fit: true, split, stock }, left })
    }

    /// 画面に出す、手順の説明。
    pub fn label(&self, s: &Step) -> String {
        let of = |w: &Who| match w {
            Who::Picked => String::new(),
            Who::Named(n) => format!("「{n}」の"),
            Who::Made(_) => "足した物の".into(),
        };
        let it = |w: &Who| match w {
            Who::Picked => "絵".into(),
            Who::Named(n) => format!("「{n}」"),
            Who::Made(_) => "足した物".into(),
        };
        let sign = |v: i32| if v < 0 { format!("{v}") } else { format!("+{v}") };
        match &s.act {
            Act::Cut { how: None, .. } => "背景を元に戻す".into(),
            Act::Cut { how: Some(Cut::Line { .. }), .. } => "線だけを残す".into(),
            Act::Cut { .. } => "背景を透明にする".into(),
            Act::Resize { width, height } => format!("画面を{width}×{height}にする"),
            Act::Grow { width, height } => format!("画面を広げる（幅{}、高さ{}）", sign(*width), sign(*height)),
            Act::Back(None) => "画面の背景を透明にする".into(),
            Act::Back(Some(c)) => format!("画面の背景を{}にする", c.to_hex()),
            Act::Set { who, like, what } => {
                let l = self.stock.layer(*like);
                let value = l.map_or(String::new(), |l| what.value(l));
                match (what, l.is_some_and(|l| l.visible)) {
                    (Trait::Visible, v) => format!("{}を{}", it(who), if v { "見せる" } else { "隠す" }),
                    _ => format!("{}{}{value}", of(who), what.name()),
                }
            }
            Act::Move { who, x, y, size, turn } => {
                let mut v = vec![];
                match size {
                    Size::Times(a, b) if (a + 1.0).abs() < 1e-6 && (b - 1.0).abs() < 1e-6 => v.push("左右反転".into()),
                    Size::Times(a, b) if (a - 1.0).abs() < 1e-6 && (b + 1.0).abs() < 1e-6 => v.push("上下反転".into()),
                    Size::Times(a, b) if (a - 1.0).abs() > 1e-6 || (b - 1.0).abs() > 1e-6 => v.push(format!("大きさ{}%", ((a * b).abs().sqrt() * 100.0).round())),
                    Size::Times(..) => {}
                    Size::Inside(..) => v.push("画面に収める".into()),
                    Size::Cover => v.push("画面いっぱいにする".into()),
                }
                if turn.abs() > 0.01 {
                    v.push(format!("{}°回す", turn.round()));
                }
                if *size != Size::Cover {
                    match place(*x, *y) {
                        Some(p) => v.push(format!("{p}に置く")),
                        None if v.is_empty() || !matches!((x, y), (Axis::Shift(a), Axis::Shift(b)) if a.abs() + b.abs() < 1.0) => v.push("動かす".into()),
                        None => {}
                    }
                }
                format!("{}を{}", it(who), v.join("、"))
            }
            Act::Add { id, x, y, .. } => {
                let Some(l) = self.stock.layer(*id) else { return "足す物がない".into() };
                let name = self.stock.layer_name(l);
                match &l.content {
                    Content::Finish(_) => format!("効果「{name}」を掛ける"),
                    Content::Text(_) => format!("文字「{name}」を{}に足す", place(*x, *y).unwrap_or("画面")),
                    Content::Shape(s) if s.kind != ShapeKind::Path && (*x, *y) == (Axis::Fill, Axis::Fill) => format!("「{name}」を画面いっぱいに敷く"),
                    _ => format!("「{name}」を{}に足す", place(*x, *y).unwrap_or("画面")),
                }
            }
            Act::Remove(who) => format!("{}を消す", it(who)),
        }
    }

    /// 足す文字。
    pub fn words(&self, s: usize) -> Option<&str> {
        let Act::Add { id, .. } = self.list.get(s)?.act else { return None };
        if let Content::Text(t) = &self.stock.layer(id)?.content { Some(&t.text) } else { None }
    }
    /// 足す文字。まとめて当てる前に、書き換えられる。
    pub fn words_mut(&mut self, s: usize) -> Option<&mut String> {
        let Act::Add { id, .. } = self.list.get(s)?.act else { return None };
        match &mut self.stock.layer_mut(id)?.content {
            Content::Text(t) if t.ruby.is_empty() && t.marks.is_empty() => Some(&mut t.text),
            _ => None,
        }
    }
    /// 1つもすることがないか。
    pub fn is_idle(&self) -> bool {
        self.list.iter().all(|s| !s.on)
    }

    /// 画面`screen`の`picked`に、手順を当てる。
    pub fn play(&self, d: &mut Document, screen: Id, picked: &[Id], bounds: Bounds) -> Played {
        let mut p = Player { steps: self, screen, picked: d.top_level(picked), k: 1.0, made: BTreeMap::new(), assets: HashMap::new(), out: Played::default(), bounds };
        let Some(s) = d.screen(screen) else { return p.out };
        let area = |w: u32, h: u32| (w as f64 * h as f64).max(1.0);
        let fixed = self.list.iter().any(|s| s.on && matches!(s.act, Act::Resize { .. }));
        if self.fit && !fixed {
            p.k = (area(s.width, s.height) / area(self.base[0], self.base[1])).sqrt();
        }
        for s in self.list.iter().filter(|s| s.on) {
            p.step(d, s);
        }
        p.out.made = self.list.iter().filter_map(|s| if let Act::Add { id, .. } = s.act { p.made.get(&id).copied() } else { None }).collect();
        p.out
    }
}

struct Player<'a> {
    steps: &'a Steps,
    screen: Id,
    picked: Vec<Id>,
    k: f64,
    /// 手順の中の番号から、作品の中の番号へ
    made: BTreeMap<Id, Id>,
    assets: HashMap<Id, Id>,
    out: Played,
    bounds: Bounds<'a>,
}

impl Player<'_> {
    fn note(&mut self, s: String) {
        if !self.out.notes.contains(&s) {
            self.out.notes.push(s);
        }
    }
    fn find(&self, d: &Document, w: &Who) -> Vec<Id> {
        match w {
            Who::Picked => self.picked.iter().copied().filter(|&i| d.layer(i).is_some()).collect(),
            Who::Made(i) => self.made.get(i).copied().into_iter().collect(),
            Who::Named(n) => {
                let mut out = None;
                d.screen(self.screen).into_iter().flat_map(|s| &s.layers).for_each(|l| {
                    l.visit(&mut |l| {
                        if out.is_none() && !self.made.values().any(|&m| m == l.id) && d.layer_name(l) == *n {
                            out = Some(l.id);
                        }
                    })
                });
                out.into_iter().collect()
            }
        }
    }
    fn targets(&mut self, d: &Document, w: &Who) -> Vec<Id> {
        let v = self.find(d, w);
        if v.is_empty() {
            self.note(match w {
                Who::Named(n) => format!("「{n}」という名前のレイヤーがないので、その手順は飛ばしました"),
                _ => "相手が選ばれていないので、飛ばした手順があります".into(),
            });
        }
        v
    }
    /// 手順が持つ絵を、作品の中へ移す。
    fn bring(&mut self, d: &mut Document, l: &mut Layer) {
        l.visit_mut(&mut |l| {
            let Some(id) = l.asset_mut() else { return };
            let Some(a) = self.steps.stock.assets.get(id) else { return };
            *id = *self.assets.entry(*id).or_insert_with(|| {
                d.assets.iter().find(|(_, b)| Arc::ptr_eq(&a.pixels, &b.pixels) && a.origin == b.origin).map(|(i, _)| *i).unwrap_or_else(|| {
                    let i = d.new_id();
                    d.assets.insert(i, a.clone());
                    i
                })
            });
        });
    }
    fn size(&self, d: &Document) -> [f64; 2] {
        d.screen(self.screen).map_or([1.0; 2], |s| [s.width as f64, s.height as f64])
    }

    fn step(&mut self, d: &mut Document, s: &Step) {
        let len = |v: f64| v.round().clamp(1.0, 16384.0) as u32;
        match &s.act {
            Act::Resize { width, height } => d.screen_mut(self.screen).into_iter().for_each(|s| (s.width, s.height) = (*width, *height)),
            Act::Grow { width, height } => {
                let k = self.k;
                d.screen_mut(self.screen).into_iter().for_each(|s| (s.width, s.height) = (len(s.width as f64 + *width as f64 * k), len(s.height as f64 + *height as f64 * k)));
            }
            Act::Back(c) => d.screen_mut(self.screen).into_iter().for_each(|s| s.background = *c),
            Act::Cut { how, guess } => self.cut(d, how.as_ref(), *guess),
            Act::Set { who, like, what } => {
                let Some(mut like) = self.steps.stock.layer(*like).cloned() else { return };
                like.transform(Point::ZERO, self.k, 0.0);
                self.bring(d, &mut like);
                for id in self.targets(d, who) {
                    let mut ok = true;
                    d.layer_mut(id).into_iter().for_each(|l| l.keep_mask(|l| ok = what.copy(&like, l)));
                    if !ok {
                        self.note(format!("「{}」は、種類の違う物には使えないので飛ばしました", what.name()));
                    }
                }
            }
            Act::Move { who, x, y, size, turn } => {
                for id in self.targets(d, who) {
                    self.shift(d, id, *x, *y, *size, *turn);
                }
            }
            Act::Remove(who) => self.targets(d, who).into_iter().for_each(|i| drop(d.remove(i))),
            Act::Add { id, near, x, y } => self.add(d, *id, near, *x, *y),
        }
    }

    fn cut(&mut self, d: &mut Document, how: Option<&Cut>, guess: bool) {
        for id in self.targets(d, &Who::Picked) {
            let Some(Content::Image { asset, .. }) = d.layer(id).map(|l| &l.content) else {
                self.note("背景を透明にできるのは、絵だけです".into());
                continue;
            };
            let asset = *asset;
            let Some(a) = d.assets.get(&asset) else { continue };
            let how = match how {
                Some(Cut::Back { limit, all, .. }) if guess => {
                    let g = a.guess_back();
                    if g.clear {
                        self.note("背景がもう透明な絵は、そのままにしました".into());
                        continue;
                    }
                    if !g.plain {
                        self.note("背景が1色でない絵があります。仕上がりを確かめてください".into());
                    }
                    let Cut::Back { color, limit: own, .. } = g.how else { continue };
                    Some(Cut::Back { color, limit: own.max(*limit), all: *all, spots: vec![] })
                }
                Some(Cut::Line { .. }) if guess => Some(a.guess_line()),
                h => h.cloned(),
            };
            let new = Arc::new(a.with_cut(how));
            d.assets.insert(asset, new);
        }
    }

    fn shift(&mut self, d: &mut Document, id: Id, x: Axis, y: Axis, size: Size, turn: f64) {
        let Some(mut l) = d.layer(id).cloned() else { return };
        let Some(a) = (self.bounds)(d, &l) else { return };
        let [w, h] = self.size(d);
        let (sx, sy) = match size {
            Size::Times(a, b) => (a, b),
            Size::Cover => [(w / a.width()).max(h / a.height()); 2].into(),
            Size::Inside(p, q) => [(p * self.k / a.width()).min(q * self.k / a.height()); 2].into(),
        };
        if !sx.is_finite() || !sy.is_finite() {
            return;
        }
        if l.is_folder() {
            l.transform(a.center(), (sx * sy).abs().sqrt(), turn);
        } else {
            (l.xf.sx, l.xf.sy, l.xf.rot) = (l.xf.sx * sx, l.xf.sy * sy, l.xf.rot + turn);
        }
        let Some(b) = (self.bounds)(d, &l) else { return };
        // 真ん中を中心に大きさを変えた後の場所から、置き場所へ動かす
        let home = a.center() - Vec2::new(b.width() / 2.0, b.height() / 2.0);
        let to = Point::new(spot(x, home.x, b.width(), w, self.k), spot(y, home.y, b.height(), h, self.k));
        l.translate(to - b.origin());
        d.layer_mut(id).into_iter().for_each(|o| *o = l.clone());
    }

    fn add(&mut self, d: &mut Document, id: Id, near: &Near, x: Axis, y: Axis) {
        let Some(model) = self.steps.stock.layer(id).cloned() else { return };
        let Some(was) = (self.bounds)(&self.steps.stock, &model).or(Some(Rect::ZERO)) else { return };
        let base = self.steps.stock.screens[0].rect();
        let mut l = d.duplicate(&model);
        self.bring(d, &mut l);
        l.transform(Point::ZERO, self.k, 0.0);
        let [w, h] = self.size(d);
        if let Some(b) = (self.bounds)(d, &l) {
            let (fx, fy) = (x == Axis::Fill, y == Axis::Fill);
            // 画面の外へはみ出していた分
            let (ox, oy) = ((was.width() - base.width()).max(0.0) * self.k, (was.height() - base.height()).max(0.0) * self.k);
            match &mut l.content {
                Content::Shape(s) if l.xf.rot == 0.0 && (fx || fy) => {
                    let (kx, ky) = (if fx { (w + ox) / b.width() } else { 1.0 }, if fy { (h + oy) / b.height() } else { 1.0 });
                    (s.w, s.h) = (s.w * kx, s.h * ky);
                }
                _ => {
                    let (kx, ky) = ((w + ox) / b.width(), (h + oy) / b.height());
                    let k = match (fx, fy) {
                        (true, true) => kx.max(ky),
                        (true, false) => kx,
                        (false, true) => ky,
                        // 縦長の絵などで、画面からはみ出さないようにする
                        (false, false) if was.width() <= base.width() && was.height() <= base.height() => kx.min(ky).min(1.0),
                        _ => 1.0,
                    };
                    l.transform(b.center(), k, 0.0);
                }
            }
            if let Some(b) = (self.bounds)(d, &l) {
                let to = Point::new(spot(x, b.x0, b.width(), w, self.k), spot(y, b.y0, b.height(), h, self.k));
                l.translate(to - b.origin());
            }
        }
        self.made.insert(id, l.id);
        let parent = near.inside.as_ref().and_then(|w| self.find(d, w).first().copied()).filter(|&i| d.layer(i).is_some_and(Layer::is_folder));
        let under = near.under.iter().find_map(|w| d.top_level(&self.find(d, w)).last().and_then(|&i| d.place(i)));
        let at = match under {
            Some(p) => Place { index: p.index + 1, ..p },
            // 下にあったはずの物が1つもなければ、一番上に置く
            None => Place { screen: self.screen, parent, index: if near.under.is_empty() { 0 } else { usize::MAX } },
        };
        d.insert(at, l);
    }
}

impl Document {
    /// 置いた絵だけの、手を加える前の姿。手順の始めに使う。
    pub fn bare(&self, screen: Id, main: Id) -> Option<Document> {
        let l = self.layer(main)?;
        let Content::Image { asset, .. } = l.content else { return None };
        let a = Arc::new(self.assets.get(&asset)?.flat().with_cut(None));
        let mut d = Document::new("絵", a.width.max(1), a.height.max(1), None);
        let mut new = Layer::new(main, Content::Image { asset, nine: None });
        (new.name, new.xf) = (l.name.clone(), Xf::at(-a.origin[0] as f64, -a.origin[1] as f64));
        (d.next_id, d.screens[0].id, d.screens[0].layers) = (self.next_id, screen, vec![new]);
        d.assets.insert(asset, a);
        Some(d)
    }
    /// 画面の中で、一番大きく見えている絵。
    pub fn main_picture(&self, screen: Id) -> Option<Id> {
        let mut best: Option<(f64, Id)> = None;
        for l in &self.screen(screen)?.layers {
            l.visit(&mut |l| {
                if let Content::Image { asset, .. } = &l.content
                    && l.visible
                    && let Some(a) = self.assets.get(asset)
                {
                    let size = a.rect().area() * (l.xf.sx * l.xf.sy).abs();
                    if best.is_none_or(|b| size > b.0) {
                        best = Some((size, l.id));
                    }
                }
            });
        }
        best.map(|b| b.1)
    }
}

/// 最初からある手順。`font`は、足す文字の書体。
pub fn stock(font: &str) -> Vec<Steps> {
    const SIDE: u32 = 1000;
    let on = |act: Act| Step { on: true, act };
    let back = || on(Act::Cut { how: Some(Cut::Back { color: Color::WHITE, limit: 3.0, all: false, spots: vec![] }), guess: true });
    let make = |name: &str, list: Vec<Step>, layers: Vec<Layer>| {
        let mut stock = Document::new("手順", SIDE, SIDE, None);
        (stock.next_id, stock.screens[0].layers) = (100, layers);
        Steps { name: name.into(), list, base: [SIDE; 2], fit: true, split: false, stock }
    };
    // 見た目の写しだけを持つ物
    let like = |f: &dyn Fn(&mut Layer)| {
        let mut l = Layer::new(10, Content::Folder(Folder::new(vec![])));
        f(&mut l);
        l
    };
    let set = |what: Trait| on(Act::Set { who: Who::Picked, like: 10, what });
    let middle = |size: Size| on(Act::Move { who: Who::Picked, x: Axis::Center(0.0), y: Axis::Center(0.0), size, turn: 0.0 });
    let mut sign = Layer::new(
        20,
        Content::Text(crate::Text { text: "© 名前".into(), font: font.into(), weight: 700, size: 34.0, fill: crate::Fill::Solid(Color::WHITE), ..Default::default() }),
    );
    sign.xf = Xf::at(840.0, 930.0);
    sign.effects.strokes = vec![crate::Stroke { color: Color::hex(0x2a2f45), width: 4.0, corner: Default::default() }];
    vec![
        make("背景を透明にする", vec![back()], vec![]),
        make("線画の紙を透明にする", vec![on(Act::Cut { how: Some(Cut::Line { faint: 0.0, strong: 0.0, color: None, even: false }), guess: true })], vec![]),
        make(
            "白いふちのシール風にする",
            vec![back(), on(Act::Grow { width: 80, height: 80 }), middle(Size::Times(1.0, 1.0)), set(Trait::Strokes), set(Trait::Shadow)],
            vec![like(&|l| {
                l.effects.strokes = vec![crate::Stroke { color: Color::WHITE, width: 16.0, corner: Default::default() }];
                l.effects.shadow = Some(crate::Shadow { color: Color::BLACK, opacity: 0.35, dx: 0.0, dy: 6.0, blur: 10.0 });
            })],
        ),
        make("右下に名前を入れる", vec![on(Act::Add { id: 20, near: Near { under: vec![Who::Picked], inside: None }, x: Axis::End(24.0), y: Axis::End(22.0) })], vec![sign]),
        make(
            "少し明るく、あざやかにする",
            vec![set(Trait::Adjust)],
            vec![like(&|l| (l.effects.adjust.brightness, l.effects.adjust.contrast, l.effects.adjust.saturation) = (1.06, 1.05, 1.15))],
        ),
        make("白黒にする", vec![set(Trait::Adjust)], vec![like(&|l| l.effects.adjust.saturation = 0.0)]),
        make("白い正方形の真ん中に収める", vec![on(Act::Resize { width: 1080, height: 1080 }), on(Act::Back(Some(Color::WHITE))), middle(Size::Inside(1080.0, 1080.0))], vec![]),
    ]
}
