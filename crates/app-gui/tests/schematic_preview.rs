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
