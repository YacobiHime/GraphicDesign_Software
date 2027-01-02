//! 文字を並べて輪郭にする。座標は下向きがプラス。

use std::{collections::HashMap, ops::Range};

use gd_core::{
    Align, Bender, Color, Mark, Text, boned,
    kurbo::{Affine, BezPath, Line as Segment, ParamCurveNearest as _, Point, Rect, Shape as _, Vec2},
};
use rustybuzz::{
    Direction, Face, UnicodeBuffer,
    ttf_parser::{GlyphId, OutlineBuilder},
};
use unicode_segmentation::UnicodeSegmentation;

use crate::fonts::{Fonts, Loaded};

/// 仮想ボディの上端から並び線まで。書体ごとの差で行がずれないよう、固定にする
const ASCENT: f64 = 0.88;
/// 本文に対する、ルビの大きさ
const RUBY: f64 = 0.5;
/// ルビを付けた時に空ける、行の間隔（本文の大きさの何倍か）
const RUBY_PITCH: f64 = 1.55;
/// ルビが隣の文字の上へはみ出してよい幅
const HANG: f64 = 0.25;

/// 1文字分（合字や縦中横は、まとめて1つ）の形。
pub struct Piece {
    /// 元の文字列での範囲。ルビは、付いている相手の範囲
    pub range: Range<usize>,
    pub path: BezPath,
    /// 線で組む文字の、線の1本ずつ。続けて並べると`path`になる
    pub parts: Vec<BezPath>,
    /// その文字だけの色
    pub color: Option<Color>,
}

pub struct Layout {
    pub outline: BezPath,
    /// `outline`を文字ごとに分けた物
    pub pieces: Vec<Piece>,
    bender: Option<Bender>,
    /// 文字の箱（縁取りは含まない）
    pub bounds: Rect,
    pub lines: Vec<Line>,
    pub vertical: bool,
    /// 指定の書体がPCになく、別の書体で代えた
    pub substituted: bool,
}

pub struct Line {
    /// 元の文字列での範囲（改行は含まない）
    pub range: Range<usize>,
    /// 横書きは行の上端のy、縦書きは列の右端のx
    pub pos: f64,
    /// 行の高さ（列の幅）
    pub size: f64,
    /// 文字の境目と、行に沿った位置。最初と最後を含む
    pub stops: Vec<(usize, f64)>,
}

impl Line {
    fn at(&self, byte: usize) -> f64 {
        self.stops.iter().rev().find(|s| s.0 <= byte).or(self.stops.first()).map_or(0.0, |s| s.1)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Horizontal,
    /// 縦書きで正立
    Upright,
    /// 縦書きで横倒し（英単語など）
    Rotated,
    /// 縦中横（2桁までの数字など）
    Combined,
}

struct Run {
    range: Range<usize>,
    font: usize,
    mode: Mode,
}

/// 縦書きで正立させる文字か。約物は、縦書き用の字形へ書体が置き換える。
fn upright(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x2010..=0x2027 | 0x2030..=0x205E | 0x2460..=0x24FF | 0x2500..=0x27BF | 0x2E80..)
}

fn itemize(fonts: &Fonts, weight: u16, vertical: bool, line: &str, faces: &mut Vec<Loaded>, seen: &mut HashMap<char, usize>) -> Vec<Run> {
    let mut runs: Vec<Run> = vec![];
    let mut push = |range: Range<usize>, font: usize, mode: Mode| match runs.last_mut() {
        Some(r) if r.font == font && r.mode == mode && mode != Mode::Combined => r.range.end = range.end,
        _ => runs.push(Run { range, font, mode }),
    };
    let mut skip_to = 0;
    for (i, g) in line.grapheme_indices(true) {
        if i < skip_to {
            continue;
        }
        let c = g.chars().next().unwrap_or(' ');
        let font = *seen.entry(c).or_insert_with(|| {
            if c.is_whitespace() || faces[0].has(c) {
                return 0;
            }
            match fonts.substitute(c, weight) {
                None => 0,
                Some(l) => faces.iter().position(|f| f.key == l.key).unwrap_or_else(|| {
                    faces.push(l);
                    faces.len() - 1
                }),
            }
        });
        let mut end = i + g.len();
        let mode = if !vertical {
            Mode::Horizontal
        } else if let Some(n) = combined(line, i) {
            end = i + n;
            skip_to = end;
            Mode::Combined
        } else if upright(c) {
            Mode::Upright
        } else {
            Mode::Rotated
        };
        push(i..end, font, mode);
    }
    runs
}

