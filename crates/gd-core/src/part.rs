//! 部品。1つの物として扱うまとまりで、ボタンの状態と、角を保って伸ばす範囲を持つ。

use kurbo::{Point, Rect};
use serde::{Deserialize, Serialize};

use crate::{Adjust, BlendMode, Content, Document, Folder, Id, Layer, Link};

/// ボタンの状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Normal,
    /// マウスを重ねた時、コントローラーで選んだ時
    Hover,
    Press,
    /// 使えない時
    Off,
}

impl State {
    pub const ALL: [State; 4] = [State::Normal, State::Hover, State::Press, State::Off];
    pub fn name(self) -> &'static str {
        match self {
            State::Normal => "通常",
            State::Hover => "重ねた時",
            State::Press => "押した時",
            State::Off => "使えない時",
        }
    }
    /// ファイル名と`layout.json`に使う名前
    pub fn key(self) -> &'static str {
        match self {
            State::Normal => "normal",
            State::Hover => "hover",
            State::Press => "press",
            State::Off => "off",
        }
    }
}

/// 通常の見た目からの変え方。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub adjust: Adjust,
    pub opacity: f64,
    pub dx: f64,
    pub dy: f64,
}

impl Default for Look {
    fn default() -> Self {
        Look { adjust: Adjust::default(), opacity: 1.0, dx: 0.0, dy: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct States {
    pub hover: Look,
    pub press: Look,
    pub off: Look,
}

impl Default for States {
    /// 重ねると明るく、押すと暗くなって沈み、使えない時は薄い灰色になる。
    fn default() -> Self {
        let tone = |brightness, saturation| Adjust { brightness, saturation, ..Default::default() };
        States {
            hover: Look { adjust: tone(1.18, 1.1), ..Default::default() },
            press: Look { adjust: tone(0.82, 1.0), dy: 4.0, ..Default::default() },
            off: Look { adjust: tone(0.9, 0.0), opacity: 0.55, ..Default::default() },
        }
    }
}

/// 9スライス。伸ばしても形を変えない、端からの幅。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Slice {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// 長さ`from`の線を、両端の`a`と`b`を保って`to`にした時、`v`がどこへ移るか。
pub fn stretched(v: f64, a: f64, b: f64, from: f64, to: f64) -> f64 {
    // 両端だけで一杯になる時は、両端を同じ割合で縮める
    let k = if a + b > to { to / (a + b) } else { 1.0 };
    let (na, nb) = (a * k, b * k);
    if v <= a {
        v * if v < 0.0 { 1.0 } else { k }
    } else if v >= from - b {
        to - (from - v) * if v > from { 1.0 } else { k }
    } else {
        na + (v - a) / (from - a - b).max(1e-9) * (to - na - nb)
    }
}

impl Slice {
    pub fn even(n: f64) -> Self {
        Slice { left: n, top: n, right: n, bottom: n }
    }
    pub fn scale(&mut self, k: f64) {
        (self.left, self.top, self.right, self.bottom) = (self.left * k, self.top * k, self.right * k, self.bottom * k);
    }
    /// 両側が重ならず、間が少しは残るように直す。
    pub fn fit(mut self, w: f64, h: f64) -> Self {
        let pair = |a: &mut f64, b: &mut f64, len: f64| {
            let room = (len - 1.0).max(0.0);
            (*a, *b) = (a.clamp(0.0, room), b.clamp(0.0, room));
            if *a + *b > room {
                let k = room / (*a + *b);
                (*a, *b) = ((*a * k).floor(), (*b * k).floor());
            }
        };
        pair(&mut self.left, &mut self.right, w);
        pair(&mut self.top, &mut self.bottom, h);
        self
    }
}

/// 絵を、角を保って別の大きさにして描く時の指定。単位は元の絵の画素。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nine {
    pub width: u32,
    pub height: u32,
    pub slice: Slice,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    /// 今、画面に見せている状態
    pub state: State,
    /// Noneなら、状態を持たない（枠など）
    pub states: Option<States>,
    pub slice: Option<Slice>,
    /// 素材にする時、文字を入れない（文字はゲーム側で重ねる）
    pub no_text: bool,
    /// 絵を入れる枠。中の図形の形で、入れた絵を切り抜く
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub slot: bool,
    /// 絵を入れる枠で、絵を枠の外まで見せる側。左、上、右、下
    #[serde(skip_serializing_if = "no_side")]
    pub pop: [bool; 4],
    /// 連動する部品なら、その印
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
}

fn no_side(v: &[bool; 4]) -> bool {
    !v.contains(&true)
}

impl Part {
    /// 状態`s`での見た目。通常の時と、状態を持たない時はNone。
    pub fn look(&self, s: State) -> Option<&Look> {
        let l = self.states.as_ref()?;
        match s {
            State::Normal => None,
            State::Hover => Some(&l.hover),
            State::Press => Some(&l.press),
            State::Off => Some(&l.off),
        }
    }
    pub fn look_mut(&mut self, s: State) -> Option<&mut Look> {
        let l = self.states.as_mut()?;
        match s {
            State::Normal => None,
            State::Hover => Some(&mut l.hover),
            State::Press => Some(&mut l.press),
            State::Off => Some(&mut l.off),
        }
    }
    /// 今見せている見た目
    pub fn shown(&self) -> Option<&Look> {
        self.look(self.state)
    }
    pub(crate) fn scale(&mut self, k: f64) {
        if let Some(s) = &mut self.states {
            for l in [&mut s.hover, &mut s.press, &mut s.off] {
                (l.dx, l.dy) = (l.dx * k, l.dy * k);
            }
        }
        self.slice.iter_mut().for_each(|s| s.scale(k));
        self.link.iter_mut().for_each(|l| l.scale *= k);
    }
}

impl Layer {
    pub fn part(&self) -> Option<&Part> {
        match &self.content {
            Content::Folder(f) => f.part.as_ref(),
            _ => None,
        }
    }
    pub fn part_mut(&mut self) -> Option<&mut Part> {
        match &mut self.content {
            Content::Folder(f) => f.part.as_mut(),
            _ => None,
        }
    }

    /// 9スライスの角を保ったまま、外枠`from`を`to`の大きさにする。どちらも画面座標。
    /// 図形は輪郭から作り直すので、伸ばしてもぼやけない。文字は大きさを変えずに動かす。
    /// `bounds`は、レイヤーの画面座標での外枠を求める。
    pub fn stretch(&mut self, from: Rect, to: Rect, bounds: &mut dyn FnMut(&Layer) -> Option<Rect>) {
        let Some(s) = self.part().and_then(|p| p.slice) else { return };
        let x = |v: f64| to.x0 + stretched(v - from.x0, s.left, s.right, from.width(), to.width());
        let y = |v: f64| to.y0 + stretched(v - from.y0, s.top, s.bottom, from.height(), to.height());
        self.visit_mut(&mut |l| {
            if l.is_folder() {
                return;
            }
            let Some(b) = bounds(l) else { return };
            let n = Rect::new(x(b.x0), y(b.y0), x(b.x1), y(b.y1));
            let straight = l.xf.rot == 0.0;
            let (sx, sy) = (l.xf.sx.abs().max(1e-6), l.xf.sy.abs().max(1e-6));
            match &mut l.content {
                Content::Shape(q) if straight => {
                    (q.w, q.h) = ((n.width() / sx).max(1.0), (n.height() / sy).max(1.0));
                    let (w, h) = (q.w, q.h);
                    l.xf.pin(Point::new(w / 2.0, h / 2.0), n.center());
                }
                Content::Image { nine, .. } if straight => {
                    // この絵の端から見た、角の幅。鏡に映した絵は左右が入れ替わる
                    let mut c = Slice {
                        left: (from.x0 + s.left - b.x0).max(0.0) / sx,
                        right: (b.x1 - from.x1 + s.right).max(0.0) / sx,
                        top: (from.y0 + s.top - b.y0).max(0.0) / sy,
                        bottom: (b.y1 - from.y1 + s.bottom).max(0.0) / sy,
                    };
                    if l.xf.sx < 0.0 {
                        std::mem::swap(&mut c.left, &mut c.right);
                    }
                    if l.xf.sy < 0.0 {
                        std::mem::swap(&mut c.top, &mut c.bottom);
                    }
                    let size = |v: f64| v.round().clamp(1.0, 16384.0) as u32;
                    *nine = Some(Nine { width: size(n.width() / sx), height: size(n.height() / sy), slice: c });
                    // 絵の左上（局所座標）は変わらないので、そこを合わせる
                    if let Some(now) = bounds(l) {
                        l.xf.x += n.x0 - now.x0;
                        l.xf.y += n.y0 - now.y0;
                    }
                }
                _ => {
                    let c = b.center();
                    let d = Point::new(x(c.x), y(c.y)) - c;
                    l.xf.x += d.x.round();
                    l.xf.y += d.y.round();
                }
            }
        });
    }
}

/// 9スライスの最初の幅。図形の角の丸みがちょうど入る幅にし、分からなければ端から4割にする。
pub fn suggest_slice(l: &Layer, outer: Rect) -> Slice {
    let short = outer.width().min(outer.height());
    let mut r = 0.0f64;
    let mut known = false;
    l.visit(&mut |l| {
        if let Content::Shape(s) = &l.content
            && s.kind == crate::ShapeKind::Rect
            // 外枠と同じ大きさの図形が、下地
            && s.w * l.xf.sx.abs() > outer.width() * 0.9
            && s.h * l.xf.sy.abs() > outer.height() * 0.9
        {
            known = true;
            r = r.max(s.radius.min(s.w.min(s.h) / 2.0) * l.xf.sx.abs());
        }
    });
    let n = if known { (r + short * 0.06).max(short * 0.15).max(4.0) } else { short * 0.4 };
    Slice::even(n.ceil()).fit(outer.width(), outer.height())
}

impl Document {
    pub fn is_part(&self, id: Id) -> bool {
        self.layer(id).is_some_and(|l| l.part().is_some())
    }
    /// この物が入っている、一番内側の部品。
    pub fn part_around(&self, id: Id) -> Option<Id> {
        self.ancestors(id).into_iter().rev().find(|&a| self.is_part(a))
    }

    /// 選んだものを部品にする。フォルダを1つだけ選んでいれば、それがそのまま部品になる。
    pub fn make_part(&mut self, ids: &[Id]) -> Option<Id> {
        let ids = self.top_level(ids);
        let id = match ids[..] {
            [id] if self.layer(id)?.is_folder() => id,
            _ => self.group(&ids)?,
        };
        let l = self.layer_mut(id)?;
        // 部品は中だけで重ねてから置くので、「通過」にはならない
        if l.blend == BlendMode::PassThrough {
            l.blend = BlendMode::Normal;
        }
        if let Content::Folder(Folder { part, open, .. }) = &mut l.content {
            part.get_or_insert_default();
            *open = false;
        }
        Some(id)
    }

    /// 書き出す素材の印が付いたレイヤーと、その画面。下から順に並ぶ。
    pub fn marked(&self) -> Vec<(Id, &Layer)> {
        let mut out = vec![];
        fn walk<'a>(screen: Id, list: &'a [Layer], out: &mut Vec<(Id, &'a Layer)>) {
            for l in list {
                if l.export.is_some() {
                    out.push((screen, l));
                }
                walk(screen, l.children(), out);
            }
        }
        self.screens.iter().for_each(|s| walk(s.id, &s.layers, &mut out));
        out
    }

    /// ほかの素材とも`also`とも重ならない、番号の付いたファイル名。`btn_1`からは`btn_2`を作る。
    pub(crate) fn free_export_name(&self, like: &str, from: usize, also: &[String]) -> String {
        // Windowsでは、大文字と小文字だけが違う名前は同じファイルになる
        let used: Vec<String> = self.marked().iter().filter_map(|(_, l)| l.export.as_ref()).chain(also).map(|s| s.to_lowercase()).collect();
        let stem = like.trim_end_matches(|c: char| c.is_ascii_digit());
        let stem = stem.strip_suffix('_').filter(|s| !s.is_empty() && stem.len() < like.len()).unwrap_or(like);
        (from..).map(|n| format!("{stem}_{n}")).find(|n| !used.contains(&n.to_lowercase())).expect("番号は尽きない")
    }
    fn name_taken(&self, name: &str, also: &[String]) -> bool {
        self.marked().iter().filter_map(|(_, l)| l.export.as_ref()).chain(also).any(|s| s.to_lowercase() == name.to_lowercase())
    }
    /// 空いていれば`name`のまま、使われていれば番号を付ける。
    pub(crate) fn keep_or_free_name(&self, name: &str, also: &[String]) -> String {
        if self.name_taken(name, also) { self.free_export_name(name, 2, also) } else { name.to_owned() }
    }
    /// 素材の名前を付ける。ほかの素材と同じなら番号を足し、付けた名前を返す。空なら印を外す。
    pub fn set_export_name(&mut self, id: Id, name: &str) -> Option<String> {
        self.layer_mut(id)?.export = None;
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let name = self.keep_or_free_name(name, &[]);
        self.layer_mut(id)?.export = Some(name.clone());
        Some(name)
    }
    /// 印を付ける時の、最初のファイル名。
    pub fn suggest_export_name(&self, l: &Layer) -> String {
        // 英数字の名前が付いていれば、それを使う。ゲームの側では、日本語のファイル名を扱えないことがある
        let asset = if let Content::Image { asset, .. } = &l.content { self.assets.get(asset).map(|a| a.name.as_str()) } else { None };
        let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_- ".contains(c));
        if let Some(n) = [Some(l.name.as_str()), asset].into_iter().flatten().map(|n| n.rsplit_once('.').map_or(n, |n| n.0).trim()).find(|n| plain(n)) {
            return self.keep_or_free_name(&n.replace(' ', "_"), &[]);
        }
        let like = match (&l.content, l.part()) {
            (_, Some(p)) if p.states.is_some() => "btn",
            (_, Some(_)) => "part",
            (Content::Text(_), _) => "text",
            _ => "image",
        };
        self.free_export_name(like, 1, &[])
    }
}
