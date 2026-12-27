use app_gui::render_img::render_typing_strip;

fn stats_in_x(img: &image::RgbaImage, x0: u32, x1: u32) -> (u32, u32, usize) {
    let (mut min_y, mut max_y, mut cnt) = (u32::MAX, 0u32, 0usize);
    for y in 0..img.height() {
        for x in x0..x1.min(img.width()) {
            let p = img.get_pixel(x, y).0;
            if p[0] < 240 {
                cnt += 1;
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    (min_y, max_y, cnt)
}

/// 回归测试：缺字占位提示中的标点绝不能因为外框小而放大到汉字尺寸，且必须落在基线附近。
#[test]
fn missing_punctuation_keeps_natural_small_size_and_baseline() {
    let scale_k = 0.12f64; // 短句单行时 render_typing_strip 使用的 scale_k
    let items = vec![
        ('山', None, 1000u16, 0i16, 0i16, 1.0f32),
        ('，', None, 1000u16, 0, 0, 1.0f32),
        ('。', None, 1000u16, 0, 0, 1.0f32),
    ];
    let (img, missing) = render_typing_strip(&items, &std::collections::BTreeMap::new(), 600);
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../artifacts");
    let _ = std::fs::create_dir_all(&dir);
    let _ = img.save(dir.join("typing_punct_fixed_test.png"));
    assert_eq!(missing, vec!['山', '，', '。']);

    let seg = |i: u32| ((16.0 + i as f64 * 1000.0 * scale_k) as u32, (16.0 + (i + 1) as f64 * 1000.0 * scale_k) as u32);
    let (sx0, sx1) = seg(0);
    let (c1x0, c1x1) = seg(1);
    let (c2x0, c2x1) = seg(2);

    let (s_min_y, s_max_y, s_cnt) = stats_in_x(&img, sx0, sx1);
    let (c1_min_y, c1_max_y, c1_cnt) = stats_in_x(&img, c1x0, c1x1);
    let (c2_min_y, c2_max_y, c2_cnt) = stats_in_x(&img, c2x0, c2x1);

    assert!(s_cnt > 200, "山 应画出墨迹，实测像素 {s_cnt}");
    let s_h = (s_max_y - s_min_y) as f32;
    let c1_h = (c1_max_y.saturating_sub(c1_min_y)) as f32;
    let c2_h = (c2_max_y.saturating_sub(c2_min_y)) as f32;

    assert!(c1_h < s_h * 0.45, "逗号高度 ({c1_h}) 不应超过山 ({s_h}) 的 45%（禁止外框拉伸放大）");
    assert!(c2_h < s_h * 0.45, "句号高度 ({c2_h}) 不应超过山 ({s_h}) 的 45%");
    assert!(c1_cnt < s_cnt / 5, "逗号像素面积 ({c1_cnt}) 应远小于山 ({s_cnt})");
    assert!(c2_cnt < s_cnt * 3 / 10, "句号像素面积 ({c2_cnt}) 应明显小于山 ({s_cnt})（空心圆环笔画厚度允许占约 1/4）");

    // 逗号与句号的墨迹最低点应在基线附近（基线约 12 + 820*scale_k = 110.4）
    let baseline = 12.0 + 820.0 * scale_k;
    assert!((c1_max_y as f64 - baseline).abs() < 28.0, "逗号应落在基线附近而非悬在半空：max_y={c1_max_y}, baseline={baseline}");
    assert!((c2_max_y as f64 - baseline).abs() < 35.0, "句号应落在基线附近而非悬在半空：max_y={c2_max_y}, baseline={baseline}");
}

/// 验证预览排版条应用 Kerning 后，目标对第二个字左移且后续字也整体左移（与 GPOS x_advance 一致）。
#[test]
fn typing_strip_applies_kerning_shift_to_following_glyphs() {
    let b1 = BezierFactory::ring_like();
    let items = vec![
        ('T', Some(b1.clone()), 600u16, 0i16, 0i16, 1.0f32),
        ('o', Some(b1.clone()), 600u16, 0i16, 0i16, 1.0f32),
        ('l', Some(b1.clone()), 600u16, 0i16, 0i16, 1.0f32),
    ];
    let base = render_typing_strip(&items, &std::collections::BTreeMap::new(), 600).0;
    let mut km = std::collections::BTreeMap::new();
    km.insert(('T', 'o'), -200i16);
    let kern = render_typing_strip(&items, &km, 600).0;
    // 第三个字 l 所在区域在加 Kerning 后应明显左移：比较原图右侧与左移后的像素分布差异（画布宽度缩小）
    assert!(kern.width() < base.width(), "Kerning 收紧后总排版宽度应变小: kern_w={} base_w={}", kern.width(), base.width());
}

struct BezierFactory;
impl BezierFactory {
    fn ring_like() -> std::sync::Arc<kurbo::BezPath> {
        let mut b = kurbo::BezPath::new();
        b.move_to((0.0, 0.0)); b.line_to((200.0, 0.0)); b.line_to((200.0, 700.0)); b.line_to((0.0, 700.0)); b.close_path();
        std::sync::Arc::new(b)
    }
}

/// 回归测试：打字预览里低于基线的下伸笔画（g/y 下伸到 y=-190）必须画在基线下方，不能被局部掩码裁掉。
#[test]
fn typing_strip_keeps_descenders_below_baseline() {
    let mut bez = kurbo::BezPath::new();
    // 模拟小写主体 [0..460] + 下伸圈 [-190..0]
    bez.move_to((40.0, 0.0)); bez.line_to((360.0, 0.0)); bez.line_to((360.0, 460.0)); bez.line_to((40.0, 460.0)); bez.close_path();
    bez.move_to((40.0, 0.0)); bez.line_to((360.0, 0.0)); bez.line_to((180.0, -190.0)); bez.close_path();
    let items = vec![('g', Some(std::sync::Arc::new(bez)), 460u16, 0i16, 0i16, 1.0f32)];
    let (img, missing) = render_typing_strip(&items, &std::collections::BTreeMap::new(), 400);
    assert!(missing.is_empty());
    let scale_k = 0.12f64; // 单字总 em 按 1000 计，one_line_k 上限 0.12
    let baseline_y = (12.0 + 820.0 * scale_k).round() as u32;
    let mut below_ink = 0usize;
    for y in (baseline_y + 5)..img.height() {
        for x in 0..img.width() {
            if img.get_pixel(x, y).0[0] < 240 { below_ink += 1; }
        }
    }
    assert!(below_ink > 20, "基线（y={baseline_y}）下方 5px 以外必须有下伸墨迹（预期延伸至 y≈{}），实测 {below_ink} 像素",
        baseline_y as f64 + 190.0 * scale_k);
}
