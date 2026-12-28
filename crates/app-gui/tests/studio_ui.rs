use std::time::Duration;

use app_gui::{Step, StudioApp};
use core_model::{Project, codepoint_key};
use core_template::{PROMPT_FONT_TTF, generate_template_pdf, get_preset};
use core_vector::render_bez_mask;
use core_vision::test_support::wrap_rgb_pages_as_pdf;
use core_vision::{HayroRasterizer};
use gpui_kit::base::Root;
use gpui_kit::test::{TestAppContextExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, TestAppContext, Window, WindowHandle, px, size};
use kurbo::{Affine, BezPath, PathEl, Point};

fn on_window(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
    let h: AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap();
}

fn open_studio(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<StudioApp>, tempfile::TempDir) {
    cx.update(|app| {
        gpui_kit::init(app);
        app_gui::theme::apply_theme(app);
    });
    let tmp = tempfile::tempdir().unwrap();
    let mut holder = None;
    let window = cx.open_window(size(px(1200.), px(780.)), |window, cx| {
        let v = cx.new(|cx| StudioApp::new(window, cx));
        holder = Some(v.clone());
        Root::new(v, window, cx)
    });
    (window, holder.unwrap(), tmp)
}

/// 把一张字帖 PDF 渲染成图并在格子内画上模拟笔迹，再封装成图像型扫描 PDF 存到磁盘。
fn make_fake_scan_pdf(vector_pdf: &std::path::Path, project: &Project, out_path: &std::path::Path, seed: u64) {
    let bytes = std::fs::read(vector_pdf).unwrap();
    let rendered = HayroRasterizer.render_pages(&bytes, 300.0).unwrap();
    let map = project.load_template_map().unwrap();
    let face = ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).unwrap();

    let mut pages = Vec::new();
    for p in rendered {
        let mut rgb = p.to_rgb_image();
        let qr_texts = core_vision::decode_qr_texts(&image::imageops::grayscale(&rgb));
        let (_, pid) = qr_texts.iter().find_map(|t| core_template::decode_qr_payload(t)).unwrap();
        let entry = &map[&pid];
        let preset = get_preset(&entry.preset_id).unwrap();

        for (ci, c) in entry.cells.iter().enumerate() {
            let ch = c.ch().unwrap();
            // 模拟其中一格未写，验证空白格跳过
            if ch == '空' { continue; }
            let (x0, y0, side) = preset.inner_crop_canon_px(c.row, c.col);
            let c2e = core_template::CellToEm::for_cell(&preset, c.row, c.col);
            let gid = face.glyph_index(ch).unwrap();
            let bb = face.glyph_bounding_box(gid).unwrap();
            let mut bez = BezPath::new();
            struct B { b: BezPath }
            impl ttf_parser::OutlineBuilder for B {
                fn move_to(&mut self, x: f32, y: f32) { self.b.move_to((x as f64, y as f64)); }
                fn line_to(&mut self, x: f32, y: f32) { self.b.line_to((x as f64, y as f64)); }
                fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) { self.b.quad_to((x1 as f64, y1 as f64), (x as f64, y as f64)); }
                fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
                    self.b.curve_to((x1 as f64, y1 as f64), (x2 as f64, y2 as f64), (x as f64, y as f64));
                }
                fn close(&mut self) { self.b.close_path(); }
            }
            let mut b = B { b: BezPath::new() };
            face.outline_glyph(gid, &mut b);
            let k = (side as f64 / 1000.0) * 0.78;
            let gcx = (bb.x_min as f64 + bb.x_max as f64) / 2.0;
            // 为第二次书写制造细微高度差异（验证保留不同候选）
            let jitter_y = ((seed + ci as u64) % 7) as f64 - 3.0;
            let f = |pt: Point| Point::new(side as f64 / 2.0 + (pt.x - gcx) * k, c2e.baseline_v_px + jitter_y - pt.y * k);
            for el in b.b.elements() {
                match *el {
                    PathEl::MoveTo(pt) => bez.move_to(f(pt)),
                    PathEl::LineTo(pt) => bez.line_to(f(pt)),
                    PathEl::QuadTo(c, pt) => bez.quad_to(f(c), f(pt)),
                    PathEl::CurveTo(c1, c2, pt) => bez.curve_to(f(c1), f(c2), f(pt)),
                    PathEl::ClosePath => bez.close_path(),
                }
            }
            let mask = render_bez_mask(&bez, Affine::IDENTITY, side, side);
            for py in 0..side {
                for px in 0..side {
                    if mask.get_pixel(px, py).0[0] > 0 {
                        rgb.put_pixel(x0 + px, y0 + py, image::Rgb([24, 28, 34]));
                    }
                }
            }
        }
        let w = rgb.width(); let h = rgb.height();
        pages.push((w, h, rgb.into_raw()));
    }
    let dpi = (2480.0f32) / (210.0f32 / 25.4);
    let pdf = wrap_rgb_pages_as_pdf(&pages, dpi, "flate").unwrap();
    std::fs::write(out_path, pdf).unwrap();
}


