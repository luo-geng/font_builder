use kurbo::{BezPath, Point};
use svgtypes::{PathParser, PathSegment};

/// SVG 文件坐标约定：viewBox `0 0 1000 1050`，基线位于 y = 850（Y 向下），向上对应字体 y_em = +850。
pub const SVG_BASELINE_Y: f32 = 850.0;
pub const SVG_VIEWBOX_H: f32 = 1050.0;

#[derive(Debug, thiserror::Error)]
pub enum SvgParseError {
    #[error("SVG 中未找到 <path> 的 d 属性")]
    NoPathData,
    #[error("SVG 路径解析失败: {0}")]
    Parse(String),
}

fn extract_attr(tag: &str, key: &str) -> Option<String> {
    for (prefix, quote) in [(format!("{key}=\""), '"'), (format!("{key}='"), '\'')] {
        if let Some(i) = tag.find(&prefix) {
            let after = &tag[i + prefix.len()..];
            if let Some(end) = after.find(quote) {
                return Some(after[..end].to_string());
            }
        }
    }
    None
}

fn extract_path_ds(svg: &str) -> Result<(String, f64), SvgParseError> {
    let mut out = String::new();
    let mut rest = svg;
    let baseline = if let Some(i) = svg.find("data-baseline-y=\"") {
        let after = &svg[i + 17..];
        after.find('"').and_then(|e| after[..e].parse::<f64>().ok()).unwrap_or(SVG_BASELINE_Y as f64)
    } else {
        SVG_BASELINE_Y as f64
    };
    while let Some(pos) = rest.find("<path") {
        rest = &rest[pos + 5..];
        let Some(end_tag) = rest.find('>') else { break };
        if let Some(d) = extract_attr(&rest[..end_tag], "d") {
            out.push(' ');
            out.push_str(&d);
            out.push(' ');
        }
        rest = &rest[end_tag + 1..];
    }
    if out.trim().is_empty() {
        return Err(SvgParseError::NoPathData);
    }
    Ok((out, baseline))
}

/// 把标准 SVG（Y 向下）解析为 TrueType 方向的 BezPath（Y 向上，基线 y=0，单位 = font units）。
/// 支持绝对/相对 M/L/H/V/C/S/Q/T/Z；二次曲线精确升为三次；仅把罕见的圆弧 A 退化为终点直线。
pub fn svg_to_bez(svg: &str) -> Result<BezPath, SvgParseError> {
    let (d, baseline) = extract_path_ds(svg)?;
    let inv = |x: f64, y_svg: f64| Point::new(x, baseline - y_svg);

    let mut bez = BezPath::new();
    let mut cur = (0.0f64, 0.0f64);
    let mut start = (0.0f64, 0.0f64);
    let mut prev_cubic_ctrl: Option<(f64, f64)> = None;
    let mut prev_quad_ctrl: Option<(f64, f64)> = None;

    for seg in PathParser::from(d.as_str()) {
        let seg = seg.map_err(|e| SvgParseError::Parse(e.to_string()))?;
        match seg {
            PathSegment::MoveTo { x, y, abs } => {
                let p = rel_pt((cur.0, cur.1), x, y, abs);
                bez.move_to(inv(p.0, p.1));
                cur = p; start = p;
                prev_cubic_ctrl = None; prev_quad_ctrl = None;
            }
            PathSegment::LineTo { x, y, abs } => {
                let p = rel_pt((cur.0, cur.1), x, y, abs);
                bez.line_to(inv(p.0, p.1));
                cur = p;
                prev_cubic_ctrl = None; prev_quad_ctrl = None;
            }
            PathSegment::HorizontalLineTo { x, abs } => {
                let p = if abs { (x, cur.1) } else { (cur.0 + x, cur.1) };
                bez.line_to(inv(p.0, p.1));
                cur = p;
                prev_cubic_ctrl = None; prev_quad_ctrl = None;
            }
            PathSegment::VerticalLineTo { y, abs } => {
                let p = if abs { (cur.0, y) } else { (cur.0, cur.1 + y) };
                bez.line_to(inv(p.0, p.1));
                cur = p;
                prev_cubic_ctrl = None; prev_quad_ctrl = None;
            }
            PathSegment::CurveTo { x1, y1, x2, y2, x, y, abs } => {
                let c1 = rel_pt((cur.0, cur.1), x1, y1, abs);
                let c2 = rel_pt((cur.0, cur.1), x2, y2, abs);
                let p = rel_pt((cur.0, cur.1), x, y, abs);
                bez.curve_to(inv(c1.0, c1.1), inv(c2.0, c2.1), inv(p.0, p.1));
                cur = p;
                prev_cubic_ctrl = Some(c2); prev_quad_ctrl = None;
            }
            PathSegment::SmoothCurveTo { x2, y2, x, y, abs } => {
                let c1 = prev_cubic_ctrl
                    .map(|pc| (2.0 * cur.0 - pc.0, 2.0 * cur.1 - pc.1))
                    .unwrap_or(cur);
                let c2 = rel_pt((cur.0, cur.1), x2, y2, abs);
                let p = rel_pt((cur.0, cur.1), x, y, abs);
                bez.curve_to(inv(c1.0, c1.1), inv(c2.0, c2.1), inv(p.0, p.1));
                cur = p;
                prev_cubic_ctrl = Some(c2); prev_quad_ctrl = None;
            }
            PathSegment::Quadratic { x1, y1, x, y, abs } => {
                let qc = rel_pt((cur.0, cur.1), x1, y1, abs);
                let p3_svg = rel_pt((cur.0, cur.1), x, y, abs);
                let p0 = inv(cur.0, cur.1);
                let qc_f = inv(qc.0, qc.1);
                let p3 = inv(p3_svg.0, p3_svg.1);
                bez.curve_to(p0.lerp(qc_f, 2.0 / 3.0), p3.lerp(qc_f, 2.0 / 3.0), p3);
                cur = p3_svg;
                prev_quad_ctrl = Some(qc); prev_cubic_ctrl = None;
            }
            PathSegment::SmoothQuadratic { x, y, abs } => {
                let qc = prev_quad_ctrl
                    .map(|q| (2.0 * cur.0 - q.0, 2.0 * cur.1 - q.1))
                    .unwrap_or(cur);
                let p3_svg = rel_pt((cur.0, cur.1), x, y, abs);
                let p0 = inv(cur.0, cur.1);
                let qc_f = inv(qc.0, qc.1);
                let p3 = inv(p3_svg.0, p3_svg.1);
                bez.curve_to(p0.lerp(qc_f, 2.0 / 3.0), p3.lerp(qc_f, 2.0 / 3.0), p3);
                cur = p3_svg;
                prev_quad_ctrl = Some(qc); prev_cubic_ctrl = None;
            }
            PathSegment::EllipticalArc { x, y, abs, .. } => {
                let p = rel_pt((cur.0, cur.1), x, y, abs);
                bez.line_to(inv(p.0, p.1));
                cur = p;
                prev_cubic_ctrl = None; prev_quad_ctrl = None;
            }
            PathSegment::ClosePath { .. } => {
                bez.close_path();
                cur = start;
                prev_cubic_ctrl = None; prev_quad_ctrl = None;
            }
        }
    }
    Ok(bez)
}

fn rel_pt(cur: (f64, f64), x: f64, y: f64, abs: bool) -> (f64, f64) {
    if abs { (x, y) } else { (cur.0 + x, cur.1 + y) }
}
