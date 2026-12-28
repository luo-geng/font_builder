//! 预填充演示：不用纸笔也能直接体验四步界面（会自动演示一遍四个页面，之后可自由点击操作）。
//! 运行：`cargo run -p app-gui --example demo`

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use app_gui::render_img::decode_png_render_image;
use app_gui::studio::{PendingBatch, PendingPage};
use app_gui::{Step, StudioApp};
use core_model::{ConflictPolicy, Project};
use core_template::{PROMPT_FONT_TTF, generate_template_pdf, get_preset};
use core_vector::render_bez_mask;
use core_vision::test_support::wrap_rgb_pages_as_pdf;
use core_vision::{HayroRasterizer, PageOutcome, analyze_pdf_bytes, commit_pages};
use gpui_kit::{Bounds, Entity, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size};
use kurbo::{Affine, BezPath, PathEl, Point};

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

fn draw_ref_hand(canvas: &mut image::RgbImage, preset: &core_template::Preset, row: u16, col: u16, ch: char, seed: u64) {
    let face = ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).unwrap();
    let gid = face.glyph_index(ch).unwrap();
    let bb = face.glyph_bounding_box(gid).unwrap();
    let mut b = RefOut { b: BezPath::new() };
    face.outline_glyph(gid, &mut b);

    let (x0, y0, side) = preset.inner_crop_canon_px(row, col);
    let map = core_template::CellToEm::for_cell(preset, row, col);
    let s = (side as f64 / 1000.0) * 0.78;
    let jx = ((seed.wrapping_mul(17) % 11) as f64) - 5.0;
    let jy = ((seed.wrapping_mul(31) % 7) as f64) - 3.0;
    let gcx = (bb.x_min as f64 + bb.x_max as f64) / 2.0;
    let local = map_bez(&b.b, &|p| Point::new(side as f64 / 2.0 + jx + (p.x - gcx) * s, map.baseline_v_px + jy - p.y * s));
    let mask = render_bez_mask(&local, Affine::IDENTITY, side, side);
    for py in 0..side {
        for px in 0..side {
            if mask.get_pixel(px, py).0[0] > 0 {
                canvas.put_pixel(x0 + px, y0 + py, image::Rgb([24, 28, 34]));
            }
        }
    }
}

