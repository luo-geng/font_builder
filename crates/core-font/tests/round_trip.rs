use std::collections::BTreeSet;
use std::path::PathBuf;

use core_font::{FontMetricsInput, GlyphInput, collect_project_glyphs, compile_ttf};
use core_model::{ConflictPolicy, Project, codepoint_key};
use core_template::preset::{A4_W_MM, CANONICAL_H, CANONICAL_W, CellToEm, Preset};
use core_template::{
    PROMPT_FONT_TTF, generate_template_pdf, get_preset, is_writable_char,
};
use core_vector::render_bez_mask;
use core_vision::test_support::wrap_rgb_pages_as_pdf;
use core_vision::{HayroRasterizer, PageOutcome, PdfRasterizer, analyze_pdf_bytes, commit_pages};
use kurbo::{Affine, BezPath, PathEl, Point, Rect};
use ttf_parser::Face;

/// 确定性伪随机数（xorshift64），保证合成退化可复现。
struct Prng(u64);
impl Prng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        self.0 = x;
        x
    }
    fn f64(&mut self, lo: f64, hi: f64) -> f64 {
        let unit = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        lo + (hi - lo) * unit
    }
}

/// 直接把 ttf-parser 回调转成 kurbo BezPath（正确处理曲线控制点）。
#[derive(Default)]
struct PathBuilder { bez: BezPath, cur: Point, start: Point }
impl ttf_parser::OutlineBuilder for PathBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = Point::new(x as f64, y as f64);
        self.bez.move_to(p); self.cur = p; self.start = p;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = Point::new(x as f64, y as f64);
        self.bez.line_to(p); self.cur = p;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (Point::new(x1 as f64, y1 as f64), Point::new(x as f64, y as f64));
        self.bez.quad_to(c, p); self.cur = p;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c1, c2, p) = (Point::new(x1 as f64, y1 as f64), Point::new(x2 as f64, y2 as f64), Point::new(x as f64, y as f64));
        self.bez.curve_to(c1, c2, p); self.cur = p;
    }
    fn close(&mut self) { self.bez.close_path(); self.cur = self.start; }
}

fn glyph_font_bez(face: &Face, ch: char) -> (BezPath, Rect) {
    let gid = face.glyph_index(ch).unwrap_or_else(|| panic!("字体缺少测试字形 {ch:?}"));
    let b = face.glyph_bounding_box(gid).expect("参考字应有 bbox");
    let mut bld = PathBuilder::default();
    face.outline_glyph(gid, &mut bld).unwrap();
    (bld.bez, Rect::new(b.x_min as f64, b.y_min as f64, b.x_max as f64, b.y_max as f64))
}

fn map_bez(src: &BezPath, f: &impl Fn(Point) -> Point) -> BezPath {
    let mut out = BezPath::new();
    for el in src.elements() {
        match *el {
            PathEl::MoveTo(p) => out.move_to(f(p)),
            PathEl::LineTo(p) => out.line_to(f(p)),
            PathEl::QuadTo(c, p) => out.quad_to(f(c), f(p)),
            PathEl::CurveTo(c1, c2, p) => out.curve_to(f(c1), f(c2), f(p)),
            PathEl::ClosePath => out.close_path(),
        }
    }
    out
}

