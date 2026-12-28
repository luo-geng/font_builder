//! 回归测试：进入「印字帖」字框不再为空/串旧项目字，各页操作引导与空态一键按钮可用。

use std::path::{Path, PathBuf};

use app_gui::{Step, StudioApp};
use core_model::{ConflictPolicy, ImportItem, Project};
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{App, AppContext, Entity, TestAppContext, Window, WindowHandle, px, size};

fn open_studio(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<StudioApp>, tempfile::TempDir) {
    cx.update(|app| {
        gpui_kit::init(app);
        app_gui::theme::apply_theme(app);
    });
    let tmp = tempfile::tempdir().unwrap();
    let mut holder = None;
    let window = cx.open_window(size(px(1200.0), px(780.0)), |window, cx| {
        let v = cx.new(|cx| StudioApp::new(window, cx));
        holder = Some(v.clone());
        Root::new(v, window, cx)
    });
    (window, holder.unwrap(), tmp)
}

fn on_window(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
    let h: gpui_kit::AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap();
}

fn seed_project(dir: &Path, zh: &str, written: &str) -> PathBuf {
    let p = Project::create(dir, zh, "Guide Test", "GuideTest").unwrap();
    if !written.is_empty() {
        let items: Vec<ImportItem> = written.chars().map(|ch| ImportItem {
            ch,
            svg: "<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M10 10 L50 10 L50 50 Z\"/></svg>".into(),
            source_pdf_sha256: "gsha".into(), page_id: format!("G-{}", ch as u32), preset_id: "pen_a4".into(),
            default_advance: 1000,
        }).collect();
        p.merge_glyphs(items, ConflictPolicy::KeepAsCandidate).unwrap();
    }
    dir.to_path_buf()
}

#[gpui_kit::test]
fn print_input_defaults_empty_on_start_create_open_and_keeps_user_text(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_studio(cx);
    let dir_a = seed_project(&tmp.path().join("pa"), "项目甲", "AB的");
    let dir_b = seed_project(&tmp.path().join("pb"), "项目乙", "C");

    // 应用刚启动默认框就是空的
    assert_eq!(view.read_with(cx, |this, app| this.current_chars(app)), Vec::<char>::new());

    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        view.update(app, |this, _cx| {
            this.save_dir = tmp.path().join("projects");
            this.recent_store_path = tmp.path().join("recent.json");
        });
        window.render_frame(app);
        window.draw(app).clear(app);

        // 界面新建项目：默认也不往「要手写的字」塞 362 字
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        window.click("btn-create-small", app);
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, app| this.current_chars(app)), Vec::<char>::new(), "新建项目后字框应默认为空");
        assert_eq!(view.read_with(app, |this, _| this.step), Step::Print);
    });

    on_window(&handle, cx, |window, app| {
        // 打开已有项目：默认留空，不自动塞建议字、也不残留上一个项目的自定义字
        view.update(app, |this, cx| this.open_project_at(&dir_a, cx).unwrap());
        window.render_frame(app);
        window.draw(app).clear(app);
        assert_eq!(view.read_with(app, |this, app| this.current_chars(app)), Vec::<char>::new(), "打开项目后字框应默认为空");

        window.click("nav-印字帖", app);
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, app| this.current_chars(app)), Vec::<char>::new(), "点左栏进印字帖仍默认空");
        assert!(window.try_find("btn-fill-suggested-chars").is_none() && window.try_find("btn-fill-starter-chars").is_none(), "空框下不应显示多余填入按钮");

        // 用户手动输入/加字后切走再切回：保留用户内容；切换项目后清空不串项目
        view.update(app, |this, cx| this.set_chars_text("我的自定义句子".into(), window, cx));
        window.render_frame(app);
        window.click("nav-收手迹", app);
        window.render_frame(app);
        window.click("nav-印字帖", app);
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, app| this.current_chars(app)), "我的自定义句子".chars().collect::<Vec<_>>());

        view.update(app, |this, cx| this.open_project_at(&dir_b, cx).unwrap());
        window.render_frame(app);
        window.click("nav-印字帖", app);
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, app| this.current_chars(app)), Vec::<char>::new(), "换项目后字框回到默认空，不带上一项目的字");
    });
}

