//! 开发工具：从 assets/icon.svg 直接光栅化生成 assets/icon.png（1024×1024）和 assets/icon.ico（多尺寸）。
//! 只支持 icon.svg 用到的结构：纯 `<path d fill>` 与 `<g transform="rotate(deg cx cy)">`，全部实心填充（无 stroke）。
//! 用法：cargo run -p core-vector --example export_icon -- assets/icon.svg assets

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use kurbo::{Affine, BezPath, Point};
use svgtypes::{PathParser, PathSegment};

fn rel_pt(cur: (f64, f64), x: f64, y: f64, abs: bool) -> (f64, f64) {
    if abs { (x, y) } else { (cur.0 + x, cur.1 + y) }
}

fn d_to_bez(d: &str) -> BezPath {
    let mut bez = BezPath::new();
    let mut cur = (0.0, 0.0);
    let mut start = (0.0, 0.0);
    for seg in PathParser::from(d) {
        match seg.expect("合法 SVG path 段") {
            PathSegment::MoveTo { x, y, abs } => {
                let p = rel_pt(cur, x, y, abs);
                bez.move_to(Point::new(p.0, p.1));
                cur = p; start = p;
            }
            PathSegment::LineTo { x, y, abs } => {
                let p = rel_pt(cur, x, y, abs);
                bez.line_to(Point::new(p.0, p.1));
                cur = p;
            }
            PathSegment::HorizontalLineTo { x, abs } => {
                let p = if abs { (x, cur.1) } else { (cur.0 + x, cur.1) };
                bez.line_to(Point::new(p.0, p.1));
                cur = p;
            }
            PathSegment::VerticalLineTo { y, abs } => {
                let p = if abs { (cur.0, y) } else { (cur.0, cur.1 + y) };
                bez.line_to(Point::new(p.0, p.1));
                cur = p;
            }
            PathSegment::CurveTo { x1, y1, x2, y2, x, y, abs } => {
                let c1 = rel_pt(cur, x1, y1, abs);
                let c2 = rel_pt(cur, x2, y2, abs);
                let p = rel_pt(cur, x, y, abs);
                bez.curve_to(Point::new(c1.0, c1.1), Point::new(c2.0, c2.1), Point::new(p.0, p.1));
                cur = p;
            }
            PathSegment::ClosePath { .. } => {
                bez.close_path();
                cur = start;
            }
            other => panic!("icon.svg 不应包含该 path 指令（只用 M/L/H/V/C/Z）: {other:?}"),
        }
    }
    bez
}

fn parse_color(s: &str) -> [u8; 3] {
    let h = s.trim_start_matches('#');
    [
        u8::from_str_radix(&h[0..2], 16).unwrap(),
        u8::from_str_radix(&h[2..4], 16).unwrap(),
        u8::from_str_radix(&h[4..6], 16).unwrap(),
    ]
}

fn attr<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{key}=\"" );
    let i = line.find(&pat)? + pat.len();
    let e = line[i..].find('"')?;
    Some(&line[i..i + e])
}

fn render_at(shapes: &[(BezPath, [u8; 3], Affine)], px: u32) -> RgbaImage {
    let mut buf = RgbaImage::from_pixel(px, px, Rgba([0, 0, 0, 0]));
    let k = px as f64 / 128.0;
    for (bez, rgb, aff) in shapes {
        let full = *aff * Affine::scale(k);
        let mask = core_vector::render_bez_mask(bez, full, px, px);
        for (i, m) in mask.pixels().enumerate() {
            if m.0[0] == 0 { continue; }
            let p = buf.get_pixel_mut(i as u32 % px, i as u32 / px);
            p.0 = [rgb[0], rgb[1], rgb[2], 255];
        }
    }
    buf
}

