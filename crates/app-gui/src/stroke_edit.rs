//! 检查器「删除杂笔」会话：点选字形中独立的闭合笔画块（外轮廓连带其内孔），只从基准 SVG 中删掉选中的块。
//! 不改 `glyphs.json` 参数（剩余笔画的现有位置/大小不动，删后外接框不再被杂点拉大），
//! 写入走原子写（自动留 `.svg.bak`），并在会话内保留一步「撤销删除」防误删。

use std::collections::BTreeSet;

use gpui_kit::prelude::*;
use gpui_kit::*;

use core_model::codepoint_key;

use crate::studio::StudioApp;
use kurbo::BezPath;

use crate::theme::{CINNABAR, INK, MUTED, RULE};
use crate::ui_parts::{muted_text, outline_btn, primary_btn};

pub struct StrokeUndo {
    pub cand_id: String,
    pub svg_rel: String,
    pub svg_text: String,
}

pub struct StrokeEditSession {
    pub ch: char,
    pub selected: BTreeSet<usize>,
    pub undo: Option<StrokeUndo>,
}

impl StudioApp {
    pub fn is_stroke_editing(&self, ch: char) -> bool {
        self.stroke_edit.as_ref().is_some_and(|s| s.ch == ch)
    }

    pub fn toggle_stroke_edit(&mut self, ch: char, cx: &mut Context<Self>) {
        if self.stroke_edit.as_ref().is_some_and(|s| s.ch == ch) {
            self.stroke_edit = None;
            cx.notify();
            return;
        }
        let has_outline = self.active_bez(ch).is_some_and(|b| !b.elements().is_empty());
        if !has_outline {
            self.set_status("这个字还没有手写笔迹可清理，先写它或拍照补字。", true, cx);
            return;
        }
        self.persist_live_adjust(cx);
        self.stroke_edit = Some(StrokeEditSession { ch, selected: BTreeSet::new(), undo: None });
        cx.notify();
    }

    /// 画布局部像素 `(local_x, local_y)`（边长 `canvas_size` 的正方形画布）点选笔画块：命中切换勾选，点远处空白清空选择。
    pub fn pick_stroke_group_at_canvas_px(&mut self, local_x: f64, local_y: f64, canvas_size: u32, cx: &mut Context<Self>) {
        let Some(ch) = self.stroke_edit.as_ref().map(|s| s.ch) else { return };
        let (adv, ox, oy, sc) = self.current_adjust_for(ch, cx);
        let Some(base) = self.active_bez(ch) else { return };
        let pt = crate::render_img::canvas_px_to_base_point(&base, adv, sc, ox, oy, canvas_size, local_x, local_y);
        let groups = core_vector::stroke_groups(&base);
        // 容差 40 字体单位（204px 画布约 6.5px）：小墨点不用精确点中圆心也能选中，最近块优先不误选主笔
        let hit = core_vector::hit_stroke_group(&groups, pt, 40.0);
        if let Some(session) = self.stroke_edit.as_mut() {
            match hit {
                Some(idx) => {
                    if !session.selected.insert(idx) { session.selected.remove(&idx); }
                }
                None => session.selected.clear(),
            }
        }
        cx.notify();
    }

    fn refresh_thumb_and_bez_cache(&mut self, cand_id: &str, new_bez: BezPath, adv: u16, ox: i16, oy: i16, sc: f32) {
        self.thumb_cache.remove(&(cand_id.to_string(), adv, ox, oy, sc.to_bits()));
        self.bez_cache.insert(cand_id.to_string(), std::sync::Arc::new(new_bez));
        self.glyphs_rev += 1;
    }

