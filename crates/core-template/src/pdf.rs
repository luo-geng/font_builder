use std::collections::HashMap;
use std::path::{Path, PathBuf};

use core_model::{Project, TemplateCell, TemplateEntry};
use printpdf::{
    BuiltinFont, Color, Line, LinePoint, Mm, Op, PaintMode, PdfDocument, PdfFontHandle, PdfPage,
    PdfSaveOptions, Point, Polygon, PolygonRing, Pt, Rect, Rgb, TextItem, WindingOrder,
};
use qrcode::{EcLevel, QrCode};

use crate::charset::{dedupe_writable, paginate_chars};
use crate::ids::{encode_qr_payload, next_page_id};
use crate::preset::{
    A4_H_MM, A4_W_MM, BOX_BORDER_MM, GUIDE_BASELINE_DASH_MM, GUIDE_BASELINE_GAP_MM, GUIDE_BASELINE_RGB,
    GUIDE_DASH_MM, GUIDE_GAP_MM, GUIDE_RGB, GUIDE_WIDTH_MM, MmRect, PAGE_TIP_EM_MM, PAGE_TIP_LINE1,
    PAGE_TIP_LINE1_Y_MM, PAGE_TIP_LINE2, PAGE_TIP_LINE2_Y_MM, Preset,
};
use crate::prompt_font::{PromptFontData, load_prompt_font_data};

/// 霞鹜文楷 v1.530（SIL OFL 1.1 + 附加许可，见 LICENSES/OFL-LXGWWenKai.txt）。
/// 提示字只提取字形轮廓画成 PDF 矢量多边形，绝不嵌入字体文件，保证所有阅读器一致显示。
pub const PROMPT_FONT_TTF: &[u8] = include_bytes!("../assets/LXGWWenKai-Regular.ttf");

#[derive(Debug, Clone)]
pub struct GeneratedBatch {
    pub pdf_path: PathBuf,
    pub page_ids: Vec<String>,
    pub pages: usize,
    pub chars: Vec<char>,
    /// 若项目选择的本地提示字体文件不可用而回退霞鹜文楷，这里给出一句人话说明。
    pub prompt_font_warning: Option<String>,
}

fn mm_to_pt(mm: f64) -> Pt { Pt((mm * 72.0 / 25.4) as f32) }
fn mm_to_pt_f(mm: f64) -> f64 { mm * 72.0 / 25.4 }

fn rect_top_left_to_pdf(r: &MmRect, mode: PaintMode) -> Rect {
    Rect {
        x: mm_to_pt(r.x),
        y: mm_to_pt(A4_H_MM - r.y_top - r.h),
        width: mm_to_pt(r.w),
        height: mm_to_pt(r.h),
        mode: Some(mode),
        winding_order: Some(WindingOrder::NonZero),
    }
}

fn rgb_color(rgb: (f32, f32, f32)) -> Color { Color::Rgb(Rgb::new(rgb.0, rgb.1, rgb.2, None)) }

fn push_show_text(ops: &mut Vec<Op>, font: PdfFontHandle, size_pt: f32, x_pt: Pt, y_pt: Pt, text: String) {
    ops.push(Op::StartTextSection);
    ops.push(Op::SetFont { font, size: Pt(size_pt) });
    ops.push(Op::SetTextCursor { pos: Point { x: x_pt, y: y_pt } });
    ops.push(Op::ShowText { items: vec![TextItem::Text(text)] });
    ops.push(Op::EndTextSection);
}

