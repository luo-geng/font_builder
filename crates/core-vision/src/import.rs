use std::io::Cursor;

use image::RgbImage;
use rayon::prelude::*;

use core_model::{ConflictPolicy, MergeStats, Project, TemplateMap, sha256_hex};
use core_template::preset::{A4_W_MM, CANONICAL_H, CANONICAL_W, MARKER_SIZE_MM, PEN_A4};
use core_template::{decode_qr_payload, get_preset};
use core_vector::vectorize_cell;

use crate::binarize::extract_cell_ink;
use crate::homography::{apply_h, compute_homography, warp_rgb_to_canonical};
use crate::markers::detect_markers_on_gray;
use crate::qr::decode_qr_texts;
use crate::raster::{HayroRasterizer, PdfRasterizer};

pub struct CellSlice {
    pub ch: char,
    pub row: u16,
    pub col: u16,
    /// 方形二值墨迹图（255=墨迹，0=空白）。
    pub ink_mask: image::GrayImage,
}

pub struct PageOk {
    pub pdf_page_index: usize,
    pub page_id: String,
    pub preset_id: String,
    pub cells: Vec<CellSlice>,
    pub blank_cells_skipped: usize,
    /// 纠偏后的小尺寸预览 PNG（供界面显示）。
    pub preview_png: Vec<u8>,
}

pub enum PageOutcome {
    Ok(PageOk),
    Failed { pdf_page_index: usize, message: String },
}

pub struct PdfAnalysis {
    pub source_name: String,
    pub source_sha256: String,
    pub pages: Vec<PageOutcome>,
}

/// 用默认纯 Rust `hayro` 光栅化器分析扫描 PDF（只读，不写项目文件）。
pub fn analyze_pdf_bytes(pdf_bytes: &[u8], source_name: &str, project: &Project, dpi: f32) -> Result<PdfAnalysis, String> {
    analyze_pdf_with(pdf_bytes, source_name, project, &HayroRasterizer::new(), dpi)
}

pub fn analyze_pdf_with(
    pdf_bytes: &[u8],
    source_name: &str,
    project: &Project,
    rasterizer: &dyn PdfRasterizer,
    dpi: f32,
) -> Result<PdfAnalysis, String> {
    let rendered = rasterizer.render_pages(pdf_bytes, dpi).map_err(|e| e.to_string())?;
    let map = project.load_template_map()?;
    let proj_id = &project.meta.project_id;
    let proj8 = project.meta.proj8().to_lowercase();

    // rayon 并行处理各页的标记检测、单应 warp、QR 与切格（索引并行迭代器保持页序）
    let pages: Vec<PageOutcome> = rendered.into_par_iter().enumerate().map(|(idx, page)| {
        match analyze_one_page(&page, idx, &map, proj_id, &proj8) {
            Ok(ok) => PageOutcome::Ok(ok),
            Err(message) => PageOutcome::Failed { pdf_page_index: idx, message },
        }
    }).collect();

    Ok(PdfAnalysis {
        source_name: source_name.to_string(),
        source_sha256: sha256_hex(pdf_bytes),
        pages,
    })
}