/// `i`から始まる縦中横の長さ。1〜2桁の数字と、2つ並んだ!?だけを対象にする。
fn combined(line: &str, i: usize) -> Option<usize> {
    let b = line.as_bytes();
    let run = |f: fn(u8) -> bool| {
        if !f(b[i]) || (i > 0 && f(b[i - 1])) {
            return 0;
        }
        b[i..].iter().take_while(|&&c| f(c)).count()
    };
    let near_ascii = |n: usize| (i > 0 && b[i - 1].is_ascii_alphanumeric()) || b.get(i + n).is_some_and(|c| c.is_ascii_alphanumeric());
    match (run(|c| c.is_ascii_digit()), run(|c| matches!(c, b'!' | b'?'))) {
        (n @ 1..=2, _) if !near_ascii(n) => Some(n),
        (_, n @ 1..=2) if !near_ascii(n) => Some(n),
        _ => None,
    }
}

struct Pen<'a> {
    path: &'a mut BezPath,
    m: Affine,
}
impl Pen<'_> {
    fn p(&self, x: f32, y: f32) -> Point {
        self.m * Point::new(x as f64, y as f64)
    }
}
impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.p(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.p(x, y));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.path.quad_to(self.p(a, b), self.p(x, y));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.path.curve_to(self.p(a, b), self.p(c, d), self.p(x, y));
    }
    fn close(&mut self) {
        self.path.close_path();
    }
}

/// 線の太さが、字の大きさのこれより太ければ、骨組みを取らない
const HEAVY: f64 = 0.115;

/// 字の大きさに対する、おおよその線の太さ。
fn thickness(l: &Loaded) -> f64 {
    let Some(face) = l.face() else { return 0.0 };
    let Some(g) = ['の', 'o', 'H'].into_iter().find_map(|c| face.glyph_index(c)) else { return 0.0 };
    let mut path = BezPath::new();
    face.outline_glyph(g, &mut Pen { path: &mut path, m: Affine::scale(1.0 / face.units_per_em() as f64) });
    let around = path.perimeter(1e-3);
    if around > 0.0 { 2.0 * path.area().abs() / around } else { 0.0 }
}

struct Glyph {
    id: GlyphId,
    /// 文字列での開始位置（runの中）
    cluster: usize,
    advance: f64,
    /// 書体の単位での置き場所（上向きがプラス）
    offset: Vec2,
}

fn shape(face: &Face, text: &str, vertical: bool) -> Vec<Glyph> {
    let mut b = UnicodeBuffer::new();
    b.push_str(text);
    b.guess_segment_properties();
    b.set_direction(if vertical { Direction::TopToBottom } else { Direction::LeftToRight });
    let out = rustybuzz::shape(face, &[], b);
    out.glyph_infos()
        .iter()
        .zip(out.glyph_positions())
        .map(|(i, p)| Glyph {
            id: GlyphId(i.glyph_id as u16),
            cluster: i.cluster as usize,
            advance: if vertical { -p.y_advance as f64 } else { p.x_advance as f64 },
            offset: Vec2::new(p.x_offset as f64, p.y_offset as f64),
        })
        .collect()
}

