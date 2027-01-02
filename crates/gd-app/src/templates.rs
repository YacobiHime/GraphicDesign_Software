//! 中身の入ったひな形。絵のファイルを使わず、図形・文字・「絵を入れる枠」だけで組み立てる。

use gd_core::{
    kurbo::{Point, Vec2},
    stock::{FIGURES, RAMPS},
    work::PieceKind,
    *,
};

pub struct Template {
    pub cat: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub size: fn() -> Screen,
    make: fn(&mut Kit),
}

pub const fn px(w: u32, h: u32) -> Screen {
    Screen {
        id: 1,
        name: String::new(),
        pos: [0, 0],
        width: w,
        height: h,
        background: Some(Color::WHITE),
        print: None,
        motion: None,
        cg: None,
        guides: gd_core::Guides::NONE,
        wrap: false,
        piece: None,
        stamp: false,
        layers: vec![],
    }
}
/// 紙の大きさ（mm、塗り足しを除く）から作る。
pub fn paper(w: f64, h: f64, dpi: f64, bleed: f64) -> Screen {
    let p = Print { dpi, bleed, spine: 0.0 };
    let len = |v: f64| p.px(v + bleed * 2.0).round().clamp(1.0, 16384.0) as u32;
    Screen { print: Some(p), ..px(len(w), len(h)) }
}

#[rustfmt::skip]
pub const TEMPLATES: &[Template] = &[
    Template { cat: "ゲーム", name: "タイトル画面", note: "題名・4つのボタン・背景の絵の枠。ボタンは1つ直すと全部変わります", size: || px(1920, 1080), make: title },
    Template { cat: "ゲーム", name: "会話画面", note: "名前と文章の窓、小さなボタン。立ち絵は上から置きます", size: || px(1920, 1080), make: talk },
    Template { cat: "ゲーム", name: "メニュー画面", note: "項目の一覧、持ち物のます目、キャラクターの絵と能力", size: || px(1920, 1080), make: menu },
    Template { cat: "ゲーム", name: "体力の棒と操作の表示", note: "背景は透明。それぞれゲームの素材として書き出せます", size: || Screen { background: None, ..px(1920, 1080) }, make: hud },
    Template { cat: "ゲーム", name: "ボタンと枠のセット", note: "背景は透明。角の形を保って伸ばせます", size: || Screen { background: None, ..px(1200, 1000) }, make: kit },
    Template { cat: "SNS・Web", name: "お知らせ（正方形）", note: "新作や販売のお知らせに", size: || px(1080, 1080), make: square },
    Template { cat: "SNS・Web", name: "Xのヘッダー", note: "絵を3枚並べます。左下はアイコンが重なるので空けています", size: || px(1500, 500), make: header },
    Template { cat: "SNS・Web", name: "動画の表紙", note: "大きな文字と絵。小さく表示されても読めます", size: || px(1280, 720), make: thumb },
    Template { cat: "SNS・Web", name: "ストーリー", note: "縦長の画面で、絵を1枚見せます", size: || px(1080, 1920), make: story },
    Template { cat: "印刷", name: "展示のポスター", note: "A4・300dpi。大きな絵と、日時や場所", size: || paper(210.0, 297.0, 300.0, 0.0), make: poster },
    Template { cat: "印刷", name: "名刺", note: "91×55mm・350dpi・塗り足し3mm。表と裏の2枚", size: || paper(91.0, 55.0, 350.0, 3.0), make: card },
    Template { cat: "印刷", name: "年賀状", note: "はがき・350dpi・塗り足し3mm。絵と挨拶の言葉", size: || paper(100.0, 148.0, 350.0, 3.0), make: nenga },
    Template { cat: "漫画・同人", name: "漫画のコマ割り", note: "B4・600dpi。コマに絵を入れると、枠の形で切り抜きます", size: || paper(257.0, 364.0, 600.0, 0.0), make: manga },
    Template { cat: "漫画・同人", name: "同人誌の表紙", note: "B5・350dpi・塗り足し3mm。縦書きの題名", size: || paper(182.0, 257.0, 350.0, 3.0), make: cover },
    Template { cat: "漫画・同人", name: "同人誌の表紙（裏表紙つき）", note: "B5・右とじ・背5mm。裏表紙と背も続けて作ります", size: || paper(182.0 * 2.0 + 5.0, 257.0, 350.0, 3.0), make: cover_full },
    Template { cat: "漫画・同人", name: "お品書き", note: "即売会のお知らせに。絵の枠と値段を4つ並べます", size: || px(1448, 2048), make: goods },
    Template { cat: "SNS・Web", name: "スタンプ（8個）", note: "370×320pxの8枚と、メイン・タブの画像。背景は透明", size: || Screen { background: None, ..px(370, 320) }, make: stamps },
    Template { cat: "アイコン", name: "アプリのアイコン", note: "小さくしても見える、単純な形", size: || Screen { background: None, ..px(1024, 1024) }, make: app_icon },
    Template { cat: "スライド", name: "発表のスライド", note: "表紙・箇条書き・絵と説明の3枚", size: || px(1920, 1080), make: slides },
];

impl Template {
    pub fn build(&self, font: &str) -> Document {
        let s = (self.size)();
        let mut d = Document::new(self.name, s.width, s.height, s.background);
        d.screens[0].print = s.print;
        let mut k = Kit { d, font: font.into(), at: 0 };
        (self.make)(&mut k);
        k.d
    }
}

const NAVY: u32 = 0x1b2057;
const GOLD: u32 = 0xffd978;

struct Kit {
    d: Document,
    font: String,
    /// 今、組み立てている画面
    at: usize,
}

const fn solid(v: u32) -> Fill {
    Fill::Solid(Color::hex(v))
}
/// 透けた色。`a`は0〜1。
fn glass(v: u32, a: f64) -> Fill {
    let Color([r, g, b, _]) = Color::hex(v);
    Fill::Solid(Color([r, g, b, (a * 255.0) as u8]))
}
fn grad(a: u32, b: u32) -> Fill {
    Fill::grad(Color::hex(a), Color::hex(b))
}
/// 上から下へ3色。真ん中の色の場所は`t`。
fn sky([(_, a), (t, m), (_, b)]: [(f32, u32); 3]) -> Fill {
    Fill::Gradient { a: Color::hex(a), b: Color::hex(b), angle: 0.0, mid: Stops::new(&[(t, Color::hex(m))]), round: false }
}
/// 上は透明で、下へ行くほど濃くなる。絵の上に置いた文字を読みやすくする。
fn shade(v: u32, a: f64) -> Fill {
    let Color([r, g, b, _]) = Color::hex(v);
    Fill::grad(Color([r, g, b, 0]), Color([r, g, b, (a * 255.0) as u8]))
}
fn ramp(name: &str) -> Fill {
    RAMPS.iter().find(|r| r.name == name).expect("見本にある名前").fill()
}
fn dots(tile: Tile, a: u32, b: u32, size: f64) -> Fill {
    Fill::Pattern { tile, a: Color::hex(a), b: Color::hex(b), size, angle: 0.0 }
}

