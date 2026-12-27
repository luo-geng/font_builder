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

/// 在矢量化已映射到字身坐标的基础上叠加用户在检查器里的微调：
/// `scale` 围绕字宽中心缩放，`offset_x/offset_y` 平移（单位均为字体单位）。
/// 微调对应的仿射矩阵（正变换与校样提交的逆补偿共用同一公式来源，防止两处手写系数漂移）。
pub fn adjustment_affine(advance_width: u16, scale: f32, offset_x: i16, offset_y: i16) -> Affine {
    let cx = advance_width as f64 / 2.0;
    let s = scale.clamp(0.2, 3.0) as f64;
    // x' = s*x + (1-s)*cx + dx ; y' = s*y + dy
    let e = (1.0 - s) * cx + offset_x as f64;
    Affine::new([s, 0.0, 0.0, s, e, offset_y as f64])
}

pub fn apply_adjustment(
    src: &BezPath,
    advance_width: u16,
    scale: f32,
    offset_x: i16,
    offset_y: i16,
) -> BezPath {
    let mut out = src.clone();
    out.apply_affine(adjustment_affine(advance_width, scale, offset_x, offset_y));
    out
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
