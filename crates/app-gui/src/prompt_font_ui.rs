//! 「印字帖」页的提示字体选择面板：列出本机含中文字形的字体，或手动选 .ttf/.otf/.ttc 字体文件。
//! 只在 PDF 里画矢量字形轮廓（不嵌入字体文件）；选择结果存到 project.json，本项目的补字帖沿用。

use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;

use core_model::Project;
use core_template::{
    LocalFontItem, list_system_cjk_fonts, local_font_from_file, system_default_cjk_font,
};

use crate::studio::StudioApp;
use crate::theme::{INK, PINE, RULE, SHEET, SOFT_PINE_BG};
use crate::ui_parts::{muted_text, outline_btn, page_title, section_title, toggle_btn};

pub struct PromptFontPicker {
    pub fonts: Vec<LocalFontItem>,
    pub sys_default: Option<LocalFontItem>,
    pub filter: Entity<InputState>,
    pub loading: bool,
    pub scroll: ScrollHandle,
    pub _subs: Vec<Subscription>,
}

impl StudioApp {
    pub fn open_prompt_font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt_font_picker.is_some() { return; }
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("输入字体名过滤（如：楷、Song、Noto）"));
        let sub = cx.subscribe(&filter, |_this: &mut Self, _e, _ev: &InputEvent, cx| cx.notify());
        self.prompt_font_picker = Some(PromptFontPicker {
            fonts: Vec::new(), sys_default: None, filter, loading: true, scroll: ScrollHandle::default(), _subs: vec![sub],
        });
        // 枚举系统字体目录在后台线程做，不卡界面；不占用全局 busy 锁，用户仍可先取消面板
        let me = cx.entity();
        let bg = cx.background_executor().spawn(async move {
            let fonts = list_system_cjk_fonts();
            let sys = system_default_cjk_font(&fonts);
            (fonts, sys)
        });
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let (fonts, sys) = bg.await;
            me.update(acx, |this, cx| {
                if let Some(p) = &mut this.prompt_font_picker {
                    p.fonts = fonts;
                    p.sys_default = sys;
                    p.loading = false;
                    cx.notify();
                }
            });
        }).detach();
    }

    pub fn apply_prompt_font_item(&mut self, item: Option<LocalFontItem>, label_override: Option<String>, cx: &mut Context<Self>) {
        let Some(proj) = &self.project else { return };
        let mut p: Project = (**proj).clone();
        let shown_label = match &item {
            Some(it) => label_override.clone().unwrap_or_else(|| it.label.clone()),
            None => "霞鹜文楷（内置）".to_string(),
        };
        match &item {
            Some(it) => {
                p.meta.prompt_font_path = Some(it.path.to_string_lossy().to_string());
                p.meta.prompt_font_index = it.index;
                p.meta.prompt_font_label = Some(shown_label.clone());
            }
            None => {
                p.meta.prompt_font_path = None;
                p.meta.prompt_font_index = 0;
                p.meta.prompt_font_label = None;
            }
        }
        match p.save_meta() {
            Ok(()) => {
                self.project = Some(Arc::new(p));
                self.print_schematic_cache = None;
                self.prompt_font_picker = None;
                self.set_status(format!("提示字字体已改为「{shown_label}」。点「生成字帖 PDF」就会按它印提示字。"), false, cx);
            }
            Err(e) => self.set_status(format!("保存提示字字体设置失败：{e}"), true, cx),
        }
    }

    pub fn pick_prompt_font_file(&mut self, cx: &mut Context<Self>) {
        let me = cx.entity();
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let opts = PathPromptOptions {
                files: true, directories: false, multiple: false,
                prompt: Some("选择提示字用的本地字体文件（.ttf / .otf / .ttc）".into()),
            };
            let rx = acx.update(|app| app.prompt_for_paths(opts));
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(first) = paths.into_iter().next() {
                    match local_font_from_file(&first) {
                        Ok(item) => {
                            me.update(acx, |this, cx| this.apply_prompt_font_item(Some(item), None, cx));
                        }
                        Err(e) => {
                            me.update(acx, |this, cx| this.set_status(e, true, cx));
                        }
                    }
                }
            }
        }).detach();
    }

    pub(crate) fn render_prompt_font_picker_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.prompt_font_picker.as_ref()?;
        let filter_text = picker.filter.read(cx).value().to_string().to_lowercase();
        let cur_path = self.project.as_ref().and_then(|p| p.meta.prompt_font_path.clone());
        let cur_index = self.project.as_ref().map(|p| p.meta.prompt_font_index).unwrap_or(0);
        let cur_label = self.project.as_ref().and_then(|p| p.meta.prompt_font_label.clone())
            .unwrap_or_else(|| "霞鹜文楷（内置）".to_string());
        let loading = picker.loading;
        let total = picker.fonts.len();

        let sys_btn: Option<AnyElement> = picker.sys_default.clone().map(|sys| {
            let label = format!("系统默认（{}）", sys.label);
            outline_btn("btn-pfont-sysdefault", label, false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_prompt_font_item(Some(sys.clone()), Some(label_for_sys(&sys)), cx);
                })).into_any_element()
        });

        let mut list = div().id("pfont-list").h(px(236.)).w_full().overflow_y_scroll().track_scroll(&picker.scroll).vertical_scrollbar(&picker.scroll).pr(px(12.)).flex().flex_col().gap_1();
        if loading {
            list = list.child(muted_text("正在查找本机的中文字体……"));
        } else {
            let matched: Vec<&LocalFontItem> = picker.fonts.iter()
                .filter(|f| {
                    if filter_text.trim().is_empty() { return true; }
                    f.label.to_lowercase().contains(&filter_text) || f.family.to_lowercase().contains(&filter_text)
                })
                .take(60)
                .collect();
            if matched.is_empty() {
                list = list.child(muted_text("没有找到匹配的字体。可以点上方「从字体文件选择」直接指定 .ttf / .otf 文件。"));
            } else {
                for (i, item) in matched.iter().enumerate() {
                    let is_cur = cur_path.as_deref() == item.path.to_str() && cur_index == item.index;
                    let item_owned = (*item).clone();
                    // 用 Button 保留无障碍 Click 角色与键盘焦点；自定义全宽子行让文字左对齐
                    let inner = div()
                        .w_full().flex().items_center().justify_between().gap_2()
                        .child(div().text_size(px(13.)).text_color(rgb(if is_cur { PINE } else { INK })).child(item.label.clone()))
                        .when(is_cur, |d| d.child(div().text_size(px(12.)).text_color(rgb(PINE)).child("当前使用")));
                    let btn = gpui_kit::component::button::Button::new(SharedString::from(format!("pfont-item-{i}")))
                        .outline()
                        .accessibility_label(item.label.clone())
                        .when(is_cur, |b| b.bg(rgb(SOFT_PINE_BG)).border_color(rgb(PINE)))
                        .child(inner)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.apply_prompt_font_item(Some(item_owned.clone()), None, cx);
                        }));
                    list = list.child(btn);
                }
            }
        }

        let builtin_btn = toggle_btn("btn-pfont-builtin", "霞鹜文楷（内置楷体）", false, cur_path.is_none());

        let card = div()
            .w(px(700.)).bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p(px(22.))
            .flex().flex_col().gap_3()
            .child(page_title("提示字用哪个字体印"))
            .child(muted_text("只取字体字形画成矢量线条印在方框上方，不把字体文件塞进 PDF。你本机的字体只在你的电脑上使用。"))
            .child(muted_text(format!("当前提示字体：{cur_label}")))
            .child(
                div().flex().flex_wrap().gap_2()
                    .child(builtin_btn.on_click(cx.listener(|this, _, _, cx| this.apply_prompt_font_item(None, None, cx))))
                    .children(sys_btn)
                    .child(outline_btn("btn-pfont-file", "从字体文件选择（.ttf/.otf/.ttc）", false)
                        .on_click(cx.listener(|this, _, _, cx| this.pick_prompt_font_file(cx)))),
            )
            .child(section_title("本机支持中文的字体"))
            .child(Input::new(&picker.filter).id("input-pfont-filter"))
            .child(muted_text(if loading { "正在读取字体目录……".into() } else { format!("共找到 {total} 种含中文字形的字体，可输入关键字缩小范围") }))
            .child(list)
            .child(
                div().flex().justify_end()
                    .child(outline_btn("btn-pfont-close", "取消", false)
                        .on_click(cx.listener(|this, _, _, cx| { this.prompt_font_picker = None; cx.notify(); }))),
            );

        // 铺纸入场：与校样面板同一克制的 200ms 淡入
        let animated = card.with_animation(
            "font-picker-card-enter",
            Animation::new(std::time::Duration::from_millis(200)).with_easing(ease_out_quint()),
            |el: Div, d: f32| el.opacity(d),
        );
        Some(crate::overlay_center(animated.into_any_element()))
    }
}

fn label_for_sys(sys: &LocalFontItem) -> String {
    format!("{}（系统默认）", sys.label)
}
