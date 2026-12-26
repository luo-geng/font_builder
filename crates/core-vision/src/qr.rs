use image::GrayImage;

use crate::raster::RenderedPage;

/// 用 `rqrr` 在灰度图上查找并解码所有 QR，返回解码出的文本列表。
pub fn decode_qr_texts(gray: &GrayImage) -> Vec<String> {
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
        gray.width() as usize,
        gray.height() as usize,
        |x, y| gray.get_pixel(x as u32, y as u32).0[0],
    );
    let grids = prepared.detect_grids();
    let mut out = Vec::new();
    for g in grids {
        if let Ok((_meta, text)) = g.decode() {
            out.push(text);
        }
    }
    out
}

/// 在原始渲染图与纠偏后的图上依次尝试找 QR（原图找不到再试旋转 90/180/270 等场景由上层调用）。
pub fn find_page_qr(page: &RenderedPage) -> Option<String> {
    decode_qr_texts(&page.to_gray_image()).into_iter().next()
}