/// 切り離せない文字のまとまり。
struct Unit {
    range: Range<usize>,
    /// 行に沿った位置は、まとまりの始まりから数える
    path: BezPath,
    /// 中にある文字の、終わりの境目
    marks: Vec<usize>,
    advance: f64,
    /// ルビに合わせて、前と後ろに空ける幅
    room: [f64; 2],
}

/// 1文字分の、大きさ・位置・向きを変える。`across`は`units`と同じ。返すのは、その文字の箱。
fn restyle(u: &mut Unit, m: &Mark, vertical: bool, size: f64, across: f64) -> Rect {
    let base = across + ASCENT * size;
    let long = u.advance * m.size;
    // 横書きは字の下の線を、縦書きは列の中心を動かさずに大きさを変える
    let (fixed, r) = if vertical {
        let half = size * m.size / 2.0;
        (Vec2::new(across, 0.0), Rect::new(across - half, 0.0, across + half, long))
    } else {
        (Vec2::new(0.0, base), Rect::new(0.0, base - ASCENT * size * m.size, long, base + (1.0 - ASCENT) * size * m.size))
    };
    let turn = Affine::translate(Vec2::new(m.dx, m.dy) * size) * Affine::rotate_about(m.rot.to_radians(), r.center());
    u.path.apply_affine(turn * Affine::translate(fixed) * Affine::scale(m.size) * Affine::translate(-fixed));
    u.advance = long;
    turn.transform_rect_bbox(r)
}

/// 文字をまとまりごとに組む。`across`は、横書きなら仮想ボディの上端、縦書きなら列の中心。
fn units(faces: &[Option<Face>], runs: &[Run], line: &str, start: usize, size: f64, across: f64) -> Vec<Unit> {
    let mut out = vec![];
    for run in runs {
        let Some(face) = &faces[run.font] else { continue };
        let k = size / face.units_per_em() as f64;
        let text = &line[run.range.clone()];
        let glyphs = shape(face, text, run.mode == Mode::Upright);
        let start = start + run.range.start;
        // 書体の座標（上向き）を、行の始まりに置く変換
        let flip = Affine::scale_non_uniform(k, -k);
        let base = match run.mode {
            Mode::Horizontal => Affine::translate((0.0, across + ASCENT * size)) * flip,
            Mode::Upright => Affine::translate((across, 0.0)) * flip,
            // 欧文の高さの中ほどを、列の中心に合わせて右へ倒す
            Mode::Rotated => Affine::translate((across - 0.36 * size, 0.0)) * Affine::rotate(std::f64::consts::FRAC_PI_2) * flip,
            Mode::Combined => {
                let w: f64 = glyphs.iter().map(|g| g.advance * k).sum();
                let fit = (size / w.max(1e-6)).min(1.0);
                Affine::translate((across - w * fit / 2.0, ASCENT * size)) * Affine::scale_non_uniform(fit, 1.0) * flip
            }
        };
        if run.mode == Mode::Combined {
            // 縦中横は、まとめて1文字分
            let (mut path, mut pen) = (BezPath::new(), 0.0);
            for g in &glyphs {
                face.outline_glyph(g.id, &mut Pen { path: &mut path, m: base * Affine::translate((pen, 0.0)) * Affine::translate(g.offset) });
                pen += g.advance;
            }
            out.push(Unit { range: start..start + text.len(), path, marks: vec![start + text.len()], advance: size, room: [0.0; 2] });
            continue;
        }
        for same in glyphs.chunk_by(|a, b| a.cluster == b.cluster) {
            let cluster = same[0].cluster;
            let end = glyphs.iter().map(|g| g.cluster).filter(|&c| c > cluster).min().unwrap_or(text.len());
            let (mut path, mut pen) = (BezPath::new(), 0.0);
            for g in same {
                let at = if run.mode == Mode::Horizontal { (pen, 0.0) } else { (0.0, pen) };
                face.outline_glyph(g.id, &mut Pen { path: &mut path, m: Affine::translate(at) * base * Affine::translate(g.offset) });
                pen += g.advance * k;
            }
            let marks = text[cluster..end].grapheme_indices(true).map(|(j, g)| start + cluster + j + g.len()).collect();
            out.push(Unit { range: start + cluster..start + end, path, marks, advance: pen, room: [0.0; 2] });
        }
    }
    out
}

