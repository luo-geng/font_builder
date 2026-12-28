use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::*;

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
        let (total_ok, total_bad, includable) = import_page_counts(&self.import_batches);

        let top = div()
            .flex().items_center().justify_between().w_full().flex_none()
            .child(
                div().flex().flex_col().gap_1()
                    .child(page_title("收手迹：把笔迹收进字库"))
                    .child(muted_text("把纸上写好的笔迹变成字库里可打字的手写字。整页扫描最省事，临时漏写一两个字就用拍照补。")),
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

        let mut body = div().id("import-drop-area").flex_1().min_h(px(0.)).overflow_hidden().flex().flex_col().gap_3()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
                this.start_import_paths(paths.paths().to_vec(), cx);
            }));

        if self.import_batches.is_empty() {
            body = body.child(
                div()
                    .w_full().flex_1().min_h(px(215.))
                    .bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md()
                    .px(px(28.)).py(px(20.))
                    .flex().flex_col().justify_center().gap_3()
                    .child(div().text_size(px(18.)).text_color(rgb(PINE)).font_weight(FontWeight::MEDIUM)
                        .child("把写好的字帖 PDF 拖进这块区域，或点下面按钮选文件"))
                    .child(
                        div().flex().flex_col().gap_1()
                            .child(body_text("1. 怎么扫：300–600 DPI，选彩色或灰度（别开 1-bit 黑白二值），纸的四角黑块别裁掉。"))
                            .child(body_text("2. 怎么收：拖进来后核对下方每张预览，点右下角「收进字库」就会收进去并跳到「看字导出」。"))
                            .child(muted_text("不想整页扫：临时写的一个字拍成 JPG/PNG 照片，直接拖照片进来或点「拍照补一个字」就行。")),
                    )
                    .child(
                        div().flex().flex_wrap().items_center().gap_2().pt_1()
                            .child(primary_btn("btn-import-empty-pick", "选择扫描 PDF", self.busy || self.project.is_none()).flex_none()
                                .on_click(cx.listener(|this, _, _, cx| this.pick_import_files(cx))))
                            .child(outline_btn("btn-import-empty-photo", "拍照补一个字", self.busy || self.project.is_none()).flex_none()
                                .on_click(cx.listener(|this, _, _, cx| this.pick_photo_for_sheet(None, cx)))),
                    )
                    .when(self.project.is_none(), |d| {
                        d.child(muted_text("还没有打开项目，上面按钮暂时点不了：先点右上角「新建项目」或「打开项目」打开项目。"))
                    }),
            );
        } else {
            let summary = format!("一共读到 {} 页：{} 页可以入库，{} 页需要你确认。核对后点右下角「收进字库」。", total_ok + total_bad, total_ok, total_bad);
            let mut list = div().id("import-page-list").flex_1().overflow_y_scroll().track_scroll(&self.import_list_scroll).vertical_scrollbar(&self.import_list_scroll).pr(px(12.)).flex().flex_col().gap_2();

            for (bi, batch) in self.import_batches.iter().enumerate() {
                for (pi, p) in batch.pages.iter().enumerate() {
                    list = list.child(render_import_page_row(&batch.source_name, bi, pi, p, self.busy, cx));
                }
            }

            body = body
                .child(div().w_full().flex_none().bg(rgb(SOFT_PINE_BG)).rounded_sm().p_3().child(body_text(summary)))
                .child(list);
        }

        let keep_btn = toggle_btn("policy-keep", "留作新写法，我自己挑（推荐）", false, self.policy == ConflictPolicy::KeepAsCandidate)
            .on_click(cx.listener(|this, _, _, cx| { this.policy = ConflictPolicy::KeepAsCandidate; cx.notify(); }));
        let over_btn = toggle_btn("policy-overwrite", "用这次写的覆盖", false, self.policy == ConflictPolicy::Overwrite)
            .on_click(cx.listener(|this, _, _, cx| { this.policy = ConflictPolicy::Overwrite; cx.notify(); }));
        let skip_btn = toggle_btn("policy-skip", "这次重复的不要", false, self.policy == ConflictPolicy::Skip)
            .on_click(cx.listener(|this, _, _, cx| { this.policy = ConflictPolicy::Skip; cx.notify(); }));

        let bottom = div().w_full().flex_none().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().px(px(16.)).py(px(12.))
            .flex().flex_col().gap_2()
            .child(
                div().flex().flex_wrap().items_center().justify_between().gap_3()
                    .child(
                        div().flex().flex_wrap().items_center().gap_2()
                            .child(body_text("已经有过的字怎么办？"))
                            .child(keep_btn).child(over_btn).child(skip_btn),
                    )
                    .child(primary_btn("btn-commit-import", "收进字库", self.busy || includable == 0).flex_none()
                        .on_click(cx.listener(|this, _, _, cx| this.commit_import(cx)))),
            )
            .when(includable == 0, |d| {
                let tip = if self.project.is_some() {
                    "还没有可收进库的页面：先把扫描 PDF 拖进上面区域并核对好，右下角「收进字库」就会亮起。"
                } else {
                    "先点右上角打开一个项目，再导入扫描 PDF 收进字库。"
                };
                d.child(muted_text(tip))
            });

        div().size_full().flex().flex_col().gap_3().p(px(20.))
            .child(top)
            .child(body).child(bottom).into_any_element()
    }
}

fn import_page_counts(batches: &[crate::studio::PendingBatch]) -> (usize, usize, usize) {
    let (mut total_ok, mut total_bad, mut includable) = (0usize, 0usize, 0usize);
    for b in batches {
        for p in &b.pages {
            if p.ok.is_some() {
                total_ok += 1;
                if p.included { includable += 1; }
            } else {
                total_bad += 1;
            }
        }
    }
    (total_ok, total_bad, includable)
}

fn render_import_page_row(
    source_name: &str,
    bi: usize,
    pi: usize,
    p: &crate::studio::PendingPage,
    busy: bool,
    cx: &mut Context<StudioApp>,
) -> Div {
    let is_ok = p.ok.is_some();
    let included = p.included;
    let preview_el: AnyElement = match &p.preview {
        Some(pv) => img(pv.clone()).w(px(56.)).h(px(79.)).into_any_element(),
        None => div().w(px(56.)).h(px(79.)).bg(rgb(0xE9EEEA)).rounded_sm()
            .flex().items_center().justify_center().child(muted_text("无预览")).into_any_element(),
    };

    let right_btn: AnyElement = if is_ok {
        let label = if included { "保留，入库" } else { "已忽略（点恢复）" };
        outline_btn(format!("toggle-import-page-{bi}-{pi}"), label, busy)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_import_page(bi, pi, cx)))
            .into_any_element()
    } else {
        outline_btn(format!("skip-import-page-{bi}-{pi}"), "需重扫，已排除", true).into_any_element()
    };

    div()
        .w_full().flex().items_center().gap_4()
        .bg(rgb(SHEET)).border_1()
        .border_color(rgb(if !is_ok { CINNABAR } else if included { PINE } else { RULE }))
        .rounded_md().p_3()
        .child(preview_el)
        .child(
            div().flex_1().flex().flex_col().gap_1()
                .child(muted_text(format!("{}  ·  PDF 第 {} 页", source_name, p.pdf_page_index + 1)))
                .child(div().text_size(px(13.)).text_color(rgb(if is_ok { INK } else { CINNABAR })).child(p.summary_text.clone())),
        )
        .child(right_btn)
}
