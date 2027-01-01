//! 置いた絵の一部を透明にする。線だけを残すやり方と、背景を抜くやり方がある。
//!
//! 元の画素は残しておき、いつでもやり直せるようにする。

use std::sync::Arc;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{Asset, Color};

/// どこを透明にするか。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Cut {
    /// 紙を透明にして、線だけを残す
    Line {
        /// これより薄い所は、紙の汚れとみなして消す（%）
        faint: f64,
        /// 線をどれだけ濃くするか（%）
        strong: f64,
        /// 線の色。Noneは元の色のまま
        color: Option<Color>,
        /// 紙の影や黄ばみのむらを、場所ごとに取り除く
        even: bool,
    },
    /// 背景を抜く
    Back {
        /// 背景の色。透明な色なら、まわりは抜かずに`spots`だけを抜く
        color: Color,
        /// 背景の色との違いを、どこまで許すか（%）
        limit: f64,
        /// 絵に囲まれた所も、全部抜く。しない時は、絵の外側から続いている所だけを抜く
        all: bool,
        /// ほかに抜く所。そこから続く、近い色の所を抜く
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        spots: Vec<Spot>,
    },
}

/// クリックして消した所。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    /// 押した画素。描き直してレイヤーの範囲が変わると、絵の外を指すこともある
    pub at: [i32; 2],
    /// 押した時の色。描き直して別の物が来ていたら、そこは消さない
    pub color: [u8; 3],
}

/// 絵に掛けた切り抜き方と、掛ける前の画素。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cutout {
    pub how: Cut,
    /// 透明にする前の画素。大きさは同じ
    #[serde(skip)]
    pub raw: Arc<Vec<u8>>,
}
impl PartialEq for Cutout {
    fn eq(&self, o: &Self) -> bool {
        self.how == o.how && Arc::ptr_eq(&self.raw, &o.raw)
    }
}

/// 絵の縁を見て決めた、背景の抜き方。
pub struct Guess {
    pub how: Cut,
    /// 縁がほぼ1色で、背景を抜けばよさそうな絵か
    pub plain: bool,
    /// 縁がもう透明か
    pub clear: bool,
}

impl Asset {
    /// 透明にする前の画素。
    pub fn raw(&self) -> &Arc<Vec<u8>> {
        let a = self.flat();
        a.cut.as_ref().map_or(&a.pixels, |c| &c.raw)
    }
    /// 透明にするやり方を変えた物。Noneなら元の絵に戻す。
    pub fn with_cut(&self, how: Option<Cut>) -> Asset {
        if let Some(w) = &self.warp {
            return w.flat.with_cut(how).bent(Some(w.field.clone()));
        }
        let raw = self.raw().clone();
        let mut a = Asset { pixels: raw.clone(), cut: None, ..self.clone() };
        if let Some(how) = how
            && a.width > 0
            && a.height > 0
        {
            a.pixels = Arc::new(how.run(a.width, a.height, &raw));
            a.cut = Some(Cutout { how, raw });
        }
        a
    }
    /// 元の絵が描き直された時に、同じやり方で透明にし直した物。
    pub fn renew(&self, width: u32, height: u32, pixels: Arc<Vec<u8>>) -> Asset {
        let a = self.flat();
        let new = Asset { width, height, pixels, cut: None, ..a.clone() }.with_cut(a.cut.as_ref().map(|c| c.how.clone()));
        let size = |new: u32, old: u32| new.max(1) as f64 / old.max(1) as f64;
        let field = self.field().map(|f| if (width, height) == (a.width, a.height) { f.clone() } else { Arc::new(f.scaled(size(width, a.width), size(height, a.height))) });
        if field.is_some() { new.bent(field) } else { new }
    }
    /// 元の絵の画素`x`、`y`を押した印。
    pub fn spot(&self, x: u32, y: u32) -> Spot {
        let i = (y as usize * self.flat().width as usize + x as usize) * 4;
        let c = &self.raw()[i..i + 3];
        Spot { at: [x as i32, y as i32], color: [c[0], c[1], c[2]] }
    }
    /// クリックして消した所のうち、今は別の色が描いてあるので、消していない所の数。
    pub fn kept_spots(&self) -> usize {
        let Some(Cut::Back { limit, spots, .. }) = self.flat().cut.as_ref().map(|c| &c.how) else { return 0 };
        let look = self.look();
        spots.iter().filter(|s| look.inside(s).is_some_and(|i| look.get(i)[3] > 0) && look.find(s, *limit).is_none()).count()
    }
    fn look(&self) -> Look<'_> {
        Look::new(self.flat().width, self.flat().height, self.raw())
    }
    pub fn guess_line(&self) -> Cut {
        self.look().line()
    }
    pub fn guess_back(&self) -> Guess {
        self.look().back()
    }
}

