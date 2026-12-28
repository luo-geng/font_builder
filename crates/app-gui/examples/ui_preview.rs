//! 开发期界面预览工具（供截图审查各页面状态，不进正式二进制、不写用户文档目录）。
//! 用法：`HFS_PREVIEW_STEP=print cargo run -p app-gui --example ui_preview`
//! `HFS_PREVIEW_STEP` 可选：`name_new` / `name_open` / `name_from_open` / `print` / `print_added` / `library`。

use std::sync::Arc;

use app_gui::{Step, StudioApp, starter_chars};
use core_model::{ConflictPolicy, Project};
use core_template::{PROMPT_FONT_TTF, generate_template_pdf, get_preset, hanzi_simp_common, hanzi_trad_common, ascii_alnum_set};
use core_vector::render_bez_mask;
use core_vision::test_support::wrap_rgb_pages_as_pdf;
use core_vision::{HayroRasterizer, PageOutcome, analyze_pdf_bytes, commit_pages};
use gpui_kit::{Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size};
use kurbo::{Affine, BezPath, PathEl, Point};

struct RefOut { b: BezPath }
impl ttf_parser::OutlineBuilder for RefOut {
    fn move_to(&mut self, x: f32, y: f32) { self.b.move_to((x as f64, y as f64)); }
    fn line_to(&mut self, x: f32, y: f32) { self.b.line_to((x as f64, y as f64)); }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) { self.b.quad_to((x1 as f64, y1 as f64), (x as f64, y as f64)); }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.b.curve_to((x1 as f64, y1 as f64), (x2 as f64, y2 as f64), (x as f64, y as f64));
    }
    fn close(&mut self) { self.b.close_path(); }
}

fn map_bez(src: &BezPath, f: &impl Fn(Point) -> Point) -> BezPath {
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

fn draw_ref_hand(canvas: &mut image::RgbImage, preset: &core_template::Preset, row: u16, col: u16, ch: char, seed: u64) {
    let face = ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).unwrap();
    let gid = face.glyph_index(ch).unwrap();
    let bb = face.glyph_bounding_box(gid).unwrap();
    let mut b = RefOut { b: BezPath::new() };
    face.outline_glyph(gid, &mut b);
    let (x0, y0, side) = preset.inner_crop_canon_px(row, col);
    let map = core_template::CellToEm::for_cell(preset, row, col);
    let s = (side as f64 / 1000.0) * 0.78;
    let jy = ((seed.wrapping_mul(31) % 7) as f64) - 3.0;
    let gcx = (bb.x_min as f64 + bb.x_max as f64) / 2.0;
    let local = map_bez(&b.b, &|p| Point::new(side as f64 / 2.0 + (p.x - gcx) * s, map.baseline_v_px + jy - p.y * s));
    let mask = render_bez_mask(&local, Affine::IDENTITY, side, side);
    for py in 0..side {
        for px in 0..side {
            if mask.get_pixel(px, py).0[0] > 0 {
                canvas.put_pixel(x0 + px, y0 + py, image::Rgb([24, 28, 34]));
            }
        }
    }
}

