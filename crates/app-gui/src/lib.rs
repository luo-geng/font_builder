use gpui_kit::prelude::*;
use gpui_kit::*;

mod actions;
mod logic;
mod page_import;
mod page_library;
mod page_name;
pub mod kerning_ui;
mod lru;
pub mod photo_sheet;
pub mod prompt_font_ui;
pub mod render_img;
pub mod schematic;
pub mod studio;
pub mod theme;
mod ui_parts;

pub use logic::{Filter, Step};
pub use studio::{StudioApp, starter_daily_chars, starter_small_chars};

gpui_kit::actions!(app_gui, [QuitApp]);

/// 统一注册「关闭窗口即退出」与快捷键退出（不加菜单、不在界面额外放按钮）：
/// - 原生窗口关闭按钮（macOS 左上角红叉，Windows / Linux 右上角 ×）：关闭最后一个窗口时退出整个进程，
///   不再只是关窗把进程留在 Dock 里；
/// - Mac `Cmd+Q`（Windows / Linux 兼容 `Ctrl+Q`）：全局快捷键直接退出。
pub fn setup_quit_behavior(cx: &mut App) {
    cx.on_action(|_: &QuitApp, cx| cx.quit());
    cx.bind_keys([
        KeyBinding::new("cmd-q", QuitApp, None),
        KeyBinding::new("ctrl-q", QuitApp, None),
    ]);
    // on_window_closed 返回的 Subscription 必须 detach 保活，否则临时变量 Drop 会立即退订。
    // 回调触发时被关窗口已从 cx.windows() 移除；列表为空说明最后一个窗口刚被关上。
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

use logic::Step as NavStep;
use theme::{CINNABAR, INK, MUTED, PAPER, PINE, RULE, SHEET, SOFT_PINE_BG};
use ui_parts::*;

impl StudioApp {
    fn render_top_bar(&self, cx: &mut Context<Self>) -> Div {
        div()
            .w_full().h(px(52.)).px(px(20.))
            .bg(rgb(SHEET)).border_b_1().border_color(rgb(RULE))
            .flex().items_center().justify_between()
            .child(
                div().flex().items_center().gap_3()
                    .child(img(crate::render_img::app_icon_image()).w(px(30.)).h(px(30.)))
                    .child(div().text_size(px(19.)).text_color(rgb(PINE)).font_weight(FontWeight::SEMIBOLD).child("手写字体工坊"))
                    .child(muted_text(self.project.as_ref().map(|p| format!("{} · {}", p.meta.family_zh, p.meta.ps_name)).unwrap_or_else(|| "本地离线 · 零 OCR".into()))),
            )
            .child(
                div().flex().items_center().gap_3()
                    .when(self.busy, |this| this.child(div().text_size(px(12.)).text_color(rgb(PINE)).child("后台处理中，界面仍可操作…")))
                    .child(primary_btn("btn-export-font", "导出字体 (.ttf)", self.busy || self.project.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.pick_export_ttf(cx)))),
            )
    }

    fn render_status_bar(&self) -> gpui_kit::Stateful<Div> {
        let (status_text, is_err) = self.status.clone().unwrap_or_default();
        div()
            .id("status-bar")
            .w_full().min_h(px(34.)).px(px(20.)).py(px(6.))
            .bg(rgb(if is_err { 0xFBECEA } else { SOFT_PINE_BG }))
            .flex().items_center().justify_between().gap_4()
            .child(div().text_size(px(12.)).text_color(rgb(if is_err { CINNABAR } else { INK })).child(status_text))
            .when(self.last_exported_font.is_some(), |d| {
                let path = self.last_exported_font.clone().unwrap();
                d.child(outline_btn("btn-reveal-ttf", "打开字体所在文件夹", false)
                    .on_click(move |_, _, cx| cx.reveal_path(&path)))
            })
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> Div {
        let mut steps_col = div().flex().flex_col().gap_2();
        for s in NavStep::ALL {
            let active = self.step == s;
            let btn = toggle_btn(SharedString::from(format!("nav-{}", s.label())), s.label(), false, active);
            steps_col = steps_col.child(
                div().w_full().flex().flex_col().gap_1()
                    .child(btn.w_full().on_click(cx.listener(move |this, _, _, cx| {
                        this.persist_live_adjust(cx);
                        this.step = s;
                        cx.notify();
                    })))
                    .when(active, |d| d.child(muted_text(s.hint()))),
            );
        }

        let (done_cnt, target_cnt) = (crate::logic::done_char_count(&self.glyphs), self.target_chars.len());
        let ratio = if target_cnt > 0 { (done_cnt as f32 / target_cnt as f32).min(1.0) } else { 0.0 };
        let progress_label = if target_cnt > 0 {
            format!("已写好 {done_cnt} / 目标 {target_cnt} 字")
        } else {
            format!("字库已有 {done_cnt} 字")
        };

        let sidebar = div()
            .w(px(216.)).h_full().bg(rgb(SHEET)).border_r_1().border_color(rgb(RULE))
            .flex().flex_col().justify_between().p(px(14.))
            .child(
                div().flex().flex_col().gap_3()
                    .child(
                        div().w_full().px(px(6.)).py(px(8.)).flex().flex_col().gap_2()
                            .child(div().text_size(px(14.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child(
                                self.project.as_ref().map(|p| p.meta.family_zh.clone()).unwrap_or_else(|| "还没有打开字体项目".into()),
                            ))
                            .child(muted_text(progress_label))
                            .child(div().w(px(170.)).h(px(4.)).bg(rgb(RULE)).rounded_full()
                                .child(sidebar_progress_bar(ratio, self.progress_anim))),
                    )
                    .child(steps_col),
            )
            .child(
                div().pt_2().flex().flex_col().gap_2()
                    .child(outline_btn("btn-open-help", "打印和扫描小贴士", false)
                        .on_click(cx.listener(|this, _, _, cx| { this.show_help_overlay = true; cx.notify(); })))
                    .child(
                        div().border_t_1().border_color(rgb(RULE)).pt_2().flex().flex_col().gap_1()
                            .child(div().flex().items_center().gap_2()
                                .child(img(crate::render_img::app_icon_image()).w(px(20.)).h(px(20.)))
                                .child(div().text_size(px(12.)).text_color(rgb(PINE)).font_weight(FontWeight::MEDIUM)
                                    .child(format!("手写字体工坊 v{}", env!("CARGO_PKG_VERSION")))))
                            .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child("把纸上的手写字做成能安装打字的字体。不自动猜字，全程本地离线。"))
                            .child(div().text_size(px(12.)).text_color(rgb(INK)).child("作者：骆庚"))
                            .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child("github.com/luo-geng/font_builder"))
                            .child(div().flex().gap_2().pt_1()
                                .child(outline_btn("btn-open-repo", "打开仓库", false)
                                    .on_click(|_, _, cx| cx.open_url("https://github.com/luo-geng/font_builder")))
                                .child(outline_btn("btn-copy-repo", "复制地址", false)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string("https://github.com/luo-geng/font_builder".into()));
                                        this.set_status("已复制仓库地址：https://github.com/luo-geng/font_builder", false, cx);
                                    })))),
                    ),
            );
        sidebar
    }

    fn render_help_card(&self, cx: &mut Context<Self>) -> AnyElement {
        modal_backdrop(
            div().flex().flex_col().gap_3()
                    .child(page_title("打印和扫描小贴士"))
                    .child(body_text("1. 打印时用 A4 纸，100% 缩放或「适应页面」都可以，但不要裁掉页面四角的黑色小方块。"))
                    .child(body_text("2. 写字时把字的底部落在格子里靠下的横基线附近，字的大小会照你纸上写的样子保留。"))
                    .child(body_text("3. 推荐 300 DPI 灰度或彩色模式扫描。不要用 1-bit 黑白二值模式，容易丢掉浅色细笔道。"))
                    .child(body_text("4. 想多写几次挑最好看的一笔？直接导入多张，默认会把新写法留作「第 2 次」，在单字检查器里一键切换。"))
                    .child(body_text("5. 临时只补一个字？在「收手迹」点「拍照补一个字」或直接拖入照片。别用红笔/橙笔写（红通道会把红色滤掉）；iPhone HEIC 照片先截图再粘贴。"))
                    .child(muted_text("提示字默认用霞鹜文楷（SIL Open Font License 1.1），也可在「印字帖」换本机其他字体；都只画矢量轮廓不嵌字体，任何阅读器都能显示。"))
                    .child(primary_btn("btn-help-ok", "知道了", false)
                        .on_click(cx.listener(|this, _, _, cx| { this.show_help_overlay = false; cx.notify(); })))
                    .into_any_element(),
        )
    }
}

