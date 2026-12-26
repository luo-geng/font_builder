//! 字帖局部放大样张示意图：与 PDF 共用 preset.prompt_rect_mm 几何，所见即所得。

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Rgba, RgbaImage};
use kurbo::{BezPath, Point};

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

fn map_curve_bottom(src: &BezPath, x_left_in_patch: f64, bx0: f64, base_y_in_patch: f64, by0: f64, s: f64) -> BezPath {
    let f = |p: Point| Point::new(x_left_in_patch + (p.x - bx0) * s, base_y_in_patch - (p.y - by0) * s);
    let mut out = BezPath::new();
    for el in src.elements() {
        match *el {
            kurbo::PathEl::MoveTo(p) => out.move_to(f(p)),
            kurbo::PathEl::LineTo(p) => out.line_to(f(p)),
            kurbo::PathEl::QuadTo(c, p) => out.quad_to(f(c), f(p)),
            kurbo::PathEl::CurveTo(c1, c2, p) => out.curve_to(f(c1), f(c2), f(p)),
            kurbo::PathEl::ClosePath => out.close_path(),
        }
    }
    out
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

    for r in 0..rows as u16 {
        for c in 0..cols as u16 {
            let box_mm = preset.box_rect_mm(r, c);
            let bx = (pad + c as f64 * pitch_x).round() as i32;
            let by = (pad + r as f64 * pitch_y + header_px).round() as i32;
            let side = box_px.round() as i32;

            // 浅青参考线（位置按真实 mm 比例）
            let cy_base = (by as f64 + box_px * core_template::preset::BASELINE_FRAC_IN_BOX).round() as i32;
            fill_rect_px(&mut buf, bx + 4, cy_base, bx + side - 4, cy_base + 1, [0x8F, 0xD6, 0xDE]);
            let cy_mid = (by as f64 + box_px * 0.5).round() as i32;
            fill_rect_px(&mut buf, bx + 4, cy_mid, bx + side - 4, cy_mid + 1, [0xD5, 0xF0, 0xF2]);
            fill_rect_px(&mut buf, bx + side / 2, by + 4, bx + side / 2 + 1, by + side - 4, [0xD5, 0xF0, 0xF2]);
            stroke_rect_px(&mut buf, bx, by, side, side, 2, [56, 66, 70]);

            // 提示字：与 PDF 相同的 prompt_rect_mm 目标框映射（固定缩放，不按单字外框拉伸）
            let idx = r as usize * preset.cols as usize + c as usize;
            if let Some(&ch) = chars.get(idx) {
                if let Some((bez, upem)) = prompt_font_glyph_for(prompt_font, ch) {
                    let b = kurbo::Shape::bounding_box(&bez);
                    if b.width() > 0.0 && b.height() > 0.0 {
                        let r_mm = preset.prompt_rect_mm(r, c, b.width(), b.height(), upem);
                        let rx = bx as f64 + (r_mm.x - box_mm.x) * px_per_mm;
                        let ry = by as f64 + (r_mm.y_top - box_mm.y_top) * px_per_mm;
                        let rw = r_mm.w * px_per_mm;
                        let rh = r_mm.h * px_per_mm;
                        // 固定缩放 + 墨迹左下 bbox 角精确映射到目标框左下角，所有提示字底部严格对齐
                        let s = rw / b.width();
                        let pw = (rw.ceil() as u32) + 10;
                        let ph = (rh.ceil() as u32) + 10;
                        let b_in_patch = ph as f64 - 5.0;
                        let local = map_curve_bottom(&bez, 5.0, b.x0, b_in_patch, b.y0, s);
                        let mask = core_vector::render_bez_mask(&local, kurbo::Affine::IDENTITY, pw, ph);
                        let dst_x = (rx - 5.0).round() as i32;
                        let dst_y = ((ry + rh) - b_in_patch).round() as i32;
                        blit_mask(&mut buf, &mask, dst_x, dst_y, [36, 40, 46], 0.95);
                    }
                }
            }
        }
    }

    buf
}
