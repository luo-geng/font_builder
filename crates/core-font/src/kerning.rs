//! 英文字偶距（Kerning）自动初值估算：按用户手写轮廓的横截面墨迹间隙自动计算收紧量。
//! 零 OCR、不看字符名称猜宽度——只用当前选用候选经微调后的真实矢量轮廓做横线包络测量。

use std::collections::BTreeMap;

use core_model::{is_cjk_or_fullwidth, kerning_key};
use core_vector::point_in_poly;
use kurbo::{BezPath, PathEl, Point, Shape};

use crate::convert::apply_adjustment;
use crate::GlyphInput;

/// 在一个字的高度区间内均匀采样的横线数（避开 0%/100% 顶点端点）
const SAMPLE_ROWS: usize = 8;

struct PreparedShape {
    rings: Vec<Vec<Point>>,
    adv: f64,
    y_min: f64,
    y_max: f64,
}

/// 用 kurbo 把三次曲线折线化为闭合环（用于横线求交点，直线段精确求交）。
fn flatten_to_rings(bez: &BezPath) -> Vec<Vec<Point>> {
    let mut rings: Vec<Vec<Point>> = Vec::new();
    let mut cur: Vec<Point> = Vec::new();
    kurbo::flatten(bez.elements().iter().copied(), 0.5, |el| match el {
        PathEl::MoveTo(p) => {
            if cur.len() >= 3 { rings.push(std::mem::take(&mut cur)); } else { cur.clear(); }
            cur.push(p);
        }
        PathEl::LineTo(p) => cur.push(p),
        PathEl::ClosePath => {
            if cur.len() >= 3 { rings.push(std::mem::take(&mut cur)); } else { cur.clear(); }
        }
        _ => {}
    });
    if cur.len() >= 3 { rings.push(cur); }
    rings
}

/// 横线 y 切割该字的全部轮廓环，返回最左与最右交点 x；少于 2 个交点（擦尖/水平切线）视为该行无有效截面。
fn slice_x_bounds(rings: &[Vec<Point>], y: f64) -> Option<(f64, f64)> {
    // 单遍扫描维护交点数与最左/最右 x（排序后的首尾值即最小/最大值），零堆分配零排序
    let mut count = 0usize;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for ring in rings {
        for i in 0..ring.len() {
            let a = ring[i];
            let b = ring[(i + 1) % ring.len()];
            if (a.y <= y && b.y > y) || (b.y <= y && a.y > y) {
                let t = (y - a.y) / (b.y - a.y);
                let x = a.x + t * (b.x - a.x);
                lo = lo.min(x);
                hi = hi.max(x);
                count += 1;
            }
        }
    }
    if count < 2 { None } else { Some((lo, hi)) }
}

/// 是否属于 Kerning 估算可能用到的字符（用于在 GUI 收集阶段先过滤掉海量汉字，避免主线程读盘解析）。
pub fn is_kern_candidate_char(ch: char) -> bool {
    ch.is_ascii_alphabetic() || matches!(ch, '\'' | '"' | '(' | ')' | ',' | '.' | ';' | ':' | '，' | '。' | '！' | '？' | '”' | '’')
}

/// 白名单标点搭配：英文半角引号与字母搭配、括号与斜边字母、中文全角句逗号与后弯引号的标点挤压。
/// 弯引号 ‘’“” 在 charset 中属全角中文标点（adv=1000），因此英文撇号搭配用 ASCII ' 与 "，中文弯引号做全角标点间搭配。
fn is_whitelisted_punct_pair(l: char, r: char) -> bool {
    let upper_slant = |c: char| matches!(c, 'A' | 'T' | 'V' | 'W' | 'Y');
    if matches!(l, 'A' | 'T' | 'V' | 'W' | 'Y' | 'a' | 'e' | 'o' | 'f' | 'r') && matches!(r, '\'' | '"') {
        return true;
    }
    if matches!(l, '\'' | '"') && (upper_slant(r) || matches!(r, 'a' | 'o' | 'e')) {
        return true;
    }
    if l == '(' && (upper_slant(r) || matches!(r, 'a' | 'e' | 'o')) {
        return true;
    }
    if r == ')' && (upper_slant(l) || matches!(l, 'f' | 'j')) {
        return true;
    }
    // 中文全角标点挤压：全角句逗号叹问号 + 全角后弯引号
    if matches!(l, '，' | '。' | '！' | '？') && matches!(r, '”' | '’') {
        return true;
    }
    // 英文半角逗号/句号 + 英文半角引号
    if matches!(l, ',' | '.' | ';' | ':') && matches!(r, '\'' | '"') {
        return true;
    }
    false
}

