//! sai2で描いてくるための手順書。画面で読む、コピーする、印刷する、の3つに同じ中身を使う。

use std::fmt::Write;

use eframe::egui::{self, RichText, Ui, vec2};
use gd_core::*;

use crate::{
    App, Ask,
    motion::{DRAFTS, Stage, draft_parts, motion_of},
    theme::{bold, pal},
    widgets::*,
};

pub enum Block {
    Head(&'static str),
    Text(String),
    /// 番号を付けて並べる
    Steps(Vec<String>),
    /// 1行目は見出し
    Table(Vec<Vec<String>>),
    /// フォルダの組み立て。字の位置を揃えて出す
    Tree(&'static str),
}

pub struct Paper {
    pub goal: Goal,
    pub size: (u32, u32),
}

fn row<const N: usize>(v: [&str; N]) -> Vec<String> {
    v.map(String::from).into()
}

impl Paper {
    pub const TITLE: &str = "sai2で、動く立ち絵を描く手順";

    pub fn blocks(&self) -> Vec<Block> {
        let (w, h) = self.size;
        let parts = draft_parts(self.goal);
        // 下書きと同じ順番にする。一番下に、見本のフォルダが入っている
        let sheet = draft(&parts, w, h);
        let order: Vec<Role> = sheet.screens[0].layers.iter().filter_map(|l| l.role).collect();
        let mut table = vec![row(["重ね順", "レイヤーの名前", "要る度合い", "描く物"])];
        for (i, r) in order.iter().enumerate().rev() {
            let need = match r.need(self.goal) {
                Need::Must => "必ず",
                Need::Good => "あるとよい",
                Need::Free => "あれば",
            };
            let at = match i {
                0 => "一番下".to_owned(),
                _ if i + 1 == order.len() => "一番上".to_owned(),
                _ => format!("下から{}", i + 1),
            };
            table.push(vec![at, r.name().into(), need.into(), r.hint().into()]);
        }
        vec![
            Block::Head("1. キャンバスの大きさ"),
            Block::Text(format!("{w}×{h}px、色はRGBで作ります。画面で使う絵は、縦横の画素の数だけで決まります。解像度（dpi）は、72でも350でも同じです。")),
            Block::Table(vec![
                row(["ゲームで出す高さ", "描く高さの目安"]),
                row(["300pxくらい（会話の顔絵）", "1200px"]),
                row(["600pxくらい（スマートフォンの立ち絵）", "2400px"]),
                row(["900pxくらい（PCの大きな立ち絵）", "3600px"]),
            ]),
            Block::Text("大きめに描いて、書き出す時に縮めるときれいです。頭の上と左右には、少し余白を空けます。髪が揺れたり、顔が傾いたりした時に、切れないようにするためです。".into()),
            Block::Head("2. レイヤーの分け方"),
            Block::Text("この名前を付けると、読み込んだ時に役割が自動で決まります。1つの役割を、何枚かのレイヤーやフォルダに分けてもかまいません。その時は、フォルダにこの名前を付けます。".into()),
            Block::Table(table),
            Block::Head("3. 描く順番"),
            Block::Steps(
                [
                    "正面を向いた、まっすぐな姿勢で下描きをします。左右の傾きは、動きの側で付けます。",
                    "顔（輪郭）を、目も口も髪もない状態で塗り終えます。",
                    "白目、瞳、上まつ毛の順に描きます。瞳は、まぶたで隠れる上の方まで丸く描きます。",
                    "眉と口を描きます。口は「閉じた口」と「開いた口」を、同じ場所に重ねて描きます。",
                    "首と体を描きます。首は、あごの線より上まで長めに描きます。",
                    "後ろ髪、横髪、前髪の順に描きます。",
                    "「別名で保存」で、PSDを選んで保存します。レイヤーは結合しません。",
                ]
                .map(String::from)
                .into(),
            ),
            Block::Head("4. 隠れる所を、どこまで描くか"),
            Block::Text("顔が横を向くと、重なりの下が少し見えます。顔の幅の8分の1くらい、余分に描いておくのが目安です。迷ったら広めに描きます。多すぎて困ることはありません。".into()),
            Block::Table(vec![
                row(["隠れる所", "描いておく物"]),
                row(["前髪の下", "おでこと眉。髪の生え際まで、肌の色で塗る"]),
                row(["まぶたの下", "瞳の上の方と、白目の端"]),
                row(["あごの下", "首。口の高さくらいまで、上に伸ばす"]),
                row(["顔と首の後ろ", "後ろ髪。穴を空けずに、塗りつぶす"]),
                row(["服のえりの下", "首の下の方と、胸元の肌"]),
                row(["肩", "腕の付け根。体の内側に、丸く入り込ませる"]),
            ]),
            Block::Text("影は、落とす側のレイヤーに描かないようにします。前髪の影は、顔のレイヤーの上に「乗算」で描いてクリッピングすると、顔と一緒に動きます。".into()),
            Block::Head("5. 表情や服の差分を足す時"),
            Block::Text("切り替える物を1つのフォルダにまとめ、中を選ぶ物ごとに分けます。名前の頭に半角の「*」を付けると、読み込んだ時に切り替えになります。付け忘れても、「表情と場面」で変えられます。".into()),
            Block::Tree(
                "表情（フォルダ）\n├ *ふつう（フォルダ）\n│　├ 眉\n│　├ 上まつ毛\n│　├ 瞳\n│　├ 白目\n│　├ 開いた口\n│　└ 閉じた口\n├ *笑顔（フォルダ）\n│　├ 眉\n│　├ 閉じた目\n│　└ 開いた口\n└ *困った（フォルダ）\n　　└ …\n\n服装（フォルダ）\n├ *制服\n└ *着物",
            ),
            Block::Text("表情ごとに変わる物だけを入れます。顔の輪郭や髪のように、いつも同じ物は外に置きます。使っていない表情は、sai2で隠したまま保存してかまいません。".into()),
            Block::Head("6. 保存した後"),
            Block::Text("このソフトの「素材」で、そのPSDを選びます。後から描き直しても、同じファイルに上書き保存すれば、役割や動きはそのままで絵だけが新しくなります。".into()),
        ]
    }

    pub fn text(&self) -> String {
        let mut o = format!("{}\n", Self::TITLE);
        for b in self.blocks() {
            o += "\n";
            match b {
                Block::Head(s) => _ = writeln!(o, "■ {s}"),
                Block::Text(s) => _ = writeln!(o, "{s}"),
                Block::Tree(s) => _ = writeln!(o, "{s}"),
                Block::Steps(v) => v.iter().enumerate().for_each(|(i, s)| _ = writeln!(o, "{}. {s}", i + 1)),
                Block::Table(v) => v.iter().skip(1).for_each(|r| _ = writeln!(o, "・{}", r.join("｜"))),
            }
        }
        o
    }

    /// 印刷できる1ページ。
    pub fn html(&self) -> String {
        let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let mut o = String::new();
        for b in self.blocks() {
            match b {
                Block::Head(s) => _ = writeln!(o, "<h2>{}</h2>", e(s)),
                Block::Text(s) => _ = writeln!(o, "<p>{}</p>", e(&s)),
                Block::Tree(s) => _ = writeln!(o, "<pre>{}</pre>", e(s)),
                Block::Steps(v) => _ = writeln!(o, "<ol>{}</ol>", v.iter().map(|s| format!("<li>{}</li>", e(s))).collect::<String>()),
                Block::Table(v) => {
                    o += "<table>";
                    for (i, r) in v.iter().enumerate() {
                        let t = if i == 0 { "th" } else { "td" };
                        _ = writeln!(o, "<tr>{}</tr>", r.iter().map(|c| format!("<{t}>{}</{t}>", e(c))).collect::<String>());
                    }
                    o += "</table>\n";
                }
            }
        }
        format!(
            r#"<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>{t}</title>
<style>
body {{ font: 15px/1.7 "Yu Gothic UI", "Yu Gothic", "Hiragino Sans", sans-serif; max-width: 46em; margin: 2em auto; padding: 0 1.2em; color: #222; background: #fff; }}
h1 {{ font-size: 1.5em; }} h2 {{ font-size: 1.1em; margin: 1.6em 0 .4em; border-bottom: 1px solid #bbb; break-after: avoid; }}
p {{ margin: .5em 0; }} table {{ border-collapse: collapse; width: 100%; font-size: .9em; margin: .6em 0; }}
th, td {{ border: 1px solid #bbb; padding: .25em .6em; text-align: left; vertical-align: top; }} th {{ background: #eee; white-space: nowrap; }}
td:nth-child(-n+3):not(:last-child) {{ white-space: nowrap; }} tr, li {{ break-inside: avoid; }}
pre {{ font: .95em/1.5 "BIZ UDGothic", "MS Gothic", monospace; background: #f4f4f4; padding: .8em 1em; break-inside: avoid; }}
button {{ font: inherit; padding: .3em 1.2em; }} @media print {{ button {{ display: none; }} body {{ margin: 0; font-size: 10.5pt; }} }}
</style></head><body><h1>{t}</h1><button onclick="print()">印刷する</button>
{o}</body></html>
"#,
            t = Self::TITLE
        )
    }
}

impl App {
    pub(crate) fn open_paper(&mut self, s: &Stage) {
        let goal = motion_of(&self.tabs[self.cur].doc, s.screen).goal;
        let (_, w, h) = DRAFTS[s.draft_size];
        self.dialog = Some(crate::Dialog::Paper(Box::new(Paper { goal, size: (w, h) })));
    }

    pub(crate) fn paper_dialog(&mut self, ctx: &egui::Context, p: &Paper) -> bool {
        let mut draft = false;
        let high = (ctx.content_rect().height() - 190.0).clamp(140.0, 620.0);
        let close = dialog(ctx, Paper::TITLE, vec2(760.0, 780.0), |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 8, bottom: 14 }).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("paper").max_height(high).min_scrolled_height(high).auto_shrink(false).show(ui, |ui| {
                    p.blocks().iter().enumerate().for_each(|(i, b)| show(ui, i, b));
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    draft = primary(ui, "下書きのPSDを作る…").clicked();
                    if button(ui, "印刷用に開く").clicked() {
                        self.print_paper(p);
                    }
                    if button(ui, "文章をコピー").clicked() {
                        ctx.copy_text(p.text());
                        self.say("手順書をコピーしました".into());
                    }
                });
            });
        });
        if draft {
            self.ask = Some(Ask::Draft);
        }
        !(close || draft)
    }

    /// 作業のフォルダか、一時的な場所に置いて、ブラウザーで開く。
    fn print_paper(&mut self, p: &Paper) {
        let dir = self.job().map_or_else(std::env::temp_dir, |j| j.0.join(gd_io::workspace::MATERIALS));
        let file = dir.join("sai2で描く手順.html");
        match gd_io::write_whole(&file, p.html().as_bytes()) {
            Ok(()) if (self.browse)(&file.display().to_string()).is_ok() => self.say("ブラウザーで開きました。「印刷する」を押すと印刷できます".into()),
            Ok(()) => self.say(format!("手順書を作りました：{}", file.display())),
            Err(e) => self.trouble("手順書を作れませんでした", e.0),
        }
    }
}

fn show(ui: &mut Ui, i: usize, b: &Block) {
    let p = pal(ui);
    match b {
        Block::Head(s) => {
            ui.add_space(if i > 0 { 12.0 } else { 2.0 });
            ui.label(RichText::new(*s).font(bold(14.5)));
        }
        Block::Text(s) => _ = ui.label(RichText::new(s).line_height(Some(20.0))),
        Block::Tree(s) => {
            egui::Frame::new().fill(p.head).corner_radius(4).inner_margin(10).show(ui, |ui| {
                ui.label(RichText::new(*s).line_height(Some(18.0)));
            });
        }
        Block::Steps(v) => {
            for (n, s) in v.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.add_sized(vec2(18.0, 20.0), egui::Label::new(RichText::new(format!("{}", n + 1)).font(bold(13.0)).color(p.acc)));
                    ui.add(egui::Label::new(RichText::new(s).line_height(Some(20.0))).wrap());
                });
            }
        }
        Block::Table(v) => {
            let n = v[0].len();
            let wide = ui.available_width();
            let cols: &[f32] = if n == 4 { &[70.0, 128.0, 80.0] } else { &[250.0] };
            let last = wide - cols.iter().sum::<f32>() - 12.0 * n as f32;
            egui::Grid::new(("paper", i)).num_columns(n).spacing(vec2(12.0, 5.0)).striped(true).min_row_height(18.0).show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 18.0;
                for (k, r) in v.iter().enumerate() {
                    for (c, s) in r.iter().enumerate() {
                        let w = cols.get(c).copied().unwrap_or(last);
                        let t = if k == 0 { RichText::new(s).small().color(p.sub) } else { RichText::new(s) };
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.add(egui::Label::new(t).wrap());
                        });
                    }
                    ui.end_row();
                }
            });
        }
    }
}
