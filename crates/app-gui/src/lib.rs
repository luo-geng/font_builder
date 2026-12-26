use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::Input;

mod actions;
mod logic;
mod page_import;
mod page_library;
mod page_name;
pub mod render_img;
pub mod schematic;
pub mod studio;
pub mod theme;
mod ui_parts;

pub use logic::{Filter, Step};
pub use studio::{AppModal, StudioApp, starter_daily_chars, starter_small_chars};

use logic::Step as NavStep;
use theme::{CINNABAR, INK, PAPER, PINE, RULE, SHEET, SOFT_PINE_BG};
use ui_parts::*;

impl Render for StudioApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 后台任务完成后需要 Window 才能同步滑块值的操作在这里执行
        if let Some(ch) = self.pending_slider_sync.take() {
            self.select_char(ch, window, cx);
        }

        // 顶栏
        let top_bar = div()
            .w_full().h(px(52.)).px(px(20.))
            .bg(rgb(SHEET)).border_b_1().border_color(rgb(RULE))
            .flex().items_center().justify_between()
            .child(
                div().flex().items_baseline().gap_4()
                    .child(div().text_size(px(19.)).text_color(rgb(PINE)).font_weight(FontWeight::SEMIBOLD).child("手写字体工坊"))
                    .child(muted_text(self.project.as_ref().map(|p| format!("{} · {}", p.meta.family_zh, p.meta.ps_name)).unwrap_or_else(|| "本地离线 · 零 OCR".into()))),
            )
            .child(
                div().flex().items_center().gap_3()
                    .when(self.busy, |this| this.child(div().text_size(px(12.)).text_color(rgb(PINE)).child("后台处理中，界面仍可操作…")))
                    .child(primary_btn("btn-export-font", "导出字体 (.ttf)", self.busy || self.project.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.pick_export_ttf(cx)))),
            );

        // 底部常驻状态条（写动作对应结果，不弹一闪而过的提示）
        let (status_text, is_err) = self.status.clone().unwrap_or_default();
        let status_bar = div()
            .id("status-bar")
            .w_full().min_h(px(34.)).px(px(20.)).py(px(6.))
            .bg(rgb(if is_err { 0xFBECEA } else { SOFT_PINE_BG }))
            .flex().items_center().justify_between().gap_4()
            .child(div().text_size(px(12.)).text_color(rgb(if is_err { CINNABAR } else { INK })).child(status_text))
            .when(self.last_exported_font.is_some(), |d| {
                let path = self.last_exported_font.clone().unwrap();
                d.child(outline_btn("btn-reveal-ttf", "打开字体所在文件夹", false)
                    .on_click(move |_, _, cx| cx.reveal_path(&path)))
            });

        // 左侧四步导航（Button 自带键盘焦点、无障碍与测试注册）
        let mut steps_col = div().flex().flex_col().gap_2();
        for s in NavStep::ALL {
            let active = self.step == s;
            let btn = if active {
                primary_btn(SharedString::from(format!("nav-{}", s.label())), s.label(), false)
            } else {
                outline_btn(SharedString::from(format!("nav-{}", s.label())), s.label(), false)
            };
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

        let (done_cnt, target_cnt) = {
            let done = self.glyphs.values().filter(|e| e.active_candidate().is_some()).count();
            let target = self.target_chars.len();
            (done, target)
        };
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
                                .child(div().w(px(170. * ratio)).h(px(4.)).bg(rgb(PINE)).rounded_full())),
                    )
                    .child(steps_col),
            )
            .child(
                div().pt_2()
                    .child(outline_btn("btn-open-help", "打印和扫描小贴士", false)
                        .on_click(cx.listener(|this, _, _, cx| { this.show_help_overlay = true; cx.notify(); }))),
            );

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

        // 覆盖层：帮助说明
        if self.show_help_overlay {
            root = root.child(modal_backdrop(
                "btn-close-help",
                div().flex().flex_col().gap_3()
                    .child(page_title("打印和扫描小贴士"))
                    .child(body_text("1. 打印时用 A4 纸，100% 缩放或「适应页面」都可以，但不要裁掉页面四角的黑色小方块。"))
                    .child(body_text("2. 写字时把字的底部落在格子里靠下的横基线附近，字的大小会照你纸上写的样子保留。"))
                    .child(body_text("3. 推荐 300 DPI 灰度或彩色模式扫描。不要用 1-bit 黑白二值模式，容易丢掉浅色细笔道。"))
                    .child(body_text("4. 想多写几次挑最好看的一笔？直接导入多张，默认会把新写法留作「第 2 次」，在单字检查器里一键切换。"))
                    .child(muted_text("提示字采用霞鹜文楷字形绘制为矢量图形（SIL Open Font License 1.1），任何 PDF 阅读器都能显示。"))
                    .child(primary_btn("btn-help-ok", "知道了", false)
                        .on_click(cx.listener(|this, _, _, cx| { this.show_help_overlay = false; cx.notify(); })))
                    .into_any_element(),
            ));
        }

        // 覆盖层：单图替换确认（必须用户确认字符）
        if let Some(AppModal::ReplaceImage { image_path }) = self.modal.clone() {
            let fname = image_path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            root = root.child(modal_backdrop(
                "modal-cancel-backdrop",
                div().flex().flex_col().gap_3()
                    .child(section_title("确认图片对应的字符"))
                    .child(body_text(format!("图片「{fname}」会被放进字体里。")))
                    .child(muted_text("请确认图片里写的就是下面输入的这个字。软件不会自动识别图片文字。"))
                    .child(Input::new(&self.replace_input).id("input-replace-char"))
                    .child(div().flex().gap_3().pt_2()
                        .child(primary_btn("modal-confirm-replace", "确认并替换", false)
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_replace_image(cx))))
                        .child(outline_btn("modal-cancel-replace", "取消", false)
                            .on_click(cx.listener(|this, _, _, cx| { this.modal = None; cx.notify(); }))),
                    )
                    .into_any_element(),
            ));
        }

        root
    }
}

fn modal_backdrop(_id: &str, card_content: AnyElement) -> AnyElement {
    div()
        .id("modal-backdrop")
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

