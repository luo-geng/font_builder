use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::Disableable;
use gpui_kit::*;

use crate::theme::{INK, MUTED, RULE, SHEET};

pub fn primary_btn(id: impl Into<ElementId>, label: impl Into<SharedString>, disabled: bool) -> Button {
    Button::new(id).primary().label(label).disabled(disabled)
}

pub fn outline_btn(id: impl Into<ElementId>, label: impl Into<SharedString>, disabled: bool) -> Button {
    Button::new(id).outline().label(label).disabled(disabled)
}

/// 二态切换按钮：选中态实心、未选中描边（导航、筛选、冲突策略、候选「第 N 次」共用）。
pub fn toggle_btn(id: impl Into<ElementId>, label: impl Into<SharedString>, disabled: bool, active: bool) -> Button {
    if active { primary_btn(id, label, disabled) } else { outline_btn(id, label, disabled) }
}

pub fn page_title(text: &str) -> Div {
    div().text_size(px(22.)).text_color(rgb(INK)).font_weight(FontWeight::SEMIBOLD).child(text.to_string())
}

pub fn section_title(text: &str) -> Div {
    div().text_size(px(15.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child(text.to_string())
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
