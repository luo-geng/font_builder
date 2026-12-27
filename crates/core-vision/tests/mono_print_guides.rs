//! 黑白打印机参考线安全验证：模拟「黑白激光打印 → 手写墨迹覆盖 → 彩色/灰度扫描」全物理链路。
//! 核心断言：浅灰虚线参考线在留白格、字腔、笔画外沿 0 像素混入墨迹。

use core_model::{ConflictPolicy, TemplateCell, TemplateEntry};
use core_template::preset::CANONICAL_W;
use core_template::{build_template_pdf_bytes, get_preset};
use core_vision::test_support::wrap_rgb_pages_as_pdf;
use core_vision::{HayroRasterizer, PageOutcome, analyze_pdf_bytes, commit_pages};
use image::{Rgb, RgbImage};

fn fill_rect(img: &mut RgbImage, x0: i32, y0: i32, w: i32, h: i32) {
    for y in y0.max(0)..(y0 + h).max(0).min(img.height() as i32) {
        for x in x0.max(0)..(x0 + w).max(0).min(img.width() as i32) {
            img.put_pixel(x as u32, y as u32, Rgb([30, 34, 40]));
        }
    }
}

/// 标准 4×4 Bayer 有序抖动阈值矩阵（16 级灰阶面积调制）
const BAYER4: [[f32; 4]; 4] = [
    [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
    [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
    [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
    [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
];

/// 模拟黑白激光打印：驱动把 RGB 转成灰度，按碳粉面积覆盖率有序抖动落墨（碳粉反射灰度 35，纸面反射 246）。
/// use_min_channel 模拟「取 R/最小通道」型驱动，false 模拟 Rec.601 亮度加权驱动。
fn simulate_mono_laser_print(src: &RgbImage, use_min_channel: bool) -> RgbImage {
    let (w, h) = src.dimensions();
    // 碳粉覆盖二值层（true=该像素落碳粉）
    let mut toner = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let p = src.get_pixel(x, y).0;
            let g = if use_min_channel {
                p[0].min(p[1]).min(p[2])
            } else {
                (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) as u8
            };
            let dark = 1.0 - g as f32 / 255.0;
            toner[(y * w + x) as usize] = dark > BAYER4[(y % 4) as usize][(x % 4) as usize];
        }
    }

    // 碳粉网点边缘外扩（3×3 邻域覆盖率，模拟轻微 dot gain）+ 纸面与碳粉按面积混合反射
    let mut out = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut on = 0u32;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h && toner[(ny as u32 * w + nx as u32) as usize] {
                        on += 1;
                    }
                }
            }
            let cov = on as f32 / 9.0;
            let v = (246.0 * (1.0 - cov) + 35.0 * cov) as u8;
            out.put_pixel(x, y, Rgb([v, v, v]));
        }
    }
    out
}

/// 模拟扫描仪：镜头光学模糊（3×3 盒式）+ 旋转/缩放/轻透视双线性重采样 + 阴影梯度与轻微传感器噪声。
fn simulate_scan(src: &RgbImage, angle_deg: f64, scale: f64, shear: f64) -> RgbImage {
    let (w, h) = src.dimensions();
    let mut blur = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (mut sr, mut sg, mut sb, mut n) = (0u32, 0u32, 0u32, 0u32);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h {
                        let p = src.get_pixel(nx as u32, ny as u32).0;
                        sr += p[0] as u32; sg += p[1] as u32; sb += p[2] as u32; n += 1;
                    }
                }
            }
            blur.put_pixel(x, y, Rgb([(sr / n) as u8, (sg / n) as u8, (sb / n) as u8]));
        }
    }

    let th = angle_deg.to_radians();
    let (sin_t, cos_t) = th.sin_cos();
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let mut out = RgbImage::new(w, h);
    for y in 0..h {
        let shade = 0.96 + 0.04 * (y as f64 / h as f64); // 阴影梯度
        for x in 0..w {
            let (dx, dy) = ((x as f64 - cx) / scale, (y as f64 - cy) / scale);
            let ux = cos_t * dx + sin_t * dy + shear * dy;
            let vy = -sin_t * dx + cos_t * dy;
            let (sx, sy) = (cx + ux, cy + vy);
            let sample = if sx >= 0.0 && sy >= 0.0 && sx < w as f64 - 1.0 && sy < h as f64 - 1.0 {
                let (x0, y0) = (sx as u32, sy as u32);
                let (fx, fy) = (sx - x0 as f64, sy - y0 as f64);
                let mut c = [0f64; 3];
                for (ox, oy, wt) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                    let p = blur.get_pixel(x0 + ox, y0 + oy).0;
                    for k in 0..3 { c[k] += p[k] as f64 * wt; }
                }
                c
            } else {
                [246.0, 246.0, 246.0]
            };
            let noise = (((x.wrapping_mul(73856093)) ^ (y.wrapping_mul(19349663))) % 7) as f64 - 3.0;
            let ch = |v: f64| (v * shade + noise).clamp(0.0, 255.0) as u8;
            out.put_pixel(x, y, Rgb([ch(sample[0]), ch(sample[1]), ch(sample[2])]));
        }
    }
    out
}