/// 把已变换到「纸面毫米坐标（左上原点、Y 向下）」的字形轮廓转成 PDF Polygon 的闭合环（PDF Y 向上）。
/// 二次贝塞尔按精确升阶公式转为三次曲线；外框与内孔放同一 Polygon 用 NonZero 一次填充，保证字腔镂空。
fn glyph_to_polygon(path_mm: &kurbo::BezPath) -> Polygon {
    use kurbo::PathEl;
    let map = |p: kurbo::Point| (mm_to_pt_f(p.x), mm_to_pt_f(A4_H_MM - p.y));
    let lp = |xy: (f64, f64), bez: bool| LinePoint { p: Point { x: Pt(xy.0 as f32), y: Pt(xy.1 as f32) }, bezier: bez };

    let mut rings: Vec<PolygonRing> = Vec::new();
    let mut cur_ring: Vec<LinePoint> = Vec::new();
    let mut cur_xy = (0.0f64, 0.0f64);

    for el in path_mm.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if cur_ring.len() >= 3 { rings.push(PolygonRing { points: std::mem::take(&mut cur_ring) }); } else { cur_ring.clear(); }
                let xy = map(p);
                cur_ring.push(lp(xy, false));
                cur_xy = xy;
            }
            PathEl::LineTo(p) => {
                let xy = map(p);
                cur_ring.push(lp(xy, false));
                cur_xy = xy;
            }
            PathEl::QuadTo(qc, p) => {
                let q = map(qc);
                let end = map(p);
                let c1 = (cur_xy.0 + 2.0 / 3.0 * (q.0 - cur_xy.0), cur_xy.1 + 2.0 / 3.0 * (q.1 - cur_xy.1));
                let c2 = (end.0 + 2.0 / 3.0 * (q.0 - end.0), end.1 + 2.0 / 3.0 * (q.1 - end.1));
                cur_ring.push(lp(c1, true));
                cur_ring.push(lp(c2, true));
                cur_ring.push(lp(end, true));
                cur_xy = end;
            }
            PathEl::CurveTo(c1, c2, p) => {
                let q1 = map(c1);
                let q2 = map(c2);
                let end = map(p);
                cur_ring.push(lp(q1, true));
                cur_ring.push(lp(q2, true));
                cur_ring.push(lp(end, true));
                cur_xy = end;
            }
            PathEl::ClosePath => {
                if cur_ring.len() >= 3 { rings.push(PolygonRing { points: std::mem::take(&mut cur_ring) }); } else { cur_ring.clear(); }
            }
        }
    }
    if cur_ring.len() >= 3 { rings.push(PolygonRing { points: cur_ring }); }
    Polygon { rings, mode: PaintMode::Fill, winding_order: WindingOrder::NonZero }
}

fn push_qr_ops(ops: &mut Vec<Op>, qr: &QrCode, rect: &MmRect) {
    let modules = qr.width();
    let module_mm = rect.w / modules as f64;
    ops.push(Op::SetFillColor { col: rgb_color((0.0, 0.0, 0.0)) });
    for y in 0..modules {
        let mut x = 0;
        while x < modules {
            if qr[(x, y)] != qrcode::Color::Dark {
                x += 1;
                continue;
            }
            let start = x;
            while x < modules && qr[(x, y)] == qrcode::Color::Dark {
                x += 1;
            }
            let bar = MmRect {
                x: rect.x + start as f64 * module_mm,
                y_top: rect.y_top + y as f64 * module_mm,
                w: (x - start) as f64 * module_mm,
                h: module_mm,
            };
            ops.push(Op::DrawRectangle { rectangle: rect_top_left_to_pdf(&bar, PaintMode::Fill) });
        }
    }
}

/// 取提示字原始轮廓（字体单位、基线 y=0）、墨迹水平中心与 upem，放置变换在逐格绘制时统一套用。
fn prompt_bez_for_face(face: &ttf_parser::Face, ch: char) -> Option<PromptGlyph> {
    let gid = face.glyph_index(ch)?;
    if gid.0 == 0 { return None; }
    let path = crate::prompt_font::outline_glyph_bez(face, gid)?;
    if path.is_empty() { return None; }
    let bb = kurbo::Shape::bounding_box(&path);
    if bb.width() <= 0.0 { return None; }
    Some((path, (bb.x0 + bb.x1) / 2.0, face.units_per_em() as f64))
}

/// 纯内存生成多页字帖 PDF（提示字为矢量轮廓，页脚编号为标准 Helvetica，不嵌任何外部字体）。
/// `prompt_font` 为可选本地提示字体；缺某个字形时逐字回退到内置霞鹜文楷。
/// 缓存项：(轮廓 BezPath, 墨迹中心 x 字体单位, upem)
type PromptGlyph = (kurbo::BezPath, f64, f64);

/// 预收集所有页要印的提示字轮廓（按字缓存，跨格跨页复用；本地提示字体缺字回退霞鹜文楷）。
fn cache_prompt_polygons(
    pages: &[(String, TemplateEntry)],
    custom_face: Option<&ttf_parser::Face<'_>>,
    default_face: &ttf_parser::Face<'_>,
) -> HashMap<char, Option<PromptGlyph>> {
    let mut cache: HashMap<char, Option<PromptGlyph>> = HashMap::new();
    for (_, entry) in pages {
        for c in &entry.cells {
            if let Some(ch) = c.ch() {
                if !cache.contains_key(&ch) {
                    let glyph = custom_face
                        .and_then(|f| prompt_bez_for_face(f, ch))
                        .or_else(|| prompt_bez_for_face(default_face, ch));
                    cache.insert(ch, glyph);
                }
            }
        }
    }
    cache
}

