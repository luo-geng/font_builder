use std::collections::HashSet;

use core_model::Project;
use core_template::preset::{A4_H_MM, A4_W_MM, CellToEm, MARKER_EDGE_INSET_MM, all_presets};
use core_template::{
    ascii_set, build_template_pdf_bytes, decode_qr_payload, dedupe_writable, encode_qr_payload,
    generate_template_pdf, get_preset, hanzi_level1_all, paginate_chars,
};

#[test]
fn preset_geometry_satisfies_printing_safety_rules() {
    for preset in all_presets() {
        let markers = preset.marker_rects_mm();
        for m in &markers {
            assert!(m.x >= MARKER_EDGE_INSET_MM - 1e-6, "{preset_id} 标记距左边缘不足 12mm", preset_id = preset.id);
            assert!(m.y_top >= MARKER_EDGE_INSET_MM - 1e-6);
            assert!(A4_W_MM - m.right() >= MARKER_EDGE_INSET_MM - 1e-6);
            assert!(A4_H_MM - m.bottom() >= MARKER_EDGE_INSET_MM - 1e-6);
        }

        // 书写框方形、间距 >=2.5mm、提示基线在框外上方、内切框远离黑边框、远离角标记
        for row in 0..preset.rows {
            for col in 0..preset.cols {
                let b = preset.box_rect_mm(row, col);
                assert!((b.w - b.h).abs() < 1e-9, "{} 书写框不是正方形", preset.id);
                assert!(preset.header_h_mm - 1.0 >= 1.0); // 提示字下缘距框顶至少 1.0mm
                for m in &markers {
                    assert!(b.clearance_mm(m) >= 2.0, "书写框与角标记间距过近");
                }
                let inner = preset.inner_crop_mm(row, col);
                assert!(inner.x - b.x >= 0.8, "内切框距黑边框不足 0.8mm");

                if col + 1 < preset.cols {
                    let right_b = preset.box_rect_mm(row, col + 1);
                    assert!(right_b.x - b.right() >= 2.5, "相邻书写框水平净距 < 2.5mm");
                }
                if row + 1 < preset.rows {
                    let down_b = preset.box_rect_mm(row + 1, col);
                    assert!(down_b.y_top - b.bottom() >= 2.5, "相邻书写框垂直净距 < 2.5mm");
                }

                // 固定仿射映射：内切中心横坐标映射到 0，纸面基线映射到 y=0；缩放各向同性
                let map = CellToEm::for_cell(&preset, row, col);
                let (ex, ey) = map.to_em(map.inner_side_px / 2.0, map.baseline_v_px);
                assert!((ex - 500.0).abs() < 1e-6 && ey.abs() < 1e-6, "内切中心+基线应映射到 (500, 0)，实测 ({ex}, {ey})");
            }
        }

        // QR 尺寸与静区安全
        let qr = preset.qr_rect_mm();
        assert!(qr.w >= 20.0 && qr.h >= 20.0);
        let qr_quiet = core_template::preset::MmRect { x: qr.x - 2.5, y_top: qr.y_top - 2.5, w: qr.w + 5.0, h: qr.h + 5.0 };
        assert!(qr_quiet.x > 0.0 && qr_quiet.y_top > 0.0 && qr_quiet.right() < A4_W_MM && qr_quiet.bottom() < A4_H_MM);
        for m in &markers {
            assert!(qr_quiet.clearance_mm(m) >= 2.0, "QR 静区与角标记过近");
        }
    }
}

#[test]
fn charset_exact_values_and_pagination() {
    assert_eq!(dedupe_writable("中，中 aA a ，\n \t\u{3000}，"), vec!['中', '，', 'a', 'A']);
    assert_eq!(ascii_set().len(), 94);
    let all = hanzi_level1_all();
    assert_eq!(all.len(), 3500);
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), 3500);

    let pen = get_preset("pen_a4").unwrap();
    let chars = vec!['中'; pen.capacity() + 5];
    let pages = paginate_chars(&chars, &pen);
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].len(), pen.capacity());
    assert_eq!(pages[1].len(), 5);
}