impl Kit {
    fn shape(&mut self, name: &str, r: [f64; 4], shape: Shape) -> Layer {
        let mut l = Layer::new(self.d.new_id(), Content::Shape(Shape { w: r[2], h: r[3], ..shape }));
        (l.name, l.xf) = (name.into(), Xf::at(r[0], r[1]));
        l
    }
    fn rect(&mut self, name: &str, r: [f64; 4], fill: Fill) -> Layer {
        self.round(name, r, 0.0, fill)
    }
    fn round(&mut self, name: &str, r: [f64; 4], radius: f64, fill: Fill) -> Layer {
        self.shape(name, r, Shape { radius, fill, ..Default::default() })
    }
    fn oval(&mut self, name: &str, r: [f64; 4], fill: Fill) -> Layer {
        self.shape(name, r, Shape { kind: ShapeKind::Ellipse, fill, ..Default::default() })
    }
    /// 見本帳の図形。
    fn figure(&mut self, name: &str, figure: &str, r: [f64; 4], fill: Fill) -> Layer {
        let s = FIGURES.iter().find(|f| f.name == figure).expect("見本にある名前").shape();
        self.shape(name, r, Shape { fill, ..s })
    }
    /// `at`は、文字の左上。
    fn text(&mut self, s: &str, at: [f64; 2], size: f64, weight: u16, fill: Fill) -> Layer {
        let t = Text { text: s.into(), font: self.font.clone(), weight, size, fill, align: Align::Start, vertical: false, line_height: 1.4, spacing: 0.02, ..Default::default() };
        let mut l = Layer::new(self.d.new_id(), Content::Text(t));
        l.xf = Xf::at(at[0], at[1]);
        l
    }
    /// 1行の文字を、`c`が真ん中になるように置く。
    fn center(&mut self, s: &str, c: [f64; 2], size: f64, weight: u16, fill: Fill) -> Layer {
        let mut l = self.text(s, [c[0], c[1] - size * 0.7], size, weight, fill);
        if let Content::Text(t) = &mut l.content {
            t.align = Align::Center;
        }
        l
    }
    fn vertical(&mut self, s: &str, at: [f64; 2], size: f64, weight: u16, fill: Fill) -> Layer {
        let mut l = self.text(s, at, size, weight, fill);
        if let Content::Text(t) = &mut l.content {
            t.vertical = true;
        }
        l
    }
    /// 絵を入れる枠。
    fn slot(&mut self, name: &str, r: [f64; 4], radius: f64, fill: Fill) -> Layer {
        let shape = Shape { w: r[2], h: r[3], radius, fill, ..Default::default() };
        Layer { name: name.into(), ..self.d.new_slot(shape, Xf::at(r[0], r[1])) }
    }
    fn round_slot(&mut self, name: &str, r: [f64; 4], fill: Fill) -> Layer {
        let shape = Shape { kind: ShapeKind::Ellipse, w: r[2], h: r[3], fill, ..Default::default() };
        Layer { name: name.into(), ..self.d.new_slot(shape, Xf::at(r[0], r[1])) }
    }
    fn folder(&mut self, name: &str, children: Vec<Layer>) -> Layer {
        let mut l = Layer::new(self.d.new_id(), Content::Folder(Folder { open: false, ..Folder::new(children) }));
        l.name = name.into();
        l
    }
    /// 1つの物として動かせる部品。`file`があれば、ゲームの素材として書き出す。
    fn part(&mut self, name: &str, children: Vec<Layer>, states: bool, file: &str) -> Layer {
        let mut l = self.folder(name, children);
        if let Content::Folder(f) = &mut l.content {
            f.part = Some(Part { states: states.then(States::default), ..Default::default() });
        }
        l.blend = BlendMode::Normal;
        l.export = (!file.is_empty()).then(|| file.into());
        l
    }
    fn put(&mut self, list: impl IntoIterator<Item = Layer>) {
        self.d.screens[self.at].layers.extend(list);
    }
    /// 同じ形の部品を、1つ直せば全部変わるようにする。`gap`は隣との間隔。
    fn link(&mut self, ids: &[Id], gap: Vec2) {
        for (i, &id) in ids.iter().enumerate().skip(1) {
            self.d.link_to(id, ids[0], gap * i as f64);
        }
    }
    /// 今の画面の右に、同じ大きさの画面を足す。
    fn next(&mut self, name: &str) {
        let s = self.d.screens[self.at].clone();
        let id = self.d.new_id();
        self.d.screens.push(Screen { id, name: name.into(), pos: [s.pos[0] + s.width as i32 + 80, 0], layers: vec![], ..s });
        self.at += 1;
    }
}

trait Dress: Sized {
    fn edge(self, c: u32, width: f64) -> Self;
    fn drop(self, c: u32, a: f64, dy: f64, blur: f64) -> Self;
    fn glow(self, c: u32, blur: f64) -> Self;
    fn style(self, name: &str, k: f64) -> Self;
    fn fade(self, a: f64) -> Self;
    fn lock(self) -> Self;
    fn hide(self) -> Self;
    fn turn(self, deg: f64) -> Self;
    fn align(self, a: Align) -> Self;
    fn lines(self, height: f64) -> Self;
}
impl Dress for Layer {
    fn edge(mut self, c: u32, width: f64) -> Self {
        self.effects.strokes.push(Stroke { color: Color::hex(c), width, corner: Corner::Round });
        self
    }
    fn drop(mut self, c: u32, a: f64, dy: f64, blur: f64) -> Self {
        self.effects.shadow = Some(Shadow { color: Color::hex(c), opacity: a, dx: 0.0, dy, blur });
        self
    }
    fn glow(mut self, c: u32, blur: f64) -> Self {
        self.effects.glow = Some(Glow { color: Color::hex(c), blur });
        self
    }
    fn style(mut self, name: &str, k: f64) -> Self {
        let s = STYLES.iter().find(|s| s.name == name).expect("見本にある名前");
        self.effects = (s.effects)(k);
        if let (Some(f), Some(to)) = (self.fill_mut(), s.fill) {
            *f = to;
        }
        self
    }
    fn fade(mut self, a: f64) -> Self {
        self.opacity = a;
        self
    }
    fn lock(mut self) -> Self {
        self.locked = true;
        self
    }
    fn hide(mut self) -> Self {
        self.visible = false;
        self
    }
    fn turn(mut self, deg: f64) -> Self {
        let c = |l: &Layer| match &l.content {
            Content::Shape(s) => Some(l.xf.affine() * Point::new(s.w / 2.0, s.h / 2.0)),
            _ => None,
        };
        let mut at = c(&self);
        self.visit(&mut |l| at = at.or(c(l)));
        self.transform(at.unwrap_or(Point::new(self.xf.x, self.xf.y)), 1.0, deg);
        self
    }
    fn align(mut self, a: Align) -> Self {
        if let Content::Text(t) = &mut self.content {
            t.align = a;
        }
        self
    }
    fn lines(mut self, height: f64) -> Self {
        if let Content::Text(t) = &mut self.content {
            t.line_height = height;
        }
        self
    }
}

// ---- ゲーム

fn title(k: &mut Kit) {
    k.d.screens[0].background = Some(Color::hex(0x10153f));
    let back = k.slot("背景の絵", [0.0, 0.0, 1920.0, 1080.0], 0.0, sky([(0.0, 0x161a4a), (0.55, 0x5a4a9c), (1.0, 0xe6a0b8)]));
    let dark = k.rect("文字を読みやすくする影", [0.0, 480.0, 1920.0, 600.0], shade(0x0b0d2c, 0.75)).lock();
    let logo = k.text("ゲームの題名", [120.0, 110.0], 168.0, 900, solid(0xffffff)).style("二重フチ", 1.6).lines(1.2);
    let sub = k.text("― ここに短い説明を入れます ―", [136.0, 332.0], 40.0, 500, solid(0xffffff)).edge(NAVY, 4.0);
    k.put([back, dark, logo, sub]);
    let mut ids = vec![];
    for (i, (s, file)) in [("はじめから", "btn_new"), ("つづきから", "btn_continue"), ("設定", "btn_option"), ("終わる", "btn_exit")].into_iter().enumerate() {
        let y = 520.0 + i as f64 * 116.0;
        let b = k.round("ボタン", [136.0, y, 440.0, 92.0], 46.0, grad(0x4f68e0, 0x232a86)).edge(GOLD, 5.0).drop(0x05071f, 0.6, 7.0, 9.0);
        let t = k.center(s, [356.0, y + 46.0], 44.0, 700, solid(0xffffff)).edge(NAVY, 4.0);
        let b = k.part(&format!("ボタン「{s}」"), vec![b, t], true, file);
        ids.push(b.id);
        k.put([b]);
    }
    k.link(&ids, Vec2::new(0.0, 116.0));
    let a = k.text("© 2026 作者の名前", [1880.0, 1020.0], 26.0, 400, solid(0xffffff)).align(Align::End).fade(0.85);
    let b = k.text("Ver. 1.0.0", [40.0, 1020.0], 26.0, 400, solid(0xffffff)).fade(0.85);
    k.put([a, b]);
}

/// 立ち絵を置く場所が分かる、人の形の見本。
fn person(k: &mut Kit, x: f64, y: f64, s: f64, c: u32) -> Layer {
    let hair = k.oval("髪", [x - 130.0 * s, y - 10.0 * s, 260.0 * s, 280.0 * s], solid(c));
    let neck = k.rect("首", [x - 32.0 * s, y + 220.0 * s, 64.0 * s, 90.0 * s], solid(0xffe0cc));
    let body = k.round("体", [x - 190.0 * s, y + 285.0 * s, 380.0 * s, 760.0 * s], 130.0 * s, grad(0xf4f0ff, 0xb9aee0));
    let face = k.oval("顔", [x - 96.0 * s, y + 36.0 * s, 192.0 * s, 222.0 * s], solid(0xffeadb));
    let bangs = k.shape("前髪", [x - 112.0 * s, y + 6.0 * s, 224.0 * s, 96.0 * s], Shape { radius: 48.0 * s, fill: solid(c), ..Default::default() });
    k.part("立ち絵の見本（消して、絵を置きます）", vec![hair, neck, body, face, bangs], false, "")
}

