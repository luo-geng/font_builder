//! 纯 Rust 渲染预览图并转成 GPUI 可显示的 RenderImage（预乘 alpha BGRA）。
//! 预览直接复用 core-vector 的非零环绕光栅器，确保「所见即所得」，无需处理 GPUI lyon 路径 API。

use std::sync::{Arc, OnceLock};

use gpui_kit::{RenderImage};
use image::{Rgba, RgbaImage};
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape};

use core_font::apply_adjustment;
use core_model::Candidate;
use core_template::PROMPT_FONT_TTF;
use core_vector::{render_bez_mask, svg_to_bez};

pub fn rgba_to_render_image(mut img: RgbaImage) -> Arc<RenderImage> {
    // GPUI RenderImage 约定为预乘 alpha 的 BGRA
    for px in img.pixels_mut() {
        let a = px.0[3] as u32;
        let (r, g, b) = (
            (px.0[0] as u32 * a / 255) as u8,
            (px.0[1] as u32 * a / 255) as u8,
            (px.0[2] as u32 * a / 255) as u8,
        );
        px.0 = [b, g, r, px.0[3]];
    }
    let frame = image::Frame::new(img);
    Arc::new(RenderImage::new(smallvec::smallvec![frame]))
}

pub fn decode_png_render_image(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    Some(rgba_to_render_image(img.into_rgba8()))
}

pub fn load_candidate_bez(project_root: &std::path::Path, cand: &Candidate) -> Option<Arc<BezPath>> {
    let path = project_root.join(&cand.svg_path);
    let svg = std::fs::read_to_string(path).ok()?;
    svg_to_bez(&svg).ok().map(Arc::new)
}

fn blend_px(buf: &mut RgbaImage, x: u32, y: u32, color: [u8; 3], alpha: f64) {
    if x >= buf.width() || y >= buf.height() || alpha <= 0.0 { return; }
    let a = alpha.clamp(0.0, 1.0);
    let dst = buf.get_pixel_mut(x, y);
    for i in 0..3 {
        dst.0[i] = (dst.0[i] as f64 * (1.0 - a) + color[i] as f64 * a).round() as u8;
    }
    // source-over alpha 合成：必须更新 alpha，否则透明底缩略图的笔迹 alpha 仍为 0 导致看不见
    let out_a = a * 255.0 + dst.0[3] as f64 * (1.0 - a);
    dst.0[3] = out_a.round().clamp(0.0, 255.0) as u8;
}

fn overlay_mask(buf: &mut RgbaImage, mask: &image::GrayImage, color: [u8; 3], strength: f64) {
    blit_mask(buf, mask, 0, 0, color, strength);
}

/// 把二值掩码按目标左上角偏移贴到目标图上（只遍历掩码自身的像素，避免全画布扫描）。
pub fn blit_mask(buf: &mut RgbaImage, mask: &image::GrayImage, dx: i32, dy: i32, color: [u8; 3], strength: f64) {
    let (mw, mh) = mask.dimensions();
    for my in 0..mh {
        for mx in 0..mw {
            if mask.get_pixel(mx, my).0[0] > 0 {
                let tx = dx + mx as i32;
                let ty = dy + my as i32;
                if tx >= 0 && ty >= 0 {
                    blend_px(buf, tx as u32, ty as u32, color, strength);
                }
            }
        }
    }
}

fn draw_hline(buf: &mut RgbaImage, y: i32, x0: i32, x1: i32, color: [u8; 3]) {
    if y < 0 || y >= buf.height() as i32 { return; }
    for x in x0.max(0)..x1.min(buf.width() as i32) {
        buf.put_pixel(x as u32, y as u32, Rgba([color[0], color[1], color[2], 255]));
    }
}

fn draw_vline(buf: &mut RgbaImage, x: i32, y0: i32, y1: i32, color: [u8; 3]) {
    if x < 0 || x >= buf.width() as i32 { return; }
    for y in y0.max(0)..y1.min(buf.height() as i32) {
        buf.put_pixel(x as u32, y as u32, Rgba([color[0], color[1], color[2], 255]));
    }
}

