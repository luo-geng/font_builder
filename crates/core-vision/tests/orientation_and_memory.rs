//! 纸张放颠倒（180°）或侧放（90°/270°）时必须自动转正并按正确格子切字，绝不把倒立/错格墨迹分给别的字符。

use core_model::{TemplateCell, TemplateEntry};
use core_template::preset::A4_W_MM;
use core_template::{build_template_pdf_bytes, get_preset};
use core_vision::test_support::wrap_rgb_pages_as_pdf;
use core_vision::{HayroRasterizer, PageOutcome, PdfRasterizer, analyze_pdf_bytes};
use image::{Rgb, RgbImage};

fn fill_rect(img: &mut RgbImage, x0: u32, y0: u32, w: u32, h: u32) {
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            img.put_pixel(x, y, Rgb([22, 25, 30]));
        }
    }
}

#[test]
fn rotated_scans_are_auto_uprighted_and_cut_to_right_chars() {
    let tmp = tempfile::tempdir().unwrap();
    let project = core_model::Project::create(tmp.path().join("p"), "方向测试", "OrientTest", "OrientTest").unwrap();
    let preset = get_preset("pen_a4").unwrap();

    // 第 0 行第 0 列写「口」（空心方框），最后一行最后一列写「T」（上横下竖不对称，可验上下颠倒）
    let last_row = preset.rows - 1;
    let last_col = preset.cols - 1;
    let cells = vec![
        TemplateCell { row: 0, col: 0, codepoint: '口' as u32 },
        TemplateCell { row: last_row, col: last_col, codepoint: 'T' as u32 },
    ];
    let entry = TemplateEntry {
        project_id: project.meta.project_id.clone(),
        preset_id: preset.id.to_string(),
        cols: preset.cols, rows: preset.rows, page_index: 1, cells,
    };
    let pid = core_template::next_page_id(&preset, &project.meta.project_id, "20261227", &project.load_template_map().unwrap());
    project.append_template_pages(vec![(pid.clone(), entry.clone())]).unwrap();
    let pdf_bytes = build_template_pdf_bytes(&preset, &[(pid.clone(), entry)], None).unwrap();
    let rendered = HayroRasterizer.render_pages(&pdf_bytes, 300.0).unwrap();
    let mut rgb = rendered[0].to_rgb_image();

    // 画模拟手迹（以基线为基准定位，空心方框与 T 都符合几何比例）
    for (row, col, is_t) in [(0u16, 0u16, false), (last_row, last_col, true)] {
        let (x0, y0, side) = preset.inner_crop_canon_px(row, col);
        let base_y = (y0 as f64 + preset.baseline_canon_in_inner(row, col)).round() as u32;
        let s = side as f64 / 1000.0; // 1 em 对应像素
        let cx = x0 as f64 + side as f64 / 2.0;
        if !is_t {
            // 「口」：600×560 em 外框，线宽 70，底边落在基线上
            let w = (600.0 * s) as u32;
            let h = (560.0 * s) as u32;
            let t = (70.0 * s) as u32;
            let left = (cx - w as f64 / 2.0) as u32;
            let top = base_y - h;
            fill_rect(&mut rgb, left, top, w, t); // 顶横
            fill_rect(&mut rgb, left, top + h - t, w, t); // 底横贴基线
            fill_rect(&mut rgb, left, top, t, h); // 左竖
            fill_rect(&mut rgb, left + w - t, top, t, h); // 右竖
        } else {
            // 「T」：顶横宽 560、线粗 70，位于基线上方 430..500；中竖宽 70 从顶横一直到基线
            let w = (560.0 * s) as u32;
            let t = (70.0 * s) as u32;
            let left = (cx - w as f64 / 2.0) as u32;
            let top_bar_y = base_y - (500.0 * s) as u32;
            fill_rect(&mut rgb, left, top_bar_y, w, t);
            fill_rect(&mut rgb, (cx - t as f64 / 2.0) as u32, top_bar_y + t, t, base_y - (top_bar_y + t));
        }
    }

    let dpi = (core_template::preset::CANONICAL_W as f32) / (A4_W_MM as f32 / 25.4);
    for (label, page_img) in [
        ("正立", rgb.clone()),
        ("倒放180", image::imageops::rotate180(&rgb)),
        ("侧放90", image::imageops::rotate90(&rgb)),
        ("侧放270", image::imageops::rotate270(&rgb)),
    ] {
        let w = page_img.width(); let h = page_img.height();
        let scan_pdf = wrap_rgb_pages_as_pdf(&[(w, h, page_img.into_raw())], dpi, "flate").unwrap();
        let analysis = analyze_pdf_bytes(&scan_pdf, "scan.pdf", &project, 300.0).unwrap();
        let ok = match &analysis.pages[0] {
            PageOutcome::Ok(ok) => ok,
            PageOutcome::Failed { message, .. } => panic!("[{label}] 应识别成功，实际失败: {message}"),
        };
        assert_eq!(ok.page_id, pid, "[{label}] page_id 应正确对应");
        assert_eq!(ok.cells.len(), 2, "[{label}] 只应有「口」和「T」两个非空格，实际 {:?}", ok.cells.iter().map(|c| c.ch).collect::<Vec<_>>());

        // ink_mask 是完整内切方格（255=墨, 0=白），坐标原点与 inner_crop 左上角一致
        let kou = ok.cells.iter().find(|c| c.ch == '口').unwrap_or_else(|| panic!("[{label}] 缺少 口（串格了）"));
        let s_px = kou.ink_mask.width();
        let k_s = s_px as f64 / 1000.0;
        let k_base = preset.baseline_canon_in_inner(0, 0);
        assert_eq!(kou.ink_mask.get_pixel(s_px / 2, (k_base - 280.0 * k_s) as u32).0[0], 0, "[{label}] 「口」字腔中心不应被填满");
        assert!(kou.ink_mask.get_pixel(s_px / 2, (k_base - 525.0 * k_s) as u32).0[0] > 0, "[{label}] 「口」顶横应有墨（位置或方向错）");
        assert!(kou.ink_mask.get_pixel(s_px / 2, (k_base - 35.0 * k_s) as u32).0[0] > 0, "[{label}] 「口」底横应贴在基线上");

        let tee = ok.cells.iter().find(|c| c.ch == 'T').unwrap_or_else(|| panic!("[{label}] 缺少 T（串格了）"));
        let t_base = preset.baseline_canon_in_inner(last_row, last_col);
        let bar_y = (t_base - 465.0 * k_s) as u32; // 顶横中心
        let mid_y = (t_base - 200.0 * k_s) as u32; // 中竖段
        assert!(tee.ink_mask.get_pixel(s_px / 2 - (200.0 * k_s) as u32, bar_y).0[0] > 0, "[{label}] 「T」顶横左侧应有墨");
        assert!(tee.ink_mask.get_pixel(s_px / 2 + (200.0 * k_s) as u32, bar_y).0[0] > 0, "[{label}] 「T」顶横右侧应有墨");
        assert_eq!(tee.ink_mask.get_pixel(s_px / 2 - (200.0 * k_s) as u32, mid_y).0[0], 0, "[{label}] 「T」中竖段两侧应空白（若变 ⊥ 则此处有墨）");
        assert!(tee.ink_mask.get_pixel(s_px / 2, mid_y).0[0] > 0, "[{label}] 「T」中竖应有墨");
    }
}
