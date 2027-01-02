//! 拡大してもぼやけないSVG。
//!
//! 文字と図形は線のまま、縁取り・影・色合いはSVGの同じ機能で表す。文字は形にするので、書体のないPCでも同じに見える。
//! 絵、ブラシで描いた線、消した形に縁取りを付けた物は、画像として中に入れる。

use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    sync::Arc,
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use gd_core::{
    BlendMode, Color, Content, Corner, Document, Effects, Facets, Fill, Id, Layer, Part, Rough, RoughKind, Shade,
    kurbo::{Affine, BezPath, PathEl, Point, Rect},
};
use gd_io::Result;
use gd_render::{Patch, Renderer, Tone, shift};
use gd_text::Fonts;
use rayon::prelude::*;

use crate::bake::{Baker, Spot};

pub struct Svg {
    pub text: String,
    /// そのままでは表せなかった物。使う人に伝える
    pub notes: Vec<String>,
}

/// 画面1つをSVGにする。
pub fn svg(doc: &Document, screen: usize, fonts: &Arc<Fonts>) -> Result<Svg> {
    // 効果は、重ねると同じ見た目になる絵に置き換える
    let ready = crate::bake::plain(doc, screen, fonts);
    let settled = Renderer::new(fonts.clone()).settle(&ready, screen);
    let finished = settled.is_some();
    let doc = settled.as_ref().unwrap_or(&ready);
    let s = &doc.screens[screen];
    let mut out = draw(doc, &s.layers, [0, 0, s.width as i32, s.height as i32], s.background, fonts)?;
    if let Some(p) = s.print {
        // 印刷する物は、ほかのソフトでも同じ大きさの紙になるように、mmで書く
        let len = |v: u32| (p.mm(v as f64) * 100.0).round() / 100.0;
        let (from, to) = (format!("width=\"{}\" height=\"{}\" viewBox", s.width, s.height), format!("width=\"{}mm\" height=\"{}mm\" viewBox", len(s.width), len(s.height)));
        out.text = out.text.replacen(&from, &to, 1);
    }
    if finished {
        out.notes.push("効果（色味や光）は、画像にして重ねました。その所は、拡大するとぼやけます".into());
    }
    Ok(out)
}

/// 素材1つを、`rect`の範囲のSVGにする。
pub(crate) fn item(doc: &Document, id: Id, l: Layer, rect: [i32; 4], fonts: &Arc<Fonts>) -> Result<Svg> {
    let Some(n) = doc.place(id).and_then(|p| doc.screens.iter().position(|s| s.id == p.screen)) else { return draw(doc, &[l], rect, None, fonts) };
    let (mut any, mut popped) = (false, None);
    l.visit(&mut |l| any |= l.finish().is_some());
    l.visit(&mut |l| {
        if l.part().is_some_and(|p| p.pop.contains(&true)) {
            popped = Some(());
        }
    });
    if popped.is_some() {
        let mut work = doc.clone();
        work.screens[n].layers = vec![l.clone()];
        let work = gd_render::pop_out(&work).unwrap_or(work);
        return draw(&work, &work.screens[n].layers, rect, None, fonts);
    }
    if !any {
        return draw(doc, &[l], rect, None, fonts);
    }
    let mut work = doc.clone();
    let s = &mut work.screens[n];
    (s.background, s.layers) = (None, vec![l]);
    let work = Renderer::new(fonts.clone()).settle(&work, n).unwrap_or(work);
    draw(&work, &work.screens[n].layers, rect, None, fonts)
}

