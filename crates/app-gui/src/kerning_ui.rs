//! 「看字导出」页内的「英文间距微调」（Kerning 字偶距）面板与动作。
//! 存储一致性铁律：先克隆副本修改并写盘成功后才替换内存与递增预览修订号；
//! 失败时内存、打字预览与导出读取的磁盘状态保持完全一致。

use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::{Input, InputState};

use core_font::GlyphInput;
use core_model::{KERNING_MAX, KERNING_MIN, KerningData, kerning_key};

use crate::studio::StudioApp;
use crate::theme::{INK, PINE, RULE, SOFT_PINE_BG};
use crate::ui_parts::{muted_text, outline_btn, primary_btn};

impl StudioApp {
    /// 把新状态原子写盘，成功后才替换内存与刷新预览；失败保持内存不动。
    fn commit_kerning(&mut self, next: KerningData, cx: &mut Context<Self>) -> bool {
        let Some(proj) = &self.project else {
            self.set_status("请先创建或打开字体项目。", true, cx);
            return false;
        };
        match proj.save_kerning(&next) {
            Ok(()) => {
                self.kerning = next;
                self.kerning_rev += 1;
                cx.notify();
                true
            }
            Err(e) => {
                self.set_status(format!("保存英文间距设置失败（界面与预览保持原状态）：{e}"), true, cx);
                false
            }
        }
    }

    pub fn toggle_kerning_panel(&mut self, cx: &mut Context<Self>) {
        self.show_kerning_panel = !self.show_kerning_panel;
        cx.notify();
    }

    pub fn toggle_kerning_enabled(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let mut next = self.kerning.clone();
        next.enabled = !next.enabled;
        let on = next.enabled;
        if self.commit_kerning(next, cx) {
            self.set_status(
                if on { "英文间距微调已开启：打字预览与导出的字体都会应用。" }
                else { "英文间距微调已关闭：打字预览与导出的字体暂不应用（数值仍保留）。" },
                false, cx,
            );
        }
    }

    /// 按当前选用候选笔迹重新生成推荐 auto 表（只刷新 auto，绝不覆盖 manual 与 enabled）。
    pub fn run_auto_kerning(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let Some(proj) = self.project.clone() else {
            self.set_status("请先创建或打开字体项目。", true, cx);
            return;
        };
        let start_root = proj.root.clone();
        // 主线程只做轻量过滤和元数据快照：先过滤掉所有汉字/非目标标点，绝不在这里读盘解析几千个 SVG
        let mut meta: Vec<(char, std::path::PathBuf, u16, i16, i16, f32)> = Vec::new();
        for (key, entry) in &self.glyphs {
            let Some(ch) = core_model::parse_codepoint_key(key) else { continue };
            if !core_font::is_kern_candidate_char(ch) { continue; }
            let Some(cand) = entry.active_candidate() else { continue };
            meta.push((
                ch, proj.root.join(&cand.svg_path),
                entry.advance_width, entry.offset_x, entry.offset_y, entry.scale,
            ));
        }
        if meta.is_empty() {
            self.set_status("字库里还没有可参与间距估算的英文或标点，请先导入字帖或拍照补字。", true, cx);
            return;
        }

        self.spawn_bg(
            "正在按你的笔迹估算英文间距…",
            move || {
                let mut inputs: Vec<GlyphInput> = Vec::new();
                for (ch, path, adv, ox, oy, sc) in meta {
                    let Ok(svg) = std::fs::read_to_string(&path) else { continue };
                    let Ok(bez) = core_vector::svg_to_bez(&svg) else { continue };
                    if bez.elements().is_empty() { continue; }
                    inputs.push(GlyphInput { ch, outline: Some(bez), advance_width: adv, offset_x: ox, offset_y: oy, scale: sc });
                }
                core_font::auto_kern_pairs(&inputs)
            },
            move |this, auto_map: std::collections::BTreeMap<String, i16>, cx| {
                // 防跨项目串写：若期间切换了项目则丢弃结果
                let cur_root = this.project.as_ref().map(|p| p.root.clone());
                if cur_root.as_ref() != Some(&start_root) { return; }
                // 以当前最新内存态为基底只替换 auto：保留任务运行期间用户对 manual / enabled 的最新状态
                let mut next = this.kerning.clone();
                next.auto = auto_map;
                let n = next.auto.len();
                if this.commit_kerning(next, cx) {
                    this.set_status(
                        format!("已生成 {n} 组英文间距推荐（手动改过和开关状态保持不变；如需开启可点「开启字偶距」）。"),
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
        if self.busy { return; }
        let Some((l, r)) = self.selected_pair_from_inputs(cx) else {
            self.set_status("左右两个框各填 1 个字符（例如左边 T、右边 o），再点收紧或拉开。", true, cx);
            return;
        };
        let (cur, _) = self.kerning.pair_value(l, r);
        let next_v = (cur as i32 + delta as i32).clamp(KERNING_MIN as i32, KERNING_MAX as i32) as i16;
        let mut next = self.kerning.clone();
        next.manual.insert(kerning_key(l, r), next_v);
        next.enabled = true;
        if self.commit_kerning(next, cx) {
            self.set_status(format!("「{l}{r}」这对间距已设为 {:+}（手动）。只影响这一组搭配，不影响其它字。", next_v), false, cx);
        }
    }

    pub fn reset_selected_pair(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let Some((l, r)) = self.selected_pair_from_inputs(cx) else { return };
        let mut next = self.kerning.clone();
        next.manual.remove(&kerning_key(l, r));
        if self.commit_kerning(next, cx) {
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
            .child(outline_btn("btn-kerning-toggle-on", if enabled { "关闭字偶距" } else { "开启字偶距" }, busy)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_kerning_enabled(cx))));

        let row2 = div().flex().flex_wrap().items_center().gap_2()
            .child(div().w(px(62.)).flex_none().child(Input::new(&left_e).id("input-kern-left")))
            .child(div().w(px(62.)).flex_none().child(Input::new(&right_e).id("input-kern-right")))
            .child(div().text_size(px(12.)).text_color(rgb(PINE)).child(pair_info))
            .child(outline_btn("btn-kern-tighter", "收紧 20", busy)
                .on_click(cx.listener(|this, _, _, cx| this.adjust_selected_pair(-20, cx))))
            .child(outline_btn("btn-kern-looser", "拉开 20", busy)
                .on_click(cx.listener(|this, _, _, cx| this.adjust_selected_pair(20, cx))))
            .child(outline_btn("btn-kern-reset-one", "这对恢复自动", busy)
                .on_click(cx.listener(|this, _, _, cx| this.reset_selected_pair(cx))));

        let list = div().id("kern-pair-list").h(px(74.)).w_full().overflow_y_scroll().flex().flex_col().gap_1();
        let list: AnyElement = if rows.is_empty() {
            div().child(muted_text("还没有非零的字偶距调整。点「按笔迹生成推荐」一键估算，或在上方输入两个字点「收紧 20」。"))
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
            l_box.into_any_element()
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