fn analyze_one_page(
    page: &crate::raster::RenderedPage,
    idx: usize,
    map: &TemplateMap,
    project_id: &str,
    proj8: &str,
) -> Result<PageOk, String> {
    let gray = page.to_gray_image();
    let (oriented_rgb, markers) = match detect_markers_on_gray(&gray) {
        Some(m) => (page.to_rgb_image(), m),
        None => {
            // 兼容纸张上下颠倒放入扫描仪（旋转 180° 后重试）
            let rot_gray = image::imageops::rotate180(&gray);
            match detect_markers_on_gray(&rot_gray) {
                Some(m) => (image::imageops::rotate180(&page.to_rgb_image()), m),
                None => return Err("找不到完整的 4 个角定位黑块：请确认整页扫描、四角黑块没有被裁掉。".into()),
            }
        }
    };

    let canon_pts = PEN_A4.marker_centers_canon_px();
    let h_dst_to_src = compute_homography(&canon_pts, &markers)
        .ok_or("四点定位共线或退化，无法计算纠偏矩阵")?;

    // 四点对应残差自检，排除把其他黑块误当角标的情况
    let mut sq_err = 0.0;
    for i in 0..4 {
        let (px, py) = apply_h(&h_dst_to_src, canon_pts[i].0, canon_pts[i].1);
        sq_err += (px - markers[i].0).powi(2) + (py - markers[i].1).powi(2);
    }
    let rms = (sq_err / 4.0).sqrt();
    let marker_side_px = page.width as f64 * (MARKER_SIZE_MM / A4_W_MM as f64);
    if rms > (marker_side_px * 0.35).max(6.0) {
        return Err("四角定位误差过大，纸张可能弯折严重或角标有残缺。".into());
    }

    let canon = warp_rgb_to_canonical(&oriented_rgb, &h_dst_to_src, CANONICAL_W, CANONICAL_H);
    let canon_gray = image::imageops::grayscale(&canon);

    // QR 优先在纠偏后的正立图上找；找不到再在原图与其 90°/270° 旋转图上尝试
    let mut qr_texts = decode_qr_texts(&canon_gray);
    if !qr_texts.iter().any(|t| decode_qr_payload(t).is_some()) {
        let og = oriented_rgb_to_gray(&oriented_rgb);
        for rotated in [
            og.clone(),
            image::imageops::rotate90(&og),
            image::imageops::rotate180(&og),
            image::imageops::rotate270(&og),
        ] {
            qr_texts.extend(decode_qr_texts(&rotated));
        }
    }

    let parsed = qr_texts.iter().find_map(|t| decode_qr_payload(t))
        .ok_or("页脚二维码无法识别：请检查页脚二维码区域是否清晰完整。")?;

    let (qr_proj8, page_id) = parsed;
    if qr_proj8 != proj8 {
        return Err("这张纸属于另一个字体项目，已拦截以防串字。请打开对应的字体项目再导入。".into());
    }
    let Some(entry) = map.get(&page_id) else {
        return Err(format!("编号 {page_id} 不在当前项目的字帖记录中，可能不是本项目打印的字帖。"));
    };
    if entry.project_id != project_id {
        return Err("字帖映射归属项目不一致，已拦截以防串字。".into());
    }
    let Some(preset) = get_preset(&entry.preset_id) else {
        return Err(format!("未知的字帖预设 {}", entry.preset_id));
    };
    if entry.cols != preset.cols || entry.rows != preset.rows {
        return Err("字帖映射的行列数与预设版本不一致，无法安全切格。".into());
    }

    let mut cells = Vec::new();
    let mut blank_skipped = 0usize;
    for c in &entry.cells {
        let Some(ch) = c.ch() else { continue };
        let (x0, y0, side) = preset.inner_crop_canon_px(c.row, c.col);
        let (ink_mask, ink_px) = extract_cell_ink(&canon, x0, y0, side);
        // 小于 24 个墨点像素（约 300 DPI 下半径 2.8px 点）视为空白未写格，避免把纸纹/残影当成字
        if ink_px < 24 {
            blank_skipped += 1;
            continue;
        }
        cells.push(CellSlice { ch, row: c.row, col: c.col, ink_mask });
    }

    let thumb = image::imageops::thumbnail(&canon, 360, 510);
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(thumb)
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| format!("生成预览图失败: {e}"))?;

    Ok(PageOk {
        pdf_page_index: idx,
        page_id,
        preset_id: preset.id.to_string(),
        cells,
        blank_cells_skipped: blank_skipped,
        preview_png: png.into_inner(),
    })
}

fn oriented_rgb_to_gray(rgb: &RgbImage) -> image::GrayImage {
    image::imageops::grayscale(rgb)
}

/// 用户在界面确认冲突策略后提交一批分析成功的页：并行矢量化后增量合并到项目。
/// 只更新本次涉及的字形与元数据，不影响其它已有字形。
pub fn commit_pages(
    project: &Project,
    pages: Vec<PageOk>,
    source_sha256: &str,
    policy: ConflictPolicy,
) -> Result<MergeStats, String> {
    // 并行矢量化所有切格（vtracer CPU 密集）
    let items: Vec<core_model::ImportItem> = pages.into_par_iter().flat_map(|p| {
        let page_id = p.page_id.clone();
        let preset_id = p.preset_id.clone();
        let sha_ref = source_sha256.to_string();
        p.cells.into_par_iter().filter_map(|s| {
            let v = vectorize_cell(&s.ink_mask, s.ch, &preset_id, s.row, s.col).ok()?;
            if !v.non_empty { return None; }
            Some(core_model::ImportItem {
                ch: s.ch,
                svg: v.svg,
                source_pdf_sha256: sha_ref.clone(),
                page_id: page_id.clone(),
                preset_id: preset_id.clone(),
                default_advance: v.advance_width,
            })
        }).collect::<Vec<_>>()
    }).collect();

    project.ensure_space_glyph(500)?;
    project.merge_glyphs(items, policy)
}
