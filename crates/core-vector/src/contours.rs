use kurbo::{BezPath, PathEl, Point};
use visioncortex::{CompoundPath, CompoundPathElement};

use core_template::CellToEm;

/// 单条闭合轮廓（在字体坐标系下：X 向右，Y 向上，基线 y=0）。
#[derive(Debug, Clone)]
pub struct SubPath {
    pub start: Point,
    pub segs: Vec<Seg>,
}

#[derive(Debug, Clone, Copy)]
pub enum Seg {
    Line(Point),
    Cubic(Point, Point, Point),
}

impl SubPath {
    pub fn last_point(&self) -> Point {
        match self.segs.last() {
            None => self.start,
            Some(Seg::Line(p)) => *p,
            Some(Seg::Cubic(_, _, p)) => *p,
        }
    }

    /// 采样成闭合折线（每个三次曲线采 8 段），用于方向面积与点在多边形判断。
    pub fn sample_polyline(&self) -> Vec<Point> {
        let mut out = vec![self.start];
        let mut cur = self.start;
        for s in &self.segs {
            match *s {
                Seg::Line(p) => {
                    out.push(p);
                    cur = p;
                }
                Seg::Cubic(c1, c2, p) => {
                    for k in 1..=8 {
                        let t = k as f64 / 8.0;
                        let u = 1.0 - t;
                        let x = u * u * u * cur.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p.x;
                        let y = u * u * u * cur.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p.y;
                        out.push(Point::new(x, y));
                    }
                    cur = p;
                }
            }
        }
        out
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.start.x += dx; self.start.y += dy;
        for s in &mut self.segs {
            match s {
                Seg::Line(p) => { p.x += dx; p.y += dy; }
                Seg::Cubic(a, b, c) => { a.x += dx; a.y += dy; b.x += dx; b.y += dy; c.x += dx; c.y += dy; }
            }
        }
    }

    fn reverse(&mut self) {
        // 把各段起点串成完整点链再反转
        let mut starts = Vec::with_capacity(self.segs.len() + 1);
        starts.push(self.start);
        for s in &self.segs {
            starts.push(match *s { Seg::Line(p) | Seg::Cubic(_, _, p) => p });
        }
        let n = self.segs.len();
        let mut new_segs = Vec::with_capacity(n);
        for i in (0..n).rev() {
            let target = starts[i]; // 反转后该段终点是原来的起点
            match self.segs[i] {
                Seg::Line(_) => new_segs.push(Seg::Line(target)),
                Seg::Cubic(c1, c2, _) => new_segs.push(Seg::Cubic(c2, c1, target)),
            }
        }
        self.start = starts[n];
        self.segs = new_segs;
    }
}

fn to_point(map: &CellToEm, x: f64, y: f64) -> Point {
    let (ex, ey) = map.to_em(x, y);
    Point::new(ex, ey)
}

pub fn from_compound(cp: &CompoundPath, map: &CellToEm) -> Vec<SubPath> {
    let mut out = Vec::new();
    for el in cp.iter() {
        match el {
            CompoundPathElement::PathI32(p) => {
                let pts: Vec<Point> = p.path.iter().map(|pt| to_point(map, pt.x as f64, pt.y as f64)).collect();
                if let Some(sp) = from_line_points(pts) { out.push(sp); }
            }
            CompoundPathElement::PathF64(p) => {
                let pts: Vec<Point> = p.path.iter().map(|pt| to_point(map, pt.x, pt.y)).collect();
                if let Some(sp) = from_line_points(pts) { out.push(sp); }
            }
            CompoundPathElement::Spline(s) => {
                if s.points.len() < 4 { continue; }
                let start = to_point(map, s.points[0].x, s.points[0].y);
                let mut segs = Vec::new();
                let mut i = 1;
                while i + 2 < s.points.len() {
                    let c1 = to_point(map, s.points[i].x, s.points[i].y);
                    let c2 = to_point(map, s.points[i + 1].x, s.points[i + 1].y);
                    let end = to_point(map, s.points[i + 2].x, s.points[i + 2].y);
                    segs.push(Seg::Cubic(c1, c2, end));
                    i += 3;
                }
                if !segs.is_empty() {
                    out.push(SubPath { start, segs });
                }
            }
        }
    }
    out
}

fn from_line_points(pts: Vec<Point>) -> Option<SubPath> {
    if pts.len() < 3 { return None; }
    let start = pts[0];
    // visioncortex 闭合折线末尾可能重复首点，去掉避免零长段
    let end_trim = if (pts[pts.len() - 1].x - start.x).abs() < 1e-6 && (pts[pts.len() - 1].y - start.y).abs() < 1e-6 {
        pts.len() - 1
    } else {
        pts.len()
    };
    if end_trim < 3 { return None; }
    let segs = pts[1..end_trim].iter().map(|p| Seg::Line(*p)).collect();
    Some(SubPath { start, segs })
}

