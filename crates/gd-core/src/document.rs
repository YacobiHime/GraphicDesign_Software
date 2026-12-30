//! 作品・画面・レイヤー。

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use kurbo::{Affine, BezPath, Point, Rect, Shape as _, Vec2};
use serde::{Deserialize, Serialize};

use crate::{BlendMode, Color, Effects, Fill, Nine, Part};

pub type Id = u64;

/// 置いた絵の画素。中身は書き換えず、更新の時は新しい`Asset`に差し替える。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// 元のキャンバスでの左上の位置。PSDのレイヤーは絵のある範囲だけを持つため
    #[serde(default)]
    pub origin: [i32; 2],
    #[serde(default)]
    pub source: Option<Source>,
    /// アルファを掛けていないRGBA8
    #[serde(skip)]
    pub pixels: Arc<Vec<u8>>,
}

impl PartialEq for Asset {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.pixels, &o.pixels) && self.origin == o.origin && self.name == o.name && self.source == o.source
    }
}

/// 元のファイル。上書き保存されたら読み直す。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Source {
    pub path: PathBuf,
    /// PSDの中のレイヤー。Noneなら1枚の絵として置いたもの
    #[serde(default)]
    pub layer: Option<String>,
}

impl Asset {
    pub fn rect(&self) -> Rect {
        let [x, y] = self.origin.map(f64::from);
        Rect::new(x, y, x + self.width as f64, y + self.height as f64)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub next_id: Id,
    pub screens: Vec<Screen>,
    #[serde(default)]
    pub assets: BTreeMap<Id, Arc<Asset>>,
}

/// 書き出す枠。Illustratorのアートボードにあたる。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub id: Id,
    pub name: String,
    /// 作業台の上での左上の位置
    pub pos: [i32; 2],
    pub width: u32,
    pub height: u32,
    /// Noneは透明
    pub background: Option<Color>,
    /// 先頭が一番下
    pub layers: Vec<Layer>,
}

impl Screen {
    pub fn rect(&self) -> Rect {
        let [x, y] = self.pos.map(f64::from);
        Rect::new(x, y, x + self.width as f64, y + self.height as f64)
    }
    pub fn origin(&self) -> Vec2 {
        Vec2::new(self.pos[0] as f64, self.pos[1] as f64)
    }
}

/// 位置・回転・拡大。局所座標から画面座標へ移す。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Xf {
    pub x: f64,
    pub y: f64,
    /// 度。時計回り
    #[serde(default)]
    pub rot: f64,
    #[serde(default = "one")]
    pub sx: f64,
    #[serde(default = "one")]
    pub sy: f64,
}
fn one() -> f64 {
    1.0
}

impl Default for Xf {
    fn default() -> Self {
        Xf { x: 0.0, y: 0.0, rot: 0.0, sx: 1.0, sy: 1.0 }
    }
}

