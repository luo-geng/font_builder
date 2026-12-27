use app_gui::{Step, StudioApp};
use core_model::{ConflictPolicy, ImportItem, codepoint_key};
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use kurbo::{BezPath, Shape};
use gpui_kit::InputEvent as _;
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, Window, WindowHandle, point, px, size};

fn on_window(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
    let h: AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap();
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((x0, y0));
    p.line_to((x1, y0));
    p.line_to((x1, y1));
    p.line_to((x0, y1));
    p.close_path();
    p
}

fn join(parts: &[BezPath]) -> BezPath {
    let mut out = BezPath::new();
    for p in parts {
        for el in p.elements() { out.push(*el); }
    }
    out
}

/// 基准 em 点经过当前 adjustment 与画布显示矩阵后对应的画布局部像素坐标（204×204 画布）
fn base_point_to_canvas_px(adv: u16, sc: f32, ox: i16, oy: i16, bx: f64, by: f64) -> (f64, f64) {
        let base = join(&[rect(350.0, 150.0, 540.0, 620.0), rect(380.0, -165.0, 408.0, -137.0)]);
    let m = core_font::adjustment_matrix(&base, sc, ox, oy);
    let pt = m * kurbo::Point::new(bx, by);
    let k = 204.0 * 0.8 / 1000.0;
    let tx = 102.0 - (adv as f64 / 2.0) * k;
    let ty = 204.0 * 0.82;
    (tx + pt.x * k, ty - pt.y * k)
}

fn open_r_studio(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<StudioApp>, tempfile::TempDir) {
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

    // 模拟用户截图里的 'r'：主体笔迹 + 下方一颗孤立杂点（相距约 310 单位）
    let svg_r = core_vector::write_glyph_svg(&join(&[rect(350.0, 150.0, 540.0, 620.0), rect(380.0, -165.0, 408.0, -137.0)]), core_vector::SVG_BASELINE_Y);
    let svg_one = core_vector::write_glyph_svg(&rect(200.0, 200.0, 800.0, 300.0), core_vector::SVG_BASELINE_Y);
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.save_dir = tmp.path().to_path_buf();
            this.create_project_at(&tmp.path().join("proj"), vec![], window, cx).unwrap();
            let p = this.project.as_ref().unwrap().as_ref().clone();
            for (ch, svg, adv) in [('r', svg_r, 300), ('一', svg_one, 1000)] {
                p.merge_glyphs(vec![ImportItem {
                    ch, svg, source_pdf_sha256: "sha".into(), page_id: format!("P-{ch}"),
                    preset_id: "pen_a4".into(), default_advance: adv,
                }], ConflictPolicy::KeepAsCandidate).unwrap();
            }
            this.refresh_from_project();
            this.step = Step::Library;
            this.select_char('r', window, cx);
        });
        window.render_frame(app);
    });
    (handle, view, tmp)
}

fn active_base_bbox(view: &Entity<StudioApp>, cx: &mut TestAppContext, ch: char) -> kurbo::Rect {
    view.update(cx, |this, _| this.active_bez(ch).unwrap().bounding_box())
}

