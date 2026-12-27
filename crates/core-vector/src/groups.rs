//! 把一条字形轮廓按「外轮廓 + 直接内孔」拆成可独立选择删除的连通笔画块。
//! 用于检查器「删除杂笔」：孤立墨点（含它自己的内孔）是一个笔画块，`口` 的外框和内孔同属一个块，
//! 删某块时连它的内孔一起删，绝不会留下被填死的字腔。

use std::collections::BTreeSet;
use kurbo::{BezPath, PathEl, Point, Shape};

use crate::contours::{point_in_poly, signed_area};

/// 一个可点选删除的笔画块：含一个偶数深度的主外轮廓（或独立岛）与它的所有直接奇数深度内孔。
pub struct StrokeGroup {
    contours: Vec<BezPath>,
    polys: Vec<Vec<Point>>,
    area: f64,
}

impl StrokeGroup {
    /// 该笔画块的完整闭合轮廓（可直接用 NonZero 光栅化或拼接回字形）。
    pub fn to_bez(&self) -> BezPath {
        let mut out = BezPath::new();
        for c in &self.contours {
            for el in c.elements() { out.push(*el); }
        }
        out
    }

    fn area(&self) -> f64 { self.area }
}

/// 按 MoveTo/ClosePath 把 BezPath 拆成单条闭合轮廓（丢弃无面积的退化点线）。
fn split_closed_contours(bez: &BezPath) -> Vec<BezPath> {
    let mut out = Vec::new();
    let mut cur = BezPath::new();
    for el in bez.elements() {
        match el {
            PathEl::MoveTo(_) => {
                if cur.elements().len() >= 3 { out.push(std::mem::take(&mut cur)); } else { cur = BezPath::new(); }
                cur.push(*el);
            }
            PathEl::ClosePath => {
                if cur.elements().len() >= 3 { out.push(std::mem::take(&mut cur)); } else { cur = BezPath::new(); }
            }
            _ => cur.push(*el),
        }
    }
    if cur.elements().len() >= 3 { out.push(cur); }
    out.into_iter().filter(|c| Shape::bounding_box(c).width() > 1e-6 && Shape::bounding_box(c).height() > 1e-6).collect()
}

fn sample_contour_poly(bez: &BezPath) -> Vec<Point> {
    let mut out = Vec::new();
    let mut cursor = Point::new(0.0, 0.0);
    let mut start = cursor;
    for el in bez.elements() {
        match *el {
            PathEl::MoveTo(p) => { cursor = p; start = p; out.push(p); }
            PathEl::LineTo(p) => { cursor = p; out.push(p); }
            PathEl::QuadTo(c, p) => {
                for k in 1..=8 {
                    let t = k as f64 / 8.0;
                    let u = 1.0 - t;
                    out.push(Point::new(u * u * cursor.x + 2.0 * u * t * c.x + t * t * p.x, u * u * cursor.y + 2.0 * u * t * c.y + t * t * p.y));
                }
                cursor = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                for k in 1..=8 {
                    let t = k as f64 / 8.0;
                    let u = 1.0 - t;
                    out.push(Point::new(
                        u * u * u * cursor.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p.x,
                        u * u * u * cursor.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p.y,
                    ));
                }
                cursor = p;
            }
            PathEl::ClosePath => { out.push(start); cursor = start; }
        }
    }
    out
}

fn depth_of(i: usize, parent: &[Option<usize>], memo: &mut [Option<usize>]) -> usize {
    if let Some(d) = memo[i] { return d; }
    let d = match parent[i] { Some(p) => depth_of(p, parent, memo) + 1, None => 0 };
    memo[i] = Some(d);
    d
}

fn build_groups(bez: &BezPath) -> Vec<StrokeGroup> {
    let contours = split_closed_contours(bez);
    let polys: Vec<Vec<Point>> = contours.iter().map(sample_contour_poly).collect();
    let areas: Vec<f64> = polys.iter().map(|p| signed_area(p).abs()).collect();
    // 每个轮廓的父节点 = 包含它的最小面积轮廓（最近外圈）
    let parent: Vec<Option<usize>> = (0..contours.len()).map(|i| {
        let mut best: Option<usize> = None;
        for j in 0..contours.len() {
            if i == j || areas[j] <= areas[i] { continue; }
            if point_in_poly(polys[i][0], &polys[j]) && best.is_none_or(|b| areas[j] < areas[b]) {
                best = Some(j);
            }
        }
        best
    }).collect();
    let mut memo = vec![None; contours.len()];
    let depths: Vec<usize> = (0..contours.len()).map(|i| depth_of(i, &parent, &mut memo)).collect();

    let mut groups = Vec::new();
    for i in 0..contours.len() {
        if depths[i] % 2 != 0 { continue; }
        let mut members = vec![i];
        for j in 0..contours.len() {
            if parent[j] == Some(i) && depths[j] % 2 == 1 { members.push(j); }
        }
        let g_polys: Vec<Vec<Point>> = members.iter().map(|&m| polys[m].clone()).collect();
        let g_contours: Vec<BezPath> = members.iter().map(|&m| contours[m].clone()).collect();
        let g_area: f64 = members.iter().map(|&m| areas[m]).sum();
        groups.push(StrokeGroup { contours: g_contours, polys: g_polys, area: g_area });
    }
    groups
}

/// 把字形轮廓拆成笔画块列表；返回顺序即 `remove_stroke_groups` 使用的块下标顺序。
pub fn stroke_groups(bez: &BezPath) -> Vec<StrokeGroup> {
    build_groups(bez)
}

fn point_segment_dist(p: Point, a: Point, b: Point) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-12 { return (p.x - a.x).hypot(p.y - a.y); }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// 命中检测：返回距离 `pt` 在容差 `tol`（字体单位）内最近的笔画块下标。
/// 点在块墨迹内距离记 0；同距时优先面积更小的块（方便点在交叠处选中细小的杂点而不是整块字身）。
pub fn hit_stroke_group(groups: &[StrokeGroup], pt: Point, tol: f64) -> Option<usize> {
    let mut best: Option<(f64, f64, usize)> = None; // (距离, 块面积, 下标)
    for (idx, g) in groups.iter().enumerate() {
        let mut d = f64::INFINITY;
        for poly in &g.polys {
            if point_in_poly(pt, poly) { d = 0.0; break; }
            for i in 0..poly.len().saturating_sub(1) {
                d = d.min(point_segment_dist(pt, poly[i], poly[i + 1]));
            }
        }
        if d > tol { continue; }
        let cand = (d, g.area(), idx);
        if best.is_none_or(|b| (cand.0, cand.1) < (b.0, b.1)) { best = Some(cand); }
    }
    best.map(|(_, _, idx)| idx)
}

/// 删除指定下标的笔画块（连带其内孔），返回剩余轮廓拼成的 BezPath；全部删空由调用方拦截。
pub fn remove_stroke_groups(bez: &BezPath, selected: &BTreeSet<usize>) -> BezPath {
    let groups = build_groups(bez);
    let mut out = BezPath::new();
    for (idx, g) in groups.iter().enumerate() {
        if selected.contains(&idx) { continue; }
        for c in &g.contours {
            for el in c.elements() { out.push(*el); }
        }
    }
    out
}
