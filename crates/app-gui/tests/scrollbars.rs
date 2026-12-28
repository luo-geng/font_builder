//! 滚动条回归测试：主题常驻显示 + 滚动条句柄与真实滚动容器绑定（有视口尺寸且内容溢出才会画滑块）。

use std::path::Path;

use app_gui::{Step, StudioApp};
use gpui_kit::base::Root;
use gpui_kit::component::scroll::{ScrollbarHandle, ScrollbarMode};
use gpui_kit::component::theme::Theme;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{App, AppContext, Entity, InputEvent, ScrollDelta, ScrollEvent, TestAppContext, Window, WindowHandle, point, px, size};

fn open_studio(cx: &mut TestAppContext, w: f32, h: f32) -> (WindowHandle<Root>, Entity<StudioApp>) {
    cx.update(|app| {
        gpui_kit::init(app);
        app_gui::theme::apply_theme(app);
    });
    let mut holder = None;
    let window = cx.open_window(size(px(w), px(h)), |window, cx| {
        let v = cx.new(|cx| StudioApp::new(window, cx));
        holder = Some(v.clone());
        Root::new(v, window, cx)
    });
    (window, holder.unwrap())
}

fn on_window(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
    let h: gpui_kit::AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap();
}

fn assert_overflowing<H: ScrollbarHandle>(handle: &H, label: &str) {
    let vp = handle.viewport_bounds().size;
    let content = handle.content_size();
    assert!(vp.width > px(0.) && vp.height > px(0.), "{label} 句柄未绑定到滚动容器（视口尺寸为 0）");
    assert!(content.height > vp.height, "{label} 应纵向溢出：content_h={:?} > vp_h={:?}", content.height, vp.height);
}

#[gpui_kit::test]
fn overflowing_areas_show_persistent_scrollbars_and_track_wheel(cx: &mut TestAppContext) {
    // 偏矮的测试窗口确保各左右栏稳定纵向溢出。
    let (handle, view) = open_studio(cx, 1060.0, 420.0);
    cx.update(|app| {
        assert_eq!(Theme::global(app).scrollbar_mode, ScrollbarMode::Always, "滚动条应为 Always 常驻模式");
    });
    let tmp = tempfile::tempdir().unwrap();
    let proj_dir = tmp.path().join("proj");

    // 1. 测「打开项目」多项目列表在条目多时必须溢出且滚轮能滚动（起名字页已收进顶栏，不再有 name_left_scroll）。
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.draw(app).clear(app);
        view.update(app, |this, cx| {
            this.recent_store_path = tmp.path().join("recent_projects.json");
            this.open_project_manager(cx);
            for i in 0..20u32 {
                let dir = tmp.path().join(format!("proj-{i}"));
                core_model::Project::create(&dir, format!("测试项目{i}"), "TestFont", "TestFont").unwrap();
                this.add_project_folders(vec![dir], cx);
            }
            this.pm_notice = None;
            cx.notify();
        });
        window.render_frame(app);
        window.draw(app).clear(app);
        assert_overflowing(&view.read(app).pm_list_scroll, "pm-list-scroll");
        let pm_before = view.read(app).pm_list_scroll.offset();
        let pm_bounds = view.read(app).pm_list_scroll.bounds();
        window.dispatch_event(
            ScrollEvent {
                position: pm_bounds.origin + point(pm_bounds.size.width / 2., px(40.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(-180.))),
                modifiers: window.modifiers(),
                ..Default::default()
            }
            .to_platform_input(),
            app,
        );
        window.render_frame(app);
        window.draw(app).clear(app);
        assert_ne!(view.read(app).pm_list_scroll.offset(), pm_before, "滚轮滚动后 pm_list_scroll 未移动");
        view.update(app, |this, cx| this.close_project_manager(cx));

        view.update(app, |this, cx| {
            this.save_dir = tmp.path().to_path_buf();
            this.create_project_at(&proj_dir, vec!['山', '河'], window, cx).unwrap();
            this.step = Step::Print;
        });
        window.render_frame(app);
        window.draw(app).clear(app);

        // 2. 印字帖页左右两栏 + 滚轮带动句柄
        assert_overflowing(&view.read(app).print_left_scroll, "print-left-scroll");
        assert_overflowing(&view.read(app).print_right_scroll, "print-right-scroll");
        let before = view.read(app).print_right_scroll.offset();
        let bounds = view.read(app).print_right_scroll.bounds();
        window.dispatch_event(
            ScrollEvent {
                position: bounds.origin + point(bounds.size.width / 2., px(40.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(-180.))),
                modifiers: window.modifiers(),
                ..Default::default()
            }
            .to_platform_input(),
            app,
        );
        window.render_frame(app);
        window.draw(app).clear(app);
        assert_ne!(view.read(app).print_right_scroll.offset(), before, "滚轮滚动后 print_right_scroll 未移动");

        // 3. 看字导出页字格网格（UniformList）与展开的英文间距列表面板
        view.update(app, |this, _| {
            for i in 0..20u32 {
                let a = char::from_u32('A' as u32 + i % 26).unwrap();
                let b = char::from_u32('a' as u32 + (i / 26 + i) % 26).unwrap();
                this.kerning.manual.insert(core_model::kerning_key(a, b), -30 - i as i16);
            }
            this.show_kerning_panel = true;
            this.step = Step::Library;
        });
        window.render_frame(app);
        window.draw(app).clear(app);
        assert_overflowing(&view.read(app).library_grid_scroll, "glyph-uniform-list");
        assert_overflowing(&view.read(app).kern_pair_scroll, "kern-pair-list");

        // 4. 提示字体选择弹层：填充确定性测试数据，避免依赖运行机器装了多少中文字体
        view.update(app, |this, cx| this.open_prompt_font_picker(window, cx));
        view.update(app, |this, _| {
            let picker = this.prompt_font_picker.as_mut().unwrap();
            picker.loading = false;
            picker.fonts = (0..40)
                .map(|i| core_template::LocalFontItem {
                    label: format!("测试字体 {i}"),
                    family: format!("TestFont {i}"),
                    path: Path::new("/dev/null").to_path_buf(),
                    index: 0,
                })
                .collect();
        });
        window.render_frame(app);
        window.draw(app).clear(app);
        let pfont_scroll = view.read(app).prompt_font_picker.as_ref().unwrap().scroll.clone();
        assert_overflowing(&pfont_scroll, "pfont-list");
    });
}
