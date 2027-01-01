//! Webゲームで使うCSSと、それを使う見本のページ。
//!
//! 画像は、影や光のはみ出しまで入っている。HTMLの箱は形の大きさのままにして、画像だけを`::before`で外へはみ出させる。

use std::{collections::HashSet, fmt::Write as _};

use gd_core::{Content, Document, Fill, Layer, ShapeKind, State, kurbo::Rect, work::PieceKind};

use crate::{Cut, Item, NineSlice};

/// CSSにする素材1つ。
pub(crate) struct Sheet<'a> {
    pub item: &'a Item,
    pub cut: &'a Cut,
    /// 影などを除いた、形の範囲
    pub shape: Rect,
}

/// クラスの名前に使えない文字を置き換える。
pub fn class_name(name: &str) -> String {
    let mut s = String::new();
    for c in name.trim().chars() {
        let c = if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' };
        if c != '-' || !s.ends_with('-') {
            s.push(c);
        }
    }
    let s = s.trim_matches('-');
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) { format!("ui-{s}").trim_end_matches('-').to_owned() } else { s.to_owned() }
}

fn num(v: f64) -> String {
    let v = (v * 1000.0).round() / 1000.0;
    if v == 0.0 { "0".into() } else { v.to_string() }
}
fn px(v: f64) -> String {
    if v.abs() < 0.0005 { "0".into() } else { format!("{}px", num(v)) }
}

/// 倍率ごとの画像から、画面の細かさに合う物を選ぶ書き方。
fn source(item: &Item, state: State, scales: &[u32]) -> (String, Option<String>) {
    let url = |k: u32| {
        let name: String = item.file(state, k).chars().flat_map(|c| if matches!(c, '"' | '\\') { vec!['\\', c] } else { vec![c] }).collect();
        format!("url(\"{name}\")")
    };
    let first = scales.iter().copied().min().unwrap_or(1);
    let set = (scales.len() > 1).then(|| format!("image-set({})", scales.iter().map(|&k| format!("{} {k}x", url(k))).collect::<Vec<_>>().join(", ")));
    (url(first), set)
}

struct Kind {
    button: bool,
    icon: bool,
}

fn rule(out: &mut String, pad: &str, select: &str, lines: &[String]) {
    let _ = writeln!(out, "{pad}{select} {{");
    lines.iter().for_each(|l| out.push_str(&format!("{pad}  {l}\n")));
    let _ = writeln!(out, "{pad}}}");
}

/// 画像を指定する行。古いブラウザのために、1つだけの指定を先に書く。
fn picture(prop: &str, (one, set): (String, Option<String>)) -> Vec<String> {
    std::iter::once(one).chain(set).map(|v| format!("{prop}: {v};")).collect()
}

/// すりガラスの強さと、角の丸み。
fn glass(l: &Layer) -> Option<(f64, String)> {
    let mut found = None;
    l.visit(&mut |l| {
        let (Some(g), true) = (l.effects.glass, l.visible) else { return };
        let r = match &l.content {
            Content::Shape(s) if s.kind == ShapeKind::Ellipse => "50%".into(),
            Content::Shape(s) if s.kind == ShapeKind::Rect => px(s.radius.min(s.w.min(s.h) / 2.0) * l.xf.sx.abs()),
            _ => "0".into(),
        };
        found.get_or_insert((g, r));
    });
    found
}

