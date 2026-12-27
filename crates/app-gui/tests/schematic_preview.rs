use std::path::PathBuf;

use app_gui::schematic::render_paper_detail_rgba;
use core_template::{ascii_set, get_preset};

/// 用户截图对应的 ASCII 标点提示字序列，渲染示意图保存供人工核查。
#[test]
fn detail_schematic_renders_punctuation_cleanly() {
    let preset = get_preset("pen_a4").unwrap();
    let chars: Vec<char> = ascii_set().into_iter().take(24).collect(); // 覆盖预设前两行的列位置（前 3 列 x 2 行）
    let img = render_paper_detail_rgba(&preset, &chars, None);
    assert!(img.width() > 200 && img.width() < 500 && img.height() > 180 && img.height() < 450);

    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../artifacts/schematic_detail_fixed.png");
    if let Some(parent) = out.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    img.save(&out).unwrap();

    let gray = image::DynamicImage::ImageRgba8(img).into_luma8();
    // 图像应有足够的边框与提示字墨迹
    let dark_total = gray.pixels().filter(|p| p.0[0] < 100).count();
    assert!(dark_total > 1500, "示意图内容过少 dark={dark_total}");
}

/// 3×2 样张六格（含第二行）都必须有提示字，且「一」不被拽到紧贴框顶。
#[test]
fn detail_schematic_six_cells_all_drawn_and_yi_off_border() {
    let preset = get_preset("pen_a4").unwrap();
    let chars: Vec<char> = "的是一在不了".chars().collect();
    let img = render_paper_detail_rgba(&preset, &chars, None);

    let box_px = 86.0;
    let px_per_mm = box_px / preset.box_side_mm();
    let header_px = preset.header_h_mm * px_per_mm;
    let row_gap_px = preset.row_gap_mm * px_per_mm;
    let col_gap_px = (preset.pitch_w_mm() - preset.box_side_mm()).max(2.0) * px_per_mm;
    let pitch_x = box_px + col_gap_px;
    let pitch_y = header_px + box_px + row_gap_px;

    for r in 0..2i32 {
        for c in 0..3i32 {
            let bx = (16.0 + c as f64 * pitch_x).round() as i32;
            let by = (16.0 + r as f64 * pitch_y + header_px).round() as i32;
            let y0 = (by as f64 - header_px).ceil() as i32 + 1;
            let y1 = by - 4; // 避开框顶 2px 黑边
            let mut ink_count = 0u32;
            let mut max_y = 0;
            for y in y0..y1 {
                for x in (bx + 4)..(bx + box_px as i32 - 4) {
                    if img.get_pixel(x as u32, y as u32).0[0] < 120 {
                        ink_count += 1;
                        max_y = max_y.max(y);
                    }
                }
            }
            assert!(ink_count > 10, "第 {} 行第 {} 列提示字缺失 ink={}", r + 1, c + 1, ink_count);
            if r == 0 && c == 2 {
                // 一 的墨迹底缘应在框顶上方至少 2mm
                let min_clearance_px = by - max_y;
                assert!(min_clearance_px as f64 >= 2.0 * px_per_mm,
                    "一 离框顶过近: {}px（要求 >= {}px）", min_clearance_px, 2.0 * px_per_mm);
            }
        }
    }
}
