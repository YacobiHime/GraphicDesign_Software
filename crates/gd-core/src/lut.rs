//! 色の変換表（3D LUT）。元の色の赤・緑・青から、新しい色を引く。

use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

/// 1辺の段の数の上限。これより細かい表は、ここまで減らす
const SIDE: usize = 33;
/// 読めるファイルの、1辺の段の数の上限
const WIDEST: usize = 256;

/// 1辺が`n`段の表。赤が一番早く進む。
#[derive(Clone, PartialEq)]
pub struct Lut {
    n: usize,
    px: Vec<[u16; 3]>,
}

impl std::fmt::Debug for Lut {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Lut({0}×{0}×{0})", self.n)
    }
}

#[derive(Serialize, Deserialize)]
struct Packed {
    n: usize,
    px: String,
}
impl Serialize for Lut {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let b: Vec<u8> = self.px.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        Packed { n: self.n, px: BASE64_STANDARD.encode(b) }.serialize(s)
    }
}
impl<'de> Deserialize<'de> for Lut {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let p = Packed::deserialize(d)?;
        let b = BASE64_STANDARD.decode(p.px).map_err(D::Error::custom)?;
        if !(2..=SIDE).contains(&p.n) || b.len() != p.n.pow(3) * 6 {
            return Err(D::Error::custom("色の変換表の大きさが違います"));
        }
        let two = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
        Ok(Lut { n: p.n, px: b.chunks_exact(6).map(|b| [two(b), two(&b[2..]), two(&b[4..])]).collect() })
    }
}

/// 1辺が`n`段の表から、色を引く。近くの4つの段を混ぜる。無彩色の並びが、にごらない混ぜ方にする。
fn look(n: usize, c: [f32; 3], get: impl Fn(usize) -> [f32; 3]) -> [f32; 3] {
    let end = (n - 1) as f32;
    let p = c.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) * end } else { 0.0 });
    let i = p.map(|v| (v as usize).min(n - 2));
    let t: [f32; 3] = std::array::from_fn(|k| p[k] - i[k] as f32);
    let step = [1, n, n * n];
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| t[b].total_cmp(&t[a]));
    let mut at = i[0] + i[1] * n + i[2] * n * n;
    let mut out = get(at).map(|v| v * (1.0 - t[order[0]]));
    for (k, &axis) in order.iter().enumerate() {
        at += step[axis];
        let w = t[axis] - order.get(k + 1).map_or(0.0, |&o| t[o]);
        let v = get(at);
        (0..3).for_each(|c| out[c] += v[c] * w);
    }
    out
}