/// 素材1つの決まり。返すのは、見本のページに置くHTML。
fn sheet(out: &mut String, doc: &Document, s: &Sheet, class: &str, scales: &[u32]) -> String {
    let (item, c) = (s.item, s.cut);
    let dot = format!(".{class}");
    let [w, h] = [(c.rect[2] - c.rect[0]) as f64, (c.rect[3] - c.rect[1]) as f64];
    let screen = doc.screen(item.screen);
    let piece = screen.and_then(|s| s.piece);
    if item.id == item.screen {
        // 継ぎ目なくくり返す模様
        let mut lines = picture("background-image", source(item, State::Normal, scales));
        lines.push(format!("background-size: {} {};", px(w), px(h)));
        lines.push("background-repeat: repeat;".into());
        rule(out, "", &dot, &lines);
        return format!("<div class=\"{class} sample-wide\"></div>");
    }
    let Some(l) = doc.layer(item.id) else { return String::new() };
    let part = l.part();
    let kind = Kind {
        button: part.is_some_and(|p| p.states.is_some()),
        icon: matches!(piece, Some(PieceKind::Icon | PieceKind::Dots)) || part.is_none_or(|p| p.slice.is_none() && !p.no_text && p.states.is_none()),
    };
    let texts: Vec<(&gd_core::Text, Rect)> = c.texts.iter().filter_map(|(id, b)| if let Content::Text(t) = &doc.layer(*id)?.content { Some((t, *b)) } else { None }).collect();
    let shape = s.shape;
    let (width, height) = (shape.width().max(1.0), shape.height().max(1.0));
    // 画像が、形の外へはみ出す長さ。上、右、下、左
    let over = [shape.y0 - c.rect[1] as f64, c.rect[2] as f64 - shape.x1, c.rect[3] as f64 - shape.y1, shape.x0 - c.rect[0] as f64];

    let mut lines = vec!["position: relative;".to_owned(), "isolation: isolate;".into(), "box-sizing: border-box;".into()];
    if kind.button {
        lines.extend(["display: inline-flex;", "align-items: center;", "justify-content: center;"].map(String::from));
    } else if kind.icon {
        lines.push("display: inline-block;".into());
    }
    match c.nine {
        Some(_) => lines.extend([format!("min-width: {};", px(width)), format!("min-height: {};", px(height))]),
        None => lines.extend([format!("width: {};", px(width)), format!("height: {};", px(height))]),
    }
    let pad = part.and_then(|p| p.slice).map_or([0.0; 4], |s| [s.top, s.right, s.bottom, s.left]);
    let padding = |dx: f64, dy: f64| {
        let v = if kind.button { [0.0, pad[1].min(width * 0.25), 0.0, pad[3].min(width * 0.25)] } else { pad };
        // 中身を、画像と同じだけずらす
        let v = [v[0] + dy.max(0.0) * 2.0, v[1] + (-dx).max(0.0) * 2.0, v[2] + (-dy).max(0.0) * 2.0, v[3] + dx.max(0.0) * 2.0];
        format!("padding: {};", v.map(px).join(" "))
    };
    if !kind.icon || kind.button {
        lines.push(padding(0.0, 0.0));
    }
    if kind.button {
        lines.extend(
            ["margin: 0;", "border: 0;", "background: none;", "cursor: pointer;", "-webkit-tap-highlight-color: transparent;", "touch-action: manipulation;"].map(String::from),
        );
    }
    if let Some((t, _)) = texts.first() {
        let color = match t.fill {
            Fill::Solid(c) | Fill::Gradient { a: c, .. } | Fill::Pattern { a: c, .. } => c.to_hex(),
            Fill::None => "#ffffff".into(),
        };
        let family: String = t.font.chars().filter(|c| !matches!(c, '"' | '\\' | '\n')).collect();
        lines.push(format!("color: {color};"));
        lines.push(format!("font: {} {}/{} \"{family}\", sans-serif;", t.weight, px(t.size), num(t.line_height)));
        if t.spacing != 0.0 {
            lines.push(format!("letter-spacing: {};", px(t.spacing)));
        }
        lines.push("text-decoration: none;".into());
    }
    if let Some((g, r)) = glass(l) {
        // CSSのぼかしは、標準偏差で決める
        let g = num(g / 2.0);
        lines.extend([format!("border-radius: {r};"), format!("-webkit-backdrop-filter: blur({g}px);"), format!("backdrop-filter: blur({g}px);")]);
    }
    rule(out, "", &dot, &lines);

    let image = |st: State| match c.nine {
        Some(_) => picture("border-image-source", source(item, st, scales)),
        None => picture("background-image", source(item, st, scales)),
    };
    let mut lines = vec![
        "content: \"\";".to_owned(),
        "position: absolute;".into(),
        "z-index: -1;".into(),
        format!("inset: {};", over.map(|v| px(-v)).join(" ")),
        "pointer-events: none;".into(),
    ];
    match c.nine {
        Some(NineSlice { left, top, right, bottom }) => {
            let (edge, part) = ([top, right, bottom, left].map(f64::from), [h, w, h, w]);
            lines.push("border-style: solid;".into());
            lines.push(format!("border-width: {};", edge.map(px).join(" ")));
            lines.extend(image(State::Normal));
            // 何倍の画像でも同じ所で切れるよう、割合で書く
            let cut: Vec<String> = edge.iter().zip(part).map(|(e, l)| format!("{}%", num(e / l * 100.0))).collect();
            lines.push(format!("border-image-slice: {} fill;", cut.join(" ")));
            lines.push("border-image-repeat: stretch;".into());
        }
        None => {
            lines.extend(image(State::Normal));
            lines.push("background-size: 100% 100%;".into());
            lines.push("background-repeat: no-repeat;".into());
        }
    }
    let mut crisp = false;
    l.visit(&mut |l| crisp |= l.crisp);
    if crisp {
        lines.push("image-rendering: pixelated;".into());
    }
    rule(out, "", &format!("{dot}::before"), &lines);

    if kind.button && item.states.len() > 1 {
        let states = part.and_then(|p| p.states);
        let shift = |st: State| {
            let k = states.map(|s| match st {
                State::Hover => s.hover,
                State::Press => s.press,
                State::Off => s.off,
                State::Normal => Default::default(),
            });
            k.map(|k| padding(k.dx, k.dy)).filter(|_| k.is_some_and(|k| k.dx != 0.0 || k.dy != 0.0))
        };
        // 初めて押した時に絵が遅れないよう、ほかの状態の画像も先に読んでおく
        let rest: Vec<String> = State::ALL[1..]
            .iter()
            .map(|&s| {
                let (one, set) = source(item, s, scales);
                set.unwrap_or(one)
            })
            .collect();
        rule(
            out,
            "",
            &format!("{dot}::after"),
            &["content: \"\";".into(), "position: absolute;".into(), "width: 0;".into(), "height: 0;".into(), format!("background-image: {};", rest.join(", "))],
        );
        // 触る機器では、離した後も「重ねた時」が残るので、重ねられる機器だけにする
        out.push_str("@media (hover: hover) {\n");
        rule(out, "  ", &format!("{dot}:hover::before"), &image(State::Hover));
        shift(State::Hover).into_iter().for_each(|p| rule(out, "  ", &format!("{dot}:hover"), &[p]));
        out.push_str("}\n");
        rule(out, "", &format!("{dot}:active::before"), &image(State::Press));
        shift(State::Press).into_iter().for_each(|p| rule(out, "", &format!("{dot}:active"), &[p]));
        rule(out, "", &format!("{dot}:disabled::before,\n{dot}[aria-disabled=\"true\"]::before"), &image(State::Off));
        let mut off = vec!["cursor: default;".to_owned()];
        off.extend(shift(State::Off).or_else(|| shift(State::Press).map(|_| padding(0.0, 0.0))));
        if let Some(k) = states.filter(|_| !texts.is_empty()) {
            off.push(
                format!("color: color-mix(in srgb, currentColor {}%, transparent);", num((k.off.opacity * 100.0).clamp(0.0, 100.0))).replace("currentColor", &text_color(&texts)),
            );
        }
        rule(out, "", &format!("{dot}:disabled,\n{dot}[aria-disabled=\"true\"]"), &off);
    }

    let words = escape(&texts.iter().map(|(t, _)| t.text.replace('\n', " ")).collect::<Vec<_>>().join(" "));
    // 画像に文字を入れた時は、読み上げのために、同じ文字を名前に付ける
    let mut inside = vec![];
    l.visit(&mut |l| {
        if let (Content::Text(t), true) = (&l.content, l.visible) {
            inside.push(t.text.replace('\n', " "));
        }
    });
    let label = if texts.is_empty() && !inside.is_empty() { format!(" aria-label=\"{}\"", escape(&inside.join(" "))) } else { String::new() };
    match kind {
        Kind { button: true, .. } => {
            format!("<button type=\"button\" class=\"{class}\"{label}>{words}</button>\n    <button type=\"button\" class=\"{class}\"{label} disabled>{words}</button>")
        }
        Kind { icon: true, .. } => format!("<span class=\"{class}\"{}></span>", if label.is_empty() { " aria-hidden=\"true\"".into() } else { format!(" role=\"img\"{label}") }),
        _ => format!("<div class=\"{class}\"{}>{words}</div>", if label.is_empty() { String::new() } else { format!(" role=\"img\"{label}") }),
    }
}
fn text_color(texts: &[(&gd_core::Text, Rect)]) -> String {
    match texts.first().map(|t| &t.0.fill) {
        Some(Fill::Solid(c) | Fill::Gradient { a: c, .. } | Fill::Pattern { a: c, .. }) => c.to_hex(),
        _ => "#ffffff".into(),
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// CSSと、見本のページ。`file`はCSSのファイル名。
pub(crate) fn css(doc: &Document, list: &[Sheet], scales: &[u32], file: &str) -> (String, String) {
    let mut out = String::from("/* 画像と同じフォルダに置いて使います。Vueでは<style>から@importするか、main.tsで読み込みます。 */\n");
    let (mut used, mut body) = (HashSet::new(), String::new());
    for s in list {
        let base = class_name(&s.item.name);
        let class = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|c| used.insert(c.clone())).unwrap_or_default();
        out.push('\n');
        let html = sheet(&mut out, doc, s, &class, scales);
        let _ = writeln!(body, "  <section>\n    <h2>.{}</h2>\n    {html}\n  </section>", escape(&class));
    }
    let page = format!(
        "<!doctype html>\n<html lang=\"ja\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>素材の見本</title>\n<link rel=\"stylesheet\" href=\"{}\">\n<style>\n  body {{ margin: 0; padding: 24px; font-family: sans-serif; color: #222; background: linear-gradient(135deg, #dfe6ee, #b9c6d6); }}\n  section {{ margin: 0 0 32px; }}\n  h2 {{ margin: 0 0 12px; font-size: 14px; font-weight: 600; }}\n  .sample-wide {{ width: 100%; height: 320px; }}\n</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape(file)
    );
    (out, page)
}