/// 在 canonical 模板底图的书写框里“手写”：把参考字形放到纸面基线与中心附近（带自然小抖动）。
/// `leave_blank` 指定故意留空不写的字符，用来验证空白格检测。
fn draw_simulated_handwriting(
    canon: &mut image::RgbImage,
    preset: &Preset,
    entry: &core_model::TemplateEntry,
    leave_blank: Option<char>,
    prng: &mut Prng,
) {
    let face = Face::parse(PROMPT_FONT_TTF, 0).unwrap();
    for c in &entry.cells {
        let ch = c.ch().unwrap();
        if Some(ch) == leave_blank { continue; }
        let (x0, y0, side_px) = preset.inner_crop_canon_px(c.row, c.col);
        let map = CellToEm::for_cell(preset, c.row, c.col);
        let (gbez, gb) = glyph_font_bez(&face, ch);
        let scale = (side_px as f64 / 1000.0) * prng.f64(0.72, 0.80);
        let jx = prng.f64(-3.0, 3.0);
        let jy = prng.f64(-2.5, 2.5);
        let gx_center = (gb.x0 + gb.x1) / 2.0;
        let local = map_bez(&gbez, &|p| {
            Point::new(
                side_px as f64 / 2.0 + jx + (p.x - gx_center) * scale,
                map.baseline_v_px + jy - p.y * scale,
            )
        });
        let mask = render_bez_mask(&local, Affine::IDENTITY, side_px, side_px);
        for py in 0..side_px {
            for px in 0..side_px {
                if mask.get_pixel(px, py).0[0] > 0 {
                    let dst = canon.get_pixel_mut(x0 + px, y0 + py);
                    for ch_idx in 0..3 {
                        // 蓝黑墨水 (22,25,30) 按 0.94 不透明度覆盖纸面
                        let ink = [22.0, 25.0, 30.0][ch_idx];
                        dst.0[ch_idx] = (dst.0[ch_idx] as f64 * 0.06 + ink * 0.94).round() as u8;
                    }
                }
            }
        }
    }
}

/// 模拟打印缩放、2°~5° 旋转、梯形透视、阴影梯度与椒盐噪点，返回退化后的页面像素。
fn degrade_page(canon: &image::RgbImage, angle_deg: f64, scale_factor: f64, seed: u64) -> image::RgbImage {
    let w = CANONICAL_W as f64;
    let h = CANONICAL_H as f64;
    let (cx, cy) = (w / 2.0, h / 2.0);
    let key = 0.025; // 2.5% 梯形透视
    let angle = angle_deg.to_radians();
    let (sin_a, cos_a) = angle.sin_cos();

    // canonical 四角 -> 退化后图像中的位置
    let forward = |ux: f64, uy: f64| {
        let py_persp = 1.0 + key * (uy / h - 0.5);
        let rx = (ux - cx) * scale_factor * py_persp;
        let ry = (uy - cy) * scale_factor;
        (cx + rx * cos_a - ry * sin_a + 12.0, cy + rx * sin_a + ry * cos_a - 10.0)
    };
    let canon_corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
    let degraded_corners: Vec<(f64, f64)> = canon_corners.iter().map(|&(x, y)| forward(x, y)).collect();
    let degr_arr: [(f64, f64); 4] = degraded_corners.try_into().unwrap();
    // H 把退化后坐标映射回 canonical 原坐标（供 warp_rgb_to_canonical 逆向采样）
    let h_degr_to_canon = core_vision::compute_homography(&degr_arr, &canon_corners).unwrap();
    let warped = core_vision::warp_rgb_to_canonical(canon, &h_degr_to_canon, CANONICAL_W, CANONICAL_H);
    let blurred = image::imageops::blur(&warped, 0.7);

    let mut out = blurred;
    let mut prng = Prng(seed);
    let raw = out.as_mut();
    for y in 0..CANONICAL_H {
        let shade = 1.0 - 0.26 * ((y as f64 / h) * 0.4 + 0.6 * 0.35);
        for x in 0..CANONICAL_W {
            let idx = ((y * CANONICAL_W + x) * 3) as usize;
            let grad = (1.0 - 0.22 * ((x as f64 / w) * 0.7 + (y as f64 / h) * 0.3)) * shade;
            for c in 0..3 {
                raw[idx + c] = (raw[idx + c] as f64 * grad).clamp(0.0, 255.0) as u8;
            }
            let r = prng.next() % 2000;
            if r == 0 { raw[idx] = 255; raw[idx + 1] = 255; raw[idx + 2] = 255; }
            else if r == 1 { raw[idx] = 0; raw[idx + 1] = 0; raw[idx + 2] = 0; }
        }
    }
    out
}

