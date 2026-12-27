use image::GrayImage;
use kurbo::{Affine, BezPath, Shape};
use visioncortex::{BinaryImage, PathSimplifyMode};

use core_model::{HALF_GLYPH_LSB, default_advance_fallback, is_cjk_or_fullwidth, natural_advance_for_ink};
use core_template::{CellToEm, get_preset};

use crate::contours::{SubPath, from_compound, orient_nonzero, subpaths_to_bez, write_glyph_svg};
use crate::params::{VectorParams, params_for_preset};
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
    let subpaths = trace_clean_subpaths(ink_mask, &params_for_preset(preset_id), &map);
    finish_cell_subpaths(subpaths, ch)
}

fn trace_clean_subpaths(
    ink_mask: &GrayImage,
    params: &VectorParams,
    map: &CellToEm,
) -> Vec<SubPath> {
    let (w, h) = ink_mask.dimensions();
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
    orient_nonzero(&mut subpaths);
    subpaths.retain(|sp| sp.segs.len() >= 2);
    subpaths
}

fn finish_cell_subpaths(mut subpaths: Vec<SubPath>, ch: char) -> Result<VectorizedGlyph, VectorError> {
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

    if !is_cjk_or_fullwidth(ch) {
        let dx = HALF_GLYPH_LSB - min_x;
        for sp in &mut subpaths { sp.translate(dx, 0.0); }
    }
    let advance_width = natural_advance_for_ink(ch, max_x - min_x);
    let bez = subpaths_to_bez(&subpaths);
    let svg = write_glyph_svg(&bez, SVG_BASELINE_Y);
    Ok(VectorizedGlyph { bez_path: bez, svg, advance_width, non_empty: true })
}

/// 单字拍照导入的第一步：把方形二值墨迹图映射到中性字身坐标。
/// 固定映射：正方形宽 = 1000 单位、墨迹中心在 (500, 0)，等比缩放绝不拉伸纵横比；
/// 只做轮廓清理与环绕方向校正，不做按字符类别的横向左移（不猜测照片内容）。
pub fn vectorize_photo_mask(ink_mask: &GrayImage) -> Result<VectorizedGlyph, VectorError> {
    let (w, h) = ink_mask.dimensions();
    if w == 0 || w != h {
        return Err(VectorError::EmptyInput);
    }
    let s = w as f64;
    let map = CellToEm { scale: 1000.0 / s, inner_side_px: s, baseline_v_px: s * 0.5 };
    let subpaths = trace_clean_subpaths(ink_mask, &params_for_preset(core_template::PATCH_A4_ID), &map);
    if subpaths.is_empty() {
        return Ok(VectorizedGlyph {
            bez_path: BezPath::new(), svg: String::new(), advance_width: 1000, non_empty: false,
        });
    }
    let bez = subpaths_to_bez(&subpaths);
    let svg = write_glyph_svg(&bez, SVG_BASELINE_Y);
    Ok(VectorizedGlyph { bez_path: bez, svg, advance_width: 1000, non_empty: true })
}

/// 按用户明确输入字符的 Unicode 类别给出初始目标字高 `target_h` 与底边高度 `y_bottom`（纯规则表，零 OCR）。
fn photo_target_height_bottom(ch: char) -> (f64, f64) {
    // 仅用于「是否按汉字 760 字高落位」的标点排除；全角字宽仍由 is_cjk_or_fullwidth 决定
    let is_zh_punct_for_height = matches!(ch as u32, 0x3000..=0x303F | 0xFF01..=0xFF65) || matches!(ch, '\u{2014}' | '\u{2026}' | '\u{2018}'..='\u{201D}' | '\u{00B7}');
    let cjk_ideograph_like = is_cjk_or_fullwidth(ch) && !is_zh_punct_for_height;
    if cjk_ideograph_like {
        (760.0, 0.0)
    } else if matches!(ch, '，' | ',' | '、') {
        (95.0, -70.0)
    } else if matches!(ch, '.' | '。' | '·' | '•') {
        (85.0, 0.0)
    } else if matches!(ch, '\'' | '‘' | '’' | '"' | '“' | '”') {
        (140.0, 540.0)
    } else if matches!(ch, '-' | '–' | '—' | '－') {
        (70.0, 210.0)
    } else if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
        (680.0, 0.0)
    } else if ch.is_ascii_lowercase() {
        if matches!(ch, 'g' | 'p' | 'q' | 'y') {
            // 整体高度 = x 字高(约470) + 下伸(约190)，底放在 -190 时顶自然落在 +470 腰线附近
            (660.0, -190.0)
        } else if ch == 'j' {
            (680.0, -190.0)
        } else if matches!(ch, 'b' | 'd' | 'f' | 'h' | 'k' | 'l') {
            (680.0, 0.0)
        } else {
            (460.0, 0.0)
        }
    } else {
        (560.0, 0.0)
    }
}

/// 单字拍照导入的第二步：根据【用户在界面上明确输入的字符】把中性基准轮廓摆放到合适字身位置，
/// 返回 `(落位后的基准轮廓 placed_bez, 默认 advance_width)`。
/// 只用字符的 Unicode 类别设定初始字高与基线（零 OCR，不识别照片内容），且作为基准轮廓落位后，
/// 后续滑块的 scale 默认从 1.0 起步（不触及 entry.scale 的 0.2..3.0 钳制），调大小就是真实百分比。
pub fn photo_initial_layout(ch: char, neutral_bez: &BezPath) -> (BezPath, u16) {
    let bb = neutral_bez.bounding_box();
    let (w, h) = (bb.width(), bb.height());
    if w <= 0.0 || h <= 0.0 {
        return (neutral_bez.clone(), default_advance_fallback(ch));
    }
    let (target_h, y_bottom) = photo_target_height_bottom(ch);

    // 中文省略号是一排横列小点，必须按目标宽度缩放（不能按小点高度放大成巨型墨团），放在基线上方约 110~190 位置
    if ch == '\u{2026}' {
        let s = (860.0 / w).clamp(0.01, 50.0);
        let cx = (bb.min_x() + bb.max_x()) / 2.0;
        let ty = 110.0 - bb.min_y() * s;
        let mut placed = neutral_bez.clone();
        placed.apply_affine(Affine::new([s, 0.0, 0.0, s, 500.0 - cx * s, ty]));
        return (placed, 1000);
    }

    let mut s = (target_h / h).clamp(0.01, 50.0);
    // 全角最大宽度保护：极扁字（如长横画「一」）按高度放大时限制墨迹宽度 <=880，绝不超出 1000 字宽压邻字
    if is_cjk_or_fullwidth(ch) {
        s = s.min(880.0 / w);
    }
    let (adv, tx) = if is_cjk_or_fullwidth(ch) {
        let cx = (bb.min_x() + bb.max_x()) / 2.0;
        (1000u16, 500.0 - cx * s)
    } else {
        (natural_advance_for_ink(ch, w * s), HALF_GLYPH_LSB - bb.min_x() * s)
    };
    let ty = y_bottom - bb.min_y() * s;
    let mut placed = neutral_bez.clone();
    placed.apply_affine(Affine::new([s, 0.0, 0.0, s, tx, ty]));
    (placed, adv)
}
