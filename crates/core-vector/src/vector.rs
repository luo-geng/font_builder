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

/// 英文与标点相对参考字墨迹框的整体缩放系数：参考字 `o` 高 504 × 0.9 ≈ 454（标准 x 高），
/// 此时大写/数字约 650、汉字 760 恰好处于同一视觉尺度，且各字符内部点/钩/下伸比例严格保留。
const REF_TARGET_SCALE: f64 = 0.9;

/// 从内置参考字（霞鹜文楷，与缺项预览同一字体）读取某字符在 1000 upm 下的目标字高与底边 `(target_h, y_bottom)`（进程内缓存）。
fn ref_ink_target_height_bottom(ch: char) -> Option<(f64, f64)> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<std::collections::HashMap<char, Option<(f64, f64)>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(v) = cache.lock().ok().and_then(|m| m.get(&ch).copied()) { return v; }

    let res = ttf_parser::Face::parse(core_template::PROMPT_FONT_TTF, 0).ok().and_then(|face| {
        let gid = face.glyph_index(ch).filter(|g| g.0 != 0)?;
        let bez = core_template::outline_glyph_bez(&face, gid)?;
        let bb = Shape::bounding_box(&bez);
        if bb.height() <= 0.0 { return None; }
        let upem_k = 1000.0 / face.units_per_em() as f64 * REF_TARGET_SCALE;
        Some((bb.height() * upem_k, bb.min_y() * upem_k))
    });
    if let Ok(mut m) = cache.lock() { m.insert(ch, res); }
    res
}

/// 标准目标 `(target_h, y_bottom)`：汉字类按统一 760 高底落基线（与缺字预览标准视觉大小一致）；
/// 英文/数字/标点按参考字同字符墨迹高度与基线底边等比缩放（`i` 含点总高不被压成纯 x 高、括号跨基线）。
fn standard_target_height_bottom(ch: char) -> (f64, f64) {
    // 仅用于「是否按汉字 760 字高落位」的标点排除；全角字宽仍由 is_cjk_or_fullwidth 决定
    let is_zh_punct_for_height = matches!(ch as u32, 0x3000..=0x303F | 0xFF01..=0xFF65) || matches!(ch, '\u{2014}' | '\u{2026}' | '\u{2018}'..='\u{201D}' | '\u{00B7}');
    if is_cjk_or_fullwidth(ch) && !is_zh_punct_for_height {
        return (760.0, 0.0);
    }
    ref_ink_target_height_bottom(ch).unwrap_or((500.0, 0.0))
}

/// 按用户明确输入字符的 Unicode 类别给出拍照初始目标字高 `target_h` 与底边高度 `y_bottom`（纯规则表，零 OCR）。
fn photo_target_height_bottom(ch: char) -> (f64, f64) {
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

/// 拍照单字初始落位（规则保持不变）：按字符类别定初始目标字高与底边，等比缩放后横向居中/留半角边距。
pub fn photo_initial_layout(ch: char, neutral_bez: &BezPath) -> (BezPath, u16) {
    let bb = neutral_bez.bounding_box();
    if bb.width() <= 0.0 || bb.height() <= 0.0 {
        return (neutral_bez.clone(), default_advance_fallback(ch));
    }
    if ch == '\u{2026}' {
        let s = (860.0 / bb.width()).clamp(0.01, 50.0);
        let mut placed = neutral_bez.clone();
        placed.apply_affine(Affine::new([s, 0.0, 0.0, s, 0.0, 110.0 - bb.min_y() * s]));
        let cx_shift = 500.0 - (Shape::bounding_box(&placed).min_x() + s * bb.width() / 2.0);
        placed.apply_affine(Affine::translate((cx_shift, 0.0)));
        return (placed, 1000);
    }
    let (target_h, y_bottom) = photo_target_height_bottom(ch);
    place_uniform_outline(ch, neutral_bez, target_h, y_bottom)
}

/// 共用的等比落位：按 `target_h` 求等比倍率（全角限墨迹宽 ≤880），CJK 横向居中于 500、半角左缘 45，
/// 底边放到 `y_bottom`；绝不按宽度改倍率，因此字形内部比例（点的位置、笔画粗细比）不变形。
fn place_uniform_outline(ch: char, base_bez: &BezPath, target_h: f64, y_bottom: f64) -> (BezPath, u16) {
    let bb = base_bez.bounding_box();
    let (w, h) = (bb.width(), bb.height());
    if w <= 0.0 || h <= 0.0 {
        return (base_bez.clone(), default_advance_fallback(ch));
    }
    let mut s = (target_h / h).clamp(0.01, 50.0);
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
    let mut placed = base_bez.clone();
    placed.apply_affine(Affine::new([s, 0.0, 0.0, s, tx, ty]));
    (placed, adv)
}

/// 「统一标准大小」落位：汉字 760 底 0；英文/数字/标点按内置参考字同字符的墨迹高度与基线底边等比缩放
/// （带点的 `i` 含点总高不被压成纯 x 高、`g/j` 下伸正确、句号逗号不放大成汉字），从不按宽度拉伸。
pub fn standard_glyph_layout(ch: char, neutral_bez: &BezPath) -> (BezPath, u16) {
    let (target_h, y_bottom) = standard_target_height_bottom(ch);
    place_uniform_outline(ch, neutral_bez, target_h, y_bottom)
}
