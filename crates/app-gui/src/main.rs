use app_gui::{StudioApp, theme::apply_theme};
use gpui_kit::*;

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            apply_theme(cx);

            let bounds = Bounds {
                origin: point(px(80.0), px(50.0)),
                size: size(px(1200.0), px(780.0)),
            };
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1060.0), px(680.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("手写字体工坊".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| StudioApp::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
