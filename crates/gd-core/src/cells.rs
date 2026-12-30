//! ます目に分けて持つ画素。描いた所のますだけが新しくなり、残りは前の状態と共有する。
//!
//! 元に戻すための控えを何回分も取るので、1筆ごとに絵の全体を写さずに済む形にしている。

use std::{collections::BTreeMap, sync::Arc};

use rayon::prelude::*;

/// ますの一辺
pub const CELL: i32 = 128;
const SIDE: usize = CELL as usize;

#[derive(Clone, Debug)]
struct Cell {
    px: Arc<Vec<u8>>,
    /// 何かある範囲 [左, 上, 右, 下]。右と下は含まない
    ink: [i32; 4],
}

/// `N`は1画素のバイト数。描いた絵はRGBAの4、マスクは1。
/// 座標に端はなく、ますのない所はすべて`base`とみなす。
#[derive(Clone, Debug, Default)]
pub struct Cells<const N: usize> {
    base: u8,
    /// (縦, 横)の順
    map: BTreeMap<(i32, i32), Cell>,
}

impl<const N: usize> PartialEq for Cells<N> {
    fn eq(&self, o: &Self) -> bool {
        self.base == o.base && self.map.len() == o.map.len() && self.map.iter().zip(&o.map).all(|(a, b)| a.0 == b.0 && Arc::ptr_eq(&a.1.px, &b.1.px))
    }
}
impl<const N: usize> Eq for Cells<N> {}

pub fn union(a: Option<[i32; 4]>, b: Option<[i32; 4]>) -> Option<[i32; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, b) => a.or(b),
    }
}

/// 範囲 [左, 上, 右, 下] に掛かるます (縦, 横)
pub fn cells_in([x0, y0, x1, y1]: [i32; 4]) -> impl Iterator<Item = (i32, i32)> {
    let (cx0, cx1) = (x0.div_euclid(CELL), (x1 - 1).div_euclid(CELL));
    let rows = if x1 > x0 && y1 > y0 { y0.div_euclid(CELL)..(y1 - 1).div_euclid(CELL) + 1 } else { 0..0 };
    rows.flat_map(move |cy| (cx0..=cx1).map(move |cx| (cy, cx)))
}

