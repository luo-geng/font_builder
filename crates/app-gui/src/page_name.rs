use std::sync::{Arc, OnceLock};

use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::{Input, Textarea};
use core_template::preset::PEN_A4;
use core_template::all_presets;

use crate::logic::unique_project_dir;
use crate::schematic::render_paper_detail;
use crate::studio::StudioApp;
use crate::theme::{INK, MUTED, PINE, RULE, SHEET, SOFT_PINE_BG};
use crate::ui_parts::*;

fn sample_image() -> Arc<RenderImage> {
    static SAMPLE: OnceLock<Arc<RenderImage>> = OnceLock::new();
    SAMPLE.get_or_init(|| {
        let sample: Vec<char> = "山河故人日月星春夏秋冬风雨花".chars().collect();
        render_paper_detail(&PEN_A4, &sample, None)
    }).clone()
}

impl StudioApp {
    pub(crate) fn render_name_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut left = div().flex().flex_col().gap_4().max_w(px(620.)).flex_1().min_w(px(0.)).id("name-left-scroll").overflow_y_scroll().pr(px(4.));

        if self.project.is_none() {
            let zh = self.name_zh.read(cx).value().to_string();
            let en = self.name_en.read(cx).value().to_string();
            let raw_name = if zh.trim().is_empty() { en.as_str() } else { zh.as_str() };
            let preview_dir = unique_project_dir(&self.save_dir, raw_name).display().to_string();
            left = left
                .child(page_title("打印出来，写下你的字"))
                .child(muted_text("选好要写的字印成字帖，写完用扫描仪扫成 PDF 导回来，就能打出自己的字体。全程在电脑本地完成，不需要联网。"))
                .child(
                    paper_panel()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(section_title("给你的字体起个名字"))
                        .child(muted_text("中文名称（自己看着亲切的名字）"))
                        .child(Input::new(&self.name_zh).id("input-name-zh"))
                        .child(muted_text("英文或拼音名称（安装到电脑后显示的名称）"))
                        .child(Input::new(&self.name_en).id("input-name-en"))
                        .child(muted_text("保存位置（会在这个位置下建一个项目文件夹，点「更改位置」换到别的盘或文件夹）"))
                        .child(
                            div().flex().items_center().gap_3()
                                .child(div().flex_1().min_w(px(0.)).text_size(px(12.)).text_color(rgb(MUTED)).child(preview_dir))
                                .child(outline_btn("btn-pick-save-dir", "更改位置", self.busy).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| this.pick_project_save_dir(cx)))),
                        )
                        .child(
                            div().flex().flex_wrap().gap_3().pt_2()
                                .child(primary_btn("btn-create-small", "新建：先写 120 字（约 16 分钟）", false)
                                    .on_click(cx.listener(|this, _, window, cx| this.create_project_with_choice(false, window, cx))))
                                .child(outline_btn("btn-create-daily", "日常一套约 300 字", false)
                                    .on_click(cx.listener(|this, _, window, cx| this.create_project_with_choice(true, window, cx)))),
                        )
                        .child(
                            div().pt_2()
                                .child(outline_btn("btn-open-project", "打开已有的项目文件夹", false)
                                    .on_click(cx.listener(|this, _, _, cx| this.open_project_dialog(cx)))),
                        ),
                );
        } else {
            let proj = self.project.as_ref().unwrap();
            let done = crate::logic::done_char_count(&self.glyphs);
            let target = self.target_chars.len();
            let info = format!(
                "中文名称：{}\n英文名称：{}\n项目位置：{}\n已写好 {} 个字{}",
                proj.meta.family_zh, proj.meta.family_en, proj.root.display(), done,
                if target > 0 { format!("，已生成字帖目标 {} 字", target) } else { "，还没有生成过字帖".into() },
            );
            left = left
                .child(page_title("项目已经就位"))
                .child(
                    paper_panel().flex().flex_col().gap_3()
                        .child(div().flex().flex_col().gap_2().children(info.lines().map(|l| div().text_size(px(13.)).text_color(rgb(0x1E2A32)).child(l.to_string())).collect::<Vec<_>>()))
                        .child(
                            div().flex().gap_3().pt_2()
                                .child(primary_btn("btn-name-go-print", "去印字帖", false)
                                    .on_click(cx.listener(|this, _, _, cx| { this.step = crate::logic::Step::Print; cx.notify(); })))
                                .child(outline_btn("btn-name-go-lib", "去看字导出", false)
                                    .on_click(cx.listener(|this, _, _, cx| { this.step = crate::logic::Step::Library; cx.notify(); })))
                                .child(outline_btn("btn-name-switch", "打开另一个项目", false)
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
            .child(muted_text("浅青横线是写字落笔的基线，提示字印在方框外上方，框内保持干净。"));

        div().size_full().flex().gap_5().p(px(20.)).overflow_hidden().child(left).child(right).into_any_element()
    }

    pub(crate) fn render_print_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let preset = self.current_preset();
        let chars = self.current_chars(cx);
        let pages = if chars.is_empty() { 0 } else { (chars.len() + preset.capacity() - 1) / preset.capacity() };
        let minutes = (chars.len() * 8 + 59) / 60;

        let presets_row = self.render_preset_cards_row(cx);
        let actions = self.render_print_actions(cx);

        let left = div()
            .flex_1().max_w(px(680.)).min_w(px(0.)).id("print-left-scroll").overflow_y_scroll().pr(px(4.0)).flex().flex_col().gap_4()
            .child(page_title("选字，印字帖"))
            .child(muted_text("把想写的字粘贴进来，或者点下面的快捷按钮加字（自动跳过输入框里和字库已写过的字，连点会接着往后加新字）。空格不需要手写。"))
            .child(paper_panel().flex().flex_col().gap_3()
                .child(div().id("chars-input-area").child(Textarea::new(&self.chars_input).h(px(120.))))
                .child(div().flex().flex_wrap().gap_2()
                    .child(outline_btn("qa-ascii", "加英文数字标点", false).on_click(cx.listener(|this, _, window, cx| {
                        let pool = core_template::ascii_set();
                        let n = pool.len();
                        this.append_new_chars(&pool, n, window, cx);
                    })))
                    .child(outline_btn("qa-zhp", "加中文标点", false).on_click(cx.listener(|this, _, window, cx| {
                        let pool = core_template::zh_punctuation_set();
                        let n = pool.len();
                        this.append_new_chars(&pool, n, window, cx);
                    })))
                    .child(outline_btn("qa-hz100", "加汉字 100", false).on_click(cx.listener(|this, _, window, cx| {
                        // 字池传完整 3500 字表，由方法跳过已选/已写的字后取前 100 个新字
                        this.append_new_chars(&core_template::hanzi_level1_all(), 100, window, cx);
                    })))
                    .child(outline_btn("qa-hz300", "加汉字 300", false).on_click(cx.listener(|this, _, window, cx| {
                        this.append_new_chars(&core_template::hanzi_level1_all(), 300, window, cx);
                    })))
                    .child(outline_btn("qa-clear", "清空", false).on_click(cx.listener(|this, _, window, cx| this.set_chars_text(String::new(), window, cx)))),
                )
                .child(div().text_size(px(13.)).text_color(rgb(PINE)).child(
                    format!("已选 {} 字（已自动去重） · 约 {} 页纸 · 慢慢写大约 {} 分钟", chars.len(), pages, minutes)
                )),
            )
            .child(section_title("选一种格子纸"))
            .child(presets_row)
            .child(
                div().w_full().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
                    .flex().items_center().justify_between().gap_3()
                    .child(
                        div().flex().flex_col().gap_1().min_w(px(0.))
                            .child(section_title("方框上方的提示字字体"))
                            .child(muted_text(format!("当前：{} · 只画字形轮廓，不往 PDF 里嵌字体文件", self.current_prompt_font_label()))),
                    )
                    .child(outline_btn("btn-open-pfont", "更改提示字体", self.project.is_none() || self.busy).flex_none()
                        .on_click(cx.listener(|this, _, window, cx| this.open_prompt_font_picker(window, cx)))),
            )
            .child(actions)
            .child(paper_panel().flex().flex_col().gap_1()
                .child(section_title("打印和扫描前看一眼"))
                .child(muted_text("1. 四角黑块是电脑对齐用的，打印和裁剪时千万别裁掉；100% 或「适应页面」打印都可以被自动校正。"))
                .child(muted_text("2. 字写在方框内、靠下的浅青横基线附近，别压住黑色方框线；写错了不用涂改液，下一页或补字帖重写即可。"))
                .child(muted_text("3. 浅青两横一竖参考线在彩色/灰度扫描下会自动消失，不参与定位；扫描选 300–600 DPI 彩色或灰度，别用 1-bit 黑白，笔别用红/橙/粉色。")),
            );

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

        let right = div().w(px(336.)).flex_none().flex().flex_col().gap_3()
            .child(section_title("格子细节（局部放大示意）"))
            .child(
                div().w_full().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
                    .flex().justify_center()
                    .child(img(arc).max_w_full()),
            )
            .child(muted_text(format!("{}：实际整页 {} 列 × {} 行，四角印定位黑块、底部印二维码编号。", preset.label_zh, preset.cols, preset.rows)));

        div().size_full().flex().gap_5().p(px(20.)).overflow_hidden().child(left).child(right).into_any_element()
    }

    fn render_preset_cards_row(&self, cx: &mut Context<Self>) -> Div {
        let cur_id = self.preset_id.as_str();
        all_presets().into_iter().fold(div().flex().gap_3(), |row, p| {
            let selected = p.id == cur_id;
            let desc = format!("每页 {} 格（{} 列 × {} 行）", p.capacity(), p.cols, p.rows);
            row.child(
                div()
                    .id(SharedString::from(format!("preset-card-{}", p.id)))
                    .flex_1().cursor_pointer()
                    .bg(rgb(if selected { SOFT_PINE_BG } else { SHEET }))
                    .border_1()
                    .border_color(rgb(if selected { PINE } else { RULE }))
                    .rounded_md().p_3()
                    .flex().flex_col().gap_1()
                    .child(div().text_size(px(14.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child(p.label_zh))
                    .child(muted_text(desc))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.preset_id = p.id.to_string();
                        cx.notify();
                    })),
            )
        })
    }

    fn render_print_actions(&self, cx: &mut Context<Self>) -> Div {
        let mut actions = div().flex().flex_wrap().gap_3().pt_1()
            .child(primary_btn("btn-generate-pdf", "生成字帖 PDF", self.busy || self.project.is_none())
                .on_click(cx.listener(|this, _, _, cx| this.generate_sheet_from_input(cx))));
        if let Some(pdf) = self.last_exported_pdf.clone() {
            let pdf_open = pdf.clone();
            actions = actions
                .child(outline_btn("btn-open-pdf", "打开 PDF 查看", false)
                    .on_click(move |_, _, cx| cx.open_with_system(&pdf_open)))
                .child(outline_btn("btn-reveal-pdf", "打开所在文件夹", false)
                    .on_click(move |_, _, cx| cx.reveal_path(&pdf)))
                .child(outline_btn("btn-go-import-after-print", "印好了，去收手迹", false)
                    .on_click(cx.listener(|this, _, _, cx| { this.step = crate::logic::Step::Import; cx.notify(); })));
        }
        actions
    }
}
