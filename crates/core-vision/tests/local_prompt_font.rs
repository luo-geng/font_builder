//! 验证用户自选本地字体画提示字：本地字形画成矢量、缺字逐字回退霞鹜文楷，且 PDF 不嵌外部字体。

use core_model::{TemplateCell, TemplateEntry};
use core_template::{
    PromptFontData, build_template_pdf_bytes, get_preset, list_system_cjk_fonts,
};
use core_vision::{HayroRasterizer, PdfRasterizer};

fn prompt_dark_px(preset: &core_template::Preset, cell_row: u16, cell_col: u16, rgb: &[u8], w: u32, h: u32) -> usize {
    let b = preset.box_rect_mm(cell_row, cell_col);
    let sx = w as f64 / 210.0;
    let sy = h as f64 / 297.0;
    let y0 = ((b.y_top - 5.5) * sy).max(0.0) as u32;
    let y1 = ((b.y_top - 0.3) * sy).min(h as f64) as u32;
    let x0 = (b.x * sx) as u32;
    let x1 = (b.right() * sx).min(w as f64) as u32;
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            if rgb[((y * w + x) * 3) as usize] < 120 { n += 1; }
        }
    }
    n
}

#[test]
fn local_prompt_font_draws_and_missing_glyph_falls_back() {
    let preset = get_preset("pen_a4").unwrap();
    // 1) 选一个本机含中文字形的字体，提示字「中」「口」应清晰可见
    let fonts = list_system_cjk_fonts();
    if let Some(local) = fonts.first() {
        let bytes = std::fs::read(&local.path).unwrap();
        let font_data = PromptFontData { bytes, index: local.index };
        let entry = TemplateEntry {
            project_id: "abcdef1234567890abcdef1234567890".into(),
            preset_id: preset.id.into(),
            cols: preset.cols, rows: preset.rows, page_index: 1,
            cells: vec![
                TemplateCell { row: 0, col: 0, codepoint: '中' as u32 },
                TemplateCell { row: 0, col: 1, codepoint: '口' as u32 },
            ],
        };
        let pdf = build_template_pdf_bytes(&preset, &[("H1-20261226-abcd-901".into(), entry.clone())], Some(&font_data)).unwrap();
        assert!(!String::from_utf8_lossy(&pdf).contains("/FontFile"));
        let page = HayroRasterizer.render_pages(&pdf, 300.0).unwrap().remove(0);
        assert!(prompt_dark_px(&preset, 0, 0, &page.rgb, page.width, page.height) > 150, "本地字体渲染「中」提示字墨量不足");
        assert!(prompt_dark_px(&preset, 0, 1, &page.rgb, page.width, page.height) > 150, "本地字体渲染「口」提示字墨量不足");
    } else {
        eprintln!("本机未枚举到中文字体，跳过系统字体第一项断言（CI 桌面镜像一般都有）");
    }

    // 2) 找一个不含汉字「中」的纯拉丁本机字体作为自定义提示字体：中文提示字必须回退霞鹜文楷画出来
    let mut latin_face_info = None;
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    for info in db.faces() {
        if let fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) = &info.source {
            if let Ok(bytes) = std::fs::read(p) {
                if let Ok(face) = ttf_parser::Face::parse(&bytes, info.index) {
                    if face.glyph_index('A').is_some() && face.glyph_index('中').map(|g| g.0 == 0).unwrap_or(true) {
                        latin_face_info = Some(bytes);
                        break;
                    }
                }
            }
        }
    }
    if let Some(bytes) = latin_face_info {
        let data = PromptFontData { bytes, index: 0 };
        let entry = TemplateEntry {
            project_id: "abcdef1234567890abcdef1234567890".into(),
            preset_id: preset.id.into(),
            cols: preset.cols, rows: preset.rows, page_index: 1,
            cells: vec![
                TemplateCell { row: 0, col: 0, codepoint: '中' as u32 },
                TemplateCell { row: 0, col: 1, codepoint: 'A' as u32 },
            ],
        };
        let pdf = build_template_pdf_bytes(&preset, &[("H1-20261226-abcd-902".into(), entry)], Some(&data)).unwrap();
        let page = HayroRasterizer.render_pages(&pdf, 300.0).unwrap().remove(0);
        assert!(prompt_dark_px(&preset, 0, 0, &page.rgb, page.width, page.height) > 150, "拉丁字体缺「中」时未回退霞鹜文楷画出提示字");
        assert!(prompt_dark_px(&preset, 0, 1, &page.rgb, page.width, page.height) > 15, "拉丁字体自身的「A」提示字应画出来");
    }
}
