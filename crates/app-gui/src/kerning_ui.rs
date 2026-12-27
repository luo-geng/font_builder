//! 「看字导出」页内的「英文间距微调」（Kerning 字偶距）面板与动作。
//! 自动初值（auto）与手动覆盖（manual）分开存 kerning.json：手动调过的字对永不被重算推荐覆盖。

use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::{Input, InputState};

use core_font::GlyphInput;
use core_model::{KERNING_MAX, KERNING_MIN, kerning_key};

use crate::studio::StudioApp;
use crate::theme::{INK, PINE, RULE, SOFT_PINE_BG};
use crate::ui_parts::{muted_text, outline_btn, primary_btn};

impl StudioApp {
    fn persist_kerning(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(proj) = &self.project else {
            self.set_status("请先创建或打开字体项目。", true, cx);
            return false;
        };
        match proj.save_kerning(&self.kerning) {
            Ok(()) => {
                self.kerning_rev += 1;
                cx.notify();
                true
            }
            Err(e) => {
                self.set_status(format!("保存英文间距设置失败：{e}"), true, cx);
                false
            }
        }
    }

    pub fn toggle_kerning_panel(&mut self, cx: &mut Context<Self>) {
        self.show_kerning_panel = !self.show_kerning_panel;
        cx.notify();
    }

    pub fn toggle_kerning_enabled(&mut self, cx: &mut Context<Self>) {
        self.kerning.enabled = !self.kerning.enabled;
        let on = self.kerning.enabled;
        if self.persist_kerning(cx) {
            self.set_status(
                if on { "英文间距微调已开启：打字预览与导出的字体都会应用。" }
                else { "英文间距微调已关闭：打字预览与导出的字体暂不应用这些间距（数值仍保留）。" },
                false, cx,
            );
        }
    }

    /// 按当前选用候选笔迹重新生成推荐 auto 表（只刷新 auto，绝不覆盖 manual）。
    pub fn run_auto_kerning(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.project.is_none() { return; }
        let mut inputs: Vec<GlyphInput> = Vec::new();
        let keys: Vec<String> = self.glyphs.keys().cloned().collect();
        for key in keys {
            let Some(ch) = core_model::parse_codepoint_key(&key) else { continue };
            let (adv, ox, oy, sc) = match self.glyphs.get(&key) {
                Some(e) if e.active_candidate().is_some() => (e.advance_width, e.offset_x, e.offset_y, e.scale),
                _ => continue,
            };
            let outline = self.active_bez(ch).map(|arc| (*arc).clone());
            if outline.is_none() { continue; }
            inputs.push(GlyphInput { ch, outline, advance_width: adv, offset_x: ox, offset_y: oy, scale: sc });
        }
        if inputs.is_empty() {
            self.set_status("字库里还没有完成的手写字，请先导入字帖或拍照补字后再生成推荐间距。", true, cx);
            return;
        }

        self.spawn_bg(
            "正在按你的笔迹估算英文间距…",
            move || core_font::auto_kern_pairs(&inputs),
            |this, auto_map: std::collections::BTreeMap<String, i16>, cx| {
                let n = auto_map.len();
                this.kerning.auto = auto_map;
                this.kerning.enabled = true;
                if this.persist_kerning(cx) {
                    let manual_n = this.kerning.manual.len();
                    this.set_status(
                        format!("已生成 {n} 组英文间距推荐并已开启。手动调过的 {manual_n} 组保持不变；可在「打字试试」输入英文看效果。"),
                        false, cx,
                    );
                }
            },
            cx,
        );
    }

    fn selected_pair_from_inputs(&self, cx: &App) -> Option<(char, char)> {
        let one_char = |e: &Entity<InputState>| -> Option<char> {
            let txt = e.read(cx).value().to_string();
            let mut it = txt.trim().chars();
            let c = it.next()?;
            if it.next().is_some() || c.is_control() { None } else { Some(c) }
        };
        Some((one_char(&self.kerning_left_input)?, one_char(&self.kerning_right_input)?))
    }

    pub fn adjust_selected_pair(&mut self, delta: i16, cx: &mut Context<Self>) {
        let Some((l, r)) = self.selected_pair_from_inputs(cx) else {
            self.set_status("左右两个框各填 1 个字符（例如左边 T、右边 o），再点收紧或拉开。", true, cx);
            return;
        };
        let (cur, _) = self.kerning.pair_value(l, r);
        let next = (cur as i32 + delta as i32).clamp(KERNING_MIN as i32, KERNING_MAX as i32) as i16;
        self.kerning.manual.insert(kerning_key(l, r), next);
        self.kerning.enabled = true;
        if self.persist_kerning(cx) {
            self.set_status(format!("「{l}{r}」这对间距已设为 {:+}（手动）。只影响这一组搭配，不影响其它字。", next), false, cx);
        }
    }

