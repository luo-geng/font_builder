//! 简繁共存同一 TTF 与通规三级补充平面字（>U+FFFF）编译回读验证。

use core_font::{FontMetricsInput, GlyphInput, compile_ttf};
use kurbo::{BezPath, Point};

fn rect_bez(w: f64, h: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(Point::new(60.0, 0.0));
    p.line_to(Point::new(60.0 + w, 0.0));
    p.line_to(Point::new(60.0 + w, h));
    p.line_to(Point::new(60.0, h));
    p.close_path();
    p
}

#[test]
fn simplified_traditional_and_supplementary_codepoints_coexist_in_one_ttf() {
    // 给三个字高度各不相同的轮廓，验证 cmap 映射到各自独立 GID 而不是互相覆盖
    let glyphs = vec![
        GlyphInput { ch: '国', outline: Some(rect_bez(700.0, 700.0)), advance_width: 1000, scale: 1.0, offset_x: 0, offset_y: 0 },
        GlyphInput { ch: '國', outline: Some(rect_bez(760.0, 740.0)), advance_width: 1000, scale: 1.0, offset_x: 0, offset_y: 0 },
        GlyphInput { ch: '𠙶', outline: Some(rect_bez(680.0, 680.0)), advance_width: 1000, scale: 1.0, offset_x: 0, offset_y: 0 },
    ];
    let bytes = compile_ttf(&FontMetricsInput {
        family_en: "Mix".into(), family_zh: "简繁混合".into(), ps_name: "Mix-Regular".into(),
        units_per_em: 1000, ascender: 850, descender: -200,
    }, glyphs, &std::collections::BTreeMap::new()).unwrap();

    let face = ttf_parser::Face::parse(&bytes, 0).unwrap();
    let g_jian = face.glyph_index('国').expect("简体「国」应在 cmap 中");
    let g_fan = face.glyph_index('國').expect("繁体「國」应在 cmap 中");
    let g_ext = face.glyph_index('𠙶').expect("补充平面字「𠙶」(U+20676) 应在 cmap format 12 中");
    assert_ne!(g_jian, g_fan, "简繁异码字必须映射到不同 GID");
    assert_ne!(g_jian, g_ext);
    assert_ne!(g_fan, g_ext);

    let bbox_of = |ch: char| {
        let gid = face.glyph_index(ch).unwrap();
        face.glyph_bounding_box(gid).unwrap()
    };
    assert!((bbox_of('国').height() - 700).abs() <= 2);
    assert!((bbox_of('國').height() - 740).abs() <= 2, "「國」必须拿到自己那份轮廓");
    assert!((bbox_of('𠙶').height() - 680).abs() <= 2, "「𠙶」必须拿到自己那份轮廓");
}
