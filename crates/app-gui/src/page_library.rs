use std::ops::Range;
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::slider::Slider;
use gpui_kit::uniform_list;

use core_model::{codepoint_key, parse_codepoint_key};

use crate::logic::{Filter, Step, compute_missing, glyph_matches_filter};
use crate::render_img::{render_inspector_paper, render_typing_strip, rgba_to_render_image};
use crate::studio::StudioApp;
use crate::theme::{INK, MUTED, PINE, RULE, SHEET};
use crate::ui_parts::*;

#[derive(Clone)]
struct CellUi {
    ch: char,
    done: bool,
    multi: bool,
    selected: bool,
    just_added: bool,
    thumb: Arc<RenderImage>,
}

impl StudioApp {
    pub(crate) fn render_library_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (filtered, done_count, target_count) = self.filtered_library();
        let cols = if self.selected_char.is_some() { 5 } else { 8 };

        let filter_bar = Filter::ALL.into_iter().fold(div().flex().flex_wrap().gap_1(), |row, f| {
            row.child(
                toggle_btn(format!("filter-{}", f.label()), f.label(), false, self.filter == f)
                    .on_click(cx.listener(move |this, _, _, cx| { this.filter = f; cx.notify(); })),
            )
        });

        let filter_info = div().flex().flex_wrap().items_center().justify_between().gap_2().w_full()
            .child(filter_bar)
            .child(muted_text(format!("已写好 {done_count} 字{} · 当前 {} 格",
                if target_count > 0 { format!(" / 目标 {target_count}") } else { String::new() }, filtered.len())));

        let grid = self.render_glyph_grid(filtered, cols, cx);
        let typing_bar = self.render_typing_bar(window, cx);
        let left_col = div()
            .flex_1().min_w(px(0.)).flex().flex_col().gap_3().min_h(px(0.))
            .child(filter_info)
            .child(grid)
            .child(typing_bar);
        let inspector: Option<AnyElement> = self.selected_char.map(|ch| self.render_inspector(ch, cx));

