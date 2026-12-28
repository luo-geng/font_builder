use core_model::Project;
use core_vector::svg_to_bez;
use rayon::prelude::*;
use kurbo::{Affine, BezPath, CubicBez, PathEl};

/// 将三次贝塞尔轮廓转换为 TrueType 的二次贝塞尔轮廓（kurbo 精确自适应细分）。
pub fn to_quadratic_bezpath(src: &BezPath, accuracy: f64) -> BezPath {
    let mut out = BezPath::new();
    let mut cur = kurbo::Point::new(0.0, 0.0);
    for el in src.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                out.move_to(p);
                cur = p;
            }
            PathEl::LineTo(p) => {
                out.line_to(p);
                cur = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                let cb = CubicBez::new(cur, c1, c2, p);
                for (_, _, q) in cb.to_quads(accuracy) {
                    out.quad_to(q.p1, q.p2);
                }
                cur = p;
            }
            PathEl::QuadTo(qc, p) => {
                out.quad_to(qc, p);
                cur = p;
            }
            PathEl::ClosePath => out.close_path(),
        }
    }
    out
}

/// 绕**基准轮廓自身墨迹中心**缩放的微调仿射（预览、TTF 编译、Kerning 估算、画布命中共用唯一公式）：
/// 设基准墨迹中心为 `(bx, by)`，则 `x' = s·(x - bx) + bx + ox`、`y' = s·(y - by) + by + oy`。
/// 由此得到两条对使用者直观的性质：
/// 1. 只改 `scale` 时字的墨迹中心恒定在 `(bx + ox, by + oy)` 不动，`offset_x/offset_y` 数值完全不用变；
/// 2. `offset_x/offset_y` 就是「字中心相对原始位置的平移量」，与 `scale` 大小无关（改它们任何点都精确平移同数值单位），
///    且 `(scale=1, ox=0, oy=0)` 严格等于纸面原始映射。
pub fn adjustment_matrix(base_bez: &BezPath, scale: f32, offset_x: i16, offset_y: i16) -> Affine {
    let bb = kurbo::Shape::bounding_box(base_bez);
    let (bx, by) = if bb.width() > 0.0 && bb.height() > 0.0 {
        ((bb.min_x() + bb.max_x()) / 2.0, (bb.min_y() + bb.max_y()) / 2.0)
    } else {
        (0.0, 0.0)
    };
    let s = scale.clamp(core_model::ADJUST_SCALE_MIN, core_model::ADJUST_SCALE_MAX) as f64;
    Affine::new([s, 0.0, 0.0, s, (1.0 - s) * bx + offset_x as f64, (1.0 - s) * by + offset_y as f64])
}

pub fn apply_adjustment(src: &BezPath, scale: f32, offset_x: i16, offset_y: i16) -> BezPath {
    let mut out = src.clone();
    out.apply_affine(adjustment_matrix(src, scale, offset_x, offset_y));
    out
}

/// 把目标最终轮廓 `final_bez` 折算成「存盘基准轮廓」，使得以给定 `(scale, offset_x, offset_y)` 调 `apply_adjustment`
/// 后精确还原 `final_bez`（拍照校样预览按独立落位算、入库时若条目已有共享微调参数则用此逆折算抵消）。
/// 数学：取最终轮廓中心 `cF`，构造 `stored = (F - cF)/s + (cF - o)`，其 bbox 中心恰为 `cF - o`，
/// 代入中心平移性质即得 `apply_adjustment(stored)` 恒等于 `F`。
pub fn bake_into_base(final_bez: &BezPath, scale: f32, offset_x: i16, offset_y: i16) -> BezPath {
    let bb = kurbo::Shape::bounding_box(final_bez);
    let (cx, cy) = ((bb.min_x() + bb.max_x()) / 2.0, (bb.min_y() + bb.max_y()) / 2.0);
    let s = scale.clamp(core_model::ADJUST_SCALE_MIN, core_model::ADJUST_SCALE_MAX) as f64;
    let (dx, dy) = (cx - offset_x as f64, cy - offset_y as f64);
    let mut out = final_bez.clone();
    out.apply_affine(Affine::new([1.0 / s, 0.0, 0.0, 1.0 / s, dx - cx / s, dy - cy / s]));
    out
}

/// 把基准轮廓一键拉齐到标准字高/基线位置所需的字符级参数 `(advance_width, offset_x, offset_y, scale)`。
/// 在新中心模型下 `ox/oy` 就是目标中心与基准中心的差，公式干净且落盘与内存一致。
pub fn standardize_adjustment(ch: char, base_bez: &BezPath) -> Option<(u16, i16, i16, f32)> {
    let base_bb = kurbo::Shape::bounding_box(base_bez);
    if base_bb.width() <= 0.0 || base_bb.height() <= 0.0 { return None; }
    let (placed, adv) = core_vector::standard_glyph_layout(ch, base_bez);
    let placed_bb = kurbo::Shape::bounding_box(&placed);
    let raw_s = (placed_bb.height() / base_bb.height()) as f32;
    let s = ((raw_s * 1000.0).round() / 1000.0).clamp(core_model::ADJUST_SCALE_MIN, core_model::ADJUST_SCALE_MAX);
    let bx = (base_bb.min_x() + base_bb.max_x()) / 2.0;
    let by = (base_bb.min_y() + base_bb.max_y()) / 2.0;
    let pcx = (placed_bb.min_x() + placed_bb.max_x()) / 2.0;
    let pcy = (placed_bb.min_y() + placed_bb.max_y()) / 2.0;
    let lim = core_model::ADJUST_OFFSET_LIMIT as f64;
    let ox = (pcx - bx).round().clamp(-lim, lim) as i16;
    let oy = (pcy - by).round().clamp(-lim, lim) as i16;
    Some((adv, ox, oy, s))
}