impl Xf {
    pub fn at(x: f64, y: f64) -> Self {
        Xf { x, y, ..Default::default() }
    }
    pub fn affine(&self) -> Affine {
        Affine::translate((self.x, self.y)) * Affine::rotate(self.rot.to_radians()) * Affine::scale_non_uniform(self.sx, self.sy)
    }
    /// 局所座標の点`local`が画面座標の`target`に来るように動かす。
    pub fn pin(&mut self, local: Point, target: Point) {
        let d = target - self.affine() * local;
        self.x += d.x;
        self.y += d.y;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// 文字。局所座標の原点は、横書きなら1行目の上端、縦書きなら1列目の右端。
/// そろえの基準が原点に来るので、書き換えても基準の側が動かない。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    pub font: String,
    pub weight: u16,
    pub size: f64,
    pub fill: Fill,
    #[serde(default)]
    pub align: Align,
    #[serde(default)]
    pub vertical: bool,
    /// 文字の大きさに対する行の高さ
    pub line_height: f64,
    /// 文字の大きさに対する字間
    #[serde(default)]
    pub spacing: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rect,
    Ellipse,
    Triangle,
    Star,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub kind: ShapeKind,
    pub w: f64,
    pub h: f64,
    /// 四角の角の丸み
    #[serde(default)]
    pub radius: f64,
    pub fill: Fill,
}

impl Shape {
    pub fn path(&self) -> BezPath {
        let (w, h) = (self.w, self.h);
        let poly = |pts: Vec<Point>| {
            let mut p = BezPath::new();
            for (i, q) in pts.into_iter().enumerate() {
                if i == 0 { p.move_to(q) } else { p.line_to(q) }
            }
            p.close_path();
            p
        };
        match self.kind {
            ShapeKind::Rect if self.radius <= 0.0 => Rect::new(0.0, 0.0, w, h).to_path(0.01),
            ShapeKind::Rect => Rect::new(0.0, 0.0, w, h).to_rounded_rect(self.radius.min(w / 2.0).min(h / 2.0)).to_path(0.01),
            ShapeKind::Ellipse => kurbo::Ellipse::new((w / 2.0, h / 2.0), (w / 2.0, h / 2.0), 0.0).to_path(0.01),
            ShapeKind::Triangle => poly(vec![Point::new(w / 2.0, 0.0), Point::new(w, h), Point::new(0.0, h)]),
            ShapeKind::Star => {
                // 正五角の星を、箱いっぱいに広げる
                let raw: Vec<Point> = (0..10)
                    .map(|i| {
                        let (r, a) = (if i % 2 == 0 { 1.0 } else { 0.46 }, (i as f64 * 36.0 - 90.0).to_radians());
                        Point::new(r * a.cos(), r * a.sin())
                    })
                    .collect();
                let b = raw.iter().fold(Rect::from_points(raw[0], raw[0]), |b, &p| b.union_pt(p));
                poly(raw.iter().map(|p| Point::new((p.x - b.x0) / b.width() * w, (p.y - b.y0) / b.height() * h)).collect())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    /// 先頭が一番下
    pub children: Vec<Layer>,
    #[serde(default = "yes")]
    pub open: bool,
    /// レイヤーを分けて置いたPSD
    #[serde(default)]
    pub psd: Option<PathBuf>,
    /// PSDの中のフォルダとしての名前。更新の時の照合に使う
    #[serde(default)]
    pub psd_key: Option<String>,
    /// 部品なら、その設定
    #[serde(default)]
    pub part: Option<Part>,
}
impl Folder {
    pub fn new(children: Vec<Layer>) -> Self {
        Folder { children, open: true, psd: None, psd_key: None, part: None }
    }
}
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Content {
    Image {
        asset: Id,
        /// 角を保って伸ばした時の大きさ
        #[serde(default)]
        nine: Option<Nine>,
    },
    Text(Text),
    Shape(Shape),
    Folder(Folder),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: Id,
    /// 空なら、中身から自動で名前を付ける
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "one")]
    pub opacity: f64,
    #[serde(default)]
    pub blend: BlendMode,
    /// Photoshopの「塗り」。sai2のPSDでは不透明度にまとめる
    #[serde(default = "one")]
    pub fill: f64,
    /// Photoshopの「透明シェイプレイヤー」がオンの計算をする
    #[serde(default)]
    pub ps_alpha: bool,
    #[serde(default)]
    pub clip: bool,
    #[serde(default)]
    pub xf: Xf,
    #[serde(default)]
    pub effects: Effects,
    /// 素材として書き出す時のファイル名（拡張子なし）。Noneなら書き出さない
    #[serde(default)]
    pub export: Option<String>,
    pub content: Content,
}

/// レイヤーの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub screen: Id,
    pub parent: Option<Id>,
    pub index: usize,
}

impl Layer {
    pub fn new(id: Id, content: Content) -> Self {
        let blend = if matches!(content, Content::Folder(_)) { BlendMode::PassThrough } else { BlendMode::Normal };
        Layer {
            id,
            name: String::new(),
            visible: true,
            locked: false,
            opacity: 1.0,
            blend,
            fill: 1.0,
            ps_alpha: false,
            clip: false,
            xf: Xf::default(),
            effects: Effects::default(),
            export: None,
            content,
        }
    }

    pub fn children(&self) -> &[Layer] {
        match &self.content {
            Content::Folder(f) => &f.children,
            _ => &[],
        }
    }
    pub fn children_mut(&mut self) -> Option<&mut Vec<Layer>> {
        match &mut self.content {
            Content::Folder(f) => Some(&mut f.children),
            _ => None,
        }
    }
    pub fn is_folder(&self) -> bool {
        matches!(self.content, Content::Folder(_))
    }

    pub fn fill_mut(&mut self) -> Option<&mut Fill> {
        match &mut self.content {
            Content::Text(t) => Some(&mut t.fill),
            Content::Shape(s) => Some(&mut s.fill),
            _ => None,
        }
    }
    pub fn fill_ref(&self) -> Option<&Fill> {
        match &self.content {
            Content::Text(t) => Some(&t.fill),
            Content::Shape(s) => Some(&s.fill),
            _ => None,
        }
    }

