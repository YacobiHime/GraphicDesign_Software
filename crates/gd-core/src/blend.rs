//! 合成モード。名前はsai2、括弧内はPhotoshopの呼び名に合わせる。

use serde::{Deserialize, Serialize};

macro_rules! modes {
    ($($id:ident $name:literal $ps:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum BlendMode { #[default] Normal, $($id),* }
        impl BlendMode {
            pub const ALL: &[BlendMode] = &[BlendMode::Normal, $(BlendMode::$id),*];
            /// 画面に出す名前（sai2の呼び名を優先）
            pub fn name(self) -> &'static str { match self { Self::Normal => "通常", $(Self::$id => $name),* } }
            /// Photoshopでの呼び名
            pub fn photoshop_name(self) -> &'static str { match self { Self::Normal => "通常", $(Self::$id => $ps),* } }
        }
    };
}

modes! {
    PassThrough "通過" "通過",
    Multiply "乗算" "乗算",
    Screen "スクリーン" "スクリーン",
    Overlay "オーバーレイ" "オーバーレイ",
    LinearDodge "発光" "覆い焼き（リニア）- 加算",
    LinearBurn "陰影" "焼き込み（リニア）",
    LinearLight "明暗" "リニアライト",
    ColorDodge "覆い焼き" "覆い焼きカラー",
    ColorBurn "焼き込み" "焼き込みカラー",
    VividLight "焼き・覆い" "ビビッドライト",
    SoftLight "ソフトライト" "ソフトライト",
    HardLight "ハードライト" "ハードライト",
    PinLight "ピンライト" "ピンライト",
    HardMix "ハードミックス" "ハードミックス",
    Darken "比較（暗）" "比較（暗）",
    Lighten "比較（明）" "比較（明）",
    DarkerColor "カラー比較（暗）" "カラー比較（暗）",
    LighterColor "カラー比較（明）" "カラー比較（明）",
    Difference "差の絶対値" "差の絶対値",
    Exclusion "除外" "除外",
    Subtract "減算" "減算",
    Divide "除算" "除算",
    Hue "色相" "色相",
    Saturation "彩度" "彩度",
    Color "カラー" "カラー",
    Luminosity "輝度" "輝度",
}

impl BlendMode {
    /// 不透明度の代わりに「塗り」で効き目を弱めるモード。Photoshopの特別な8つと同じ。
    pub fn uses_fill(self) -> bool {
        use BlendMode::*;
        matches!(self, ColorBurn | LinearBurn | ColorDodge | LinearDodge | VividLight | LinearLight | HardMix | Difference)
    }
}