#[gpui_kit::test]
async fn end_to_end_project_print_import_conflict_and_export(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_studio(cx);
    let custom_root = tmp.path().join("自定义项目保存位置");

    // 1) 用户在起始页指定了保存位置后新建项目：必须建在指定目录下，绝不写到真实 ~/手写字体工坊
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, _| {
            this.save_dir = custom_root.clone();
            this.recent_store_path = tmp.path().join("recent_projects.json");
        });
        window.render_frame(app);
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        window.click("btn-create-small", app);
        window.render_frame(app);
    });
    cx.update(|app| {
        assert_eq!(view.read(app).step, Step::Print, "点创建后应跳到印字帖步骤");
        let proj = view.read(app).project.clone().expect("点创建后应有打开的项目");
        assert!(proj.root.starts_with(&custom_root), "项目应建在用户选择的目录下: {:?}", proj.root);
        assert!(proj.root.join("project.json").exists(), "project.json 应在自选目录下生成");
    });

    // 2) 在刚创建的自选位置项目里设置固定测试字集，点击「生成字帖 PDF」并等待后台完成
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.set_chars_text("中口oO，,.gy空".to_string(), window, cx);
            this.generate_sheet_from_input(cx);
        });
    });

    let handle_any: AnyWindowHandle = handle.into();
    cx.wait_for(handle_any, Duration::from_secs(30), |_w, app| {
        !view.read(app).busy && view.read(app).last_exported_pdf.is_some()
    }).await;

    let pdf_path = view.read_with(cx, |this, _| this.last_exported_pdf.clone().unwrap());
    assert!(pdf_path.exists());

    // 3) 制造一张模拟扫描 PDF 并交给 start_import_paths（与拖放/文件选择共用入口）
    let proj_arc = view.read_with(cx, |this, _| this.project.clone().unwrap());
    let scan_pdf = tmp.path().join("scan_fake_1.pdf");
    make_fake_scan_pdf(&pdf_path, &proj_arc, &scan_pdf, 1);

    view.update(cx, |this, cx| this.start_import_paths(vec![scan_pdf.clone()], cx));
    cx.wait_for(handle_any, Duration::from_secs(40), |_w, app| {
        !view.read(app).busy && !view.read(app).import_batches.is_empty()
    }).await;

    cx.update(|app| {
        let b = &view.read(app).import_batches[0];
        assert!(b.pages.iter().any(|p| p.ok.is_some()), "至少一页应识别成功：{:?}", b.pages.iter().map(|p| &p.summary_text).collect::<Vec<_>>());
        assert!(view.read(app).glyphs.is_empty(), "用户确认前不得提前写库");
    });

    // 4) 在「收手迹」页面点击「收进字库」按钮（导入页默认策略 KeepAsCandidate）
    view.update(cx, |this, _| { this.step = Step::Import; });
    on_window(&handle, cx, |window, app| {
        window.click("btn-commit-import", app);
    });

    cx.wait_for(handle_any, Duration::from_secs(40), |_w, app| {
        !view.read(app).busy && view.read(app).step == Step::Library && view.read(app).glyphs.len() >= 10
    }).await;

    cx.update(|app| {
        let g = &view.read(app).glyphs;
        assert!(g.contains_key(&codepoint_key('中')));
        assert!(g.contains_key(&codepoint_key('o')));
        assert!(g.contains_key(&codepoint_key('，')) && g.contains_key(&codepoint_key(',')));
        assert!(!g.contains_key(&codepoint_key('空')), "故意留空的格子不应入库");
    });

    // 5) 第二张有重复「中」的补字 PDF -> 默认保留为候选
    let patch_chars = ['中', '，', '!'];
    let sheet2 = generate_template_pdf(&proj_arc, &get_preset("patch_a4").unwrap(), &patch_chars, &tmp.path().join("sheet2.pdf")).unwrap();
    let scan2 = tmp.path().join("scan_fake_2.pdf");
    make_fake_scan_pdf(&sheet2.pdf_path, &proj_arc, &scan2, 22);
    view.update(cx, |this, cx| this.start_import_paths(vec![scan2], cx));
    cx.wait_for(handle_any, Duration::from_secs(40), |_w, app| {
        !view.read(app).busy && !view.read(app).import_batches.is_empty()
    }).await;
    view.update(cx, |this, cx| this.commit_import(cx));
    cx.wait_for(handle_any, Duration::from_secs(40), |_w, app| {
        !view.read(app).busy && view.read(app).import_batches.is_empty() && view.read(app).step == Step::Library
    }).await;

    let zh_cands = view.read_with(cx, |this, _| this.glyphs[&codepoint_key('中')].clone());
    assert_eq!(zh_cands.candidates.len(), 2, "重复字默认应保留为第 2 次候选");

    // 选中「中」并点击「第 2 次」按钮切换选用候选
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| this.select_char('中', window, cx));
        window.render_frame(app);
        window.click("cand-btn-1", app);
    });
    cx.update(|app| {
        let g = view.read(app).glyphs[&codepoint_key('中')].clone();
        assert_eq!(g.active_id, zh_cands.candidates[1].id, "点第 2 次后 active_id 应切到第二个候选");
    });

    // 6) 导出 TTF 并解析验证
    let out_ttf = tmp.path().join("exported_ui.ttf");
    view.update(cx, |this, cx| this.export_ttf_to(out_ttf.clone(), cx));
    cx.wait_for(handle_any, Duration::from_secs(30), |_w, app| {
        !view.read(app).busy && view.read(app).last_exported_font.is_some()
    }).await;
    assert!(out_ttf.exists());
    let ttf_bytes = std::fs::read(&out_ttf).unwrap();
    let face = ttf_parser::Face::parse(&ttf_bytes, 0).unwrap();
    assert!(face.glyph_index('中').is_some());
    assert!(face.glyph_index('，').is_some());
    assert!(face.glyph_index(',').is_some());

    // 7) 外部单张照片导入：打开校样面板自动预填字符，点「收进字库」入库（非 OCR）
    let img_path = tmp.path().join("hand_cat.png");
    make_glyph_png('猫', &img_path);
    view.update(cx, |this, cx| this.start_photo_sheet_from_file(img_path, Some('猫'), cx));
    cx.wait_for(handle_any, Duration::from_secs(30), |w, app| {
        w.render_frame(app);
        view.read(app).photo_sheet.is_some()
    }).await;
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-photo-commit", app);
    });
    cx.wait_for(handle_any, Duration::from_secs(30), |_w, app| {
        !view.read(app).busy && view.read(app).glyphs.contains_key(&codepoint_key('猫'))
    }).await;
    cx.update(|app| {
        assert_eq!(view.read(app).single_selected_char(), Some('猫'));
        assert!(view.read(app).photo_sheet.is_none(), "收进字库后校样面板应关闭");
    });

}

