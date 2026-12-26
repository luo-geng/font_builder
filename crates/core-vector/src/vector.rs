use image::GrayImage;
use kurbo::BezPath;
use visioncortex::{BinaryImage, PathSimplifyMode};

use core_model::is_cjk_or_fullwidth;
use core_template::{CellToEm, get_preset};

use crate::contours::{SubPath, from_compound, orient_nonzero, subpaths_to_bez, write_glyph_svg};
use crate::params::params_for_preset;
use crate::svg_io::SVG_BASELINE_Y;

#[derive(Debug, thiserror::Error)]
pub enum VectorError {
    #[error("未知预设 {0}")]
    UnknownPreset(String),
    #[error("输入二值图像尺寸无效")]
    EmptyInput,
}

#[derive(Debug)]
pub struct VectorizedGlyph {
    /// TrueType 坐标（Y 向上、基线 y=0）的矢量轮廓，用于预览与字体编译。
    pub bez_path: BezPath,
    /// 写入 glyphs/ 目录的标准 SVG 字符串（Y 向下，viewBox 0 0 1000 1050）。
    pub svg: String,
    /// 默认字宽（汉字/全角 1000，半角按墨迹宽 + 左右边距计算）。
    pub advance_width: u16,
    pub non_empty: bool,
}

/// 矢量化一个格子二值墨迹掩码。
/// `ink_mask` 约定：像素值 `255`（非 0）= 墨迹，`0` = 纸面空白（与 imageproc 前景约定一致）。
/// 核心规则：采用**格子内切框到字身框的固定仿射映射**（CellToEm），不按墨迹外接框拉伸，
/// 因此句号与汉字的比例、字母下伸、基线位置都被原样保留。
pub fn vectorize_cell(
    ink_mask: &GrayImage,
    ch: char,
    preset_id: &str,
    row: u16,
    col: u16,
) -> Result<VectorizedGlyph, VectorError> {
    let preset = get_preset(preset_id).ok_or_else(|| VectorError::UnknownPreset(preset_id.to_string()))?;
    let (w, h) = ink_mask.dimensions();
    if w == 0 || h == 0 || w != h {
        return Err(VectorError::EmptyInput);
    }
    let map = CellToEm::for_cell(&preset, row, col);
    vectorize_with_map(ink_mask, ch, preset_id, &map)
}

fn vectorize_with_map(
    ink_mask: &GrayImage,
    ch: char,
    preset_id: &str,
    map: &CellToEm,
) -> Result<VectorizedGlyph, VectorError> {
    let (w, h) = ink_mask.dimensions();
    let params = params_for_preset(preset_id);
    let mut bin = BinaryImage::new_w_h(w as usize, h as usize);
    for y in 0..h {
        for x in 0..w {
            if ink_mask.get_pixel(x, y).0[0] > 0 {
                bin.set_pixel(x as usize, y as usize, true);
            }
        }
    }

    let mut subpaths: Vec<SubPath> = Vec::new();

    // 4 连通聚类（与经典轮廓描边一致，防止对角接触的独立笔画粘在一起），cutout 层级由洞轮廓方向保证。
    let clusters = bin.to_clusters(false);
    for cluster in clusters.iter() {
        if cluster.size() < params.filter_speckle {
            continue;
        }
        let cp = cluster.to_compound_path(
            PathSimplifyMode::Spline,
            params.corner_threshold_rad,
            params.segment_length_px,
            params.max_iterations,
            params.splice_threshold_rad,
        );
        subpaths.extend(from_compound(&cp, map));
    }

    finish_subpaths(subpaths, ch)
}

pub fn default_advance_fallback(ch: char) -> u16 {
    if ch == ' ' { 500 } else if is_cjk_or_fullwidth(ch) { 1000 } else { 500 }
}

/// 单张图片替换（外部 JPG/PNG 二值化并裁成正方形墨迹图后的矢量化）：
/// 同样使用正方形固定比例与基线参考位置映射（不做各向异性拉伸），大小高低可在检查器里再微调。
pub fn vectorize_square_image(ink_mask: &GrayImage, ch: char) -> Result<VectorizedGlyph, VectorError> {
    let (w, h) = ink_mask.dimensions();
    if w == 0 || w != h { return Err(VectorError::EmptyInput); }
    let s = w as f64;
    let map = CellToEm {
        scale: 860.0 / s,
        inner_side_px: s,
        baseline_v_px: s * 0.82,
    };
    vectorize_with_map(ink_mask, ch, "patch_a4", &map)
}

fn finish_subpaths(mut subpaths: Vec<SubPath>, ch: char) -> Result<VectorizedGlyph, VectorError> {
    orient_nonzero(&mut subpaths);
    subpaths.retain(|sp| sp.segs.len() >= 2);
    if subpaths.is_empty() {
        return Ok(VectorizedGlyph {
            bez_path: BezPath::new(), svg: String::new(),
            advance_width: default_advance_fallback(ch), non_empty: false,
        });
    }

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for sp in &subpaths {
        for p in sp.sample_polyline() {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
        }
    }

    let advance_width: u16;
    if is_cjk_or_fullwidth(ch) {
        advance_width = 1000;
    } else {
        let lsb = 45.0;
        let dx = lsb - min_x;
        for sp in &mut subpaths { sp.translate(dx, 0.0); }
        advance_width = ((max_x - min_x) + 2.0 * lsb).round().clamp(50.0, 1500.0) as u16;
    }

    let bez = subpaths_to_bez(&subpaths);
    let svg = write_glyph_svg(&bez, SVG_BASELINE_Y);
    Ok(VectorizedGlyph { bez_path: bez, svg, advance_width, non_empty: true })
}
