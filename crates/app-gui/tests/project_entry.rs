//! 回归测试：新建项目唯一入口在顶栏右上角模态框（「起名字」页不再放新建按钮），
//! 以及「打开项目」多项目管理面板（多选添加、批量移除记录不删文件、二次确认删文件夹保护当前项目、单窗口切换先保存微调）。

use std::path::{Path, PathBuf};

use app_gui::{Step, StudioApp, starter_chars};
use core_model::{ConflictPolicy, ImportItem, Project, load_recent, save_recent};
use gpui_kit::base::Root;
use gpui_kit::test::{TestAppContextExt, TestWindowExt};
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

fn make_project(dir: &Path, zh: &str) -> PathBuf {
    Project::create(dir, zh, "Test Font", "TestFont").unwrap().root
}

#[test]
fn starter_set_uses_level1_high_frequency_chars_and_exact_count() {
    let s = starter_chars();
    assert_eq!(s.len(), 362, "起始字帖应为 62 英文数字 + 300 一级高频汉字 = 362 字");
    assert!(s.contains(&'的') && s.contains(&'是') && s.contains(&'我') && s.contains(&'A'), "起始字帖必须含最高频日常字与英文数字");
}

#[gpui_kit::test]
fn new_project_only_in_top_right_modal_and_cancelable(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();
    let recent_file = tmp.path().join("recent.json");

    // 未打开项目时「起名字」页也不放新建按钮
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        view.update(app, |this, _| {
            this.save_dir = tmp.path().join("projects");
            this.recent_store_path = recent_file.clone();
        });
        window.render_frame(app);
        assert!(window.try_find("btn-create-small").is_none(), "起名字页不应再放新建表单");
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        assert!(window.try_find("btn-create-small").is_some(), "顶栏新建模态框内应有创建按钮");
        view.update(app, |this, cx| {
            this.name_zh.update(cx, |s, cx| s.set_value("第一个手写字体", window, cx));
        });
        window.render_frame(app);
        window.click("btn-create-small", app);
        window.render_frame(app);
    });

    let dir1: PathBuf = view.read_with(cx, |this, _| {
        assert!(!this.show_new_project_modal, "创建成功后模态框应关闭");
        this.project.as_ref().unwrap().root.clone()
    });
    assert!(dir1.join("project.json").exists());
    assert_eq!(load_recent(&recent_file).unwrap().len(), 1, "通过模态框新建成功后应记入最近列表");

    // 在其他步骤打开新建模态框：不强行改 step，取消后原地返回且当前项目不变
    on_window(&handle, cx, |window, app| {
        window.click("nav-看字导出", app);
        window.render_frame(app);
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        assert!(window.try_find("btn-cancel-new-project").is_some(), "已有项目时也必须能取消新建");
        window.click("btn-cancel-new-project", app);
        window.render_frame(app);
        view.update(app, |this, _| {
            assert!(!this.show_new_project_modal);
            assert_eq!(this.step, Step::Library, "取消新建不应改变用户原来所在步骤");
            assert_eq!(this.project.as_ref().unwrap().root, dir1);
        });

        // 「起名字」已收进顶栏内联改名框：任何步骤顶栏都有改名输入框与保存按钮，左栏无起名字导航
        assert!(window.try_find("nav-起名字").is_none(), "左栏不得再有 nav-起名字");
        assert!(window.try_find("input-rename-zh").is_some(), "顶栏应有中文名输入框");
        assert!(window.try_find("input-rename-en").is_some(), "顶栏应有英文名输入框");
        assert!(window.try_find("btn-save-project-names").is_some(), "顶栏应有保存名称按钮");

        // 再建第二个项目：老项目目录不受影响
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
        assert_ne!(proj.root, dir1);
        assert_eq!(proj.meta.family_zh, "第二个手写字体");
    });
    assert!(dir1.join("project.json").exists(), "老项目目录不得被删除");
    assert_eq!(load_recent(&recent_file).unwrap().len(), 2, "两个新建项目都应进入最近列表（磁盘列表不被内存空表覆盖）");
}

