use kurbo::{BezPath, Point, Rect, Shape};
use ttf_parser::Face;
use core_font::{FontMetricsInput, GlyphInput, compile_ttf};
use core_vector::render_bez_mask;
use kurbo::Affine;

fn rect_path(r: Rect) -> BezPath { r.into_path(0.1) }

fn ring_path(x0: f64, y0: f64, w: f64, h: f64, t: f64) -> BezPath {
    // 外轮廓 CCW（Y-up 正面积）、内孔 CW（负面积），非零环绕下字腔空心
    let mut p = BezPath::new();
    p.move_to((x0, y0));
    p.line_to((x0 + w, y0));
    p.line_to((x0 + w, y0 + h));
    p.line_to((x0, y0 + h));
    p.close_path();

    let ix0 = x0 + t;
    let iy0 = y0 + t;
    let ix1 = x0 + w - t;
    let iy1 = y0 + h - t;
    p.move_to((ix0, iy0));
    p.line_to((ix0, iy1));
    p.line_to((ix1, iy1));
    p.line_to((ix1, iy0));
    p.close_path();
    p
}

fn metrics() -> FontMetricsInput {
    FontMetricsInput {
        family_en: "TestHand".into(),
        family_zh: "测试中文手写体".into(),
        ps_name: "TestHand-Regular".into(),
        units_per_em: 1000,
        ascender: 850,
        descender: -200,
    }
}

fn gi(ch: char, outline: Option<BezPath>, adv: u16) -> GlyphInput {
    GlyphInput { ch, outline, advance_width: adv, offset_x: 0, offset_y: 0, scale: 1.0 }
}

struct OutlineSink { contours: Vec<Vec<Point>>, cur: Vec<Point> }
impl ttf_parser::OutlineBuilder for OutlineSink {
    fn move_to(&mut self, x: f32, y: f32) { self.flush(); self.cur.push(Point::new(x as f64, y as f64)); }
    fn line_to(&mut self, x: f32, y: f32) { self.cur.push(Point::new(x as f64, y as f64)); }
    fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) { self.cur.push(Point::new(x as f64, y as f64)); }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) { self.cur.push(Point::new(x as f64, y as f64)); }
    fn close(&mut self) { self.flush(); }
}
impl OutlineSink {
    fn flush(&mut self) { if self.cur.len() >= 3 { self.contours.push(std::mem::take(&mut self.cur)); } }
}

fn glyf_outline_bez(face: &Face, gid: ttf_parser::GlyphId) -> BezPath {
    let mut sink = OutlineSink { contours: vec![], cur: vec![] };
    assert!(face.outline_glyph(gid, &mut sink).is_some(), "glyph {:?} 应有轮廓", gid);
    let mut b = BezPath::new();
    for poly in &sink.contours {
        b.move_to(poly[0]);
        for p in &poly[1..] { b.line_to(*p); }
        b.close_path();
    }
    b
}

