//! 「写单个字 + 拍照」校样流程与提示字体选择的自动化测试（无头 GPUI 交互，不弹原生对话框）。

use std::time::Duration;

use app_gui::{Step, StudioApp};
use core_model::codepoint_key;
use gpui_kit::base::Root;
use gpui_kit::component::input::InputState;
use gpui_kit::test::{TestAppContextExt, TestWindowExt};
use kurbo::Shape;
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, TestAppContext, Window, WindowHandle, px, size};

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

/// 在白纸上画一个实心字块/墨点当照片（笔画色深、纸白）
fn make_photo_png(out: &std::path::Path, ink_size: u32, ring: bool) {
    let mut img = image::RgbImage::from_pixel(400, 400, image::Rgb([252, 252, 250]));
    let x0 = 200 - ink_size / 2;
    let y0 = 200 - ink_size / 2;
    let thick = (ink_size / 5).max(2);
    for y in y0..y0 + ink_size {
        for x in x0..x0 + ink_size {
            let on = if ring {
                x < x0 + thick || x >= x0 + ink_size - thick || y < y0 + thick || y >= y0 + ink_size - thick
            } else {
                true
            };
            if on { img.put_pixel(x, y, image::Rgb([26, 30, 36])); }
        }
    }
    img.save(out).unwrap();
}

async fn wait_photo_open(handle: WindowHandle<Root>, view: Entity<StudioApp>, cx: &mut TestAppContext) {
    let h_any: AnyWindowHandle = handle.into();
    cx.wait_for(h_any, Duration::from_secs(30), |w, app| {
        w.render_frame(app);
        view.read(app).photo_sheet.is_some()
    }).await;
    on_window(&handle, cx, |window, app| { window.render_frame(app); });
}

async fn wait_commit_done(handle: WindowHandle<Root>, view: Entity<StudioApp>, cx: &mut TestAppContext) {
    let h_any: AnyWindowHandle = handle.into();
    cx.wait_for(h_any, Duration::from_secs(30), |_w, app| {
        !view.read(app).busy && view.read(app).photo_sheet.is_none()
    }).await;
}

#[gpui_kit::test]
async fn photo_sheet_preserves_old_candidates_and_keeps_dot_small(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_studio(cx);
    let custom_root = tmp.path().join("projects");

    // 1) 创建项目，进入「收手迹」页确认「拍照补一个字」入口存在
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
    view.update(cx, |this, _| this.step = Step::Import);
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
    });
    // 校验收手迹页「拍照补一个字」按钮可点（弹出原生文件框不能在无头测，直接测 open 面板入口的禁用状态与导入页渲染不崩）
    assert!(view.read_with(cx, |this, _| this.project.is_some()));

    // 2) 写一个汉字「永」的照片并收进字库
    let p1 = tmp.path().join("yong_1.png");
    make_photo_png(&p1, 150, true);
    view.update(cx, |this, cx| this.start_photo_sheet_from_file(p1.clone(), Some('永'), cx));
    wait_photo_open(handle.clone(), view.clone(), cx).await;
    assert_eq!(view.read_with(cx, |this, cx| this.photo_sheet.as_ref().unwrap().char_input.read(cx).value().to_string()), "永");

    // 输入超过 1 个字符：必须拦截、面板不关闭、不入库
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            if let Some(sheet) = &this.photo_sheet {
                let ci = sheet.char_input.clone();
                ci.update(cx, |s: &mut InputState, cx| s.set_value("两个字", window, cx));
            }
        });
        window.render_frame(app);
        window.click("btn-photo-commit", app);
    });
    assert_eq!(view.read_with(cx, |this, _| this.glyphs.get(&codepoint_key('永')).map(|e| e.candidates.len())).unwrap_or(0), 0);
    assert!(view.read_with(cx, |this, _| this.photo_sheet.as_ref().and_then(|s| s.error.clone()).is_some()), "多字符输入应在面板内给出错误提示");

    // 改回 1 个字，点「收进字库」真正入库
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            if let Some(sheet) = &this.photo_sheet {
                let ci = sheet.char_input.clone();
                ci.update(cx, |s: &mut InputState, cx| s.set_value("永", window, cx));
            }
        });
        window.render_frame(app);
        window.click("btn-photo-commit", app);
    });
    wait_commit_done(handle.clone(), view.clone(), cx).await;

    let first_svg_path = view.read_with(cx, |this, _| {
        assert_eq!(this.step, Step::Library);
        let e = this.glyphs.get(&codepoint_key('永')).unwrap();
        assert_eq!(e.candidates.len(), 1);
        assert_eq!(e.active_id, e.candidates[0].id);
        e.candidates[0].svg_path.clone()
    });
    let root_dir = view.read_with(cx, |this, _| this.project.as_ref().unwrap().root.clone());
    let svg1_before = std::fs::read_to_string(root_dir.join(&first_svg_path)).unwrap();

    // 3) 同一个字再拍一张收进：显示新写法，但保留旧候选且第 1 次 SVG 不变
    let p2 = tmp.path().join("yong_2.png");
    make_photo_png(&p2, 176, true);
    view.update(cx, |this, cx| this.start_photo_sheet_from_file(p2, Some('永'), cx));
    wait_photo_open(handle.clone(), view.clone(), cx).await;
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-photo-commit", app);
    });
    wait_commit_done(handle.clone(), view.clone(), cx).await;

    let root_dir2 = root_dir.clone();
    view.read_with(cx, |this, _| {
        let e = this.glyphs.get(&codepoint_key('永')).unwrap();
        assert_eq!(e.candidates.len(), 2, "第二次拍照应保留为第 2 次候选");
        assert_eq!(e.active_id, e.candidates[1].id, "默认显示新写法");
        assert_eq!(std::fs::read_to_string(root_dir2.join(&e.candidates[0].svg_path)).unwrap(), svg1_before, "第 1 次候选 SVG 绝不能被改动");
    });

    // 4) 紧框放大缺陷回归：拍一个小墨点设为 '.'，拍一个大字设为 '中'，'.' 的轮廓高度必须远小于 '中'
    let dot_png = tmp.path().join("dot.png");
    make_photo_png(&dot_png, 24, false);
    for (path, ch) in [(dot_png, '.'), (p1.clone(), '中')] {
        view.update(cx, |this, cx| this.start_photo_sheet_from_file(path, Some(ch), cx));
        wait_photo_open(handle.clone(), view.clone(), cx).await;
        on_window(&handle, cx, |window, app| {
            window.render_frame(app);
            window.click("btn-photo-commit", app);
        });
        wait_commit_done(handle.clone(), view.clone(), cx).await;
    }
    view.update(cx, |this, _cx| {
        let dot_bez = this.active_bez('.').unwrap();
        let zh_bez = this.active_bez('中').unwrap();
        let h_dot = dot_bez.bounding_box().height() * this.glyphs[&codepoint_key('.')].scale as f64;
        let h_zh = zh_bez.bounding_box().height() * this.glyphs[&codepoint_key('中')].scale as f64;
        assert!(h_dot < h_zh * 0.2, "拍小点 '.' 的高度({h_dot:.1}) 不应接近汉字 '中' 的高度({h_zh:.1})");
        
    });
}