/// 在方形稿纸画布上按 em 坐标画用户字形（基线 y_em=0 在画布高度 82% 处）。
pub fn render_hand_glyph_paper(
    bez: &BezPath,
    adv_width: u16,
    scale: f32,
    ox: i16,
    oy: i16,
    size: u32,
    with_guides: bool,
    transparent_bg: bool,
) -> RgbaImage {
    let mut buf = if transparent_bg {
        RgbaImage::from_pixel(size, size, Rgba([255, 255, 255, 0]))
    } else {
        RgbaImage::from_pixel(size, size, Rgba([255, 255, 255, 255]))
    };
    let k = (size as f64) * 0.80 / 1000.0;
    let tx = size as f64 / 2.0 - 500.0 * k;
    let ty = size as f64 * 0.82; // y_em = 0 -> 画布像素 ty

    if with_guides {
        let cyan_soft = [0xC9, 0xEE, 0xF1];
        let cyan_base = [0x8F, 0xD6, 0xDE];
        draw_vline(&mut buf, (size / 2) as i32, (size as f64 * 0.06) as i32, (size as f64 * 0.95) as i32, cyan_soft);
        let mid_y = (ty - 400.0 * k).round() as i32;
        draw_hline(&mut buf, mid_y, (size as f64 * 0.06) as i32, (size as f64 * 0.94) as i32, cyan_soft);
        draw_hline(&mut buf, ty.round() as i32, (size as f64 * 0.06) as i32, (size as f64 * 0.94) as i32, cyan_base);
    }

    let adjusted = apply_adjustment(bez, adv_width, scale, ox, oy);
    let aff = Affine::new([k, 0.0, 0.0, -k, tx, ty]);
    let mask = render_bez_mask(&adjusted, aff, size, size);
    overlay_mask(&mut buf, &mask, [0x1E, 0x2A, 0x32], 1.0);
    buf
}

struct RefGlyphCache {
    faces: OnceLock<Option<ttf_parser::Face<'static>>>,
    map: std::sync::Mutex<std::collections::HashMap<char, Option<(BezPath, Rect)>>>,
}

fn ref_cache() -> &'static RefGlyphCache {
    static CACHE: OnceLock<RefGlyphCache> = OnceLock::new();
    CACHE.get_or_init(|| RefGlyphCache {
        faces: OnceLock::new(),
        map: std::sync::Mutex::new(std::collections::HashMap::new()),
    })
}

#[derive(Default)]
struct OutlineToBez { bez: BezPath, cur: Point, start: Point }
impl ttf_parser::OutlineBuilder for OutlineToBez {
    fn move_to(&mut self, x: f32, y: f32) { let p = Point::new(x as f64, y as f64); self.bez.move_to(p); self.cur = p; self.start = p; }
    fn line_to(&mut self, x: f32, y: f32) { let p = Point::new(x as f64, y as f64); self.bez.line_to(p); self.cur = p; }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (Point::new(x1 as f64, y1 as f64), Point::new(x as f64, y as f64));
        self.bez.quad_to(c, p); self.cur = p;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let c1 = Point::new(x1 as f64, y1 as f64); let c2 = Point::new(x2 as f64, y2 as f64); let p = Point::new(x as f64, y as f64);
        self.bez.curve_to(c1, c2, p); self.cur = p;
    }
    fn close(&mut self) { self.bez.close_path(); self.cur = self.start; }
}

pub fn ref_upem() -> f64 {
    ref_cache().faces.get_or_init(|| ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).ok())
        .as_ref().map(|f| f.units_per_em() as f64).unwrap_or(1000.0)
}

pub fn ref_glyph_bez(ch: char) -> Option<(BezPath, Rect)> {
    if let Some(hit) = ref_cache().map.lock().ok().and_then(|m| m.get(&ch).cloned()) {
        return hit;
    }
    let face = ref_cache().faces.get_or_init(|| ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).ok());
    let res = face.as_ref().and_then(|f| {
        let gid = f.glyph_index(ch)?;
        let bb = f.glyph_bounding_box(gid)?;
        let mut b = OutlineToBez::default();
        f.outline_glyph(gid, &mut b)?;
        Some((b.bez, Rect::new(bb.x_min as f64, bb.y_min as f64, bb.x_max as f64, bb.y_max as f64)))
    });
    if let Ok(mut m) = ref_cache().map.lock() {
        m.insert(ch, res.clone());
    }
    res
}

/// 未写格子的浅灰参照字缩略图（仅 UI 提示用，绝不进入字体编译）。
pub fn render_missing_thumb(ch: char) -> RgbaImage {
    render_ref_glyph_in_box(ch, 96, [0xB8, 0xC6, 0xBF], 0.85)
}