impl Cut {
    /// 絵の左上が動いた時に、消した所の印を合わせる。
    pub fn shift(&mut self, x: i32, y: i32) {
        if let Cut::Back { spots, .. } = self {
            spots.iter_mut().for_each(|s| s.at = [s.at[0].saturating_add(x), s.at[1].saturating_add(y)]);
        }
    }
    fn run(&self, w: u32, h: u32, px: &[u8]) -> Vec<u8> {
        let look = Look::new(w, h, px);
        match self {
            Cut::Line { faint, strong, color, even } => look.cut_line(*faint as f32 / 100.0, *strong as f32 / 100.0, *color, *even),
            Cut::Back { color, limit, all, spots } => look.cut_back(*color, *limit, *all, spots),
        }
    }
}

type Rgb = [f32; 3];

/// 紙の明るさ。場所ごとに違ってもよい。
struct Paper {
    /// 1つの区画の大きさ。0なら、全体で1色
    step: f32,
    cols: usize,
    cells: Vec<Rgb>,
}
impl Paper {
    fn at(&self, x: usize, y: usize) -> Rgb {
        if self.step == 0.0 {
            return self.cells[0];
        }
        let rows = self.cells.len() / self.cols;
        let split = |v: usize, n: usize| {
            let f = ((v as f32 + 0.5) / self.step - 0.5).clamp(0.0, (n - 1) as f32);
            let i = (f as usize).min(n.saturating_sub(2));
            (i, (i + 1).min(n - 1), f - i as f32)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (split(x, self.cols), split(y, rows));
        let c = |x: usize, y: usize| self.cells[y * self.cols + x];
        let (a, b, d, e) = (c(x0, y0), c(x1, y0), c(x0, y1), c(x1, y1));
        std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (d[i] * (1.0 - fx) + e[i] * fx) * fy)
    }
}

struct Look<'a> {
    w: usize,
    h: usize,
    px: &'a [u8],
}

fn light(c: Rgb) -> f32 {
    c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114
}
/// 割合`p`の所にある値。
fn percentile(hist: &[u32], p: f64) -> usize {
    let total: u64 = hist.iter().map(|&v| v as u64).sum();
    let mut left = (total as f64 * p) as u64;
    hist.iter()
        .position(|&v| {
            let here = v as u64;
            let hit = left < here;
            left = left.saturating_sub(here);
            hit
        })
        .unwrap_or(hist.len() - 1)
}

impl<'a> Look<'a> {
    fn new(w: u32, h: u32, px: &'a [u8]) -> Self {
        assert!(w > 0 && h > 0 && px.len() == w as usize * h as usize * 4);
        Look { w: w as usize, h: h as usize, px }
    }
    fn get(&self, i: usize) -> [u8; 4] {
        self.px[i * 4..i * 4 + 4].try_into().expect("4つずつ")
    }
    /// 白い紙に置いた時の色。0から1。
    fn on_white(&self, i: usize) -> Rgb {
        let c = self.get(i);
        let a = c[3] as f32 / 255.0;
        std::array::from_fn(|k| c[k] as f32 / 255.0 * a + 1.0 - a)
    }
    /// 全体から、まんべんなく選んだ画素。
    fn sample(&self, x: std::ops::Range<usize>, y: std::ops::Range<usize>, about: usize) -> impl Iterator<Item = (usize, usize)> {
        let step = (((x.len() * y.len()) as f64 / about as f64).sqrt() as usize).max(1);
        y.step_by(step).flat_map(move |y| x.clone().step_by(step).map(move |x| (x, y)))
    }