/// 絵がまだない時に、見本で使う人の形。
pub fn stand_in(d: &mut Document, w: f64, h: f64) -> Option<Layer> {
    let mut k = Kit { d: std::mem::replace(d, Document::new("", 1, 1, None)), font: String::new(), at: 0 };
    let s = (h / 1000.0).min(w / 560.0);
    let l = person(&mut k, w / 2.0, h - 850.0 * s, s, 0x8b93a8);
    *d = k.d;
    Some(l)
}

fn talk(k: &mut Kit) {
    let back = k.slot("背景の絵", [0.0, 0.0, 1920.0, 1080.0], 0.0, sky([(0.0, 0x8fc7f2), (0.6, 0xd8eefb), (1.0, 0xf6e7d2)]));
    let who = person(k, 960.0, 130.0, 1.0, 0x6f5a9e);
    k.put([back, who]);
    let window = k.round("窓", [120.0, 740.0, 1680.0, 290.0], 28.0, solid(0x141a45)).edge(GOLD, 4.0).fade(0.92);
    let line = k.round("内側の線", [134.0, 754.0, 1652.0, 262.0], 20.0, glass(0xffffff, 0.05));
    let mut part = k.part("文章の窓", vec![window, line], false, "window_message");
    if let Some(p) = part.part_mut() {
        p.slice = Some(Slice::even(40.0));
    }
    let plate = k.round("名前の札", [170.0, 696.0, 340.0, 78.0], 39.0, grad(0x5b74ea, 0x333fa8)).edge(GOLD, 4.0);
    let name = k.center("なまえ", [340.0, 735.0], 40.0, 700, solid(0xffffff));
    let text = k.text("ここに会話の文章が入ります。\n2行か3行までにすると、読みやすくなります。", [200.0, 800.0], 44.0, 500, solid(0xffffff)).lines(1.6);
    let next = k.shape("続きの印", [1716.0, 962.0, 40.0, 30.0], Shape { kind: ShapeKind::Triangle, fill: solid(GOLD), ..Default::default() }).turn(180.0);
    k.put([part, plate, name, text, next]);
    let mut ids = vec![];
    for (i, (s, file)) in [("自動", "btn_auto"), ("早送り", "btn_skip"), ("履歴", "btn_log"), ("メニュー", "btn_menu")].into_iter().enumerate() {
        let x = 1180.0 + i as f64 * 152.0;
        let b = k.round("ボタン", [x, 682.0, 140.0, 46.0], 23.0, solid(0x2b3470)).edge(0xffffff, 2.0);
        let t = k.center(s, [x + 70.0, 705.0], 24.0, 500, solid(0xffffff));
        let b = k.part(&format!("ボタン「{s}」"), vec![b, t], true, file);
        ids.push(b.id);
        k.put([b]);
    }
    k.link(&ids, Vec2::new(152.0, 0.0));
}

/// 量を表す棒。`v`は0〜1。
fn bar(k: &mut Kit, name: &str, r: [f64; 4], v: f64, fill: Fill, file: &str) -> Layer {
    let [x, y, w, h] = r;
    let base = k.round("棒の下地", r, h / 2.0, solid(0x1c1f38)).edge(0xffffff, 3.0);
    let amount = k.round("棒の中身（幅を変えます）", [x + 4.0, y + 4.0, (w - 8.0) * v, h - 8.0], (h - 8.0) / 2.0, fill);
    let light = k.round("つや", [x + 12.0, y + h * 0.22, ((w - 8.0) * v - 16.0).max(4.0), h * 0.18], h * 0.09, glass(0xffffff, 0.45));
    k.part(name, vec![base, amount, light], false, file)
}

fn menu(k: &mut Kit) {
    let back = k.slot("背景の絵", [0.0, 0.0, 1920.0, 1080.0], 0.0, dots(Tile::Diagonal, 0x232a5e, 0x1e2452, 40.0));
    let veil = k.rect("背景を暗くする", [0.0, 0.0, 1920.0, 1080.0], glass(0x0c0f2b, 0.35)).lock();
    let head = k.text("メニュー", [96.0, 52.0], 72.0, 900, solid(0xffffff)).lines(1.2);
    let rule = k.round("線", [96.0, 156.0, 1728.0, 4.0], 2.0, solid(GOLD));
    k.put([back, veil, head, rule]);
    let mut ids = vec![];
    for (i, (s, file)) in [("持ち物", "tab_item"), ("装備", "tab_equip"), ("技", "tab_skill"), ("地図", "tab_map"), ("設定", "tab_option")].into_iter().enumerate() {
        let y = 204.0 + i as f64 * 120.0;
        let b = k.round("項目", [96.0, y, 340.0, 96.0], 18.0, if i == 0 { grad(0xffe39a, 0xf0a93c) } else { glass(0xffffff, 0.12) });
        let t = k.center(s, [266.0, y + 48.0], 40.0, 700, solid(if i == 0 { 0x4a2c08 } else { 0xffffff }));
        let b = k.part(&format!("項目「{s}」"), vec![b, t], true, file);
        ids.push(b.id);
        k.put([b]);
    }
    k.link(&ids[1..], Vec2::new(0.0, 120.0));
    let panel = k.round("持ち物の板", [476.0, 204.0, 800.0, 680.0], 26.0, glass(0xf6f1e4, 0.96)).drop(0x000000, 0.35, 8.0, 14.0);
    k.put([panel]);
    let mut cells = vec![];
    for row in 0..4 {
        for col in 0..5 {
            let (x, y) = (512.0 + col as f64 * 148.0, 240.0 + row as f64 * 154.0);
            let mut l = k.slot(&format!("持ち物{}", row * 5 + col + 1), [x, y, 136.0, 136.0], 16.0, solid(0xe2d8c0));
            l.effects.strokes.push(Stroke { color: Color::hex(0xb8a47c), width: 3.0, corner: Corner::Round });
            cells.push(l);
        }
    }
    let cells = k.folder("持ち物のます目", cells);
    let about = k.round("説明の板", [476.0, 910.0, 800.0, 110.0], 20.0, solid(0x1b2057)).edge(GOLD, 3.0);
    let word = k.text("選んだ持ち物の説明が、ここに出ます。", [512.0, 942.0], 34.0, 500, solid(0xffffff));
    let side = k.round("能力の板", [1316.0, 204.0, 508.0, 816.0], 26.0, glass(0xf6f1e4, 0.96)).drop(0x000000, 0.35, 8.0, 14.0);
    let face = k.slot("キャラクターの絵", [1346.0, 234.0, 448.0, 400.0], 16.0, grad(0xcfd9ff, 0xf3d9e8));
    let name = k.text("なまえ", [1350.0, 650.0], 44.0, 900, solid(0x3a2f1c));
    let level = k.text("Lv. 12", [1790.0, 660.0], 34.0, 700, solid(0x8a6a2c)).align(Align::End);
    k.put([cells, about, word, side, face, name, level]);
    for (i, (s, v, f, n)) in [("体力", 0.72, "緑のボタン", "320 / 440"), ("魔力", 0.45, "水色のボタン", "90 / 200"), ("経験", 0.3, "金", "あと 580")].into_iter().enumerate()
    {
        let y = 740.0 + i as f64 * 88.0;
        let t = k.text(s, [1350.0, y - 8.0], 28.0, 700, solid(0x3a2f1c));
        let b = bar(k, &format!("{s}の棒"), [1350.0, y + 34.0, 440.0, 26.0], v, ramp(f), "");
        let n = k.text(n, [1790.0, y - 8.0], 28.0, 500, solid(0x6b5a38)).align(Align::End);
        k.put([t, b, n]);
    }
}

