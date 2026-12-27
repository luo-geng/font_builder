use image::{GrayImage, Luma, RgbImage};

use crate::cc::despeckle_in_place;

fn percentile_from_hist(hist: &[u64; 256], total: usize, p: f64) -> u8 {
    let target = (total as f64 * p).ceil() as u64;
    let mut acc = 0u64;
    for i in 0..256 {
        acc += hist[i];
        if acc >= target { return i as u8; }
    }
    255
}

/// 格子内墨迹提取：参考线为浅灰虚线 `#D8D8D8`（R≈216，黑白打印同 R），R 通道亮度接近纸白。
/// 1) 在 R 通道上估计局部纸色（85 百分位，抗阴影且不受大面积墨迹影响）；
/// 2) 比例阈值 `R < bg_R * 0.72`（封顶 185）：参考线 R 比值约 0.85~0.9 判白消失，黑/蓝黑墨水比值 0.2~0.4 判墨；
/// 3) 连通域去小噪点（面积 <5px² 的椒盐噪点清除）。
/// 返回 `(二值掩码 255=墨, 清理后总墨点数)`。
pub fn extract_cell_ink(canon: &RgbImage, x0: u32, y0: u32, side: u32) -> (GrayImage, usize) {
    let mut hist = [0u64; 256];
    for y in 0..side {
        for x in 0..side {
            let gx = (x0 + x).min(canon.width().saturating_sub(1));
            let gy = (y0 + y).min(canon.height().saturating_sub(1));
            hist[canon.get_pixel(gx, gy).0[0] as usize] += 1;
        }
    }
    let bg_r = percentile_from_hist(&hist, (side * side) as usize, 0.85) as f32;
    let thr = (bg_r * 0.72).min(185.0);

    let mut mask = GrayImage::new(side, side);
    for (i, px) in mask.as_mut().iter_mut().enumerate() {
        let gx = (x0 + (i as u32 % side)).min(canon.width().saturating_sub(1));
        let gy = (y0 + (i as u32 / side)).min(canon.height().saturating_sub(1));
        *px = if (canon.get_pixel(gx, gy).0[0] as f32) < thr { 255 } else { 0 };
    }
    let kept = despeckle_in_place(&mut mask, 5);
    (mask, kept)
}

/// 单张外部图片（照片/截图）二值化并裁成内嵌边距的正方形墨迹掩码（不做字符识别）。
/// 与模板导入不同，照片笔色未知，因此用亮度通道提墨迹。
pub fn binarize_single_image(rgb: &RgbImage) -> Result<GrayImage, String> {
    let (w, h) = rgb.dimensions();
    if w < 8 || h < 8 { return Err("图片尺寸太小".into()); }
    // 先把亮度写进 mask 缓冲兼作暂存，阈值算好后原地改成 0/255 二值掩码，省一整张灰度图分配
    let mut mask = GrayImage::new(w, h);
    let mut hist = [0u64; 256];
    for (i, px) in rgb.pixels().enumerate() {
        let r = px.0[0] as u32; let g = px.0[1] as u32; let b = px.0[2] as u32;
        let l = ((299 * r + 587 * g + 114 * b) / 1000) as u8;
        mask.as_mut()[i] = l;
        hist[l as usize] += 1;
    }
    let bg = percentile_from_hist(&hist, (w * h) as usize, 0.85) as f32;
    let thr = (bg * 0.72).min(200.0);
    for b in mask.as_mut().iter_mut() {
        *b = if (*b as f32) < thr { 255 } else { 0 };
    }
    let min_area = ((w as u64 * h as u64) / 40000).max(4) as u32;
    let kept = despeckle_in_place(&mut mask, min_area);
    let clean = &mask;
    if kept < 30 {
        return Err("没有在图片中检测到明显字迹，请换一张更清晰、背景干净的照片".into());
    }

    // 求墨迹外接框，扩成正方形并留 10% 边距
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            if clean.get_pixel(x, y).0[0] > 0 {
                x0 = x0.min(x); y0 = y0.min(y);
                x1 = x1.max(x); y1 = y1.max(y);
            }
        }
    }
    let bw = (x1 - x0 + 1).max(1);
    let bh = (y1 - y0 + 1).max(1);
    let side = ((bw.max(bh) as f32) * 1.25).ceil() as u32;
    let mut square = GrayImage::new(side, side); // GrayImage::new 已全 0 背景
    let ox = (side - bw) as i32 / 2 - x0 as i32;
    let oy = (side - bh) as i32 / 2 - y0 as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if clean.get_pixel(x, y).0[0] > 0 {
                let nx = (x as i32 + ox) as u32;
                let ny = (y as i32 + oy) as u32;
                if nx < side && ny < side { square.put_pixel(nx, ny, Luma([255])); }
            }
        }
    }
    Ok(square)
}