    // ---- 線

    /// 紙の色。明るい方で一番多い色とする。
    fn paper(&self) -> Rgb {
        let mut hist = [(0u32, [0f32; 3]); 256];
        let mut total = 0;
        for (x, y) in self.sample(0..self.w, 0..self.h, 400_000) {
            let c = self.on_white(y * self.w + x);
            let h = &mut hist[(light(c) * 255.0) as usize];
            h.0 += 1;
            (0..3).for_each(|k| h.1[k] += c[k]);
            total += 1;
        }
        // 細かいざらつきで山が割れないように、隣の明るさと合わせて数える
        let near = |i: usize| hist[i.saturating_sub(2)..(i + 3).min(256)].iter().fold((0u32, [0f32; 3]), |a, b| (a.0 + b.0, std::array::from_fn(|k| a.1[k] + b.1[k])));
        let best = (110..256).map(near).max_by_key(|v| v.0).expect("空ではない");
        if best.0 * 20 < total { [1.0; 3] } else { best.1.map(|v| (v / best.0 as f32).max(0.05)) }
    }
    /// 場所ごとの紙の色。
    fn uneven(&self) -> Paper {
        let whole = self.paper();
        let step = (self.w.max(self.h) as f32 / 40.0).max(8.0);
        let (cols, rows) = ((self.w as f32 / step).ceil() as usize, (self.h as f32 / step).ceil() as usize);
        let span = |i: usize, max: usize| (i as f32 * step) as usize..(((i + 1) as f32 * step) as usize).min(max);
        let mut cells: Vec<Option<Rgb>> = (0..cols * rows)
            .into_par_iter()
            .map(|i| {
                let list: Vec<Rgb> = self.sample(span(i % cols, self.w), span(i / cols, self.h), 600).map(|(x, y)| self.on_white(y * self.w + x)).collect();
                let mut hist = [0u32; 256];
                list.iter().for_each(|c| hist[(light(*c) * 255.0) as usize] += 1);
                let top = percentile(&hist, 0.8);
                let (mut n, mut sum) = (0.0, [0f32; 3]);
                for c in list.iter().filter(|c| (light(**c) * 255.0) as usize >= top) {
                    n += 1.0;
                    (0..3).for_each(|k| sum[k] += c[k]);
                }
                // 線で埋まった所では、紙の色が分からない
                Some(sum.map(|v| v / n)).filter(|c| n > 0.0 && light(*c) > light(whole) * 0.45)
            })
            .collect();
        let around = |i: usize| {
            let (x, y) = (i % cols, i / cols);
            (y.saturating_sub(1)..(y + 2).min(rows)).flat_map(move |y| (x.saturating_sub(1)..(x + 2).min(cols)).map(move |x| y * cols + x))
        };
        let mean = |list: &[Rgb]| std::array::from_fn(|k| list.iter().map(|c| c[k]).sum::<f32>() / list.len() as f32);
        while cells.iter().any(Option::is_none) && cells.iter().any(Option::is_some) {
            let next =
                (0..cells.len()).map(|i| cells[i].or_else(|| Some(around(i).filter_map(|j| cells[j]).collect::<Vec<_>>()).filter(|v| !v.is_empty()).map(|v| mean(&v)))).collect();
            cells = next;
        }
        let cells: Vec<Rgb> = cells.into_iter().map(|c| c.unwrap_or(whole)).collect();
        // 線の多い区画は暗めに出るので、周りの明るい方に寄せてから、なめらかにする
        let lifted: Vec<Rgb> = (0..cells.len())
            .map(|i| {
                let mut v: Vec<Rgb> = around(i).map(|j| cells[j]).collect();
                v.sort_by(|a, b| light(*a).total_cmp(&light(*b)));
                v[(v.len() * 2 / 3).min(v.len() - 1)]
            })
            .collect();
        let cells = (0..lifted.len()).map(|i| mean(&around(i).map(|j| lifted[j]).collect::<Vec<_>>()).map(|v: f32| v.max(0.05))).collect();
        Paper { step, cols, cells }
    }
    /// 紙の色を白とした時の、色ごとの濃さ。
    fn dark(&self, i: usize, paper: Rgb) -> Rgb {
        let c = self.get(i);
        let a = c[3] as f32 / 255.0;
        std::array::from_fn(|k| (a - c[k] as f32 / 255.0 * a / paper[k]).max(0.0))
    }

