use std::io::Cursor;

use image::RgbImage;
use rayon::prelude::*;

use core_model::{ConflictPolicy, MergeStats, Project, TemplateMap, sha256_hex};
use core_template::preset::{A4_H_MM, A4_W_MM, CANONICAL_H, CANONICAL_W, MARKER_SIZE_MM, PEN_A4};
use core_template::{decode_qr_payload, get_preset};
use core_vector::vectorize_cell;

use crate::binarize::extract_cell_ink;
use crate::homography::{apply_h, compute_homography, warp_rgb_to_canonical};
use crate::markers::detect_markers_on_gray;
use crate::qr::decode_qr_with_centers;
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

    // 有界并发（最多 4 个 worker）+ 按值消费每页 RenderedPage：每页处理完立即释放其原始 RGB 缓冲，
    // 避免整份多页扫描（如 49 页 x 26MB ≈ 1.3GB）全部常驻内存叠加多线程克隆导致 OOM；索引并行迭代保持页序。
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(4);
    let run_par = |vec: Vec<crate::raster::RenderedPage>| -> Vec<PageOutcome> {
        vec.into_par_iter().enumerate().map(|(idx, page)| {
            match analyze_one_page(page, idx, &map, proj_id, &proj8) {
                Ok(ok) => PageOutcome::Ok(ok),
                Err(message) => PageOutcome::Failed { pdf_page_index: idx, message },
            }
        }).collect()
    };
    let pages: Vec<PageOutcome> = match rayon::ThreadPoolBuilder::new().num_threads(workers).build() {
        Ok(pool) => pool.install(|| run_par(rendered)),
        Err(_) => run_par(rendered),
    };

    Ok(PdfAnalysis {
        source_name: source_name.to_string(),
        source_sha256: sha256_hex(pdf_bytes),
        pages,
    })
}

/// 用源图对应四点标记计算单应并 warp 到标准 A4 canonical RGB 图。
fn warp_with_markers(src_rgb: &RgbImage, markers: &[(f64, f64); 4], src_w: u32) -> Result<RgbImage, String> {
    let canon_pts = PEN_A4.marker_centers_canon_px();
    let h_dst_to_src = compute_homography(&canon_pts, markers)
        .ok_or("四点定位共线或退化，无法计算纠偏矩阵")?;
    let mut sq_err = 0.0;
    for i in 0..4 {
        let (px, py) = apply_h(&h_dst_to_src, canon_pts[i].0, canon_pts[i].1);
        sq_err += (px - markers[i].0).powi(2) + (py - markers[i].1).powi(2);
    }
    let rms = (sq_err / 4.0).sqrt();
    let marker_side_px = src_w as f64 * (MARKER_SIZE_MM / A4_W_MM);
    if rms > (marker_side_px * 0.35).max(6.0) {
        return Err("四角定位误差过大，纸张可能弯折严重或角标有残缺。".into());
    }
    Ok(warp_rgb_to_canonical(src_rgb, &h_dst_to_src, CANONICAL_W, CANONICAL_H))
}

/// 检查二维码中心是否位于 canonical 页脚二维码设计位置的合理邻域内（x≈34~58mm, y≈263~287mm，外放约 ±20mm 容差）。
/// 纸放颠倒 180° 时二维码中心会落在右上部 (x≈164mm, y≈22mm)，绝不落在这个区域，从几何上杜绝切错格。
fn qr_center_in_footer(cx_px: f64, cy_px: f64) -> bool {
    let cx_mm = cx_px * A4_W_MM / CANONICAL_W as f64;
    let cy_mm = cy_px * A4_H_MM / CANONICAL_H as f64;
    (16.0..=76.0).contains(&cx_mm) && (245.0..=295.0).contains(&cy_mm)
}

/// 在 canonical 灰度图中找「中心位于页脚区域」的可解码 Kerning/模板 QR 文本（第一个合法 HF1 载荷）。
fn find_footer_qr_text(canon_gray: &image::GrayImage) -> Option<String> {
    decode_qr_with_centers(canon_gray)
        .into_iter()
        .filter(|(_, cx, cy)| qr_center_in_footer(*cx, *cy))
        .map(|(t, _, _)| t)
        .find(|t| decode_qr_payload(t).is_some())
}

fn analyze_one_page(
    page: crate::raster::RenderedPage,
    idx: usize,
    map: &TemplateMap,
    project_id: &str,
    proj8: &str,
) -> Result<PageOk, String> {
    let gray = page.to_gray_image();
    // 依次尝试原方向与源图旋转 90/180/270：只有在「页脚预期位置」解出合法二维码的方向才认定是真实正立页面。
    // 主路径 rot=0 第一次循环即命中退出；纸放颠倒/侧放时自动在源图转正并重新四点 warp，保证切格与字符严格对应。
    let mut aligned: Option<(RgbImage, image::GrayImage, String, String)> = None;
    for rot in [0u8, 1, 2, 3] {
        let gray_rot: std::borrow::Cow<'_, image::GrayImage> = match rot {
            0 => std::borrow::Cow::Borrowed(&gray),
            1 => std::borrow::Cow::Owned(image::imageops::rotate90(&gray)),
            2 => std::borrow::Cow::Owned(image::imageops::rotate180(&gray)),
            _ => std::borrow::Cow::Owned(image::imageops::rotate270(&gray)),
        };
        let Some(markers) = detect_markers_on_gray(&gray_rot) else { continue };
        let rgb_rot: RgbImage = match rot {
            0 => page.to_rgb_image(),
            1 => image::imageops::rotate90(&page.to_rgb_image()),
            2 => image::imageops::rotate180(&page.to_rgb_image()),
            _ => image::imageops::rotate270(&page.to_rgb_image()),
        };
        let Ok(canon_c) = warp_with_markers(&rgb_rot, &markers, rgb_rot.width()) else { continue };
        drop(rgb_rot); // 立即释放原始整页 RGB 拷贝
        let cg = image::imageops::grayscale(&canon_c);
        if let Some(t) = find_footer_qr_text(&cg) {
            let Some((qp, pid)) = decode_qr_payload(&t) else { continue };
            aligned = Some((canon_c, cg, qp, pid));
            break;
        }
    }

    let Some((canon, _canon_gray, qr_proj8, page_id)) = aligned else {
        return Err("未能在页脚正立位置识别到字帖二维码：请确认整页完整扫描、页脚二维码清晰，或四角黑块未与其他墨迹粘连。".into());
    };
    drop(gray); // 分析进入切格前释放原始灰度大图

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
