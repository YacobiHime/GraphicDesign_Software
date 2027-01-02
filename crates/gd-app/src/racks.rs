//! 素材の棚。今の作業に集めた絵と、ほかの作業で書き出した物を並べて、押すか引いて置く。

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use eframe::egui::{self, Align2, Color32, LayerId, Order, Rect, Sense, Stroke as Pen, StrokeKind, Ui, pos2, vec2};
use gd_io::workspace;

use crate::{
    App,
    jobs::{file_name, stem},
    theme::{bold, checker, font, icon, pal},
    widgets::*,
};

/// 1つの棚に並べる数
const MOST: usize = 60;
/// 調べる作業の数
const WORKS: usize = 80;

#[derive(Clone, Debug, PartialEq)]
pub struct Rack {
    pub name: String,
    pub files: Vec<PathBuf>,
}
#[derive(Default)]
pub struct Racks {
    pub list: Vec<Rack>,
    /// 最後に調べた時刻と、その時の作業
    of: Option<(f64, Option<PathBuf>)>,
}

/// フォルダの中の絵。新しい順。`deep`なら、1つ下のフォルダも見る。
fn pictures(dir: &Path, deep: bool) -> Vec<PathBuf> {
    let mut out: Vec<(SystemTime, PathBuf)> = vec![];
    let mut todo = vec![(dir.to_owned(), deep)];
    while let Some((d, deep)) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten().take(2000) {
            let (p, Ok(m)) = (e.path(), e.metadata()) else { continue };
            if m.is_dir() && deep {
                todo.push((p, false));
            } else if m.is_file() && gd_io::is_picture(&p) {
                out.push((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), p));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    out.into_iter().map(|p| p.1).take(MOST).collect()
}

/// 棚を作る。`now`は開いている作業、`works`は最近の作業、`base`は作業の置き場。
pub fn racks(now: Option<&Path>, works: &[PathBuf], base: &Path) -> Vec<Rack> {
    let mut out = vec![];
    if let Some(d) = now {
        // 取り込み直した時に残した前の写しは、並べない
        let files: Vec<_> = pictures(&d.join(workspace::MATERIALS), false).into_iter().filter(|p| !stem(p).contains("（前）")).collect();
        out.push(Rack { name: "この作業の素材".into(), files });
    }
    let mut dirs: Vec<PathBuf> = works.to_vec();
    let mut rest: Vec<PathBuf> = std::fs::read_dir(base).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join(workspace::CARD).is_file()).collect();
    rest.sort();
    dirs.extend(rest);
    let mut seen: Vec<PathBuf> = vec![];
    for d in dirs {
        if seen.contains(&d) || seen.len() >= WORKS {
            continue;
        }
        let files = if Some(d.as_path()) == now { vec![] } else { pictures(&d.join(workspace::OUTPUTS), true) };
        if !files.is_empty() {
            out.push(Rack { name: file_name(&d), files });
        }
        seen.push(d);
    }
    out
}

impl App {
    fn look_at_racks(&mut self) {
        let now = self.job().map(|j| j.0.clone());
        // 開いている間も、新しく書き出した物が出てくるようにする
        if self.racks.of.as_ref().is_some_and(|(t, d)| *d == now && self.time - t < 5.0) {
            return;
        }
        self.racks.list = racks(now.as_deref(), &self.set.works, &self.set.work_base());
        self.racks.of = Some((self.time, now));
    }

