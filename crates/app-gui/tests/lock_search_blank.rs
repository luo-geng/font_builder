use app_gui::{Filter, Step, StudioApp};
use core_model::{ConflictPolicy, ImportItem, codepoint_key};
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::InputEvent as _;
use kurbo::BezPath;
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, TestAppContext, Window, WindowHandle, point, px, size};

fn on_window(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
    let h: AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap();
}

fn real_mouse_click(handle: &WindowHandle<Root>, cx: &mut TestAppContext, pos: Point<Pixels>) {
    on_window(handle, cx, |window, app| {
        window.dispatch_event(MouseDownEvent { position: pos, button: MouseButton::Left, modifiers: Default::default(), click_count: 1, first_mouse: false }.to_platform_input(), app);
        window.dispatch_event(MouseUpEvent { position: pos, button: MouseButton::Left, modifiers: Default::default(), click_count: 1 }.to_platform_input(), app);
        window.render_frame(app);
    });
}

fn rect_svg() -> String {
    let mut b = BezPath::new();
    b.move_to((360.0, 150.0)); b.line_to((640.0, 150.0)); b.line_to((640.0, 540.0)); b.line_to((360.0, 540.0)); b.close_path();
    core_vector::write_glyph_svg(&b, core_vector::SVG_BASELINE_Y)
}

fn open_studio(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<StudioApp>, tempfile::TempDir) {
    cx.update(|app| {
        gpui_kit::init(app);
        app_gui::theme::apply_theme(app);
    });
    let tmp = tempfile::tempdir().unwrap();
    let mut holder = None;
    let handle = cx.open_window(size(px(1200.), px(780.)), |window, cx| {
        let v = cx.new(|cx| StudioApp::new(window, cx));
        holder = Some(v.clone());
        Root::new(v, window, cx)
    });
    let view = holder.unwrap();
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.save_dir = tmp.path().to_path_buf();
            this.create_project_at(&tmp.path().join("proj"), vec![], window, cx).unwrap();
            let p = this.project.as_ref().unwrap().as_ref().clone();
            for (ch, sha) in [('中', "shaA"), ('国', "shaA"), ('人', "shaB"), ('大', "shaB")] {
                p.merge_glyphs(vec![ImportItem {
                    ch, svg: rect_svg(), source_pdf_sha256: sha.into(),
                    page_id: format!("P-{sha}-{}", ch as u32), preset_id: "pen_a4".into(), default_advance: 1000,
                }], ConflictPolicy::KeepAsCandidate).unwrap();
            }
            this.refresh_from_project();
            this.step = Step::Library;
        });
        window.render_frame(app);
    });
    (handle, view, tmp)
}

#[gpui_kit::test]
async fn search_overrides_filters_and_clear_restores_them(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_studio(cx);
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.filter = Filter::AlphaNum; // 故意停在英文数字筛选
            this.search_input.update(cx, |s, cx| s.set_value("国中", window, cx));
        });
        window.render_frame(app);
    });
    let found = view.update(cx, |this, app_cx| this.filtered_library(app_cx));
    assert_eq!(found.as_slice(), &['国', '中'], "搜索应按输入顺序跨字库匹配，不被英文数字分类筛选挡住");

    // 码点 U+56FD 搜索
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| this.search_input.update(cx, |s, cx| s.set_value("U+56FD", window, cx)));
        window.render_frame(app);
    });
    assert_eq!(view.update(cx, |this, app_cx| this.filtered_library(app_cx)).as_slice(), &['国']);

    // 点「清除」按钮恢复搜索前筛选状态
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-clear-search", app);
        window.render_frame(app);
    });
    assert_eq!(view.read_with(cx, |this, app_cx| this.search_input.read(app_cx).value().to_string()), "");
    let back = view.update(cx, |this, app_cx| {
        this.filter = Filter::AlphaNum;
        this.filtered_library(app_cx)
    });
    assert_eq!(back.len(), 62, "清除搜索后恢复英文数字 62 字筛选");
}