fn push_dashed_line(ops: &mut Vec<Op>, x1: f64, y1: f64, x2: f64, y2: f64, dash_mm: f64, gap_mm: f64) {
    // 只处理格内水平线或垂直线；画断开短实线段而非 PDF dash 状态，各阅读器与打印机渲染完全一致
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.abs().max(dy.abs());
    let period = dash_mm + gap_mm;
    let mut start = 0.0;
    while start + 0.5 <= len {
        let end = (start + dash_mm).min(len);
        let t0 = start / len;
        let t1 = end / len;
        ops.push(Op::DrawLine {
            line: Line {
                points: vec![
                    LinePoint { p: Point { x: mm_to_pt(x1 + dx * t0), y: mm_to_pt(A4_H_MM - (y1 + dy * t0)) }, bezier: false },
                    LinePoint { p: Point { x: mm_to_pt(x1 + dx * t1), y: mm_to_pt(A4_H_MM - (y1 + dy * t1)) }, bezier: false },
                ],
                is_closed: false,
            },
        });
        start += period;
    }
}

/// 页眉书写帮助单字：已提取的轮廓（字体单位）、水平 advance 与该字体 upem。
struct TipGlyph {
    bez: kurbo::BezPath,
    adv: f64,
    upem: f64,
}

fn tip_glyph_cached(
    cache: &mut HashMap<char, TipGlyph>,
    custom_face: Option<&ttf_parser::Face<'_>>,
    default_face: &ttf_parser::Face<'_>,
    ch: char,
) -> TipGlyph {
    if let Some(g) = cache.get(&ch) {
        return TipGlyph { bez: g.bez.clone(), adv: g.adv, upem: g.upem };
    }
    let picked = [custom_face, Some(default_face)].into_iter().flatten().find_map(|face| {
        let gid = face.glyph_index(ch).filter(|g| g.0 != 0)?;
        let adv = face.glyph_hor_advance(gid)? as f64;
        let bez = crate::prompt_font::outline_glyph_bez(face, gid).unwrap_or_default();
        Some((bez, adv, face.units_per_em() as f64))
    });
    let (bez, adv, upem) = picked.unwrap_or_else(|| (kurbo::BezPath::new(), 500.0, 1000.0));
    let cloned = TipGlyph { bez: bez.clone(), adv, upem };
    cache.insert(ch, TipGlyph { bez: cloned.bez.clone(), adv, upem });
    cloned
}

/// 排版一行页眉提示：按各字 advance 等比排布、整体居中于纸面中线，返回每字 `(纸面毫米包围盒, 已落位轮廓)`。
/// 字体基线 y=0 直接放在 `baseline_y_top_mm`（Y 向下取负号），字腔 NonZero 反向环绕保持不变。
fn layout_page_tip_line(
    cache: &mut HashMap<char, TipGlyph>,
    custom_face: Option<&ttf_parser::Face<'_>>,
    default_face: &ttf_parser::Face<'_>,
    text: &str,
    baseline_y_top_mm: f64,
) -> Vec<(MmRect, kurbo::BezPath)> {
    let glyphs: Vec<TipGlyph> = text.chars().map(|ch| tip_glyph_cached(cache, custom_face, default_face, ch)).collect();
    let widths: Vec<f64> = glyphs.iter().map(|g| g.adv * (PAGE_TIP_EM_MM / g.upem)).collect();
    let total_w: f64 = widths.iter().sum();
    let mut pen_x = (A4_W_MM - total_w) / 2.0;
    let mut out = Vec::with_capacity(glyphs.len());
    for (g, w) in glyphs.iter().zip(widths) {
        let k = PAGE_TIP_EM_MM / g.upem;
        let mut placed = g.bez.clone();
        placed.apply_affine(kurbo::Affine::new([k, 0.0, 0.0, -k, pen_x, baseline_y_top_mm]));
        let bb = kurbo::Shape::bounding_box(&placed);
        if !placed.is_empty() {
            out.push((MmRect { x: bb.x0, y_top: bb.y0, w: bb.width(), h: bb.height() }, placed));
        }
        pen_x += w;
    }
    out
}

