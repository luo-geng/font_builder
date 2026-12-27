use std::sync::{Arc, OnceLock};

use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::scroll::ScrollableElement;
use core_template::preset::PEN_A4;
use core_template::{
    all_presets, ascii_alnum_set, hanzi_simp_common, hanzi_tgh_level2, hanzi_tgh_level3,
    hanzi_trad_common, hanzi_trad_ext, symbol_set,
};

use crate::logic::unique_project_dir;
use crate::schematic::render_paper_detail;
use crate::studio::{starter_chars, StudioApp};
use crate::theme::{INK, MUTED, PINE, RULE, SHEET};
use crate::ui_parts::*;

/// 《通用规范汉字表》（2013）中国政府网官方公布原文页（含官方附件，供用户对照练字参考）。
pub(crate) const TGH_OFFICIAL_URL: &str = "https://www.gov.cn/zwgk/2013-08/19/content_2469793.htm";

fn sample_image() -> Arc<RenderImage> {
    static SAMPLE: OnceLock<Arc<RenderImage>> = OnceLock::new();
    SAMPLE.get_or_init(|| {
        let sample: Vec<char> = "山河故人日月星春夏秋冬风雨花".chars().collect();
        render_paper_detail(&PEN_A4, &sample, None)
    }).clone()
}

fn info_row(label: &str, value: String) -> Div {
    div().flex().items_baseline().gap_3()
        .child(div().w(px(68.)).flex_none().text_size(px(12.)).text_color(rgb(MUTED)).child(label.to_string()))
        .child(div().flex_1().min_w(px(0.)).text_size(px(13.)).text_color(rgb(INK)).child(value))
}

impl StudioApp {
    pub(crate) fn render_name_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut left = div().flex().flex_col().gap_4().max_w(px(640.)).flex_1().min_w(px(0.))
            .id("name-left-scroll").overflow_y_scroll().track_scroll(&self.name_left_scroll).vertical_scrollbar(&self.name_left_scroll).pr(px(12.));

