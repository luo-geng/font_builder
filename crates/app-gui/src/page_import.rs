use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::button::{Button, ButtonVariants};

use core_model::ConflictPolicy;

use crate::studio::StudioApp;
use crate::theme::{CINNABAR, INK, PINE, RULE, SHEET, SOFT_PINE_BG};
use crate::ui_parts::*;

impl StudioApp {
    pub fn toggle_import_page(&mut self, batch_idx: usize, page_idx: usize, cx: &mut Context<Self>) {
        if let Some(b) = self.import_batches.get_mut(batch_idx) {
            if let Some(p) = b.pages.get_mut(page_idx) {
                p.included = !p.included;
                cx.notify();
            }
        }
    }

    pub(crate) fn render_import_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut total_ok = 0usize;
        let mut total_bad = 0usize;
        let mut includable = 0usize;
        for b in &self.import_batches {
            for p in &b.pages {
                if p.ok.is_some() {
                    total_ok += 1;
                    if p.included { includable += 1; }
                } else {
                    total_bad += 1;
                }
            }
        }

        let top = div()
            .flex().items_center().justify_between().w_full()
            .child(
                div().flex().flex_col().gap_1()
                    .child(page_title("收手迹：扫描 PDF 或拍照补字"))
                    .child(muted_text("整页字帖拖 PDF 自动按编号对字；临时只写了一个字，拍张照片填上字符就能直接补。")),
            )
            .child(
                div().flex().flex_wrap().gap_2().justify_end()
                    .child(outline_btn("btn-open-photo-sheet", "拍照补一个字", self.busy || self.project.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.pick_photo_for_sheet(None, cx))))
                    .child(outline_btn("btn-paste-photo-import", "粘贴照片补字", self.busy || self.project.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.paste_photo_into_sheet(cx))))
                    .child(primary_btn("btn-pick-pdf", "选择扫描 PDF", self.busy || self.project.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.pick_import_files(cx)))),
            );

        let mut body = div().id("import-drop-area").flex_1().overflow_hidden().flex().flex_col().gap_3()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
                this.start_import_paths(paths.paths().to_vec(), cx);
            }));

        if self.import_batches.is_empty() {
            body = body.child(
                div()
                    .w_full().h(px(250.))
                    .bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md()
                    .flex().flex_col().items_center().justify_center().gap_3()
                    .child(div().text_size(px(18.)).text_color(rgb(PINE)).child("把扫描好的 PDF 拖到这里（单字照片也可以直接拖进来）"))
                    .child(muted_text("整页字帖点右上角「选择扫描 PDF」；临时写一个字就点「拍照补一个字」，输入字符 + 照片即可。"))
                    .child(muted_text("小贴士：整页扫描别裁四角黑块 · 300 DPI 左右 · 灰度或彩色模式扫描。")),
            );
        } else {
            let summary = format!("一共读到 {} 页：{} 页可以入库，{} 页需要你确认。", total_ok + total_bad, total_ok, total_bad);
            let mut list = div().id("import-page-list").flex_1().overflow_y_scroll().flex().flex_col().gap_2();

            for (bi, batch) in self.import_batches.iter().enumerate() {
                for (pi, p) in batch.pages.iter().enumerate() {
                    let is_ok = p.ok.is_some();
                    let included = p.included;
                    let preview_el: AnyElement = match &p.preview {
                        Some(pv) => img(pv.clone()).w(px(56.)).h(px(79.)).into_any_element(),
                        None => div().w(px(56.)).h(px(79.)).bg(rgb(0xE9EEEA)).rounded_sm()
                            .flex().items_center().justify_center().child(muted_text("无预览")).into_any_element(),
                    };

                    let right_btn: AnyElement = if is_ok {
                        let label = if included { "保留，入库" } else { "已忽略（点恢复）" };
                        outline_btn(format!("toggle-import-page-{bi}-{pi}"), label, self.busy)
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_import_page(bi, pi, cx)))
                            .into_any_element()
                    } else {
                        outline_btn(format!("skip-import-page-{bi}-{pi}"), "需重扫，已排除", true).into_any_element()
                    };

                    let row = div()
                        .w_full().flex().items_center().gap_4()
                        .bg(rgb(SHEET)).border_1()
                        .border_color(rgb(if !is_ok { CINNABAR } else if included { PINE } else { RULE }))
                        .rounded_md().p_3()
                        .child(preview_el)
                        .child(
                            div().flex_1().flex().flex_col().gap_1()
                                .child(muted_text(format!("{}  ·  PDF 第 {} 页", batch.source_name, p.pdf_page_index + 1)))
                                .child(div().text_size(px(13.)).text_color(rgb(if is_ok { INK } else { CINNABAR })).child(p.summary_text.clone())),
                        )
                        .child(right_btn);

                    list = list.child(row);
                }
            }

            body = body
                .child(div().w_full().bg(rgb(SOFT_PINE_BG)).rounded_sm().p_3().child(body_text(summary)))
                .child(list);
        }

        let keep_btn = if self.policy == ConflictPolicy::KeepAsCandidate {
            Button::new("policy-keep").primary().label("留作新写法，我自己挑（推荐）")
        } else {
            Button::new("policy-keep").outline().label("留作新写法，我自己挑（推荐）")
        }.on_click(cx.listener(|this, _, _, cx| { this.policy = ConflictPolicy::KeepAsCandidate; cx.notify(); }));

        let over_btn = if self.policy == ConflictPolicy::Overwrite {
            Button::new("policy-overwrite").primary().label("用这次写的覆盖")
        } else {
            Button::new("policy-overwrite").outline().label("用这次写的覆盖")
        }.on_click(cx.listener(|this, _, _, cx| { this.policy = ConflictPolicy::Overwrite; cx.notify(); }));

        let skip_btn = if self.policy == ConflictPolicy::Skip {
            Button::new("policy-skip").primary().label("这次重复的不要")
        } else {
            Button::new("policy-skip").outline().label("这次重复的不要")
        }.on_click(cx.listener(|this, _, _, cx| { this.policy = ConflictPolicy::Skip; cx.notify(); }));

        let bottom = div().w_full().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_4()
            .child(
                div().flex().flex_wrap().items_center().gap_2()
                    .child(body_text("已经有过的字怎么办？"))
                    .child(keep_btn).child(over_btn).child(skip_btn)
                    .child(primary_btn("btn-commit-import", "收进字库", self.busy || includable == 0)
                        .on_click(cx.listener(|this, _, _, cx| this.commit_import(cx)))),
            );

        div().size_full().flex().flex_col().gap_4().p(px(24.)).child(top).child(body).child(bottom).into_any_element()
    }
}