#[test]
fn layered_charset_pools_are_clean_and_have_prompt_outlines() {
    use core_template::{
        PROMPT_FONT_TTF, ascii_alnum_set, hanzi_simp_common, hanzi_simp_tgh_all, hanzi_tgh_level2,
        hanzi_tgh_level3, hanzi_trad_common, hanzi_trad_ext, symbol_set,
    };
    let face = ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).unwrap();
    let assert_promptable = |pool: &[char]| {
        for &ch in pool {
            assert!(core_template::is_writable_char(ch), "池中含不可写空白字符 {ch:?}");
            assert!(face.glyph_index(ch).is_some_and(|g| g.0 != 0), "字「{ch}」(U+{:04X}) 提示字体无轮廓", ch as u32);
        }
    };

    let simp_common = hanzi_simp_common();
    assert_eq!(simp_common.len(), 3500, "简体常用池应为通规一级 3500 全集");
    assert_eq!(simp_common.iter().collect::<HashSet<_>>().len(), 3500);
    assert_eq!(simp_common.iter().copied().collect::<HashSet<_>>(), hanzi_level1_all().into_iter().collect::<HashSet<_>>());
    assert_eq!(simp_common[0], '的', "字频排序后首字应为「的」而非笔画最少的「一」");
    assert_promptable(&simp_common);

    let simp_all = hanzi_simp_tgh_all();
    assert_eq!(simp_all.len(), 8105, "通规一 3500 + 二 3000 + 三 1605 = 8105");
    assert_eq!(simp_all[..3500], simp_common[..], "扩展池必须以常用池为前缀");
    assert_promptable(&simp_all);

    // 官方三级字表独立字池：互不重叠，拼接恰好是通规 8105
    let l2 = hanzi_tgh_level2();
    let l3 = hanzi_tgh_level3();
    assert_eq!(l2.len(), 3000);
    assert_eq!(l3.len(), 1605);
    let l1_set: HashSet<char> = simp_common.iter().copied().collect();
    assert!(l2.iter().all(|c| !l1_set.contains(c)) && l3.iter().all(|c| !l1_set.contains(c)));
    assert!(!l2.iter().any(|c| l3.contains(c)), "二级与三级字表不应有交集");
    let mut joined = simp_common.clone();
    joined.extend_from_slice(&l2);
    joined.extend_from_slice(&l3);
    assert_eq!(joined, simp_all, "一级 + 二级 + 三级应正好拼成通规全量池");
    assert_promptable(&l2);
    assert_promptable(&l3);

    let trad_common = hanzi_trad_common();
    assert_eq!(trad_common.len(), 5401, "Big5 常用区应恰好 5401 字");
    for ch in ['國', '學', '體', '愛'] {
        assert!(trad_common.contains(&ch), "繁体常用池缺少 {ch}");
    }
    assert_promptable(&trad_common);

    let trad_ext = hanzi_trad_ext();
    assert!(trad_ext.len() > trad_common.len() && trad_ext.len() < 8000);
    assert_eq!(trad_ext[..trad_common.len()], trad_common[..], "繁体扩展池必须以繁体常用池为前缀");
    assert_promptable(&trad_ext);

    let alnum = ascii_alnum_set();
    assert_eq!(alnum.len(), 62);
    assert!(alnum.iter().all(|c| c.is_ascii_alphanumeric()));
    assert_promptable(&alnum);

    let syms = symbol_set();
    assert!(syms.len() >= 70);
    assert!(syms.contains(&'，') && syms.contains(&',') && syms.contains(&'！'));
    assert_promptable(&syms);
}

#[test]
fn qr_payload_roundtrip_and_format_guard() {
    let s = encode_qr_payload("1a2b3c4d", "H1-20261226-1a2b-007");
    assert_eq!(decode_qr_payload(&s), Some(("1a2b3c4d".into(), "H1-20261226-1a2b-007".into())));
    assert_eq!(decode_qr_payload("https://example.com"), None);
    assert_eq!(decode_qr_payload("HF1|short|id"), None);
}

