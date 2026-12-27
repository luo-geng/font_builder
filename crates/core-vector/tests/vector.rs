use image::{GrayImage, Luma};
use kurbo::{Affine, BezPath, Shape};
use core_template::get_preset;
use core_vector::{render_bez_mask, svg_to_bez, vectorize_cell};

fn blank(w: u32) -> GrayImage { GrayImage::new(w, w) }

fn draw_filled_rect(img: &mut GrayImage, x0: u32, y0: u32, x1: u32, y1: u32) {
    for y in y0..y1 {
        for x in x0..x1 {
            img.put_pixel(x, y, Luma([255]));
        }
    }
}

fn draw_ring(img: &mut GrayImage, x0: u32, y0: u32, size: u32, thickness: u32) {
    draw_filled_rect(img, x0, y0, x0 + size, y0 + thickness);
    draw_filled_rect(img, x0, y0 + size - thickness, x0 + size, y0 + size);
    draw_filled_rect(img, x0, y0, x0 + thickness, y0 + size);
    draw_filled_rect(img, x0 + size - thickness, y0, x0 + size, y0 + size);
}

/// 把字身 em 坐标 (x ∈ [0,1000], y ∈ [-200,850]) 映射回 200×200 画布用于像素验证
fn em_to_img_affine() -> Affine {
    // x_px = 0.19 * x_em；y_px = -0.19 * y_em + 850*0.19（y_em=850 在上，y_em=-200 在下）
    Affine::new([0.19, 0.0, 0.0, -0.19, 0.0, 850.0 * 0.19])
}

#[test]
fn square_ring_produces_hollow_contours() {
    let preset = get_preset("pen_a4").unwrap();
    // 在 canonical 300 DPI 内切框（约 160px）里模拟一个方框「口」
    let (_, _, side_px) = preset.inner_crop_canon_px(0, 0);
    let s = side_px;
    let mut mask = blank(s);
    let thick = s / 8;
    draw_ring(&mut mask, s / 8, s / 8, s * 3 / 4, thick);

    let v = vectorize_cell(&mask, '口', "pen_a4", 0, 0).unwrap();
    assert!(v.non_empty);
    let move_count = v.bez_path.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count();
    assert!(move_count >= 2, "「口」必须包含外轮廓与内孔轮廓，实测子路径数 {move_count}");

    let rendered = render_bez_mask(&v.bez_path, em_to_img_affine(), 200, 200);
    let filled_total = rendered.pixels().filter(|px| px.0[0] == 255).count();
    assert!(filled_total > 1500, "画布上必须有足够多的实心笔画像素，防止坐标映射出画布造成假阳性");
    // 外框左上角粗边内采样应为实心；几何中心应为空心
    let bbox = v.bez_path.bounding_box();
    let center_em = (bbox.x0 + bbox.x1) / 2.0;
    let center_y = bbox.y0 + bbox.height() * 0.45;
    let pt_img = em_to_img_affine() * kurbo::Point::new(center_em, center_y);
    assert_eq!(rendered.get_pixel(pt_img.x as u32, pt_img.y as u32).0[0], 0, "「口」字腔中心被填成实心，非零环绕方向有误");
    let outer_edge_em = (bbox.x0 + 35.0, center_y);
    let pt_outer = em_to_img_affine() * kurbo::Point::new(outer_edge_em.0, outer_edge_em.1);
    assert_eq!(rendered.get_pixel(pt_outer.x as u32, pt_outer.y as u32).0[0], 255, "外框笔画应被实心填充");
}