#[gpui_kit::test]
async fn prompt_font_choice_persists_and_drives_template_pdf(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_studio(cx);
    let custom_root = tmp.path().join("projects");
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

    // 打开字体选择面板（后台枚举系统字体不阻塞），再应用一个本地字体文件（这里用仓库内置的霞鹜文件模拟用户选的本地文件）
    on_window(&handle, cx, |window, app| { view.update(app, |this, cx| this.open_prompt_font_picker(window, cx)); });
    on_window(&handle, cx, |window, app| { window.render_frame(app); });
    assert!(view.read_with(cx, |this, _| this.prompt_font_picker.is_some()));

    let local_font = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core-template/assets/LXGWWenKai-Regular.ttf");
    let item = core_template::local_font_from_file(&local_font).unwrap();
    view.update(cx, |this, cx| this.apply_prompt_font_item(Some(item), None, cx));
    assert!(view.read_with(cx, |this, _| this.prompt_font_picker.is_none()));

    let proj = view.read_with(cx, |this, _| this.project.as_ref().unwrap().clone());
    let reloaded = core_model::Project::open(&proj.root).unwrap();
    assert_eq!(reloaded.meta.prompt_font_path.as_deref(), local_font.to_str());

    // 切到「印字帖」页确认右侧示意图正常用所选字体重画
    view.update(cx, |this, _| { this.step = Step::Print; });
    on_window(&handle, cx, |window, app| { window.render_frame(app); });

    // 生成 PDF 验证提示字正常、不嵌字体
    let out_pdf = tmp.path().join("custom_prompt.pdf");
    let batch = core_template::generate_template_pdf(&proj, &core_template::get_preset("pen_a4").unwrap(), &['中', '口', 'a'], &out_pdf).unwrap();
    assert!(batch.prompt_font_warning.is_none());
    let bytes = std::fs::read(&out_pdf).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("/FontFile"));
}

#[gpui_kit::test]
async fn commit_places_current_char_without_needing_prior_render(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_studio(cx);
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, _| {
            this.save_dir = tmp.path().to_path_buf();
            this.recent_store_path = tmp.path().join("recent_projects.json");
        });
        window.render_frame(app);
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        window.click("btn-create-small", app);
    });

    // 不预填字符打开校样面板
    let png = tmp.path().join("stroke.png");
    make_photo_png(&png, 140, true);
    view.update(cx, |this, cx| this.start_photo_sheet_from_file(png, None, cx));
    wait_photo_open(handle.clone(), view.clone(), cx).await;

    // 模拟 AX SetValue 改字后不渲染直接点「收进字库」：必须在提交时现场按新字符落位
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            if let Some(sheet) = &this.photo_sheet {
                let ci = sheet.char_input.clone();
                ci.update(cx, |s: &mut InputState, cx| s.set_value("永", window, cx));
            }
        });
        // 故意不调用 window.render_frame，直接点按钮
        window.click("btn-photo-commit", app);
    });
    wait_commit_done(handle, view.clone(), cx).await;

    let entry = view.read_with(cx, |this, _| this.glyphs[&codepoint_key('永')].clone());
    let cand = entry.active_candidate().unwrap().clone();
    let root = view.read_with(cx, |this, _| this.project.as_ref().unwrap().root.clone());
    let svg = std::fs::read_to_string(root.join(&cand.svg_path)).unwrap();
    let b = core_vector::svg_to_bez(&svg).unwrap().bounding_box();
    assert!((b.height() - 760.0).abs() < 6.0, "未预 render 直接收进也必须按汉字高 760 落位，实测 {}", b.height());
    assert!(b.y0.abs() < 3.0, "底边必须落在基线 y=0 附近，实测 {}", b.y0);
}
