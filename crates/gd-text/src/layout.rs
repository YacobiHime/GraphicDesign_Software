//! 文字を並べて輪郭にする。座標は下向きがプラス。

use std::{collections::HashMap, ops::Range};

use gd_core::{
    Align, Text,
    kurbo::{Affine, BezPath, Line as Segment, Point, Rect, Vec2},
};
use rustybuzz::{
    Direction, Face, UnicodeBuffer,
    ttf_parser::{GlyphId, OutlineBuilder},
};
use unicode_segmentation::UnicodeSegmentation;

use crate::fonts::{Fonts, Loaded};

/// 仮想ボディの上端から並び線まで。書体ごとの差で行がずれないよう、固定にする
const ASCENT: f64 = 0.88;

pub struct Layout {
    pub outline: BezPath,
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

fn itemize(fonts: &Fonts, t: &Text, line: &str, faces: &mut Vec<Loaded>, seen: &mut HashMap<char, usize>) -> Vec<Run> {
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
            match fonts.substitute(c, t.weight) {
                None => 0,
                Some(l) => faces.iter().position(|f| f.key == l.key).unwrap_or_else(|| {
                    faces.push(l);
                    faces.len() - 1
                }),
            }
        });
        let mut end = i + g.len();
        let mode = if !t.vertical {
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

pub fn layout(fonts: &Fonts, t: &Text) -> Layout {
    let (primary, substituted) = fonts.primary(&t.font, t.weight);
    let lh = t.size * t.line_height;
    let mut out = Layout { outline: BezPath::new(), bounds: Rect::ZERO, lines: vec![], vertical: t.vertical, substituted };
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
    let runs: Vec<Vec<Run>> = sources.iter().map(|(_, l)| if faces.is_empty() { vec![] } else { itemize(fonts, t, l, &mut faces, &mut seen) }).collect();
    let parsed: Vec<Option<Face>> = faces.iter().map(Loaded::face).collect();

    for (n, ((start, line), runs)) in sources.iter().zip(runs).enumerate() {
        // 横書きは行の上端のy、縦書きは列の右端のx
        let pos = if t.vertical { -(n as f64) * lh } else { n as f64 * lh };
        let mut path = BezPath::new();
        let mut stops = vec![(*start, 0.0)];
        let mut pen = 0.0;
        for run in runs {
            let Some(face) = &parsed[run.font] else { continue };
            let k = t.size / face.units_per_em() as f64;
            let text = &line[run.range.clone()];
            let glyphs = shape(face, text, run.mode == Mode::Upright);
            // 行に沿って`pen`進んだ所に、書体の座標（上向き）を置く変換
            let center = pos - lh / 2.0;
            let flip = Affine::scale_non_uniform(k, -k);
            let base = match run.mode {
                Mode::Horizontal => Affine::translate((0.0, pos + (lh - t.size) / 2.0 + ASCENT * t.size)) * flip,
                Mode::Upright => Affine::translate((center, 0.0)) * flip,
                // 欧文の高さの中ほどを、列の中心に合わせて右へ倒す
                Mode::Rotated => Affine::translate((center - 0.36 * t.size, 0.0)) * Affine::rotate(std::f64::consts::FRAC_PI_2) * flip,
                Mode::Combined => {
                    let w: f64 = glyphs.iter().map(|g| g.advance * k).sum();
                    let fit = (t.size / w.max(1e-6)).min(1.0);
                    Affine::translate((center - w * fit / 2.0, ASCENT * t.size)) * Affine::scale_non_uniform(fit, 1.0) * flip
                }
            };
            let mut inner = 0.0;
            let mut i = 0;
            while i < glyphs.len() {
                let cluster = glyphs[i].cluster;
                let end = glyphs[i..].iter().map(|g| g.cluster).find(|&c| c != cluster).unwrap_or(text.len());
                let from = pen;
                while i < glyphs.len() && glyphs[i].cluster == cluster {
                    let g = &glyphs[i];
                    let m = match run.mode {
                        Mode::Horizontal => Affine::translate((pen, 0.0)) * base * Affine::translate(g.offset),
                        Mode::Upright | Mode::Rotated => Affine::translate((0.0, pen)) * base * Affine::translate(g.offset),
                        Mode::Combined => Affine::translate((0.0, pen)) * base * Affine::translate((inner, 0.0)) * Affine::translate(g.offset),
                    };
                    face.outline_glyph(g.id, &mut Pen { path: &mut path, m });
                    if run.mode == Mode::Combined {
                        inner += g.advance
                    } else {
                        pen += g.advance * k
                    }
                    i += 1;
                }
                if run.mode == Mode::Combined {
                    // 縦中横は、まとめて1文字分
                    if i < glyphs.len() {
                        continue;
                    }
                    pen += t.size;
                    stops.push((start + run.range.end, pen));
                } else {
                    // 合字は、含まれる文字の数で等分する
                    let marks: Vec<usize> = text[cluster..end].grapheme_indices(true).map(|(j, g)| cluster + j + g.len()).collect();
                    for (j, e) in marks.iter().enumerate() {
                        stops.push((start + run.range.start + e, from + (pen - from) * (j + 1) as f64 / marks.len() as f64));
                    }
                }
                pen += t.spacing * t.size;
                if let Some(s) = stops.last_mut() {
                    s.1 = pen;
                }
            }
        }
        // 行末の字間は、そろえの計算に入れない
        let length = if stops.len() > 1 { pen - t.spacing * t.size } else { 0.0 };
        let shift = match t.align {
            Align::Start => 0.0,
            Align::Center => -length / 2.0,
            Align::End => -length,
        };
        if let Some(s) = stops.last_mut() {
            s.1 = length;
        }
        stops.iter_mut().for_each(|s| s.1 += shift);
        path.apply_affine(Affine::translate(if t.vertical { (0.0, shift) } else { (shift, 0.0) }));
        out.outline.extend(path);
        let (a, b) = (shift, shift + length);
        let r = if t.vertical { Rect::new(pos - lh, a, pos, b) } else { Rect::new(a, pos, b, pos + lh) };
        out.bounds = if n == 0 { r } else { out.bounds.union(r) };
        out.lines.push(Line { range: *start..start + line.len(), pos, size: lh, stops });
    }
    out
}

impl Layout {
    pub fn line_of(&self, byte: usize) -> usize {
        self.lines.iter().rposition(|l| l.range.start <= byte).unwrap_or(0)
    }

    /// 文字の境目を示す線。横書きは縦線、縦書きは横線。
    pub fn caret(&self, byte: usize) -> Segment {
        let l = &self.lines[self.line_of(byte)];
        let p = l.at(byte);
        if self.vertical { Segment::new((l.pos, p), (l.pos - l.size, p)) } else { Segment::new((p, l.pos), (p, l.pos + l.size)) }
    }

    /// 押した場所に一番近い、文字の境目。
    pub fn hit(&self, p: Point) -> usize {
        let (along, across) = if self.vertical { (p.y, -p.x) } else { (p.x, p.y) };
        let n = (across / self.lines[0].size.max(1e-6)).floor().clamp(0.0, (self.lines.len() - 1) as f64) as usize;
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

    /// 選んだ範囲を示す四角。
    pub fn selection(&self, range: Range<usize>) -> Vec<Rect> {
        self.lines
            .iter()
            .filter(|l| l.range.start <= range.end && l.range.end >= range.start)
            .map(|l| {
                let (a, b) = (l.at(range.start.max(l.range.start)), l.at(range.end.min(l.range.end)));
                if self.vertical { Rect::new(l.pos - l.size, a, l.pos, b) } else { Rect::new(a, l.pos, b, l.pos + l.size) }
            })
            .collect()
    }
}