#[gpui_kit::test]
async fn lock_persists_skips_select_all_and_all_batch_and_single_updates(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_studio(cx);

    // 选中 中 和 国 后点选择条「锁定选中」按钮
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.toggle_char_selection('中', cx);
            this.toggle_char_selection('国', cx);
        });
        window.render_frame(app);
        window.click("btn-toggle-lock", app);
        window.render_frame(app);
    });
    let disk_locked = view.update(cx, |this, _| {
        let d = this.project.as_ref().unwrap().load_glyphs().unwrap();
        (d[&codepoint_key('中')].locked, d[&codepoint_key('国')].locked, this.selected_all_locked())
    });
    assert_eq!(disk_locked, (true, true, true), "锁定后磁盘 glyphs.json 与内存立即生效，按钮进入全锁定态");

    // 再点一次同一按钮变为「解锁选中」-> 解锁；随后只重新锁定 中
    on_window(&handle, cx, |window, app| {
        window.click("btn-toggle-lock", app);
        window.render_frame(app);
    });
    assert!(view.read_with(cx, |this, _| !this.is_glyph_locked('中')), "全锁定选中时点按钮应执行解锁");

    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.clear_selection(cx);
            this.toggle_char_selection('中', cx);
            this.toggle_lock_selected(cx); // 锁定 中
            this.clear_selection(cx);
        });
        // 选择 shaA 批次（含 中、国），「全选当前」应跳过已锁定的 中，只选 国
        this_select_sha_a(&view, app);
        window.render_frame(app);
        window.click("btn-select-all", app);
        window.render_frame(app);
    });
    fn this_select_sha_a(view: &Entity<StudioApp>, app: &mut App) {
        view.update(app, |this, _| {
            let batches = this.library_batches();
            if let Some(b) = batches.iter().find(|b| b.key.source_sha == "shaA") {
                this.selected_batch = Some(b.key.clone());
            }
        });
    }
    assert_eq!(view.read_with(cx, |this, _| this.selected_chars.iter().copied().collect::<Vec<_>>()), vec!['国'],
        "全选当前必须自动跳过已锁定的 中");

    // 手动把锁定的 中也加进选择（模拟用户单点了锁定字查看），批量统一大小仍跳过它
    view.update(cx, |this, cx| {
        this.toggle_char_selection('中', cx);
        assert_eq!(this.selected_chars.len(), 2);
        assert_eq!(this.editable_selected_count(), 1);
    });
    let zh_before = view.read_with(cx, |this, _| {
        let e = &this.glyphs[&codepoint_key('中')];
        (e.scale, e.offset_x, e.offset_y, e.advance_width)
    });
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-standardize-selected", app);
        window.render_frame(app);
    });
    let after = view.read_with(cx, |this, _| {
        let ze = &this.glyphs[&codepoint_key('中')];
        let ge = &this.glyphs[&codepoint_key('国')];
        ((ze.scale, ze.offset_x, ze.offset_y, ze.advance_width), ge.scale, this.project.as_ref().unwrap().load_glyphs().unwrap()[&codepoint_key('中')].scale)
    });
    assert_eq!(after.0, zh_before);
    assert_eq!(after.2, zh_before.0, "磁盘上的锁定字 scale 也不能被改");
    assert_ne!(after.1, 1.0, "未锁定的 国 正常拉齐");

    // 只选中锁定字时主按钮禁用（点击不改变它），且模型单字 update_adjustment 也写不进去
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| { this.clear_selection(cx); this.toggle_char_selection('中', cx); });
        window.render_frame(app);
        window.click("btn-standardize-selected", app);
        let ok = this_update(p_this(&view, app), '中');
        assert!(!ok, "模型层 update_adjustment 对锁定字必须返回 false");
        window.render_frame(app);
    });
    fn p_this(view: &Entity<StudioApp>, app: &mut App) -> std::sync::Arc<core_model::Project> {
        view.read(app).project.as_ref().unwrap().clone()
    }
    fn this_update(p: std::sync::Arc<core_model::Project>, ch: char) -> bool {
        p.update_adjustment(ch, Some(500), Some(300), Some(400), Some(2.0)).unwrap()
    }
    assert_eq!(view.read_with(cx, |this, _| {
        let e = &this.glyphs[&codepoint_key('中')];
        (e.scale, e.offset_x, e.offset_y, e.advance_width)
    }), zh_before);
}

#[gpui_kit::test]
async fn real_click_on_card_toggles_but_click_on_gap_or_blank_clears_selection(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_studio(cx);
    // 搜索「中国」让网格第一行恰好只有 中、国 两格（位置完全可计算）
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.search_input.update(cx, |s, cx| s.set_value("中国", window, cx));
        });
        window.render_frame(app);
        window.draw(app).clear(app);
    });
    let origin = view.read_with(cx, |this, _| this.library_grid_bounds.origin);
    assert!(origin.x > px(200.0) && origin.y > px(100.0), "网格 bounds 已由 on_prepaint 写入：{origin:?}");

    // 1) 真实鼠标点击第 1 个字格中心：应勾选成功（不能被外层空白点击立刻清掉）
    let card0_center = origin + point(px(9.0 + 44.0), px(9.0 + 47.0));
    real_mouse_click(&handle, cx, card0_center);
    assert_eq!(view.read_with(cx, |this, _| this.selected_chars.len()), 1, "点字格中心应选中 1 个字且不被面板空白点击清掉");

    // 2) 真实鼠标点击第 2 个字格中心：勾选变 2 个（卡片 click 阻止冒泡，不会触发空白清空）
    let card1_center = origin + point(px(9.0 + 88.0 + 8.0 + 44.0), px(9.0 + 47.0));
    real_mouse_click(&handle, cx, card1_center);
    assert_eq!(view.read_with(cx, |this, _| this.selected_chars.len()), 2, "点第 2 个字格应累加为 2 个选中");

    // 3) 在两卡之间区间探测真实间隙坐标（避免硬编码内边距偏差）：每次重置为 2 个选中再点该点，看是否清空
    let mut found_gap_x = None;
    for dx in (40..180).step_by(2) {
        view.update(cx, |this, cx| {
            this.clear_selection(cx);
            this.toggle_char_selection('中', cx);
            this.toggle_char_selection('国', cx);
        });
        real_mouse_click(&handle, cx, origin + point(px(dx as f32), px(30.0)));
        if view.read_with(cx, |this, _| this.selected_chars.is_empty()) {
            found_gap_x = Some(dx);
            break;
        }
    }
    assert!(found_gap_x.is_some(), "两卡之间空白间隙必须能通过真实点击取消选择（未找到任何间隙点）");

    // 4) 再选中 1 个后点击首行右侧大段空白（x_local = 300）：同样清空
    real_mouse_click(&handle, cx, card0_center);
    assert_eq!(view.read_with(cx, |this, _| this.selected_chars.len()), 1);
    real_mouse_click(&handle, cx, origin + point(px(300.0), px(30.0)));
    assert_eq!(view.read_with(cx, |this, _| this.selected_chars.len()), 0, "点击候选字格旁边的右侧空白也必须取消选择");
}