        div().size_full().flex().gap_4().p(px(16.)).overflow_hidden().child(left_col).children(inspector).into_any_element()
    }

    /// 当前筛选条件下的字符序列与进度计数（带缓存，避免每帧重建大列表）。
    fn filtered_library(&mut self) -> (Arc<Vec<char>>, usize, usize) {
        let done_count = crate::logic::done_char_count(&self.glyphs);
        let target_count = self.target_chars.len();

        // 列表筛选只在字库版本、筛选条件、列数模式变化时重算；动画/悬停/无关重绘直接复用 Arc 切片
        let filtered: Arc<Vec<char>> = match &self.lib_filter_cache {
            Some((rev, f, has_sel, list)) if *rev == self.glyphs_rev && *f == self.filter && *has_sel == self.selected_char.is_some() => list.clone(),
            _ => {
                let mut all_chars = self.target_chars.clone();
                let mut seen: std::collections::HashSet<char> = all_chars.iter().copied().collect();
                let mut extra: Vec<char> = self.glyphs.keys().filter_map(|k| parse_codepoint_key(k)).collect();
                extra.sort();
                for ch in extra {
                    if seen.insert(ch) { all_chars.push(ch); }
                }
                let list: Vec<char> = all_chars.into_iter().filter(|ch| {
                    glyph_matches_filter(*ch, crate::logic::char_is_done(&self.glyphs, *ch), self.filter)
                }).collect();
                let arc = Arc::new(list);
                self.lib_filter_cache = Some((self.glyphs_rev, self.filter, self.selected_char.is_some(), arc.clone()));
                arc
            }
        };

        (filtered, done_count, target_count)
    }

    /// 字格网格：只渲染当前筛选列表；缩略图在 uniform_list 闭包内对可见行按需生成。
    fn render_glyph_grid(&mut self, filtered: Arc<Vec<char>>, cols: usize, cx: &mut Context<Self>) -> AnyElement {
        // 只按行号索引字符切片，不为每行分配 Vec；缩略图在 uniform_list 闭包里按可见行按需生成
        let row_count = filtered.len().div_ceil(cols);
        let weak = cx.weak_entity();

        let grid: AnyElement = if self.project.is_none() {
            paper_panel().child(body_text("还没有打开项目。点左侧「起名字」新建或打开项目。")).into_any_element()
        } else if row_count == 0 {
            paper_panel().flex().flex_col().items_center().justify_center().h(px(220.)).gap_3()
                .child(body_text("这一类里暂时没有格子。"))
                .child(outline_btn("btn-lib-go-print", "去印字帖或生成补字帖", false)
                    .on_click(cx.listener(|this, _, _, cx| { this.step = Step::Print; cx.notify(); })))
                .into_any_element()
        } else {
            div().flex_1().min_h(px(140.)).bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_2()
                .child(
                    uniform_list("glyph-uniform-list", row_count, move |range: Range<usize>, _w: &mut Window, app: &mut App| -> Vec<AnyElement> {
                        // 只对当前可见行生成缩略图（经真 LRU 缓存命中则直接复用）
                        let cells_per_rows = weak.update(app, |this, app_cx| {
                            let mut out_rows: Vec<Vec<CellUi>> = Vec::new();
                            for r in range.clone() {
                                let start = r * cols;
                                if start < filtered.len() {
                                    let end = (start + cols).min(filtered.len());
                                    let row_chars = &filtered[start..end];
                                    let mut cells = Vec::with_capacity(row_chars.len());
                                    for &ch in row_chars {
                                        let done = crate::logic::char_is_done(&this.glyphs, ch);
                                        let multi = this.glyphs.get(&codepoint_key(ch)).map(|e| e.candidates.len() > 1).unwrap_or(false);
                                        let selected = this.selected_char == Some(ch);
                                        let just_added = this.just_added_char == Some(ch);
                                        let thumb = if done {
                                            this.glyph_thumb(ch, app_cx).unwrap_or_else(|| this.missing_thumb(ch))
                                        } else {
                                            this.missing_thumb(ch)
                                        };
                                        cells.push(CellUi { ch, done, multi, selected, just_added, thumb });
                                    }
                                    out_rows.push(cells);
                                }
                            }
                            out_rows
                        }).unwrap_or_default();
                        let mut out = Vec::new();
                        for cells in cells_per_rows {
                            let mut row = div().flex().gap_2().items_center().w_full().h(px(104.));
                            for c in cells {
                                let ch = c.ch;
                                let weak = weak.clone();
                                let border_hex = if c.selected { PINE } else { crate::theme::RULE };
                                let mut card = div()
                                    .id(SharedString::from(format!("glyph-cell-{:04X}", ch as u32)))
                                    .w(px(88.)).h(px(94.)).cursor_pointer()
                                    .bg(rgb(SHEET)).rounded_sm().border_1()
                                    .border_color(rgb(border_hex))
                                    .flex().items_center().justify_center()
                                    .child(img(c.thumb.clone()).w(px(82.)).h(px(82.)))
                                    .on_click(move |_, window, app| {
                                        let _ = weak.update(app, |this, cx| this.select_char(ch, window, cx));
                                    });
                                if c.just_added {
                                    let hl = div().w(px(88.)).h(px(94.)).rounded_sm().border_2().border_color(rgb(PINE))
                                        .with_animation(
                                            SharedString::from(format!("cell-just-added-{:04X}", ch as u32)),
                                            Animation::new(std::time::Duration::from_millis(900)).with_easing(ease_in_out),
                                            |el: Div, d: f32| el.opacity(1.0 - d),
                                        );
                                    card = card.child(div().absolute().top(px(-2.)).left(px(-2.)).child(hl));
                                }
                                if c.multi {
                                    card = card.child(div().absolute().top(px(5.)).right(px(5.)).w(px(7.)).h(px(7.)).rounded_full().bg(rgb(PINE)));
                                }
                                if !c.done {
                                    card = card.child(div().absolute().bottom(px(3.)).right(px(5.)).text_size(px(11.)).text_color(rgb(MUTED)).child("缺"));
                                }
                                row = row.child(card);
                            }
                            out.push(row.into_any_element());
                        }
                        out
                    }).size_full(),
                )
                .into_any_element()
        };
        grid
    }

    /// 底部「打字试试」与英文间距面板：只在本句字符参数或字偶距变化时重排预览图。
    fn render_typing_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let phrase = self.phrase_input.read(cx).value().to_string();
        let missing = compute_missing(&phrase, &self.glyphs);
        let vw: f32 = window.viewport_size().width.into();
        // 精确扣除侧栏、内边距、右侧检查器、卡片内边距与右侧缺字栏宽，保证预览图不被裁切
        let reserved = if self.selected_char.is_some() { 216.0 + 32.0 + 16.0 + 292.0 + 24.0 + 12.0 + 158.0 + 20.0 } else { 216.0 + 32.0 + 24.0 + 12.0 + 158.0 + 20.0 };
        let strip_max_w = ((vw - reserved).max(260.0)) as u32;
        let mut entries = Vec::new();
        let mut fingerprint = Vec::new();
        for ch in phrase.chars() {
            let (adv, ox, oy, sc) = self.current_adjust_for(ch, cx);
            let bez = self.active_bez(ch);
            let cand_id = self.glyphs.get(&codepoint_key(ch)).and_then(|e| e.active_candidate()).map(|c| c.id.clone());
            fingerprint.push((ch, adv, ox, oy, sc.to_bits(), cand_id));
            entries.push((ch, bez, adv, ox, oy, sc));
        }
        // 缓存键只看句中实际字符的参数与候选，不掺全局 glyphs_rev：拖句外其它字的滑块不重排打字条
        let strip_key = (phrase, strip_max_w, self.kerning_rev, fingerprint);
        if !self.typing_strip_cache.as_ref().is_some_and(|(k, ..)| k == &strip_key) {
            let (img, _) = render_typing_strip(&entries, &self.kerning_char_map(), strip_max_w);
            let (w, h) = (img.width(), img.height());
            let arc = rgba_to_render_image(img);
            self.typing_strip_cache = Some((strip_key, arc, w, h));
        }
        let (_, strip_arc, strip_w, strip_h) = self.typing_strip_cache.as_ref().unwrap();

        let missing_label = if missing.is_empty() {
            "这句话里的字都已经有了".to_string()
        } else {
            let preview: String = missing.iter().take(10).collect();
            format!("还缺 {} 字：{}{}", missing.len(), preview, if missing.len() > 10 { "…" } else { "" })
        };

        let typing_bar = div()
            .w_full().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
            .flex().flex_col().gap_2()
            .child(
                div().flex().items_center().gap_2()
                    .child(div().text_size(px(14.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM).child("打字试试"))
                    .child(div().flex_1().min_w(px(0.)).child(Input::new(&self.phrase_input).id("input-phrase")))
                    .child(outline_btn("btn-toggle-kerning", if self.show_kerning_panel { "收起英文间距" } else { "英文间距微调" }, false)
                        .flex_none()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_kerning_panel(cx)))),
            )
            .child(
                div().flex().items_center().justify_between().gap_3()
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden()
                        .child(div().border_1().border_color(rgb(RULE)).rounded_sm()
                            .child(img(strip_arc.clone()).w(px(*strip_w as f32)).h(px(*strip_h as f32)))))
                    .child(
                        div().w(px(158.)).flex_none().flex().flex_col().items_end().gap_2()
                            .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(missing_label))
                            .child(primary_btn("btn-make-patch", "一键生成缺字补字", missing.is_empty() || self.busy || self.project.is_none())
                                .on_click(cx.listener(|this, _, _, cx| this.make_patch_from_phrase(cx)))),
                    ),
            )
            .when(self.show_kerning_panel, |d| d.child(self.render_kerning_section(cx)));
        typing_bar
    }

    fn render_inspector(&mut self, ch: char, cx: &mut Context<Self>) -> AnyElement {
        let (adv, ox, oy, sc) = self.current_adjust_for(ch, cx);
        let (cand_list, active_id_owned) = self.glyphs.get(&codepoint_key(ch))
            .map(|e| (e.candidates.clone(), e.active_id.clone()))
            .unwrap_or_default();
        let active_id = active_id_owned.as_str();
        let key = format!("{:?}|{}|{}|{}|{}|{}|{}|{}", self.selected_char, active_id, adv, ox, oy, sc, self.glyphs_rev, cand_list.len());

        let cached = self.inspector_cache.as_ref().and_then(|(k, arc)| if k == &key { Some(arc.clone()) } else { None });
        let canvas_arc = cached.unwrap_or_else(|| {
            let img = if let Some(bez) = self.active_bez(ch) {
                render_inspector_paper(&bez, adv, sc, ox, oy, 204)
            } else {
                crate::render_img::render_ref_glyph_in_box(ch, 204, [0xC4, 0xCF, 0xC9], 0.8)
            };
            let arc = rgba_to_render_image(img);
            self.inspector_cache = Some((key, arc.clone()));
            arc
        });

        let cand_row = cand_list.iter().enumerate().fold(div().flex().flex_wrap().gap_1(), |row, (idx, c)| {
            let cid = c.id.clone();
            let is_act = c.id == active_id;
            row.child(
                toggle_btn(format!("cand-btn-{idx}"), format!("第 {} 次", idx + 1), false, is_act)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_candidate(ch, &cid, cx);
                    })),
            )
        });

        div()
            .w(px(292.)).flex_none().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
            .flex().flex_col().gap_2()
            .child(
                div().flex().items_center().justify_between()
                    .child(div().text_size(px(20.)).text_color(rgb(INK)).child(format!("「{ch}」")))
                    .child(outline_btn("btn-close-inspector", "收起", false)
                        .on_click(cx.listener(|this, _, _, cx| { this.selected_char = None; cx.notify(); }))),
            )
            .child(muted_text(format!("U+{:04X} · {} 种写法", ch as u32, cand_list.len())))
            .child(cand_row)
            .child(div().flex().justify_center()
                .child(div().border_1().border_color(rgb(RULE)).rounded_sm()
                    .child(img(canvas_arc).w(px(204.)).h(px(204.)))))
            .child(slider_row("大小", format!("{:.0}%", sc * 100.0), &self.s_scale))
            .child(slider_row("高低", format!("{}", oy), &self.s_offy))
            .child(slider_row("左右位置", format!("{}", ox), &self.s_offx))
            .child(slider_row("字间距", format!("{}", adv), &self.s_adv))
            .child(muted_text("拖动实时预览，松手保存。"))
            .child(div().flex().flex_wrap().gap_2()
                .child(outline_btn("btn-reset-adjust", "恢复默认", false)
                    .on_click(cx.listener(move |this, _, window, cx| this.reset_adjust_for(ch, window, cx))))
                .child(outline_btn("btn-replace-image", "拍照重写这个字", self.busy || self.project.is_none())
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_photo_for_sheet(Some(ch), cx)))),
            )
            .into_any_element()
    }
}

fn slider_row(label: &str, val: String, state: &Entity<gpui_kit::component::slider::SliderState>) -> Div {
    div().flex().flex_col().gap_1()
        .child(
            div().flex().justify_between()
                .child(div().text_size(px(12.)).text_color(rgb(INK)).child(label.to_string()))
                .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(val)),
        )
        .child(Slider::new(state).w_full())
}
