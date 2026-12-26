//! 字帖局部放大样张示意图：清楚展示提示字、浅青基线与方框细节（避免整页缩到 300px 后看不清）。

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Rgba, RgbaImage};
use kurbo::{BezPath, Point};

use core_template::Preset;

use crate::render_img::{blit_mask, ref_glyph_bez, rgba_to_render_image};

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

fn draw_prompt_px(buf: &mut RgbaImage, ch: char, cx_px: f64, baseline_px: f64, glyph_h_px: f64) {
    let Some((bez, b)) = ref_glyph_bez(ch) else { return };
    let patch = (glyph_h_px * 2.2).ceil() as u32 + 8;
    let s = glyph_h_px / b.height().max(1.0);
    let gcx = (b.x0 + b.x1) / 2.0;
    let c_in = patch as f64 / 2.0;
    let b_in = patch as f64 * 0.75;

    let local = map_curve(&bez, gcx, c_in, b_in, s);
    let mask = core_vector::render_bez_mask(&local, kurbo::Affine::IDENTITY, patch, patch);
    blit_mask(buf, &mask, (cx_px - c_in).round() as i32, (baseline_px - b_in).round() as i32, [40, 48, 52], 0.95);
}

fn map_curve(src: &BezPath, gcx: f64, cx_px: f64, base_y_px: f64, scale: f64) -> BezPath {
    let f = |p: Point| Point::new(cx_px + (p.x - gcx) * scale, base_y_px - p.y * scale);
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

/// 生成前 3 列 × 2 行的放大方格样张（展示书写框、浅青基线/中线、框外提示字的实际相对位置）。
pub fn render_paper_detail(preset: &Preset, chars: &[char]) -> Arc<RenderImage> {
    let cols = 3u32.min(preset.cols as u32).max(1);
    let rows = 2u32.min(preset.rows as u32).max(1);
    let box_px: f64 = if preset.box_side_mm() > 32.0 { 92.0 } else if preset.box_side_mm() > 25.0 { 80.0 } else { 78.0 };
    // 提示条像素高按预设真实 mm 比例换算，提示字在示意里放到清晰可读大小
    let header_px = (preset.header_h_mm / preset.box_side_mm() * box_px).max(30.0);
    let row_gap_px = (preset.row_gap_mm / preset.box_side_mm() * box_px).max(12.0);
    let col_gap_px = ((preset.pitch_w_mm() - preset.box_side_mm()) / preset.box_side_mm() * box_px).max(16.0);

    let pad = 18.0;
    let pitch_x = box_px + col_gap_px;
    let pitch_y = header_px + box_px + row_gap_px;
    let w = (pad * 2.0 + cols as f64 * box_px + (cols - 1) as f64 * col_gap_px) as u32;
    let h = (pad * 2.0 + rows as f64 * pitch_y - row_gap_px + 6.0) as u32;
    let mut buf = RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]));

    for r in 0..rows as u16 {
        for c in 0..cols as u16 {
            let bx = (pad + c as f64 * pitch_x).round() as i32;
            let by = (pad + r as f64 * pitch_y + header_px).round() as i32;
            let side = box_px.round() as i32;

            // 浅青中心线与基线（屏幕预览色，纸面印刷色更浅）
            let cy_base = (by as f64 + box_px * core_template::preset::BASELINE_FRAC_IN_BOX).round() as i32;
            fill_rect_px(&mut buf, bx + 4, cy_base, bx + side - 4, cy_base + 1, [0x8F, 0xD6, 0xDE]);
            let cy_mid = (by as f64 + box_px * 0.5).round() as i32;
            fill_rect_px(&mut buf, bx + 4, cy_mid, bx + side - 4, cy_mid + 1, [0xD5, 0xF0, 0xF2]);
            fill_rect_px(&mut buf, bx + side / 2, by + 4, bx + side / 2 + 1, by + side - 4, [0xD5, 0xF0, 0xF2]);

            stroke_rect_px(&mut buf, bx, by, side, side, 2, [56, 66, 70]);

            let idx = r as usize * preset.cols as usize + c as usize;
            if let Some(&ch) = chars.get(idx) {
                let cx = bx as f64 + box_px / 2.0;
                // 提示字底放在书写框顶上方，高度与提示条匹配（清楚可读）
                let glyph_h = (header_px * 0.68).min(22.0);
                draw_prompt_px(&mut buf, ch, cx, by as f64 - 4.0, glyph_h);
            }
        }
    }

    rgba_to_render_image(buf)
}