/// 线段跨立相交判定（端点刚好贴住不算穿透）
fn seg_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let cross = |o: Point, p: Point, q: Point| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let d1 = cross(a, b, c);
    let d2 = cross(a, b, d);
    let d3 = cross(c, d, a);
    let d4 = cross(c, d, b);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

fn shape_collides(a: &[Vec<Point>], b_shifted: &[Vec<Point>]) -> bool {
    for ra in a {
        for rb in b_shifted {
            for i in 0..ra.len() {
                let a1 = ra[i];
                let a2 = ra[(i + 1) % ra.len()];
                for j in 0..rb.len() {
                    if seg_cross(a1, a2, rb[j], rb[(j + 1) % rb.len()]) { return true; }
                }
            }
            if let (Some(&p0), Some(&q0)) = (ra.first(), rb.first()) {
                if point_in_poly(p0, rb) || point_in_poly(q0, ra) { return true; }
            }
        }
    }
    false
}

/// 高低错位搭配（垂直墨迹不相交，引号嵌在左标点上方空白等）：目标是让右字左缘与左字右缘保持 target_gap 水平净空。
/// 若按目标收紧后碰撞笔画，则回退为「最大无碰撞收紧量再退 20 单位安全边距」。
fn target_offset_kerning(ls: &PreparedShape, rs: &PreparedShape, target_gap: f64) -> Option<i16> {
    let l_xmax = ls.rings.iter().flat_map(|r| r.iter()).map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let r_xmin_local = rs.rings.iter().flat_map(|r| r.iter()).map(|p| p.x).fold(f64::INFINITY, f64::min);
    let r_xmin_init = r_xmin_local + ls.adv;
    let cur_gap = r_xmin_init - l_xmax;
    let k_want = (target_gap - cur_gap).round();
    if k_want.abs() < 8.0 { return None; }

    // 复用同一份平移缓冲原地覆写坐标，避免回退试探的每一步都重新分配整套点环
    let mut shifted = rs.rings.clone();
    let collides_at = |d: f64, shifted: &mut Vec<Vec<Point>>| -> bool {
        let dx = ls.adv - d;
        for (dst_ring, src_ring) in shifted.iter_mut().zip(rs.rings.iter()) {
            for (dst_p, src_p) in dst_ring.iter_mut().zip(src_ring.iter()) {
                *dst_p = Point::new(src_p.x + dx, src_p.y);
            }
        }
        shape_collides(&ls.rings, shifted)
    };
    if k_want > 0.0 || !collides_at(-k_want, &mut shifted) {
        let k = (k_want as i16).clamp(-600, 180);
        return if k.abs() >= 8 { Some(k) } else { None };
    }
    let max_d = (-k_want + 400.0).ceil() as i32;
    let mut last_ok = 0i32;
    for d in (0..=max_d).step_by(4) {
        if collides_at(d as f64, &mut shifted) { break; }
        last_ok = d;
    }
    let safe_k = (last_ok - 20).max(0);
    if safe_k >= 8 { Some(-(safe_k as i16).clamp(8, 600)) } else { None }
}

