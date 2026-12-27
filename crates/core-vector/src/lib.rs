//! 预设驱动矢量化（二值墨迹掩码 -> 固定仿射映射到字身 -> kurbo 轮廓与 SVG）。

mod contours;
mod groups;
mod params;
mod preview;
mod svg_io;
mod vector;

pub use contours::{orient_nonzero, point_in_poly, signed_area, write_glyph_svg};
pub use groups::{StrokeGroup, hit_stroke_group, remove_stroke_groups, stroke_groups};
pub use params::{VectorParams, params_for_preset};
pub use preview::render_bez_mask;
pub use svg_io::{SVG_BASELINE_Y, SvgParseError, svg_to_bez};
pub use vector::{
    VectorError, VectorizedGlyph, photo_initial_layout, standard_glyph_layout,
    vectorize_cell, vectorize_photo_mask,
};