fn build_scanned_pdf_from_sheet(
    pdf_path: &PathBuf,
    preset: &Preset,
    project: &Project,
    leave_blank: Option<char>,
    angle: f64,
    scale_factor: f64,
    codec: &str,
    seed: u64,
) -> Vec<u8> {
    let vector_pdf = std::fs::read(pdf_path).unwrap();
    let rendered = HayroRasterizer.render_pages(&vector_pdf, 300.0).unwrap();
    let map = project.load_template_map().unwrap();

    let mut pages = Vec::new();
    for page in rendered {
        let mut canon = page.to_rgb_image();
        assert!((canon.width() as i32 - CANONICAL_W as i32).abs() <= 2);
        // 用页面上 QR 找到对应 entry 后绘制手迹
        let qr_texts = core_vision::decode_qr_texts(&image::imageops::grayscale(&canon));
        let (_, pid) = qr_texts.iter().find_map(|t| core_template::decode_qr_payload(t)).unwrap();
        let entry = &map[&pid];
        let mut prng = Prng(seed + entry.page_index as u64 * 97);
        draw_simulated_handwriting(&mut canon, preset, entry, leave_blank, &mut prng);
        let degraded = degrade_page(&canon, angle, scale_factor, seed + entry.page_index as u64);
        let w = degraded.width(); let h = degraded.height();
        pages.push((w, h, degraded.into_raw()));
    }
    // 按像素宽度换算 DPI，让图像恰好铺满整张 A4 物理纸面
    let dpi = (CANONICAL_W as f32) / (A4_W_MM as f32 / 25.4);
    wrap_rgb_pages_as_pdf(&pages, dpi, codec).unwrap()
}

fn find_hole_and_stroke_pixels(face: &Face, gid: ttf_parser::GlyphId) -> (usize, usize) {
    // 提取字形多段折线，按面积分出外框与内孔，验证内孔中心 5x5 区域空心 & 外框带非空
    #[derive(Default)]
    struct PolyBuilder { polys: Vec<Vec<Point>>, cur: Vec<Point>, cursor: Point }
    impl ttf_parser::OutlineBuilder for PolyBuilder {
        fn move_to(&mut self, x: f32, y: f32) {
            if self.cur.len() >= 3 { self.polys.push(std::mem::take(&mut self.cur)); }
            let p = Point::new(x as f64, y as f64); self.cur.push(p); self.cursor = p;
        }
        fn line_to(&mut self, x: f32, y: f32) { let p = Point::new(x as f64, y as f64); self.cur.push(p); self.cursor = p; }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            let (p0, c, p1) = (self.cursor, Point::new(x1 as f64, y1 as f64), Point::new(x as f64, y as f64));
            for k in 1..=6 {
                let t = k as f64 / 6.0; let u = 1.0 - t;
                self.cur.push(Point::new(u * u * p0.x + 2.0 * u * t * c.x + t * t * p1.x, u * u * p0.y + 2.0 * u * t * c.y + t * t * p1.y));
            }
            self.cursor = p1;
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            let (p0, c1, c2, p3) = (self.cursor, Point::new(x1 as f64, y1 as f64), Point::new(x2 as f64, y2 as f64), Point::new(x as f64, y as f64));
            for k in 1..=8 {
                let t = k as f64 / 8.0; let u = 1.0 - t;
                self.cur.push(Point::new(
                    u*u*u*p0.x + 3.0*u*u*t*c1.x + 3.0*u*t*t*c2.x + t*t*t*p3.x,
                    u*u*u*p0.y + 3.0*u*u*t*c1.y + 3.0*u*t*t*c2.y + t*t*t*p3.y,
                ));
            }
            self.cursor = p3;
        }
        fn close(&mut self) { if self.cur.len() >= 3 { self.polys.push(std::mem::take(&mut self.cur)); } }
    }
    fn area(p: &[Point]) -> f64 {
        (0..p.len()).map(|i| p[i].x * p[(i + 1) % p.len()].y - p[(i + 1) % p.len()].x * p[i].y).sum::<f64>() * 0.5
    }

    let mut pb = PolyBuilder::default();
    face.outline_glyph(gid, &mut pb).unwrap();
    assert!(pb.polys.len() >= 2, "空心字必须至少有内外两条轮廓，实测 {}", pb.polys.len());
    pb.polys.sort_by(|a, b| area(b).abs().partial_cmp(&area(a).abs()).unwrap());
    let inner = &pb.polys[1];
    let (mut ix0, mut iy0, mut ix1, mut iy1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in inner {
        ix0 = ix0.min(p.x); iy0 = iy0.min(p.y); ix1 = ix1.max(p.x); iy1 = iy1.max(p.y);
    }
    let (icx, icy) = ((ix0 + ix1) / 2.0, (iy0 + iy1) / 2.0);
    let ob = face.glyph_bounding_box(gid).unwrap();
    let aff = Affine::new([0.2, 0.0, 0.0, -0.2, 0.0, 180.0]);
    let bez = {
        let mut b = BezPath::new();
        for poly in &pb.polys { b.move_to(poly[0]); for p in &poly[1..] { b.line_to(*p); } b.close_path(); }
        b
    };
    let mask = render_bez_mask(&bez, aff, 200, 200);
    let pc = aff * Point::new(icx, icy);
    let (hx, hy) = (pc.x.round() as i32, pc.y.round() as i32);
    let mut hole_filled = 0usize;
    for dy in -2..=2 { for dx in -2..=2 {
        let x = (hx + dx).clamp(0, 199) as u32; let y = (hy + dy).clamp(0, 199) as u32;
        if mask.get_pixel(x, y).0[0] > 0 { hole_filled += 1; }
    } }

    let op0 = aff * Point::new(ob.x_min as f64, ob.y_max as f64);
    let op1 = aff * Point::new(ob.x_max as f64, ob.y_min as f64);
    let (mut filled, mut total) = (0usize, 0usize);
    for y in (op0.y as u32)..(op1.y as u32).min(200) {
        for x in (op0.x as u32)..(op1.x as u32).min(200) {
            total += 1;
            if mask.get_pixel(x, y).0[0] > 0 { filled += 1; }
        }
    }
    (hole_filled, if total > 0 { (filled * 1000 / total) as usize } else { 0 })
}