    pub fn reset_selected_pair(&mut self, cx: &mut Context<Self>) {
        let Some((l, r)) = self.selected_pair_from_inputs(cx) else { return };
        self.kerning.manual.remove(&kerning_key(l, r));
        if self.persist_kerning(cx) {
            self.set_status(format!("「{l}{r}」已恢复为自动/默认间距。"), false, cx);
        }
    }

    pub fn fill_pair_inputs(&mut self, l: char, r: char, window: &mut Window, cx: &mut Context<Self>) {
        self.kerning_left_input.update(cx, |s, cx| s.set_value(l.to_string(), window, cx));
        self.kerning_right_input.update(cx, |s, cx| s.set_value(r.to_string(), window, cx));
        cx.notify();
    }

    pub(crate) fn render_kerning_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let enabled = self.kerning.enabled;
        let busy = self.busy || self.project.is_none();
        let pair_info = self.selected_pair_from_inputs(cx)
            .map(|(l, r)| {
                let (v, src) = self.kerning.pair_value(l, r);
                format!("{l}{r}：当前 {:+}（{src}）", v)
            })
            .unwrap_or_else(|| "左右各填 1 个字符".to_string());
        let rows = self.kerning.effective_display_rows();
        let left_e = self.kerning_left_input.clone();
        let right_e = self.kerning_right_input.clone();

        let row1 = div().flex().flex_wrap().items_center().gap_2()
            .child(muted_text(if enabled { "字偶距已开启（导出 .ttf 写入 GPOS）" } else { "字偶距已关闭（数值保留但不生效）" }))
            .child(primary_btn("btn-kerning-auto", "按笔迹生成推荐", busy)
                .on_click(cx.listener(|this, _, _, cx| this.run_auto_kerning(cx))))
            .child(outline_btn("btn-kerning-toggle-on", if enabled { "关闭字偶距" } else { "开启字偶距" }, false)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_kerning_enabled(cx))));

        let row2 = div().flex().flex_wrap().items_center().gap_2()
            .child(div().w(px(62.)).flex_none().child(Input::new(&left_e).id("input-kern-left")))
            .child(div().w(px(62.)).flex_none().child(Input::new(&right_e).id("input-kern-right")))
            .child(div().text_size(px(12.)).text_color(rgb(PINE)).child(pair_info))
            .child(outline_btn("btn-kern-tighter", "收紧 20", false)
                .on_click(cx.listener(|this, _, _, cx| this.adjust_selected_pair(-20, cx))))
            .child(outline_btn("btn-kern-looser", "拉开 20", false)
                .on_click(cx.listener(|this, _, _, cx| this.adjust_selected_pair(20, cx))))
            .child(outline_btn("btn-kern-reset-one", "这对恢复自动", false)
                .on_click(cx.listener(|this, _, _, cx| this.reset_selected_pair(cx))));

        let list = div().id("kern-pair-list").h(px(74.)).w_full().overflow_y_scroll().flex().flex_col().gap_1();
        let list: AnyElement = if rows.is_empty() {
            div().child(muted_text("还没有非零的字偶距调整。点「按笔迹生成推荐」一键估算，或在上方输入两个字点「收紧 20」。点下面条目可把它填入上方继续调。"))
                .into_any_element()
        } else {
            let mut l_box = list;
            for (idx, (l, r, v, manual)) in rows.iter().take(120).enumerate() {
                let (l, r) = (*l, *r);
                let label = format!("「{l}{r}」 {:+}（{}）", v, if *manual { "手动" } else { "自动" });
                l_box = l_box.child(
                    outline_btn(SharedString::from(format!("btn-kern-row-{idx}")), label, false)
                        .w_full()
                        .on_click(cx.listener(move |this, _, window, cx| this.fill_pair_inputs(l, r, window, cx))),
                );
            }
            div().flex().flex_col().gap_1().child(l_box)
                .when(rows.len() > 120, |d| d.child(muted_text(format!("仅显示前 120 条（共 {} 条），可在上方直接输入字符修改。", rows.len()))))
                .into_any_element()
        };

        div()
            .w_full().bg(rgb(SOFT_PINE_BG)).border_1().border_color(rgb(RULE)).rounded_md().p(px(10.))
            .flex().flex_col().gap_2()
            .child(div().flex().items_center().gap_2()
                .child(div().text_size(px(13.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child("英文间距微调（字偶距）"))
                .child(muted_text("只调指定两个字挨一起的间距，不改字本身宽度；全角中文不参与。")))
            .child(row1)
            .child(row2)
            .child(list)
            .into_any_element()
    }
}