#[gpui_kit::test]
fn project_manager_multi_add_and_remove_records_keeps_disk_files(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();
    let recent_file = tmp.path().join("cfg").join("recent.json");
    let p0 = make_project(&tmp.path().join("p0"), "零号项目");
    let p1 = make_project(&tmp.path().join("p1"), "一号项目");
    let p2 = make_project(&tmp.path().join("p2"), "二号项目");
    let p3 = make_project(&tmp.path().join("p3"), "三号项目");
    let plain = tmp.path().join("普通文件夹");
    std::fs::create_dir_all(&plain).unwrap();

    // 磁盘预置一条 p0，直接批量添加（未先打开面板）：必须合并磁盘已有记录而不是拿内存空表覆盖
    save_recent(&recent_file, &vec![core_model::RecentProject::from_dir(&p0).unwrap()]).unwrap();

    on_window(&handle, cx, |window, app| {
        view.update(app, |this, _| this.recent_store_path = recent_file.clone());
        window.render_frame(app);
        window.click("btn-top-open-project", app);
        window.render_frame(app);
        assert!(view.read_with(app, |this, _| this.show_project_manager));
        // 列表里 4 个项目行都可点（pm-open-0 为最新添加置顶）
        view.update(app, |this, cx| {
            let (ok, skipped) = this.add_project_folders(vec![p1.clone(), p2.clone(), p3.clone(), plain.clone()], cx);
            assert_eq!((ok, skipped), (3, 1), "3 个真项目应加入，普通文件夹应跳过");
            assert_eq!(this.recent_projects.len(), 4, "预置的 p0 记录不能被覆盖丢光");
            assert_eq!(this.pm_checked.len(), 3, "新加的三个项目默认处于勾选状态方便立即处理");
        });
        window.render_frame(app);

        // 通过真实勾选框按钮切换多选：先取消全部，再勾选两个
        view.update(app, |this, cx| { this.pm_checked.clear(); cx.notify(); });
        window.render_frame(app);
        // 找出 p1 和 p2 在列表中的索引
        let (idx1, idx2) = view.read_with(app, |this, _| {
            let i1 = this.recent_projects.iter().position(|it| it.root.ends_with("p1")).unwrap();
            let i2 = this.recent_projects.iter().position(|it| it.root.ends_with("p2")).unwrap();
            (i1, i2)
        });
        window.click(format!("pm-check-{idx1}"), app);
        window.render_frame(app);
        window.click(format!("pm-check-{idx2}"), app);
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, _| this.pm_checked.len()), 2);

        // 点「移除记录」：只删列表记录，磁盘项目文件夹完好
        window.click("btn-pm-remove-selected", app);
        window.render_frame(app);
        view.update(app, |this, _| {
            assert!(!this.show_project_manager || this.pm_checked.is_empty());
            assert_eq!(this.recent_projects.len(), 2, "列表里只剩 p0 与 p3");
            assert!(this.recent_projects.iter().any(|it| it.root.ends_with("p3")));
        });
    });

    assert!(p1.join("project.json").exists() && p2.join("project.json").exists(), "移除记录绝不能删除磁盘上的项目文件夹");
    let persisted = load_recent(&recent_file).unwrap();
    assert_eq!(persisted.len(), 2, "移除记录必须持久化到列表文件");
    assert!(persisted.iter().all(|it| !it.root.ends_with("p1") && !it.root.ends_with("p2")));

    // 关闭面板按钮可用
    on_window(&handle, cx, |window, app| {
        window.click("btn-pm-close", app);
        window.render_frame(app);
        assert!(!view.read_with(app, |this, _| this.show_project_manager));
    });
}