impl Lut {
    /// 色ごとに計算して表を作る。
    pub fn new(n: usize, f: impl Fn([f32; 3]) -> [f32; 3]) -> Self {
        let n = n.clamp(2, SIDE);
        let end = (n - 1) as f32;
        let at = |i: usize| [i % n, i / n % n, i / n / n].map(|v| v as f32 / end);
        let whole = |v: f32| if v.is_finite() { (v.clamp(0.0, 1.0) * 65535.0).round() as u16 } else { 0 };
        Lut { n, px: (0..n * n * n).map(|i| f(at(i)).map(whole)).collect() }
    }
    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        look(self.n, c, |i| self.px[i].map(|v| v as f32 / 65535.0))
    }

    /// `.cube`の中身を読む。返すのは、書いてあった名前と表。
    pub fn read_cube(text: &str) -> Result<(Option<String>, Lut), String> {
        let (mut title, mut line_size, mut cube_size) = (None, 0, 0);
        let (mut lo, mut hi) = ([0.0f32; 3], [1.0f32; 3]);
        // 1列の表と3つ組の表が、別々の範囲を持つことがある
        let mut ranges = [None, None];
        let mut rows: Vec<[f32; 3]> = vec![];
        for (i, l) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let l = l.trim();
            let (head, rest) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
            let bad = || format!("{}行目を読めません", i + 1);
            let numbers = |s: &str| s.split_whitespace().map(|v| v.parse::<f32>().ok().filter(|v| v.is_finite())).collect::<Option<Vec<_>>>();
            let three = |s: &str| numbers(s).and_then(|v| <[f32; 3]>::try_from(v).ok()).ok_or_else(bad);
            let size = |s: &str, most: usize| match s.trim().parse::<usize>() {
                Ok(n) if (2..=most).contains(&n) => Ok(n),
                _ => Err(format!("表の大きさ（{}）が、使える範囲ではありません", s.trim())),
            };
            let pair = |s: &str| numbers(s).filter(|v| v.len() == 2).map(|v| Some([v[0], v[1]])).ok_or_else(bad);
            match head {
                "" => {}
                _ if head.starts_with('#') => {}
                "TITLE" => title = Some(rest.trim().trim_matches('"').trim().to_owned()).filter(|s| !s.is_empty()),
                "LUT_1D_SIZE" => line_size = size(rest, 65536)?,
                "LUT_3D_SIZE" => cube_size = size(rest, WIDEST)?,
                "DOMAIN_MIN" => lo = three(rest)?,
                "DOMAIN_MAX" => hi = three(rest)?,
                "LUT_1D_INPUT_RANGE" => ranges[0] = pair(rest)?,
                "LUT_3D_INPUT_RANGE" => ranges[1] = pair(rest)?,
                // 知らない設定は読み飛ばす
                _ if head.starts_with(|c: char| c.is_ascii_alphabetic()) => {}
                _ => {
                    rows.push(three(l)?);
                    if rows.len() > line_size + cube_size.pow(3) {
                        break;
                    }
                }
            }
        }
        if line_size + cube_size == 0 {
            return Err("表の大きさが書いてありません".into());
        }
        if rows.len() != line_size + cube_size.pow(3) {
            return Err("色の数が、書いてある大きさと合いません".into());
        }
        let (line, cube) = rows.split_at(line_size);
        let into = |c: [f32; 3], r: Option<[f32; 2]>| -> [f32; 3] {
            let (lo, hi) = r.map_or((lo, hi), |r| ([r[0]; 3], [r[1]; 3]));
            std::array::from_fn(|k| if hi[k] > lo[k] { (c[k] - lo[k]) / (hi[k] - lo[k]) } else { c[k] })
        };
        let along = |c: [f32; 3]| -> [f32; 3] {
            if line.is_empty() {
                return c;
            }
            let c = into(c, ranges[0]);
            std::array::from_fn(|k| {
                let p = c[k].clamp(0.0, 1.0) * (line.len() - 1) as f32;
                let i = (p as usize).min(line.len() - 2);
                let t = p - i as f32;
                line[i][k] * (1.0 - t) + line[i + 1][k] * t
            })
        };
        let change = |c: [f32; 3]| {
            let c = along(c);
            if cube.is_empty() { c } else { look(cube_size, into(c, ranges[1]), |i| cube[i]) }
        };
        let n = if cube.is_empty() || !line.is_empty() { SIDE } else { cube_size };
        Ok((title, Lut::new(n, change)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-3)
    }

    #[test]
    fn colors_are_looked_up_between_steps() {
        let l = Lut::new(5, |c| c);
        for c in [[0.0; 3], [1.0; 3], [0.13, 0.77, 0.5], [0.9, 0.02, 0.35], [0.4; 3]] {
            assert!(near(l.apply(c), c), "{c:?}");
        }
        assert!(near(l.apply([-3.0, 2.0, f32::NAN]), [0.0, 1.0, 0.0]));
        // 赤が一番早く進む
        let (name, l) = Lut::read_cube("TITLE \"赤だけ\"\n# 覚え書き\nLUT_3D_SIZE 2\n\n0 0 0\n1 0 0\n0 0 0\n1 0 0\n0 0 0\n1 0 0\n0 0 0\n1 0 0\n").unwrap();
        assert_eq!(name.as_deref(), Some("赤だけ"));
        assert!(near(l.apply([0.3, 0.9, 0.9]), [0.3, 0.0, 0.0]));
        // 保存して戻しても同じ
        let s = serde_json::to_string(&l).unwrap();
        assert!(serde_json::from_str::<Lut>(&s).unwrap() == l);
        assert!(serde_json::from_str::<Lut>(&s.replace("\"n\":2", "\"n\":3")).is_err());
    }

    #[test]
    fn curves_ranges_and_fine_tables_are_read() {
        // 明るさを逆にする、1列の表
        let l = Lut::read_cube("LUT_1D_SIZE 2\n1 1 1\n0 0 0\n").unwrap().1;
        assert!(near(l.apply([0.2, 0.5, 1.0]), [0.8, 0.5, 0.0]));
        // 元の色の範囲が0〜2の表
        let l = Lut::read_cube("LUT_1D_SIZE 2\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 2 2 2\n0 0 0\n1 1 1\n").unwrap().1;
        assert!(near(l.apply([1.0, 0.5, 0.0]), [0.5, 0.25, 0.0]));
        // 細かい表は減らす
        let mut s = String::from("LUT_3D_SIZE 40\n");
        (0..64000).for_each(|i| s += &format!("{} {} {}\n", (i / 1600) as f32 / 39.0, (i / 40 % 40) as f32 / 39.0, (i % 40) as f32 / 39.0));
        let l = Lut::read_cube(&s).unwrap().1;
        assert!(l.n == SIDE && near(l.apply([0.1, 0.5, 0.8]), [0.8, 0.5, 0.1]));
    }

    #[test]
    fn broken_tables_say_why() {
        for (s, why) in [
            ("", "大きさが書いて"),
            ("LUT_3D_SIZE 2\n0 0 0\n", "色の数"),
            ("LUT_3D_SIZE 2\n0 0\n", "2行目"),
            ("LUT_3D_SIZE 99999\n", "範囲"),
            ("LUT_1D_SIZE 2\n0 0 0\n1 1 1\n1 1 1\n", "色の数"),
            ("LUT_1D_SIZE 2\n0 0 nan\n1 1 1\n", "2行目"),
        ] {
            assert!(Lut::read_cube(s).unwrap_err().contains(why), "{s}");
        }
    }
}