    /// 自分と中身を順に訪ねる。
    pub fn visit(&self, f: &mut impl FnMut(&Layer)) {
        f(self);
        self.children().iter().for_each(|c| c.visit(f));
    }
    pub fn visit_mut(&mut self, f: &mut impl FnMut(&mut Layer)) {
        f(self);
        if let Some(c) = self.children_mut() {
            c.iter_mut().for_each(|c| c.visit_mut(f));
        }
    }

    /// 中身ごと動かす。
    pub fn translate(&mut self, d: Vec2) {
        self.visit_mut(&mut |l| {
            if !l.is_folder() {
                l.xf.x += d.x;
                l.xf.y += d.y;
            }
        });
    }
}

fn find<'a>(list: &'a [Layer], id: Id) -> Option<&'a Layer> {
    list.iter().find_map(|l| if l.id == id { Some(l) } else { find(l.children(), id) })
}
fn find_mut<'a>(list: &'a mut [Layer], id: Id) -> Option<&'a mut Layer> {
    for l in list {
        if l.id == id {
            return Some(l);
        }
        if let Some(c) = l.children_mut()
            && let Some(r) = find_mut(c, id)
        {
            return Some(r);
        }
    }
    None
}
fn place_in(list: &[Layer], id: Id, screen: Id, parent: Option<Id>) -> Option<Place> {
    list.iter().enumerate().find_map(|(index, l)| if l.id == id { Some(Place { screen, parent, index }) } else { place_in(l.children(), id, screen, Some(l.id)) })
}

impl Document {
    pub fn new(name: &str, width: u32, height: u32, background: Option<Color>) -> Self {
        let screen = Screen { id: 1, name: name.into(), pos: [0, 0], width, height, background, layers: vec![] };
        Document { next_id: 2, screens: vec![screen], assets: BTreeMap::new() }
    }

    pub fn new_id(&mut self) -> Id {
        self.next_id += 1;
        self.next_id - 1
    }

    pub fn screen(&self, id: Id) -> Option<&Screen> {
        self.screens.iter().find(|s| s.id == id)
    }
    pub fn screen_mut(&mut self, id: Id) -> Option<&mut Screen> {
        self.screens.iter_mut().find(|s| s.id == id)
    }
    pub fn layer(&self, id: Id) -> Option<&Layer> {
        self.screens.iter().find_map(|s| find(&s.layers, id))
    }
    pub fn layer_mut(&mut self, id: Id) -> Option<&mut Layer> {
        self.screens.iter_mut().find_map(|s| find_mut(&mut s.layers, id))
    }
    pub fn place(&self, id: Id) -> Option<Place> {
        self.screens.iter().find_map(|s| place_in(&s.layers, id, s.id, None))
    }
    /// 外側のフォルダから順に並べた、`id`を含むフォルダ
    pub fn ancestors(&self, id: Id) -> Vec<Id> {
        let mut out = vec![];
        let mut cur = self.place(id).and_then(|p| p.parent);
        while let Some(p) = cur {
            out.insert(0, p);
            cur = self.place(p).and_then(|p| p.parent);
        }
        out
    }

    pub fn list_mut(&mut self, screen: Id, parent: Option<Id>) -> Option<&mut Vec<Layer>> {
        match parent {
            None => self.screen_mut(screen).map(|s| &mut s.layers),
            Some(p) => self.layer_mut(p)?.children_mut(),
        }
    }
    pub fn remove(&mut self, id: Id) -> Option<Layer> {
        let p = self.place(id)?;
        Some(self.list_mut(p.screen, p.parent)?.remove(p.index))
    }
    pub fn insert(&mut self, at: Place, layer: Layer) -> bool {
        let Some(list) = self.list_mut(at.screen, at.parent) else { return false };
        list.insert(at.index.min(list.len()), layer);
        true
    }

    /// `id`を`target`のすぐ上（`above`）か下、またはフォルダの中へ移す。自分の中へは移せない。
    pub fn move_layer(&mut self, id: Id, target: Id, to: MoveTo) -> bool {
        if id == target || self.ancestors(target).contains(&id) || self.place(target).is_none() {
            return false;
        }
        if to == MoveTo::Inside && !self.layer(target).is_some_and(Layer::is_folder) {
            return false;
        }
        let from = self.place(id).map(|p| p.screen);
        let Some(mut layer) = self.remove(id) else { return false };
        let at = self.place(target).expect("移す先は消えていない");
        // 別の画面へ移す時は、作業台の上での見た目の位置を保つ
        if let (Some(a), Some(b)) = (from.and_then(|s| self.screen(s)), self.screen(at.screen)) {
            layer.translate(a.origin() - b.origin());
        }
        let place = match to {
            MoveTo::Above => Place { index: at.index + 1, ..at },
            MoveTo::Below => at,
            MoveTo::Inside => Place { parent: Some(target), index: usize::MAX, ..at },
        };
        self.insert(place, layer)
    }

