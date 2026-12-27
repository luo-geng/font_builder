//! 字帖局部放大样张示意图：与 PDF 共用 `Preset::prompt_glyph_affine` 几何，所见即所得。

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Rgba, RgbaImage};

use core_template::{Preset, PromptFontData};

use crate::render_img::{blit_mask, prompt_font_glyph_for, rgba_to_render_image};

fn fill_rect_px(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]) {
    for y in y0.max(0)..y1.min(img.height() as i32) {
        for x in x0.max(0)..x1.min(img.width() as i32) {
            img.put_pixel(x as u32, y as u32, Rgba([c[0], c[1], c[2], 255]));
        }
    }
}

fn stroke_rect_px(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, t: i32, c: [u8; 3]) {
    fill_rect_px(img, x, y, x + w, y + t, c);
    fill_rect_px(img, x, y + h - t, x + w, y + h, c);
    fill_rect_px(img, x, y, x + t, y + h, c);
    fill_rect_px(img, x + w - t, y, x + w, y + h, c);
}

fn dashed_line_px(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, px_per_mm: f64, dash_mm: f64, gap_mm: f64, c: [u8; 3]) {
    let len = (x1 - x0).abs().max((y1 - y0).abs()) as f64;
    if len <= 0.0 { return; }
    let dash = dash_mm * px_per_mm;
    let period = (dash_mm + gap_mm) * px_per_mm;
    let vertical = x0 == x1; // 横线画 2px 高、竖线画 2px 宽，保证横竖参考线粗细一致
    let mut s = 0.0;
    while s + 2.0 <= len {
        let e = (s + dash).min(len);
        let (a, b) = (s / len, e / len);
        let (sx0, sy0) = ((x0 as f64 + (x1 - x0) as f64 * a) as i32, (y0 as f64 + (y1 - y0) as f64 * a) as i32);
        let (sx1, sy1) = ((x0 as f64 + (x1 - x0) as f64 * b) as i32, (y0 as f64 + (y1 - y0) as f64 * b) as i32);
        if vertical {
            fill_rect_px(img, sx0, sy0.min(sy1), sx0 + 2, sy0.max(sy1) + 1, c);
        } else {
            fill_rect_px(img, sx0.min(sx1), sy0, sx0.max(sx1) + 1, sy0 + 2, c);
        }
        s += period;
    }
}

/// 生成前 3 列 × 2 行的放大方格样张（提示字位置与 PDF 完全一致，可用自选本地提示字体）。
pub fn render_paper_detail(preset: &Preset, chars: &[char], prompt_font: Option<&PromptFontData>) -> Arc<RenderImage> {
    rgba_to_render_image(render_paper_detail_rgba(preset, chars, prompt_font))
}

