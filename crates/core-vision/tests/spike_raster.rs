use core_template::preset::{CANONICAL_H, CANONICAL_W};
use core_template::{build_template_pdf_bytes, encode_qr_payload, get_preset, zh_punctuation_set, ascii_set};
use core_model::{TemplateCell, TemplateEntry};
use core_vision::{HayroRasterizer, decode_qr_texts};

fn build_sample_entry(preset_id: &str, chars: &[char]) -> (String, TemplateEntry, String) {
    let preset = get_preset(preset_id).unwrap();
    let page_id = format!("{}-20261226-abcd-001", preset.code);
    let cells: Vec<TemplateCell> = chars.iter().enumerate().map(|(i, ch)| TemplateCell {
        row: (i / preset.cols as usize) as u16,
        col: (i % preset.cols as usize) as u16,
        codepoint: *ch as u32,
    }).collect();
    let entry = TemplateEntry {
        project_id: "abcdef1234567890".repeat(2)[..32].to_string(),
        preset_id: preset.id.to_string(),
        cols: preset.cols,
        rows: preset.rows,
        page_index: 1,
        cells,
    };
    let qr = encode_qr_payload("abcdef12", &page_id);
    (page_id, entry, qr)
}

#[test]
fn hayro_renders_template_chinese_prompt_and_qr_decodes() {
    let preset = get_preset("pen_a4").unwrap();
    // 第 0 格固定放汉字「中」：之前用 zh_punctuation_set() 首字是全角逗号「，」，墨迹又窄又靠下导致采样框数不到足够暗像素
    let chars: Vec<char> = std::iter::once('中')
        .chain(zh_punctuation_set().into_iter().take(19))
        .chain(ascii_set().into_iter().take(20))
        .collect();
    let (page_id, entry, expected_qr) = build_sample_entry("pen_a4", &chars);
    let pdf_bytes = build_template_pdf_bytes(&preset, &[(page_id.clone(), entry)], None).unwrap();

    let pages = HayroRasterizer.render_pages(&pdf_bytes, 300.0).unwrap();
    assert_eq!(pages.len(), 1);
    let p = &pages[0];
    assert!((p.width as i32 - CANONICAL_W as i32).abs() <= 2, "宽度 {} != canonical {CANONICAL_W}", p.width);
    assert!((p.height as i32 - CANONICAL_H as i32).abs() <= 2, "高度 {} != canonical {CANONICAL_H}", p.height);

    // 验证浅灰参考线在红通道接近纸白（R≈216）且呈虚线，黑框很暗
    let box0 = preset.box_rect_mm(0, 0);
    let inner = preset.inner_crop_mm(0, 0);
    let sx = p.width as f64 / 210.0;
    let sy = p.height as f64 / 297.0;
    let mut dark_inner_px = 0usize;
    for y in (inner.y_top * sy) as u32..(inner.bottom() * sy) as u32 {
        for x in (inner.x * sx) as u32..(inner.right() * sx) as u32 {
            if p.rgb[((y * p.width + x) * 3) as usize] < 100 { dark_inner_px += 1; }
        }
    }
    assert!(dark_inner_px < 30, "空格内切区不应有黑框污染，实测暗像素 {dark_inner_px}");
    // 浅灰虚线参考线窄带检查：副线 #DCDCDC(R≈220) 与基线 #CCCCCC(R≈204) 都要确实画出，且不出现深线、基线比副线深一档
    let band_stats = |center_y: u32| -> (u8, usize) {
        let (mut min_r, mut n) = (255u8, 0usize);
        for y in center_y.saturating_sub(3)..=center_y + 3 {
            for x in (inner.x * sx) as u32..(inner.right() * sx) as u32 {
                let r = p.rgb[((y * p.width + x) * 3) as usize];
                min_r = min_r.min(r);
                if r < 238 { n += 1; }
            }
        }
        (min_r, n)
    };
    let mid_y = ((box0.y_top + box0.h * 0.5) * sy).round() as u32;
    let base_y_px = ((box0.y_top + box0.h * core_template::preset::BASELINE_FRAC_IN_BOX) * sy).round() as u32;
    let (sub_min_r, sub_px) = band_stats(mid_y);
    let (base_min_r, base_px) = band_stats(base_y_px);
    assert!(sub_px > 40 && base_px > 40, "副线与基线窄带内都应渲染出虚线段像素: sub={sub_px}, base={base_px}");
    assert!(sub_min_r >= 195 && base_min_r >= 180, "参考线必须保持高 R 浅灰: sub_min={sub_min_r}, base_min={base_min_r}");
    assert!(base_min_r + 8 < sub_min_r, "落笔基线应比 50% 副线深一档方便辨认: base={base_min_r}, sub={sub_min_r}");

    // 验证中文提示字（霞鹜文楷子集）确实被画在提示条区域
    // 窗口覆盖基线上方与下方 1.5mm（标点如逗号的墨迹在基线下）
    let prompt_top = ((box0.y_top - 5.2) * sy) as u32;
    let prompt_bottom = ((box0.y_top - 0.3) * sy) as u32;
    let cell_x0 = (box0.x * sx) as u32;
    let cell_x1 = (box0.right() * sx) as u32;
    let mut prompt_dark = 0usize;
    for y in prompt_top..prompt_bottom {
        for x in cell_x0..cell_x1 {
            if p.rgb[((y * p.width + x) * 3) as usize] < 120 { prompt_dark += 1; }
        }
    }
    assert!(prompt_dark > 40, "中文提示字未被光栅化出来（提示条暗像素仅 {prompt_dark}）");

    // QR 在 300 DPI 无退化情况下必须能被 rqrr 解出
    let texts = decode_qr_texts(&p.to_gray_image());
    assert!(texts.contains(&expected_qr), "QR 解码失败，得到 {texts:?}，期望 {expected_qr}");
    assert!(expected_qr.contains(&page_id));
}