/// 行に付けるルビ。
struct Above {
    units: Vec<Unit>,
    /// 付ける相手の、行の中での順番
    over: Range<usize>,
    /// 相手の始まりより前へはみ出す幅
    hang: f64,
}

/// ルビと本文の長さを合わせる。短いルビは均等に割り付け、長いルビは隣へ少しはみ出させ、
/// それでも足りなければ本文の方を広げる。
fn fit(line: &str, start: usize, body: &mut [Unit], list: &mut [Above], gap: f64, size: f64) {
    let taken: Vec<Range<usize>> = list.iter().map(|r| r.over.clone()).collect();
    for r in list {
        let over = r.over.clone();
        let base = body[over.clone()].iter().map(|u| u.advance).sum::<f64>() + gap * (over.len() - 1) as f64;
        let ruby: f64 = r.units.iter().map(|u| u.advance).sum();
        // 端に1、間に2の割合で空ける
        let spread = |list: &mut [Unit], extra: f64| {
            let e = extra / (list.len() * 2) as f64;
            list.iter_mut().for_each(|u| u.room = [e, e]);
        };
        if ruby <= base {
            // 英数字は、間を空けずにまとめて中央へ置く
            if r.units.iter().any(|u| u.range.len() == 1 || u.marks.len() > 1) {
                let e = (base - ruby) / 2.0;
                if let Some(u) = r.units.first_mut() {
                    u.room[0] = e;
                }
            } else {
                spread(&mut r.units, base - ruby);
            }
            continue;
        }
        // 隣が漢字か、別のルビが付いた文字なら、はみ出さない
        let room = |i: Option<usize>| {
            let Some(u) = i.and_then(|i| body.get(i).map(|u| (i, u))) else { return HANG * size };
            let c = line[u.1.range.start - start..].chars().next().unwrap_or(' ');
            if taken.iter().any(|t| t.contains(&u.0)) || matches!(c as u32, 0x3400..=0x9fff | 0xf900..=0xfaff | 0x20000..) { 0.0 } else { HANG * size }
        };
        let (a, b) = (room(over.start.checked_sub(1)), room(Some(over.end)));
        let more = ruby - base;
        let mut left = (more / 2.0).min(a);
        let right = (more - left).min(b);
        left = (more - right).min(a);
        r.hang = left;
        spread(&mut body[over], (more - left - right).max(0.0));
    }
}