#[gpui_kit::test]
async fn delete_clicked_stray_dot_updates_svg_and_undo_restores(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_r_studio(cx);
    let before_bb = active_base_bbox(&view, cx, 'r');
    assert!(before_bb.min_y() < -100.0, "删前外接框含下方杂点");

    // 打开「删除杂笔」模式（通过真实按钮点击）
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-toggle-stroke-edit", app);
        window.render_frame(app);
    });
    assert!(view.read_with(cx, |this, _| this.is_stroke_editing('r')));

    // 点画布上杂点中心对应的像素：应选中 1 块
    let (px, py) = base_point_to_canvas_px(300, 1.0, 0, 0, 394.0, -151.0);
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| this.pick_stroke_group_at_canvas_px(px, py, 204, cx));
        window.render_frame(app);
    });
    assert_eq!(view.read_with(cx, |this, _| this.stroke_edit.as_ref().unwrap().selected.len()), 1, "点杂点位置应选中杂点块");

    // 再点一次取消选择 -> 再点一次选中
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.pick_stroke_group_at_canvas_px(px, py, 204, cx);
            assert_eq!(this.stroke_edit.as_ref().unwrap().selected.len(), 0, "重复点击同一块应取消勾选");
            this.pick_stroke_group_at_canvas_px(px, py, 204, cx);
        });
        window.render_frame(app);
    });

    // 点「删除选中笔迹」按钮
    on_window(&handle, cx, |window, app| {
        window.click("btn-delete-strokes", app);
        window.render_frame(app);
    });
    let after_bb = active_base_bbox(&view, cx, 'r');
    assert!(after_bb.min_y() >= 149.0 && (after_bb.height() - 470.0).abs() < 1.0,
        "删掉杂点后基准外接框底边回到主笔画底部，实测 min_y={}", after_bb.min_y());
    // 磁盘重读 SVG 与内存一致
    let disk_bb = view.update(cx, |this, _| {
        let p = this.project.as_ref().unwrap();
        let c = this.glyphs[&codepoint_key('r')].active_candidate().unwrap();
        let svg = std::fs::read_to_string(p.root.join(&c.svg_path)).unwrap();
        Shape::bounding_box(&core_vector::svg_to_bez(&svg).unwrap())
    });
    assert!((disk_bb.min_y() - after_bb.min_y()).abs() < 0.5);
    assert!(view.read_with(cx, |this, _| this.stroke_edit.as_ref().unwrap().selected.is_empty()), "删除后清空勾选方便继续点下一处");

    // 撤销删除 -> 杂点恢复
    on_window(&handle, cx, |window, app| {
        window.click("btn-undo-stroke-delete", app);
        window.render_frame(app);
    });
    let restored_bb = active_base_bbox(&view, cx, 'r');
    assert!((restored_bb.min_y() - before_bb.min_y()).abs() < 1.0, "撤销后杂点外接框应恢复");

    // 切到 '一' 测试整字删空拦截：SVG 不得被写空或改坏
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.select_char('一', window, cx);
            this.toggle_stroke_edit('一', cx);
            this.pick_stroke_group_at_canvas_px(102.0, 204.0 * 0.82 - 250.0 * 0.1632, 204, cx);
        });
        window.render_frame(app);
        window.click("btn-delete-strokes", app);
        window.render_frame(app);
    });
    let one_bb = active_base_bbox(&view, cx, '一');
    assert!((one_bb.height() - 100.0).abs() < 1.0, "整字删空必须被拦截，原字轮廓不变");
    assert!(view.read_with(cx, |this, _| this.status.as_ref().is_some_and(|(_, err)| *err)), "删空拦截应给出错误说明");
}

#[gpui_kit::test]
async fn stroke_pick_inverse_matches_adjusted_display_and_keeps_entry_params(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_r_studio(cx);
    // 非默认 scale/offset 下（模拟用户先手动放大挪动过）点击画布上的杂点位置，仍能精确命中杂点
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            let p = this.project.as_ref().unwrap().as_ref().clone();
            p.update_adjustment('r', None, Some(90), Some(-40), Some(1.7)).unwrap();
            this.refresh_from_project();
            this.select_char('r', window, cx);
            this.toggle_stroke_edit('r', cx);
            let (px, py) = base_point_to_canvas_px(300, 1.7, 90, -40, 394.0, -151.0);
            this.pick_stroke_group_at_canvas_px(px, py, 204, cx);
        });
        window.render_frame(app);
        window.click("btn-delete-strokes", app);
        window.render_frame(app);
    });
    view.read_with(cx, |this, _| {
        let e = &this.glyphs[&codepoint_key('r')];
        assert_eq!((e.scale, e.offset_x, e.offset_y, e.advance_width), (1.7, 90, -40, 300), "删杂笔不改现有缩放/位移/字宽，剩余主笔画视觉位置不动");
    });
    let bb = active_base_bbox(&view, cx, 'r');
    assert!(bb.min_y() >= 149.0, "调整参数下点选删除后杂点已被移除");
}

#[gpui_kit::test]
async fn real_mouse_click_on_canvas_picks_stray_dot_through_dom_hitbox(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_r_studio(cx);
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-toggle-stroke-edit", app);
        window.render_frame(app);
        window.draw(app).clear(app);
    });
    // 读取真实布局出来的画布 bounds，换算杂点中心在窗口中的绝对坐标，发真实鼠标 down+up 事件
    let (origin, wpos) = view.read_with(cx, |this, _| {
        let b = this.inspector_stroke_canvas_bounds;
        let (lx, ly) = base_point_to_canvas_px(300, 1.0, 0, 0, 394.0, -151.0);
        (b.origin, b.origin + point(px(lx as f32), px(ly as f32)))
    });
    assert!(origin.x > px(900.0), "检查器画布应在窗口右侧区域，实测 origin.x={:?}", origin.x);
    on_window(&handle, cx, |window, app| {
        window.dispatch_event(MouseDownEvent { position: wpos, button: MouseButton::Left, modifiers: Default::default(), click_count: 1, first_mouse: false }.to_platform_input(), app);
        window.dispatch_event(MouseUpEvent { position: wpos, button: MouseButton::Left, modifiers: Default::default(), click_count: 1 }.to_platform_input(), app);
    });
    on_window(&handle, cx, |window, app| { window.render_frame(app); });
    assert_eq!(view.read_with(cx, |this, _| this.stroke_edit.as_ref().unwrap().selected.len()), 1,
        "真实鼠标点击画布上的杂点应通过 hitbox 与 on_click 选中 1 块");
}