fn build_page_tip_polygons(
    custom_face: Option<&ttf_parser::Face<'_>>,
    default_face: &ttf_parser::Face<'_>,
) -> Vec<printpdf::Polygon> {
    let mut cache = HashMap::new();
    layout_page_tip_line(&mut cache, custom_face, default_face, PAGE_TIP_LINE1, PAGE_TIP_LINE1_Y_MM)
        .into_iter()
        .chain(layout_page_tip_line(&mut cache, custom_face, default_face, PAGE_TIP_LINE2, PAGE_TIP_LINE2_Y_MM))
        .map(|(_, bez)| glyph_to_polygon(&bez))
        .collect()
}

/// 生成单页 PDF 的全部绘图指令：定位黑块 -> 页眉书写提示 -> 浅灰虚线参考线与框 -> 矢量提示字 -> 页脚 QR 与人眼可读编号。
fn build_sheet_page_ops(
    preset: &Preset,
    entry: &TemplateEntry,
    page_id: &str,
    proj8: &str,
    page_num: usize,
    total_pages: usize,
    glyph_cache: &HashMap<char, Option<PromptGlyph>>,
    tip_polygons: &[printpdf::Polygon],
) -> Result<Vec<Op>, String> {
    let mut ops: Vec<Op> = Vec::new();

    // 四角实心黑定位块
    ops.push(Op::SetFillColor { col: rgb_color((0.0, 0.0, 0.0)) });
    for mr in preset.marker_rects_mm() {
        ops.push(Op::DrawRectangle { rectangle: rect_top_left_to_pdf(&mr, PaintMode::Fill) });
    }

    // 页眉书写帮助：矢量轮廓（不嵌字体），位于两上定位块之间、首行提示字上方空白带
    ops.push(Op::SetFillColor { col: rgb_color((0.22, 0.25, 0.24)) });
    for poly in tip_polygons {
        ops.push(Op::DrawPolygon { polygon: poly.clone() });
    }

    // 书写框：浅灰虚线副参考线 + 稍深落笔基线 + 黑框（分三组批画，颜色只切三次）
    ops.push(Op::SetOutlineThickness { pt: mm_to_pt(GUIDE_WIDTH_MM) });
    ops.push(Op::SetOutlineColor { col: rgb_color(GUIDE_RGB) });
    for c in &entry.cells {
        let b = preset.box_rect_mm(c.row, c.col);
        let pad = preset.inner_inset_mm() * 0.5;
        push_dashed_line(&mut ops, b.x + pad, b.y_top + b.h * 0.5, b.right() - pad, b.y_top + b.h * 0.5, GUIDE_DASH_MM, GUIDE_GAP_MM);
        push_dashed_line(&mut ops, b.cx(), b.y_top + pad, b.cx(), b.bottom() - pad, GUIDE_DASH_MM, GUIDE_GAP_MM);
    }

    ops.push(Op::SetOutlineColor { col: rgb_color(GUIDE_BASELINE_RGB) });
    for c in &entry.cells {
        let base_y = preset.baseline_y_top_mm(c.row, c.col);
        let b = preset.box_rect_mm(c.row, c.col);
        let pad = preset.inner_inset_mm() * 0.5;
        push_dashed_line(&mut ops, b.x + pad, base_y, b.right() - pad, base_y, GUIDE_BASELINE_DASH_MM, GUIDE_BASELINE_GAP_MM);
    }

    ops.push(Op::SetOutlineColor { col: rgb_color((0.08, 0.08, 0.08)) });
    ops.push(Op::SetOutlineThickness { pt: mm_to_pt(BOX_BORDER_MM) });
    for c in &entry.cells {
        let b = preset.box_rect_mm(c.row, c.col);
        ops.push(Op::DrawRectangle { rectangle: rect_top_left_to_pdf(&b, PaintMode::Stroke) });
    }

    // 提示字：矢量填充轮廓，固定缩放 + 共享基线锚定（与界面示意图同一几何）
    ops.push(Op::SetFillColor { col: rgb_color((0.14, 0.16, 0.18)) });
    for c in &entry.cells {
        let Some(ch) = c.ch() else { continue };
        let Some(Some((bez, ink_cx, upem))) = glyph_cache.get(&ch) else { continue };
        let mut placed = bez.clone();
        placed.apply_affine(preset.prompt_glyph_affine(c.row, c.col, *ink_cx, *upem));
        ops.push(Op::DrawPolygon { polygon: glyph_to_polygon(&placed) });
    }

    // 页脚 QR 与人眼可读编号
    let payload = encode_qr_payload(proj8, page_id);
    let qr = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::M)
        .map_err(|e| format!("QR 编码失败: {e:?}"))?;
    let qr_rect = preset.qr_rect_mm();
    push_qr_ops(&mut ops, &qr, &qr_rect);

    ops.push(Op::SetFillColor { col: rgb_color((0.1, 0.1, 0.1)) });
    push_show_text(
        &mut ops, PdfFontHandle::Builtin(BuiltinFont::Helvetica), 11.0,
        mm_to_pt(qr_rect.right() + 7.0), mm_to_pt(A4_H_MM - 275.0), page_id.to_string(),
    );
    push_show_text(
        &mut ops, PdfFontHandle::Builtin(BuiltinFont::Helvetica), 9.5,
        mm_to_pt(qr_rect.right() + 7.0), mm_to_pt(A4_H_MM - 284.0),
        format!("Sheet {page_num} / {total_pages}"),
    );
    Ok(ops)
}

