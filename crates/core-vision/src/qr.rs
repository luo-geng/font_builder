use image::GrayImage;

use crate::raster::RenderedPage;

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

/// 在原始渲染图与纠偏后的图上依次尝试找 QR（原图找不到再试旋转 90/180/270 等场景由上层调用）。
pub fn find_page_qr(page: &RenderedPage) -> Option<String> {
    decode_qr_texts(&page.to_gray_image()).into_iter().next()
}