fn hud(k: &mut Kit) {
    let hp = bar(k, "体力の棒", [196.0, 60.0, 520.0, 42.0], 0.8, ramp("体力の棒"), "bar_hp");
    let mp = bar(k, "魔力の棒", [196.0, 122.0, 400.0, 30.0], 0.55, ramp("水色のボタン"), "bar_mp");
    let mut face = k.round_slot("キャラクターの顔", [48.0, 36.0, 150.0, 150.0], grad(0xcfd9ff, 0xf3d9e8));
    face.effects.strokes.push(Stroke { color: Color::hex(GOLD), width: 6.0, corner: Corner::Round });
    let hp_n = k.text("352 / 440", [700.0, 62.0], 26.0, 700, solid(0xffffff)).align(Align::End).edge(0x3a0b14, 3.0);
    let lv = k.text("Lv. 12", [214.0, 158.0], 28.0, 700, solid(0xffffff)).edge(NAVY, 4.0);
    k.put([hp, mp, face, hp_n, lv]);
    let ring = k.oval("地図の枠", [1660.0, 40.0, 220.0, 220.0], solid(0x2b3470)).edge(GOLD, 6.0).fade(0.9);
    let dot = k.shape("自分の場所", [1756.0, 132.0, 28.0, 36.0], Shape { kind: ShapeKind::Triangle, fill: solid(0xffffff), ..Default::default() });
    let map = k.part("小さな地図", vec![ring, dot], false, "minimap");
    let coin = k.oval("お金の印", [1410.0, 52.0, 44.0, 44.0], ramp("金")).edge(0x7a4a08, 3.0);
    let money = k.text("12,480", [1636.0, 50.0], 34.0, 700, solid(0xffffff)).align(Align::End).edge(NAVY, 4.0);
    k.put([map, coin, money]);
    let mut ids = vec![];
    for i in 0..5 {
        let x = 660.0 + i as f64 * 124.0;
        let mut l = k.slot(&format!("道具{}", i + 1), [x, 924.0, 108.0, 108.0], 18.0, solid(0x2b3470));
        l.effects.strokes.push(Stroke { color: Color::hex(0xffffff), width: 4.0, corner: Corner::Round });
        l.export = Some(format!("slot_{}", i + 1));
        ids.push(l.id);
        let n = k.text(&(i + 1).to_string(), [x + 10.0, 928.0], 22.0, 700, solid(0xffffff)).edge(NAVY, 3.0);
        k.put([l, n]);
    }
    for (s, x, y, c, file) in
        [("攻撃", 1700.0, 860.0, "赤のボタン", "btn_attack"), ("技", 1560.0, 930.0, "紺のボタン", "btn_skill"), ("跳ぶ", 1720.0, 710.0, "緑のボタン", "btn_jump")]
    {
        let d = if s == "攻撃" { 170.0 } else { 124.0 };
        let b = k.oval("丸", [x, y, d, d], ramp(c)).edge(0xffffff, 5.0).drop(0x000000, 0.4, 5.0, 8.0);
        let t = k.center(s, [x + d / 2.0, y + d / 2.0], d * 0.26, 900, solid(0xffffff));
        let b = k.part(&format!("ボタン「{s}」"), vec![b, t], true, file);
        k.put([b]);
    }
}

fn kit(k: &mut Kit) {
    for (i, (c, name, file)) in [("紺のボタン", "決定", "btn_ok"), ("赤のボタン", "やめる", "btn_cancel"), ("緑のボタン", "買う", "btn_buy")].into_iter().enumerate()
    {
        let x = 60.0 + i as f64 * 370.0;
        let b = k.round("ボタン", [x, 60.0, 330.0, 110.0], 55.0, ramp(c)).edge(0xffffff, 6.0).drop(0x0b1030, 0.45, 6.0, 8.0);
        let light = k.round("つや", [x + 26.0, 72.0, 278.0, 34.0], 17.0, glass(0xffffff, 0.28));
        let t = k.center(name, [x + 165.0, 115.0], 46.0, 900, solid(0xffffff)).edge(NAVY, 5.0);
        let mut b = k.part(&format!("丸いボタン「{name}」"), vec![b, light, t], true, file);
        if let Some(p) = b.part_mut() {
            p.slice = Some(Slice { left: 62.0, top: 50.0, right: 62.0, bottom: 50.0 });
        }
        k.put([b]);
    }
    for (i, (fill, edge, name, file)) in
        [(grad(0x2b3470, 0x171c4a), GOLD, "紺の枠", "frame_navy"), (solid(0xf6ecd2), 0x9a7238, "紙の枠", "frame_paper"), (solid(0xffffff), 0xf29ab8, "桃色の枠", "frame_pink")]
            .into_iter()
            .enumerate()
    {
        let x = 60.0 + i as f64 * 370.0;
        let outer = k.round("外側", [x, 240.0, 330.0, 260.0], 30.0, fill).edge(edge, 7.0);
        let mut inner = k.round("内側の線", [x + 16.0, 256.0, 298.0, 228.0], 18.0, Fill::Solid(Color([0, 0, 0, 0])));
        if let Content::Shape(s) = &mut inner.content {
            (s.fill, s.line) = (solid(edge), Some(2.5));
        }
        let mut f = k.part(name, vec![outer, inner], false, file);
        if let Some(p) = f.part_mut() {
            p.slice = Some(Slice::even(46.0));
        }
        k.put([f]);
    }
    for (i, (name, v, c, file)) in
        [("体力の棒", 0.8, "体力の棒", "bar_hp"), ("魔力の棒", 0.6, "水色のボタン", "bar_mp"), ("経験の棒", 0.35, "金", "bar_exp")].into_iter().enumerate()
    {
        let b = bar(k, name, [60.0, 580.0 + i as f64 * 70.0, 620.0, 44.0], v, ramp(c), file);
        k.put([b]);
    }
    for (i, (f, c, file)) in [("ハート", "赤のボタン", "icon_heart"), ("きらめき", "金", "icon_star"), ("歯車", "銀", "icon_gear")].into_iter().enumerate() {
        let x = 740.0 + i as f64 * 145.0;
        let l = k.figure(f, f, [x, 590.0, 110.0, 110.0], ramp(c)).edge(0xffffff, 6.0).drop(0x0b1030, 0.45, 5.0, 7.0);
        k.put([Layer { export: Some(file.into()), ..l }]);
    }
    let tag = k.figure("見出しの帯", "折れたリボン", [740.0, 740.0, 400.0, 74.0], ramp("赤のボタン"));
    let word = k.center("見出し", [940.0, 777.0], 38.0, 900, solid(0xffffff));
    let tag = k.part("見出しの帯", vec![tag, word], false, "ribbon");
    let bubble = k.figure("ふきだし", "ふきだし", [60.0, 820.0, 420.0, 130.0], solid(0xffffff)).edge(NAVY, 5.0);
    let talk = k.text("せりふを入れます", [270.0, 842.0], 36.0, 700, solid(NAVY)).align(Align::Center);
    let bubble = k.part("ふきだし", vec![bubble, talk], false, "balloon");
    k.put([tag, bubble]);
}

// ---- UI素材の、部品1つ