    pub fn delete_selected_strokes(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.stroke_edit.as_ref() else { return };
        if session.selected.is_empty() { return; }
        let ch = session.ch;
        let selected = session.selected.clone();
        let Some(project) = self.project.clone() else { return };
        let Some((svg_rel, cand_id)) = self.glyphs.get(&codepoint_key(ch)).and_then(|e| {
            e.active_candidate().map(|c| (c.svg_path.clone(), c.id.clone()))
        }) else { return };

        let path = project.root.join(&svg_rel);
        let Ok(old_svg) = std::fs::read_to_string(&path) else {
            self.set_status("读取原轮廓文件失败，本次删除未执行。", true, cx);
            return;
        };
        let Ok(base) = core_vector::svg_to_bez(&old_svg) else {
            self.set_status("解析原轮廓失败，本次删除未执行。", true, cx);
            return;
        };
        let new_bez = core_vector::remove_stroke_groups(&base, &selected);
        // 拦截把整字删空：空 path 的 SVG 无法被 svg_to_bez 读回，也会变成无字形空字
        if new_bez.elements().is_empty() {
            self.set_status("不能把整个字的所有笔画都删空（想整体重写请点「拍照重写这个字」），这次删除未执行。", true, cx);
            return;
        }
        let new_svg = core_vector::write_glyph_svg(&new_bez, core_vector::SVG_BASELINE_Y);
        if let Err(e) = core_model::atomic_write(&path, new_svg.as_bytes()) {
            self.set_status(format!("保存清理后的轮廓失败：{e}"), true, cx);
            return;
        }
        let n = selected.len();
        let (adv, ox, oy, sc) = self.stored_adjust_for(ch);
        if let Some(s) = self.stroke_edit.as_mut() {
            s.undo = Some(StrokeUndo { cand_id: cand_id.clone(), svg_rel, svg_text: old_svg });
            s.selected.clear();
        }
        self.refresh_thumb_and_bez_cache(&cand_id, new_bez, adv, ox, oy, sc);
        self.set_status(format!("已删掉 {n} 块杂笔，字身中心已按剩余笔画重算；误删可点「撤销删除」。"), false, cx);
        cx.notify();
    }

    pub fn undo_stroke_delete(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else { return };
        let undo = self.stroke_edit.as_mut().and_then(|s| s.undo.take());
        let Some(undo) = undo else { return };
        let path = project.root.join(&undo.svg_rel);
        if let Err(e) = core_model::atomic_write(&path, undo.svg_text.as_bytes()) {
            if let Some(s) = self.stroke_edit.as_mut() { s.undo = Some(undo); }
            self.set_status(format!("撤销写入失败：{e}"), true, cx);
            return;
        }
        let ch = self.stroke_edit.as_ref().map(|s| s.ch);
        if let (Some(ch), Ok(bez)) = (ch, core_vector::svg_to_bez(&undo.svg_text)) {
            let (adv, ox, oy, sc) = self.stored_adjust_for(ch);
            self.refresh_thumb_and_bez_cache(&undo.cand_id, bez, adv, ox, oy, sc);
        }
        self.set_status("已撤销上次删除，笔画已恢复原样。", false, cx);
        cx.notify();
    }

    pub(crate) fn render_stroke_edit_controls(&self, ch: char, cx: &mut Context<Self>) -> Div {
        let (sel_n, has_undo) = self.stroke_edit.as_ref()
            .map(|s| (s.selected.len(), s.undo.is_some())).unwrap_or((0, false));
        let hint_color = if sel_n > 0 { CINNABAR } else { MUTED };
        div().flex().flex_col().gap_2()
            .child(div().border_t_1().border_color(rgb(RULE)).pt_2()
                .child(div().text_size(px(13.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child("删除杂笔模式")))
            .child(div().text_size(px(12.)).text_color(rgb(hint_color))
                .child(if sel_n > 0 { format!("已选 {sel_n} 块笔迹（红色部分），点「删除选中笔迹」移除。") }
                       else { "点一下字下面的杂点或多余笔画就会标红；可连续点选多块，点空白处取消选择。".to_string() }))
            .child(div().flex().flex_wrap().gap_2()
                .child(primary_btn("btn-delete-strokes", "删除选中笔迹", sel_n == 0 || self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.delete_selected_strokes(cx))))
                .child(outline_btn("btn-undo-stroke-delete", "撤销删除", !has_undo || self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.undo_stroke_delete(cx))))
                .child(outline_btn("btn-exit-stroke-edit", "退出清理", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.is_stroke_editing(ch) { this.stroke_edit = None; cx.notify(); }
                    }))))
            .child(muted_text("只改当前写法这一份笔迹，不影响其它「第 N 次」候选；块内字腔会跟着外轮廓一起删。"))
    }
}