    fn line(&self) -> Cut {
        let grid = self.uneven();
        let lights: Vec<f32> = grid.cells.iter().map(|c| light(*c)).collect();
        let (lo, hi) = lights.iter().fold((1f32, 0f32), |a, &v| (a.0.min(v), a.1.max(v)));
        let even = hi - lo > 0.05;
        let paper = if even { grid } else { Paper { step: 0.0, cols: 1, cells: vec![self.paper()] } };
        let list: Vec<Rgb> = self.sample(0..self.w, 0..self.h, 400_000).map(|(x, y)| self.dark(y * self.w + x, paper.at(x, y))).collect();
        let hist = |f: &dyn Fn(&Rgb) -> f32| {
            let mut h = [0u32; 256];
            list.iter().for_each(|d| h[(f(d) * 255.0) as usize] += 1);
            h
        };
        let most = |d: &Rgb| d[0].max(d[1]).max(d[2]);
        let h = hist(&|d| light(*d));
        // 紙のざらつきが、ほぼなくなる濃さ
        let peak = h[..90].iter().enumerate().max_by_key(|v| v.1).map_or(0, |v| v.0);
        let calm = (peak + 1..90).find(|&i| h[i] as f64 <= h[peak] as f64 * 0.01).unwrap_or(90);
        let faint = if calm <= 2 { 0.0 } else { (calm as f64 / 2.55 + 1.0).ceil() };
        // 線の一番濃い所の濃さ
        let from = (faint as usize * 255 / 100 + 26).min(254);
        let core = |h: &[u32; 256]| if h[from..].iter().all(|&v| v == 0) { 255 } else { from + percentile(&h[from..], 0.8) };
        let deep = core(&hist(&most));
        let inks: Vec<&Rgb> = list.iter().filter(|d| most(d) * 255.0 > deep as f32 * 0.6).collect();
        let tint = inks.iter().map(|d| most(d) - d[0].min(d[1]).min(d[2])).sum::<f32>() / inks.len().max(1) as f32;
        let colored = tint > 0.12;
        let core = if colored { deep } else { core(&h) };
        let strong = ((1.0 - core as f64 / 255.0) / 0.95 * 100.0).round().clamp(0.0, 85.0);
        Cut::Line { faint, strong: if strong < 8.0 { 0.0 } else { strong }, color: (!colored).then_some(Color::BLACK), even }
    }

    fn cut_line(&self, faint: f32, strong: f32, color: Option<Color>, even: bool) -> Vec<u8> {
        let paper = if even { self.uneven() } else { Paper { step: 0.0, cols: 1, cells: vec![self.paper()] } };
        let lo = faint.clamp(0.0, 0.95);
        let hi = (1.0 - strong.clamp(0.0, 1.0) * 0.95).max(lo + 0.02);
        let mut out = vec![0; self.px.len()];
        out.par_chunks_mut(self.w * 4).enumerate().for_each(|(y, row)| {
            for (x, o) in row.chunks_exact_mut(4).enumerate() {
                let d = self.dark(y * self.w + x, paper.at(x, y));
                let v = if color.is_some() { light(d) } else { d[0].max(d[1]).max(d[2]) };
                let a = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
                if a * 255.0 < 0.5 {
                    continue;
                }
                match color {
                    Some(c) => o.copy_from_slice(&[c.0[0], c.0[1], c.0[2], (a * c.0[3] as f32).round() as u8]),
                    None => {
                        // 紙に重ねると元の色になるように、線だけの色を求める
                        (0..3).for_each(|k| o[k] = ((1.0 - d[k] / a).clamp(0.0, 1.0) * 255.0).round() as u8);
                        o[3] = (a * 255.0).round() as u8;
                    }
                }
            }
        });
        out
    }

    // ---- 背景