/// 部品1つの、始まりの形。大きさは、スマホの画面でそのまま使える画素数にする。
pub fn piece(d: &mut Document, kind: PieceKind, font: &str) -> Id {
    let (w, h) = match kind {
        PieceKind::Button => (300, 120),
        PieceKind::Frame => (400, 280),
        PieceKind::Pattern => (240, 240),
        PieceKind::Gauge => (360, 80),
        PieceKind::Icon => (96, 96),
        PieceKind::Dots => (32, 32),
        PieceKind::Set => (1200, 1000),
    };
    let right = d.screens.iter().map(|s| s.rect().x1).fold(f64::MIN, f64::max);
    let (pos, id) = if d.screens.is_empty() { ([0, 0], d.new_id()) } else { ([right as i32 + 80, d.screens[0].pos[1]], d.new_id()) };
    let back = (kind == PieceKind::Pattern).then_some(Color::hex(0xfdf3e7));
    // 模様は、画面の名前がそのままファイルの名前になる
    let base = if kind == PieceKind::Pattern { kind.stem().to_owned() } else { kind.name().to_owned() };
    let name =
        (1..).map(|n| if kind == PieceKind::Pattern { format!("{base}_{n}") } else { format!("{base}{n}") }).find(|n| d.screens.iter().all(|s| s.name != *n)).unwrap_or_default();
    d.screens.push(Screen {
        piece: Some(kind),
        wrap: kind == PieceKind::Pattern,
        name,
        id,
        pos,
        width: w,
        height: h,
        background: back,
        stamp: false,
        print: None,
        motion: None,
        cg: None,
        guides: Guides::default(),
        layers: vec![],
    });
    let at = d.screens.len() - 1;
    let mut k = Kit { d: std::mem::replace(d, Document::new("", 1, 1, None)), font: font.into(), at };
    let made = match kind {
        PieceKind::Button => {
            let b = k.round("ボタン", [30.0, 26.0, 240.0, 64.0], 32.0, ramp("紺のボタン")).edge(0xffffff, 3.0).drop(0x0b1030, 0.4, 3.0, 5.0);
            let light = k.round("つや", [46.0, 32.0, 208.0, 20.0], 10.0, glass(0xffffff, 0.22));
            let t = k.center("対局開始", [150.0, 58.0], 26.0, 800, solid(0xffffff));
            let mut b = k.part("ボタン", vec![b, light, t], true, "");
            if let Some(p) = b.part_mut() {
                p.slice = Some(Slice { left: 38.0, top: 30.0, right: 38.0, bottom: 30.0 });
                // 押した時に沈む量も、小さなボタンに合わせる
                p.states.iter_mut().for_each(|s| s.press.dy = 2.0);
            }
            Some(b)
        }
        PieceKind::Frame => {
            let outer = k.round("外側", [20.0, 20.0, 360.0, 240.0], 18.0, grad(0x2b3470, 0x171c4a)).edge(GOLD, 3.0).drop(0x0b1030, 0.35, 4.0, 8.0);
            let mut inner = k.round("内側の線", [30.0, 30.0, 340.0, 220.0], 11.0, solid(GOLD));
            if let Content::Shape(s) = &mut inner.content {
                s.line = Some(1.5);
            }
            let mut f = k.part("枠", vec![outer, inner.fade(0.7)], false, "");
            f.part_mut().into_iter().for_each(|p| p.slice = Some(Slice::even(30.0)));
            Some(f)
        }
        PieceKind::Pattern => {
            let figures = ["丸い星", "泡", "きらめき"].map(String::from).to_vec();
            let make = Make::Scatter(Scatter { figures, ways: vec![Way::Solid, Way::Line], count: 12, size: 46.0, vary: 0.6, turn: 0.1, depth: 0.0, flow: Flow::All, lean: 0.0 });
            let c = Craft { make, seed: 5, at: Xf::default(), w: w as f64, h: h as f64, colors: [0xf2b8a2, 0xf6d9a8, 0xa9cfc4].map(Color::hex).to_vec() };
            let l = c.folder(&mut k.d, "散らした飾り", font);
            k.put([l]);
            None
        }
        PieceKind::Gauge => Some(bar(&mut k, "ゲージ", [20.0, 24.0, 320.0, 32.0], 0.7, ramp("体力の棒"), "")),
        PieceKind::Icon => Some(k.figure("きらめき", "丸い星", [14.0, 14.0, 68.0, 68.0], ramp("金")).edge(0xffffff, 4.0).drop(0x0b1030, 0.4, 3.0, 4.0)),
        PieceKind::Dots => {
            let mut l = Layer::new(k.d.new_id(), Content::Paint { px: Default::default() });
            (l.name, l.crisp) = ("ドット絵".into(), true);
            Some(l)
        }
        PieceKind::Set => None,
    };
    if let Some(l) = made {
        let id = l.id;
        k.put([l]);
        k.d.set_export_name(id, kind.stem());
    }
    *d = k.d;
    id
}

// ---- SNS・Web

fn square(k: &mut Kit) {
    let back = k.rect("背景の柄", [0.0, 0.0, 1080.0, 1080.0], dots(Tile::Dots, 0xffd3e2, 0xfff1f6, 60.0)).lock();
    let pic = k.slot("見せたい絵", [90.0, 90.0, 900.0, 620.0], 36.0, grad(0xffc2d6, 0xc9d6ff)).edge(0xffffff, 14.0).drop(0xc06a8a, 0.35, 10.0, 24.0);
    let ribbon = k.round("帯", [330.0, 668.0, 420.0, 84.0], 42.0, solid(0xe8517f)).edge(0xffffff, 8.0);
    let tag = k.center("お知らせ", [540.0, 710.0], 42.0, 900, solid(0xffffff));
    let head = k.center("新しい絵ができました", [540.0, 830.0], 84.0, 900, solid(0x6a2b45)).edge(0xffffff, 10.0);
    let info = k.center("7月1日（土）より公開", [540.0, 926.0], 44.0, 700, solid(0x6a2b45));
    let id = k.center("@your_name", [540.0, 1000.0], 34.0, 500, solid(0xa05a78));
    k.put([back, pic, ribbon, tag, head, info, id]);
}

fn header(k: &mut Kit) {
    let back = k.rect("背景", [0.0, 0.0, 1500.0, 500.0], ramp("朝焼け")).lock();
    let wave = k.rect("背景の柄", [0.0, 0.0, 1500.0, 500.0], dots(Tile::Scales, 0xffffff, 0xffffff, 90.0)).lock().fade(0.16);
    k.put([back, wave]);
    for (i, (x, y, w, h, a)) in [(700.0, 70.0, 250.0, 340.0, -7.0), (1190.0, 76.0, 250.0, 340.0, 7.0), (930.0, 48.0, 280.0, 384.0, 0.0)].into_iter().enumerate() {
        let c = [grad(0xcfd9ff, 0xf3d9e8), grad(0xffe9c9, 0xffc4cf), grad(0xc9f0ea, 0xcfd9ff)][i];
        let l = k.slot(&format!("絵{}", [1, 3, 2][i]), [x, y, w, h], 12.0, c).edge(0xffffff, 10.0).drop(0x40306a, 0.35, 8.0, 16.0).turn(a);
        k.put([l]);
    }
    let name = k.text("あなたの名前", [70.0, 96.0], 80.0, 900, solid(0xffffff)).edge(0x5a4a9c, 8.0);
    let job = k.text("絵を描いています　お仕事受付中", [76.0, 222.0], 32.0, 700, solid(0x4a3a86));
    k.put([name, job]);
}

/// 次に出す年賀状の年。夏を過ぎたら、次の年にする。
fn new_year() -> i64 {
    let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 86_400);
    year_of(today + 180)
}
/// 1970年1月1日からの日数が、何年か。
fn year_of(mut day: i64) -> i64 {
    let mut y = 1970;
    loop {
        let n = if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 366 } else { 365 };
        if day < n || y > 9000 {
            return y;
        }
        day -= n;
        y += 1;
    }
}
#[test]
fn days_become_years() {
    assert_eq!([0, 364, 365, 20_818, 20_819].map(year_of), [1970, 1970, 1971, 2026, 2027]);
}