#[gpui_kit::test]
fn project_manager_delete_folders_requires_confirm_and_skips_current(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();
    let recent_file = tmp.path().join("recent.json");
    let cur = make_project(&tmp.path().join("cur"), "当前项目");
    let del1 = make_project(&tmp.path().join("del1"), "待删一");
    let del2 = make_project(&tmp.path().join("del2"), "待删二");

    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.recent_store_path = recent_file.clone();
            this.open_project_at(&cur, cx).unwrap();
        });
        window.render_frame(app);

        window.click("btn-top-open-project", app);
        window.render_frame(app);
        view.update(app, |this, cx| {
            this.add_project_folders(vec![cur.clone(), del1.clone(), del2.clone()], cx);
            // 只勾选 del1 与 del2，外加当前项目 cur 一起测「当前项目自动跳过」
            this.pm_checked.clear();
            for root in [&cur, &del1, &del2] {
                let r = this.recent_projects.iter().find(|it| it.root == fs_canon(root)).unwrap().root.clone();
                this.pm_checked.insert(r);
            }
            cx.notify();
        });
        window.render_frame(app);

        // 未二次确认时文件夹绝不能被删
        window.click("btn-pm-delete-folders", app);
        window.render_frame(app);
        assert!(view.read_with(app, |this, _| this.pm_confirm_delete), "点删除文件夹必须先进入二次确认页");
        assert!(del1.exists() && del2.exists(), "未确认前不得动磁盘文件");
        assert!(window.try_find("btn-pm-back").is_some());

        // 先点返回检查返回逻辑，再重新进入确认并执行
        window.click("btn-pm-back", app);
        window.render_frame(app);
        assert!(!view.read_with(app, |this, _| this.pm_confirm_delete));
        assert!(del1.exists());

        window.click("btn-pm-delete-folders", app);
        window.render_frame(app);
        window.click("btn-pm-confirm-delete", app);
        window.render_frame(app);
    });

    assert!(!del1.exists() && !del2.exists(), "二次确认后目标项目文件夹应从磁盘彻底删除");
    assert!(cur.join("project.json").exists(), "当前正在编辑的项目必须跳过删除");
    view.read_with(cx, |this, _| {
        assert!(!this.pm_confirm_delete);
        assert_eq!(this.project.as_ref().unwrap().root, cur);
        assert_eq!(this.recent_projects.len(), 1, "列表只保留被跳过的当前项目");
        let (msg, _) = this.pm_notice.clone().unwrap();
        assert!(msg.contains("跳过"), "提示里应说明当前项目被跳过：{msg}");
    });
}

fn fs_canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

#[gpui_kit::test]
fn project_manager_open_switches_project_and_flushes_old_live_adjust(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();
    let recent_file = tmp.path().join("recent.json");
    let dir_a = make_project(&tmp.path().join("pa"), "项目甲");
    let dir_b = make_project(&tmp.path().join("pb"), "项目乙");

    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.save_dir = tmp.path().join("projects");
            this.recent_store_path = recent_file.clone();
            this.open_project_at(&dir_a, cx).unwrap();
            let p = this.project.clone().unwrap();
            p.merge_glyphs(vec![ImportItem {
                ch: '中',
                svg: "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect x=\"100\" y=\"100\" width=\"200\" height=\"200\"/></svg>".into(),
                source_pdf_sha256: "shaA".into(), page_id: "PA-1".into(), preset_id: "pen_a4".into(),
                default_advance: 1000,
            }], ConflictPolicy::KeepAsCandidate).unwrap();
            this.refresh_from_project();
            // 模拟正在拖「大小」滑块还没松手落盘
            this.s_scale.update(cx, |s, cx| s.set_value(2.0, window, cx));
            this.live_adjust = Some('中');
            this.selected_chars.insert('中');
        });
        window.render_frame(app);

        // 顶栏打开项目 -> 列表加 B -> 点 B 行在当前窗口打开
        window.click("btn-top-open-project", app);
        window.render_frame(app);
        view.update(app, |this, cx| {
            this.add_project_folders(vec![dir_b.clone()], cx);
        });
        window.render_frame(app);
        let idx_b = view.read_with(app, |this, _| {
            this.recent_projects.iter().position(|it| it.root.ends_with("pb")).unwrap()
        });
        window.click(format!("pm-open-{idx_b}"), app);
        window.render_frame(app);
    });

    view.read_with(cx, |this, _| {
        assert!(!this.show_project_manager, "在面板里打开项目后应关闭面板");
        assert_eq!(this.project.as_ref().unwrap().root.file_name().unwrap(), "pb", "当前窗口应切换到项目乙");
    });

    let glyphs_a = Project::open(&dir_a).unwrap().load_glyphs().unwrap();
    assert_eq!(glyphs_a.get("U+4E2D").map(|e| e.scale), Some(2.0), "切换前必须把旧项目未松手的缩放落盘到旧项目");
    let glyphs_b = Project::open(&dir_b).unwrap().load_glyphs().unwrap();
    assert!(glyphs_b.get("U+4E2D").map(|e| e.scale).unwrap_or(1.0) == 1.0, "旧项目微调绝不能串写到新项目");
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