    pub fn rack_list(&mut self, ui: &mut Ui, query: &str) {
        self.look_at_racks();
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(5));
        let q = crate::commands::fold(query);
        let mut pick = None;
        let list = self.racks.list.clone();
        let mut any = false;
        for rack in list {
            let hit = |s: &str| q.is_empty() || crate::commands::fold(s).contains(&q);
            let whole = hit(&rack.name);
            let files: Vec<PathBuf> = rack.files.into_iter().filter(|f| whole || hit(&stem(f))).collect();
            if files.is_empty() {
                continue;
            }
            any = true;
            ui.label(egui::RichText::new(format!("{}（{}）", rack.name, files.len())).font(bold(12.0)));
            if let Some(f) = self.rack_cells(ui, &files) {
                pick = Some(f);
            }
            ui.add_space(6.0);
        }
        if !any {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                note(
                    ui,
                    if q.is_empty() {
                        "まだ何もありません。画像処理やロゴなどの作業で書き出した絵が、ここに並びます。"
                    } else {
                        "見つかりませんでした"
                    },
                );
            });
        }
        if let Some(f) = pick {
            let how = self.how_to_place(false);
            self.read_files(vec![f], how);
        }
    }

    fn rack_cells(&mut self, ui: &mut Ui, files: &[PathBuf]) -> Option<PathBuf> {
        const COLS: usize = 3;
        let gap = 6.0;
        let w = ((ui.available_width() - gap * (COLS - 1) as f32) / COLS as f32).floor();
        let h = 78.0;
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let mut pick = None;
        for row in files.chunks(COLS) {
            ui.horizontal(|ui| {
                for f in row {
                    let p = pal(ui);
                    let (all, res) = ui.allocate_exact_size(vec2(w, h + 16.0), Sense::click_and_drag());
                    let moving = res.dragged() || res.drag_stopped();
                    if !ui.is_rect_visible(all) && !moving {
                        continue;
                    }
                    self.preview(f);
                    let r = all.with_max_y(all.top() + h);
                    checker(ui.painter(), r, 7.0);
                    let tex = self.preview_texture(ui, f);
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    let fit = |r: Rect, s: egui::Vec2| Rect::from_center_size(r.center(), s * (r.width() / s.x).min(r.height() / s.y));
                    match tex {
                        Some((id, s)) => drop(ui.painter().image(id, fit(r.shrink(2.0), s), uv, Color32::WHITE)),
                        None => icon(ui.painter(), "image", r.center(), 20.0, p.sub),
                    }
                    let pen = if res.hovered() { Pen::new(2.0, p.acc) } else { Pen::new(1.0, p.line) };
                    ui.painter().rect_stroke(r, 4.0, pen, StrokeKind::Inside);
                    let mut job = egui::text::LayoutJob::simple_singleline(stem(f), font(11.0), p.ink);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(w);
                    let g = ui.painter().layout_job(job);
                    ui.painter().galley(pos2(all.center().x - g.size().x / 2.0, r.bottom() + 1.0), g, p.ink);
                    res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("素材 {}", stem(f))));
                    if res.clicked() {
                        pick = Some(f.clone());
                    }
                    let at = ui.input(|i| i.pointer.latest_pos()).filter(|_| moving);
                    let on = at.filter(|a| self.work.contains(*a) && !self.book_area.contains(*a));
                    if let Some(a) = at.filter(|_| res.dragged()) {
                        let q = ui.ctx().layer_painter(LayerId::new(Order::Foreground, egui::Id::unique("rack drag")));
                        let slot = on.is_some_and(|a| self.tab().is_some_and(|t| crate::slots::target(t, &q, a)));
                        let box_ = Rect::from_center_size(a, vec2(96.0, 96.0));
                        if let Some((id, s)) = tex {
                            q.image(id, fit(box_, s), uv, Color32::from_white_alpha(210));
                        }
                        if !slot {
                            let text = if on.is_some() { "ここに置きます" } else { "絵の上まで引いてください" };
                            q.text(a + vec2(0.0, 56.0), Align2::CENTER_TOP, text, bold(13.0), p.ink);
                        }
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                    if res.drag_stopped() && on.is_some() {
                        self.over = on;
                        let how = self.how_to_drop();
                        self.read_files(vec![f.clone()], how);
                    }
                    tip(res, Tip { name: &stem(f), help: "押すと置きます。引いて持っていくと、離した所に置きます", ..Default::default() });
                }
            });
        }
        pick
    }
}