pub fn render_ref_glyph_in_box(ch: char, size: u32, rgb_color: [u8; 3], alpha: f64) -> RgbaImage {
    let mut buf = RgbaImage::from_pixel(size, size, Rgba([255, 255, 255, 0]));
    if let Some((bez, b)) = ref_glyph_bez(ch) {
        let upm = 1000.0;
        let avail_h = size as f64 * 0.56;
        let scale = (avail_h / (b.height().max(upm * 0.3))).min(size as f64 * 0.70 / b.width().max(1.0));
        let cx = (b.x0 + b.x1) / 2.0;
        let cy = (b.y0 + b.y1) / 2.0;
        // 平移到画布中心
        let aff = Affine::new([scale, 0.0, 0.0, -scale, size as f64 / 2.0 - cx * scale, size as f64 / 2.0 + cy * scale]);
        let mask = render_bez_mask(&bez, aff, size, size);
        overlay_mask(&mut buf, &mask, rgb_color, alpha);
    }
    buf
}

/// 打字试试实时排版条：把输入字符用当前笔迹绘制（缺字用浅灰参照字提示），超宽时自动两行排布。
/// `kerning` 为字偶距微调（(左字,右字)->步进增减 font units，负数收紧），仅作用于两边都有真实手写字形且非缺字的相邻对。
/// 返回 `(RGBA 图, 去重后的缺字列表)`。
pub fn render_typing_strip(
    items: &[(char, Option<Arc<BezPath>>, u16, i16, i16, f32)],
    kerning: &std::collections::BTreeMap<(char, char), i16>,
    max_w: u32,
) -> (RgbaImage, Vec<char>) {
    let max_w = max_w.max(260);
    let mut missing = Vec::new();
    for (ch, b, _, _, _, _) in items {
        if b.is_none() && !missing.contains(ch) && *ch != ' ' {
            missing.push(*ch);
        }
    }

    // 优先尝试一行放下：若缩小后字高仍清晰可读（>= 46px 行高对应字高）就用单行，否则用舒适字号排两行
    let is_closing_punct = |ch: char| matches!(ch, '，' | '。' | '、' | '！' | '？' | '；' | '：' | ',' | '.' | '!' | '?' | ';' | ':' | ')' | '）');
    let total_em: f64 = items.iter().map(|x| x.2 as f64).sum::<f64>().max(1000.0);
    let one_line_k = ((max_w as f64 - 32.0) / total_em).min(0.12);
    let mut scale_k = if one_line_k >= 0.056 {
        one_line_k
    } else {
        ((max_w as f64 - 32.0) / (total_em * 0.52)).min(0.12).max(0.045)
    };
    let mut lines: Vec<Vec<usize>> = Vec::new();
    for _attempt in 0..14 {
        lines.clear();
        let limit_w = (max_w as f64 - 32.0) / scale_k;
        let mut cur_line: Vec<usize> = Vec::new();
        let mut cur_w = 0.0;
        for (i, (ch, b_opt, adv, _, _, _)) in items.iter().enumerate() {
            let a = *adv as f64;
            // 折行预估与实际步进用同一对间距规则：同非空行首字不接前一字的 Kerning
            let kern_step = if cur_line.is_empty() {
                0.0
            } else {
                let prev_idx = *cur_line.last().unwrap();
                pair_kern_delta(kerning, Some((items[prev_idx].0, items[prev_idx].1.is_some())), (*ch, b_opt.is_some())) as f64
            };
            if !cur_line.is_empty() && cur_w + a + kern_step > limit_w && !is_closing_punct(*ch) {
                lines.push(std::mem::take(&mut cur_line));
                cur_w = 0.0;
            }
            // 换行后的首字不加前一个字（在上一行末尾）的 Kerning
            let add_w = if cur_line.is_empty() { a } else { a + kern_step };
            cur_line.push(i);
            cur_w += add_w;
        }
        if !cur_line.is_empty() { lines.push(cur_line); }
        if lines.len() <= 2 { break; }
        scale_k *= 0.86;
    }

    // 计算最长的实际行宽（像素），包含相邻字对的 Kerning 调整，保证画布右缘与实际排版末字一致贴合
    let line_px_w = |line: &Vec<usize>| -> f64 {
        let mut w_em = 0.0f64;
        for (pos, &idx) in line.iter().enumerate() {
            let (ch, bez, adv, _, _, _) = &items[idx];
            let prev = if pos == 0 {
                None
            } else {
                let pidx = line[pos - 1];
                Some((items[pidx].0, items[pidx].1.is_some()))
            };
            w_em += *adv as f64 + pair_kern_delta(kerning, prev, (*ch, bez.is_some())) as f64;
        }
        w_em * scale_k
    };
    let max_line_px = lines.iter().map(line_px_w).fold(0.0f64, f64::max);
    let w = (max_line_px + 32.0).ceil() as u32 + 2;
    let line_h = (1060.0 * scale_k).max(46.0);
    let h = (lines.len().max(1) as f64 * line_h + 16.0).ceil() as u32;

    let mut buf = RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]));

    for (li, line) in lines.iter().enumerate() {
        let base_y = 12.0 + li as f64 * line_h + 820.0 * scale_k;
        draw_hline(&mut buf, base_y.round() as i32, 12, w as i32 - 12, [0xD9, 0xE1, 0xDC]);
        let mut x_cursor: f64 = 16.0;
        let mut prev_glyph: Option<(char, bool)> = None;
        for &idx in line {
            let (ch, bez_opt, adv, ox, oy, sc) = &items[idx];
            let cur_glyph = (*ch, bez_opt.is_some());
            // 在当前字画出之前应用与前一个字对的 Kerning 步进调整（与 TTF GPOS valueRecord1.x_advance 效果一致）
            let kern = pair_kern_delta(kerning, prev_glyph, cur_glyph) as f64;
            x_cursor += kern * scale_k;
            if let Some(bez) = bez_opt {
                let user = core_font::apply_adjustment(bez, *adv, *sc, *ox, *oy);
                // 直接在局部方形小块光栅化再贴图，更快且无跨字叠影
                // 局部掩码宽高分离：基线下方留足 260 单位下伸空间（覆盖 g/y/p/q/j 下伸圈与逗号尾巴），不再在基线下 12 单位处切断
                let pw = (1000.0 * scale_k).ceil() as u32 + 16;
                let ph = (1150.0 * scale_k).ceil() as u32 + 16;
                let base_in_patch = ph as f64 - 260.0 * scale_k - 8.0;
                let local = map_elements(&user, &|p| Point::new(8.0 + p.x * scale_k, base_in_patch - p.y * scale_k));
                let mask = render_bez_mask(&local, Affine::IDENTITY, pw, ph);
                let dst_x = (x_cursor - 8.0).round() as i32;
                let dst_y = (base_y - base_in_patch).round() as i32;
                blit_mask(&mut buf, &mask, dst_x, dst_y, [0x1E, 0x2A, 0x32], 1.0);
            } else if *ch != ' ' {
                // 缺字参照提示也必须用固定 em 缩放 + 字体原生基线/原点，绝不按紧框高度拉伸：
                // 否则逗号句号的小墨点会被放大成汉字那么高。
                if let Some((rbez, _)) = ref_glyph_bez(*ch) {
                    let s_unit = scale_k * (1000.0 / ref_upem());
                    let local = map_elements(&rbez, &|pt| Point::new(x_cursor + pt.x * s_unit, base_y - pt.y * s_unit));
                    let mask = render_bez_mask(&local, Affine::IDENTITY, w, h);
                    overlay_mask(&mut buf, &mask, [0xB0, 0xBD, 0xB7], 0.9);
                }
            }
            x_cursor += *adv as f64 * scale_k;
            prev_glyph = Some(cur_glyph);
        }
    }

    (buf, missing)
}

