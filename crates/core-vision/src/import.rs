use std::io::Cursor;

use image::RgbImage;
use rayon::prelude::*;

use core_model::{ConflictPolicy, MergeStats, Project, TemplateMap, sha256_hex};
use core_template::get_preset;
use core_template::preset::{A4_W_MM, CANONICAL_H, CANONICAL_W, MARKER_SIZE_MM, PEN_A4};
use core_vector::vectorize_cell;

use crate::binarize::extract_cell_ink;
use crate::homography::{apply_h, compute_homography, warp_rgb_to_canonical};
use crate::markers::detect_markers_on_gray;
use crate::qr::decode_footer_qr_payload;
use crate::raster::{RasterError, render_hayro_page, rgb_bytes_to_gray};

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
    // PDF 字节包进 Arc 零拷贝交给 hayro（From<Arc<Vec<u8>>> 直接接管），只解析一次跨页共享
    let pdf = hayro::hayro_syntax::Pdf::new(std::sync::Arc::new(pdf_bytes.to_vec()))
        .map_err(|e| RasterError::PdfParse(format!("{e:?}")).to_string())?;
    let pdf_pages = pdf.pages();
    if pdf_pages.is_empty() {
        return Err(RasterError::EmptyPdf.to_string());
    }
    let map = project.load_template_map()?;
    let proj_id = &project.meta.project_id;
    let proj8 = project.meta.proj8().to_lowercase();
    let scale = (dpi.max(72.0) / 72.0) as f32;

    // 共享有界线程池（最多 4 worker，跨多次 PDF 导入复用不反复建池销毁）。
    // 光栅化与单页分析在同一 worker 内连续完成：每页 RGB 渲染完立刻被 analyze_one_page 按值消费并释放，
    // 不再先攒一整份 Vec<RenderedPage>（49 页 A4 彩扫约 1.3GB 常驻）。par_iter 按索引收集严格保持页序。
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    let pool_opt = POOL.get_or_init(|| {
        let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(4);
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().ok()
    });
    let work = || -> Result<Vec<Result<PageOk, String>>, RasterError> {
        pdf_pages.par_iter().enumerate().map(|(idx, page_ref)| {
            let rendered = render_hayro_page(page_ref, scale)?;
            Ok(analyze_one_page(rendered, idx, &map, proj_id, &proj8))
        }).collect()
    };
    let nested = match pool_opt {
        Some(pool) => pool.install(work),
        None => work(),
    }.map_err(|e| e.to_string())?;
    let pages = nested
        .into_iter()
        .enumerate()
        .map(|(idx, r)| match r {
            Ok(ok) => PageOutcome::Ok(ok),
            Err(message) => PageOutcome::Failed { pdf_page_index: idx, message },
        })
        .collect();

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

/// 阶段一：消费整页原始渲染缓冲，自动尝试 0/90/180/270° 转正直到页脚位置解出合法 QR，
/// 返回 `(canonical 正立 RGB 图, QR 内项目前缀, page_id)`。原始整页 RGB/灰度缓冲离开作用域即全部释放。
fn align_canonical_page(page: crate::raster::RenderedPage) -> Result<(RgbImage, String, String), String> {
    // 零拷贝接管原始 RGB，灰度图直接由 RGB 字节按 Rec.601 算出；每次只递增旋转 90°（纯像素置换，等价 180°/270°）。
    // 只有「页脚预期位置」解出合法 QR 的方向才认定真实正立。
    let mut gray = rgb_bytes_to_gray(page.width, page.height, &page.rgb);
    let mut rgb = page.into_rgb_image();
    for rot in 0..4 {
        if rot > 0 {
            gray = image::imageops::rotate90(&gray);
            rgb = image::imageops::rotate90(&rgb);
        }
        let Some(markers) = detect_markers_on_gray(&gray) else { continue };
        let Ok(canon_c) = warp_with_markers(&rgb, &markers, rgb.width()) else { continue };
        let cg = image::imageops::grayscale(&canon_c);
        if let Some((qp, pid)) = decode_footer_qr_payload(&cg) {
            return Ok((canon_c, qp, pid));
        }
    }
    Err("未能在页脚正立位置识别到字帖二维码：请确认整页完整扫描、页脚二维码清晰，或四角黑块未与其他墨迹粘连。".into())
}