pub fn signed_area(poly: &[Point]) -> f64 {
    if poly.len() < 3 { return 0.0; }
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

pub fn point_in_poly(pt: Point, poly: &[Point]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 { return false; }
    let mut j = n - 1;
    for i in 0..n {
        let xi = poly[i].x; let yi = poly[i].y;
        let xj = poly[j].x; let yj = poly[j].y;
        if ((yi > pt.y) != (yj > pt.y)) && (pt.x < (xj - xi) * (pt.y - yi) / ((yj - yi) + 1e-12) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// 非零环绕规则（non-zero winding）方向规整：
/// 通过被包含层数（深度）奇偶性判定外轮廓与内孔，外轮廓统一逆时针（正面积），
/// 内孔统一顺时针（负面积），保证 TrueType 中 `口`/`o` 的字腔为空心（绕数 +1 + (-1) = 0）。
pub fn orient_nonzero(subpaths: &mut [SubPath]) {
    let polys: Vec<Vec<Point>> = subpaths.iter().map(|s| s.sample_polyline()).collect();
    let areas: Vec<f64> = polys.iter().map(|p| signed_area(p)).collect();
    for i in 0..subpaths.len() {
        let probe = polys[i][0];
        let mut depth = 0usize;
        for j in 0..subpaths.len() {
            if i == j || areas[j].abs() <= areas[i].abs() { continue; }
            if point_in_poly(probe, &polys[j]) { depth += 1; }
        }
        let want_ccw = depth % 2 == 0;
        let is_ccw = areas[i] > 0.0;
        if want_ccw != is_ccw {
            subpaths[i].reverse();
        }
    }
}

pub fn subpaths_to_bez(subpaths: &[SubPath]) -> BezPath {
    let mut p = BezPath::new();
    for sp in subpaths {
        p.move_to(sp.start);
        for s in &sp.segs {
            match *s {
                Seg::Line(pt) => p.line_to(pt),
                Seg::Cubic(c1, c2, pt) => p.curve_to(c1, c2, pt),
            }
        }
        p.close_path();
    }
    p
}

/// 将完整 BezPath（Y 向上、基线 y=0）转成 Y 向下、标准 viewBox 的 SVG 字符串。
fn push_svg_cubic(d: &mut String, c1: Point, c2: Point, p: Point, baseline_y: f64) {
    let (x1, y1) = (c1.x, baseline_y - c1.y);
    let (x2, y2) = (c2.x, baseline_y - c2.y);
    let (x, y) = (p.x, baseline_y - p.y);
    d.push_str(&format!("C{x1:.2} {y1:.2} {x2:.2} {y2:.2} {x:.2} {y:.2} "));
}

/// `baseline_y` 是基线在 SVG 纵坐标系中的位置（默认 850，对应 viewBox 高度 1050）。
pub fn write_glyph_svg(bez: &BezPath, baseline_y: f32) -> String {
    let mut d = String::new();
    let mut cur = Point::new(0.0, 0.0);
    let flip = |p: Point| (p.x, baseline_y as f64 - p.y);
    for el in bez.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                let (x, y) = flip(p);
                d.push_str(&format!("M{x:.2} {y:.2} "));
                cur = p;
            }
            PathEl::LineTo(p) => {
                let (x, y) = flip(p);
                d.push_str(&format!("L{x:.2} {y:.2} "));
                cur = p;
            }
            PathEl::QuadTo(qc, p) => {
                // 二次贝塞尔精确升阶为三次贝塞尔：c1 = p0 + 2/3(qc-p0), c2 = p3 + 2/3(qc-p3)
                let c1 = cur.lerp(qc, 2.0 / 3.0);
                let c2 = p.lerp(qc, 2.0 / 3.0);
                push_svg_cubic(&mut d, c1, c2, p, baseline_y as f64);
                cur = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                push_svg_cubic(&mut d, c1, c2, p, baseline_y as f64);
                cur = p;
            }
            PathEl::ClosePath => {
                d.push_str("Z ");
                cur = Point::new(0.0, 0.0);
            }
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1000\" height=\"1050\" viewBox=\"0 0 1000 1050\" data-baseline-y=\"{baseline_y:.0}\"><path d=\"{}\" fill=\"#1E2A32\"/></svg>\n",
        d.trim_end()
    )
}
