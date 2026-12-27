use kurbo::{BezPath, Point};
use svgtypes::{PathParser, PathSegment};

/// SVG 文件坐标约定：viewBox `0 0 1000 1050`，基线位于 y = 850（Y 向下），向上对应字体 y_em = +850。
pub const SVG_BASELINE_Y: f32 = 850.0;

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

/// 上一段曲线的控制点类型：三次曲线（S 指令反射它）与二次曲线（T 指令反射它）互斥，
/// 用单个枚举字段代替两个永远互斥的 Option，从类型上消除「同时存在两个上段控制点」的非法状态。
#[derive(Clone, Copy)]
enum PrevCtrl {
    Cubic(Point),
    Quad(Point),
}

/// 在 SVG 用户坐标（Y 向下）跟踪当前点、子路径起点与上段控制点，并同步把段写入 Y 向上的 `BezPath`。
struct SvgCursor {
    bez: BezPath,
    cur: Point,
    start: Point,
    baseline: f64,
    prev: Option<PrevCtrl>,
}

impl SvgCursor {
    fn new(baseline: f64) -> Self {
        Self { bez: BezPath::new(), cur: Point::new(0.0, 0.0), start: Point::new(0.0, 0.0), baseline, prev: None }
    }

    fn to_em(&self, p: Point) -> Point {
        Point::new(p.x, self.baseline - p.y)
    }

    fn rel(&self, x: f64, y: f64, abs: bool) -> Point {
        if abs { Point::new(x, y) } else { Point::new(self.cur.x + x, self.cur.y + y) }
    }

    /// 普通折线/直线路径指令后：更新当前点并清空上段控制点。
    fn advance_to(&mut self, p: Point) {
        self.cur = p;
        self.prev = None;
    }

    fn move_to(&mut self, p: Point) {
        self.bez.move_to(self.to_em(p));
        self.start = p;
        self.advance_to(p);
    }

    fn line_to(&mut self, p: Point) {
        self.bez.line_to(self.to_em(p));
        self.advance_to(p);
    }

    fn curve_to(&mut self, c1: Point, c2: Point, p: Point) {
        self.bez.curve_to(self.to_em(c1), self.to_em(c2), self.to_em(p));
        self.cur = p;
        self.prev = Some(PrevCtrl::Cubic(c2));
    }

    /// 二次曲线精确升为三次：c1 = p0 + 2/3(qc - p0), c2 = p3 + 2/3(qc - p3)。
    fn quad_to(&mut self, qc: Point, p_end: Point) {
        let p0 = self.to_em(self.cur);
        let qc_f = self.to_em(qc);
        let p3 = self.to_em(p_end);
        self.bez.curve_to(p0.lerp(qc_f, 2.0 / 3.0), p3.lerp(qc_f, 2.0 / 3.0), p3);
        self.cur = p_end;
        self.prev = Some(PrevCtrl::Quad(qc));
    }

    fn reflect_last(&self, is_cubic: bool) -> Point {
        let ctrl = match (self.prev, is_cubic) {
            (Some(PrevCtrl::Cubic(c)), true) => Some(c),
            (Some(PrevCtrl::Quad(q)), false) => Some(q),
            _ => None,
        };
        match ctrl {
            Some(pc) => Point::new(2.0 * self.cur.x - pc.x, 2.0 * self.cur.y - pc.y),
            None => self.cur,
        }
    }

    fn close(&mut self) {
        self.bez.close_path();
        self.cur = self.start;
        self.prev = None;
    }
}

/// 把标准 SVG（Y 向下）解析为 TrueType 方向的 BezPath（Y 向上，基线 y=0，单位 = font units）。
/// 支持绝对/相对 M/L/H/V/C/S/Q/T/Z；二次曲线精确升为三次；仅把罕见的圆弧 A 退化为终点直线。
pub fn svg_to_bez(svg: &str) -> Result<BezPath, SvgParseError> {
    let (d, baseline) = extract_path_ds(svg)?;
    let mut s = SvgCursor::new(baseline);

    for seg in PathParser::from(d.as_str()) {
        let seg = seg.map_err(|e| SvgParseError::Parse(e.to_string()))?;
        match seg {
            PathSegment::MoveTo { x, y, abs } => {
                let p = s.rel(x, y, abs);
                s.move_to(p);
            }
            PathSegment::LineTo { x, y, abs } => {
                let p = s.rel(x, y, abs);
                s.line_to(p);
            }
            PathSegment::HorizontalLineTo { x, abs } => {
                let p = if abs { Point::new(x, s.cur.y) } else { Point::new(s.cur.x + x, s.cur.y) };
                s.line_to(p);
            }
            PathSegment::VerticalLineTo { y, abs } => {
                let p = if abs { Point::new(s.cur.x, y) } else { Point::new(s.cur.x, s.cur.y + y) };
                s.line_to(p);
            }
            PathSegment::CurveTo { x1, y1, x2, y2, x, y, abs } => {
                let c1 = s.rel(x1, y1, abs);
                let c2 = s.rel(x2, y2, abs);
                let p = s.rel(x, y, abs);
                s.curve_to(c1, c2, p);
            }
            PathSegment::SmoothCurveTo { x2, y2, x, y, abs } => {
                let c1 = s.reflect_last(true);
                let c2 = s.rel(x2, y2, abs);
                let p = s.rel(x, y, abs);
                s.curve_to(c1, c2, p);
            }
            PathSegment::Quadratic { x1, y1, x, y, abs } => {
                let qc = s.rel(x1, y1, abs);
                let p = s.rel(x, y, abs);
                s.quad_to(qc, p);
            }
            PathSegment::SmoothQuadratic { x, y, abs } => {
                let qc = s.reflect_last(false);
                let p = s.rel(x, y, abs);
                s.quad_to(qc, p);
            }
            PathSegment::EllipticalArc { x, y, abs, .. } => {
                let p = s.rel(x, y, abs);
                s.line_to(p);
            }
            PathSegment::ClosePath { .. } => {
                s.close();
            }
        }
    }
    Ok(s.bez)
}