#[test]
fn fixed_cell_mapping_preserves_dot_baseline_and_descender() {
    let preset = get_preset("pen_a4").unwrap();
    let (_, _, s) = preset.inner_crop_canon_px(0, 0);
    let base_v = preset.baseline_canon_in_inner(0, 0);

    // 在纸面基线位置画一个小句号点（直径 10px），以及一个正常汉字大小的墨团
    let mut dot = blank(s);
    for y in (base_v as u32 - 12)..(base_v as u32 - 2) {
        for x in (s / 2 - 5)..(s / 2 + 5) { dot.put_pixel(x, y, Luma([255])); }
    }
    let v_dot = vectorize_cell(&dot, '.', "pen_a4", 0, 0).unwrap();
    assert!(v_dot.non_empty);
    let b_dot = v_dot.bez_path.bounding_box();

    let mut big = blank(s);
    // 模拟一个汉字写在格子里：上边在 12% 处，底边落在 76% 处（贴近位于约 79% 的纸面基线上方）
    draw_ring(&mut big, s / 5, s * 12 / 100, s * 16 / 25, s / 12);
    let v_big = vectorize_cell(&big, '中', "pen_a4", 0, 0).unwrap();
    let b_big = v_big.bez_path.bounding_box();

    assert!(b_dot.height() < b_big.height() * 0.25, "句号高度 ({}) 不应被拉伸成汉字高度 ({})", b_dot.height(), b_big.height());
    assert!(b_big.height() > 400.0, "汉字框高度应接近 800 单位，实测 {}", b_big.height());

    // 基线检查：句号底部贴近基线（在基线上方一点），不跑到底部 -200
    assert!(b_dot.y0 > -30.0 && b_dot.y0 < 80.0, "画在纸面基线上的句号底部应接近 y=0，实测 y0={}", b_dot.y0);
    // 汉字顶部在正半轴高处，方向正立
    assert!(b_big.y1 > 400.0 && b_big.y0 < 100.0);

    // 下伸测试：画一条从基线上方 100px 穿过基线延伸到基线下方的笔画（如 g/y 的下半截）
    let mut desc = blank(s);
    let y_top = (base_v * 0.55) as u32;
    let y_bot = (base_v + (s as f64 - base_v) * 0.75) as u32;
    draw_filled_rect(&mut desc, s / 2 - 6, y_top, s / 2 + 6, y_bot);
    let v_desc = vectorize_cell(&desc, 'g', "pen_a4", 0, 0).unwrap();
    assert!(v_desc.bez_path.bounding_box().y0 < -80.0, "穿过基线向下的笔画应映射到基线以下（负 y），实测 y_min={}", v_desc.bez_path.bounding_box().y0);
}

#[test]
fn speckle_filter_removes_dust_but_keeps_dots() {
    let preset = get_preset("pen_a4").unwrap();
    let (_, _, s) = preset.inner_crop_canon_px(0, 0);
    let mut mask = blank(s);
    // 2x2 浮尘（面积 4 < 阈值 8）应被硬笔预设滤掉
    draw_filled_rect(&mut mask, 5, 5, 7, 7);
    // 8x8 小点（面积 64）应保留
    draw_filled_rect(&mut mask, s / 2, s / 2, s / 2 + 8, s / 2 + 8);
    let v = vectorize_cell(&mask, '.', "pen_a4", 0, 0).unwrap();
    assert!(v.non_empty);
    assert_eq!(v.bez_path.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count(), 1, "浮尘应被过滤，只保留 1 个点轮廓");
}

#[test]
fn svg_roundtrip_and_halfwidth_advance_consistent() {
    let preset = get_preset("pen_a4").unwrap();
    let (_, _, s) = preset.inner_crop_canon_px(0, 0);
    let mut mask = blank(s);
    draw_ring(&mut mask, s / 4, s / 5, s / 2, s / 10);
    let v = vectorize_cell(&mask, 'o', "pen_a4", 0, 0).unwrap();
    assert!(v.non_empty);
    assert!(v.advance_width < 1000, "半角 o 的默认字宽应小于汉字全角 1000，实测 {}", v.advance_width);

    let parsed = svg_to_bez(&v.svg).expect("自己生成的 SVG 必须能被解析回来");
    assert!((parsed.bounding_box().x0 - v.bez_path.bounding_box().x0).abs() < 0.1);
    assert!((parsed.bounding_box().y0 - v.bez_path.bounding_box().y0).abs() < 0.1);
    assert!((parsed.bounding_box().width() + 90.0 - v.advance_width as f64).abs() < 2.0, "SVG 读回墨迹宽 + 左右边距应等于 advance_width");

    // CJK 字宽固定 1000 且轮廓居中在字身 [0,1000] 附近
    let vc = vectorize_cell(&mask, '口', "pen_a4", 0, 0).unwrap();
    assert_eq!(vc.advance_width, 1000);
    let bc = vc.bez_path.bounding_box();
    assert!((bc.x0 + bc.x1) / 2.0 > 400.0 && (bc.x0 + bc.x1) / 2.0 < 600.0);
}

