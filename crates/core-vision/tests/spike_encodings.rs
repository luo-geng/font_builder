use core_vision::test_support::wrap_rgb_page_as_pdf;
use core_vision::{HayroRasterizer, PdfRasterizer, decode_qr_texts};
use core_template::{build_template_pdf_bytes, encode_qr_payload, get_preset, zh_punctuation_set};
use core_model::{TemplateCell, TemplateEntry};

/// 计算两幅同尺寸灰度图的墨迹掩码 IoU（灰度 < 128 为墨）。
fn ink_iou(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut inter = 0usize;
    let mut union = 0usize;
    for (pa, pb) in a.iter().zip(b.iter()) {
        let ia = *pa < 128;
        let ib = *pb < 128;
        if ia && ib { inter += 1; }
        if ia || ib { union += 1; }
    }
    inter as f64 / union.max(1) as f64
}

/// 4x4 块平均下采样灰度，消除 1~2 像素光栅化尺寸舍入偏移对 IoU 的干扰。
fn block_avg4(gray: &image::GrayImage) -> Vec<u8> {
    let (w, h) = (gray.width() / 4, gray.height() / 4);
    let mut out = vec![0u8; (w * h) as usize];
    for by in 0..h {
        for bx in 0..w {
            let mut sum = 0u32;
            for dy in 0..4 { for dx in 0..4 { sum += gray.get_pixel(bx * 4 + dx, by * 4 + dy).0[0] as u32; } }
            out[(by * w + bx) as usize] = (sum / 16) as u8;
        }
    }
    out
}

#[test]
fn flate_and_jpeg_wrapped_template_survive_hayro() {
    let preset = get_preset("pen_a4").unwrap();
    let chars: Vec<char> = zh_punctuation_set();
    let cells: Vec<TemplateCell> = chars.iter().enumerate().map(|(i, ch)| TemplateCell {
        row: (i / preset.cols as usize) as u16,
        col: (i % preset.cols as usize) as u16,
        codepoint: *ch as u32,
    }).collect();
    let page_id = "H1-20261226-abcd-001".to_string();
    let entry = TemplateEntry {
        project_id: "abcdef1234567890abcdef1234567890".into(),
        preset_id: preset.id.to_string(),
        cols: preset.cols, rows: preset.rows, page_index: 1, cells,
    };
    let qr_expected = encode_qr_payload("abcdef12", &page_id);
    let pdf_bytes = build_template_pdf_bytes(&preset, &[(page_id, entry)], None).unwrap();
    let src = HayroRasterizer.render_pages(&pdf_bytes, 300.0).unwrap().remove(0);
    let src_gray: Vec<u8> = src.to_gray_image().into_raw();

    for codec in ["raw", "flate", "jpeg"] {
        let wrapped = wrap_rgb_page_as_pdf(src.width, src.height, &src.rgb, 300.0, codec).unwrap();
        let pages = HayroRasterizer.render_pages(&wrapped, 300.0).unwrap();
        let p = &pages[0];
        assert!((p.width as i64 - src.width as i64).abs() <= 2 && (p.height as i64 - src.height as i64).abs() <= 2,
            "{codec} 光栅化尺寸偏差过大: {:?} vs {:?}", (p.width, p.height), (src.width, src.height));
        let qr_ok = decode_qr_texts(&p.to_gray_image()).contains(&qr_expected);
        assert!(qr_ok, "{codec}: 图像型 PDF 的 QR 未被解出");
        let p_gray = p.to_gray_image();
        let s_gray = image::GrayImage::from_raw(src.width, src.height, src_gray.clone()).unwrap();
        let (a, b) = (block_avg4(&s_gray), block_avg4(&p_gray));
        let iou = ink_iou(&a, &b);
        assert!(iou > 0.85, "{codec}: 墨迹 IoU 过低 {iou:.3}");
        println!("[PASS] {codec}: hayro 渲染尺寸一致，QR 正常，墨迹 IoU = {iou:.3}");
    }
}

#[test]
fn real_jbig2_and_ccitt_fixtures_match_reference_renders() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for name in ["jbig2_symbol_offset", "perf_codecs_jbig2", "perf_codecs_ccitt"] {
        let bytes = std::fs::read(dir.join(format!("{name}.pdf"))).unwrap();
        let pages = HayroRasterizer.render_pages(&bytes, 150.0)
            .unwrap_or_else(|e| panic!("{name}: hayro 解析渲染失败: {e}"));
        assert_eq!(pages.len(), 1);
        let hayro_gray = pages[0].to_gray_image();
        let dark_count = hayro_gray.pixels().filter(|px| px.0[0] < 128).count();
        assert!(dark_count > 100, "{name}: hayro 渲染出来几乎是空白页（dark={dark_count}）");

        if name != "jbig2_symbol_offset" {
            // 基准 PNG 来自 MuPDF 150 DPI 灰度渲染（见 tests/fixtures/NOTICE.md）。
            // 对无文字语义的 codec 压测样本同样逐像素比对墨迹 IoU，证明符号解码与排布一致。
            let expected = image::open(dir.join(format!("{name}_expected_150dpi.png"))).unwrap().into_luma8();
            let w = hayro_gray.width().min(expected.width());
            let h = hayro_gray.height().min(expected.height());
            // 内缩 4px 去掉纸张边缘 1px 舍入带影响
            let mut hayro_sub = image::GrayImage::new(w - 8, h - 8);
            let mut exp_sub = image::GrayImage::new(w - 8, h - 8);
            for y in 0..(h - 8) {
                for x in 0..(w - 8) {
                    hayro_sub.put_pixel(x, y, *hayro_gray.get_pixel(x + 4, y + 4));
                    exp_sub.put_pixel(x, y, *expected.get_pixel(x + 4, y + 4));
                }
            }
            let iou = ink_iou(&hayro_sub.into_raw(), &exp_sub.into_raw());
            println!("[PASS] {name}: hayro 与 MuPDF 基准逐像素墨迹 IoU = {iou:.4}");
            assert!(iou > 0.95, "{name}: hayro 与基准渲染 IoU 不达标 ({iou:.4})");
        }
    }
}
