use app_gui::{Step, StudioApp};
use gpui_kit::base::Root;
use gpui_kit::test::{TestWindowExt};
use gpui_kit::{App, AppContext, Entity, TestAppContext, Window, WindowHandle, px, size};

fn open_studio(cx: &mut TestAppContext, size_px: (f32, f32)) -> (WindowHandle<Root>, Entity<StudioApp>) {
    cx.update(|app| {
        gpui_kit::init(app);
        app_gui::theme::apply_theme(app);
    });
    let mut holder = None;
    let window = cx.open_window(size(px(size_px.0), px(size_px.1)), |window, cx| {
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

#[gpui_kit::test]
fn navigation_buttons_switch_steps(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx, (1200.0, 780.0));
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.draw(app).clear(app);
    });
    // 「起名字」已收进顶栏内联输入框，左栏只保留三步制字流程
    on_window(&handle, cx, |window, _app| {
        assert!(window.try_find("nav-起名字").is_none(), "左栏不应再有起名字步骤按钮");
        assert!(window.try_find("input-rename-zh").is_some(), "顶栏应始终有中文名输入框");
    });
    for (id, expected) in [
        ("nav-印字帖", Step::Print),
        ("nav-收手迹", Step::Import),
        ("nav-看字导出", Step::Library),
    ] {
        on_window(&handle, cx, |window, app| {
            window.click(id, app);
        });
        cx.update(|app| assert_eq!(view.read(app).step, expected, "点击 {id} 未切换步骤"));
    }
}

#[gpui_kit::test]
fn copy_feedback_email_button_writes_clipboard(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx, (1200.0, 780.0));
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.draw(app).clear(app);
        window.click("btn-copy-email", app);
    });
    cx.update(|app| {
        let text = app.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(text.as_deref(), Some("rogan.luo@qq.com"));
        assert!(view.read(app).email_copied, "点击后左栏应原地显示「已复制邮箱」");
        let status = view.read(app).status.clone().unwrap();
        assert_eq!(status.0, "已复制邮箱：rogan.luo@qq.com");
        assert!(!status.1);
    });
}

#[gpui_kit::test]
fn quick_add_hanzi_buttons_skip_input_and_written_library(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx, (1200.0, 780.0));
    let tmp = tempfile::tempdir().unwrap();
    let all = core_template::hanzi_simp_common();
    let input_prefix: String = all.iter().take(30).copied().collect();
    let written_ch = all[40]; // 不在输入框前 30 字里，但已在本地字库写过

    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.save_dir = tmp.path().to_path_buf();
            this.create_project_at(&tmp.path().join("proj"), vec!['山', '河'], window, cx).unwrap();
            // 往本地字库塞入一个已写候选，并刷新内存 glyphs
            let proj = this.project.as_ref().unwrap().clone();
            core_model::Project::merge_glyphs(
                &proj,
                vec![core_model::ImportItem {
                    ch: written_ch, svg: "<svg></svg>".into(), source_pdf_sha256: "seed".into(),
                    page_id: "seed-1".into(), preset_id: "pen_a4".into(), default_advance: 1000,
                }],
                core_model::ConflictPolicy::KeepAsCandidate,
            ).unwrap();
            this.refresh_from_project();
            // 输入框先放前 30 个字（与候选池开头重叠）
            this.set_chars_text(input_prefix.clone(), window, cx);
        });
        window.render_frame(app);
        window.click("qa-hz100", app);
        window.render_frame(app);
    });

    let after_first = view.read_with(cx, |this, app| this.current_chars(app));
    assert_eq!(after_first.len(), 130, "第 1 次点加汉字 100 应在前 30 字基础上净加 100 个新字");
    assert!(!after_first.contains(&written_ch), "字库里已经写过的字不能再加进输入框");

    on_window(&handle, cx, |window, app| {
        window.click("qa-hz100", app);
        window.render_frame(app);
    });

    let after_second = view.read_with(cx, |this, app| this.current_chars(app));
    assert_eq!(after_second.len(), 230, "第 2 次点加汉字 100 必须再净加 100 个新字，不能原地不动");
    assert!(!after_second.contains(&written_ch));
    // 后加的 100 个与第一次加的 100 个完全无交集
    let first_new: std::collections::BTreeSet<char> = after_first.iter().skip(30).copied().collect();
    let second_new: std::collections::BTreeSet<char> = after_second.iter().skip(130).copied().collect();
    assert_eq!(first_new.len(), 100);
    assert_eq!(second_new.len(), 100);
    assert!(first_new.is_disjoint(&second_new), "第二次加的字不能与第一次重复");
}

#[gpui_kit::test]
fn category_quick_add_buttons_support_traditional_and_symbols(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx, (1200.0, 780.0));
    // 先清空初始输入框并切到「印字帖」页，纯测快捷按钮追加行为（append_new_chars 不依赖已打开项目）
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| this.set_chars_text(String::new(), window, cx));
        window.render_frame(app);
        window.click("nav-印字帖", app);
        window.render_frame(app);
        window.click("qa-trad-100", app);
        window.render_frame(app);
        window.click("qa-trad-100", app);
        window.render_frame(app);
    });

    let trad_pool: std::collections::BTreeSet<char> = core_template::hanzi_trad_common().into_iter().collect();
    let after_trad = view.read_with(cx, |this, app| this.current_chars(app));
    assert_eq!(after_trad.len(), 200, "连点两次繁体常用 +100 应累计 200 个不同繁体字");
    assert!(after_trad.iter().all(|c| trad_pool.contains(c)), "繁体按钮加的字必须都来自繁体字池");

    on_window(&handle, cx, |window, app| {
        window.click("qa-ascii", app);
        window.render_frame(app);
        window.click("qa-symbols", app);
        window.render_frame(app);
    });

    let after_all = view.read_with(cx, |this, app| this.current_chars(app));
    let syms = core_template::symbol_set();
    assert_eq!(after_all.len(), 200 + 62 + syms.len(), "繁体、英文数字、符号三批字应互不重叠地累加");
    assert!(after_all.iter().any(|c| *c == 'A' || *c == 'a'));

    // 简体按官方三级字表分级加字：二级 +100、三级 +100 各取对应级别字池的新字
    on_window(&handle, cx, |window, app| {
        window.click("qa-clear", app);
        window.render_frame(app);
        window.click("qa-l2-100", app);
        window.render_frame(app);
        window.click("qa-l3-100", app);
        window.render_frame(app);
    });
    let after_levels = view.read_with(cx, |this, app| this.current_chars(app));
    assert_eq!(after_levels.len(), 200, "二级、三级各 +100 应得到 200 个不同字");
    let l2_pool: std::collections::BTreeSet<char> = core_template::hanzi_tgh_level2().into_iter().collect();
    let l3_pool: std::collections::BTreeSet<char> = core_template::hanzi_tgh_level3().into_iter().collect();
    assert_eq!(after_levels[..100].iter().filter(|c| l2_pool.contains(c)).count(), 100, "前 100 个应全部来自二级字表");
    assert_eq!(after_levels[100..].iter().filter(|c| l3_pool.contains(c)).count(), 100, "后 100 个应全部来自三级字表");
}
