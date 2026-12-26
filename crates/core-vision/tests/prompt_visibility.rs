use std::process::Command;

use core_model::{TemplateCell, TemplateEntry};
use core_template::{build_template_pdf_bytes, get_preset};
use core_vision::{HayroRasterizer, PdfRasterizer};

/// 提示字必须在真实第三方阅读器引擎（Poppler）中也清晰可见，不允许字体 tag 报错。
/// 防止只测 hayro 内部渲染器而漏掉外部阅读器兼容性问题。
#[test]
fn prompt_glyphs_visible_in_poppler_and_hayro() {
    let preset = get_preset("pen_a4").unwrap();
    let chars = ['中', '口', '日', '山', '河', '人', 'a', 'b'];
    let cells: Vec<TemplateCell> = chars.iter().enumerate().map(|(i, ch)| TemplateCell {
        row: 0, col: i as u16, codepoint: *ch as u32,
    }).collect();
    let entry = TemplateEntry {
        project_id: "abcdef1234567890abcdef1234567890".into(),
        preset_id: preset.id.to_string(),
        cols: preset.cols, rows: preset.rows, page_index: 1, cells,
    };
    let pid = "H1-20261226-abcd-001".to_string();
    let pdf_bytes = build_template_pdf_bytes(&preset, &[(pid, entry)], None).unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let pdf_path = tmp.path().join("template.pdf");
    std::fs::write(&pdf_path, &pdf_bytes).unwrap();

    // 同步保存到项目 artifacts/ 方便人工查看三引擎效果
    if let Ok(root) = std::env::current_dir().map(|p| p.join("../../artifacts/prompt_visibility")) {
        let _ = std::fs::create_dir_all(&root);
        let _ = std::fs::write(root.join("sample_template.pdf"), &pdf_bytes);
    }

    // 1) hayro 检查：第一格「中」提示条区域（基线上方 3.6mm 到下方 1.2mm）应有充足墨色像素
    let hayro_pages = HayroRasterizer.render_pages(&pdf_bytes, 300.0).unwrap();
    let hp = &hayro_pages[0];
    let sx = hp.width as f64 / 210.0;
    let sy = hp.height as f64 / 297.0;
    let b0 = preset.box_rect_mm(0, 0);
    // 采样区严格在方框顶线之上（框顶上方 0.3mm 到 5.5mm），量到的纯是提示字墨迹
    let prompt_zone_top_mm = b0.y_top - 5.5;
    let prompt_zone_bottom_mm = b0.y_top - 0.3;
    let count_dark_rgb = |rgb: &[u8], w: u32, h: u32, px_per_mm_x: f64, px_per_mm_y: f64| -> usize {
        let y0 = (prompt_zone_top_mm * px_per_mm_y).max(0.0) as u32;
        let y1 = (prompt_zone_bottom_mm * px_per_mm_y).min(h as f64) as u32;
        let x0 = (b0.x * px_per_mm_x) as u32;
        let x1 = (b0.right() * px_per_mm_x).min(w as f64) as u32;
        let mut n = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = ((y * w + x) * 3) as usize;
                if rgb[idx] < 120 { n += 1; }
            }
        }
        n
    };
    let hayro_dark = count_dark_rgb(&hp.rgb, hp.width, hp.height, sx, sy);
    assert!(hayro_dark > 200, "hayro 渲染提示字「中」笔画不足：暗像素 {hayro_dark}");

    if let Some(root) = std::env::current_dir().ok().map(|p| p.join("../../artifacts/prompt_visibility")) {
        let _ = std::fs::create_dir_all(&root);
        let _ = hp.to_rgb_image().save(root.join("hayro_render.png"));
    }

    // 2) Poppler 阅读器对照（若系统装有 pdftoppm，必须无字体报错且提示字清晰可见）
    let pdftoppm_available = Command::new("pdftoppm").arg("-v").output().is_ok();
    if !pdftoppm_available { eprintln!("未安装 pdftoppm，本机跳过 Poppler 第三方阅读器对照（Linux CI 必装并执行）"); }
    if pdftoppm_available {
        let prefix = tmp.path().join("poppler_page");
        let out = Command::new("pdftoppm")
            .args(["-r", "150", "-png", "-singlefile"])
            .arg(&pdf_path)
            .arg(&prefix)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "pdftoppm 退出失败: {stderr}");
        assert!(
            !stderr.contains("Unknown font tag") && !stderr.contains("No font in show") && !stderr.contains("Syntax Error"),
            "Poppler 报告 PDF 字体/语法错误（提示字在阅读器中可能不显示）: {stderr}"
        );
        let png_path = format!("{}.png", prefix.display());
        let pop_img = image::open(&png_path).unwrap().into_rgb8();
        let dark = count_dark_rgb(pop_img.as_raw(), pop_img.width(), pop_img.height(), pop_img.width() as f64 / 210.0, pop_img.height() as f64 / 297.0);
        assert!(dark > 50, "Poppler 阅读器渲染提示字「中」墨量不足：暗像素 {dark}（提示字可能在阅读器中不可见）");

        if let Ok(root) = std::env::current_dir().map(|p| p.join("../../artifacts/prompt_visibility")) {
            let _ = std::fs::copy(&png_path, root.join("poppler_render.png"));
        }
    }
}
