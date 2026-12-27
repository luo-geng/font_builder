use image::GrayImage;

/// 用 `rqrr` 在灰度图上查找并解码所有 QR，返回解码出的文本列表。
pub fn decode_qr_texts(gray: &GrayImage) -> Vec<String> {
    decode_qr_with_centers(gray).into_iter().map(|(t, _, _)| t).collect()
}

/// 解码灰度图中的所有 QR 并返回每个二维码的几何中心像素坐标 `(text, cx_px, cy_px)`。
/// 上层用中心坐标校验二维码是否位于页脚预期位置（防止纸张倒放/侧放时把旋转灰度图解出的编号拿去切未转正的图）。
pub fn decode_qr_with_centers(gray: &GrayImage) -> Vec<(String, f64, f64)> {
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
        gray.width() as usize,
        gray.height() as usize,
        |x, y| gray.get_pixel(x as u32, y as u32).0[0],
    );
    let grids = prepared.detect_grids();
    let mut out = Vec::new();
    for g in grids {
        if let Ok((_meta, text)) = g.decode() {
            let cx = g.bounds.iter().map(|p| p.x as f64).sum::<f64>() / 4.0;
            let cy = g.bounds.iter().map(|p| p.y as f64).sum::<f64>() / 4.0;
            out.push((text, cx, cy));
        }
    }
    out
}

/// 检查二维码中心是否位于 canonical 页脚二维码设计位置的合理邻域内（x≈34~58mm, y≈263~287mm，外放约 ±20mm 容差）。
/// 纸放颠倒 180° 时二维码中心会落在右上部 (x≈164mm, y≈22mm)，绝不落在这个区域，从几何上杜绝切错格。
fn qr_center_in_footer(cx_px: f64, cy_px: f64) -> bool {
    use core_template::preset::{A4_H_MM, A4_W_MM, CANONICAL_H, CANONICAL_W};
    let cx_mm = cx_px * A4_W_MM / CANONICAL_W as f64;
    let cy_mm = cy_px * A4_H_MM / CANONICAL_H as f64;
    (16.0..=76.0).contains(&cx_mm) && (245.0..=295.0).contains(&cy_mm)
}

/// 在 canonical 灰度图中找第一个「中心位于页脚区域且载荷合法 HF1」的二维码，直接返回 `(proj8, page_id)`。
/// 先在全图上做二值化与网格检测（阈值不受裁剪影响），但对非页脚网格跳过昂贵的纠错解码；
/// 载荷只解析一次（旧实现先校验一遍、调用方再解码一遍）。
pub(crate) fn decode_footer_qr_payload(canon_gray: &GrayImage) -> Option<(String, String)> {
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
        canon_gray.width() as usize,
        canon_gray.height() as usize,
        |x, y| canon_gray.get_pixel(x as u32, y as u32).0[0],
    );
    for g in prepared.detect_grids() {
        let cx = g.bounds.iter().map(|p| p.x as f64).sum::<f64>() / 4.0;
        let cy = g.bounds.iter().map(|p| p.y as f64).sum::<f64>() / 4.0;
        if !qr_center_in_footer(cx, cy) { continue; }
        if let Ok((_meta, text)) = g.decode() {
            if let Some(payload) = core_template::decode_qr_payload(&text) {
                return Some(payload);
            }
        }
    }
    None
}