/// 准备演示项目：一部分字真实入库，完整的识别结果保留在待确认列表里供「收手迹」页展示。
fn prepare_demo() -> (Arc<Project>, PendingBatch) {
    let dir = std::env::temp_dir().join(format!("hfw_demo_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let project = Project::create(&dir, "阿林的日常手写", "Alin Daily Hand", "AlinDaily").unwrap();
    let preset = get_preset("pen_a4").unwrap();
    let chars: Vec<char> = "山河故人日月星辰春夏秋冬风雨花鸟山川河流上中下大小人手足心口目耳0123456789abcgyp".chars().collect();
    let batch = generate_template_pdf(&project, &preset, &chars, &dir.join("demo_sheet.pdf")).unwrap();

    let vector_bytes = std::fs::read(&batch.pdf_path).unwrap();
    let rendered = HayroRasterizer.render_pages(&vector_bytes, 300.0).unwrap();
    let map = project.load_template_map().unwrap();
    let mut img_pages = Vec::new();
    for p in rendered {
        let mut rgb = p.to_rgb_image();
        let grays = core_vision::decode_qr_texts(&image::imageops::grayscale(&rgb));
        let (_, pid) = grays.iter().find_map(|t| core_template::decode_qr_payload(t)).unwrap();
        let entry = &map[&pid];
        for c in &entry.cells {
            draw_ref_hand(&mut rgb, &preset, c.row, c.col, c.ch().unwrap(), c.codepoint as u64);
        }
        let (w, h) = (rgb.width(), rgb.height());
        img_pages.push((w, h, rgb.into_raw()));
    }
    let dpi = 2480.0f32 / (210.0f32 / 25.4);
    let scan_pdf = wrap_rgb_pages_as_pdf(&img_pages, dpi, "flate").unwrap();

    // 第一次分析提交前 24 格入库，让字库页立刻有手迹与候选
    let a1 = analyze_pdf_bytes(&scan_pdf, "演示扫描件.pdf", &project, 300.0).unwrap();
    let mut first_half = Vec::new();
    for o in a1.pages {
        if let PageOutcome::Ok(mut ok) = o {
            ok.cells.truncate(24);
            first_half.push(ok);
        }
    }
    commit_pages(&project, first_half, &core_model::sha256_hex(&scan_pdf), ConflictPolicy::KeepAsCandidate).unwrap();

    // 第二次完整分析结果放进待确认列表（包含已写过的字，正好演示冲突候选策略）
    let a2 = analyze_pdf_bytes(&scan_pdf, "演示扫描件.pdf", &project, 300.0).unwrap();
    let mut pages = Vec::new();
    for (idx, outcome) in a2.pages.into_iter().enumerate() {
        match outcome {
            PageOutcome::Ok(ok) => {
                let preview = decode_png_render_image(&ok.preview_png);
                let summary_text = format!("识别出 {} 个字格（其中已有部分字可留作新写法）", ok.cells.len());
                pages.push(PendingPage { pdf_page_index: idx, included: true, preview, ok: Some(ok), summary_text });
            }
            PageOutcome::Failed { pdf_page_index, message } => {
                pages.push(PendingPage { pdf_page_index, included: false, preview: None, ok: None, summary_text: message });
            }
        }
    }
    let pending = PendingBatch { source_name: a2.source_name, source_sha256: a2.source_sha256, pages };
    (Arc::new(project), pending)
}

fn main() {
    let (project, pending) = prepare_demo();
    let pending_slot = RefCell::new(Some(pending));
    let proj_for_view = project.clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            app_gui::theme::apply_theme(cx);

            let bounds = Bounds { origin: point(px(60.0), px(40.0)), size: size(px(1200.0), px(780.0)) };
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1060.0), px(680.0))),
                titlebar: Some(TitlebarOptions { title: Some("手写字体工坊 - 演示".into()), ..Default::default() }),
                ..Default::default()
            };

            let view_holder: Rc<RefCell<Option<Entity<StudioApp>>>> = Rc::new(RefCell::new(None));
            let vh = view_holder.clone();
            let holder = pending_slot.borrow_mut().take();

            let _handle = gpui_kit::open_window(options, cx, move |window, cx| {
                let v = cx.new(|cx| {
                    let mut s = StudioApp::new(window, cx);
                    s.name_zh.update(cx, |st, cx| st.set_value("阿林的日常手写", window, cx));
                    s.name_en.update(cx, |st, cx| st.set_value("Alin Daily Hand", window, cx));
                    s.set_chars_text("山河故人日月星辰春夏秋冬风雨花鸟山川河流上中下大小人手足心口目耳".to_string(), window, cx);
                    s
                });
                *vh.borrow_mut() = Some(v.clone());
                v
            }).detach();

            let executor = cx.background_executor().clone();
            let pending_holder = Rc::new(RefCell::new(holder));
            let view_holder_task = view_holder.clone();

            cx.spawn(async move |acx| {
                eprintln!("[demo] tour task started");
                while view_holder_task.borrow().is_none() {
                    executor.timer(Duration::from_millis(50)).await;
                }
                let view = view_holder_task.borrow().as_ref().unwrap().clone();
                eprintln!("[demo] view ready, waiting 4.5s");
                executor.timer(Duration::from_millis(4500)).await;
                eprintln!("[demo] switching to Print");
                let proj2 = proj_for_view.clone();
                view.update(acx, |s, cx| {
                    s.project = Some(proj2);
                    s.refresh_from_project();
                    s.step = Step::Print;
                    cx.notify();
                });
                acx.update(|app| app.refresh_windows());

                // t = 9s -> 收手迹（带待确认切片预览）
                executor.timer(Duration::from_millis(4500)).await;
                eprintln!("[demo] switching to Import");
                if let Some(p) = pending_holder.borrow_mut().take() {
                    view.update(acx, |s, cx| {
                        s.import_batches = vec![p];
                        s.step = Step::Import;
                        cx.notify();
                    });
                    acx.update(|app| app.refresh_windows());
                }

                // t = 13.5s -> 看字导出（选中「中」打开检查器）
                executor.timer(Duration::from_millis(4500)).await;
                eprintln!("[demo] switching to Library");
                view.update(acx, |s, cx| {
                    s.step = Step::Library;
                    s.selected_chars = ['中'].into_iter().collect();
                    s.pending_slider_sync = Some('中');
                    cx.notify();
                });
                acx.update(|app| app.refresh_windows());
            }).detach();
        });
}