fn nenga(k: &mut Kit) {
    const RED: u32 = 0xc2302e;
    let m = 350.0 / 25.4;
    let (w, h) = (106.0 * m, 154.0 * m);
    let at = |x: f64, y: f64| [(x + 3.0) * m, (y + 3.0) * m];
    let year = new_year();
    let beast = ["子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥"][(year - 4).rem_euclid(12) as usize];
    let kanji: String = year.to_string().chars().map(|c| ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'][c as usize - '0' as usize]).collect();
    k.d.screens[0].background = Some(Color::hex(0xfbf5e9));
    let back = k.rect("背景の柄", [0.0, 0.0, w, h], dots(Tile::Scales, 0xf0d9b0, 0xfbf5e9, 9.0 * m)).lock().fade(0.7);
    let pic = k.slot("年賀状の絵", [0.0, 0.0, w, 114.0 * m], 0.0, sky([(0.0, 0xf7c873), (0.5, 0xf3a07a), (1.0, 0xfbe3c4)]));
    let gold = k.rect("金の線", [0.0, 113.2 * m, w, 0.9 * m], ramp("金"));
    let [px0, py0] = at(76.0, 7.0);
    let plate = k.round("題字の札", [px0, py0, 17.0 * m, 66.0 * m], 1.5 * m, glass(0xffffff, 0.93)).edge(RED, 0.5 * m);
    let head = k.vertical("謹賀新年", at(84.5 + 9.1, 10.5), 13.0 * m, 900, solid(RED));
    let side = k.vertical(&format!("{kanji}年　{beast}"), at(70.0, 11.0), 4.2 * m, 700, solid(0xffffff)).edge(RED, 0.7 * m);
    let words = k.text("旧年中は大変お世話になりました\n本年もどうぞよろしくお願いいたします", at(8.0, 117.0), 4.0 * m, 500, solid(0x3c2a20)).lines(1.6);
    let day = k.text("元旦", at(8.0, 133.0), 4.4 * m, 700, solid(RED));
    let name = k.text("あなたの名前", at(92.0, 133.0), 4.4 * m, 700, solid(0x3c2a20)).align(Align::End);
    k.put([back, pic, gold, plate, head, side, words, day, name]);
}

fn goods(k: &mut Kit) {
    const INK: u32 = 0x2b3350;
    const ACC: u32 = 0xe3577c;
    let back = k.rect("背景の柄", [0.0, 0.0, 1448.0, 2048.0], dots(Tile::Dots, 0xffe0ea, 0xfff7fa, 64.0)).lock();
    let top = k.rect("上の帯", [0.0, 0.0, 1448.0, 330.0], solid(INK)).lock();
    let line = k.rect("上の帯の線", [0.0, 330.0, 1448.0, 14.0], solid(ACC)).lock();
    let head = k.text("お品書き", [80.0, 70.0], 150.0, 900, solid(0xffffff)).lines(1.2);
    let event = k.text("イベントの名前　1日目", [1368.0, 84.0], 46.0, 700, solid(0xffffff)).align(Align::End);
    let place = k.text("東 A-00a", [1368.0, 158.0], 92.0, 900, solid(0xffd978)).align(Align::End).lines(1.2);
    k.put([back, top, line, head, event, place]);
    for (i, (tag, name, about, price)) in [
        ("新刊", "本の題名を入れます", "B5 / 24ページ / 全年齢", "500円"),
        ("既刊", "前に出した本の題名", "A5 / 36ページ / 全年齢", "700円"),
        ("グッズ", "アクリルキーホルダー", "6cm / 2種類", "800円"),
        ("グッズ", "ステッカーの組", "3枚入り", "300円"),
    ]
    .into_iter()
    .enumerate()
    {
        let (x, y) = (64.0 + (i % 2) as f64 * 676.0, 404.0 + (i / 2) as f64 * 770.0);
        let card = k.round("板", [x, y, 644.0, 730.0], 26.0, solid(0xffffff)).drop(0x7a3050, 0.2, 8.0, 18.0);
        let pic = k.slot(
            &format!("品物の絵{}", i + 1),
            [x + 28.0, y + 28.0, 588.0, 470.0],
            14.0,
            [grad(0xcfd9ff, 0xf3d9e8), grad(0xffe9c9, 0xffc4cf), grad(0xc9f0ea, 0xcfd9ff), grad(0xf7e0ff, 0xffe3d0)][i].to_owned(),
        );
        let wide = tag.chars().count() as f64 * 44.0 + 50.0;
        let chip = k.round("札", [x + 10.0, y + 10.0, wide, 72.0], 36.0, solid(if tag == "新刊" { ACC } else { INK })).edge(0xffffff, 6.0);
        let chip_t = k.center(tag, [x + 10.0 + wide / 2.0, y + 46.0], 42.0, 900, solid(0xffffff));
        let name = k.text(name, [x + 32.0, y + 516.0], 46.0, 900, solid(INK));
        let about = k.text(about, [x + 32.0, y + 594.0], 32.0, 500, solid(0x66708c));
        let price = k.text(price, [x + 612.0, y + 632.0], 60.0, 900, solid(ACC)).align(Align::End).lines(1.2);
        k.put([card, pic, chip, chip_t, name, about, price]);
    }
    let foot = k.center("サークル名　／　@your_name", [724.0, 1984.0], 44.0, 700, solid(INK));
    k.put([foot]);
}

/// 申し込みに要る画像を、ひと揃い並べる。
fn stamps(k: &mut Kit) {
    const WORDS: [(&str, u32); 8] = [
        ("おはよう", 0xff8a3c),
        ("ありがとう", 0xec4f86),
        ("了解！", 0x2f7fd6),
        ("おつかれさま", 0x35a06a),
        ("ごめんね", 0x7a6bd6),
        ("わーい！", 0xe8a200),
        ("えっ！？", 0xd8402f),
        ("おやすみ", 0x3c5aa8),
    ];
    let first = Screen { layers: vec![], ..k.d.screens[0].clone() };
    k.d.screens.clear();
    let add = |k: &mut Kit, name: String, pos: [i32; 2], w: u32, h: u32| {
        let id = k.d.new_id();
        k.d.screens.push(Screen { id, name, pos, width: w, height: h, stamp: true, background: None, ..first.clone() });
        k.at = k.d.screens.len() - 1;
    };
    for (i, (s, c)) in WORDS.into_iter().enumerate() {
        add(k, format!("{:02}", i + 1), [(i % 4) as i32 * 440, (i / 4) as i32 * 400], 370, 320);
        let size = (320.0 / s.chars().count() as f64).min(64.0);
        let t = k.center(s, [185.0, 268.0], size, 900, solid(c)).edge(0xffffff, 7.0);
        k.put([t]);
    }
    add(k, "main".into(), [0, 800], 240, 240);
    add(k, "tab".into(), [320, 800], 96, 74);
    k.at = 0;
}

fn thumb(k: &mut Kit) {
    let back = k.rect("背景", [0.0, 0.0, 1280.0, 720.0], grad(0xffe45c, 0xffb52e)).lock();
    let rays = k.figure("集中線", "集中線", [-160.0, -270.0, 1600.0, 1260.0], solid(0xffffff)).fade(0.55).lock();
    let pic = k.slot("見せたい絵", [690.0, 60.0, 530.0, 600.0], 28.0, grad(0xcfd9ff, 0xf3d9e8)).edge(0xffffff, 14.0).drop(0x7a3c00, 0.4, 10.0, 18.0).turn(3.0);
    let tag = k.round("札", [56.0, 64.0, 330.0, 82.0], 14.0, solid(0xe23b4e));
    let word = k.center("描き方の解説", [221.0, 105.0], 44.0, 900, solid(0xffffff));
    let head = k.text("3分で\n描ける！", [48.0, 176.0], 172.0, 900, solid(0xffffff)).lines(1.16).style("二重フチ", 2.2);
    let base = k.rect("下の帯", [0.0, 612.0, 1280.0, 108.0], glass(0x1b2057, 0.92));
    let foot = k.text("はじめての人向け・道具はsai2だけ", [56.0, 634.0], 46.0, 700, solid(0xffffff));
    k.put([back, rays, pic, base, tag, word, head, foot]);
}

fn story(k: &mut Kit) {
    let back = k.rect("背景", [0.0, 0.0, 1080.0, 1920.0], ramp("夕焼け")).lock();
    let stars = k
        .rect("背景の柄", [0.0, 0.0, 1080.0, 1920.0], Fill::Pattern { tile: Tile::Stars, a: Color::WHITE, b: Color([255, 255, 255, 0]), size: 120.0, angle: 0.0 })
        .lock()
        .fade(0.18);
    let small = k.center("ひとこと添える言葉", [540.0, 250.0], 46.0, 700, solid(0xffffff));
    let head = k.center("今日の一枚", [540.0, 350.0], 130.0, 900, solid(0xffffff)).drop(0x2c1258, 0.5, 6.0, 14.0);
    let card = k.round("白い台紙", [110.0, 480.0, 860.0, 1060.0], 30.0, solid(0xffffff)).drop(0x2c1258, 0.45, 14.0, 34.0);
    let pic = k.slot("見せたい絵", [150.0, 520.0, 780.0, 880.0], 14.0, grad(0xcfd9ff, 0xf3d9e8));
    let name = k.text("絵の題名", [150.0, 1432.0], 48.0, 900, solid(0x3b2a5c)).lines(1.2);
    let date = k.text("2026.7.1", [930.0, 1442.0], 34.0, 500, solid(0x8a7bb0)).align(Align::End);
    let more = k.round("案内の板", [270.0, 1622.0, 540.0, 96.0], 48.0, solid(0xffffff));
    let word = k.center("続きはプロフィールから", [540.0, 1670.0], 38.0, 700, solid(0x5a3a8c));
    k.put([back, stars, small, head, card, pic, name, date, more, word]);
}

// ---- 印刷

fn poster(k: &mut Kit) {
    let pic = k.slot("メインの絵", [0.0, 0.0, 2480.0, 2500.0], 0.0, sky([(0.0, 0xbfe3f5), (0.6, 0xfbe4ea), (1.0, 0xffd9b8)]));
    let base = k.rect("下の面", [0.0, 2440.0, 2480.0, 1068.0], solid(0xfffaf2));
    let rule = k.rect("色の帯", [0.0, 2440.0, 2480.0, 26.0], solid(0xe2725b));
    let head = k.vertical("ひかりの\n絵画展", [2240.0, 180.0], 300.0, 900, solid(0xffffff)).lines(1.25).edge(0xe2725b, 18.0);
    let sub = k.text("作家名　個展", [180.0, 2560.0], 96.0, 700, solid(0x3a2c26));
    let en = k.text("SOLO EXHIBITION", [184.0, 2700.0], 60.0, 500, solid(0xe2725b));
    let date = k.text("7.1 土 ― 7.9 日", [180.0, 2830.0], 190.0, 900, solid(0x3a2c26)).lines(1.2);
    let time = k.text("11:00 ― 19:00（最終日は17:00まで）　入場無料", [184.0, 3090.0], 62.0, 500, solid(0x3a2c26));
    let line = k.rect("区切りの線", [180.0, 3206.0, 2120.0, 4.0], solid(0xc9b8a4));
    let place = k.text("会場の名前", [180.0, 3246.0], 72.0, 700, solid(0x3a2c26));
    let addr = k.text("東京都○○区○○ 1-2-3　○○駅から歩いて5分", [2300.0, 3262.0], 50.0, 400, solid(0x3a2c26)).align(Align::End);
    k.put([pic, base, rule, head, sub, en, date, time, line, place, addr]);
}

fn card(k: &mut Kit) {
    // 1mmあたりの画素の数。左上の塗り足し3mmの内側から数える
    let m = 350.0 / 25.4;
    let at = |x: f64, y: f64, w: f64, h: f64| [(x + 3.0) * m, (y + 3.0) * m, w * m, h * m];
    let to = |x: f64, y: f64| [(x + 3.0) * m, (y + 3.0) * m];
    let pt = |v: f64| v * 0.3528 * m;
    k.d.screens[0].name = "表".into();
    let side = k.rect("横の柄", at(-3.0, -3.0, 13.0, 61.0), dots(Tile::Rings, 0xffffff, 0x3f6f8f, 5.0 * m));
    let face = k.round_slot("アイコンの絵", at(65.0, 8.0, 18.0, 18.0), grad(0xcfe4f0, 0xf3d9e8));
    let job = k.text("イラストレーター", to(17.0, 9.0), pt(8.0), 500, solid(0x3f6f8f));
    let name = k.text("名前 なまえ", to(16.8, 13.0), pt(19.0), 900, solid(0x24323c));
    let en = k.text("YOUR NAME", to(17.0, 23.5), pt(7.0), 500, solid(0x7d8e98));
    let line = k.rect("線", at(17.0, 31.0, 66.0, 0.25), solid(0xb9c6cd));
    let info = k.text("Mail　name@example.com\nWeb　https://example.com\nX　@your_name", to(17.0, 33.5), pt(7.5), 500, solid(0x24323c)).lines(1.6);
    k.put([side, face, job, name, en, line, info]);
    k.next("裏");
    k.d.screens[1].background = Some(Color::hex(0x3f6f8f));
    let back = k.rect("背景の柄", at(-3.0, -3.0, 97.0, 61.0), dots(Tile::Rings, 0xffffff, 0x3f6f8f, 9.0 * m)).lock().fade(0.35);
    let plate = k.round("白い板", at(20.5, 17.5, 50.0, 20.0), 2.0 * m, solid(0xffffff));
    let logo = k.center("屋号やロゴ", [48.5 * m, 30.5 * m], pt(17.0), 900, solid(0x3f6f8f));
    k.put([back, plate, logo]);
}

// ---- 漫画・同人

fn manga(k: &mut Kit) {
    let m = 600.0 / 25.4;
    k.d.screens[0].name = "1ページ目".into();
    // B4の原稿用紙で一般的な大きさ。絵や文字は、内側の枠（180×270mm）に収めると切れない
    let (x0, y0, w, h) = (38.5, 47.0, 180.0, 270.0);
    let at = |x: f64, y: f64, w: f64, h: f64| [(x0 + x) * m, (y0 + y) * m, w * m, h * m];
    let gray = solid(0xf1f1f1);
    let (gx, gy) = (2.5, 6.0);
    let a = (h - gy * 2.0) / 3.0;
    let cells = [
        (0.0, 0.0, w, a * 0.95),
        (w * 0.44 + gx, a * 0.95 + gy, w * 0.56 - gx, a * 1.1),
        (0.0, a * 0.95 + gy, w * 0.44, a * 1.1),
        (w * 0.6 + gx, a * 2.05 + gy * 2.0, w * 0.4 - gx, a * 0.95),
        (0.0, a * 2.05 + gy * 2.0, w * 0.6, a * 0.95),
    ];
    // 読む順（右上から）に番号を付ける。一番上に見える物が1コマ目になるよう、後ろから置く
    for (i, (x, y, w, h)) in cells.into_iter().enumerate().rev() {
        let mut l = k.slot(&format!("{}コマ目", i + 1), at(x, y, w, h), 0.0, gray);
        // 角をとがらせたいので、部品の縁取りではなく、絵の上に重ねる線にする
        let mut line = Shape { fill: Fill::None, ..l.slot().expect("枠を作った").1.clone() };
        (line.w, line.h) = (line.w.round(), line.h.round());
        let mut line = Layer { name: "枠の線".into(), xf: l.slot().expect("枠を作った").0.xf, ..Layer::new(k.d.new_id(), Content::Shape(line)) };
        line.effects.strokes.push(Stroke { color: Color::BLACK, width: 0.8 * m, corner: Corner::Sharp });
        if let Content::Folder(f) = &mut l.content {
            f.children.push(line);
        }
        k.put([l]);
    }
    for (x, y, w, h, s, words) in [
        (132.0, 8.0, 38.0, 54.0, "丸いふきだし", "ここに\nせりふを\n入れます"),
        (10.0, 100.0, 32.0, 46.0, "丸いふきだし", "右から左へ\n読みます"),
        (118.0, 200.0, 50.0, 54.0, "叫び", "ええっ！"),
    ] {
        let b = k.figure("ふきだし", s, at(x, y, w, h), solid(0xffffff)).edge(0x000000, 0.5 * m);
        // 縦書きは、右上が始まり。真ん中に来るように、行の数だけ右へずらす
        let (n, size) = (words.lines().count() as f64, if s == "叫び" { 8.0 } else { 5.4 } * m);
        let long = words.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
        let c = [(x0 + x + w / 2.0) * m, (y0 + y + h * if s == "叫び" { 0.5 } else { 0.45 }) * m];
        let t = k.vertical(words, [c[0] + size * 1.4 * n / 2.0, c[1] - size * long / 2.0], size, 700, solid(0x000000));
        let b = k.folder("せりふ", vec![b, t]);
        k.put([b]);
    }
    let sound = k.vertical("ドン", [(x0 + 92.0) * m, (y0 + 200.0) * m], 24.0 * m, 900, solid(0x000000)).edge(0xffffff, 1.2 * m).turn(8.0);
    let mut lines = vec![];
    for (name, x, y, w, h) in [("仕上がり線（220×310mm）", 18.5, 27.0, 220.0, 310.0), ("内側の枠（180×270mm）", x0, y0, 180.0, 270.0)] {
        let mut l = k.rect(name, [x * m, y * m, w * m, h * m], solid(0x5ab4e6));
        if let Content::Shape(s) = &mut l.content {
            s.line = Some(0.3 * m);
        }
        lines.push(l);
    }
    let lines = k.folder("印刷の目安の線（確かめる時だけ表示）", lines).hide().lock();
    k.put([sound, lines]);
}

/// 同人誌の表紙の形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    pub a5: bool,
    /// 裏表紙と背も、続けて作る
    pub full: bool,
    /// 背の幅（mm）
    pub spine: f64,
    /// 右とじ（縦書きの漫画や小説）か
    pub right: bool,
}
impl Default for Cover {
    fn default() -> Self {
        Cover { a5: false, full: false, spine: 5.0, right: true }
    }
}
impl Cover {
    /// 仕上がりの幅と高さ（mm）
    fn size(self) -> [f64; 2] {
        if self.a5 { [148.0, 210.0] } else { [182.0, 257.0] }
    }
    pub fn build(self, font: &str) -> Document {
        let [w, h] = self.size();
        let mut s = paper(if self.full { w * 2.0 + self.spine } else { w }, h, 350.0, 3.0);
        if self.full {
            s.print.iter_mut().for_each(|p| p.spine = self.spine);
        }
        let mut d = Document::new("同人誌の表紙", s.width, s.height, s.background);
        d.screens[0].print = s.print;
        let mut k = Kit { d, font: font.into(), at: 0 };
        self.make(&mut k);
        k.d
    }
    fn make(self, k: &mut Kit) {
        let [w, h] = self.size();
        if !self.full {
            return front(k, [-3.0, 0.0, w, w + 3.0], h);
        }
        // 右とじの本は、広げて外から見ると、表紙が左になる
        let (far, sp) = (w + self.spine, self.spine);
        let (face, back) = if self.right { ([-3.0, 0.0, w, w], [far, far, far + w, far + w + 3.0]) } else { ([far, far, far + w, far + w + 3.0], [-3.0, 0.0, w, w]) };
        front(k, face, h);
        rear(k, back, h);
        let m = 350.0 / 25.4;
        let band = k.rect("背", [(w + 3.0) * m, 0.0, sp * m, (h + 6.0) * m], solid(0x33276b));
        k.put([band]);
        if sp >= 4.0 {
            let size = (sp * 0.6).min(7.0);
            let t = k.vertical("題名を縦書きで　作者の名前", [(w + 3.0 + sp / 2.0 + size * 0.7) * m, 20.0 * m], size * m, 700, solid(0xffffff));
            k.put([t]);
        }
    }
}
/// 背の幅を変え、右側にある物をずらす。
pub fn change_spine(d: &mut Document, screen: Id, mm: f64) {
    let Some(s) = d.screen_mut(screen) else { return };
    let (Some(p), Some(r)) = (s.print, s.spine().map(|r| r - s.origin())) else { return };
    let by = (p.px(mm) - p.px(p.spine)).round();
    s.print = Some(Print { spine: mm, ..p });
    s.width = (s.width as f64 + by).clamp(1.0, 16384.0) as u32;
    for l in &mut s.layers {
        let b = crate::decor::room(l);
        let x = if matches!(l.content, Content::Text(_)) { l.xf.x } else { b.center().x };
        if let Content::Shape(a) = &mut l.content
            && (b.x0 - r.x0).abs() < 2.0
            && (b.x1 - r.x1).abs() < 2.0
        {
            a.w = (a.w + by / l.xf.sx.abs().max(1e-6)).max(1.0);
        } else if x >= r.x1 - 2.0 {
            l.translate(Vec2::new(by, 0.0));
        } else if x > r.x0 {
            l.translate(Vec2::new((by / 2.0).round(), 0.0));
        }
    }
}