#[gpui_kit::test]
async fn rename_project_names_persists_and_exports_ttf_with_new_names(cx: &mut TestAppContext) {
    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();
    let dir = make_project(&tmp.path().join("p"), "原名手写");
    // 塞入一个字形候选（产品规定空字库不导出 TTF）
    Project::open(&dir).unwrap().merge_glyphs(vec![ImportItem {
        ch: '中',
        svg: "<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M100 100 L500 100 L500 700 L100 700 Z\"/></svg>".into(),
        source_pdf_sha256: "shaRename".into(), page_id: "REN-1".into(), preset_id: "pen_a4".into(),
        default_advance: 1000,
    }], ConflictPolicy::KeepAsCandidate).unwrap();

    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        view.update(app, |this, cx| {
            this.save_dir = tmp.path().join("projects");
            this.recent_store_path = tmp.path().join("recent.json");
            this.open_project_at(&dir, cx).unwrap();
            this.step = Step::Library;
        });
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, cx| this.rename_zh.read(cx).value().to_string()), "原名手写",
            "顶栏改名输入框打开项目后应自动填上当前项目名");

        view.update(app, |this, cx| {
            this.rename_zh.update(cx, |s, cx| s.set_value("新名字手迹", window, cx));
            this.rename_en.update(cx, |s, cx| s.set_value("Fresh Ink", window, cx));
        });
        window.render_frame(app);
        window.click("btn-save-project-names", app);
        window.render_frame(app);

        // 真实点击英文名输入框聚焦 -> 改值 -> 按回车键：走 InputEvent::PressEnter 订阅自动保存落盘并同步 ps_name
        window.click("input-rename-en", app);
        view.update(app, |this, cx| {
            this.rename_en.update(cx, |s, cx| s.set_value("Fresh Ink Pro", window, cx));
        });
        window.press("enter", app);
    });
    // on_window 退出时 GPUI 才 flush subscribe 效果（订阅置 pending_name_save），下一帧 render 执行保存
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.draw(app).clear(app);
        window.render_frame(app);
    });
    assert_eq!(Project::open(&dir).unwrap().meta.ps_name, "FreshInkPro-Regular", "按回车应落盘并更新 PostScript 名");
    on_window(&handle, cx, |window, app| {
        let still_focused = view.read_with(app, |this, cx| {
            use gpui_kit::Focusable;
            this.rename_en.read(cx).focus_handle(cx).is_focused(window)
        });
        assert!(!still_focused, "按回车保存成功后输入框必须释放焦点");
    });

    on_window(&handle, cx, |window, app| {
        window.click("input-rename-en", app);
        view.update(app, |this, cx| {
            this.rename_en.update(cx, |s, cx| s.set_value("Fresh Ink", window, cx));
        });
        window.press("enter", app);
    });
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.draw(app).clear(app);
        window.render_frame(app);
    });

    let pid_before = Project::open(&dir).unwrap().meta.project_id;
    let on_disk = Project::open(&dir).unwrap();
    assert_eq!(on_disk.meta.family_zh, "新名字手迹");
    assert_eq!(on_disk.meta.family_en, "Fresh Ink");
    assert_eq!(on_disk.meta.ps_name, "FreshInk-Regular");

    // 改名不能污染新建项目表单的默认名称输入缓冲
    on_window(&handle, cx, |window, app| {
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, cx| this.name_zh.read(cx).value().to_string()), "我的手写字");
        window.click("btn-cancel-new-project", app);
        window.render_frame(app);

        // 用改名后的元数据导出 TTF，回读 name 表验证 PostScript 名与中英文字族名确实生效
        view.update(app, |this, cx| this.export_ttf_to(tmp.path().join("fresh.ttf"), cx));
    });
    let handle_any: gpui_kit::AnyWindowHandle = handle.into();
    cx.wait_for(handle_any, std::time::Duration::from_secs(30), |_w, app| {
        !view.read(app).busy && view.read(app).last_exported_font.is_some()
    }).await;

    let bytes = std::fs::read(tmp.path().join("fresh.ttf")).unwrap();
    let face = ttf_parser::Face::parse(&bytes, 0).unwrap();
    let names: Vec<String> = face.names().into_iter().filter_map(|n| n.to_string()).collect();
    assert!(names.iter().any(|s| s == "FreshInk-Regular"), "导出 TTF 的 PostScript 名应为新英文名清洗结果：{names:?}");
    assert!(names.iter().any(|s| s == "新名字手迹"), "导出 TTF 应含新中文名：{names:?}");
    assert!(names.iter().any(|s| s == "Fresh Ink"), "导出 TTF 应含新英文名：{names:?}");
    assert_eq!(on_disk.meta.project_id, pid_before, "改名前后 project_id 必须保持不变");
}