    /// 絵の縁に沿った画素。
    fn border(&self) -> impl Iterator<Item = usize> {
        let (w, h) = (self.w, self.h);
        (0..w).flat_map(move |x| [x, (h - 1) * w + x]).chain((0..h).flat_map(move |y| [y * w, y * w + w - 1]))
    }
    fn back(&self) -> Guess {
        let list: Vec<[u8; 4]> = self.border().map(|i| self.get(i)).collect();
        let solid: Vec<_> = list.iter().filter(|c| c[3] > 200).collect();
        let mut bins = std::collections::HashMap::new();
        for c in &solid {
            let b = bins.entry([c[0] >> 4, c[1] >> 4, c[2] >> 4]).or_insert((0u32, [0u32; 3]));
            b.0 += 1;
            (0..3).for_each(|k| b.1[k] += c[k] as u32);
        }
        // 同じ数なら、明るい方を背景とみなす
        let best = bins.into_values().max_by_key(|v| (v.0, v.1.iter().sum::<u32>()));
        let color = best.map_or([255; 3], |(n, s)| s.map(|v| ((v + n / 2) / n) as u8));
        let diff = |c: &[u8; 4]| (0..3).map(|k| c[k].abs_diff(color[k])).max().unwrap_or(0);
        let mut near: Vec<u8> = solid.iter().map(|c| diff(c)).filter(|&d| d < 40).collect();
        near.sort_unstable();
        let noise = near.get(near.len() * 98 / 100).copied().unwrap_or(0) as f64;
        let limit = (noise / 2.55 * 1.5 + 3.0).round().clamp(3.0, 20.0);
        let (w, n) = (self.w, self.w * self.h);
        let corners = [0, w - 1, n - w, n - 1].into_iter().filter(|&i| self.get(i)[3] > 200 && diff(&self.get(i)) <= 12).count();
        Guess {
            how: Cut::Back { color: Color([color[0], color[1], color[2], 255]), limit, all: false, spots: vec![] },
            plain: w.min(self.h) >= 16 && corners >= 2 && near.len() * 2 >= list.len(),
            clear: solid.len() * 2 < list.len(),
        }
    }

    /// `color`との違い。透けている所は、その分だけ近いとみなす。
    fn diff(&self, i: usize, color: [u8; 3]) -> f32 {
        let c = self.get(i);
        (0..3).map(|k| c[k].abs_diff(color[k])).max().unwrap_or(0) as f32 * c[3] as f32 / 255.0
    }
    /// `from`から続いている、近い色の所に印を付ける。
    fn spread(&self, marks: &mut [u8], from: impl Iterator<Item = usize>, mark: u8, near: impl Fn(usize) -> bool) {
        let w = self.w;
        let mut todo: Vec<usize> = from.collect();
        while let Some(i) = todo.pop() {
            if marks[i] != 0 || !near(i) {
                continue;
            }
            let row = i / w * w;
            let ok = |marks: &[u8], i: usize| marks[i] == 0 && near(i);
            let (mut a, mut b) = (i, i);
            while a > row && ok(marks, a - 1) {
                a -= 1;
            }
            while b + 1 < row + w && ok(marks, b + 1) {
                b += 1;
            }
            marks[a..=b].fill(mark);
            for to in [row.checked_sub(w), Some(row + w).filter(|r| *r < marks.len())].into_iter().flatten() {
                let mut inside = false;
                for j in a - row + to..=b - row + to {
                    let now = ok(marks, j);
                    if now && !inside {
                        todo.push(j);
                    }
                    inside = now;
                }
            }
        }
    }

    fn inside(&self, s: &Spot) -> Option<usize> {
        let [x, y] = s.at.map(|v| usize::try_from(v).unwrap_or(usize::MAX));
        (x < self.w && y < self.h).then(|| y * self.w + x)
    }
    /// 押した所に、まだ同じ色があれば、その画素。
    fn find(&self, s: &Spot, limit: f64) -> Option<usize> {
        self.inside(s).filter(|&i| self.get(i)[3] > 0 && self.diff(i, s.color) <= (limit * 2.55) as f32)
    }

