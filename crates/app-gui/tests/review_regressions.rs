//! 回归测试：校样去字间距自动字宽与中心缩放、恢复默认、Kerning 保存失败原子性。

use std::time::Duration;

use app_gui::{Step, StudioApp};
use core_model::{ConflictPolicy, ImportItem, codepoint_key};
use gpui_kit::base::Root;
use gpui_kit::component::slider::{SliderState, SliderValue};
use gpui_kit::test::{TestAppContextExt, TestWindowExt};
use kurbo::Shape;
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, TestAppContext, Window, WindowHandle, px, size};

fn on_window(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
    let h: AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap();
}

fn open_project_studio(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<StudioApp>, tempfile::TempDir) {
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
        view.update(app, |this, _| {
            this.save_dir = tmp.path().join("projects");
            this.recent_store_path = tmp.path().join("recent_projects.json");
        });
        window.render_frame(app);
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        window.click("btn-create-small", app);
        window.render_frame(app);
    });
    (handle, view, tmp)
}

fn single(v: SliderValue) -> f32 {
    match v { SliderValue::Single(x) => x, SliderValue::Range(a, _) => a }
}

fn bbox_of(b: &kurbo::BezPath) -> kurbo::Rect {
    b.bounding_box()
}

#[gpui_kit::test]
async fn photo_sheet_without_adv_slider_uses_natural_centered_width_and_center_scale(cx: &mut TestAppContext) {
    let (handle, view, tmp) = open_project_studio(cx);

    // 画一个不对称矩形（宽 120、高 180）当手写的 'o'
    let photo = tmp.path().join("rect_o.png");
    let mut img = image::RgbImage::from_pixel(400, 400, image::Rgb([252, 252, 250]));
    for y in 110..290 {
        for x in 140..260 { img.put_pixel(x, y, image::Rgb([24, 28, 34])); }
    }
    img.save(&photo).unwrap();

    view.update(cx, |this, cx| this.start_photo_sheet_from_file(photo, Some('o'), cx));
    let h_any: AnyWindowHandle = handle.into();
    cx.wait_for(h_any, Duration::from_secs(30), |w, app| {
        w.render_frame(app);
        view.read(app).photo_sheet.is_some()
    }).await;

    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-photo-commit", app);
    });
    cx.wait_for(h_any, Duration::from_secs(30), |_w, app| {
        !view.read(app).busy && view.read(app).photo_sheet.is_none()
    }).await;

    let (entry_adv, entry_sc, entry_ox, entry_oy, base_bez) = view.read_with(cx, |this, _| {
        let p = this.project.as_ref().unwrap();
        let e = this.glyphs.get(&codepoint_key('o')).unwrap().clone();
        let cand = e.active_candidate().unwrap();
        let svg = std::fs::read_to_string(p.root.join(&cand.svg_path)).unwrap();
        (e.advance_width, e.scale, e.offset_x, e.offset_y, core_vector::svg_to_bez(&svg).unwrap())
    });
    let base_bb = bbox_of(&base_bez);
    assert_eq!((entry_sc, entry_ox, entry_oy), (1.0, 0, 0), "无字间距滑块后新拍照条目保持默认 scale/offset");
    assert!((entry_adv as f64 - (base_bb.width() + 90.0)).abs() < 2.0,
        "字宽自动取墨迹宽 + 左右 45：adv={entry_adv}, 墨迹宽={}", base_bb.width());
    let center_x = (base_bb.min_x() + base_bb.max_x()) / 2.0;
    assert!((center_x - entry_adv as f64 / 2.0).abs() < 3.0, "半角字墨迹中心应落在自身字宽中线上，实测 {center_x}");

    // 检查器改大小直接绕墨迹中心：把大小滑块设为 260%，另外两个滑块数值必须保持不变、墨迹中心不动
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.select_char('o', window, cx);
        });
        this_off_s_scale_set(&view, app, window, 2.6);
        window.render_frame(app);
    });
    on_window(&handle, cx, |_window, app| {
        view.update(app, |this, app_cx| {
            let ox = view_off(&this.s_offx, app_cx);
            let oy = view_off(&this.s_offy, app_cx);
            let sc_now = slider_val(&this.s_scale, app_cx);
            assert_eq!((ox, oy), (0, 0), "拖大小滑块不允许再改写高低/左右滑块的数值");
            assert!((sc_now - 2.6).abs() < 1e-4);
            let bb_after = bbox_of(&core_font::apply_adjustment(&base_bez, sc_now, ox, oy));
            let after_cx = (bb_after.min_x() + bb_after.max_x()) / 2.0;
            let after_cy = (bb_after.min_y() + bb_after.max_y()) / 2.0;
            let before_cx = (base_bb.min_x() + base_bb.max_x()) / 2.0;
            let before_cy = (base_bb.min_y() + base_bb.max_y()) / 2.0;
            assert!((after_cx - before_cx).abs() < 2.0 && (after_cy - before_cy).abs() < 2.0,
                "放大到 260% 后墨迹中心应原地不动：({after_cx:.1},{after_cy:.1}) vs ({before_cx:.1},{before_cy:.1})");
            let (adv_now, ..) = this.current_adjust_for('o', app_cx);
            assert_eq!(adv_now, entry_adv, "改大小滑块不改变字宽");
        });
    });
}

