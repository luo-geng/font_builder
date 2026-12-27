//! 回归测试：打开/新建项目后必须仍能进入「新建项目」表单，且可取消返回当前项目、不丢数据。

use std::path::PathBuf;

use app_gui::{Step, StudioApp, starter_chars};
use gpui_kit::base::Root;
use gpui_kit::test::{TestWindowExt};
use gpui_kit::{App, AppContext, Entity, TestAppContext, Window, WindowHandle, px, size};

fn open_studio(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<StudioApp>) {
    cx.update(|app| {
        gpui_kit::init(app);
        app_gui::theme::apply_theme(app);
    });
    let mut holder = None;
    let window = cx.open_window(size(px(1200.0), px(780.0)), |window, cx| {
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

#[test]
fn starter_set_uses_level1_high_frequency_chars_and_exact_count() {
    let s = starter_chars();
    assert_eq!(s.len(), 362, "起始字帖应为 62 英文数字 + 300 一级高频汉字 = 362 字");
    assert!(s.contains(&'的') && s.contains(&'是') && s.contains(&'我') && s.contains(&'A'), "起始字帖必须含最高频日常字与英文数字");
}

#[gpui_kit::test]
fn open_project_then_create_another_project_is_reachable_and_cancelable(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();

    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.draw(app).clear(app);
        view.update(app, |this, _| this.save_dir = tmp.path().to_path_buf());
        window.click("btn-create-small", app);
        window.render_frame(app);
    });

    let dir1: PathBuf = view.read_with(cx, |this, _| this.project.as_ref().unwrap().root.clone());
    assert!(dir1.join("project.json").exists(), "第一个项目应已写入磁盘");

    // 回到「起名字」页（此时 project 已打开）：必须存在可点击的「新建项目」入口
    on_window(&handle, cx, |window, app| {
        window.click("nav-起名字", app);
        window.render_frame(app);
        window.click("btn-name-new-project", app);
        window.render_frame(app);
    });
    assert!(view.read_with(cx, |this, _| this.show_new_project_form && this.step == Step::Name),
        "打开项目后点「新建项目」必须进入新建表单");

    // 取消返回当前项目：原项目保持打开、数据不变
    on_window(&handle, cx, |window, app| {
        window.click("btn-cancel-new-project", app);
        window.render_frame(app);
    });
    view.read_with(cx, |this, _| {
        assert!(!this.show_new_project_form, "取消后应关闭新建表单");
        assert_eq!(this.project.as_ref().unwrap().root, dir1, "取消新建不能丢掉当前项目");
    });

    // 在其他步骤（看字导出）点顶栏「新建项目」也能直接进入新建表单，并真正建出第二个独立项目目录
    on_window(&handle, cx, |window, app| {
        window.click("nav-看字导出", app);
        window.render_frame(app);
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        view.update(app, |this, cx| {
            this.name_zh.update(cx, |s, cx| s.set_value("第二个手写字体", window, cx));
        });
        window.render_frame(app);
        window.click("btn-create-small", app);
        window.render_frame(app);
    });

    view.read_with(cx, |this, _| {
        let proj = this.project.as_ref().unwrap();
        assert_ne!(proj.root, dir1, "新建后必须切换到新的项目目录");
        assert!(proj.root.join("project.json").exists(), "新项目必须落盘");
        assert!(dir1.join("project.json").exists(), "老项目目录不得被覆盖或删除");
        assert_eq!(proj.meta.family_zh, "第二个手写字体");
        assert!(this.glyphs.is_empty(), "新项目字库尚未写字");
    });
}

#[gpui_kit::test]
fn library_shows_full_categorized_pool_not_printed_sheet_grids(cx: &mut TestAppContext) {
    use app_gui::Filter;
    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();

    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.draw(app).clear(app);
        view.update(app, |this, cx| {
            this.save_dir = tmp.path().to_path_buf();
            this.create_project_at(&tmp.path().join("p"), vec!['山', '河'], window, cx).unwrap();
            this.step = Step::Library;
            cx.notify();
        });
        window.render_frame(app);
    });

    // 未生成过任何字帖 PDF：「全部」也应包含全套分类分级字池，而不是 0 格或已排字帖格数
    let all_len = view.read_with(cx, |this, _| {
        this.lib_filter_cache.as_ref().map(|(_, f, _, list, _)| {
            assert_eq!(*f, Filter::All);
            list.len()
        }).unwrap()
    });
    assert!(all_len > 11000, "未印字帖的新项目也应展示全套分类分级字（>11000），实测 {all_len}");

    for (btn_id, expected_f, expected_len) in [
        ("filter-一级", Filter::Level1, Some(3500)),
        ("filter-二级", Filter::Level2, Some(3000)),
        ("filter-三级", Filter::Level3, Some(1605)),
        ("filter-英文数字", Filter::AlphaNum, Some(62)),
    ] {
        on_window(&handle, cx, |window, app| {
            window.click(btn_id, app);
            window.render_frame(app);
        });
        view.read_with(cx, |this, _| {
            let (_, f, _, list, _) = this.lib_filter_cache.as_ref().unwrap();
            assert_eq!(*f, expected_f, "点击 {btn_id} 后筛选类别不符");
            if let Some(n) = expected_len {
                assert_eq!(list.len(), n, "{btn_id} 应展示该级完整字池 {n} 字，实测 {}", list.len());
            }
        });
    }

    // 生成一份只含 4 个字的小字帖 PDF：字库网格规模绝不能因此变成 4 格或产生「已排 N 格」变化
    on_window(&handle, cx, |window, app| {
        window.click("filter-全部", app);
        window.render_frame(app);
    });
    let before_pdf = view.read_with(cx, |this, _| this.lib_filter_cache.as_ref().unwrap().3.len());
    let project = view.read_with(cx, |this, _| this.project.as_ref().unwrap().as_ref().clone());
    core_template::generate_template_pdf(
        &project, &core_template::get_preset("pen_a4").unwrap(),
        &['中', '文', '测', '试'], &tmp.path().join("only4.pdf"),
    ).unwrap();
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, _| this.refresh_from_project());
        window.render_frame(app);
    });
    view.read_with(cx, |this, _| {
        assert_eq!(this.lib_filter_cache.as_ref().unwrap().3.len(), before_pdf,
            "生成小字帖后「全部」字库数量必须保持不变，不随已印字帖格数变化");
    });
}

