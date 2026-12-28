use gpui_kit::prelude::*;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::input::Input;
use gpui_kit::*;

mod actions;
mod logic;
mod page_import;
mod page_library;
mod page_print;
mod project_manager;
pub mod kerning_ui;
mod lru;
pub mod photo_sheet;
pub mod prompt_font_ui;
pub mod render_img;
pub mod schematic;
pub mod studio;
mod stroke_edit;
pub mod theme;
mod ui_parts;

pub use logic::{BatchKey, BatchSummary, Filter, Step};
pub use studio::{StudioApp, starter_chars};

gpui_kit::actions!(app_gui, [QuitApp]);

// GitHub 官方 Octocat 标识（24×24 矢量路径），左栏作者旁作仓库直达图标，点击打开仓库。
const GITHUB_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"/></svg>"##;
// 信封描边图标（24×24 网格，松绿描边），与 GitHub 图标构成同一视觉量级的联系方式标识。
const ENVELOPE_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2" fill="none" stroke="#1F4D3A" stroke-width="1.8"/><path d="m3 7 9 6 9-6" fill="none" stroke="#1F4D3A" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
// 小房子主页图标（24×24 网格，松绿描边），作者旁点击直达个人主页。
const HOME_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="m3 10 9-7 9 7v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="none" stroke="#1F4D3A" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/><path d="M9 22v-8h6v8" fill="none" stroke="#1F4D3A" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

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
        // 未打开项目时导出按钮退为描边样式，不让禁用的深绿块压在顶栏抢视觉
        let export_btn: gpui_kit::component::button::Button = if self.project.is_some() {
            primary_btn("btn-export-font", "导出字体 (.ttf)", self.busy)
                .on_click(cx.listener(|this, _, _, cx| this.pick_export_ttf(cx)))
        } else {
            compact_btn("btn-export-font", "导出字体 (.ttf)", true)
        };

        // 顶栏直接内联改当前项目名（「起名字」不占单独步骤页）：标签「中文/英文」+ 两个固定宽输入框 + 保存按钮。
        // 宽度预算：左侧约 610px + 右侧约 330px（含「处理中…」）= 约 940px < 1060 最小窗口内宽 1020px，不用藏按钮。
        let no_proj_busy = self.project.is_none() || self.busy;
        let (zh_v, en_v) = (
            self.rename_zh.read(cx).value().to_string(),
            self.rename_en.read(cx).value().to_string(),
        );
        let dirty = match &self.project {
            Some(p) => zh_v.trim() != p.meta.family_zh || en_v.trim() != p.meta.family_en,
            None => false,
        };
        let save_disabled = no_proj_busy || !dirty || (zh_v.trim().is_empty() && en_v.trim().is_empty());

        div()
            .w_full().h(px(52.)).px(px(20.))
            .bg(rgb(SHEET)).border_b_1().border_color(rgb(RULE))
            .flex().items_center().justify_between().gap_3()
            .child(
                div().flex_none().flex().items_center().gap_2()
                    .child(img(crate::render_img::app_icon_image()).flex_none().w(px(28.)).h(px(28.)))
                    .child(div().flex_none().text_size(px(18.)).text_color(rgb(PINE)).font_weight(FontWeight::SEMIBOLD).child("手写字体工坊"))
                    .child(div().flex_none().w(px(1.)).h(px(16.)).mx(px(4.)).bg(rgb(RULE)))
                    .child(
                        // GPUI 普通 div 不可聚焦，点页面空白不会自动让 Input 失焦；在输入组外套 on_mouse_down_out 显式释放焦点。
                        // Capture 阶段触发：先释放名字框焦点，再让被点中的其他可聚焦输入框正常拿焦点（互不冲突）。
                        div().flex().items_center().gap_2()
                            .child(div().flex_none().text_size(px(12.)).text_color(rgb(MUTED)).child("中文"))
                            .child(div().w(px(126.)).flex_none().child(Input::new(&self.rename_zh).id("input-rename-zh").disabled(no_proj_busy)))
                            .child(div().flex_none().text_size(px(12.)).text_color(rgb(MUTED)).child("英文"))
                            .child(div().w(px(134.)).flex_none().child(Input::new(&self.rename_en).id("input-rename-en").disabled(no_proj_busy)))
                            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                                let zh_fh = this.rename_zh.read(cx).focus_handle(cx);
                                let en_fh = this.rename_en.read(cx).focus_handle(cx);
                                if zh_fh.is_focused(window) || en_fh.is_focused(window) {
                                    window.blur(cx);
                                }
                            })),
                    )
                    .child(primary_btn("btn-save-project-names", "保存名称", save_disabled).compact().flex_none()
                        .on_click(cx.listener(|this, _, window, cx| this.save_project_names(window, cx)))),
            )
            .child(
                div().flex_none().flex().items_center().gap_2()
                    .when(self.busy, |this| this.child(div().text_size(px(12.)).text_color(rgb(PINE)).child("处理中…")))
                    .child(compact_btn("btn-top-open-project", "打开项目", self.busy)
                        .on_click(cx.listener(|this, _, _, cx| this.open_project_manager(cx))))
                    .child(compact_btn("btn-top-new-project", "新建项目", self.busy)
                        .on_click(cx.listener(|this, _, _, cx| this.open_new_project_form(cx))))
                    .child(export_btn),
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
        let mut steps_col = div().flex().flex_col().gap_1();
        for s in NavStep::ALL {
            let active = self.step == s;
            // 每项外层固定高度并叠左侧松绿书签指示条，选中/未选中行高完全一致、切页不跳动
            let item = div().w_full().h(px(36.)).relative().flex().items_center()
                .child(nav_step_btn(SharedString::from(format!("nav-{}", s.label())), s.label(), active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.persist_live_adjust(cx);
                        this.step = s;
                        cx.notify();
                    })))
                .when(active, |d| {
                    d.child(div().absolute().left(px(4.)).top(px(8.)).w(px(3.)).h(px(20.)).rounded_full().bg(rgb(PINE)))
                });
            steps_col = steps_col.child(item);
        }

        let sidebar = div()
            .w(px(216.)).h_full().bg(rgb(SHEET)).border_r_1().border_color(rgb(RULE))
            .flex().flex_col().justify_between().p(px(14.))
            .child(
                div().flex().flex_col().gap_3()
                    .child(steps_col)
                    .child(sidebar_steps(self.step.side_steps())),
            )
            .child(
                div().pt_2().flex().flex_col().gap_2()
                    .child(
                        div().flex().items_center()
                            .child(compact_btn("btn-open-help", "打印和扫描小贴士", false)
                                .on_click(cx.listener(|this, _, _, cx| { this.show_help_overlay = true; cx.notify(); }))),
                    )
                    .child(
                        div().border_t_1().border_color(rgb(RULE)).pt_3().flex().flex_col()
                            // ① 产品标识行：图标 + 名称 + 版本号同一基线层级
                            .child(
                                div().flex().items_center().gap_2()
                                    .child(img(crate::render_img::app_icon_image()).w(px(20.)).h(px(20.)))
                                    .child(div().text_size(px(13.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child("手写字体工坊"))
                                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(format!("v{}", env!("CARGO_PKG_VERSION")))),
                            )
                            // ② 一句话简介：与标题拉开 4px，安静退后
                            .child(
                                div().pt_1().text_size(px(12.)).text_color(rgb(MUTED))
                                    .child("把纸上的手写字做成能安装打字的字体，不自动猜字，全程本地离线。"),
                            )
                            // ③ 一行铺两行组：左「反馈：+ GitHub/邮箱图标」，右「作者：+ 主页图标 + 骆庚」，justify_between 中间留白
                            .child({
                                let row = div().pt_2().h(px(26.)).flex().items_center();
                                if self.email_copied {
                                    row.child(
                                        div().text_size(px(12.)).text_color(rgb(PINE))
                                            .font_weight(FontWeight::MEDIUM).whitespace_nowrap()
                                            .child("已复制邮箱：rogan.luo@qq.com"),
                                    )
                                } else {
                                    row.justify_between()
                                        .child(
                                            div().flex().items_center().gap_1()
                                                .child(div().text_size(px(12.)).text_color(rgb(INK)).child("反馈："))
                                                .child(
                                                    gpui_kit::component::button::Button::new("btn-github-issues")
                                                        .text()
                                                        .accessibility_label("前往 GitHub Issues 反馈问题")
                                                        .w(px(22.)).h(px(22.)).rounded(px(4.))
                                                        .on_click(|_, _, cx| cx.open_url("https://github.com/luo-geng/font_builder/issues"))
                                                        .child(
                                                            div().w(px(22.)).h(px(22.)).flex().items_center().justify_center()
                                                                .child(svg().data(GITHUB_ICON_SVG).w(px(15.)).h(px(15.)).text_color(rgb(INK))),
                                                        ),
                                                )
                                                .child(
                                                    gpui_kit::component::button::Button::new("btn-copy-email")
                                                        .text()
                                                        .accessibility_label("复制反馈邮箱")
                                                        .w(px(22.)).h(px(22.)).rounded(px(4.))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            cx.write_to_clipboard(ClipboardItem::new_string("rogan.luo@qq.com".into()));
                                                            this.email_copied = true;
                                                            this.email_copy_seq += 1;
                                                            let seq = this.email_copy_seq;
                                                            let me = cx.entity();
                                                            cx.spawn(async move |_weak, acx: &mut gpui_kit::AsyncApp| {
                                                                acx.background_executor().timer(std::time::Duration::from_millis(1600)).await;
                                                                me.update(acx, |this, cx| {
                                                                    if this.email_copy_seq == seq {
                                                                        this.email_copied = false;
                                                                        cx.notify();
                                                                    }
                                                                });
                                                            }).detach();
                                                            this.set_status("已复制邮箱：rogan.luo@qq.com", false, cx);
                                                        }))
                                                        .child(
                                                            div().w(px(22.)).h(px(22.)).flex().items_center().justify_center()
                                                                .child(svg().data(ENVELOPE_ICON_SVG).w(px(15.)).h(px(15.)).flex_none().text_color(rgb(PINE))),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div().flex().items_center().gap_1()
                                                .child(div().text_size(px(12.)).text_color(rgb(INK)).child("作者："))
                                                .child(
                                                    gpui_kit::component::button::Button::new("btn-open-homepage")
                                                        .text()
                                                        .accessibility_label("打开作者主页 u-map.cn")
                                                        .w(px(22.)).h(px(22.)).rounded(px(4.))
                                                        .on_click(|_, _, cx| cx.open_url("https://u-map.cn"))
                                                        .child(
                                                            div().w(px(22.)).h(px(22.)).flex().items_center().justify_center()
                                                                .child(svg().data(HOME_ICON_SVG).w(px(15.)).h(px(15.)).text_color(rgb(PINE))),
                                                        ),
                                                )
                                                .child(div().text_size(px(12.)).text_color(rgb(INK)).child("骆庚")),
                                        )
                                }
                            }),
                    ),
            );
        sidebar
    }

    fn render_help_card(&self, cx: &mut Context<Self>) -> AnyElement {
        modal_backdrop(
            div().flex().flex_col().gap_3()
                    .child(page_title("打印和扫描小贴士"))
                    .child(body_text("1. 打印时用 A4 纸，100% 缩放或「适应页面」都可以，但不要裁掉页面四角的黑色小方块。黑白打印机用普通「灰度/黑白」模式即可，不要开「纯黑白文本二值化/线条增强」模式。"))
                    .child(body_text("2. 字帖最上方印了写法提示。格子里靠下、稍深的横虚线是落笔基线（字底落在它附近），更浅的十字虚线只帮定位，扫描后都会自动消失。"))
                    .child(body_text("3. 推荐 300–600 DPI 彩色或 8-bit 灰度扫描。不要用 1-bit 黑白二值模式扫描，会把辅助线打成脏线。"))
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
            self.sync_selected_slider_ui(ch, window, cx);
        }
        self.flush_pending_batch_slider_reset(window, cx);
        self.flush_pending_photo_open(window, cx);
        self.flush_pending_rename_sync(window, cx);
        self.flush_pending_chars_clear(window, cx);
        if std::mem::take(&mut self.pending_name_save) {
            self.save_project_names(window, cx);
        }

        let top_bar = self.render_top_bar(cx);
        let status_bar = self.render_status_bar();
        let sidebar = self.render_sidebar(cx);
        let page: AnyElement = match self.step {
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
        if let Some(el) = self.render_new_project_modal(cx) {
            root = root.child(el);
        }
        if let Some(el) = self.render_project_manager_overlay(cx) {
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


