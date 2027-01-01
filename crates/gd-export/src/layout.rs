//! `layout.json`の中身。

use std::collections::BTreeMap;

use gd_core::{Align, Color, Content, Document, Fill};
use serde::{Deserialize, Serialize};

use crate::{Cut, Item};

/// 素材の並べ方。長さと位置はすべて1倍の画素数で、原点は画面の左上。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutFile {
    pub version: u32,
    pub document: String,
    pub screens: Vec<ScreenInfo>,
    /// 奥にある物から順に並ぶ
    pub images: Vec<Image>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenInfo {
    pub name: String,
    pub size: [u32; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    pub name: String,
    pub state: String,
    /// 倍率ごとのファイル名。まとめた時は、代わりに`atlas`がある
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub atlas: BTreeMap<String, AtlasSpot>,
    pub size: [u32; 2],
    pub screen: String,
    pub position: [i32; 2],
    /// 作品で隠してあればfalse。後から出す窓などに使う
    pub visible: bool,
    /// ほかの素材の中にあれば、その名前
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nine_slice: Option<NineSlice>,
    /// 画像に入れていない文字
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<TextInfo>,
}

/// まとめた画像の中の場所。その倍率の画素数で数える。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AtlasSpot {
    pub file: String,
    /// [左, 上, 幅, 高さ]
    pub rect: [u32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NineSlice {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextInfo {
    pub text: String,
    pub font: String,
    pub weight: u16,
    pub size: f64,
    pub color: String,
    pub align: String,
    pub vertical: bool,
    /// 画面での範囲 [左, 上, 幅, 高さ]
    pub rect: [f64; 4],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruby: Vec<RubyInfo>,
}

/// ふりがな。位置と長さは、本文の文字数で数える。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RubyInfo {
    pub start: usize,
    pub length: usize,
    pub text: String,
}

impl LayoutFile {
    pub fn to_json(&self) -> String {
        // 数の並びは、1行にまとめた方が読みやすい
        let v = serde_json::to_value(self).expect("JSONにできない値は入っていない");
        let mut out = String::new();
        pretty(&v, 0, &mut out);
        out.push('\n');
        out
    }
}

fn pretty(v: &serde_json::Value, depth: usize, out: &mut String) {
    use serde_json::Value::{self, Array, Object};
    let key = |k: &str| Value::from(k).to_string();
    let flat = |v: &Value| !matches!(v, Array(_) | Object(_));
    let pad = |n: usize| "  ".repeat(n);
    match v {
        Array(a) if !a.is_empty() && !a.iter().all(flat) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                out.push_str(&pad(depth + 1));
                pretty(x, depth + 1, out);
                out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(depth));
            out.push(']');
        }
        Array(a) => {
            let list: Vec<String> = a.iter().map(|x| x.to_string()).collect();
            out.push_str(&format!("[{}]", list.join(", ")));
        }
        Object(m) if depth > 2 && m.values().all(flat) => {
            let list: Vec<String> = m.iter().map(|(k, x)| format!("{}: {x}", key(k))).collect();
            out.push_str(&format!("{{ {} }}", list.join(", ")));
        }
        Object(m) => {
            out.push_str("{\n");
            for (i, (k, x)) in m.iter().enumerate() {
                out.push_str(&format!("{}{}: ", pad(depth + 1), key(k)));
                pretty(x, depth + 1, out);
                out.push_str(if i + 1 < m.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(depth));
            out.push('}');
        }
        x => out.push_str(&x.to_string()),
    }
}

/// ファイル名以外をまとめる。画像は、素材の順・状態の順に並ぶ。
pub(crate) fn describe(doc: &Document, name: &str, list: &[(&Item, Cut)]) -> LayoutFile {
    let screens = doc.screens.iter().map(|s| ScreenInfo { name: s.name.clone(), size: [s.width, s.height] }).collect();
    let images = list
        .iter()
        .flat_map(|(item, c)| {
            let above = doc.ancestors(item.id);
            let visible = item.id == item.screen || above.iter().chain([&item.id]).all(|&i| doc.layer(i).is_some_and(|l| l.visible));
            let parent = above.iter().rev().find_map(|a| list.iter().find(|(i, _)| i.id == *a)).map(|(i, _)| i.name.clone());
            let round = |v: f64| (v * 10.0).round() / 10.0;
            let texts: Vec<TextInfo> = c
                .texts
                .iter()
                .filter_map(|(id, b)| {
                    let Content::Text(t) = &doc.layer(*id)?.content else { return None };
                    let color = match t.fill {
                        Fill::Solid(c) | Fill::Gradient { a: c, .. } | Fill::Pattern { a: c, .. } => c,
                        Fill::None => Color::WHITE,
                    };
                    Some(TextInfo {
                        text: t.text.clone(),
                        font: t.font.clone(),
                        weight: t.weight,
                        size: round(t.size),
                        color: color.to_hex(),
                        align: match t.align {
                            Align::Start => "left",
                            Align::Center => "center",
                            Align::End => "right",
                        }
                        .into(),
                        vertical: t.vertical,
                        rect: [b.x0, b.y0, b.width(), b.height()].map(round),
                        ruby: (t.ruby.iter())
                            .filter_map(|r| {
                                Some(RubyInfo { start: t.text.get(..r.start)?.chars().count(), length: t.text.get(r.start..r.end)?.chars().count(), text: r.text.clone() })
                            })
                            .collect(),
                    })
                })
                .collect();
            let screen = doc.screen(item.screen).map(|s| s.name.clone()).unwrap_or_default();
            let r = c.rect;
            item.states.iter().map(move |s| Image {
                name: item.name.clone(),
                state: s.key().into(),
                files: BTreeMap::new(),
                atlas: BTreeMap::new(),
                size: [(r[2] - r[0]) as u32, (r[3] - r[1]) as u32],
                screen: screen.clone(),
                position: [r[0], r[1]],
                visible,
                parent: parent.clone(),
                nine_slice: c.nine,
                texts: texts.clone(),
            })
        })
        .collect();
    LayoutFile { version: 1, document: name.to_owned(), screens, images }
}