/// 相邻两个字符对的 Kerning 步进增量（仅当左右两侧都是真实手写字形时生效；换行首字 prev=None 时为 0）。
fn pair_kern_delta(kerning: &std::collections::BTreeMap<(char, char), i16>, prev: Option<(char, bool)>, cur: (char, bool)) -> i16 {
    let Some((pc, prev_has)) = prev else { return 0 };
    if !prev_has || !cur.1 { return 0; }
    kerning.get(&(pc, cur.0)).copied().unwrap_or(0)
}

fn map_elements(src: &BezPath, f: &impl Fn(Point) -> Point) -> BezPath {
    let mut out = BezPath::new();
    for el in src.elements() {
        match *el {
            PathEl::MoveTo(p) => out.move_to(f(p)),
            PathEl::LineTo(p) => out.line_to(f(p)),
            PathEl::QuadTo(c, p) => out.quad_to(f(c), f(p)),
            PathEl::CurveTo(c1, c2, p) => out.curve_to(f(c1), f(c2), f(p)),
            PathEl::ClosePath => out.close_path(),
        }
    }
    out
}

/// 软件图标（1024×1024 PNG 内嵌进二进制，未打包成 .app 直接 cargo run 也能在界面里显示）。
pub fn app_icon_image() -> Arc<RenderImage> {
    static ICON: OnceLock<Arc<RenderImage>> = OnceLock::new();
    ICON.get_or_init(|| {
        let img = image::load_from_memory(include_bytes!("../../../assets/icon.png"))
            .expect("内嵌图标 PNG 有效").into_rgba8();
        rgba_to_render_image(img)
    }).clone()
}