pub fn build_template_pdf_bytes(
    preset: &Preset,
    pages: &[(String, TemplateEntry)],
    prompt_font: Option<&PromptFontData>,
) -> Result<Vec<u8>, String> {
    let Some(first) = pages.first() else { return Err("字帖页数不能为空".to_string()) };
    let project_id = &first.1.project_id;
    let proj8 = project_id.get(..8).ok_or("project_id 格式错误")?.to_ascii_lowercase();
    if pages.iter().any(|(_, e)| &e.project_id != project_id) {
        return Err("同一份字帖 PDF 内不允许混入不同项目的页".to_string());
    }

    let default_face = ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).map_err(|e| format!("提示字体解析失败: {e:?}"))?;
    let custom_face = prompt_font.and_then(|d| ttf_parser::Face::parse(&d.bytes, d.index).ok());
    let glyph_cache = cache_prompt_polygons(pages, custom_face.as_ref(), &default_face);
    let tip_polygons = build_page_tip_polygons(custom_face.as_ref(), &default_face);

    let mut doc = PdfDocument::new("Handwritten Font Template");
    let total_pages = pages.len();
    let mut pdf_pages = Vec::with_capacity(pages.len());
    for (idx, (page_id, entry)) in pages.iter().enumerate() {
        let ops = build_sheet_page_ops(preset, entry, page_id, &proj8, idx + 1, total_pages, &glyph_cache, &tip_polygons)?;
        pdf_pages.push(PdfPage::new(Mm(A4_W_MM as f32), Mm(A4_H_MM as f32), ops));
    }

    // subset_fonts=false：页脚只有内置 Helvetica，提示字一律用轮廓画矢量多边形（不嵌外部字体子集——子集字体在 Poppler/MuPDF 实测不兼容）；
    // image_optimization=None：禁止保存时对图像重采样/压缩改动像素几何，保证 A4 毫米几何与四角定位块不被缩放变形。
    let opts = PdfSaveOptions { optimize: true, subset_fonts: false, secure: true, image_optimization: None };
    Ok(doc.with_pages(pdf_pages).save(&opts, &mut Vec::new()))
}