fn cover(k: &mut Kit) {
    Cover::default().make(k);
}
fn cover_full(k: &mut Kit) {
    k.d.screens[0].print.iter_mut().for_each(|p| p.spine = 5.0);
    Cover { full: true, ..Default::default() }.make(k);
}
/// 表紙の面。`x`は、絵の左端・仕上がりの左右・絵の右端（mm）。
fn front(k: &mut Kit, [x0, a, b, x1]: [f64; 4], height: f64) {
    let m = 350.0 / 25.4;
    // 文字の場所と大きさは、B5での数字を、本の大きさに合わせて縮める
    let s = (b - a) / 182.0;
    let h = (height + 6.0) * m;
    let at = |x: f64, y: f64| [(a + 3.0 + x * s) * m, (3.0 + y * s) * m];
    let pt = |v: f64| v * s * m;
    let (left, wide) = ((x0 + 3.0) * m, (x1 - x0) * m);
    let pic = k.slot("表紙の絵", [left, 0.0, wide, h], 0.0, sky([(0.0, 0x33276b), (0.5, 0xb55b98), (1.0, 0xffc59a)]));
    let dark = k.rect("文字を読みやすくする影", [left, h * 0.7, wide, h * 0.3], shade(0x33276b, 0.6)).lock();
    let [bx, _] = at(140.0, 0.0);
    let band = k.rect("題名の帯", [bx, 0.0, pt(34.0), pt(176.0)], glass(0xffffff, 0.92));
    let head = k.vertical("題名を縦書きで", at(140.0 + 17.0 + 12.6, 14.0), pt(18.0), 900, solid(0x33276b));
    let sub = k.vertical("― 副題を入れます ―", at(136.0, 17.0), pt(6.5), 700, solid(0xffffff));
    let name = k.text("作者の名前", at(13.0, 227.0), pt(11.0), 900, solid(0xffffff));
    let circle = k.text("サークル名", at(13.0, 242.0), pt(6.0), 500, solid(0xffffff));
    let no = k.center("vol.1", at(157.0, 184.0), pt(9.0), 700, solid(0xffffff));
    k.put([pic, dark, band, head, sub, name, circle, no]);
}
/// 裏表紙の面。
fn rear(k: &mut Kit, [x0, a, b, x1]: [f64; 4], height: f64) {
    let m = 350.0 / 25.4;
    let s = (b - a) / 182.0;
    let mid = (a + b) / 2.0 + 3.0;
    let pic = k.slot("裏表紙の絵", [(x0 + 3.0) * m, 0.0, (x1 - x0) * m, (height + 6.0) * m], 0.0, grad(0x4a3a86, 0xb55b98));
    let small = k.slot("小さな絵", [(mid - 30.0 * s) * m, 80.0 * s * m, 60.0 * s * m, 60.0 * s * m], 30.0 * s * m, grad(0xffd9c0, 0xffb0c8)).edge(0xffffff, 1.2 * s * m);
    let name = k.center("サークル名", [mid * m, 168.0 * s * m], 7.0 * s * m, 700, solid(0xffffff));
    k.put([pic, small, name]);
}