    /// 番号を振り直した写しを作る。
    pub fn duplicate(&mut self, layer: &Layer) -> Layer {
        let mut c = layer.clone();
        let mut names = vec![];
        c.visit_mut(&mut |l| {
            l.id = self.next_id;
            self.next_id += 1;
            // 同じ名前のままだと、書き出した時に片方が消える
            if let Some(name) = &mut l.export {
                *name = self.keep_or_free_name(name, &names);
                names.push(name.clone());
            }
        });
        c
    }

    /// 選んだものをフォルダにまとめ、フォルダの番号を返す。
    pub fn group(&mut self, ids: &[Id]) -> Option<Id> {
        let ids = self.top_level(ids);
        let top = self.place(*ids.last()?)?;
        // まとめる物のうち、同じ場所で下にある分だけ位置が詰まる
        let shift = ids.iter().filter(|&&i| self.place(i).is_some_and(|p| p.screen == top.screen && p.parent == top.parent && p.index < top.index)).count();
        let children: Vec<Layer> = ids.iter().filter_map(|&i| self.remove(i)).collect();
        let id = self.new_id();
        let folder = Layer::new(id, Content::Folder(Folder::new(children)));
        self.insert(Place { index: top.index - shift, ..top }, folder);
        Some(id)
    }

    /// フォルダを外し、中身の番号を返す。
    pub fn ungroup(&mut self, id: Id) -> Option<Vec<Id>> {
        let at = self.place(id)?;
        if !self.layer(id)?.is_folder() {
            return None;
        }
        let Content::Folder(f) = self.remove(id)?.content else { return None };
        let ids = f.children.iter().map(|l| l.id).collect();
        self.list_mut(at.screen, at.parent)?.splice(at.index..at.index, f.children);
        Some(ids)
    }

    /// 選んだもののうち、ほかの選んだフォルダに含まれるものを除き、下から順に並べる。
    pub fn top_level(&self, ids: &[Id]) -> Vec<Id> {
        let mut out = vec![];
        fn walk(list: &[Layer], ids: &[Id], out: &mut Vec<Id>) {
            for l in list {
                if ids.contains(&l.id) { out.push(l.id) } else { walk(l.children(), ids, out) }
            }
        }
        self.screens.iter().for_each(|s| walk(&s.layers, ids, &mut out));
        out
    }

    /// 使われていない絵を捨てる（保存の時に使う）。
    pub fn used_assets(&self) -> BTreeMap<Id, Arc<Asset>> {
        let mut used = BTreeMap::new();
        for s in &self.screens {
            for l in &s.layers {
                l.visit(&mut |l| {
                    if let Content::Image { asset, .. } = l.content
                        && let Some(a) = self.assets.get(&asset)
                    {
                        used.insert(asset, a.clone());
                    }
                });
            }
        }
        used
    }

    /// 画面に出す名前。
    pub fn layer_name(&self, l: &Layer) -> String {
        if !l.name.is_empty() {
            return l.name.clone();
        }
        match &l.content {
            Content::Image { asset, .. } => self.assets.get(asset).map_or("絵".into(), |a| a.name.clone()),
            Content::Text(t) => {
                let s: String = t.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(20).collect();
                if s.is_empty() { "文字".into() } else { s }
            }
            Content::Shape(s) => match s.kind {
                ShapeKind::Rect if s.radius > 0.0 => "角丸",
                ShapeKind::Rect => "四角",
                ShapeKind::Ellipse => "円",
                ShapeKind::Triangle => "三角",
                ShapeKind::Star => "星",
            }
            .into(),
            Content::Folder(f) => match &f.part {
                None => "フォルダ".into(),
                Some(p) => {
                    let kind = if p.states.is_some() { "ボタン" } else { "部品" };
                    // 中の文字で呼び分ける
                    let mut label = None;
                    l.visit(&mut |l| {
                        if let Content::Text(t) = &l.content {
                            label.get_or_insert_with(|| t.text.split_whitespace().collect::<String>());
                        }
                    });
                    match label.filter(|s| !s.is_empty()) {
                        Some(s) => format!("{kind}「{}」", s.chars().take(10).collect::<String>()),
                        None => kind.into(),
                    }
                }
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveTo {
    Above,
    Below,
    Inside,
}