#[test]
fn photo_initial_layout_keeps_proportions_and_baseline_per_char() {
    use core_vector::{photo_initial_layout, vectorize_photo_mask};

    // 紧框正方形图里小点和汉字都占约 60% 画面高，落位函数必须把 '.' 摆成小点、'中' 摆成大字
    let s = 250u32;
    let mut mask = blank(s);
    draw_ring(&mut mask, s / 5, s / 5, s * 3 / 5, s / 15);
    let v = vectorize_photo_mask(&mask).unwrap();
    assert!(v.non_empty);

    let (adv_zh, b_zh) = {
        let (p, adv) = photo_initial_layout('中', &v.bez_path);
        (adv, p.bounding_box())
    };
    assert_eq!(adv_zh, 1000);
    assert!((b_zh.height() - 760.0).abs() < 2.0, "汉字初值高度应接近 760，实测 {}", b_zh.height());
    assert!(b_zh.y0.abs() < 1.0, "汉字初值底边应落在基线 y=0 附近，实测 y0={}", b_zh.y0);

    let (p_dot, _) = photo_initial_layout('.', &v.bez_path);
    let b_dot = p_dot.bounding_box();
    assert!(b_dot.height() < 110.0 && b_dot.height() < b_zh.height() * 0.2, "句号初值不能被放大成大字: {}", b_dot.height());
    assert!(b_dot.y0.abs() < 1.0, "句号底边应在基线上，实测 y0={}", b_dot.y0);

    let (p_g, _) = photo_initial_layout('g', &v.bez_path);
    let b_g = p_g.bounding_box();
    assert!(b_g.y0 < -150.0 && b_g.y0 > -230.0, "字母 g 初值应下伸到基线以下，实测 y0={}", b_g.y0);
    assert!((b_g.y1 - 470.0).abs() < 10.0, "字母 g 主体顶部应在 x 字高腰线附近，实测 y1={}", b_g.y1);

    let (adv_o, b_o) = {
        let (p, adv) = photo_initial_layout('o', &v.bez_path);
        (adv, p.bounding_box())
    };
    assert!(adv_o < 1000 && adv_o > 300, "半角 o 初值字宽应为半角宽度，实测 {adv_o}");
    assert!(b_o.y0.abs() < 1.0 && (b_o.y1 - 460.0).abs() < 3.0, "小写 o 初值应在基线与 x 腰线之间: {b_o:?}");

    let (p_fw, adv_fw) = photo_initial_layout('，', &v.bez_path);
    let (p_hw, adv_hw) = photo_initial_layout(',', &v.bez_path);
    assert_eq!(adv_fw, 1000);
    assert!(adv_hw < 400, "半角逗号字宽应远小于全角 1000，实测 {adv_hw}");
    assert!(p_hw.bounding_box().height() < 130.0 && p_fw.bounding_box().height() < 130.0, "逗号不能被拉成汉字高度");
}

#[test]
fn photo_layout_wide_ellipsis_dash_and_flat_stroke_never_overflow_fullwidth() {
    use core_vector::photo_initial_layout;
    // 构造极扁长横（模拟手写「一」或「—」）与宽点阵省略号中性轮廓
    let mut flat = BezPath::new();
    flat.move_to((0.0, 0.0)); flat.line_to((900.0, 0.0)); flat.line_to((900.0, 35.0)); flat.line_to((0.0, 35.0)); flat.close_path();
    for ch in ['一', '—', '…'] {
        let (placed, adv) = photo_initial_layout(ch, &flat);
        let b = placed.bounding_box();
        assert_eq!(adv, 1000, "{ch} 应为全角 1000 字宽，实际 {adv}");
        assert!(b.width() <= 880.5, "{ch} 缩放后墨迹宽({})不得超过全角字宽保护上限 880", b.width());
        assert!(b.height() < 200.0, "{ch} 高度({})不应被当成汉字拉成 760", b.height());
    }
}