/// 按提示字体取某字的轮廓与其 upem；本地字体缺该字时回退内置霞鹜文楷（与 PDF 逐字回退规则一致）。
pub fn prompt_font_glyph_for(data: Option<&core_template::PromptFontData>, ch: char) -> Option<(BezPath, f64)> {
    if let Some(d) = data {
        if let Ok(face) = ttf_parser::Face::parse(&d.bytes, d.index) {
            if let Some(gid) = face.glyph_index(ch).filter(|g| g.0 != 0) {
                let mut b = OutlineToBez::default();
                if face.outline_glyph(gid, &mut b).is_some() {
                    return Some((b.bez, face.units_per_em() as f64));
                }
            }
        }
    }
    ref_glyph_bez(ch).map(|(b, _)| (b, ref_upem()))
}

/// 校样稿纸的静态底图（纸白 + 浅青基线/腰线/字身参考框），与 render_hand_glyph_paper 坐标完全一致。
/// 把底图和笔迹墨层分开，落墨显影动画只需对墨层图片调透明度，不每帧重画光栅。
pub fn paper_guide_canvas(size: u32) -> RgbaImage {
    let mut buf = RgbaImage::from_pixel(size, size, Rgba([255, 255, 255, 255]));
    let k = (size as f64) * 0.80 / 1000.0;
    let tx = size as f64 / 2.0 - 500.0 * k;
    let ty = size as f64 * 0.82;
    let cyan_soft = [0xC9, 0xEE, 0xF1];
    let cyan_box = [0xE6, 0xF4, 0xF5];
    let cyan_base = [0x8F, 0xD6, 0xDE];
    let top_px = (size as f64 * 0.06) as i32;
    let bot_px = (size as f64 * 0.95) as i32;
    draw_vline(&mut buf, tx.round() as i32, top_px, bot_px, cyan_box);
    draw_vline(&mut buf, (tx + 1000.0 * k).round() as i32, top_px, bot_px, cyan_box);
    draw_vline(&mut buf, (size / 2) as i32, top_px, bot_px, cyan_soft);
    draw_hline(&mut buf, (ty - 400.0 * k).round() as i32, (size as f64 * 0.06) as i32, (size as f64 * 0.94) as i32, cyan_soft);
    draw_hline(&mut buf, ty.round() as i32, (size as f64 * 0.06) as i32, (size as f64 * 0.94) as i32, cyan_base);
    buf
}

/// 跟范字比一比：左边范字「山」、中间新写的字、右边范字「河」，排在同一条浅青基线上。
pub fn render_photo_comparison(preview_bez: &BezPath, adv: u16) -> RgbaImage {
    let k = 0.072; // 1000 字体单位 = 72px
    let h = 112u32;
    let base_y = 88.0f64;
    let pad = 18.0;
    let slot_ref = 1000.0 * k;
    let slot_mid = adv.max(120) as f64 * k;
    let gap = 14.0;
    let w = (pad * 2.0 + slot_ref * 2.0 + slot_mid + gap * 2.0).ceil() as u32;
    let mut buf = RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]));
    draw_hline(&mut buf, base_y.round() as i32, 8, w as i32 - 8, [0x9A, 0xD6, 0xDA]);

    let draw_ref = |buf: &mut RgbaImage, ch: char, slot_left: f64| {
        if let Some((rbez, _)) = ref_glyph_bez(ch) {
            let s = k * (1000.0 / ref_upem());
            let local = map_elements(&rbez, &|pt| Point::new(pt.x * s, base_y - pt.y * s));
            let bb = local.bounding_box();
            let shift = (slot_left + slot_ref / 2.0) - (bb.x0 + bb.x1) / 2.0;
            let centered = map_elements(&local, &|p| Point::new(p.x + shift, p.y));
            let mask = render_bez_mask(&centered, Affine::IDENTITY, w, h);
            blit_mask(buf, &mask, 0, 0, [0x7B, 0x8D, 0x85], 0.85);
        }
    };
    draw_ref(&mut buf, '山', pad);
    let mid_left = pad + slot_ref + gap;
    let mid_bez = map_elements(preview_bez, &|p| Point::new(mid_left + p.x * k, base_y - p.y * k));
    let mask = render_bez_mask(&mid_bez, Affine::IDENTITY, w, h);
    blit_mask(&mut buf, &mask, 0, 0, [0x1E, 0x2A, 0x32], 1.0);
    draw_ref(&mut buf, '河', mid_left + slot_mid + gap);
    buf
}