impl<const N: usize> Cells<N> {
    pub fn new(base: u8) -> Self {
        Cells { base, map: BTreeMap::new() }
    }
    pub fn base(&self) -> u8 {
        self.base
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
    pub fn cell(&self, at: (i32, i32)) -> Option<&Arc<Vec<u8>>> {
        self.map.get(&at).map(|c| &c.px)
    }
    pub fn keys(&self) -> impl Iterator<Item = (i32, i32)> {
        self.map.keys().copied()
    }

    /// ます1つを差し替える。何もなければ取り除く。
    pub fn put(&mut self, at: (i32, i32), px: Arc<Vec<u8>>) {
        assert_eq!(px.len(), SIDE * SIDE * N, "ますの大きさが合わない");
        // 最後のバイトが、RGBAならアルファ、マスクなら濃さ
        let mark = |p: &[u8]| p[N - 1] != self.base;
        let mut ink = [CELL, CELL, 0, 0];
        for (y, row) in px.chunks_exact(SIDE * N).enumerate() {
            let Some(a) = row.chunks_exact(N).position(mark) else { continue };
            let b = SIDE - row.chunks_exact(N).rev().position(mark).unwrap_or(0);
            ink = [ink[0].min(a as i32), ink[1].min(y as i32), ink[2].max(b as i32), y as i32 + 1];
        }
        if ink[3] == 0 {
            self.map.remove(&at);
            return;
        }
        let (x, y) = (at.1 * CELL, at.0 * CELL);
        self.map.insert(at, Cell { px, ink: [ink[0] + x, ink[1] + y, ink[2] + x, ink[3] + y] });
    }

    /// `base`でない所の範囲。マスクは、隠し方が周りと違う所。
    pub fn ink(&self) -> Option<[i32; 4]> {
        self.map.values().fold(None, |a, c| union(a, Some(c.ink)))
    }

    pub fn get(&self, x: i32, y: i32) -> [u8; N] {
        let at = (y.div_euclid(CELL), x.div_euclid(CELL));
        self.map.get(&at).map_or([self.base; N], |c| {
            let i = (y.rem_euclid(CELL) as usize * SIDE + x.rem_euclid(CELL) as usize) * N;
            std::array::from_fn(|j| c.px[i + j])
        })
    }

    /// `(x, y)`から右へ並ぶ画素を読む。
    pub fn row(&self, x: i32, y: i32, out: &mut [u8]) {
        let (cy, line) = (y.div_euclid(CELL), y.rem_euclid(CELL) as usize);
        let (mut x, mut out) = (x, out);
        while !out.is_empty() {
            let from = x.rem_euclid(CELL) as usize;
            let n = (SIDE - from).min(out.len() / N);
            let (now, rest) = out.split_at_mut(n * N);
            match self.map.get(&(cy, x.div_euclid(CELL))) {
                Some(c) => now.copy_from_slice(&c.px[(line * SIDE + from) * N..][..n * N]),
                None => now.fill(self.base),
            }
            (x, out) = (x + n as i32, rest);
        }
    }

    /// 範囲 [左, 上, 右, 下] を、1枚の続いた画素にする。
    pub fn flat(&self, [x0, y0, x1, y1]: [i32; 4]) -> Vec<u8> {
        let w = (x1 - x0).max(0) as usize;
        let mut out = vec![0; w * (y1 - y0).max(0) as usize * N];
        if w > 0 {
            out.par_chunks_mut(w * N).enumerate().for_each(|(i, row)| self.row(x0, y0 + i as i32, row));
        }
        out
    }
    /// 左上が`(x, y)`の、続いた画素から作る。
    pub fn from_flat(base: u8, x: i32, y: i32, w: u32, h: u32, px: &[u8]) -> Self {
        let mut out = Self::new(base);
        let w = w as usize;
        out.edit([x, y, x + w as i32, y + h as i32], |ax, ay, row| {
            let i = ((ay - y) as usize * w + (ax - x) as usize) * N;
            row.copy_from_slice(&px[i..i + row.len()]);
        });
        out
    }

    /// 範囲の画素を書き換える。`f`には、1行ずつ、左端の座標と画素を渡す。
    pub fn edit(&mut self, area: [i32; 4], f: impl Fn(i32, i32, &mut [u8]) + Sync) {
        let list: Vec<_> = cells_in(area).collect();
        let done: Vec<_> = list
            .into_par_iter()
            .map(|at| {
                let mut px = self.map.get(&at).map_or_else(|| vec![self.base; SIDE * SIDE * N], |c| c.px.to_vec());
                let (ox, oy) = (at.1 * CELL, at.0 * CELL);
                let (x0, x1) = (area[0].max(ox) - ox, area[2].min(ox + CELL) - ox);
                for y in area[1].max(oy)..area[3].min(oy + CELL) {
                    let i = (y - oy) as usize * SIDE;
                    f(ox + x0, y, &mut px[(i + x0 as usize) * N..(i + x1 as usize) * N]);
                }
                (at, Arc::new(px))
            })
            .collect();
        done.into_iter().for_each(|(at, px)| self.put(at, px));
    }

    /// 前の状態と違うます。
    pub fn changed(&self, old: &Self) -> Vec<(i32, i32)> {
        let apart = |a: &Self, b: &Self| a.map.iter().filter(|(k, c)| b.map.get(k).is_none_or(|o| !Arc::ptr_eq(&o.px, &c.px))).map(|(k, _)| *k).collect::<Vec<_>>();
        let mut v = apart(self, old);
        v.extend(apart(old, self));
        v.sort_unstable();
        v.dedup();
        v
    }
    /// 前の状態と違う範囲。
    pub fn diff(&self, old: &Self) -> Option<[i32; 4]> {
        if self.base != old.base {
            return Some([i32::MIN / 2, i32::MIN / 2, i32::MAX / 2, i32::MAX / 2]);
        }
        self.changed(old).into_iter().fold(None, |r, (cy, cx)| {
            let (x, y) = (cx * CELL, cy * CELL);
            union(r, Some([x, y, x + CELL, y + CELL]))
        })
    }
    /// `other`と共有していない画素の量
    pub fn bytes_apart(&self, other: Option<&Self>) -> usize {
        self.map.iter().filter(|(k, c)| other.and_then(|o| o.map.get(k)).is_none_or(|o| !Arc::ptr_eq(&o.px, &c.px))).count() * SIDE * SIDE * N
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_read_back_across_borders() {
        let (w, h) = (300u32, 200u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, (i / 251) as u8, 7, 1 + (i % 255) as u8]).collect();
        let c = Cells::<4>::from_flat(0, -150, -70, w, h, &px);
        assert_eq!(c.ink(), Some([-150, -70, 150, 130]));
        assert_eq!(c.flat([-150, -70, 150, 130]), px);
        assert_eq!(c.get(-150, -70), [0, 0, 7, 1]);
        assert_eq!(c.get(-151, -70), [0; 4]);
        // 書き換えた所のますだけが新しくなる
        let mut d = c.clone();
        d.edit([10, 10, 12, 12], |_, _, row| row.fill(9));
        assert_eq!(d.diff(&c), Some([0, 0, 128, 128]));
        assert_eq!(d.bytes_apart(Some(&c)), 128 * 128 * 4);
        assert_eq!(d.get(11, 11), [9; 4]);
        assert_ne!(c, d);
        // 消し切ったますは残らない
        d.edit([-150, -70, 150, 130], |_, _, row| row.fill(0));
        assert!(d.is_empty() && d.ink().is_none());
    }
}
