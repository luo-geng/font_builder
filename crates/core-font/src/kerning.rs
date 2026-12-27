//! 英文字偶距（Kerning）自动初值估算：按用户手写轮廓的横截面墨迹间隙自动计算收紧量。
//! 零 OCR、不看字符名称猜宽度——只用当前选用候选经微调后的真实矢量轮廓做横线包络测量。

use std::collections::BTreeMap;

use core_model::kerning_key;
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
    let mut xs: Vec<f64> = Vec::new();
    for ring in rings {
        for i in 0..ring.len() {
            let a = ring[i];
            let b = ring[(i + 1) % ring.len()];
            if (a.y <= y && b.y > y) || (b.y <= y && a.y > y) {
                let t = (y - a.y) / (b.y - a.y);
                xs.push(a.x + t * (b.x - a.x));
            }
        }
    }
    if xs.len() < 2 { return None; }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some((xs[0], *xs.last().unwrap()))
}

/// 少数英文标点搭配白名单（引号、括号、句逗号与引号相邻时靠紧一点更精致）。
/// 中文全角标点一律不在内；白名单外的标点组合不生成 Kerning。
fn is_whitelisted_punct_pair(l: char, r: char) -> bool {
    let upper_slant = |c: char| matches!(c, 'A' | 'T' | 'V' | 'W' | 'Y');
    // 字母后紧跟右弯引号/直引号
    if matches!(l, 'A' | 'T' | 'V' | 'W' | 'Y' | 'a' | 'e' | 'o' | 'f' | 'r') && matches!(r, '\'' | '’' | '"' | '”') {
        return true;
    }
    // 左引号后紧跟字母
    if matches!(l, '“' | '‘') && (upper_slant(r) || matches!(r, 'a' | 'o' | 'e')) {
        return true;
    }
    // 括号与圆弧/斜边字母
    if l == '(' && (upper_slant(r) || matches!(r, 'a' | 'e' | 'o')) {
        return true;
    }
    if r == ')' && (upper_slant(l) || matches!(l, 'f' | 'j')) {
        return true;
    }
    // 英文句逗号后紧跟引号（引号上部可压进标点上方空白）
    if matches!(l, ',' | '.' | ';' | ':') && matches!(r, '’' | '”') {
        return true;
    }
    false
}

/// 基于当前选用候选经微调后的最终 em 轮廓估算推荐 Kerning（值为正=拉开，为负=收紧，单位 font units）。
/// 返回值不含 0 与过小（<8）无感调整，键为 `kerning_key` 格式。
pub fn auto_kern_pairs(glyphs: &[GlyphInput]) -> BTreeMap<String, i16> {
    // 预计算每个字的最终 em 轮廓（与 compile_ttf 中 apply_adjustment 完全一致）及折线环
    let mut shapes: BTreeMap<char, PreparedShape> = BTreeMap::new();
    for g in glyphs {
        if let Some(bez) = &g.outline {
            if bez.elements().is_empty() { continue; }
            let adv = g.advance_width.clamp(50, 32767);
            let adjusted = apply_adjustment(bez, adv, g.scale, g.offset_x, g.offset_y);
            let rings = flatten_to_rings(&adjusted);
            let bb = adjusted.bounding_box();
            if !rings.is_empty() && bb.height() > 1.0 {
                shapes.insert(g.ch, PreparedShape { rings, adv: adv as f64, y_min: bb.y0, y_max: bb.y1 });
            }        }
    }

    let mut out = BTreeMap::new();
    for (&l, ls) in &shapes {
        for (&r, rs) in &shapes {
            let l_alpha = l.is_ascii_alphabetic();
            let r_alpha = r.is_ascii_alphabetic();
            let is_target = (l_alpha && r_alpha) || is_whitelisted_punct_pair(l, r);
            if !is_target { continue; }

            // 取两个形状垂直墨迹范围的重叠区间：字母对自然落在主体带，高位引号对标点也自动落在引号所在高度
            let y_lo = ls.y_min.max(rs.y_min);
            let y_hi = ls.y_max.min(rs.y_max);
            if y_hi - y_lo < 20.0 { continue; }
            let mut gaps: Vec<f64> = Vec::new();
            for i in 1..=SAMPLE_ROWS {
                let y = y_lo + (y_hi - y_lo) * (i as f64 / (SAMPLE_ROWS as f64 + 1.0));
                if let (Some((_, l_right)), Some((r_left, _))) = (slice_x_bounds(&ls.rings, y), slice_x_bounds(&rs.rings, y)) {
                    gaps.push((r_left + ls.adv) - l_right);
                }
            }
            if gaps.len() < 3 { continue; }
            gaps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let g_med = gaps[gaps.len() / 2]; // 中位数抗个别凸出笔端干扰
            let min_gap = gaps[0];           // 最紧的一行间隙决定最多能收紧多少而不撞笔画
            let target_gap = if l_alpha && r_alpha { 115.0 } else { 72.0 };

            let k0 = (target_gap - g_med).round();
            // 防重叠硬约束：收紧 |k| 后最紧行间隙不得低于 -15（允许最多 15 单位视觉嵌入，绝不让笔画重叠撞死）
            let k_min_allowed = (-15.0 - min_gap).ceil();
            let k = k0.clamp(k_min_allowed.min(0.0), 180.0).clamp(-150.0, 180.0) as i16;
            if k.abs() >= 8 {
                out.insert(kerning_key(l, r), k);
            }
        }
    }
    out
}