pub fn layout(fonts: &Fonts, t: &Text) -> Layout {
    // 線で組む文字は、細い字ほど骨組みがきれいに取れる
    let weight = if t.bones.is_some() { 100 } else { t.weight };
    let (primary, substituted) = match fonts.primary(&t.font, weight) {
        // 一番細い物でも太い書体は、線がつぶれて骨組みが取れない。細いゴシック体から取る
        (Some(l), s) if t.bones.is_some() && thickness(&l) > HEAVY => (fonts.slender(weight, |l| thickness(l) <= HEAVY).or(Some(l)), s),
        other => other,
    };
    let (lh, gap, small) = (t.size * t.line_height, t.spacing * t.size, t.size * RUBY);
    let mut out = Layout { outline: BezPath::new(), pieces: vec![], bender: None, bounds: Rect::ZERO, lines: vec![], vertical: t.vertical, substituted };
    let mut faces: Vec<Loaded> = primary.into_iter().collect();
    let mut seen = HashMap::new();

    let mut start = 0;
    let sources: Vec<(usize, &str)> = t
        .text
        .split('\n')
        .map(|l| {
            let s = start;
            start += l.len() + 1;
            (s, l)
        })
        .collect();
    let mut read = |line: &str| if faces.is_empty() { vec![] } else { itemize(fonts, weight, t.vertical, line, &mut faces, &mut seen) };
    let runs: Vec<Vec<Run>> = sources.iter().map(|(_, l)| read(l)).collect();
    let ruby_runs: Vec<Vec<Run>> = t.ruby.iter().map(|r| read(&r.text)).collect();
    let parsed: Vec<Option<Face>> = faces.iter().map(Loaded::face).collect();
    let along = |v: f64| Affine::translate(if t.vertical { (0.0, v) } else { (v, 0.0) });

    let mut at = 0.0;
    for (n, ((start, line), runs)) in sources.iter().zip(runs).enumerate() {
        // ルビのある行だけ、前の行との間を空ける
        let ruby = t.ruby.iter().any(|r| r.start >= *start && r.start < start + line.len());
        if n > 0 {
            at += if ruby { lh.max(t.size * RUBY_PITCH) } else { lh };
        }
        // 横書きは行の上端のy、縦書きは列の右端のx
        let pos = if t.vertical { -at } else { at };
        let (body_at, ruby_at) =
            if t.vertical { (pos - lh / 2.0, pos - lh / 2.0 + (t.size + small) / 2.0) } else { (pos + (lh - t.size) / 2.0, pos + (lh - t.size) / 2.0 - small) };
        let mut body = units(&parsed, &runs, line, *start, t.size, body_at);
        let looks: Vec<(Mark, Option<Rect>)> = body
            .iter_mut()
            .map(|u| {
                let m = t.mark_at(u.range.start);
                let own = m.size != 1.0 || m.dx != 0.0 || m.dy != 0.0 || m.rot != 0.0;
                (m, own.then(|| restyle(u, &m, t.vertical, t.size, body_at)))
            })
            .collect();
        let mut above: Vec<Above> = (t.ruby.iter().zip(&ruby_runs))
            .filter_map(|(r, runs)| {
                let from = body.iter().position(|u| u.range.start == r.start)?;
                let len = body[from..].iter().take_while(|u| u.range.end <= r.end).count();
                let units = units(&parsed, runs, &r.text, 0, small, ruby_at);
                (len > 0 && !units.is_empty()).then_some(Above { units, over: from..from + len, hang: 0.0 })
            })
            .collect();
        fit(line, *start, &mut body, &mut above, gap, t.size);

        let mut pieces: Vec<Piece> = vec![];
        let mut more: Option<Rect> = None;
        let mut stops = vec![(*start, 0.0)];
        let mut starts = vec![];
        let (mut pen, mut wide) = (0.0f64, [0.0f64; 2]);
        for (u, (mark, own)) in body.iter_mut().zip(looks) {
            starts.push(pen);
            let at = along(pen + u.room[0]);
            u.path.apply_affine(at);
            pieces.push(Piece { range: u.range.clone(), path: std::mem::take(&mut u.path), parts: vec![], color: mark.color });
            if let Some(r) = own.map(|r| at.transform_rect_bbox(r)) {
                more = Some(more.map_or(r, |m| m.union(r)));
            }
            let all = u.room[0] + u.advance + u.room[1];
            // 合字は、含まれる文字の数で等分する
            for (j, e) in u.marks.iter().enumerate() {
                stops.push((*e, pen + all * (j + 1) as f64 / u.marks.len() as f64));
            }
            pen += all + gap;
            if let Some(s) = stops.last_mut() {
                s.1 = pen;
            }
        }
        // 行末の字間は、そろえの計算に入れない
        let length = if stops.len() > 1 { pen - gap } else { 0.0 };
        for r in &mut above {
            let range = body[r.over.start].range.start..body[r.over.end - 1].range.end;
            let mut pen = starts[r.over.start] - r.hang;
            wide[0] = wide[0].min(pen);
            for u in &mut r.units {
                u.path.apply_affine(along(pen + u.room[0]));
                pieces.push(Piece { range: range.clone(), path: std::mem::take(&mut u.path), parts: vec![], color: None });
                pen += u.room[0] + u.advance + u.room[1];
            }
            wide[1] = wide[1].max(pen - length);
        }
        let shift = match t.align {
            Align::Start => 0.0,
            Align::Center => -length / 2.0,
            Align::End => -length,
        };
        if let Some(s) = stops.last_mut() {
            s.1 = length;
        }
        stops.iter_mut().for_each(|s| s.1 += shift);
        pieces.iter_mut().for_each(|p| p.path.apply_affine(along(shift)));
        out.pieces.extend(pieces);
        let (a, b) = (shift + wide[0], shift + length + wide[1]);
        let r = if t.vertical { Rect::new(pos - lh, a, pos, b) } else { Rect::new(a, pos, b, pos + lh) };
        let r = match (above.is_empty(), t.vertical) {
            (true, _) => r,
            (_, true) => Rect { x1: r.x1.max(ruby_at + small / 2.0), ..r },
            (_, false) => Rect { y0: r.y0.min(ruby_at), ..r },
        };
        let r = more.map_or(r, |m| r.union(along(shift).transform_rect_bbox(m)));
        out.bounds = if n == 0 { r } else { out.bounds.union(r) };
        out.lines.push(Line { range: *start..start + line.len(), pos, size: lh, stops });
    }
    out.pieces.retain(|p| !p.path.elements().is_empty());
    out.bender = t.bend.over(out.bounds, t.vertical);
    if let Some(b) = out.bender {
        out.pieces.iter_mut().for_each(|p| p.path = b.path(&p.path, t.size * 0.0015));
        out.bounds = b.rect(out.bounds);
    }
    if let Some(b) = &t.bones {
        // 曲げた後に組むので、曲げた文字でも線の太さはそろう
        let all = boned(&out.pieces.iter().map(|p| &p.path).collect::<Vec<_>>(), t.size, b);
        for (p, parts) in out.pieces.iter_mut().zip(all).filter(|(_, l)| !l.is_empty()) {
            p.path = parts.iter().flat_map(|p| p.elements().iter().copied()).collect();
            p.parts = parts;
        }
    }
    out.outline = out.pieces.iter().flat_map(|p| p.path.elements().iter().copied()).collect();
    out
}