// ---- アイコン・スライド

fn app_icon(k: &mut Kit) {
    let base = k.round("土台", [64.0, 64.0, 896.0, 896.0], 200.0, grad(0x7c8cff, 0x4a2fb0)).drop(0x0c0830, 0.35, 14.0, 24.0);
    let mut light = k.oval("上の光", [-80.0, -420.0, 1184.0, 900.0], glass(0xffffff, 0.16));
    light.clip = true;
    let glow = k.figure("きらめき", "きらめき", [232.0, 220.0, 560.0, 560.0], grad(0xfff6bf, 0xffc53d)).glow(0xffe27a, 60.0).drop(0x24106a, 0.5, 14.0, 18.0);
    let small = k.figure("小さなきらめき", "きらめき", [690.0, 650.0, 160.0, 160.0], solid(0xffffff));
    k.put([base, light, glow, small]);
}

fn slides(k: &mut Kit) {
    const INK: u32 = 0x23304d;
    const ACC: u32 = 0xf2785c;
    k.d.screens[0].name = "表紙".into();
    k.d.screens[0].background = Some(Color::hex(0xf7f3ea));
    let pic = k.slot("表紙の絵", [1060.0, 0.0, 860.0, 1080.0], 0.0, grad(0xbfe0ee, 0xfadfd5));
    let mark = k.rect("印", [140.0, 330.0, 120.0, 14.0], solid(ACC));
    let head = k.text("発表の題名を\nここに入れます", [136.0, 380.0], 104.0, 900, solid(INK)).lines(1.35);
    let who = k.text("名前　／　2026年7月1日", [140.0, 720.0], 38.0, 500, solid(0x66718a));
    k.put([pic, mark, head, who]);

    k.next("箇条書き");
    let head = k.text("伝えたいことを3つまで", [136.0, 96.0], 72.0, 900, solid(INK)).lines(1.2);
    let mark = k.rect("印", [140.0, 214.0, 120.0, 10.0], solid(ACC));
    k.put([head, mark]);
    for (i, (a, b)) in [
        ("見出しを短く書く", "説明は1行か2行にすると、読みやすくなります。"),
        ("絵や図を入れる", "文字だけより、早く伝わります。"),
        ("最後にまとめる", "次にしてほしいことを書きます。"),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 310.0 + i as f64 * 230.0;
        let base = k.round("板", [140.0, y, 1640.0, 196.0], 20.0, solid(0xffffff)).drop(0x6b5a38, 0.18, 6.0, 16.0);
        let dot = k.oval("丸", [184.0, y + 48.0, 100.0, 100.0], solid(ACC));
        let n = k.center(&(i + 1).to_string(), [234.0, y + 98.0], 54.0, 900, solid(0xffffff));
        let a = k.text(a, [336.0, y + 34.0], 48.0, 900, solid(INK)).lines(1.2);
        let b = k.text(b, [336.0, y + 106.0], 34.0, 500, solid(0x66718a)).lines(1.2);
        let l = k.part(&format!("項目{}", i + 1), vec![base, dot, n, a, b], false, "");
        k.put([l]);
    }

    k.next("絵と説明");
    let pic = k.slot("見せたい絵", [140.0, 140.0, 860.0, 800.0], 24.0, grad(0xbfe0ee, 0xfadfd5));
    let mark = k.rect("印", [1090.0, 250.0, 120.0, 10.0], solid(ACC));
    let head = k.text("絵の説明", [1086.0, 290.0], 72.0, 900, solid(INK)).lines(1.2);
    let text = k.text("左の枠に、絵や写真を\n入れます。\n\n右側には、見てほしい所を\n短く書きます。", [1090.0, 420.0], 42.0, 500, solid(0x4a566f)).lines(1.7);
    k.put([pic, mark, head, text]);
}
