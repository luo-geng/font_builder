//! TrueType 字体编译（kurbo 三次转二次 + write-fonts 组表）。

mod compile;
mod convert;

pub use compile::{FontError, FontMetricsInput, GlyphInput, compile_ttf};
pub use convert::{apply_adjustment, collect_project_glyphs, to_quadratic_bezpath};