impl Layout {
    pub fn line_of(&self, byte: usize) -> usize {
        self.lines.iter().rposition(|l| l.range.start <= byte).unwrap_or(0)
    }

    /// 文字の境目を示す線。横書きは縦線、縦書きは横線。曲げた文字では、一緒に傾く。
    pub fn caret(&self, byte: usize) -> Segment {
        let l = &self.lines[self.line_of(byte)];
        self.edge(l, l.at(byte))
    }
    /// 行`l`の、位置`p`を横切る線。
    fn edge(&self, l: &Line, p: f64) -> Segment {
        let s = if self.vertical { Segment::new((l.pos, p), (l.pos - l.size, p)) } else { Segment::new((p, l.pos), (p, l.pos + l.size)) };
        self.bender.map_or(s, |b| Segment::new(b.at(s.p0), b.at(s.p1)))
    }

    /// 色を変えた文字と、残りの形。色を変えた文字がなければNone。
    pub fn tints(&self) -> Option<(BezPath, Vec<(Color, BezPath)>)> {
        self.pieces.iter().any(|p| p.color.is_some()).then(|| {
            let (mut rest, mut own) = (BezPath::new(), Vec::<(Color, BezPath)>::new());
            for p in &self.pieces {
                let to = match p.color {
                    None => &mut rest,
                    Some(c) => {
                        let i = own.iter().position(|o| o.0 == c).unwrap_or_else(|| {
                            own.push((c, BezPath::new()));
                            own.len() - 1
                        });
                        &mut own[i].1
                    }
                };
                to.extend(p.path.elements().iter().copied());
            }
            (rest, own)
        })
    }