        if self.project.is_none() || self.show_new_project_form {
            let zh = self.name_zh.read(cx).value().to_string();
            let en = self.name_en.read(cx).value().to_string();
            let raw_name = if zh.trim().is_empty() { en.as_str() } else { zh.as_str() };
            let preview_dir = unique_project_dir(&self.save_dir, raw_name).display().to_string();
            let starter_len = starter_chars().len();
            left = left
                .child(page_title(if self.project.is_some() { "新建另一个项目" } else { "新建项目" }))
                .child(muted_text("把想写的字印成练习纸，写完扫描回来就能生成你的字体。全程本地离线，不上传任何数据。"))
                .child(
                    paper_panel()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .when(self.project.is_some(), |d| {
                            d.child(
                                div().flex().items_center().justify_between().gap_3()
                                    .child(muted_text("当前打开的项目已保存在磁盘上，新建不会改动它。"))
                                    .child(compact_btn("btn-cancel-new-project", "返回当前项目", self.busy).flex_none()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_new_project_form = false;
                                            cx.notify();
                                        }))),
                            )
                        })
                        .child(body_text("中文名称").font_weight(FontWeight::MEDIUM))
                        .child(Input::new(&self.name_zh).id("input-name-zh"))
                        .child(body_text("英文或拼音名称（安装到电脑后显示）").font_weight(FontWeight::MEDIUM))
                        .child(Input::new(&self.name_en).id("input-name-en"))
                        .child(body_text("保存位置").font_weight(FontWeight::MEDIUM))
                        .child(
                            div().flex().items_center().gap_3()
                                .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(muted_text(preview_dir)))
                                .child(compact_btn("btn-pick-save-dir", "更改位置", self.busy).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| this.pick_project_save_dir(cx)))),
                        )
                        .child(div().h(px(1.)).bg(rgb(RULE)).my_1())
                        .child(muted_text(format!("起步预填英文数字与一级最高频字共 {starter_len} 字，之后按规范字表分级补字")))
                        .child(
                            div().flex().items_center().flex_wrap().gap_2().pt_1()
                                .child(primary_btn("btn-create-small", "新建项目", self.busy).flex_none()
                                    .on_click(cx.listener(|this, _, window, cx| this.create_project(window, cx))))
                                .child(compact_btn("btn-open-project", "打开已有的项目文件夹", self.busy).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| this.open_project_dialog(cx))))
                                .child(compact_btn("btn-open-tgh-name", "查看官方规范字表", false).flex_none()
                                    .on_click(|_, _, cx| cx.open_url(TGH_OFFICIAL_URL))),
                        ),
                );
        } else {
            let proj = self.project.as_ref().unwrap();
            left = left
                .child(page_title("项目信息"))
                .child(
                    paper_panel().flex().flex_col().gap_3()
                        .child(info_row("中文名称", proj.meta.family_zh.clone()))
                        .child(info_row("英文名称", proj.meta.family_en.clone()))
                        .child(info_row("项目位置", proj.root.display().to_string()))
                        .child(div().h(px(1.)).bg(rgb(RULE)).my_1())
                        .child(
                            div().flex().flex_wrap().items_center().gap_3().pt_1()
                                .child(primary_btn("btn-name-go-print", "去印字帖", false).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| { this.step = crate::logic::Step::Print; cx.notify(); })))
                                .child(compact_btn("btn-name-go-lib", "去看字导出", false).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| { this.step = crate::logic::Step::Library; cx.notify(); })))
                                .child(compact_btn("btn-name-new-project", "新建项目", self.busy).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| this.open_new_project_form(cx))))
                                .child(compact_btn("btn-name-switch", "打开另一个项目", self.busy).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| this.open_project_dialog(cx)))),
                        ),
                );
        }

        let right = div()
            .w(px(348.)).flex_none()
            .flex().flex_col().gap_3()
            .child(section_title("一格纸长这样（局部放大）"))
            .child(
                div().w_full().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
                    .flex().justify_center()
                    .child(img(sample_image()).w(px(308.))),
            )
            .child(
                div().flex().flex_col().gap_2().px(px(2.))
                    .child(
                        div().flex().items_center().gap_2()
                            .child(div().w(px(22.)).h(px(3.)).rounded_sm().bg(rgb(0xCCCCCC)))
                            .child(muted_text("落笔基线：字底落在它附近")),
                    )
                    .child(
                        div().flex().items_center().gap_2()
                            .child(div().w(px(22.)).h(px(2.)).rounded_sm().bg(rgb(0xDCDCDC)))
                            .child(muted_text("辅助中线：把握重心，参考即可")),
                    )
                    .child(muted_text("提示字只印在框外上方，框内留给手迹；浅灰虚线扫描后会自动消失。")),
            );

        div().size_full().flex().gap_5().p(px(20.)).overflow_hidden().child(left).child(right).into_any_element()
    }

    pub(crate) fn render_print_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let preset = self.current_preset();
        let chars = self.current_chars(cx);
        let pages = if chars.is_empty() { 0 } else { (chars.len() + preset.capacity() - 1) / preset.capacity() };
        let minutes = (chars.len() * 8 + 59) / 60;

        // 左列只负责「要写的字」：输入框 + 三类四行标签对齐的加字网格（1200×780 下一屏完整露出无需滚动）
        let label_col = |text: &str| div().w(px(60.)).flex_none().text_size(px(13.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child(text.to_string());
        let left = div()
            .flex_1().max_w(px(680.)).min_w(px(0.)).id("print-left-scroll").overflow_y_scroll().track_scroll(&self.print_left_scroll).vertical_scrollbar(&self.print_left_scroll).pr(px(12.)).flex().flex_col().gap_3()
            .child(page_title("选字，印字帖"))
            .child(muted_text("点按钮加字自动跳过输入框和字库里已有的字，连点接着往后加新字。加一批、印一批，写完再回来加。"))
            .child(
                paper_panel().flex().flex_col().gap_3()
                    .child(
                        div().flex().items_center().justify_between()
                            .child(section_title("要手写的字"))
                            .child(compact_btn("qa-clear", "清空输入框", false).flex_none()
                                .on_click(cx.listener(|this, _, window, cx| this.set_chars_text(String::new(), window, cx)))),
                    )
                    .child(div().id("chars-input-area").child(Textarea::new(&self.chars_input).h(px(96.))))
                    .child(div().text_size(px(13.)).text_color(rgb(PINE)).child(
                        format!("已选 {} 字 · 约 {} 页纸 · 慢慢写大约 {} 分钟", chars.len(), pages, minutes)
                    )),
            )
            .child(
                paper_panel().flex().flex_col().gap_3()
                    .child(
                        div().flex().items_center().justify_between().gap_2()
                            .child(section_title("快捷加字"))
                            .child(compact_btn("btn-open-tgh-print", "官方规范字表", false).flex_none()
                                .on_click(|_, _, cx| cx.open_url(TGH_OFFICIAL_URL))),
                    )
                    .child(
                        div().flex().items_center().flex_wrap().gap_2()
                            .child(label_col("英文数字"))
                            .child(compact_btn("qa-ascii", "加英文与数字（62）", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                this.append_new_chars(&ascii_alnum_set(), 62, window, cx);
                            }))),
                    )
                    .child(
                        div().flex().items_center().flex_wrap().gap_2()
                            .child(label_col("简体"))
                            .child(compact_btn("qa-hz100", "一级 +100", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                this.append_new_chars(&hanzi_simp_common(), 100, window, cx);
                            })))
                            .child(compact_btn("qa-hz300", "一级 +300", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                this.append_new_chars(&hanzi_simp_common(), 300, window, cx);
                            })))
                            .child(compact_btn("qa-l2-100", "二级 +100", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                this.append_new_chars(&hanzi_tgh_level2(), 100, window, cx);
                            })))
                            .child(compact_btn("qa-l3-100", "三级 +100", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                this.append_new_chars(&hanzi_tgh_level3(), 100, window, cx);
                            }))),
                    )
                    .child(
                        div().flex().items_center().flex_wrap().gap_2()
                            .child(label_col("繁体"))
                            .child(compact_btn("qa-trad-100", "常用 +100", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                this.append_new_chars(&hanzi_trad_common(), 100, window, cx);
                            })))
                            .child(compact_btn("qa-trad-300", "常用 +300", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                this.append_new_chars(&hanzi_trad_common(), 300, window, cx);
                            })))
                            .child(compact_btn("qa-trad-ext-100", "扩展 +100", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                this.append_new_chars(&hanzi_trad_ext(), 100, window, cx);
                            }))),
                    )
                    .child(
                        div().flex().items_center().flex_wrap().gap_2()
                            .child(label_col("符号"))
                            .child(compact_btn("qa-symbols", "加中英标点与常用符号", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                let pool = symbol_set();
                                let n = pool.len();
                                this.append_new_chars(&pool, n, window, cx);
                            })))
                            .child(compact_btn("qa-zhp", "只加中文标点", false).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                let pool = core_template::zh_punctuation_set();
                                let n = pool.len();
                                this.append_new_chars(&pool, n, window, cx);
                            }))),
                    )
                    .child(div().h(px(1.)).bg(rgb(RULE)))
                    .child(muted_text("简体一级 3500 常用、二级 3000 次常用、三级 1605 领域字；繁体常用 5401、扩展 6444，优先加高频未写字。"))
                    .child(muted_text("简繁可写在同一项目：「国/國」各存各的互不覆盖，「山/人」同形字写一次通用。")),
            );

        // 右列只负责「纸与打印」：纸样预览 → 生成主按钮（紧贴纸样、首屏可见）→ 格子纸与提示字设置 → 打印提示
        let pf_key = self.project.as_ref().map(|p| format!("{}:{:?}:{}", p.meta.prompt_font_path.clone().unwrap_or_default(), p.meta.prompt_font_index, p.meta.prompt_font_label.clone().unwrap_or_default())).unwrap_or_default();
        let sample_chars = crate::logic::schematic_sample_chars(&chars);
        let key = format!("{}|{}|{}|{}", preset.id, pf_key, sample_chars.iter().collect::<String>(), chars.len());
        if !self.print_schematic_cache.as_ref().is_some_and(|(k, _)| k == &key) {
            // 只在示意图参数变化时读一次字体文件算轮廓（不常驻大字体字节、不每帧重画）
            let font_data = self.project.as_ref().and_then(|p| {
                p.meta.prompt_font_path.as_ref().and_then(|path| {
                    core_template::load_prompt_font_data(path, p.meta.prompt_font_index).ok()
                })
            });
            let img = render_paper_detail(&preset, &sample_chars, font_data.as_ref());
            self.print_schematic_cache = Some((key, img));
        }
        let arc = self.print_schematic_cache.as_ref().unwrap().1.clone();

        let right = div()
            .w(px(344.)).flex_none().id("print-right-scroll").overflow_y_scroll().track_scroll(&self.print_right_scroll).vertical_scrollbar(&self.print_right_scroll).pr(px(12.))
            .flex().flex_col().gap_3()
            .child(
                div().w_full().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
                    .flex().flex_col().gap_2()
                    .child(
                        div().flex().items_center().justify_between()
                            .child(div().text_size(px(13.)).text_color(rgb(PINE)).font_weight(FontWeight::MEDIUM).child(preset.label_zh))
                            .child(muted_text(format!("{} 列 × {} 行 · 每页 {} 字", preset.cols, preset.rows, preset.capacity()))),
                    )
                    .child(div().flex().justify_center().child(img(arc).max_w_full())),
            )
            .child(
                div().flex().flex_col().gap_2()
                    .child(primary_btn("btn-generate-pdf", "生成字帖 PDF", self.busy || self.project.is_none()).w_full()
                        .on_click(cx.listener(|this, _, _, cx| this.generate_sheet_from_input(cx))))
                    .when(self.project.is_none(), |d| d.child(muted_text("先在「起名字」页新建或打开项目，再生成字帖 PDF。")))
                    .child(self.render_print_actions(cx)),
            )
            .child(
                div().flex().flex_col().gap_2()
                    .child(section_title("选一种格子纸"))
                    .child(self.render_preset_cards_row(cx)),
            )
            .child(
                div().w_full().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
                    .flex().items_center().justify_between().gap_3()
                    .child(
                        div().flex().flex_col().gap_1().min_w(px(0.))
                            .child(group_caption("方框上方的提示字"))
                            .child(div().min_w(px(0.)).overflow_hidden().child(muted_text(self.current_prompt_font_label()))),
                    )
                    .child(compact_btn("btn-open-pfont", "更改提示字体", self.project.is_none() || self.busy).flex_none()
                        .on_click(cx.listener(|this, _, window, cx| this.open_prompt_font_picker(window, cx)))),
            )
            .child(
                paper_panel().p(px(14.)).flex().flex_col().gap_2()
                    .child(group_caption("打印和扫描前看一眼"))
                    .child(muted_text("1. 四角黑块是电脑对齐用的，千万别裁掉；100% 或「适应页面」打印都能自动校正。"))
                    .child(muted_text("2. 字底落在靠下那条稍深的基线虚线附近，别压住黑色方框线。"))
                    .child(muted_text("3. 浅灰虚线扫描时自动消失。黑白机用普通「灰度/黑白」模式打印（别开纯黑白文本二值化增强）；扫描用 300–600 DPI 彩色或灰度，别用 1-bit 黑白扫描，别用红/橙/粉笔墨。")),
            );

        div().size_full().flex().gap_5().p(px(20.)).overflow_hidden().child(left).child(right).into_any_element()
    }

    fn render_preset_cards_row(&self, cx: &mut Context<Self>) -> Div {
        let cur_id = self.preset_id.as_str();
        // 标准切换按钮一排：Button 自动注册 id（测试可点），单行文字不被内容区裁切
        all_presets().into_iter().fold(div().flex().flex_wrap().items_center().gap_2(), |row, p| {
            let selected = p.id == cur_id;
            row.child(
                toggle_btn(SharedString::from(format!("preset-card-{}", p.id)), p.label_zh, false, selected)
                    .flex_none()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.preset_id = p.id.to_string();
                        cx.notify();
                    })),
            )
        })
    }

    fn render_print_actions(&self, cx: &mut Context<Self>) -> Div {
        let mut actions = div().flex().flex_wrap().items_center().gap_2();
        if let Some(pdf) = self.last_exported_pdf.clone() {
            let pdf_open = pdf.clone();
            actions = actions
                .child(compact_btn("btn-open-pdf", "打开 PDF 查看", false)
                    .on_click(move |_, _, cx| cx.open_with_system(&pdf_open)))
                .child(compact_btn("btn-reveal-pdf", "所在文件夹", false)
                    .on_click(move |_, _, cx| cx.reveal_path(&pdf)))
                .child(compact_btn("btn-go-import-after-print", "印好了，去收手迹", false)
                    .on_click(cx.listener(|this, _, _, cx| { this.step = crate::logic::Step::Import; cx.notify(); })));
        }
        actions
    }
}

fn group_caption(text: &str) -> Div {
    div().text_size(px(13.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child(text.to_string())
}