/// `rect`の範囲を切り取って、SVGにする。
pub(crate) fn draw(doc: &Document, list: &[Layer], rect: [i32; 4], background: Option<Color>, fonts: &Arc<Fonts>) -> Result<Svg> {
    // 絵の圧縮が一番重いので、先にまとめて並列に済ませる
    let mut ids = HashSet::new();
    let mut find = |l: &Layer| {
        if let Content::Image { asset, .. } = l.content
            && image_as_is(l)
        {
            ids.insert(asset);
        }
    };
    list.iter().for_each(|l| walk_visible(l, &mut find));
    let ready = ids
        .into_par_iter()
        .filter_map(|id| doc.assets.get(&id).filter(|a| a.width > 0 && a.height > 0).map(|a| Ok((id, png(a.width, a.height, &a.pixels)?))))
        .collect::<Result<_>>()?;
    let mut w = Writer { b: Baker::new(doc, fonts), doc, view: rect, defs: String::new(), used: HashSet::new(), ready, pictures: HashMap::new(), notes: vec![] };
    let mut body = String::new();
    let [x, y, x1, y1] = rect;
    let (width, height) = (x1 - x, y1 - y);
    if let Some(c) = background {
        let _ = writeln!(body, r#"<rect x="{x}" y="{y}" width="{width}" height="{height}"{}/>"#, paint("fill", c.0.map(|v| v as f32 / 255.0)));
    }
    w.list(&mut body, list)?;
    let defs = if w.defs.is_empty() { String::new() } else { format!("<defs>\n{}</defs>\n", w.defs) };
    let text = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}\" height=\"{height}\" viewBox=\"{x} {y} {width} {height}\">\n{defs}{body}</svg>\n"
    );
    Ok(Svg { text, notes: w.notes })
}

/// 焼かずに、元の絵のまま入れられるか。
fn image_as_is(l: &Layer) -> bool {
    !l.effects.has_edge() && l.effects.blur <= 0.0 && matches!(l.content, Content::Image { nine: None, .. })
}
fn walk_visible(l: &Layer, f: &mut impl FnMut(&Layer)) {
    if l.visible {
        f(l);
        l.children().iter().for_each(|c| walk_visible(c, f));
    }
}

struct Writer<'a> {
    b: Baker,
    doc: &'a Document,
    view: [i32; 4],
    defs: String,
    /// 使ったid
    used: HashSet<String>,
    /// 圧縮し終えた絵
    ready: HashMap<Id, String>,
    /// 置いた絵。何度使っても、中に入れるのは1回だけ
    pictures: HashMap<Id, String>,
    notes: Vec<String>,
}

/// 輪郭の切り方と、輪郭の1が何画素になるか。
fn cutting(l: &Layer) -> (Rough, f64) {
    let none = Rough { kind: RoughKind::Print, ..Default::default() };
    (l.effects.rough.unwrap_or(none), l.xf.affine().determinant().abs().sqrt())
}

/// 小数の桁を抑えた数。
fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
fn matrix(m: Affine) -> String {
    format!("matrix({})", m.as_coeffs().map(|v| format!("{v:.6}")).map(|s| s.trim_end_matches('0').trim_end_matches('.').to_owned()).join(" "))
}
fn path(p: &BezPath) -> String {
    let mut out = String::new();
    let at = |p: Point| format!("{} {}", num(p.x), num(p.y));
    for e in p.elements() {
        out += &match *e {
            PathEl::MoveTo(a) => format!("M{}", at(a)),
            PathEl::LineTo(a) => format!("L{}", at(a)),
            PathEl::QuadTo(a, b) => format!("Q{} {}", at(a), at(b)),
            PathEl::CurveTo(a, b, c) => format!("C{} {} {}", at(a), at(b), at(c)),
            PathEl::ClosePath => "Z".into(),
        };
    }
    out
}
fn hex(c: [f32; 4]) -> String {
    let [r, g, b] = [c[0], c[1], c[2]].map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}
