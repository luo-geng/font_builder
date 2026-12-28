//! 「英文间距微调」面板的无头交互测试：按钮点击、手动覆盖持久化、重算推荐不冲手动值。

use std::time::Duration;

use app_gui::{Step, StudioApp};
use core_model::{ConflictPolicy, ImportItem, Project, kerning_key};
use gpui_kit::base::Root;
use gpui_kit::test::{TestAppContextExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, TestAppContext, Window, WindowHandle, px, size};

fn on_window(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
    let h: AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap();
}

#[gpui_kit::test]
async fn kerning_panel_persists_manual_and_keeps_it_across_auto_regen(cx: &mut TestAppContext) {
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
    let view: Entity<StudioApp> = holder.unwrap();

    // 建项目并塞入两个简单字形 T / o（SVG 轮廓可正常矢量化回读）
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, _| {
            this.save_dir = tmp.path().to_path_buf();
            this.recent_store_path = tmp.path().join("recent_projects.json");
        });
        window.render_frame(app);
        window.click("btn-top-new-project", app);
        window.render_frame(app);
        window.click("btn-create-small", app);
        window.render_frame(app);
    });

    let mut bez = kurbo::BezPath::new();
    bez.move_to((80.0, 0.0)); bez.line_to((320.0, 0.0)); bez.line_to((320.0, 640.0)); bez.line_to((80.0, 640.0)); bez.close_path();
    let svg = core_vector::write_glyph_svg(&bez, core_vector::SVG_BASELINE_Y);
    view.update(cx, |this, cx| {
        let proj = this.project.clone().unwrap();
        for (i, ch) in ['T', 'o'].into_iter().enumerate() {
            proj.merge_glyphs(vec![ImportItem {
                ch, svg: svg.clone(),
                source_pdf_sha256: format!("sha{i}"), page_id: format!("TEST-{i}"), preset_id: "test".into(),
                default_advance: 560,
            }], ConflictPolicy::KeepAsCandidate).unwrap();
        }
        this.refresh_from_project();
        this.step = Step::Library;
        cx.notify();
    });
    on_window(&handle, cx, |window, app| { window.render_frame(app); });

    // 展开「英文间距微调」面板
    on_window(&handle, cx, |window, app| {
        window.click("btn-toggle-kerning", app);
        window.render_frame(app);
    });
    assert!(view.read_with(cx, |this, _| this.show_kerning_panel));

    // 默认左右框已是 T / o：点两次「收紧 20」
    let rev0 = view.read_with(cx, |this, _| this.kerning_rev);
    on_window(&handle, cx, |window, app| {
        window.click("btn-kern-tighter", app);
        window.render_frame(app);
        window.click("btn-kern-tighter", app);
        window.render_frame(app);
    });
    let manual_val = view.read_with(cx, |this, _| this.kerning.pair_value('T', 'o'));
    assert_eq!(manual_val, (-40, "手动"), "点两次收紧 20 后应为手动 -40");
    let rev1 = view.read_with(cx, |this, _| this.kerning_rev);
    assert!(rev1 > rev0, "修改后 kerning_rev 必须递增使预览缓存刷新");
    let disk_kd = view.read_with(cx, |this, _| this.project.as_ref().unwrap().load_kerning());
    assert_eq!(disk_kd.unwrap().manual.get(&kerning_key('T', 'o')), Some(&-40), "kerning.json 必须持久化保存 manual=-40");

    // 点「按笔迹生成推荐」后台跑完后，manual=-40 必须原样保留
    on_window(&handle, cx, |window, app| {
        window.click("btn-kerning-auto", app);
    });
    let h_any: AnyWindowHandle = handle.into();
    cx.wait_for(h_any, Duration::from_secs(30), |_, app| !view.read(app).busy).await;
    let after_auto = view.read_with(cx, |this, _| this.kerning.clone());
    assert_eq!(after_auto.manual.get(&kerning_key('T', 'o')), Some(&-40), "重算推荐绝不能冲掉用户手动调过的字对");
    assert_eq!(after_auto.pair_value('T', 'o').0, -40);

    // 总开关关掉后生效表为空且落盘；再打开恢复
    on_window(&handle, cx, |window, app| {
        window.click("btn-kerning-toggle-on", app);
        window.render_frame(app);
    });
    assert!(view.read_with(cx, |this, _| this.kerning_char_map().is_empty()));
    let reload = Project::open(view.read_with(cx, |this, _| this.project.as_ref().unwrap().root.clone())).unwrap().load_kerning().unwrap();
    assert!(!reload.enabled, "关闭状态必须持久化到磁盘");
}