#[test]
fn mono_printed_dashed_guides_never_leak_into_strokes_or_blank_cells() {
    let tmp = tempfile::tempdir().unwrap();
    let preset = get_preset("pen_a4").unwrap();

    // 只在前 2 行共 6 格画手迹（故意与基线/中线交叉），其余 66 格全部留白用来检验参考线是否污染
    let targets = ['一', '三', '十', '中', '口', 'T'];
    let cells: Vec<TemplateCell> = targets.iter().enumerate().map(|(i, &ch)| TemplateCell {
        row: (i / 3) as u16, col: (i % 3) as u16, codepoint: ch as u32,
    }).collect();

    for (mode_idx, (mode_label, use_min, to_gray, codec)) in [
        ("最小通道驱动+彩色Flate扫描", true, false, "flate"),
        ("亮度驱动+灰度JPEG扫描", false, true, "jpeg"),
        ("最小通道驱动+灰度JPEG扫描", true, true, "jpeg"),
    ].into_iter().enumerate() {
        let project = core_model::Project::create(
            tmp.path().join(format!("proj{mode_idx}")), "黑白打印测试", "MonoPrintTest", "MonoPrintTest",
        ).unwrap();
        let entry = TemplateEntry {
            project_id: project.meta.project_id.clone(),
            preset_id: preset.id.to_string(),
            cols: preset.cols, rows: preset.rows, page_index: 1, cells: cells.clone(),
        };
        let pid = core_template::next_page_id(&preset, &project.meta.project_id, "20261227", &project.load_template_map().unwrap());
        project.append_template_pages(vec![(pid.clone(), entry.clone())]).unwrap();
        let pdf_bytes = build_template_pdf_bytes(&preset, &[(pid.clone(), entry)], None).unwrap();

        let rendered = HayroRasterizer.render_pages(&pdf_bytes, 300.0).unwrap();
        let mut paper = simulate_mono_laser_print(&rendered[0].to_rgb_image(), use_min);

        // 模拟用户在纸上手写（黑笔墨迹覆盖在纸面参考线之上）
        for (i, &ch) in targets.iter().enumerate() {
            let (row, col) = ((i / 3) as u16, (i % 3) as u16);
            let (x0, y0, side) = preset.inner_crop_canon_px(row, col);
            let base_y = (y0 as f64 + preset.baseline_canon_in_inner(row, col)).round() as i32;
            let cx = (x0 as f64 + side as f64 / 2.0).round() as i32;
            let mid_y = (y0 as f64 + side as f64 * 0.5).round() as i32;
            let t = 13i32;
            match ch {
                '一' => fill_rect(&mut paper, cx - 65, base_y - t, 130, t),
                '三' => {
                    fill_rect(&mut paper, cx - 60, base_y - 105, 120, t);
                    fill_rect(&mut paper, cx - 55, mid_y - 5, 110, t);
                    fill_rect(&mut paper, cx - 65, base_y - t, 130, t);
                }
                '十' => {
                    // 十字精确压在 50% 参考横竖线交点上，若参考线残留会顺着横竖四个方向延伸
                    fill_rect(&mut paper, cx - 45, mid_y - 6, 90, 12);
                    fill_rect(&mut paper, cx - 6, mid_y - 60, 12, 120);
                }
                '中' => {
                    let (w, h) = (100, 84);
                    fill_rect(&mut paper, cx - w / 2, base_y - 40 - h, w, t);
                    fill_rect(&mut paper, cx - w / 2, base_y - 40 - t, w, t);
                    fill_rect(&mut paper, cx - w / 2, base_y - 40 - h, t, h);
                    fill_rect(&mut paper, cx + w / 2 - t, base_y - 40 - h, t, h);
                    fill_rect(&mut paper, cx - 6, base_y - 40 - h - 25, 12, h + 45);
                }
                '口' => {
                    let (w, h) = (90, 80);
                    fill_rect(&mut paper, cx - w / 2, base_y - h, w, t);
                    fill_rect(&mut paper, cx - w / 2, base_y - t, w, t);
                    fill_rect(&mut paper, cx - w / 2, base_y - h, t, h);
                    fill_rect(&mut paper, cx + w / 2 - t, base_y - h, t, h);
                }
                'T' => {
                    fill_rect(&mut paper, cx - 50, base_y - 95, 100, t);
                    fill_rect(&mut paper, cx - 6, base_y - 95, 12, 95);
                }
                _ => unreachable!(),
            }
        }

        let mut scanned = simulate_scan(&paper, 3.0, 0.98, 0.015);
        if to_gray {
            for px in scanned.pixels_mut() {
                let g = (0.299 * px.0[0] as f32 + 0.587 * px.0[1] as f32 + 0.114 * px.0[2] as f32) as u8;
                *px = Rgb([g, g, g]);
            }
        }
        let (sw, sh) = scanned.dimensions();
        let dpi = CANONICAL_W as f32 / (210.0f32 / 25.4);
        let scan_pdf = wrap_rgb_pages_as_pdf(&[(sw, sh, scanned.into_raw())], dpi, codec).unwrap();
        let analysis = analyze_pdf_bytes(&scan_pdf, "mono_scan.pdf", &project, 300.0).unwrap();
        let ok = match analysis.pages.into_iter().next().unwrap() {
            PageOutcome::Ok(ok) => ok,
            PageOutcome::Failed { message, .. } => panic!("[{mode_label}] 黑白打印扫描应识别成功，实际失败: {message}"),
        };
        assert_eq!(ok.page_id, pid, "[{mode_label}] page_id 应精确匹配");

        // 断言 1：留白格零污染——非空格集合恰好等于画了手迹的 6 个字
        let mut got_chars: Vec<char> = ok.cells.iter().map(|c| c.ch).collect();
        got_chars.sort();
        let mut want_chars = targets.to_vec();
        want_chars.sort();
        assert_eq!(got_chars, want_chars, "[{mode_label}] 留白格被参考线污染或多认了格子: {got_chars:?} != {want_chars:?}");

        // 断言 2：「十」既画出来了（下限），又没有顺着参考线向外延伸（上限）
        let tee = ok.cells.iter().find(|c| c.ch == '十').unwrap();
        let (mw, mh) = (tee.ink_mask.width(), tee.ink_mask.height());
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (mw, 0u32, mh, 0u32);
        for y in 0..mh {
            for x in 0..mw {
                if tee.ink_mask.get_pixel(x, y).0[0] > 0 {
                    min_x = min_x.min(x); max_x = max_x.max(x);
                    min_y = min_y.min(y); max_y = max_y.max(y);
                }
            }
        }
        let (span_x, span_y) = (max_x - min_x, max_y - min_y);
        assert!((75..=105).contains(&span_x) && (105..=135).contains(&span_y),
            "[{mode_label}] 「十」跨度 ({span_x}, {span_y}) 异常（应约 90×120，参考线延伸会撑大）");

        // 断言 3：「口」字腔中心、「中」左右字腔（避开正中穿心竖）均无墨，证明参考线未混入空白腔体
        for (ch, offset_x_em, offset_up_em) in [('口', 0.0, 40.0), ('中', -25.0, 82.0), ('中', 25.0, 82.0)] {
            let (row, col) = if ch == '口' { (1u16, 1u16) } else { (1u16, 0u16) };
            let (x0, y0, canon_side) = preset.inner_crop_canon_px(row, col);
            let base_y = y0 as f64 + preset.baseline_canon_in_inner(row, col);
            let cx = x0 as f64 + canon_side as f64 / 2.0;
            let c = ok.cells.iter().find(|c| c.ch == ch).unwrap();
            let s = c.ink_mask.width() as f64;
            let k = s / canon_side as f64;
            let (mx, my) = ((cx + offset_x_em - x0 as f64) * k, (base_y - offset_up_em - y0 as f64) * k);
            assert_eq!(c.ink_mask.get_pixel(mx.round() as u32, my.round() as u32).0[0], 0,
                "[{mode_label}] 「{ch}」字腔采样点 ({mx:.1},{my:.1}) 被填墨");
        }

        // 断言 4：commit_pages 实际入库码点集合与手迹完全一致（空格 U+0020 自动登记除外）
        let stats = commit_pages(&project, vec![ok], "mono-sha", ConflictPolicy::KeepAsCandidate).unwrap();
        assert_eq!(stats.total_chars_written, 6, "[{mode_label}] 应只写入 6 个手迹字");
        let glyphs = project.load_glyphs().unwrap();
        let mut written: Vec<u32> = glyphs.keys().filter(|k| k.as_str() != "U+0020")
            .filter_map(|k| core_model::parse_codepoint_key(k).map(|c| c as u32)).collect();
        written.sort();
        let mut want_u32: Vec<u32> = targets.iter().map(|c| *c as u32).collect();
        want_u32.sort();
        assert_eq!(written, want_u32, "[{mode_label}] glyphs.json 入库码点与手迹不一致");
    }
}
