//! 作品のデータと編集操作。画面にもOSにも依存しない。

mod blend;
mod document;
mod history;
mod style;
mod transform;

pub use blend::BlendMode;
pub use document::*;
pub use history::History;
pub use kurbo;
pub use style::*;
