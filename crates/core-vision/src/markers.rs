use image::GrayImage;

use crate::cc::{Component, label_components_4};
use crate::homography::marker_centroid_in_window;
use core_template::preset::{CANONICAL_H, CANONICAL_W, MARKER_SIZE_MM, A4_W_MM, PEN_A4};

fn otsu_threshold(gray: &GrayImage) -> u8 {
    let mut hist = [0u64; 256];
    for p in gray.pixels() { hist[p.0[0] as usize] += 1; }
    let total = (gray.width() * gray.height()) as u64;
    let sum_all: u64 = (0..256u64).map(|i| i * hist[i as usize]).sum();
    let mut sum_b = 0u64;
    let mut w_b = 0u64;
    let mut best = 0f64;
    let mut best_t = 120u8;
    for t in 0..256usize {
        w_b += hist[t];
        if w_b == 0 { continue; }
        let w_f = total - w_b;
        if w_f == 0 { break; }
        sum_b += (t as u64) * hist[t];
        let m_b = sum_b as f64 / w_b as f64;
        let m_f = (sum_all - sum_b) as f64 / w_f as f64;
        let between = w_b as f64 * w_f as f64 * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            best_t = t as u8;
        }
    }
    best_t
}

/// 在一张灰度图上检测四角实心黑定位块，返回原图坐标下的 `[TL, TR, BR, BL]` 中心点（亚像素细化）。
/// 若找不到 4 个角返回 None。
pub fn detect_markers_on_gray(gray: &GrayImage) -> Option<[(f64, f64); 4]> {
    let ow = gray.width();
    let oh = gray.height();
    if ow < 200 || oh < 200 { return None; }

    // 统一缩到约 600px 宽做快速连通域粗检（与扫描 DPI 无关，标记边长约 23px）
    let target_w = 600u32;
    let scale = ow as f64 / target_w as f64;
    let dw = (ow as f64 / scale).round() as u32;
    let dh = (oh as f64 / scale).round() as u32;
    let x_idx: Vec<u32> = (0..dw).map(|x| ((x as f64 * scale) as u32).min(ow - 1)).collect();
    let y_idx: Vec<u32> = (0..dh).map(|y| ((y as f64 * scale) as u32).min(oh - 1)).collect();
    let mut small = GrayImage::new(dw, dh);
    for y in 0..dh {
        for x in 0..dw {
            small.put_pixel(x, y, *gray.get_pixel(x_idx[x as usize], y_idx[y as usize]));
        }
    }

    let otsu = otsu_threshold(&small) as f32;
    let thr = otsu.clamp(60.0, 175.0) as u8;
    let fg: Vec<bool> = small.pixels().map(|p| p.0[0] <= thr).collect();
    let (comps, _) = label_components_4(dw, dh, &fg);

    let exp_side = MARKER_SIZE_MM / A4_W_MM * dw as f64;
    let expected = PEN_A4.marker_centers_canon_px().map(|(x, y)| {
        (x / CANONICAL_W as f64 * dw as f64, y / CANONICAL_H as f64 * dh as f64)
    });
    let chosen = pick_quad_marker_indices(&comps, dw, dh, expected)?;

    let radius = (exp_side * scale * 0.75) as i32;
    let mut out = [(0.0, 0.0); 4];
    for q in 0..4 {
        let c = &comps[chosen[q]];
        let approx = (c.cx() * scale, c.cy() * scale);
        out[q] = marker_centroid_in_window(gray, approx, radius.max(8));
    }
    Some(out)
}

/// 在四个象限内分别挑「面积/边长/方正度/实心填充率达标且离预设角位最近」的候选连通域下标，且四个角必须互不相同。
fn pick_quad_marker_indices(
    comps: &[Component],
    dw: u32,
    dh: u32,
    expected: [(f64, f64); 4],
) -> Option<[usize; 4]> {
    let exp_side = MARKER_SIZE_MM / A4_W_MM * dw as f64;
    let exp_area = exp_side * exp_side;
    let mut chosen = [0usize; 4];
    for (q, slot) in chosen.iter_mut().enumerate() {
        let left = q == 0 || q == 3;
        let top = q == 0 || q == 1;
        let mut best: Option<(usize, f64)> = None;
        for (idx, c) in comps.iter().enumerate() {
            let (cx, cy) = (c.cx(), c.cy());
            let in_quad = (if left { cx < dw as f64 * 0.5 } else { cx > dw as f64 * 0.5 })
                && (if top { cy < dh as f64 * 0.5 } else { cy > dh as f64 * 0.5 });
            if !in_quad { continue; }

            let area = c.area as f64;
            let (bw, bh) = (c.width() as f64, c.height() as f64);
            if area < exp_area * 0.35 || area > exp_area * 2.2 { continue; }
            if bw < exp_side * 0.55 || bw > exp_side * 1.75 || bh < exp_side * 0.55 || bh > exp_side * 1.75 { continue; }
            let aspect = bw / bh;
            if !(0.72..=1.38).contains(&aspect) { continue; }
            let fill_ratio = area / (bw * bh);
            if fill_ratio < 0.70 { continue; } // 实心块填充率高，空心边框填充满率低被排除

            let dx = cx - expected[q].0;
            let dy = cy - expected[q].1;
            let d2 = dx * dx + dy * dy;
            if best.map(|(_, bd)| d2 < bd).unwrap_or(true) {
                best = Some((idx, d2));
            }
        }
        *slot = best?.0;
    }

    // 四个角候选必须互不相同
    let mut uniq = chosen.to_vec();
    uniq.sort(); uniq.dedup();
    if uniq.len() != 4 { None } else { Some(chosen) }
}

