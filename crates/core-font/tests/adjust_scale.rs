use core_font::{apply_adjustment, bake_into_base, migrate_center_adjust_model, standardize_adjustment};
use core_model::{ConflictPolicy, ImportItem, Project};
use kurbo::{BezPath, Shape};

fn rect_bez(x0: f64, y0: f64, x1: f64, y1: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((x0, y0));
    p.line_to((x1, y0));
    p.line_to((x1, y1));
    p.line_to((x0, y1));
    p.close_path();
    p
}

#[test]
fn standardize_adjustment_hits_target_layout_for_cjk_ascii_and_punct() {
    let small_hanzi = rect_bez(310.0, 150.0, 730.0, 570.0);
    let (adv, ox, oy, sc) = standardize_adjustment('中', &small_hanzi).unwrap();
    assert_eq!(adv, 1000);
    assert!(sc > 1.5 && sc < 2.0);
    let placed = apply_adjustment(&small_hanzi, sc, ox, oy);
    let bb = Shape::bounding_box(&placed);
    assert!((bb.height() - 760.0).abs() < 3.0 && bb.min_y().abs() < 2.0);
    assert!(((bb.min_x() + bb.max_x()) / 2.0 - 500.0).abs() < 2.0);

    let dot = rect_bez(400.0, 0.0, 450.0, 50.0);
    let (_adv_d, ox_d, oy_d, sc_d) = standardize_adjustment('.', &dot).unwrap();
    let bb_d = Shape::bounding_box(&apply_adjustment(&dot, sc_d, ox_d, oy_d));
    assert!((80.0..150.0).contains(&bb_d.height()));

    let g = rect_bez(45.0, -100.0, 250.0, 380.0);
    let (adv_g, ox_g, oy_g, sc_g) = standardize_adjustment('g', &g).unwrap();
    let bb_g = Shape::bounding_box(&apply_adjustment(&g, sc_g, ox_g, oy_g));
    assert!((-200.0..-120.0).contains(&bb_g.min_y()) && (400.0..500.0).contains(&bb_g.max_y()));
    assert!(adv_g as f64 >= bb_g.width() + 80.0);
    assert!(standardize_adjustment('中', &BezPath::new()).is_none());
}

#[test]
fn scale_change_never_needs_offset_compensation_and_offsets_shift_center_linearly() {
    // 偏心基准轮廓（模拟手写在纸上没写正的字）：基准墨迹中心 (300, 210)
    let base = rect_bez(100.0, 60.0, 500.0, 360.0);
    let (ox, oy) = (45i16, -30i16);
    for s in [0.2f32, 0.5, 1.0, 1.8, 3.5, 6.0] {
        let bb = Shape::bounding_box(&apply_adjustment(&base, s, ox, oy));
        let cx = (bb.min_x() + bb.max_x()) / 2.0;
        let cy = (bb.min_y() + bb.max_y()) / 2.0;
        assert!((cx - (300.0 + ox as f64)).abs() < 1.0 && (cy - (210.0 + oy as f64)).abs() < 1.0,
            "scale={s} 时中心应稳定在 ({}, {})，实测 ({cx:.1},{cy:.1})", 300.0 + ox as f64, 210.0 + oy as f64);
        assert!((bb.width() - 400.0 * s as f64).abs() < 1.0);
    }
    // 默认 (scale=1, ox=0, oy=0) 严格等于原轮廓
    let identity = apply_adjustment(&base, 1.0, 0, 0);
    assert!((Shape::bounding_box(&identity).min_x() - 100.0).abs() < 1e-6);
}

#[test]
fn bake_into_base_recovers_target_outline_for_existing_entry_adjustment() {
    let target = rect_bez(420.0, 30.0, 610.0, 760.0);
    for (s, ox, oy) in [(1.0f32, 0i16, 0i16), (1.7, 90, -50), (0.65, -120, 80)] {
        let stored = bake_into_base(&target, s, ox, oy);
        let restored = apply_adjustment(&stored, s, ox, oy);
        let (a, b) = (Shape::bounding_box(&target), Shape::bounding_box(&restored));
        for (u, v) in [(a.min_x(), b.min_x()), (a.min_y(), b.min_y()), (a.max_x(), b.max_x()), (a.max_y(), b.max_y())] {
            assert!((u - v).abs() < 0.5, "bake_into_base 逆折算不精确：{u} vs {v}");
        }
    }
}

#[test]
fn legacy_project_migrates_to_center_model_preserving_visual_positions_and_lock() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = Project::create(tmp.path(), "旧模型测试", "Legacy", "Legacy").unwrap();
    // 人为构造成老工程：把 project.json 标记与 JSON 中刚写入的字段改为旧模型状态
    p.meta.adjust_center_model = false;
    p.save_meta().unwrap();

    let base = rect_bez(330.0, 120.0, 690.0, 560.0); // 墨迹中心 (510, 340)，非对称字宽中心 500
    let svg = core_vector::write_glyph_svg(&base, core_vector::SVG_BASELINE_Y);
    p.merge_glyphs(vec![
        ImportItem { ch: '中', svg: svg.clone(), source_pdf_sha256: "s".into(), page_id: "P1".into(), preset_id: "pen_a4".into(), default_advance: 1000 },
        ImportItem { ch: '国', svg, source_pdf_sha256: "s".into(), page_id: "P2".into(), preset_id: "pen_a4".into(), default_advance: 1000 },
    ], ConflictPolicy::KeepAsCandidate).unwrap();

    // 老模型公式（x 绕 adv/2、y 绕基线 0）+ 锁定字标记
    p.update_adjustment('中', Some(1000), Some(-35), Some(-140), Some(1.73)).unwrap();
    p.update_adjustment('国', Some(1000), Some(20), Some(-90), Some(1.42)).unwrap();
    p.set_locked_batch(&['中'], true).unwrap();

    let old_svg_point = |sc: f32, ox: i16, oy: i16| {
        let s = sc as f64;
        kurbo::Affine::new([s, 0.0, 0.0, s, (1.0 - s) * 500.0 + ox as f64, oy as f64])
    };
    let before_zh = kurbo::Shape::bounding_box(&{
        let mut b = base.clone(); b.apply_affine(old_svg_point(1.73, -35, -140)); b
    });


    migrate_center_adjust_model(&mut p).unwrap();
    assert!(p.meta.adjust_center_model, "迁移后落盘标记为 true");
    assert!(p.load_glyphs().unwrap()[&core_model::codepoint_key('中')].locked, "迁移不能改动锁定状态");

    let e_zh = p.load_glyphs().unwrap()[&core_model::codepoint_key('中')].clone();
    let bb_zh = Shape::bounding_box(&apply_adjustment(&base, e_zh.scale, e_zh.offset_x, e_zh.offset_y));
    for (u, v) in [(before_zh.min_x(), bb_zh.min_x()), (before_zh.min_y(), bb_zh.min_y()), (before_zh.max_x(), bb_zh.max_x()), (before_zh.max_y(), bb_zh.max_y())] {
        assert!((u - v).abs() < 1.5, "老工程迁移后视觉轮廓位置不得改变：{u} vs {v}");
    }

    // 第二次调用幂等（标记已为 true 不重复换算）
    let after_once = p.load_glyphs().unwrap()[&core_model::codepoint_key('中')].offset_x;
    migrate_center_adjust_model(&mut p).unwrap();
    assert_eq!(p.load_glyphs().unwrap()[&core_model::codepoint_key('中')].offset_x, after_once);
}