fn prepare_demo_project() -> Arc<Project> {
    let dir = std::env::temp_dir().join("hfw_ui_preview_demo_v1");
    let proj_file = dir.join("project.json");
    if proj_file.exists() {
        return Arc::new(Project::open(&dir).unwrap());
    }
    std::fs::create_dir_all(&dir).unwrap();
    let project = Project::create(&dir, "阿林的手写（简繁）", "Alin Handwriting", "AlinHand").unwrap();
    let preset = get_preset("pen_a4").unwrap();
    // 简繁混排字帖：验证提示字与模拟手迹在浅灰虚线格里的真实表现
    let chars: Vec<char> = "山河故人日月星辰春夏秋冬風雨花鸟國學體愛聽說話中文字體設計大小多少上下一二三十的人口手足心門車馬龍見聞書寫字帖簡體繁體0123456789abcgypTof"
        .chars().collect();
    let batch = generate_template_pdf(&project, &preset, &chars, &dir.join("demo_sheet.pdf")).unwrap();
    eprintln!("[ui_preview] 演示字帖 PDF: {}", batch.pdf_path.display());

    let vector_bytes = std::fs::read(&batch.pdf_path).unwrap();
    let rendered = HayroRasterizer.render_pages(&vector_bytes, 300.0).unwrap();
    let map = project.load_template_map().unwrap();
    let mut img_pages = Vec::new();
    for p in rendered {
        let mut rgb = p.to_rgb_image();
        let grays = core_vision::decode_qr_texts(&image::imageops::grayscale(&rgb));
        let (_, pid) = grays.iter().find_map(|t| core_template::decode_qr_payload(t)).unwrap();
        let entry = &map[&pid];
        for (ci, c) in entry.cells.iter().enumerate() {
            // 前 48 格画模拟手迹，后面留白看缺字格效果
            if ci < 48 {
                draw_ref_hand(&mut rgb, &preset, c.row, c.col, c.ch().unwrap(), c.codepoint as u64);
            }
        }
        let (w, h) = (rgb.width(), rgb.height());
        img_pages.push((w, h, rgb.into_raw()));
    }
    let dpi = 2480.0f32 / (210.0f32 / 25.4);
    let scan_pdf = wrap_rgb_pages_as_pdf(&img_pages, dpi, "flate").unwrap();
    let analysis = analyze_pdf_bytes(&scan_pdf, "预览模拟扫描.pdf", &project, 300.0).unwrap();
    let oks: Vec<_> = analysis.pages.into_iter().filter_map(|o| match o {
        PageOutcome::Ok(ok) => Some(ok), _ => None,
    }).collect();
    commit_pages(&project, oks, &core_model::sha256_hex(&scan_pdf), ConflictPolicy::KeepAsCandidate).unwrap();
    // 再额外生成一份 600 字的字帖 PDF 登记进 template_map（不导入笔迹），模拟「已印过 600+ 格字帖」的老项目
    let extra: Vec<char> = hanzi_simp_common().into_iter().take(600).collect();
    let _ = generate_template_pdf(&project, &preset, &extra, &dir.join("sheet600.pdf")).unwrap();
    Arc::new(project)
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "print".into());
    let project = prepare_demo_project();
    let dir = project.root.clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            app_gui::theme::apply_theme(cx);
            app_gui::setup_quit_behavior(cx);
            cx.activate(true);

            let ww: f32 = std::env::var("HFS_PREVIEW_W").ok().and_then(|s| s.parse().ok()).unwrap_or(1200.0);
            let wh: f32 = std::env::var("HFS_PREVIEW_H").ok().and_then(|s| s.parse().ok()).unwrap_or(780.0);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(60.0), px(40.0)),
                    size: size(px(ww), px(wh)),
                })),
                window_min_size: Some(size(px(1060.0), px(680.0))),
                titlebar: Some(TitlebarOptions { title: Some("手写字体工坊 - 界面预览".into()), ..Default::default() }),
                ..Default::default()
            };

            let _keep = project;
            gpui_kit::open_window(options, cx, move |window, app| {
                window.activate_window();
                app.new(|cx| {
                    let mut s = StudioApp::new(window, cx);
                    match mode.as_str() {
                        "name_new" => { s.step = Step::Print; }
                        "name_open" => {
                            s.open_project_at(&dir, cx).unwrap();
                            s.step = Step::Print;
                        }
                        "name_from_open" => {
                            s.open_project_at(&dir, cx).unwrap();
                            s.open_new_project_form(cx);
                        }
                        "print" => {
                            s.open_project_at(&dir, cx).unwrap();
                            let starter: String = starter_chars().into_iter().collect();
                            s.set_chars_text(starter, window, cx);
                            s.step = Step::Print;
                        }
                        "print_added" => {
                            s.open_project_at(&dir, cx).unwrap();
                            s.set_chars_text(String::new(), window, cx);
                            s.append_new_chars(&hanzi_simp_common(), 100, window, cx);
                            s.append_new_chars(&hanzi_trad_common(), 100, window, cx);
                            s.append_new_chars(&ascii_alnum_set(), 62, window, cx);
                            s.step = Step::Print;
                        }
                        "library" => {
                            s.open_project_at(&dir, cx).unwrap();
                            s.step = Step::Library;
                            s.select_char('國', window, cx);
                        }
                        _ => {}
                    }
                    s.set_status("演示预览（所有数据在临时目录）", false, cx);
                    s
                })
            }).detach_and_log_err(cx);
        });
}