/// 按字帖映射的固定格子几何内缩切格并用 R 通道提笔画，返回非空格切片与跳过的空白格数。
fn slice_page_cells(canon: &RgbImage, entry: &core_model::TemplateEntry, preset: &core_template::Preset) -> (Vec<CellSlice>, usize) {
    let mut cells = Vec::new();
    let mut blank_skipped = 0usize;
    for c in &entry.cells {
        let Some(ch) = c.ch() else { continue };
        let (x0, y0, side) = preset.inner_crop_canon_px(c.row, c.col);
        let (ink_mask, ink_px) = extract_cell_ink(canon, x0, y0, side);
        if ink_px < 24 {
            blank_skipped += 1;
            continue;
        }
        cells.push(CellSlice { ch, row: c.row, col: c.col, ink_mask });
    }
    (cells, blank_skipped)
}

fn analyze_one_page(
    page: crate::raster::RenderedPage,
    idx: usize,
    map: &TemplateMap,
    project_id: &str,
    proj8: &str,
) -> Result<PageOk, String> {
    let (canon, qr_proj8, page_id) = align_canonical_page(page)?;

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

    let (cells, blank_skipped) = slice_page_cells(&canon, entry, &preset);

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
    // 矢量化前先做轻量元数据预筛，跳过注定被 merge_glyphs 判重丢弃的格子，避免重复导入时白白矢量化上千字。
    // 仅对 KeepAsCandidate / Skip 启用：这两种策略只增不删（glyphs 键集合与每个 entry 的 candidates 只增不减），
    // 因此「批处理开始前已满足跳过条件」单调保证 merge_glyphs 轮到它时也必然跳过，结果与交给 merge_glyphs 处理完全一致。
    // Overwrite 会 drain 旧候选（非单调），不做预筛，完全交给 merge_glyphs 锁内权威判断。
    let existing = project.load_glyphs()?;
    let mut pre_skipped = 0usize;
    let mut tasks: Vec<(CellSlice, String, String)> = Vec::new();
    for p in pages {
        for s in p.cells {
            let key = core_model::codepoint_key(s.ch);
            let monotonic_skip = match policy {
                ConflictPolicy::Skip => existing.contains_key(&key),
                ConflictPolicy::KeepAsCandidate => existing.get(&key).map(|e| {
                    e.candidates.iter().any(|c| c.source_pdf_sha256 == source_sha256 && c.page_id == p.page_id)
                }).unwrap_or(false),
                ConflictPolicy::Overwrite => false,
            };
            if monotonic_skip {
                pre_skipped += 1;
            } else {
                tasks.push((s, p.page_id.clone(), p.preset_id.clone()));
            }
        }
    }

    // 单层扁平并行矢量化（避免 flat_map 内嵌套 into_par_iter 的桥接开销），collect 保持任务原顺序
    let items: Vec<core_model::ImportItem> = tasks.into_par_iter().filter_map(|(s, page_id, preset_id)| {
        let v = vectorize_cell(&s.ink_mask, s.ch, &preset_id, s.row, s.col).ok()?;
        if !v.non_empty { return None; }
        Some(core_model::ImportItem {
            ch: s.ch,
            svg: v.svg,
            source_pdf_sha256: source_sha256.to_string(),
            page_id,
            preset_id,
            default_advance: v.advance_width,
        })
    }).collect();

    project.ensure_space_glyph(500)?;
    let mut stats = project.merge_glyphs(items, policy)?;
    stats.skipped += pre_skipped;
    Ok(stats)
}
