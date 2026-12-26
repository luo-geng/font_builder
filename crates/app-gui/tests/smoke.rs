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
    for (id, expected) in [
        ("nav-印字帖", Step::Print),
        ("nav-收手迹", Step::Import),
        ("nav-看字导出", Step::Library),
        ("nav-起名字", Step::Name),
    ] {
        on_window(&handle, cx, |window, app| {
            window.click(id, app);
        });
        cx.update(|app| assert_eq!(view.read(app).step, expected, "点击 {id} 未切换步骤"));
    }
}