#[test]
fn ttf_structure_cmap_names_notdef_and_hollow_counters() {
    let glyphs = vec![
        gi('中', Some(ring_path(120.0, 20.0, 760.0, 700.0, 100.0)), 1000),
        gi('o', Some(ring_path(100.0, 0.0, 420.0, 480.0, 70.0)), 620),
        // 半角逗号放在基线下方低位，全角逗号也独立映射
        gi(',', Some(rect_path(Rect::new(150.0, -60.0, 230.0, 30.0))), 400),
        gi('，', Some(rect_path(Rect::new(80.0, 20.0, 160.0, 110.0))), 1000),
        // 生僻扩展 B 区字：验证 cmap format 12
        gi('𠀀', Some(rect_path(Rect::new(100.0, 0.0, 900.0, 800.0))), 1000),
        gi(' ', None, 500),
    ];
    let bytes = compile_ttf(&metrics(), glyphs, &std::collections::BTreeMap::new()).unwrap();
    assert!(bytes.starts_with(&[0x00, 0x01, 0x00, 0x00]), "TrueType sfnt 魔数正确");

    let face = Face::parse(&bytes, 0).unwrap();
    assert_eq!(face.units_per_em(), 1000);
    assert_eq!(face.ascender(), 850);
    assert_eq!(face.descender(), -200);

    // GID 0 是 .notdef 且有非空轮廓
    let notdef_bbox = face.glyph_bounding_box(ttf_parser::GlyphId(0)).expect(".notdef 必须有非空轮廓 bbox");
    assert!(notdef_bbox.height() > 100, ".notdef 轮廓高度应明显非零");

    // 各码点 cmap 映射准确且非 GID 0
    for ch in ['中', 'o', ',', '，', '𠀀', ' '] {
        let gid = face.glyph_index(ch).unwrap_or_else(|| panic!("cmap 未收录 {ch:?}"));
        assert_ne!(gid.0, 0, "{ch:?} 不应指向 .notdef");
    }
    assert_ne!(face.glyph_index(','), face.glyph_index('，'), "全角逗号与半角逗号必须是不同 GID");

    // 生僻字也出现在 cmap format 12（ttf-parser 找到 >0xFFFF 即证明 format 12 生效）
    assert!(face.glyph_index('𠀀').is_some());

    // 空格字宽 500 且无轮廓；汉字 advance = 1000
    let gid_sp = face.glyph_index(' ').unwrap();
    assert_eq!(face.glyph_hor_advance(gid_sp).unwrap(), 500);
    assert!(face.glyph_bounding_box(gid_sp).is_none(), "空格必须是无轮廓字形");
    assert_eq!(face.glyph_hor_advance(face.glyph_index('中').unwrap()).unwrap(), 1000);
    // 全角空格 U+3000 有非 .notdef GID、字宽 1000 且无轮廓
    let gid_fw_sp = face.glyph_index('\u{3000}').expect("全角空格 U+3000 必须在 cmap 中");
    assert_ne!(gid_fw_sp.0, 0);
    assert_eq!(face.glyph_hor_advance(gid_fw_sp).unwrap(), 1000);
    assert!(face.glyph_bounding_box(gid_fw_sp).is_none(), "全角空格必须无轮廓");

    // name 表含中文家族名与英文家族名
    let names: Vec<String> = face.names().into_iter().filter_map(|n| n.to_string()).collect();
    assert!(names.iter().any(|s| s.contains("测试中文手写体")), "name 表缺少中文家族名: {names:?}");
    assert!(names.iter().any(|s| s == "TestHand-Regular"), "name 表缺少 PostScript 名");

    // 验证中文字形空心：把 glyf 真实轮廓转回 BezPath 用非零环绕光栅化检查中心
    let gid_zh = face.glyph_index('中').unwrap();
    let outline = glyf_outline_bez(&face, gid_zh);
    // x ∈ [0,1000] -> [0,100], y_em ∈ [-200,850] -> [105,0]
    let aff = Affine::new([0.1, 0.0, 0.0, -0.1, 0.0, 85.0]);
    let mask = render_bez_mask(&outline, aff, 100, 105);
    let center_px = mask.get_pixel(50, 45).0[0]; // 字腔内部
    assert_eq!(center_px, 0, "从编译后 TTF 回读的字形字腔必须空心（非零环绕方向正确）");
    let stroke_px = mask.get_pixel(18, 45).0[0]; // 左侧笔画 x_em=180 附近（ring 外框 120~880 厚 100）
    assert_eq!(stroke_px, 255, "从编译后 TTF 回读的笔画必须实心");
}

#[test]
fn glyph_adjustments_apply_scale_and_offsets() {
    let base = rect_path(Rect::new(100.0, 100.0, 500.0, 500.0));
    let g0 = compile_ttf(&metrics(), vec![gi('A', Some(base.clone()), 700)], &std::collections::BTreeMap::new()).unwrap();
    let f0 = Face::parse(&g0, 0).unwrap();
    let b0 = f0.glyph_bounding_box(f0.glyph_index('A').unwrap()).unwrap();

    let g1 = compile_ttf(&metrics(), vec![GlyphInput {
        ch: 'A', outline: Some(base), advance_width: 700, offset_x: 40, offset_y: -30, scale: 1.1,
    }], &std::collections::BTreeMap::new()).unwrap();
    let f1 = Face::parse(&g1, 0).unwrap();
    let b1 = f1.glyph_bounding_box(f1.glyph_index('A').unwrap()).unwrap();

    assert!(b1.width() > b0.width(), "放大 1.1 后 bbox 宽度应增大");
    let mid_x0 = (b0.x_min + b0.x_max) as f32 / 2.0;
    let mid_x1 = (b1.x_min + b1.x_max) as f32 / 2.0;
    // 中心模型：缩放绕基准墨迹中心进行，offset_x/offset_y 纯粹把中心平移对应数值（与 scale 无关）
    let expected_mid_x = mid_x0 + 40.0;
    assert!((mid_x1 - expected_mid_x).abs() <= 1.5, "缩放+偏移后中心应只平移 ox=40 到 {expected_mid_x}，实测 {mid_x1}");
    let mid_y0 = (b0.y_min + b0.y_max) as f32 / 2.0;
    let mid_y1 = (b1.y_min + b1.y_max) as f32 / 2.0;
    assert!((mid_y1 - (mid_y0 - 30.0)).abs() <= 1.5, "中心纵向也应只平移 oy=-30");
    assert!(((b1.width() as f32) - b0.width() as f32 * 1.1).abs() <= 2.0, "宽应按 1.1 等比放大");
}