#[gpui_kit::test]
fn print_empty_box_has_no_extra_buttons_and_quick_add_skips_written(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_studio(cx);
    // 项目已写过 'A'、'B' 和「的」
    let dir = seed_project(&tmp.path().join("p"), "部分已写项目", "AB的");

    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.recent_store_path = tmp.path().join("recent.json");
            this.open_project_at(&dir, cx).unwrap();
            this.step = Step::Print;
        });
        window.render_frame(app);
        window.draw(app).clear(app);

        assert!(window.try_find("btn-fill-suggested-chars").is_none() && window.try_find("btn-fill-starter-chars").is_none());

        // 点「加英文与数字（62）」：已写的 A、B 不能填进来，应恰好加 60 个其余英文数字
        window.click("qa-ascii", app);
        window.render_frame(app);
        let after_ascii = view.read_with(app, |this, app| this.current_chars(app));
        assert_eq!(after_ascii.len(), 60, "62 个英文数字减去已写的 A、B 应只加 60 个");
        assert!(!after_ascii.contains(&'A') && !after_ascii.contains(&'B'), "快捷加字填入的字绝不包含已写过的字");

        // 清空后点一级 +100：跳过已写的「的」，加满 100 个未写的一级高频字
        window.click("qa-clear", app);
        window.render_frame(app);
        assert!(view.read_with(app, |this, app| this.current_chars(app).is_empty()));
        assert!(window.try_find("btn-fill-suggested-chars").is_none() && window.try_find("btn-fill-starter-chars").is_none(), "手动清空后也不应冒出多余填入按钮");
        window.click("qa-hz100", app);
        window.render_frame(app);
        let after_l1 = view.read_with(app, |this, app| this.current_chars(app));
        assert_eq!(after_l1.len(), 100);
        assert!(!after_l1.contains(&'的'), "一级 +100 应跳过字库已写过的「的」");

        // 看字导出新手指引（只对零已写字的项目出现）与收手迹空态按钮保持可用
        let empty_dir = seed_project(&tmp.path().join("p_empty"), "零已写新项目", "");
        view.update(app, |this, cx| this.open_project_at(&empty_dir, cx).unwrap());
        window.click("nav-看字导出", app);
        window.render_frame(app);
        assert!(window.try_find("btn-lib-empty-go-print").is_some());
        assert!(window.try_find("btn-lib-empty-go-import").is_some());
        window.click("btn-lib-empty-go-import", app);
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, _| this.step), Step::Import);
        assert!(window.try_find("btn-import-empty-pick").is_some());
        assert!(window.try_find("btn-import-empty-photo").is_some());
    });
}

#[gpui_kit::test]
fn patch_button_adds_missing_chars_to_print_input_and_jumps(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_studio(cx);
    let dir = seed_project(&tmp.path().join("p"), "缺字测试", "山");

    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.recent_store_path = tmp.path().join("recent.json");
            this.open_project_at(&dir, cx).unwrap();
            // 句子里「山」已写，缺的是「河」「水」（去掉标点只测纯字）
            this.phrase_input.update(cx, |s, cx| s.set_value("山河河水".to_string(), window, cx));
            // 输入框里已有「河」「天」，验证去重追加不会重复放「河」
            this.set_chars_text("河天".to_string(), window, cx);
            this.step = Step::Library;
        });
        window.render_frame(app);
        window.draw(app).clear(app);

        window.click("btn-make-patch", app);
        window.render_frame(app);

        view.update(app, |this, app| {
            assert_eq!(this.step, Step::Print, "点击后必须跳到印字帖页");
            assert_eq!(this.current_chars(app), vec!['河', '天', '水'], "缺字去重后追加到已有输入框，已写的「山」不加");
            assert!(this.last_exported_pdf.is_none(), "新行为只把缺字加进输入框，不直接生成 PDF");
            assert!(!this.busy);
        });
    });
}

#[gpui_kit::test]
fn print_preset_selector_only_offers_pen_and_brush_but_legacy_patch_still_loads(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_studio(cx);
    let dir = seed_project(&tmp.path().join("p"), "纸样选择测试", "");

    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        view.update(app, |this, cx| {
            this.recent_store_path = tmp.path().join("recent.json");
            this.open_project_at(&dir, cx).unwrap();
            this.step = Step::Print;
        });
        window.render_frame(app);
        window.draw(app).clear(app);

        assert!(window.try_find("preset-card-pen_a4").is_some(), "应保留硬笔格选项");
        assert!(window.try_find("preset-card-brush_a4").is_some(), "应保留毛笔格选项");
        assert!(window.try_find("preset-card-patch_a4").is_none(), "界面不应再出现补字格按钮");

        window.click("preset-card-brush_a4", app);
        window.render_frame(app);
        assert!(view.read_with(app, |this, _| this.preset_id == "brush_a4"));
    });

    assert_eq!(core_template::get_preset("patch_a4").map(|p| p.id), Some("patch_a4"),
        "后台必须保留 patch_a4 几何参数：已打印的补字格纸扫描时按 template_map 的 preset_id 查 get_preset");
}