fn resize_box(src: &RgbaImage, n: u32, factor: u32) -> RgbaImage {
    let mut out = RgbaImage::new(n, n);
    let area = (factor * factor) as u32;
    for y in 0..n {
        for x in 0..n {
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            for dy in 0..factor {
                for dx in 0..factor {
                    let p = src.get_pixel(x * factor + dx, y * factor + dy).0;
                    r += p[0] as u32; g += p[1] as u32; b += p[2] as u32; a += p[3] as u32;
                }
            }
            out.put_pixel(x, y, Rgba([(r / area) as u8, (g / area) as u8, (b / area) as u8, (a / area) as u8]));
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let svg_path = args.get(1).map(String::as_str).unwrap_or("assets/icon.svg");
    let out_dir = args.get(2).map(String::as_str).unwrap_or("assets");
    let svg = std::fs::read_to_string(svg_path).expect("读取 icon.svg");

    let mut shapes = Vec::new();
    let mut group_aff = Affine::IDENTITY;
    for raw in svg.lines() {
        let line = raw.trim();
        if line.starts_with("<g ") {
            let tr = attr(line, "transform").unwrap_or("");
            // 形如 rotate(-7 64 66)
            let nums: Vec<f64> = tr.trim_start_matches("rotate(").trim_end_matches(')')
                .split(|c: char| c == ' ' || c == ',').filter(|s| !s.is_empty())
                .filter_map(|s| s.parse().ok()).collect();
            group_aff = if nums.len() == 3 {
                Affine::translate((nums[1], nums[2])) * Affine::rotate(nums[0].to_radians()) * Affine::translate((-nums[1], -nums[2]))
            } else { Affine::IDENTITY };
        } else if line.starts_with("</g>") {
            group_aff = Affine::IDENTITY;
        } else if line.starts_with("<path ") {
            let d = attr(line, "d").expect("path 带 d");
            let fill = attr(line, "fill").expect("path 带 fill");
            shapes.push((d_to_bez(d), parse_color(fill), group_aff));
        }
    }
    assert!(!shapes.is_empty(), "未解析到任何 path");

    // 4096 → 1024 四倍超采样盒滤波，边缘抗锯齿平滑
    let hi = render_at(&shapes, 4096);
    let master = resize_box(&hi, 1024, 4);
    master.save(format!("{out_dir}/icon.png")).expect("写 icon.png");

    // 组装多尺寸 ICO（Vista+ 支持目录项内直接嵌 PNG 数据）
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut png_blobs = Vec::new();
    for &sz in &sizes {
        let im = if sz >= 64 {
            resize_box(&master, sz, 1024 / sz)
        } else {
            DynamicImage::ImageRgba8(master.clone()).resize_exact(sz, sz, image::imageops::FilterType::Lanczos3).to_rgba8()
        };
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(im).write_to(&mut buf, ImageFormat::Png).unwrap();
        png_blobs.push(buf.into_inner());
    }
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (i, &sz) in sizes.iter().enumerate() {
        let w = if sz == 256 { 0u8 } else { sz as u8 };
        ico.push(w); ico.push(w); ico.push(0); ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(png_blobs[i].len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png_blobs[i].len() as u32;
    }
    for blob in &png_blobs { ico.extend_from_slice(blob); }
    std::fs::write(format!("{out_dir}/icon.ico"), &ico).expect("写 icon.ico");

    // 额外导出一组小尺寸预览图到临时目录，便于肉眼审查小尺寸辨识度
    let prev = std::env::temp_dir().join("hfw_icon_check");
    let _ = std::fs::create_dir_all(&prev);
    for sz in [16u32, 32, 64, 128] {
        let im = DynamicImage::ImageRgba8(master.clone()).resize_exact(sz, sz, image::imageops::FilterType::Lanczos3);
        im.save(prev.join(format!("icon_{sz}.png"))).unwrap();
    }
    println!("[OK] 已生成 {out_dir}/icon.png、{out_dir}/icon.ico 与小尺寸预览目录 {:?}", prev);
}