/// 生成字帖并持久化到项目：先原子追加 `template_map.json` 再写 PDF，已打印的纸永不丢映射。
pub fn generate_template_pdf(
    project: &Project,
    preset: &Preset,
    input_chars: &[char],
    output_pdf_path: &Path,
) -> Result<GeneratedBatch, String> {
    let chars = dedupe_writable(&input_chars.iter().collect::<String>());
    if chars.is_empty() {
        return Err("没有需要手写的字符（空格和控制字符不需要填在方格里）".to_string());
    }

    let template_map = project.load_template_map()?;
    let yyyymmdd = core_model::now_stamp().0;
    let pages_chars = paginate_chars(&chars, preset);

    let mut entries_to_add = Vec::new();
    let mut page_ids = Vec::new();
    let mut working_map = template_map.clone();
    for (idx, page_chars) in pages_chars.iter().enumerate() {
        let pid = next_page_id(preset, &project.meta.project_id, &yyyymmdd, &working_map);
        let cells: Vec<TemplateCell> = page_chars.iter().enumerate().map(|(i, ch)| TemplateCell {
            row: (i / preset.cols as usize) as u16,
            col: (i % preset.cols as usize) as u16,
            codepoint: *ch as u32,
        }).collect();
        let entry = TemplateEntry {
            project_id: project.meta.project_id.clone(),
            preset_id: preset.id.to_string(),
            cols: preset.cols,
            rows: preset.rows,
            page_index: (idx + 1) as u32,
            cells,
        };
        working_map.insert(pid.clone(), entry.clone());
        page_ids.push(pid.clone());
        entries_to_add.push((pid, entry));
    }

    let (font_data, prompt_font_warning) = match &project.meta.prompt_font_path {
        Some(path) => match load_prompt_font_data(path, project.meta.prompt_font_index) {
            Ok(d) => (Some(d), None),
            Err(e) => (None, Some(format!("项目里选的提示字体读取失败（{e}），本次提示字已自动改用内置霞鹜文楷。"))),
        },
        None => (None, None),
    };
    let pdf_bytes = build_template_pdf_bytes(preset, &entries_to_add, font_data.as_ref())?;
    project.append_template_pages(entries_to_add)?;

    if let Some(parent) = output_pdf_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    core_model::atomic_write(output_pdf_path, &pdf_bytes).map_err(|e| format!("写入 PDF 失败: {e}"))?;

    Ok(GeneratedBatch {
        pdf_path: output_pdf_path.to_path_buf(), page_ids, pages: pages_chars.len(), chars, prompt_font_warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_font_file_never_embedded_and_bad_path_falls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let project = Project::create(tmp.path().join("p"), "测试", "TestFont", "TestFont").unwrap();

        // 项目选择的本机字体路径已失效：必须回退霞鹜文楷并给出提示，不中断出 PDF
        let mut p2 = project.clone();
        p2.meta.prompt_font_path = Some("/definitely/missing/font_does_not_exist.ttf".into());
        p2.save_meta().unwrap();
        let batch = generate_template_pdf(&p2, &crate::preset::PEN_A4, &['中', '，'], &tmp.path().join("out.pdf")).unwrap();
        assert!(batch.prompt_font_warning.is_some(), "字体文件不可用时必须给出回退提示");
        let bytes = std::fs::read(&batch.pdf_path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("/FontFile"), "PDF 绝不能嵌入外部字体文件");

        // 显式传入有效本地字体字节（用内置霞鹜当外部输入模拟本地文件）也不产生嵌入字体
        let data = PromptFontData { bytes: PROMPT_FONT_TTF.to_vec(), index: 0 };
        let b2 = build_template_pdf_bytes(&crate::preset::PEN_A4, &[(batch.page_ids[0].clone(), project.load_template_map().unwrap()[&batch.page_ids[0]].clone())], Some(&data)).unwrap();
        assert!(!String::from_utf8_lossy(&b2).contains("/FontFile"));
    }

    #[test]
    fn page_tip_lines_fit_between_markers_and_prompt_strip() {
        use crate::preset::all_presets;
        use kurbo::Shape;
        let default_face = ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).unwrap();
        let mut cache = HashMap::new();
        let mut line_rects = Vec::new();
        line_rects.extend(layout_page_tip_line(&mut cache, None, &default_face, PAGE_TIP_LINE1, PAGE_TIP_LINE1_Y_MM).into_iter().map(|(r, _)| r));
        line_rects.extend(layout_page_tip_line(&mut cache, None, &default_face, PAGE_TIP_LINE2, PAGE_TIP_LINE2_Y_MM).into_iter().map(|(r, _)| r));
        assert!(line_rects.len() >= PAGE_TIP_LINE1.chars().count() - 1, "页眉提示字应大多数字形成功落位");

        for p in all_presets() {
            // 首行提示字墨迹最高点（跨典型高字）
            let mut first_prompt_top = f64::INFINITY;
            for ch in ['中', '国', '的', '一', 'A', 'g', '，'] {
                let gid = default_face.glyph_index(ch).unwrap();
                let mut bez = crate::prompt_font::outline_glyph_bez(&default_face, gid).unwrap();
                let bb0 = Shape::bounding_box(&bez);
                bez.apply_affine(p.prompt_glyph_affine(0, 0, (bb0.x0 + bb0.x1) * 0.5, default_face.units_per_em() as f64));
                first_prompt_top = first_prompt_top.min(Shape::bounding_box(&bez).y0);
            }
            for r in &line_rects {
                assert!(r.y_top >= 10.5 && r.bottom() <= first_prompt_top - 2.5,
                    "{} 页眉提示纵向越界或过近首行提示字：y_top={} bottom={} prompt_top={}", p.id, r.y_top, r.bottom(), first_prompt_top);
                assert!(r.x >= 22.0 && r.right() <= 188.0, "{} 页眉提示横向越界：{}..{}", p.id, r.x, r.right());
                for m in p.marker_rects_mm() {
                    assert!(r.clearance_mm(&m) > 3.0, "{} 页眉提示离定位块太近", p.id);
                }
            }
        }
    }
}