/// 纯 RGBA 版本：便于单元测试直接存 PNG 核查。
pub fn render_paper_detail_rgba(preset: &Preset, chars: &[char], prompt_font: Option<&PromptFontData>) -> RgbaImage {
    let cols = 3u32.min(preset.cols as u32).max(1);
    let rows = 2u32.min(preset.rows as u32).max(1);
    let box_px: f64 = if preset.box_side_mm() > 32.0 { 90.0 } else if preset.box_side_mm() > 25.0 { 84.0 } else { 86.0 };
    let px_per_mm = box_px / preset.box_side_mm();
    let header_px = preset.header_h_mm * px_per_mm;
    let row_gap_px = preset.row_gap_mm * px_per_mm;
    let col_gap_px = (preset.pitch_w_mm() - preset.box_side_mm()).max(2.0) * px_per_mm;

    let pad = 16.0;
    let pitch_x = box_px + col_gap_px;
    let pitch_y = header_px + box_px + row_gap_px;
    let w = (pad * 2.0 + cols as f64 * box_px + (cols - 1) as f64 * col_gap_px) as u32;
    let h = (pad * 2.0 + rows as f64 * pitch_y - row_gap_px + 6.0) as u32;
    let mut buf = RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]));
    // 自定义提示字体只解析一次 Face，6 个格子共用（原实现每画一个字就重新 parse 一遍字体文件）
    let custom_face = prompt_font.and_then(|d| ttf_parser::Face::parse(&d.bytes, d.index).ok());

    for r in 0..rows as u16 {
        for c in 0..cols as u16 {
            let box_mm = preset.box_rect_mm(r, c);
            let bx = (pad + c as f64 * pitch_x).round() as i32;
            let by = (pad + r as f64 * pitch_y + header_px).round() as i32;
            let side = box_px.round() as i32;

            // 浅灰虚线参考线：基线（#CCCCCC）略深略密，50% 副线（#DCDCDC）更浅更疏，与 PDF 参数一致
            let sub_gray = [0xDC, 0xDC, 0xDC];
            let base_gray = [0xCC, 0xCC, 0xCC];
            let pad_px = (preset.inner_inset_mm() * 0.5 * px_per_mm).round() as i32;
            let (lx0, lx1) = (bx + pad_px, bx + side - pad_px);
            let (ty0, ty1) = (by + pad_px, by + side - pad_px);
            let cy_base = (by as f64 + box_px * core_template::preset::BASELINE_FRAC_IN_BOX).round() as i32;
            dashed_line_px(&mut buf, lx0, cy_base, lx1, cy_base, px_per_mm,
                core_template::preset::GUIDE_BASELINE_DASH_MM, core_template::preset::GUIDE_BASELINE_GAP_MM, base_gray);
            let cy_mid = (by as f64 + box_px * 0.5).round() as i32;
            dashed_line_px(&mut buf, lx0, cy_mid, lx1, cy_mid, px_per_mm,
                core_template::preset::GUIDE_DASH_MM, core_template::preset::GUIDE_GAP_MM, sub_gray);
            dashed_line_px(&mut buf, bx + side / 2, ty0, bx + side / 2, ty1, px_per_mm,
                core_template::preset::GUIDE_DASH_MM, core_template::preset::GUIDE_GAP_MM, sub_gray);
            stroke_rect_px(&mut buf, bx, by, side, side, 2, [56, 66, 70]);

            // 提示字：与 PDF 共用 prompt_glyph_affine（固定缩放 + 共享基线，不按单字墨迹底边对齐）
            // 注意 idx 按示意图自身列数 cols（3 列）取前 6 个字，不能乘整页列数 preset.cols
            let idx = r as usize * cols as usize + c as usize;
            if let Some(&ch) = chars.get(idx) {
                if let Some((bez, upem)) = prompt_font_glyph_for(custom_face.as_ref(), ch) {
                    let b = kurbo::Shape::bounding_box(&bez);
                    if b.width() > 0.0 && b.height() > 0.0 {
                        let mm_to_px = kurbo::Affine::new([
                            px_per_mm, 0.0, 0.0, px_per_mm,
                            bx as f64 - box_mm.x * px_per_mm,
                            by as f64 - box_mm.y_top * px_per_mm,
                        ]);
                        let aff_px = mm_to_px * preset.prompt_glyph_affine(r, c, (b.x0 + b.x1) * 0.5, upem);
                        let mut placed = bez.clone();
                        placed.apply_affine(aff_px);
                        let pb = kurbo::Shape::bounding_box(&placed);
                        let pad = 4.0;
                        let (ox, oy) = ((pb.x0 - pad).floor(), (pb.y0 - pad).floor());
                        let pw = (pb.x1 - ox).ceil() as u32 + 2;
                        let ph = (pb.y1 - oy).ceil() as u32 + 2;
                        let local_aff = kurbo::Affine::translate((-ox, -oy)) * aff_px;
                        let mask = core_vector::render_bez_mask(&bez, local_aff, pw, ph);
                        blit_mask(&mut buf, &mask, ox as i32, oy as i32, [36, 40, 46], 0.95);
                    }
                }
            }
        }
    }

    buf
}