/// 老工程一次性迁移到「绕中心缩放」模型：对每个 `scale != 1` 的条目按旧仿射等价反解新 `ox/oy`
/// （新 `(scale, ox, oy)` 作用在基准轮廓上的结果与旧参数视觉逐点相同，误差仅 i16 四舍五入 <0.5 单位）。
/// 反解公式（旧模型绕 `adv/2` 缩放：`x' = s(x - adv/2) + adv/2 + ox_old`，新模型 `x' = s(x - bx) + bx + ox_new` 令两式恒等）：
/// `ox_new = ox_old + (1-s)·(adv/2 - bx)`，`oy_new = oy_old + (s-1)·by`。
/// 用 `project.json` 的 `adjust_center_model` 布尔标记保证只跑一次，迁移全程忽略锁定拦截（坐标系变换不改外观）。
pub fn migrate_center_adjust_model(p: &mut core_model::Project) -> Result<(), String> {
    if p.meta.adjust_center_model { return Ok(()); }
    let glyphs = p.load_glyphs()?;
    let mut remaps: Vec<(char, i16, i16)> = Vec::new();
    for (key, e) in &glyphs {
        if e.scale.abs() <= f32::EPSILON || (e.scale - 1.0).abs() < 1e-6 { continue; }
        let Some(ch) = core_model::parse_codepoint_key(key) else { continue };
        let s = e.scale.clamp(core_model::ADJUST_SCALE_MIN, core_model::ADJUST_SCALE_MAX) as f64;
        let (mut bx, by_default) = (e.advance_width as f64 / 2.0, 380.0);
        let mut by = by_default;
        if let Some(cand) = e.active_candidate() {
            let path = p.root.join(&cand.svg_path);
            if let Ok(svg) = std::fs::read_to_string(&path) {
                if let Ok(bez) = core_vector::svg_to_bez(&svg) {
                    let bb = kurbo::Shape::bounding_box(&bez);
                    if bb.width() > 0.0 && bb.height() > 0.0 {
                        bx = (bb.min_x() + bb.max_x()) / 2.0;
                        by = (bb.min_y() + bb.max_y()) / 2.0;
                    }
                }
            }
        }
        let adv_cx = e.advance_width as f64 / 2.0;
        let lim = core_model::ADJUST_OFFSET_LIMIT as f64;
        let ox_new = (e.offset_x as f64 + (1.0 - s) * (adv_cx - bx)).round().clamp(-lim, lim) as i16;
        let oy_new = (e.offset_y as f64 + (s - 1.0) * by).round().clamp(-lim, lim) as i16;
        remaps.push((ch, ox_new, oy_new));
    }
    p.remap_adjust_offsets(&remaps)?;
    p.meta.adjust_center_model = true;
    p.save_meta()?;
    Ok(())
}

/// 从项目当前选用候选收集待编译 `GlyphInput`（含显式登记的无轮廓字如空格）。
/// 多文件读盘与 SVG 解析用 rayon 并行执行，最后按字符码点排序保证编译输入顺序确定。
pub fn collect_project_glyphs(project: &Project) -> Result<Vec<crate::GlyphInput>, String> {
    let map = project.load_glyphs()?;
    let root = &project.root;
    let mut out: Vec<crate::GlyphInput> = map
        .into_par_iter()
        .map(|(key, entry)| -> Result<Option<crate::GlyphInput>, String> {
            let Some(ch) = core_model::parse_codepoint_key(&key) else { return Ok(None) };
            let mut bez = None;
            if let Some(cand) = entry.active_candidate() {
                let path = root.join(&cand.svg_path);
                if path.exists() {
                    let svg = std::fs::read_to_string(&path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
                    let parsed = svg_to_bez(&svg).map_err(|e| format!("解析 {} 失败: {e}", path.display()))?;
                    if !parsed.elements().is_empty() {
                        bez = Some(parsed);
                    }
                }
            }
            // 非空格却没有有效轮廓的条目不编译（宁可缺字提示补字，不往 cmap 里塞空 .notdef）
            if bez.is_none() && ch != ' ' && ch != '\u{3000}' {
                return Ok(None);
            }
            Ok(Some(crate::GlyphInput::from_entry(ch, bez, &entry)))
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    out.sort_by_key(|g| g.ch as u32);
    Ok(out)
}