fn this_off_s_scale_set(view: &Entity<StudioApp>, app: &mut App, window: &mut Window, v: f32) {
    view.update(app, |this, cx| {
        let s = this.s_scale.clone();
        s.update(cx, |st, cx| st.set_value(v, window, cx));
    });
}

fn view_off(e: &Entity<SliderState>, app: &App) -> i16 {
    single(e.read(app).value()).round() as i16
}

fn slider_val(e: &Entity<SliderState>, app: &App) -> f32 {
    single(e.read(app).value())
}

#[gpui_kit::test]
async fn reset_adjust_preserves_visual_shape_and_natural_width(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_project_studio(cx);

    // 一个墨迹宽 700 的宽字 'W'，并叠加 scale=1.3、偏移 (60, -20)（含已有逆补偿后的 entry 参数场景）
    let mut bez = kurbo::BezPath::new();
    bez.move_to((0.0, 0.0)); bez.line_to((700.0, 0.0)); bez.line_to((700.0, 680.0)); bez.line_to((0.0, 680.0)); bez.close_path();
    let svg = core_vector::write_glyph_svg(&bez, core_vector::SVG_BASELINE_Y);
    view.update(cx, |this, _| {
        let p = this.project.clone().unwrap();
        p.merge_glyphs(vec![ImportItem {
            ch: 'W', svg,
            source_pdf_sha256: "sha-w".into(), page_id: "PAGE-W".into(),
            preset_id: "test".into(), default_advance: 790,
        }], ConflictPolicy::KeepAsCandidate).unwrap();
        p.update_adjustment('W', Some(790), Some(60), Some(-20), Some(1.3)).unwrap();
        this.refresh_from_project();
    });
    on_window(&handle, cx, |window, app| { window.render_frame(app); });

    let check_reset = |handle: &WindowHandle<Root>, cx: &mut TestAppContext| {
        let before_bb = on_window_ret(handle, cx, |_window, app| {
            view.update(app, |this, _| {
                let (ox, oy, sc) = { let e = this.glyphs.get(&codepoint_key('W')).unwrap(); (e.offset_x, e.offset_y, e.scale) };
                let base = this.active_bez('W').unwrap();
                bbox_of(&core_font::apply_adjustment(&base, sc, ox, oy))
            })
        });
        on_window(&handle, cx, |window, app| {
            view.update(app, |this, cx| this.reset_adjust_for('W', window, cx));
            window.render_frame(app);
        });
        let (after_bb, e_adv, e_sc, e_ox, e_oy) = on_window_ret(handle, cx, |_window, app| {
            view.update(app, |this, _| {
                let (adv, ox, oy, sc) = { let e = this.glyphs.get(&codepoint_key('W')).unwrap(); (e.advance_width, e.offset_x, e.offset_y, e.scale) };
                let base = this.active_bez('W').unwrap();
                (bbox_of(&core_font::apply_adjustment(&base, sc, ox, oy)), adv, sc, ox, oy)
            })
        });
            assert_eq!((e_sc, e_ox, e_oy), (1.0, 0, 0), "恢复默认后 scale/offset 应归零");
        for (name, a, b) in [("min_x", before_bb.min_x(), after_bb.min_x()), ("max_x", before_bb.max_x(), after_bb.max_x()),
                             ("min_y", before_bb.min_y(), after_bb.min_y()), ("max_y", before_bb.max_y(), after_bb.max_y())] {
            assert!((a - b).abs() < 2.0, "恢复默认前后字形轮廓不得改变：{name} 前={a:.2} 后={b:.2}");
        }
        assert!(e_adv as f64 >= (after_bb.width() + 80.0) - 2.0,
            "半角恢复默认自然字宽 ({e_adv}) 必须不小于墨迹宽 ({:.1}) + 边距，防压邻字", after_bb.width());
    };

    check_reset(&handle, cx);
    assert!(view.read_with(cx, |this, _| this.glyphs.get(&codepoint_key('W')).unwrap().advance_width) > 900, "宽 910 的字恢复默认字宽应约 1000 而非 500");

    // 再模拟「字间距改过 + 大小缩小」的逆补偿场景再恢复一次
    view.update(cx, |this, _| {
        this.project.as_ref().unwrap().update_adjustment('W', Some(620), Some(40), Some(30), Some(0.8)).unwrap();
        this.refresh_from_project();
    });
    on_window(&handle, cx, |window, app| { window.render_frame(app); });
    check_reset(&handle, cx);
}