impl Render for StudioApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 后台任务完成后需要 Window 才能同步滑块值/创建输入框的操作在这里执行
        if let Some(ch) = self.pending_slider_sync.take() {
            self.select_char(ch, window, cx);
        }
        self.flush_pending_photo_open(window, cx);

        let top_bar = self.render_top_bar(cx);
        let status_bar = self.render_status_bar();
        let sidebar = self.render_sidebar(cx);
        let page: AnyElement = match self.step {
            NavStep::Name => self.render_name_page(window, cx),
            NavStep::Print => self.render_print_page(window, cx),
            NavStep::Import => self.render_import_page(window, cx),
            NavStep::Library => self.render_library_page(window, cx),
        };

        let mut root = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(rgb(PAPER))
            .child(top_bar)
            .child(status_bar)
            .child(
                div().flex_1().min_h(px(0.)).flex()
                    .child(sidebar)
                    .child(div().flex_1().h_full().min_w(px(0.)).child(page)),
            );

        if self.show_help_overlay {
            root = root.child(self.render_help_card(cx));
        }
        if let Some(el) = self.render_photo_sheet_overlay(window, cx) {
            root = root.child(el);
        }
        if let Some(el) = self.render_prompt_font_picker_overlay(cx) {
            root = root.child(el);
        }

        root
    }
}