#[test]
fn full_synthetic_roundtrip_pdf_to_font() {
    let tmp = tempfile::tempdir().unwrap();
    let project = Project::create(tmp.path(), "阿林测试手书", "Alin Roundtrip", "AlinRT").unwrap();
    let pen = get_preset("pen_a4").unwrap();
    let patch = get_preset("patch_a4").unwrap();

    // --- 第 1 张字帖（硬笔）：含空心字、全/半角标点、句号、下伸字母、横画，以及故意留空的「空」 ---
    let chars1 = ['o', '口', '日', '中', '，', ',', '.', 'g', 'y', '一', '、', '空'];
    let b1 = generate_template_pdf(&project, &pen, &chars1, &tmp.path().join("sheet1.pdf")).unwrap();
    let scan1 = build_scanned_pdf_from_sheet(&b1.pdf_path, &pen, &project, Some('空'), 3.6, 0.96, "flate", 1001);

    let a1 = analyze_pdf_bytes(&scan1, "scan1.pdf", &project, 300.0).unwrap();
    assert_eq!(a1.pages.len(), 1);
    let p1 = match &a1.pages[0] {
        PageOutcome::Ok(ok) => {
            assert_eq!(ok.blank_cells_skipped, 1, "留空的「空」字格应被识别为空白跳过");
            assert_eq!(ok.cells.len(), chars1.len() - 1);
            ok.cells.iter().map(|c| c.ch).collect::<Vec<_>>()
        }
        PageOutcome::Failed { message, .. } => panic!("第 1 页分析失败: {message}"),
    };
    assert_eq!(p1.len(), 11);
    let stats1 = commit_pages(&project, match a1.pages.into_iter().next().unwrap() { PageOutcome::Ok(ok) => vec![ok], _ => unreachable!() }, &a1.source_sha256, ConflictPolicy::KeepAsCandidate).unwrap();
    assert_eq!(stats1.added_new, 11);
    let glyphs_after1 = project.load_glyphs().unwrap();
    assert!(!glyphs_after1.contains_key(&codepoint_key('空')), "空白格不应写入字形库");
    assert_eq!(glyphs_after1[&codepoint_key('o')].candidates.len(), 1);
    let o_active_before = glyphs_after1[&codepoint_key('o')].active_id.clone();

    // --- 第 2 张字帖（补字格，JPEG 有损扫描）：重复字「o」「中」走默认保留候选 + 新字入库 ---
    let chars2 = ['o', '中', '补', '字', '!', '？'];
    let b2 = generate_template_pdf(&project, &patch, &chars2, &tmp.path().join("sheet2.pdf")).unwrap();
    let scan2 = build_scanned_pdf_from_sheet(&b2.pdf_path, &patch, &project, None, -2.8, 1.02, "jpeg", 2002);
    let a2 = analyze_pdf_bytes(&scan2, "scan2.pdf", &project, 300.0).unwrap();
    assert!(a2.pages.iter().all(|p| matches!(p, PageOutcome::Ok(_))), "第 2 页分析失败");
    let pages2: Vec<_> = a2.pages.into_iter().map(|p| match p { PageOutcome::Ok(ok) => ok, _ => unreachable!() }).collect();
    let stats2 = commit_pages(&project, pages2, &a2.source_sha256, ConflictPolicy::KeepAsCandidate).unwrap();
    assert_eq!(stats2.added_new, 4);
    assert_eq!(stats2.added_candidate, 2);

    let glyphs_after2 = project.load_glyphs().unwrap();
    assert_eq!(glyphs_after2[&codepoint_key('o')].candidates.len(), 2);
    assert_eq!(glyphs_after2[&codepoint_key('o')].active_id, o_active_before, "默认保留候选不应改掉当前选用");

    // 同一份 PDF 再导一次：幂等，候选数不增加
    let a2_again = analyze_pdf_bytes(&scan2, "scan2.pdf", &project, 300.0).unwrap();
    let pages2_again: Vec<_> = a2_again.pages.into_iter().map(|p| match p { PageOutcome::Ok(ok) => ok, _ => unreachable!() }).collect();
    let stats_dup = commit_pages(&project, pages2_again, &a2_again.source_sha256, ConflictPolicy::KeepAsCandidate).unwrap();
    assert_eq!(stats_dup.total_chars_written, 0);
    assert_eq!(stats_dup.skipped, 6);
    assert_eq!(project.load_glyphs().unwrap()[&codepoint_key('o')].candidates.len(), 2);

    // --- 跨项目纸张拦截：B 项目的纸导入 A 项目必须整页拒绝 ---
    let other_dir = tempfile::tempdir().unwrap();
    let other_proj = Project::create(other_dir.path(), "别的字体", "OtherFont", "OtherFont").unwrap();
    let b_other = generate_template_pdf(&other_proj, &pen, &['中', '文'], &other_dir.path().join("other.pdf")).unwrap();
    let vector_other = std::fs::read(&b_other.pdf_path).unwrap();
    let other_render = HayroRasterizer.render_pages(&vector_other, 300.0).unwrap();
    let other_img = other_render[0].to_rgb_image();
    let other_scan = wrap_rgb_page_as_pdf_simple(&other_img);
    let cross = analyze_pdf_bytes(&other_scan, "other.pdf", &project, 300.0).unwrap();
    assert_eq!(cross.pages.len(), 1);
    match &cross.pages[0] {
        PageOutcome::Failed { message, .. } => assert!(message.contains("另一个字体项目"), "提示语应说明跨项目：{message}"),
        PageOutcome::Ok(_) => panic!("跨项目字帖竟然被成功合并！"),
    }

    // --- 缺字闭环：打字发现缺字 -> 生成 Patch PDF 只含所选缺字，且历史映射完全不变 ---
    let map_before_patch = project.load_template_map().unwrap();
    let phrase = "补丁字体，真好看。";
    let glyphs_now = project.load_glyphs().unwrap();
    let mut missing: Vec<char> = Vec::new();
    let mut seen = BTreeSet::new();
    for ch in phrase.chars() {
        if is_writable_char(ch) && !glyphs_now.contains_key(&codepoint_key(ch)) && seen.insert(ch) {
            missing.push(ch);
        }
    }
    assert!(!missing.is_empty());
    let b_patch = generate_template_pdf(&project, &patch, &missing, &tmp.path().join("patch_missing.pdf")).unwrap();
    assert_eq!(b_patch.chars, missing);
    assert_eq!(b_patch.pages, 1);
    let map_after_patch = project.load_template_map().unwrap();
    for (old_id, old_entry) in &map_before_patch {
        assert_eq!(map_after_patch.get(old_id), Some(old_entry), "补字不得改动历史已打印页映射");
    }
    let new_entry = &map_after_patch[&b_patch.page_ids[0]];
    let mapped_chars: Vec<char> = new_entry.cells.iter().map(|c| c.ch().unwrap()).collect();
    assert_eq!(mapped_chars, missing, "补字 PDF 格子里只能有所选缺字");

    // --- 编译 TTF 并全面验证 ---
    let glyphs_final = project.load_glyphs().unwrap();
    let mut compiled_inputs: Vec<GlyphInput> = Vec::new();
    for (ch, bez, entry) in collect_project_glyphs(&project).unwrap() {
        let _ = &glyphs_final;
        compiled_inputs.push(GlyphInput {
            ch, outline: bez, advance_width: entry.advance_width,
            offset_x: entry.offset_x, offset_y: entry.offset_y, scale: entry.scale,
        });
    }
    let ttf = compile_ttf(&FontMetricsInput {
        family_en: project.meta.family_en.clone(),
        family_zh: project.meta.family_zh.clone(),
        ps_name: project.meta.ps_name.clone(),
        units_per_em: 1000, ascender: 850, descender: -200,
    }, compiled_inputs, &std::collections::BTreeMap::new()).unwrap();

    // 保存一份到 gitignored 的 artifacts/ 供外部 FreeType 实渲染验证脚本使用（失败不影响测试）
    if let Ok(dir) = std::env::current_dir().map(|p| p.join("../../artifacts")) {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("roundtrip_sample.ttf"), &ttf);
    }

    let face = Face::parse(&ttf, 0).unwrap();
    assert!(face.glyph_bounding_box(ttf_parser::GlyphId(0)).is_some(), "GID 0 必须是带轮廓 .notdef");

    for ch in ['o', '口', '日', '中', '，', ',', '.', 'g', 'y', '一', '、', '补', '字', '!', '？', ' '] {
        let gid = face.glyph_index(ch).unwrap_or_else(|| panic!("cmap 缺少 {ch:?}"));
        assert_ne!(gid.0, 0);
    }
    assert_ne!(face.glyph_index('，'), face.glyph_index(','), "全角逗号与半角逗号必须分开映射");
    assert_eq!(face.glyph_hor_advance(face.glyph_index(' ').unwrap()), Some(500));
    assert!(face.glyph_bounding_box(face.glyph_index(' ').unwrap()).is_none());

    // 空心字腔断言：o、口、日 内孔中心空心，外框内填充比例在合理笔画范围（不是实心方块）
    for ch in ['o', '口', '日'] {
        let gid = face.glyph_index(ch).unwrap();
        let (hole_filled, stroke_permille) = find_hole_and_stroke_pixels(&face, gid);
        assert_eq!(hole_filled, 0, "字符 {ch:?} 的字腔中心被填死");
        assert!(stroke_permille > 60 && stroke_permille < 600, "字符 {ch:?} 外框笔画填充率异常 {stroke_permille}‰");
    }

    // 比例与基线：句号不拉伸、g/y 下伸、汉字正立在基线上方
    let b_dot = face.glyph_bounding_box(face.glyph_index('.').unwrap()).unwrap();
    let b_zh = face.glyph_bounding_box(face.glyph_index('中').unwrap()).unwrap();
    assert!(((b_dot.y_max - b_dot.y_min) as f32) < (b_zh.y_max - b_zh.y_min) as f32 * 0.25,
        "句号高度 ({}) 不应接近汉字 ({})", b_dot.y_max - b_dot.y_min, b_zh.y_max - b_zh.y_min);
    for ch in ['g', 'y'] {
        let bb = face.glyph_bounding_box(face.glyph_index(ch).unwrap()).unwrap();
        assert!(bb.y_min < -30, "{ch:?} 下伸部分应低于基线 y=0，实测 y_min={}", bb.y_min);
    }
    assert!(b_zh.y_max > 450 && b_zh.y_min > -180, "汉字应在基线上方正立：y∈[{}, {}]", b_zh.y_min, b_zh.y_max);

}

fn wrap_rgb_page_as_pdf_simple(img: &image::RgbImage) -> Vec<u8> {
    let dpi = img.width() as f32 / (A4_W_MM as f32 / 25.4);
    wrap_rgb_pages_as_pdf(&[(img.width(), img.height(), img.as_raw().clone())], dpi, "flate").unwrap()
}