fn on_window_ret<T>(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App) -> T) -> T {
    let h: AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap()
}

#[gpui_kit::test]
async fn kerning_save_failure_keeps_memory_and_rev_unchanged(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_project_studio(cx);

    let mut bez = kurbo::BezPath::new();
    bez.move_to((80.0, 0.0)); bez.line_to((320.0, 0.0)); bez.line_to((320.0, 640.0)); bez.line_to((80.0, 640.0)); bez.close_path();
    let svg = core_vector::write_glyph_svg(&bez, core_vector::SVG_BASELINE_Y);
    view.update(cx, |this, _| {
        let proj = this.project.clone().unwrap();
        for (i, ch) in ['T', 'o'].into_iter().enumerate() {
            proj.merge_glyphs(vec![ImportItem {
                ch, svg: svg.clone(),
                source_pdf_sha256: format!("sha{i}"), page_id: format!("T-{i}"), preset_id: "test".into(),
                default_advance: 560,
            }], ConflictPolicy::KeepAsCandidate).unwrap();
        }
        this.refresh_from_project();
        this.step = Step::Library;
    });
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-toggle-kerning", app);
        window.render_frame(app);
        window.click("btn-kern-tighter", app); // 第一次正常落盘
        window.render_frame(app);
    });
    assert_eq!(view.read_with(cx, |this, _| this.kerning.pair_value('T', 'o').0), -20);

    // 把 kerning.json 路径换成同名目录，rename 文件到目录上必失败（跨平台稳定，不受 root 权限影响）
    let root = view.read_with(cx, |this, _| this.project.as_ref().unwrap().root.clone());
    std::fs::remove_file(root.join("kerning.json")).unwrap();
    let _ = std::fs::remove_file(root.join("kerning.json.bak"));
    std::fs::create_dir(root.join("kerning.json")).unwrap();

    let (kd_before, rev_before) = view.read_with(cx, |this, _| (this.kerning.clone(), this.kerning_rev));
    on_window(&handle, cx, |window, app| {
        window.click("btn-kern-tighter", app);
        window.render_frame(app);
    });

    let (kd_after, rev_after, status) = view.read_with(cx, |this, _| (this.kerning.clone(), this.kerning_rev, this.status.clone()));
    assert_eq!(kd_after, kd_before, "保存失败时内存中的 Kerning 配置不得改变（否则界面/预览与磁盘不一致）");
    assert_eq!(rev_after, rev_before, "保存失败时 kerning_rev 不得递增");
    let st = status.expect("保存失败应在状态栏报错");
    assert!(st.1 && st.0.contains("保存英文间距设置失败"), "状态栏应直说保存失败，实际 {:?}", st);
}
