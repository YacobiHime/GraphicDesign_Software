//! 動く立ち絵の、動きと曲げ方の計算。
//!
//! 作品や画面のことは何も知らない。ソフトの見本と、Webのゲームに入れる部品（`gd-figure`）の両方が、これを使う。

mod actor;
mod cg;
mod motion;
mod rig;

pub use actor::*;
pub use cg::*;
pub use motion::*;
pub use rig::{Anchors, Has, Skin, Worn};
