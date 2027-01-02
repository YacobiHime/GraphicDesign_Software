//! たくさんの画像を、なるべく小さい1枚に詰める。

use etagere::{AtlasAllocator, size2};

use crate::Pixels;

/// 隣の画像の色がにじんで入らないよう、空ける幅
const GAP: u32 = 2;
/// どの端末でも読める、1辺の大きさ
const SIDE: u32 = 4096;

/// 詰めた画像と、元の画像ごとの（何枚目か、[左, 上, 幅, 高さ]）を返す。
pub fn pack(list: &[&Pixels]) -> (Vec<Pixels>, Vec<(usize, [u32; 4])>) {
    pack_in(list, GAP, SIDE)
}
/// すき間と、1辺の限度を決めて詰める。
pub fn pack_in(list: &[&Pixels], gap: u32, side: u32) -> (Vec<Pixels>, Vec<(usize, [u32; 4])>) {
    let mut spots = vec![(0, [0; 4]); list.len()];
    // 背の高い物から入れると、すき間が減る
    let mut rest: Vec<usize> = (0..list.len()).collect();
    rest.sort_by_key(|&i| std::cmp::Reverse((list[i].height, list[i].width)));
    let mut pages = vec![];
    while !rest.is_empty() {
        let (w, h, done) = fill(list, &rest, gap, side);
        let mut page = Pixels { width: w, height: h, pixels: vec![0; w as usize * h as usize * 4] };
        for &(i, x, y) in &done {
            let p = list[i];
            for (r, row) in p.pixels.chunks_exact(p.width as usize * 4).enumerate() {
                let at = ((y as usize + r) * w as usize + x as usize) * 4;
                page.pixels[at..at + row.len()].copy_from_slice(row);
            }
            spots[i] = (pages.len(), [x, y, p.width, p.height]);
        }
        rest.retain(|i| !done.iter().any(|d| d.0 == *i));
        pages.push(page);
    }
    (pages, spots)
}

/// 全部が入る一番小さい大きさを探す。入り切らなければ、限度の大きさに入るだけ入れる。
fn fill(list: &[&Pixels], rest: &[usize], gap: u32, most: u32) -> (u32, u32, Vec<(usize, u32, u32)>) {
    let long = rest.iter().map(|&i| list[i].width.max(list[i].height)).max().unwrap_or(1) + gap;
    let side = most.max(long.next_power_of_two());
    let area: u64 = rest.iter().map(|&i| (list[i].width + gap) as u64 * (list[i].height + gap) as u64).sum();
    let mut sizes: Vec<(u32, u32)> = (6..=side.ilog2()).flat_map(|n| [(1 << n, 1 << n), (1 << n, 1 << (n - 1)), (1 << (n - 1), 1 << n)]).collect();
    sizes.sort_by_key(|&(w, h)| (w as u64 * h as u64, h));
    let mut best = vec![];
    for &(w, h) in sizes.iter().filter(|&&(w, h)| w as u64 * h as u64 >= area || (w, h) == (side, side)) {
        let done = place(list, rest, w, h, gap);
        if done.len() == rest.len() {
            return (w, h, done);
        }
        best = done;
    }
    (side, side, best)
}

fn place(list: &[&Pixels], rest: &[usize], w: u32, h: u32, gap: u32) -> Vec<(usize, u32, u32)> {
    // 右端と下端には、すき間がいらない
    let mut a = AtlasAllocator::new(size2((w + gap) as i32, (h + gap) as i32));
    rest.iter()
        .filter_map(|&i| {
            let r = a.allocate(size2((list[i].width + gap) as i32, (list[i].height + gap) as i32))?.rectangle;
            Some((i, r.min.x as u32, r.min.y as u32))
        })
        .collect()
}
