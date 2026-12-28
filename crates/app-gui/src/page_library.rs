use std::ops::Range;
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::Slider;
use gpui_kit::uniform_list;
use gpui_kit::base::ElementExt;

use core_model::codepoint_key;

use crate::logic::{BatchSummary, Filter, Step, compute_missing, glyph_in_batch, glyph_matches_filter};
use crate::render_img::{render_inspector_paper, render_typing_strip, rgba_to_render_image};
use crate::studio::{StudioApp, slider_single};
use crate::theme::{INK, MUTED, PINE, RULE, SHEET, SOFT_PINE_BG};
use crate::ui_parts::*;

#[derive(Clone)]
struct CellUi {
    ch: char,
    done: bool,
    multi: bool,
    checked: bool,
    locked: bool,
    just_added: bool,
    thumb: Arc<RenderImage>,
}

impl StudioApp {
    pub(crate) fn render_library_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // 右侧栏宽度恒定 292px；列数只随窗口宽度计算、绝不随选中数量变化（选中/取消时字格位置不跳动）
        let vw: f32 = window.viewport_size().width.into();
        let cols = ((vw - 584.0).max(300.0) / 94.0).floor() as usize;
        let cols = cols.clamp(4, 10);
        let searching = !self.search_input.read(cx).value().trim().is_empty();
        let filter_bar = div().flex().items_center().gap_2().w_full()
            .child(div().w(px(52.)).flex_none().text_size(px(12.)).text_color(rgb(MUTED)).child("分类"))
            .child(div().flex().flex_wrap().gap_1().children(Filter::ALL.into_iter().map(|f| {
                toggle_btn(format!("filter-{}", f.label()), f.label(), false, self.filter == f)
                    .compact()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.persist_live_adjust(cx);
                        this.filter = f;
                        cx.notify();
                    }))
            })))
            .child(
                div().flex_1().min_w(px(0.)).flex().items_center().justify_end().gap_1()
                    .when(searching, |d| {
                        d.child(div().text_size(px(12.)).text_color(rgb(PINE)).child("搜索中"))
                            .child(outline_btn("btn-clear-search", "清除", false).compact()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.search_input.update(cx, |s, cx| s.set_value("", window, cx));
                                    cx.notify();
                                })))
                    })
                    .child(div().w(px(196.)).flex_none().child(Input::new(&self.search_input).id("input-search-char"))),
            );

        let batch_bar = self.render_batch_bar(cx);
        let selection_bar = self.render_selection_bar(cx);
        let filtered = self.filtered_library(cx);
        let grid = self.render_glyph_grid(filtered, cols, cx);
        let typing_bar = self.render_typing_bar(window, cx);
        let has_written_any = self.glyphs.values().any(|e| e.active_candidate().is_some());
        let left_col = div()
            .flex_1().min_w(px(0.)).flex().flex_col().gap_2().min_h(px(0.))
            .when(self.project.is_some() && !has_written_any, |d| {
                d.child(
                    div().w_full().flex_none().bg(rgb(SOFT_PINE_BG)).rounded_md().px_3().py_2()
                        .flex().flex_wrap().items_center().justify_between().gap_2()
                        .child(div().text_size(px(12.)).text_color(rgb(INK)).child("还没写过字（浅灰「缺」字）："))
                        .child(
                            div().flex().items_center().gap_2()
                                .child(compact_btn("btn-lib-empty-go-print", "去印字帖", self.busy).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| { this.step = Step::Print; cx.notify(); })))
                                .child(compact_btn("btn-lib-empty-go-import", "去收手迹", self.busy).flex_none()
                                    .on_click(cx.listener(|this, _, _, cx| { this.step = Step::Import; cx.notify(); }))),
                        ),
                )
            })
            // 固定高度条一律 flex_none，绝不被纵向 flex 压缩变形；弹性空间全留给中间字格网格
            .child(filter_bar.flex_none())
            .child(batch_bar.flex_none())
            .child(selection_bar)
            .child(grid)
            .child(typing_bar.flex_none());

        div().size_full().flex().gap_4().p(px(16.)).overflow_hidden()
            .child(left_col)
            .child(self.render_side_panel(cx))
            .into_any_element()
    }

    /// 顶部纯选择工具条：只管「选哪些」（全选当前 / 清空 / 选择计数与状态）；所有调整参数与统一按钮都在右侧栏。
    fn render_selection_bar(&mut self, cx: &mut Context<Self>) -> Div {
        let n = self.selected_chars.len();
        let editable_n = self.editable_selected_count();
        let locked_in_sel = n.saturating_sub(editable_n);
        let right_label: AnyElement = if n == 0 {
            muted_text("点字格勾选，点字格旁空白取消").into_any_element()
        } else {
            let text = if locked_in_sel == n { format!("已选 {n} 字 · 全部锁定") } else if locked_in_sel > 0 { format!("已选 {n} 字（{editable_n} 个可调）") } else { format!("已选 {n} 字") };
            div().text_size(px(12.)).text_color(rgb(PINE)).font_weight(FontWeight::MEDIUM).child(text).into_any_element()
        };
        div()
            .w_full().flex_none().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().px_3().py_2()
            .flex().flex_wrap().items_center().justify_between().gap_2()
            .child(
                div().flex().items_center().gap_2()
                    .child(outline_btn("btn-select-all", "全选当前", self.project.is_none())
                        .compact()
                        .on_click(cx.listener(|this, _, _, cx| this.select_all_visible(cx))))
                    .child(outline_btn("btn-clear-selection", "清空", n == 0)
                        .compact()
                        .on_click(cx.listener(|this, _, _, cx| this.clear_selection(cx)))),
            )
            .child(right_label)
    }

    /// 右侧固定调整栏：0/1/N 选中时「统一为标准大小、锁定/解锁」按钮与「大小/高低/左右位置」控制条位置恒定；
    /// 多选只是不显示单字画布与候选信息，控制条照常显示。
    fn render_side_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(ch) = self.single_selected_char() {
            return self.render_inspector(ch, cx);
        }
        let n = self.selected_chars.len();
        let editable_n = self.editable_selected_count();
        let all_locked = self.selected_all_locked();
        let b_sc = slider_single(&self.b_scale.read(cx).value());
        let b_ox = slider_single(&self.b_offx.read(cx).value()).round() as i32;
        let b_oy = slider_single(&self.b_offy.read(cx).value()).round() as i32;
        let slider_off = editable_n == 0 || self.busy || self.project.is_none();
        let fmt_off = |v: i32| if v > 0 { format!("+{v}") } else { format!("{v}") };
        let hint = if n == 0 {
            "先在左边勾选字格（或用上方「全选当前」），这里的大小/高低/左右就会对选中的字生效。".to_string()
        } else if all_locked {
            "选中的字都已锁定。点上方「解锁选中」按钮后才能调整它们。".to_string()
        } else {
            format!("松手应用到 {editable_n} 个未锁定字并复位；大小绕各字中心缩放、字宽不动，锁定字自动跳过。")
        };

        div()
            .w(px(292.)).flex_none().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
            .flex().flex_col().gap_2()
            .child(
                div().flex().items_center().justify_between()
                    .child(div().text_size(px(16.)).text_color(rgb(INK)).font_weight(FontWeight::MEDIUM)
                        .child(if n == 0 { "笔迹调整".to_string() } else { format!("已选 {n} 个字") }))
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(if n == 0 { "未选择" } else { "批量调整" })),
            )
            .child(self.render_unified_buttons(cx))
            .child(slider_row("大小", format!("{:.0}%", b_sc * 100.0), &self.b_scale, slider_off))
            .child(slider_row("高低", fmt_off(b_oy), &self.b_offy, slider_off))
            .child(slider_row("左右位置", fmt_off(b_ox), &self.b_offx, slider_off))
            .child(muted_text(hint))
            .into_any_element()
    }

    /// 右侧栏共用的统一操作按钮组：只有这一处实例（0 选中禁用、1 个/N 个选中都作用于当前 selected_chars）。
    fn render_unified_buttons(&self, cx: &mut Context<Self>) -> Div {
        let editable_n = self.editable_selected_count();
        let has_sel = !self.selected_chars.is_empty();
        let all_locked = self.selected_all_locked();
        div().flex().flex_wrap().gap_2()
            .child(primary_btn("btn-standardize-selected", "统一为标准大小", editable_n == 0 || self.busy || self.project.is_none())
                .on_click(cx.listener(|this, _, _, cx| {
                    let chars = this.selected_chars.clone();
                    this.apply_standardize_to(&chars, cx);
                })))
            .child(toggle_btn("btn-toggle-lock", if all_locked { "解锁选中" } else { "锁定选中" }, !has_sel || self.busy || self.project.is_none(), all_locked)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_lock_selected(cx))))
    }

    fn render_batch_bar(&mut self, cx: &mut Context<Self>) -> Div {
        let batches = self.library_batches();
        let mut strip = div()
            .id("library-batch-scroll").flex_1().min_w(px(0.)).max_h(px(68.))
            .overflow_y_scroll().track_scroll(&self.batch_scroll).vertical_scrollbar(&self.batch_scroll)
            .pr(px(12.)).flex().flex_wrap().gap_1().child(
                toggle_btn("batch-all", "全部时间", false, self.selected_batch.is_none())
                    .compact()
                    .on_click(cx.listener(|this, _, _, cx| { this.selected_batch = None; cx.notify(); })),
            );
        for (idx, b) in batches.iter().enumerate() {
            let key = b.key.clone();
            let active = self.selected_batch.as_ref() == Some(&key);
            strip = strip.child(
                toggle_btn(SharedString::from(format!("batch-btn-{idx}")), b.label.clone(), false, active)
                    .compact()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_batch = if this.selected_batch.as_ref() == Some(&key) { None } else { Some(key.clone()) };
                        cx.notify();
                    })),
            );
        }
        div().flex().items_center().gap_2().w_full()
            .child(div().w(px(52.)).flex_none().text_size(px(12.)).text_color(rgb(MUTED)).child("批次"))
            .child(strip)
    }

    /// 当前分类筛选下的全套字列表（只在字库版本或筛选类别变化时重算，与生成过多少字帖无关）。
    pub fn filtered_library(&mut self, cx: &App) -> Arc<Vec<char>> {
        let query_text = self.search_input.read(cx).value().to_string();
        match &self.lib_filter_cache {
            Some((rev, f, b, list, q))
                if *rev == self.glyphs_rev && *f == self.filter && *b == self.selected_batch && *q == query_text => list.clone(),
            _ => {
                let query = query_text.trim();
                // 搜索非空时跨全字库按输入顺序列出匹配字（不被当前分类或批次筛选项挡住）；清空搜索自动恢复分类/批次筛选
                let list: Arc<Vec<char>> = if !query.is_empty() {
                    Arc::new(crate::logic::parse_search_chars(query))
                } else {
                    let all_chars = crate::logic::library_pool_chars(&self.glyphs);
                    let selected_batch = self.selected_batch.clone();
                    Arc::new(all_chars.into_iter()
                        .filter(|ch| glyph_matches_filter(*ch, self.filter))
                        .filter(|ch| match &selected_batch {
                            Some(k) => glyph_in_batch(self.glyphs.get(&codepoint_key(*ch)), k),
                            None => true,
                        })
                        .collect())
                };
                self.lib_filter_cache = Some((self.glyphs_rev, self.filter, self.selected_batch.clone(), list.clone(), query_text));
                list
            }
        }
    }

    pub fn library_batches(&mut self) -> Arc<Vec<BatchSummary>> {
        match &self.batch_list_cache {
            Some((rev, list)) if *rev == self.glyphs_rev => list.clone(),
            _ => {
                let list = Arc::new(crate::logic::collect_batches(&self.glyphs));
                self.batch_list_cache = Some((self.glyphs_rev, list.clone()));
                list
            }
        }
    }

    /// 「全选当前」：把当前分类与批次筛选下所有已手写的字加入选择集合（未写的「缺」字不选）。
    pub fn select_all_visible(&mut self, cx: &mut Context<Self>) {
        let visible = self.filtered_library(cx);
        self.persist_live_adjust(cx);
        for ch in visible.iter() {
            if crate::logic::char_is_done(&self.glyphs, *ch) && !self.is_glyph_locked(*ch) {
                self.selected_chars.insert(*ch);
            }
        }
        self.stroke_edit = None;
        self.pending_slider_sync = self.single_selected_char();
        cx.notify();
    }

    /// 字格网格：只渲染当前筛选列表；缩略图在 uniform_list 闭包内对可见行按需生成。
    fn render_glyph_grid(&mut self, filtered: Arc<Vec<char>>, cols: usize, cx: &mut Context<Self>) -> AnyElement {
        // 只按行号索引字符切片，不为每行分配 Vec；缩略图在 uniform_list 闭包里按可见行按需生成
        let row_count = filtered.len().div_ceil(cols);
        let weak = cx.weak_entity();

        let grid: AnyElement = if self.project.is_none() {
            paper_panel().flex().flex_col().gap_2()
                .child(body_text("还没有打开项目"))
                .child(muted_text("点右上角「新建项目」创建一个，或点「打开项目」从项目列表里挑一个。打开后这里会显示全套分类字库。"))
                .into_any_element()
        } else if row_count == 0 {
            paper_panel().flex().flex_col().justify_center().h(px(220.)).gap_2()
                .child(body_text("当前筛选或搜索下没有匹配的字格"))
                .child(muted_text("如果正在搜索，点上方「清除」；或把分类切回「全部」、时间批次切回「全部时间」，就能看到所有字格。"))
                .child(
                    div().flex().pt_1().child(
                        outline_btn("btn-lib-go-print", "去印字帖加字", false)
                            .on_click(cx.listener(|this, _, _, cx| { this.step = Step::Print; cx.notify(); })),
                    ),
                )
                .into_any_element()
        } else {
            div()
                .id("library-grid-panel")
                .flex_1().min_h(px(140.)).bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_2()
                .on_prepaint({
                    let entity_pre = cx.entity();
                    move |b, _, app| {
                        entity_pre.update(app, |this, _| {
                            if this.library_grid_bounds != b { this.library_grid_bounds = b; }
                        });
                    }
                })
                .on_click({
                    let weak_bg = cx.weak_entity();
                    move |_, _, app| {
                        let _ = weak_bg.update(app, |this, cx| {
                            if !this.selected_chars.is_empty() { this.clear_selection(cx); }
                        });
                    }
                })
                .vertical_scrollbar(&self.library_grid_scroll)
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
                                        let checked = this.selected_chars.contains(&ch);
                                        let locked = this.is_glyph_locked(ch);
                                        let just_added = this.just_added_char == Some(ch);
                                        let thumb = if done {
                                            this.glyph_thumb(ch, app_cx).unwrap_or_else(|| this.missing_thumb(ch))
                                        } else {
                                            this.missing_thumb(ch)
                                        };
                                        cells.push(CellUi { ch, done, multi, checked, locked, just_added, thumb });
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
                                let border_hex = if c.checked { PINE } else { RULE };
                                let card_bg = if c.checked { SOFT_PINE_BG } else { SHEET };
                                let mut card = div()
                                    .id(SharedString::from(format!("glyph-cell-{:04X}", ch as u32)))
                                    .relative()
                                    .w(px(88.)).h(px(94.)).cursor_pointer()
                                    .bg(rgb(card_bg)).rounded_sm().border_1()
                                    .border_color(rgb(border_hex))
                                    .flex().items_center().justify_center()
                                    .child(img(c.thumb.clone()).w(px(82.)).h(px(82.)))
                                    .on_click(move |_, _, app| {
                                        // 阻止冒泡到外层网格面板，否则点字勾选后会被面板的「空白取消」立刻清掉
                                        app.stop_propagation();
                                        let _ = weak.update(app, |this, cx| this.toggle_char_selection(ch, cx));
                                    });
                                // 已写字格常驻勾选框；缺字格只显示浅灰参照与「缺」标，不参与选择
                                if c.done {
                                    let box_bg = if c.checked { PINE } else { SHEET };
                                    let box_border = if c.checked { PINE } else { RULE };
                                    let inner = if c.checked {
                                        div().w(px(6.)).h(px(6.)).rounded_sm().bg(rgb(SHEET)).into_any_element()
                                    } else {
                                        div().into_any_element()
                                    };
                                    card = card.child(
                                        div().absolute().top(px(5.)).left(px(5.)).w(px(14.)).h(px(14.))
                                            .rounded(px(3.)).border_1().border_color(rgb(box_border)).bg(rgb(box_bg))
                                            .flex().items_center().justify_center().child(inner),
                                    );
                                }
                                if c.just_added {
                                    let hl = div().w(px(88.)).h(px(94.)).rounded_sm().border_2().border_color(rgb(PINE))
                                        .with_animation(
                                            SharedString::from(format!("cell-just-added-{:04X}", ch as u32)),
                                            Animation::new(std::time::Duration::from_millis(900)).with_easing(ease_in_out),
                                            |el: Div, d: f32| el.opacity(1.0 - d),
                                        );
                                    card = card.child(div().absolute().top(px(-2.)).left(px(-2.)).child(hl));
                                }
                                if c.locked {
                                    card = card.child(
                                        div().absolute().top(px(5.)).right(px(5.)).w(px(20.)).h(px(18.)).rounded(px(3.))
                                            .bg(rgb(SOFT_PINE_BG)).flex().items_center().justify_center()
                                            .text_size(px(12.)).text_color(rgb(PINE)).child("锁"),
                                    );
                                }
                                if c.multi {
                                    card = card.child(div().absolute().top(px(5.)).right(px(if c.locked { 29.0 } else { 5.0 })).w(px(7.)).h(px(7.)).rounded_full().bg(rgb(PINE)));
                                }
                                if !c.done {
                                    card = card.child(div().absolute().bottom(px(3.)).right(px(5.)).text_size(px(11.)).text_color(rgb(MUTED)).child("缺"));
                                }
                                row = row.child(card);
                            }
                            out.push(row.into_any_element());
                        }
                        out
                    }).track_scroll(&self.library_grid_scroll).size_full(),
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
        let reserved: f32 = 216.0 + 32.0 + 16.0 + 292.0 + 24.0 + 12.0 + 158.0 + 20.0;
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
                            .child(primary_btn("btn-make-patch", "一键加入印字帖", missing.is_empty() || self.busy)
                                .on_click(cx.listener(|this, _, window, cx| this.add_missing_to_print_input(window, cx)))),
                    ),
            )
            .when(self.show_kerning_panel, |d| d.child(self.render_kerning_section(cx)));
        typing_bar
    }

    fn render_inspector(&mut self, ch: char, cx: &mut Context<Self>) -> AnyElement {
        let (adv, ox, oy, sc) = self.current_adjust_for(ch, cx);
        let locked = self.is_glyph_locked(ch);
        let (cand_list, active_id_owned) = self.glyphs.get(&codepoint_key(ch))
            .map(|e| (e.candidates.clone(), e.active_id.clone()))
            .unwrap_or_default();
        let active_id = active_id_owned.as_str();
        let stroke_editing = self.is_stroke_editing(ch);
        let sel_groups = self.stroke_edit.as_ref().map(|s| s.selected.clone()).unwrap_or_default();
        let key = format!("{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}", ch, active_id, adv, ox, oy, sc, self.glyphs_rev, cand_list.len(), stroke_editing, sel_groups);

        let cached = self.inspector_cache.as_ref().and_then(|(k, arc)| if k == &key { Some(arc.clone()) } else { None });
        let canvas_arc = cached.unwrap_or_else(|| {
            let img = if let Some(bez) = self.active_bez(ch) {
                if stroke_editing {
                    crate::render_img::render_stroke_edit_paper(&bez, adv, sc, ox, oy, &sel_groups, 204)
                } else {
                    render_inspector_paper(&bez, adv, sc, ox, oy, 204)
                }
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

        let canvas_box: AnyElement = if stroke_editing {
            // 画布在窗口里的实际位置由 on_prepaint 提供，点击时把窗口坐标转成画布局部像素后做逆变换命中笔画块
            let entity_pre = cx.entity();
            let weak = cx.weak_entity();
            div()
                .id("inspector-stroke-canvas")
                .w(px(204.)).h(px(204.)).cursor_pointer()
                .on_prepaint(move |b, _, app| {
                    entity_pre.update(app, |this, _| {
                        if this.inspector_stroke_canvas_bounds != b { this.inspector_stroke_canvas_bounds = b; }
                    });
                })
                .on_click(move |ev: &gpui_kit::ClickEvent, _, app| {
                    let p = ev.position();
                    let _ = weak.update(app, |this, cx| {
                        let o = this.inspector_stroke_canvas_bounds.origin;
                        let (lx, ly) = ((f32::from(p.x) - f32::from(o.x)) as f64, (f32::from(p.y) - f32::from(o.y)) as f64);
                        this.pick_stroke_group_at_canvas_px(lx, ly, 204, cx);
                    });
                })
                .child(img(canvas_arc).w(px(204.)).h(px(204.)))
                .into_any_element()
        } else {
            div().w(px(204.)).h(px(204.)).child(img(canvas_arc).w(px(204.)).h(px(204.))).into_any_element()
        };

        div()
            .w(px(292.)).flex_none().bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p_3()
            .flex().flex_col().gap_2()
            .child(
                div().flex().items_center().justify_between()
                    .child(div().text_size(px(20.)).text_color(rgb(INK)).child(format!("「{ch}」")))
                    .child(outline_btn("btn-close-inspector", "收起", false)
                        .on_click(cx.listener(|this, _, _, cx| this.clear_selection(cx)))),
            )
            .child(muted_text(format!("U+{:04X} · {} 种写法", ch as u32, cand_list.len())))
            .child(cand_row)
            .child(div().flex().justify_center().child(
                div().border_1().border_color(rgb(RULE)).rounded_sm().child(canvas_box)
            ))
            .when(stroke_editing, |d| d.child(self.render_stroke_edit_controls(ch, cx)))
            .when(!stroke_editing, |d| {
                d.child(self.render_unified_buttons(cx))
                    .child(slider_row("大小", format!("{:.0}%", sc * 100.0), &self.s_scale, locked))
                    .child(slider_row("高低", format!("{}", oy), &self.s_offy, locked))
                    .child(slider_row("左右位置", format!("{}", ox), &self.s_offx, locked))
                    .child(if locked {
                        div().text_size(px(12.)).text_color(rgb(PINE)).child("已锁定：统一调整和滑块都不会改它。想修改请先点上方「解锁选中」按钮。").into_any_element()
                    } else {
                        muted_text("绕字的中心放大缩小；拖动实时预览，松手保存。").into_any_element()
                    })
                    .child(div().flex().flex_wrap().gap_2()
                        .child(outline_btn("btn-toggle-stroke-edit", "删除杂笔", self.project.is_none() || cand_list.is_empty())
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_stroke_edit(ch, cx))))
                        .child(outline_btn("btn-reset-adjust", "恢复默认", locked)
                            .on_click(cx.listener(move |this, _, window, cx| this.reset_adjust_for(ch, window, cx))))
                        .child(outline_btn("btn-replace-image", "拍照重写这个字", self.busy || self.project.is_none())
                            .on_click(cx.listener(move |this, _, _, cx| this.pick_photo_for_sheet(Some(ch), cx)))),
                    )
            })
            .into_any_element()
    }

}

fn slider_row(label: &str, val: String, state: &Entity<gpui_kit::component::slider::SliderState>, disabled: bool) -> Div {
    div().flex().flex_col().gap_1()
        .child(
            div().flex().justify_between()
                .child(div().text_size(px(12.)).text_color(rgb(INK)).child(label.to_string()))
                .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(val)),
        )
        .child(Slider::new(state).w_full().disabled(disabled))
}