fn prepare_shape(g: &GlyphInput) -> Option<PreparedShape> {
    if !is_kern_candidate_char(g.ch) { return None; }
    let bez = g.outline.as_ref().filter(|b| !b.elements().is_empty())?;
    let adv = crate::compile::u16_advance(g.advance_width);
    let adjusted = apply_adjustment(bez, adv, g.scale, g.offset_x, g.offset_y);
    let rings = flatten_to_rings(&adjusted);
    let bb = adjusted.bounding_box();
    if rings.is_empty() || bb.height() <= 1.0 { return None; }
    Some(PreparedShape { rings, adv: adv as f64, y_min: bb.y0, y_max: bb.y1 })
}

/// 估算单对 `(l, r)` 的推荐 Kerning 值（不含 0 或幅度 <8 的无感调整；不在目标范围内的组合返回 None）。
fn estimate_pair_value(l: char, r: char, ls: &PreparedShape, rs: &PreparedShape) -> Option<i16> {
    let l_alpha = l.is_ascii_alphabetic();
    let r_alpha = r.is_ascii_alphabetic();
    let is_punct = is_whitelisted_punct_pair(l, r);
    if !(l_alpha && r_alpha || is_punct) { return None; }

    // 取两个形状垂直墨迹范围的重叠区间：字母对自然落在主体带，高位引号对标点也自动落在引号所在高度
    let y_lo = ls.y_min.max(rs.y_min);
    let y_hi = ls.y_max.min(rs.y_max);
    let mut gaps: Vec<f64> = Vec::new();
    if y_hi - y_lo >= 20.0 {
        for i in 1..=SAMPLE_ROWS {
            let y = y_lo + (y_hi - y_lo) * (i as f64 / (SAMPLE_ROWS as f64 + 1.0));
            if let (Some((_, l_right)), Some((r_left, _))) = (slice_x_bounds(&ls.rings, y), slice_x_bounds(&rs.rings, y)) {
                gaps.push((r_left + ls.adv) - l_right);
            }
        }
    }
    if gaps.len() < 3 {
        // 重叠高度不足或有效截面太少：白名单标点搭配退到水平目标净空法
        if is_punct {
            let tg = if is_cjk_or_fullwidth(l) { 50.0 } else { 45.0 };
            return target_offset_kerning(ls, rs, tg);
        }
        return None;
    }
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let g_med = gaps[gaps.len() / 2]; // 中位数抗个别凸出笔端干扰
    let min_gap = gaps[0];           // 最紧的一行间隙决定最多能收紧多少而不撞笔画
    let target_gap = if l_alpha && r_alpha { 115.0 } else { 72.0 };

    let k0 = (target_gap - g_med).round();
    // 防重叠硬约束：收紧 |k| 后最紧行间隙不得低于 -15（允许最多 15 单位视觉嵌入，绝不让笔画重叠撞死）
    let k_min_allowed = (-15.0 - min_gap).ceil();
    let k = k0.clamp(k_min_allowed.min(0.0), 180.0).clamp(-150.0, 180.0) as i16;
    if k.abs() >= 8 { Some(k) } else { None }
}

/// 基于当前选用候选经微调后的最终 em 轮廓估算推荐 Kerning（值为正=拉开，为负=收紧，单位 font units）。
/// 返回值不含 0 与过小（<8）无感调整，键为 `kerning_key` 格式。
pub fn auto_kern_pairs(glyphs: &[GlyphInput]) -> BTreeMap<String, i16> {
    // 预计算每个字的最终 em 轮廓（与 compile_ttf 中 apply_adjustment 完全一致）及折线环
    let mut shapes: BTreeMap<char, PreparedShape> = BTreeMap::new();
    for g in glyphs {
        if let Some(shape) = prepare_shape(g) {
            shapes.insert(g.ch, shape);
        }
    }

    let mut out = BTreeMap::new();
    for (&l, ls) in &shapes {
        for (&r, rs) in &shapes {
            if let Some(k) = estimate_pair_value(l, r, ls, rs) {
                out.insert(kerning_key(l, r), k);
            }
        }
    }
    out
}
