//! TrueType 字体编译（kurbo 三次转二次 + write-fonts 组表）。

mod compile;
mod convert;
mod gpos;
pub mod kerning;

pub use compile::{FontError, FontMetricsInput, GlyphInput, compile_ttf};
pub use convert::{
    adjustment_matrix, apply_adjustment, bake_into_base, collect_project_glyphs,
    migrate_center_adjust_model, standardize_adjustment, to_quadratic_bezpath,
};
pub use kerning::{auto_kern_pairs, is_kern_candidate_char};
