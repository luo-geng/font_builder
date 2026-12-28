use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::Disableable;
use gpui_kit::*;

use crate::theme::{INK, MUTED, PINE, RULE, SHEET, SOFT_PINE_BG};

pub fn primary_btn(id: impl Into<ElementId>, label: impl Into<SharedString>, disabled: bool) -> Button {
    Button::new(id).primary().label(label).disabled(disabled)
}

pub fn outline_btn(id: impl Into<ElementId>, label: impl Into<SharedString>, disabled: bool) -> Button {
    Button::new(id).outline().label(label).disabled(disabled)
}

/// 紧凑描边小按钮：用于快捷加字、顶栏次级操作、行内「更改」等高频小操作，排布整齐不笨重。
pub fn compact_btn(id: impl Into<ElementId>, label: impl Into<SharedString>, disabled: bool) -> Button {
    outline_btn(id, label, disabled).compact()
}

/// 二态切换按钮：选中态实心、未选中描边（冲突策略、候选「第 N 次」、筛选共用）。
pub fn toggle_btn(id: impl Into<ElementId>, label: impl Into<SharedString>, disabled: bool, active: bool) -> Button {
    if active { primary_btn(id, label, disabled) } else { outline_btn(id, label, disabled) }
}

/// 左栏练习簿书签式导航按钮：固定 36px 高、左对齐、选中浅松绿底+松绿左标，四步等高切换不跳动。
/// 仍用 `Button` 承载 id 保证 `window.click` 测试索引可用（AGENTS.md 第 9 节约定做法）。
pub fn nav_step_btn(id: impl Into<ElementId>, label: &str, active: bool) -> Button {
    Button::new(id)
        .ghost()
        .w_full()
        .h(px(36.))
        .rounded(px(4.))
        .bg(rgb(if active { SOFT_PINE_BG } else { SHEET }))
        .child(
            div().w_full().pl(px(14.)).flex().items_center()
                .child(
                    div().text_size(px(13.))
                        .font_weight(if active { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                        .text_color(rgb(if active { PINE } else { INK }))
                        .child(label.to_string()),
                ),
        )
}

pub fn page_title(text: &str) -> Div {
    div().text_size(px(22.)).text_color(rgb(INK)).font_weight(FontWeight::SEMIBOLD).child(text.to_string())
}

pub fn section_title(text: &str) -> Div {
    div().text_size(px(14.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child(text.to_string())
}

pub fn body_text(text: impl Into<SharedString>) -> Div {
    div().text_size(px(13.)).text_color(rgb(INK)).child(text.into())
}

pub fn muted_text(text: impl Into<SharedString>) -> Div {
    div().text_size(px(12.)).text_color(rgb(MUTED)).child(text.into())
}

pub fn paper_panel() -> Div {
    div()
        .bg(rgb(SHEET))
        .border_1()
        .border_color(rgb(RULE))
        .rounded_md()
        .p(px(20.))
}

/// 左侧栏四步导航下方的「这一步怎么做」小栏目：细横线分隔，3 条一行式短动作句。
/// 放在侧栏大块空白区，不占主内容高度；只教点哪里，不打勾不记进度（遵守「无书写进度概念」）。
pub fn sidebar_steps(steps: [&'static str; 3]) -> Div {
    let rows = steps.into_iter().enumerate().fold(div().flex().flex_col().gap_1(), |acc, (i, text)| {
        acc.child(
            div().w_full().flex().items_baseline().gap_1()
                .child(div().w(px(12.)).flex_none().text_size(px(12.)).text_color(rgb(PINE)).font_weight(FontWeight::MEDIUM).child(format!("{}", i + 1)))
                .child(div().flex_1().min_w(px(0.)).whitespace_nowrap().text_size(px(12.)).text_color(rgb(INK)).child(text)),
        )
    });
    div()
        .w_full().pt(px(10.)).border_t_1().border_color(rgb(RULE))
        .flex().flex_col().gap_2()
        .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child("这一步怎么做"))
        .child(rows)
}