fn modal_backdrop(card_content: AnyElement) -> AnyElement {
    div()
        .id("modal-backdrop")
        .occlude()
        .absolute().inset_0()
        .bg(gpui_kit::rgba(0x1E2A3255))
        .flex().items_center().justify_center()
        .child(
            div().w(px(520.)).bg(rgb(SHEET)).rounded_md().p(px(28.))
                .shadow_lg()
                .child(card_content),
        )
        .into_any_element()
}

/// 自带卡片样式的宽面板覆盖层容器（只做半透明背板与居中，不限制卡片宽度）。
pub(crate) fn overlay_center(card_content: AnyElement) -> AnyElement {
    div()
        .occlude()
        .absolute().inset_0()
        .bg(gpui_kit::rgba(0x1E2A3255))
        .flex().items_center().justify_center()
        .child(card_content)
        .into_any_element()
}

/// 左栏进度条：收进新字时 320ms 平滑过渡宽度；平时静态渲染不播动画。
fn sidebar_progress_bar(ratio: f32, anim: Option<(f32, f32)>) -> AnyElement {
    let bar = div().w(px(170. * ratio)).h(px(4.)).bg(rgb(PINE)).rounded_full();
    match anim.filter(|(a, b)| (a - b).abs() > 0.0001) {
        Some((from_r, to_r)) => bar.with_animation(
            SharedString::from(format!("sidebar-progress-{to_r:.4}")),
            Animation::new(std::time::Duration::from_millis(320)).with_easing(ease_in_out),
            move |el: Div, d: f32| el.w(px(170. * (from_r + (to_r - from_r) * d))),
        ).into_any_element(),
        None => bar.into_any_element(),
    }
}

