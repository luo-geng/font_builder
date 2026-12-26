use image::RgbImage;
use rayon::prelude::*;

/// 3×3 单应矩阵（行优先 H[行][列]，内部坐标为 (x, y, 1)）。
pub type Homography = [[f64; 3]; 3];

/// 由 4 对对应点计算单应矩阵 `H`，使 `H * src[i] ≈ dst[i]`（DLT 线性方程，部分主元高斯消元）。
pub fn compute_homography(src: &[(f64, f64); 4], dst: &[(f64, f64); 4]) -> Option<Homography> {
    // 8x9 增广矩阵，未知量 [h11, h12, h13, h21, h22, h23, h31, h32]，h33 = 1
    let mut a = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let (x, y) = src[i];
        let (u, v) = dst[i];
        a[i * 2] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        a[i * 2 + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }

    for col in 0..8 {
        // 部分主元
        let mut pivot = col;
        for r in (col + 1)..8 {
            if a[r][col].abs() > a[pivot][col].abs() { pivot = r; }
        }
        if a[pivot][col].abs() < 1e-12 {
            return None; // 退化共线点，无法求单应
        }
        a.swap(col, pivot);
        let div = a[col][col];
        for j in col..9 { a[col][j] /= div; }
        for r in 0..8 {
            if r == col { continue; }
            let factor = a[r][col];
            if factor.abs() < 1e-15 { continue; }
            for j in col..9 { a[r][j] -= factor * a[col][j]; }
        }
    }

    let mut h = [[0.0; 3]; 3];
    h[0][0] = a[0][8]; h[0][1] = a[1][8]; h[0][2] = a[2][8];
    h[1][0] = a[3][8]; h[1][1] = a[4][8]; h[1][2] = a[5][8];
    h[2][0] = a[6][8]; h[2][1] = a[7][8]; h[2][2] = 1.0;
    Some(h)
}

pub fn apply_h(h: &Homography, x: f64, y: f64) -> (f64, f64) {
    let d = h[2][0] * x + h[2][1] * y + h[2][2];
    if d.abs() < 1e-12 { return (f64::NAN, f64::NAN); }
    ((h[0][0] * x + h[0][1] * y + h[0][2]) / d, (h[1][0] * x + h[1][1] * y + h[1][2]) / d)
}

/// 逆向双线性采样把原图按 `h_dst_to_src` 映射到 `out_w × out_h` 标准画布（界外填白）。
/// 使用 rayon 并行按行填充，避免 2480×3508 大画布在 debug 下单线程缓慢。
pub fn warp_rgb_to_canonical(src: &RgbImage, h_dst_to_src: &Homography, out_w: u32, out_h: u32) -> RgbImage {
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let raw = src.as_raw();
    let row_bytes = (out_w * 3) as usize;
    let mut out = vec![255u8; row_bytes * out_h as usize];

    out.par_chunks_mut(row_bytes).enumerate().for_each(|(vy, row)| {
        let y = vy as f64 + 0.5;
        let [[a, b, c], [d, e, f], [g, h, _]] = *h_dst_to_src;
        for vx in 0..out_w {
            let x = vx as f64 + 0.5;
            let den = g * x + h * y + 1.0;
            if den.abs() < 1e-9 {
                continue;
            }
            let sx = (a * x + b * y + c) / den - 0.5;
            let sy = (d * x + e * y + f) / den - 0.5;
            if sx < -0.5 || sy < -0.5 || sx >= sw as f64 - 0.5 || sy >= sh as f64 - 0.5 {
                continue; // 保持白色
            }
            let x0 = sx.floor() as i32;
            let y0 = sy.floor() as i32;
            let tx = (sx - x0 as f64) as f32;
            let ty = (sy - y0 as f64) as f32;
            let x1 = (x0 + 1).clamp(0, sw - 1).max(0);
            let y1 = (y0 + 1).clamp(0, sh - 1).max(0);
            let x0c = x0.clamp(0, sw - 1).max(0);
            let y0c = y0.clamp(0, sh - 1).max(0);

            let idx00 = ((y0c * sw + x0c) * 3) as usize;
            let idx10 = ((y0c * sw + x1) * 3) as usize;
            let idx01 = ((y1 * sw + x0c) * 3) as usize;
            let idx11 = ((y1 * sw + x1) * 3) as usize;

            let di = vx as usize * 3;
            for ch in 0..3 {
                let p00 = raw[idx00 + ch] as f32;
                let p10 = raw[idx10 + ch] as f32;
                let p01 = raw[idx01 + ch] as f32;
                let p11 = raw[idx11 + ch] as f32;
                let top = p00 + (p10 - p00) * tx;
                let bot = p01 + (p11 - p01) * tx;
                row[di + ch] = (top + (bot - top) * ty).round().clamp(0.0, 255.0) as u8;
            }
        }
    });

    RgbImage::from_raw(out_w, out_h, out).expect("warp 输出缓冲尺寸匹配")
}

pub fn marker_centroid_in_window(gray: &image::GrayImage, approx: (f64, f64), radius: i32) -> (f64, f64) {
    let (w, h) = (gray.width() as i32, gray.height() as i32);
    let cx0 = approx.0.round() as i32;
    let cy0 = approx.1.round() as i32;
    let x0 = (cx0 - radius).max(0);
    let y0 = (cy0 - radius).max(0);
    let x1 = (cx0 + radius).clamp(0, w - 1);
    let y1 = (cy0 + radius).clamp(0, h - 1);
    if x1 <= x0 || y1 <= y0 { return approx; }

    let mut max_v = 0u8;
    for y in y0..=y1 {
        for x in x0..=x1 {
            max_v = max_v.max(gray.get_pixel(x as u32, y as u32).0[0]);
        }
    }
    let bg = max_v.max(100) as f32;
    let cutoff = bg * 0.6;
    let mut wsum = 0.0f64;
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let v = gray.get_pixel(x as u32, y as u32).0[0] as f32;
            if v < cutoff {
                let weight = (bg - v) as f64;
                wsum += weight;
                sx += weight * (x as f64 + 0.5);
                sy += weight * (y as f64 + 0.5);
            }
        }
    }
    if wsum < 10.0 { approx } else { (sx / wsum, sy / wsum) }
}