    fn cut_back(&self, color: Color, limit: f64, all: bool, spots: &[Spot]) -> Vec<u8> {
        let found: Vec<(usize, [u8; 3])> = spots.iter().filter_map(|s| Some((self.find(s, limit)?, s.color))).take(250).collect();
        let limit = (limit * 2.55) as f32;
        let (w, h) = (self.w, self.h);
        let mut colors = vec![[color.0[0], color.0[1], color.0[2]]];
        // 抜く所の印。0は残す所、ほかは「抜いた色の番号＋1」
        let mut marks = vec![0u8; w * h];
        if all && color.0[3] > 0 {
            marks.par_iter_mut().enumerate().for_each(|(i, m)| *m = (self.diff(i, colors[0]) <= limit) as u8);
        } else if color.0[3] > 0 {
            self.spread(&mut marks, self.border(), 1, |i| self.diff(i, colors[0]) <= limit);
        }
        for (i, c) in found {
            if marks[i] == 0 {
                colors.push(c);
                self.spread(&mut marks, std::iter::once(i), colors.len() as u8, |i| self.diff(i, c) <= limit);
            }
        }
        let mut out = self.px.to_vec();
        out.par_chunks_exact_mut(4).zip(&marks).filter(|(_, m)| **m != 0).for_each(|(o, _)| o.fill(0));

        // 境目の画素には、背景の色が混ざっている。混ざった分だけ透かして、白いふちを残さない
        let beside = |i: usize| {
            let (x, y) = (i % w, i / w);
            [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten()
        };
        let mut edge: Vec<(usize, u8)> = (0..w * h)
            .into_par_iter()
            .filter_map(|i| {
                let other = beside(i).map(|j| marks[j]).find(|&m| (m == 0) != (marks[i] == 0))?;
                Some((i, if marks[i] == 0 { other } else { marks[i] }))
            })
            .collect();
        // ぼけた縁は、内側へ少しずつ色が離れていく。その間だけ、さらに内側も調べる
        let mut seen: std::collections::HashSet<usize> = edge.iter().map(|e| e.0).collect();
        let mut last: Vec<_> = edge.iter().copied().filter(|e| marks[e.0] == 0).collect();
        for _ in 0..2 {
            let mut next = vec![];
            for (i, m) in last {
                let d = self.diff(i, colors[m as usize - 1]);
                for j in beside(i).filter(|&j| marks[j] == 0) {
                    if self.diff(j, colors[m as usize - 1]) > d + 2.0 && seen.insert(j) {
                        next.push((j, m));
                    }
                }
            }
            edge.extend(&next);
            last = next;
        }
        let new: Vec<(usize, [u8; 4])> = edge
            .into_par_iter()
            .filter_map(|(i, m)| {
                let back = colors[m as usize - 1];
                // 背景から一番離れた色まで、内側へたどる
                let mut at = i;
                for _ in 0..4 {
                    let up = |j: &usize| marks[*j] == 0 && self.diff(*j, back) > self.diff(at, back) + 2.0;
                    let (x, y) = (at % w, at / w);
                    let around = (y.saturating_sub(1)..(y + 2).min(h)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x));
                    let Some(j) = around.filter(up).max_by(|a, b| self.diff(*a, back).total_cmp(&self.diff(*b, back))) else { break };
                    at = j;
                }
                if at == i {
                    return None;
                }
                let (c, f) = (self.get(i), self.get(at));
                let to: Rgb = std::array::from_fn(|k| f[k] as f32 - back[k] as f32);
                let here: Rgb = std::array::from_fn(|k| c[k] as f32 - back[k] as f32);
                let long: f32 = to.iter().map(|v| v * v).sum();
                let a = ((0..3).map(|k| to[k] * here[k]).sum::<f32>() / long).clamp(0.0, 1.0);
                // 2つの色を混ぜた物でなければ、もとからその色で塗ってある
                if (0..3).any(|k| (here[k] - to[k] * a).abs() > 14.0) {
                    return None;
                }
                let alpha = (a * c[3] as f32).round() as u8;
                Some((i, if alpha == 0 { [0; 4] } else { [f[0], f[1], f[2], alpha] }))
            })
            .collect();
        new.into_iter().for_each(|(i, c)| out[i * 4..i * 4 + 4].copy_from_slice(&c));
        out
    }
}