#[test]
fn generates_small_pdf_and_append_only_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let project = Project::create(tmp.path(), "测试手写体", "Test Handwriting", "TestHand").unwrap();
    let pen = get_preset("pen_a4").unwrap();
    let brush = get_preset("brush_a4").unwrap();

    let pdf1 = tmp.path().join("sheet1.pdf");
    let b1 = generate_template_pdf(&project, &pen, &ascii_set(), &pdf1).unwrap();
    assert_eq!(b1.pages, 2); // 94 个 ASCII，8x10=80/页，分 2 页
    assert_eq!(b1.chars.len(), 94);
    let size1 = std::fs::metadata(&pdf1).unwrap().len();
    assert!(size1 < 2_000_000, "子集化后的 PDF 不应过大，实际 {size1} 字节");

    // 补字只包含所选子集，且页 ID 追加不覆盖历史
    let patch = get_preset("patch_a4").unwrap();
    let pdf2 = tmp.path().join("patch.pdf");
    let b2 = generate_template_pdf(&project, &patch, &['中', '，', ',', 'o'], &pdf2).unwrap();
    assert_eq!(b2.chars, vec!['中', '，', ',', 'o']);
    assert_eq!(b2.pages, 1);
    assert!(b2.page_ids.iter().all(|id| !b1.page_ids.contains(id)));

    let map = project.load_template_map().unwrap();
    assert_eq!(map.len(), 3);
    assert_eq!(map[&b1.page_ids[0]].preset_id, "pen_a4");
    assert_eq!(map[&b2.page_ids[0]].preset_id, "patch_a4");
    assert_eq!(map[&b2.page_ids[0]].cells.len(), 4);

    // 纯内存多页混合预设之外单独测 brush
    let pids: Vec<_> = map.keys().filter(|k| k.starts_with(&format!("{}-", brush.code))).cloned().collect();
    assert!(pids.is_empty());
    let entry = map[&b1.page_ids[0]].clone();
    let bytes = build_template_pdf_bytes(&pen, &[(b1.page_ids[0].clone(), entry)], None).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
}


#[test]
fn prompt_glyph_baseline_alignment_fits_header_strip() {
    use core_template::preset::PROMPT_BASELINE_ABOVE_BOX_FRAC;
    use core_template::{PROMPT_FONT_TTF, outline_glyph_bez};
    use kurbo::Shape;

    let face = ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).unwrap();
    let upem = face.units_per_em() as f64;
    for preset in all_presets() {
        for row in [0, 1, preset.rows - 1] {
            let b = preset.box_rect_mm(row, 0);
            let slot_top = b.y_top - preset.header_h_mm;
            let base_y = preset.prompt_baseline_y_top_mm(row, 0);
            assert!((b.y_top - base_y - preset.header_h_mm * PROMPT_BASELINE_ABOVE_BOX_FRAC).abs() < 1e-9);

            let (mut yi_gap, mut de_gap) = (0.0, 0.0);
            for ch in ['一', '的', '口', 'g', 'y', '(', ','] {
                let gid = face.glyph_index(ch).unwrap();
                let mut bez = outline_glyph_bez(&face, gid).unwrap();
                let bb0 = kurbo::Shape::bounding_box(&bez);
                bez.apply_affine(preset.prompt_glyph_affine(row, 0, (bb0.x0 + bb0.x1) * 0.5, upem));
                let bb = kurbo::Shape::bounding_box(&bez);
                assert!(bb.y0 >= slot_top - 1e-6, "{} 提示字 {} 顶部越出提示条: top={}", preset.id, ch, bb.y0);
                let bottom_gap = b.y_top - bb.y1;
                assert!(bottom_gap >= 0.95, "{} 提示字 {} 离框顶过近: {}mm", preset.id, ch, bottom_gap);
                assert!(bb.x0 >= b.x - 1e-6 && bb.x1 <= b.right() + 1e-6, "{} 提示字 {} 横向超出书写框", preset.id, ch);
                if ch == '一' { yi_gap = bottom_gap; }
                if ch == '的' { de_gap = bottom_gap; }
            }
            assert!(yi_gap > de_gap + 1.0, "一 应保持相对悬空高度而非被拽到框顶: yi={} de={}", yi_gap, de_gap);

            // 共享基线验证：所有字基线上的点变换后都落在同一 base_y
            let aff = preset.prompt_glyph_affine(row, 0, 500.0, upem);
            let p = aff * kurbo::Point::new(500.0, 0.0);
            assert!((p.y - base_y).abs() < 1e-9);
        }
    }
}