#[cfg(unix)]
#[gpui_kit::test]
fn rename_write_failure_keeps_old_name_and_switch_resets_buffers(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;

    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();
    let dir_a = make_project(&tmp.path().join("pa"), "甲的名字");
    let dir_b = make_project(&tmp.path().join("pb"), "乙的名字");

    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        view.update(app, |this, cx| {
            this.recent_store_path = tmp.path().join("recent.json");
            this.open_project_at(&dir_a, cx).unwrap();
            this.step = Step::Library; // 顶栏内联改名在任意步骤都能用
        });
        window.render_frame(app);

        // 目录设为只读，让原子写临时文件失败
        std::fs::set_permissions(&dir_a, std::fs::Permissions::from_mode(0o555)).unwrap();
        view.update(app, |this, cx| {
            this.rename_zh.update(cx, |s, cx| s.set_value("存不进盘的名字", window, cx));
        });
        window.render_frame(app);
        window.click("btn-save-project-names", app);
        window.render_frame(app);
        std::fs::set_permissions(&dir_a, std::fs::Permissions::from_mode(0o755)).unwrap();

        view.update(app, |this, _| {
            assert_eq!(this.project.as_ref().unwrap().meta.family_zh, "甲的名字", "写盘失败时内存 project.meta 不能变成新名");
            assert_eq!(this.status.as_ref().map(|s| s.1), Some(true), "写盘失败应显示错误状态");
        });

        // 切到项目乙后输入框必须重置成乙的名字，不能把甲没存上的编辑文本带过去
        view.update(app, |this, cx| this.open_project_at(&dir_b, cx).unwrap());
        window.render_frame(app);
        assert_eq!(view.read_with(app, |this, cx| this.rename_zh.read(cx).value().to_string()), "乙的名字");
    });

    assert_eq!(Project::open(&dir_a).unwrap().meta.family_zh, "甲的名字", "写盘失败后磁盘 project.json 仍是旧名");
}

#[gpui_kit::test]
fn header_rename_inputs_blur_on_outside_click_and_after_save(cx: &mut TestAppContext) {
    use gpui_kit::{Focusable, InputEvent as _, MouseButton, MouseDownEvent, MouseUpEvent, point};

    let (handle, view) = open_studio(cx);
    let tmp = tempfile::tempdir().unwrap();
    let dir = make_project(&tmp.path().join("p"), "焦点测试字体");

    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        view.update(app, |this, cx| {
            this.save_dir = tmp.path().to_path_buf();
            this.recent_store_path = tmp.path().join("recent.json");
            this.open_project_at(&dir, cx).unwrap();
        });
        window.render_frame(app);
        window.draw(app).clear(app);

        // 点击中文名输入框 -> 必须获得焦点
        window.click("input-rename-zh", app);
        let focused_after_click = view.read_with(app, |this, cx| {
            this.rename_zh.read(cx).focus_handle(cx).is_focused(window)
        });
        assert!(focused_after_click, "点中顶栏中文名输入框后应获得焦点");

        // 真实鼠标点击页面左下方大段空白/说明文字区（非可聚焦 div 区域）-> 必须释放焦点
        window.dispatch_event(MouseDownEvent {
            position: point(gpui_kit::px(320.0), gpui_kit::px(600.0)),
            button: MouseButton::Left, modifiers: Default::default(), click_count: 1, first_mouse: false,
        }.to_platform_input(), app);
        window.dispatch_event(MouseUpEvent {
            position: point(gpui_kit::px(320.0), gpui_kit::px(600.0)),
            button: MouseButton::Left, modifiers: Default::default(), click_count: 1,
        }.to_platform_input(), app);
        window.render_frame(app);
        let focused_after_outside = view.read_with(app, |this, cx| {
            this.rename_zh.read(cx).focus_handle(cx).is_focused(window)
        });
        assert!(!focused_after_outside, "点击顶栏外普通页面区域后，中文名输入框必须失焦");
    });
}
