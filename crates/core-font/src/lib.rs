//! TrueType 字体编译（kurbo 三次转二次 + write-fonts 组表）。

mod compile;
mod convert;
mod gpos;
pub mod kerning;

pub use compile::{FontError, FontMetricsInput, GlyphInput, compile_ttf};
pub use convert::{adjustment_affine, apply_adjustment, collect_project_glyphs, to_quadratic_bezpath};
pub use kerning::{auto_kern_pairs, is_kern_candidate_char};