    /// 押した場所に一番近い、文字の境目。
    pub fn hit(&self, p: Point) -> usize {
        if self.bender.is_some() {
            // 文字の中を押した時は、その文字の、近い方の端
            for l in &self.lines {
                for w in l.stops.windows(2) {
                    let (a, b) = (self.edge(l, w[0].1), self.edge(l, w[1].1));
                    let q = [a.p0, b.p0, b.p1, a.p1];
                    let side = |i: usize| (q[(i + 1) % 4] - q[i]).cross(p - q[i]);
                    if (0..4).all(|i| side(i) >= 0.0) || (0..4).all(|i| side(i) <= 0.0) {
                        return if a.nearest(p, 0.01).distance_sq <= b.nearest(p, 0.01).distance_sq { w[0].0 } else { w[1].0 };
                    }
                }
            }
            // 外を押した時は、文字の境目の線に近い所
            let all = self.lines.iter().flat_map(|l| l.stops.iter().map(move |s| (s.0, self.edge(l, s.1))));
            return all.map(|(i, e)| (i, e.nearest(p, 0.01).distance_sq)).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |a| a.0);
        }
        let (along, across) = if self.vertical { (p.y, -p.x) } else { (p.x, p.y) };
        // 行の間は、ルビのある次の行に入れる
        let n = self.lines.iter().position(|l| across < l.pos.abs() + l.size).unwrap_or(self.lines.len() - 1);
        self.nearest(n, along)
    }
    fn nearest(&self, line: usize, along: f64) -> usize {
        self.lines[line].stops.iter().min_by(|a, b| (a.1 - along).abs().total_cmp(&(b.1 - along).abs())).map_or(0, |s| s.0)
    }

    /// 隣の文字の境目。
    pub fn step(&self, byte: usize, forward: bool) -> usize {
        let mut all = self.lines.iter().flat_map(|l| l.stops.iter().map(|s| s.0));
        if forward { all.find(|&b| b > byte).unwrap_or(byte) } else { all.take_while(|&b| b < byte).last().unwrap_or(byte) }
    }
    /// 隣の行の、同じくらいの位置。
    pub fn step_line(&self, byte: usize, forward: bool) -> usize {
        let n = self.line_of(byte);
        let along = self.lines[n].at(byte);
        match if forward { n.checked_add(1).filter(|&m| m < self.lines.len()) } else { n.checked_sub(1) } {
            Some(m) => self.nearest(m, along),
            None if forward => self.lines[n].range.end,
            None => self.lines[n].range.start,
        }
    }
    pub fn line_range(&self, byte: usize) -> Range<usize> {
        self.lines[self.line_of(byte)].range.clone()
    }

    /// 選んだ範囲を示す四角。順に、行の始まり側の上・終わり側の上・終わり側の下・始まり側の下。
    /// 縦書きでは、右を上とみなす。曲げた文字では、細かく分けて曲がりに沿わせる。
    pub fn selection(&self, range: Range<usize>) -> Vec<[Point; 4]> {
        let mut out = vec![];
        for l in self.lines.iter().filter(|l| l.range.start <= range.end && l.range.end >= range.start) {
            let (a, b) = (l.at(range.start.max(l.range.start)), l.at(range.end.min(l.range.end)));
            let n = if self.bender.is_some() { ((b - a) / l.size * 6.0).ceil().clamp(1.0, 200.0) as usize } else { 1 };
            let edges: Vec<Segment> = (0..=n).map(|i| self.edge(l, a + (b - a) * i as f64 / n as f64)).collect();
            out.extend(edges.windows(2).map(|w| [w[0].p0, w[1].p0, w[1].p1, w[0].p1]));
        }
        out
    }
}