fn make_glyph_png(ch: char, path: &std::path::Path) {
    let face = ttf_parser::Face::parse(PROMPT_FONT_TTF, 0).unwrap();
    let gid = face.glyph_index(ch).unwrap();
    let bb = face.glyph_bounding_box(gid).unwrap();
    struct B { b: BezPath }
    impl ttf_parser::OutlineBuilder for B {
        fn move_to(&mut self, x: f32, y: f32) { self.b.move_to((x as f64, y as f64)); }
        fn line_to(&mut self, x: f32, y: f32) { self.b.line_to((x as f64, y as f64)); }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) { self.b.quad_to((x1 as f64, y1 as f64), (x as f64, y as f64)); }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            self.b.curve_to((x1 as f64, y1 as f64), (x2 as f64, y2 as f64), (x as f64, y as f64));
        }
        fn close(&mut self) { self.b.close_path(); }
    }
    let mut b = B { b: BezPath::new() };
    face.outline_glyph(gid, &mut b);
    let scale = 220.0 / (bb.y_max - bb.y_min) as f64;
    let aff = Affine::new([scale, 0.0, 0.0, -scale, 30.0 - bb.x_min as f64 * scale, 250.0 + bb.y_min as f64 * scale]);
    let mask = render_bez_mask(&b.b, aff, 280, 280);
    let mut img = image::RgbImage::from_pixel(280, 280, image::Rgb([250, 250, 248]));
    for (i, px) in mask.pixels().enumerate() {
        if px.0[0] > 0 {
            img.put_pixel(i as u32 % 280, i as u32 / 280, image::Rgb([25, 25, 25]));
        }
    }
    img.save(path).unwrap();
}
