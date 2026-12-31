//! 作品のデータと編集操作。画面にもOSにも依存しない。

mod blend;
pub mod brush;
mod cells;
mod cut;
mod document;
mod figure;
mod finish;
mod history;
mod join;
mod letter;
mod link;
mod motion;
mod part;
mod slot;
pub mod stock;
mod style;
mod tile;
mod transform;
mod variant;

pub use blend::BlendMode;
pub use cells::*;
pub use cut::{Cut, Cutout, Guess, Spot};
pub use document::*;
pub use figure::{draft, figure};
pub use finish::{Coat, Finish, FinishKind, Recipe, recipes};
pub use history::History;
pub use join::Join;
pub use kurbo;
pub use letter::{Bend, Bender, Curve, Mark};
pub use link::Link;
pub use motion::*;
pub use part::*;
pub use style::*;
pub use tile::{TILES, Tile};
pub use variant::{Mix, Pick, Variant, plain_name};