/// `fill="#…"`の形。透けていれば、その濃さも付ける。
fn paint(name: &str, c: [f32; 4]) -> String {
    let more = if c[3] < 1.0 { format!(r#" {name}-opacity="{}""#, num(c[3] as f64)) } else { String::new() };
    format!(r#" {name}="{}"{more}"#, hex(c))
}
fn unit(c: Color) -> [f32; 4] {
    c.0.map(|v| v as f32 / 255.0)
}
fn png(w: u32, h: u32, px: &[u8]) -> Result<String> {
    Ok(format!("data:image/png;base64,{}", BASE64_STANDARD.encode(gd_io::png(w, h, px, false)?)))
}
fn image(s: &Spot, px: &[u8]) -> Result<String> {
    let (w, h) = s.size();
    Ok(format!(r#"<image x="{}" y="{}" width="{w}" height="{h}" xlink:href="{}"/>"#, s.rect[0], s.rect[1], png(w, h, px)?))
}

/// SVGの合成モード。同じ物がなければ、近い物とfalseを返す。
fn blend(m: BlendMode) -> (&'static str, bool) {
    use BlendMode::*;
    match m {
        PassThrough | Normal => ("normal", true),
        Darken => ("darken", true),
        Multiply => ("multiply", true),
        ColorBurn => ("color-burn", true),
        Lighten => ("lighten", true),
        Screen => ("screen", true),
        ColorDodge => ("color-dodge", true),
        Overlay => ("overlay", true),
        SoftLight => ("soft-light", true),
        HardLight => ("hard-light", true),
        Difference => ("difference", true),
        Exclusion => ("exclusion", true),
        Hue => ("hue", true),
        Saturation => ("saturation", true),
        Color => ("color", true),
        Luminosity => ("luminosity", true),
        LinearBurn => ("multiply", false),
        DarkerColor => ("darken", false),
        LinearDodge => ("screen", false),
        LighterColor => ("lighten", false),
        VividLight | LinearLight | PinLight | HardMix => ("hard-light", false),
        Subtract => ("difference", false),
        Divide => ("color-dodge", false),
    }
}

impl Writer<'_> {
    fn note(&mut self, s: &str) {
        if !self.notes.iter().any(|n| n == s) {
            self.notes.push(s.into());
        }
    }
    /// 重ならないid。`base`は、SVGで使える文字に直す。
    fn id(&mut self, base: &str) -> String {
        let mut s: String = base.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).take(40).collect();
        if !s.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            s.insert(0, '_');
        }
        let mut one = s.clone();
        let mut n = 2;
        while !self.used.insert(one.clone()) {
            one = format!("{s}-{n}");
            n += 1;
        }
        one
    }

    fn list(&mut self, out: &mut String, list: &[Layer]) -> Result<()> {
        let mut rest = list;
        while let Some((base, more)) = rest.split_first() {
            // 下地のないクリッピングは、ふつうに描く
            let clips = if base.clip { 0 } else { more.iter().take_while(|l| l.clip).count() };
            let (on, next) = more.split_at(clips);
            rest = next;
            // 下地が隠れていれば、切り抜いた物も見えない
            if !base.visible {
                continue;
            }
            let on: Vec<&Layer> = on.iter().filter(|l| l.visible).collect();
            if on.is_empty() {
                self.layer(out, base, true)?;
                continue;
            }
            let Some(shape) = self.silhouette(base)? else { continue };
            let (r, id) = (self.around(base), self.id("clip"));
            let _ = writeln!(self.defs, r#"<mask id="{id}" maskUnits="userSpaceOnUse"{}>{shape}</mask>"#, area(r));
            let _ = writeln!(out, "<g{}>", self.look(base, true));
            self.layer(out, base, false)?;
            let _ = writeln!(out, r#"<g mask="url(#{id})">"#);
            on.into_iter().try_for_each(|l| self.layer(out, l, true))?;
            out.push_str("</g>\n</g>\n");
        }
        Ok(())
    }

    /// 不透明度と合成モード。
    fn look(&mut self, l: &Layer, alone: bool) -> String {
        let mut s = String::new();
        let o = l.opacity * l.fill;
        if o < 1.0 {
            let _ = write!(s, r#" opacity="{}""#, num(o));
        }
        let (name, same) = blend(l.blend);
        if !same {
            self.note("SVGにない合成モード（陰影や発光など）は、近いもの（乗算やスクリーンなど）に置き換えました");
        }
        let mut style = vec![];
        if name != "normal" {
            style.push(format!("mix-blend-mode:{name}"));
        }
        let mixes = |l: &Layer| {
            let mut any = false;
            l.children().iter().for_each(|c| c.visit(&mut |c| any |= blend(c.blend).0 != "normal"));
            any
        };
        if alone || (l.is_folder() && (l.blend != BlendMode::PassThrough || l.part().is_some()) && mixes(l)) {
            style.push("isolation:isolate".into());
        }
        if !style.is_empty() {
            let _ = write!(s, r#" style="{}""#, style.join(";"));
        }
        s
    }

    /// `outer`なら、不透明度と合成モードも付ける。
    fn layer(&mut self, out: &mut String, l: &Layer, outer: bool) -> Result<()> {
        let fx = &l.effects;
        let (edge, name) = (fx.has_edge(), self.doc.layer_name(l));
        // かすれや傷は、細かすぎて線では表せない
        let worn = fx.rough.is_some_and(|r| r.wears());
        if worn {
            let s = "かすれや傷を付けた物は、画像にして入れました。その所は、拡大するとぼやけます";
            if !self.notes.iter().any(|n| n == s) {
                self.notes.push(s.into());
            }
        }
        let as_is = match &l.content {
            // 絵を並べた柄は、画像のまま入れる
            Content::Text(t) => !worn && !(edge && l.mask.is_some()) && t.fill.asset().is_none(),
            Content::Shape(s) => !worn && !(edge && (l.mask.is_some() || s.fill == Fill::None)) && s.fill.asset().is_none(),
            Content::Image { .. } => image_as_is(l),
            Content::Paint { .. } => !edge,
            // 絵の端までぴったり塗ったフォルダは、SVGのぼかしだと端が透けてしまう
            Content::Folder(_) => !edge && fx.blur <= 0.0,
            // 先に絵に置き換えてある
            Content::Finish(_) => return Ok(()),
        };
        let mut attr = if outer { self.look(l, false) } else { String::new() };
        let mut inner = String::new();
        if !as_is {
            let far = self.far();
            let Some(s) = self.b.bake(l, far) else { return Ok(()) };
            inner = image(&s, &s.pixels)?;
        } else {
            let mut tones = vec![];
            let own = Tone::of(&fx.adjust, &fx.curves);
            let (rough, scale) = cutting(l);
            match &l.content {
                Content::Text(t) => {
                    let o = self.b.r.layout(l.id, t);
                    let p = fx.facets.as_ref().map(|f| gd_render::text_patches(&o, f, &rough, scale)).unwrap_or_default();
                    self.lines(&mut inner, &o.outline, o.tints(), p, o.bounds, &t.fill, l, own.as_ref());
                    self.inside(&mut inner, l)?;
                }
                Content::Shape(s) => {
                    let p = fx.facets.as_ref().map(|f| gd_render::shape_patches(&s.outline(), f, &rough, scale)).unwrap_or_default();
                    self.lines(&mut inner, &s.outline(), None, p, s.rect(), &s.fill, l, own.as_ref());
                    self.inside(&mut inner, l)?;
                }
                Content::Image { asset, .. } => {
                    tones.extend(own);
                    inner = self.picture(*asset, l)?;
                }
                Content::Paint { .. } => {
                    tones.extend(own);
                    let bare = Layer { xf: Default::default(), effects: Effects::default(), mask: None, ..l.clone() };
                    let all = [i32::MIN / 4, i32::MIN / 4, i32::MAX / 4, i32::MAX / 4];
                    if let Some(s) = self.b.bake(&bare, all) {
                        let m = l.xf.affine();
                        inner = if m == Affine::IDENTITY { image(&s, &s.pixels)? } else { format!(r#"<g transform="{}">{}</g>"#, matrix(m), image(&s, &s.pixels)?) };
                    }
                }
                Content::Finish(_) => {}
                Content::Folder(_) => {
                    self.list(&mut inner, l.children())?;
                    let look = l.part().and_then(Part::shown);
                    tones.extend(own.into_iter().chain(look.and_then(|k| Tone::of(&k.adjust, &Default::default()))));
                    let d = shift(l);
                    if d != [0, 0] {
                        inner = format!("<g transform=\"translate({} {})\">\n{inner}</g>\n", d[0], d[1]);
                    }
                    if let Some(k) = look.filter(|k| k.opacity < 1.0) {
                        inner = format!("<g opacity=\"{}\">\n{inner}</g>\n", num(k.opacity));
                    }
                }
            }
            if inner.is_empty() {
                return Ok(());
            }
            if !tones.is_empty() || fx.blur > 0.05 {
                let r = self.around(l);
                let id = self.filter(&tones, fx.blur, 1.0, r);
                let _ = write!(attr, r#" filter="url(#{id})""#);
            }
            if l.mask.is_some() {
                let r = self.around(l);
                let Some(seen) = self.b.seen(l, r) else { return Ok(()) };
                let s = Spot { rect: r, pixels: vec![] };
                let gray: Vec<u8> = seen.into_iter().flat_map(|v| [v, v, v, 255]).collect();
                let id = self.id("mask");
                let _ = writeln!(self.defs, r#"<mask id="{id}" maskUnits="userSpaceOnUse"{}>{}</mask>"#, area(r), image(&s, &gray)?);
                // 影や調整の後で隠すので、外側に付ける
                let _ = write!(attr, r#" mask="url(#{id})""#);
            }
        }
        let id = self.id(&name);
        let gap = if inner.ends_with('\n') { "\n" } else { "" };
        let _ = writeln!(out, r#"<g id="{id}"{attr}>{gap}{inner}</g>"#);
        Ok(())
    }

    /// 見える範囲の外側まで含めた、描く所の限り。
    fn far(&self) -> [i32; 4] {
        let [x0, y0, x1, y1] = self.view;
        let (w, h) = (x1 - x0, y1 - y0);
        [x0 - w, y0 - h, x1 + w, y1 + h]
    }
    /// マスクやぼかしを掛ける範囲。
    fn around(&mut self, l: &Layer) -> [i32; 4] {
        let far = self.far();
        let r = self.b.reach(self.doc, l).map_or(Rect::ZERO, |r| r.expand());
        let d = shift(l);
        let r = [r.x0 as i32 + d[0].min(0), r.y0 as i32 + d[1].min(0), r.x1 as i32 + d[0].max(0), r.y1 as i32 + d[1].max(0)];
        crate::bake::meet(r, far).unwrap_or([far[0], far[1], far[0] + 1, far[1] + 1])
    }

    fn picture(&mut self, asset: Id, l: &Layer) -> Result<String> {
        let Some(a) = self.doc.assets.get(&asset).filter(|a| a.width > 0 && a.height > 0) else { return Ok(String::new()) };
        let id = match self.pictures.get(&asset) {
            Some(id) => id.clone(),
            None => {
                let id = self.id("picture");
                let Some(data) = self.ready.remove(&asset) else { return Ok(String::new()) };
                let _ = writeln!(self.defs, r#"<image id="{id}" x="{}" y="{}" width="{}" height="{}" xlink:href="{data}"/>"#, a.origin[0], a.origin[1], a.width, a.height);
                self.pictures.insert(asset, id.clone());
                id
            }
        };
        let x = &l.xf;
        // 拡大も回転もしていない絵は、にじまないよう画素の位置に合わせる
        let m = if x.rot == 0.0 && x.sx == 1.0 && x.sy == 1.0 { Affine::translate((x.x.round(), x.y.round())) } else { x.affine() };
        Ok(format!(r##"<use xlink:href="#{id}" transform="{}"/>"##, matrix(m)))
    }

    /// 文字と図形。影・光彩・縁取り・中身の順に、下から並べる。
    #[allow(clippy::too_many_arguments)]
    fn lines(
        &mut self,
        out: &mut String,
        outline: &BezPath,
        tints: Option<(BezPath, Vec<(Color, BezPath)>)>,
        patches: Vec<Patch>,
        local: Rect,
        fill: &Fill,
        l: &Layer,
        tone: Option<&Tone>,
    ) {
        if outline.elements().is_empty() {
            return;
        }
        let (fx, m) = (&l.effects, l.xf.affine());
        let (rough, scale) = cutting(l);
        let d = path(&(m * rough.cut(outline, scale)));
        let grown = |width: f64, corner: Corner, c: [f32; 4]| {
            if width <= 0.0 {
                return paint("fill", c);
            }
            let join = if corner == Corner::Round { "round" } else { "miter" };
            // 透けた色は、中と線が重なった所だけ濃くならないよう、全体に掛ける
            let solid = [c[0], c[1], c[2], 1.0];
            let fade = if c[3] < 1.0 { format!(r#" opacity="{}""#, num(c[3] as f64)) } else { String::new() };
            format!(r#"{}{} stroke-width="{}" stroke-linejoin="{join}"{fade}"#, paint("fill", solid), paint("stroke", solid), num(width * 2.0))
        };
        let steps: Vec<f64> = fx
            .strokes
            .iter()
            .scan(0.0, |sum, s| {
                *sum += s.width.max(0.0);
                Some(*sum)
            })
            .collect();
        let (all, corner) = (steps.last().copied().unwrap_or(0.0), fx.strokes.last().map_or(Corner::Round, |s| s.corner));
        if let Some(s) = fx.shadow {
            let [r, g, b, a] = unit(s.color);
            let mut one = format!(r#"<path d="{d}"{}/>"#, grown(all, corner, [r, g, b, 1.0]));
            if s.blur > 0.1 {
                let r = self.around(l);
                let id = self.filter(&[], s.blur, 1.0, r);
                one = format!(r#"<g filter="url(#{id})">{one}</g>"#);
            }
            let _ = writeln!(out, r#"<g transform="translate({} {})" opacity="{}">{one}</g>"#, num(s.dx), num(s.dy), num(a as f64 * s.opacity));
        }
        if let Some(g) = fx.glow {
            let [r, gr, b, a] = unit(g.color);
            let area = self.around(l);
            let id = self.filter(&[], g.blur, 2.0, area);
            let _ = writeln!(out, r#"<g filter="url(#{id})" opacity="{}"><path d="{d}"{}/></g>"#, num(a as f64), grown(all, corner, [r, gr, b, 1.0]));
        }
        for (s, &w) in fx.strokes.iter().zip(&steps).rev().filter(|(s, _)| s.width > 0.0) {
            let _ = writeln!(out, r#"<path d="{d}"{}/>"#, grown(w, s.corner, unit(s.color)));
        }
        let toned = |c: [f32; 4]| {
            tone.map_or(c, |t| {
                let [r, g, b] = t.apply([c[0], c[1], c[2]]);
                [r, g, b, c[3]]
            })
        };
        // 色を変えた文字は、残りの文字と分けて塗る
        let (d, own) = match tints {
            None => (d, String::new()),
            Some((rest, list)) => {
                let own: Vec<String> = list.into_iter().map(|(c, p)| format!("<path d=\"{}\"{}/>\n", path(&(m * rough.cut(&p, scale))), paint("fill", toned(unit(c))))).collect();
                (path(&(m * rough.cut(&rest, scale))), own.concat())
            }
        };
        out.push_str(&own);
        let fill = match *fill {
            _ if d.is_empty() => return,
            Fill::None => return,
            Fill::Solid(c) => paint("fill", toned(unit(c))),
            Fill::Gradient { angle, round, .. } => {
                let id = self.id("fill");
                let mid = local.center();
                let kind = if round {
                    let m = m * Affine::translate(mid.to_vec2()) * Affine::scale_non_uniform((local.width() / 2.0).max(1e-6), (local.height() / 2.0).max(1e-6));
                    let _ = write!(self.defs, r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="{}">"#, matrix(m));
                    "radialGradient"
                } else {
                    let (s, c) = angle.to_radians().sin_cos();
                    let len = (local.width() * s.abs() + local.height() * c.abs()).max(1e-6);
                    let half = Point::new(-s * len / 2.0, c * len / 2.0).to_vec2();
                    let (p, q) = (mid - half, mid + half);
                    let _ = write!(
                        self.defs,
                        r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}" gradientTransform="{}">"#,
                        num(p.x),
                        num(p.y),
                        num(q.x),
                        num(q.y),
                        matrix(m)
                    );
                    "linearGradient"
                };
                // 色合いを変えると途中の色が直線では表せないので、細かく区切る
                let n = if tone.is_some() { 16 } else { 1 };
                let stops = fill.stops();
                let mut put = |t: f32, c: [f32; 4]| {
                    let _ = write!(self.defs, r#"<stop offset="{}"{}/>"#, num(t as f64), paint("stop", toned(c)).replace(r#" stop=""#, r#" stop-color=""#));
                };
                put(stops[0].0, unit(stops[0].1));
                for w in stops.windows(2) {
                    let ((t0, a), (t1, b)) = ((w[0].0, unit(w[0].1)), (w[1].0, unit(w[1].1)));
                    for i in 1..=n {
                        let t = i as f32 / n as f32;
                        put(t0 + (t1 - t0) * t, std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t));
                    }
                }
                let _ = writeln!(self.defs, "</{kind}>");
                format!(r#" fill="url(#{id})""#)
            }
            Fill::Pattern { tile, a, b, size, angle } => {
                let id = self.id("pattern");
                let (w, h) = (size.max(0.5), size.max(0.5) * tile.ratio());
                let _ = write!(
                    self.defs,
                    r#"<pattern id="{id}" patternUnits="userSpaceOnUse" width="{}" height="{}" patternTransform="{}">"#,
                    num(w),
                    num(h),
                    matrix(m * Affine::rotate(angle.to_radians()))
                );
                if b.0[3] > 0 {
                    let _ = write!(self.defs, r#"<rect width="{}" height="{}"{}/>"#, num(w), num(h), paint("fill", toned(unit(b))));
                }
                let back = |c: Color| Color(toned(unit(c)).map(|v| (v * 255.0 + 0.5) as u8));
                // 紙や布のむらは、線では表せないので絵にして並べる
                match gd_render::tile_picture(tile, back(a), Color([0; 4]), (w * 2.0).ceil().clamp(16.0, 1024.0) as u32).and_then(|(pw, ph, px)| png(pw, ph, &px).ok()) {
                    Some(data) => {
                        let _ = writeln!(self.defs, r#"<image width="{}" height="{}" preserveAspectRatio="none" href="{data}"/></pattern>"#, num(w), num(h));
                    }
                    None => {
                        let _ = writeln!(self.defs, r#"<path d="{}"{}/></pattern>"#, path(&gd_render::tile_path(tile, w)), paint("fill", toned(unit(a))));
                    }
                }
                format!(r#" fill="url(#{id})""#)
            }
        };
        let _ = writeln!(out, r#"<path d="{d}"{fill}/>"#);
        if let Some(f) = &fx.facets {
            self.facets(out, patches, f, m, &toned);
        }
    }

    /// 面ごとの色。文字の形で切り抜いて重ねる。
    fn facets(&mut self, out: &mut String, patches: Vec<Patch>, f: &Facets, m: Affine, toned: &dyn Fn([f32; 4]) -> [f32; 4]) {
        for p in patches {
            let id = self.id("facet");
            let _ = writeln!(self.defs, r#"<clipPath id="{id}"><path d="{}"/></clipPath>"#, path(&(m * p.clip)));
            let _ = write!(out, r#"<g clip-path="url(#{id})">"#);
            for face in p.faces {
                let d = path(&(m * face.path));
                let color = toned(unit(face.color));
                match face.shade {
                    Shade::Lift(w) if f.shade > 0.0 => {
                        for (g, a) in f.lift(w * m.determinant().abs().sqrt()) {
                            let _ = write!(out, r##"<path d="{d}" fill="#000" stroke="#000" stroke-width="{}" stroke-linejoin="round" opacity="{}"/>"##, num(g * 2.0), num(a));
                        }
                        let _ = write!(out, r#"<path d="{d}"{}/>"#, paint("fill", color));
                    }
                    Shade::Crease(l) if f.shade > 0.0 => {
                        let (a, b) = (m * l[0], m * l[1]);
                        let id = self.id("crease");
                        let k = 1.0 - f.shade.clamp(0.0, 1.0) as f32 * 0.6;
                        let c = unit(face.color);
                        let dark = toned([c[0] * k, c[1] * k, c[2] * k, c[3]]);
                        let stop = |c: [f32; 4]| paint("stop", c).replace(r#" stop=""#, r#" stop-color=""#);
                        let _ = writeln!(
                            self.defs,
                            r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}"><stop offset="0"{}/><stop offset="1"{}/></linearGradient>"#,
                            num(a.x),
                            num(a.y),
                            num(b.x),
                            num(b.y),
                            stop(dark),
                            stop(color)
                        );
                        let _ = write!(out, r#"<path d="{d}" fill="url(#{id})"/>"#);
                    }
                    _ => {
                        let _ = write!(out, r#"<path d="{d}"{}/>"#, paint("fill", color));
                    }
                }
            }
            out.push_str("</g>\n");
        }
    }

    /// 塗りの上に重なる影と明暗だけを、画像にして重ねる。
    fn inside(&mut self, out: &mut String, l: &Layer) -> Result<()> {
        if !l.effects.has_inside() {
            return Ok(());
        }
        let mut l = l.clone();
        l.fill_mut().into_iter().for_each(|f| *f = Fill::None);
        if let Content::Text(t) = &mut l.content {
            t.marks.iter_mut().for_each(|m| m.color = None);
        }
        l.effects = Effects { inner: l.effects.inner, bevel: l.effects.bevel, rim: l.effects.rim, inline: l.effects.inline, rough: l.effects.rough, ..Default::default() };
        let far = self.far();
        if let Some(s) = self.b.bake(&l, far) {
            let _ = writeln!(out, "{}", image(&s, &s.pixels)?);
        }
        Ok(())
    }

    /// 色合い、ぼかし、濃さの順に掛ける。
    fn filter(&mut self, tones: &[Tone], blur: f64, gain: f64, r: [i32; 4]) -> String {
        let id = self.id("effect");
        let _ = write!(self.defs, r#"<filter id="{id}" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB"{}>"#, area(r));
        for t in tones {
            let (m, add) = t.matrix();
            let rows = m.map(|r| format!("{} {} {} 0 {}", num(r[0] as f64), num(r[1] as f64), num(r[2] as f64), num(add as f64))).join(" ");
            let _ = write!(self.defs, r#"<feColorMatrix type="matrix" values="{rows} 0 0 0 1 0"/>"#);
            if let Some(s) = t.steps() {
                self.defs.push_str("<feComponentTransfer>");
                for (c, s) in ["R", "G", "B"].iter().zip(s) {
                    let list: Vec<String> = (0..=32).map(|i| num(s[i * (s.len() - 1) / 32] as f64)).collect();
                    let _ = write!(self.defs, r#"<feFunc{c} type="table" tableValues="{}"/>"#, list.join(" "));
                }
                self.defs.push_str("</feComponentTransfer>");
            }
        }
        if blur > 0.0 {
            let _ = write!(self.defs, r#"<feGaussianBlur stdDeviation="{}"/>"#, num(blur / 2.0));
        }
        if gain != 1.0 {
            let _ = write!(self.defs, r#"<feComponentTransfer><feFuncA type="linear" slope="{}"/></feComponentTransfer>"#, num(gain));
        }
        self.defs.push_str("</filter>\n");
        id
    }

    /// 見えている形を、白で塗った物。クリッピングに使う。
    fn silhouette(&mut self, l: &Layer) -> Result<Option<String>> {
        let fx = &l.effects;
        let plain = fx.shadow.is_none() && fx.glow.is_none() && fx.blur <= 0.0 && l.mask.is_none() && !fx.rough.is_some_and(|r| r.wears());
        let white = Fill::Solid(Color::WHITE);
        let mut out = String::new();
        let bare = |l: &Layer| {
            let mut l = l.clone();
            l.effects.strokes.iter_mut().for_each(|s| s.color = Color::WHITE);
            l
        };
        match &l.content {
            Content::Text(t) if plain && t.fill.is_solid() => {
                let o = self.b.r.layout(l.id, t);
                self.lines(&mut out, &o.outline, None, vec![], o.bounds, &white, &bare(l), None);
            }
            Content::Shape(s) if plain && s.fill.is_solid() => self.lines(&mut out, &s.outline(), None, vec![], s.rect(), &white, &bare(l), None),
            _ => {
                let far = self.far();
                let Some(s) = self.b.bake(l, far) else { return Ok(None) };
                let px: Vec<u8> = s.pixels.chunks_exact(4).flat_map(|p| [255, 255, 255, p[3]]).collect();
                out = image(&s, &px)?;
            }
        }
        Ok((!out.is_empty()).then_some(out))
    }
}

fn area([x0, y0, x1, y1]: [i32; 4]) -> String {
    format!(r#" x="{x0}" y="{y0}" width="{}" height="{}""#, x1 - x0, y1 - y0)
}
