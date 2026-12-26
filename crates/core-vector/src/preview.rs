use image::{GrayImage, Luma};
use kurbo::{Affine, BezPath, PathEl, Point};

fn flatten(bez: &BezPath, steps_per_curve: usize) -> Vec<Vec<Point>> {
    let mut polys: Vec<Vec<Point>> = Vec::new();
    let mut cur: Vec<Point> = Vec::new();
    let mut cursor = Point::new(0.0, 0.0);
    let mut start = Point::new(0.0, 0.0);
    for el in bez.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if cur.len() >= 3 { polys.push(std::mem::take(&mut cur)); }
                cur.push(p);
                cursor = p;
                start = p;
            }
            PathEl::LineTo(p) => {
                cur.push(p);
                cursor = p;
            }
            PathEl::QuadTo(c, p) => {
                for k in 1..=steps_per_curve {
                    let t = k as f64 / steps_per_curve as f64;
                    let u = 1.0 - t;
                    cur.push(Point::new(
                        u * u * cursor.x + 2.0 * u * t * c.x + t * t * p.x,
                        u * u * cursor.y + 2.0 * u * t * c.y + t * t * p.y,
                    ));
                }
                cursor = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                let p0 = cursor;
                for k in 1..=steps_per_curve {
                    let t = k as f64 / steps_per_curve as f64;
                    let u = 1.0 - t;
                    cur.push(Point::new(
                        u * u * u * p0.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p.x,
                        u * u * u * p0.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p.y,
                    ));
                }
                cursor = p;
            }
            PathEl::ClosePath => {
                if cur.len() >= 3 { polys.push(std::mem::take(&mut cur)); }
                cursor = start;
            }
        }
    }
    if cur.len() >= 3 { polys.push(cur); }
    polys
}

/// 按非零环绕规则（non-zero winding）把字形轮廓填充到 GrayImage（输出 255=被填充，0=空白）。
/// 与 TrueType 光栅器绕数判定一致：`口` 字腔内外环绕数相消，渲染为空心。
pub fn render_bez_mask(bez: &BezPath, affine: Affine, width: u32, height: u32) -> GrayImage {
    let polys: Vec<Vec<Point>> = flatten(bez, 12).into_iter().map(|poly| {
        poly.into_iter().map(|p| affine * p).collect()
    }).collect();

    // 预收集每条边 (y_min, y_max, x_at_ymin, slope_dx_per_y, dir)
    struct Edge { y0: f64, y1: f64, x0: f64, slope: f64, dir: i32 }
    let mut edges = Vec::new();
    for poly in &polys {
        for i in 0..poly.len() {
            let a = poly[i];
            let b = poly[(i + 1) % poly.len()];
            if (a.y - b.y).abs() < 1e-12 { continue; }
            if a.y < b.y {
                edges.push(Edge { y0: a.y, y1: b.y, x0: a.x, slope: (b.x - a.x) / (b.y - a.y), dir: 1 });
            } else {
                edges.push(Edge { y0: b.y, y1: a.y, x0: b.x, slope: (a.x - b.x) / (a.y - b.y), dir: -1 });
            }
        }
    }

    let mut img = GrayImage::new(width, height);
    for py in 0..height {
        let y = py as f64 + 0.5;
        let mut crossings: Vec<(f64, i32)> = Vec::new();
        for e in &edges {
            if e.y0 <= y && y < e.y1 {
                crossings.push((e.x0 + (y - e.y0) * e.slope, e.dir));
            }
        }
        if crossings.is_empty() { continue; }
        crossings.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut winding = 0i32;
        for pair in crossings.windows(2) {
            let (x_a, d) = pair[0];
            let (x_b, _) = pair[1];
            winding += d;
            if winding != 0 && x_b > 0.0 && x_a < width as f64 {
                let sx = x_a.max(0.0).ceil() as u32;
                let ex = x_b.min(width as f64).ceil() as u32;
                for px in sx.min(width)..ex.min(width) {
                    img.put_pixel(px, py, Luma([255]));
                }
            }
        }
    }
    img
}

/// 生成适合字形网格缓存的 96×96 缩略图（透明背景上的深色字形轮廓）。
pub fn render_thumbnail(bez: &BezPath, size: u32) -> image::RgbaImage {
    // em 空间 y ∈ [-200, 850] 映射到缩略图，四边留 8% 边距
    let margin = 0.08f64;
    let inner = (1.0 - 2.0 * margin) * size as f64;
    let scale = inner / 1050.0;
    let affine = Affine::translate((margin * size as f64, margin * size as f64))
        * Affine::scale(scale)
        * Affine::translate((0.0, 200.0))
        * Affine::scale_non_uniform(1.0, -1.0);
    let mask = render_bez_mask(bez, affine, size, size);
    let mut out = image::RgbaImage::new(size, size);
    for (i, px) in mask.pixels().enumerate() {
        let a = px.0[0];
        out.as_mut()[i * 4..i * 4 + 4].copy_from_slice(&[30, 42, 50, a]);
    }
    out
}
