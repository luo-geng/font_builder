//! 「写单个字 + 拍照」校样面板（零 OCR：字符由用户输入，照片只当笔迹图像处理）。
//! 交互模型：输入 1 个字符 + 给一张照片（选文件 / 拖入 / 粘贴截图）→ 在带浅青基线的稿纸上预览笔迹并微调
//! → 点「收进字库」存为新候选并立即选用（旧候选完整保留可切回），跳到「看字导出」定位高亮。
//!
//! 动效（全部用 GPUI 原生 with_animation，自动尊重系统「减少动态效果」，只播一次、有固定终点）：
//! 1. 落墨显影：换照片/首次打开时，笔迹墨层 280ms 淡入显影（纸面与浅青参考线不动，笔迹位置从第 0 帧就在正确基线上）。
//! 2. 铺纸入场：校样面板打开时 220ms 淡入落定，关闭时立即关闭不拖尾。业务落盘绝不放在动画回调里。

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};

use core_model::{ConflictPolicy, ImportItem, codepoint_key, sha256_hex};
use kurbo::{BezPath, Shape};

use crate::logic::Step;
use crate::render_img::{
    paper_guide_canvas, render_hand_glyph_paper, render_photo_comparison, rgba_to_render_image,
};
use crate::studio::StudioApp;
use crate::theme::{CINNABAR, INK, MUTED, RULE, SHEET};
use crate::ui_parts::{muted_text, outline_btn, page_title, primary_btn, section_title};

fn one_slider(v: &SliderValue) -> f32 {
    match v { SliderValue::Single(x) => *x, SliderValue::Range(a, _) => *a }
}

pub struct PendingPhotoData {
    pub source_name: String,
    pub source_sha256: String,
    pub base_bez: BezPath,
    pub photo_thumb: Arc<RenderImage>,
}

pub struct PhotoSheet {
    pub source_name: String,
    pub source_sha256: String,
    pub neutral_bez: BezPath,
    pub photo_thumb: Arc<RenderImage>,
    pub paper_bg: Arc<RenderImage>,
    pub char_input: Entity<InputState>,
    pub s_scale: Entity<SliderState>,
    pub s_offx: Entity<SliderState>,
    pub s_offy: Entity<SliderState>,
    pub s_adv: Entity<SliderState>,
    /// 上一次同步到滑块的推荐字宽（用于判断用户是否手动改过字间距滑块）。
    pub last_rec_adv: u16,
    pub preview_cache: Option<(String, Arc<RenderImage>)>,
    pub compare_cache: Option<(String, Arc<RenderImage>)>,
    pub error: Option<String>,
    pub _subs: Vec<Subscription>,
}

fn is_image_ext(p: &std::path::Path) -> bool {
    p.extension().map(|e| {
        matches!(e.to_string_lossy().to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "heic")
    }).unwrap_or(false)
}

impl StudioApp {
    pub fn current_prompt_font_label(&self) -> String {
        self.project.as_ref().and_then(|p| p.meta.prompt_font_label.clone())
            .unwrap_or_else(|| "霞鹜文楷（内置）".to_string())
    }

    pub fn start_photo_sheet_from_file(&mut self, path: std::path::PathBuf, preset_char: Option<char>, cx: &mut Context<Self>) {
        if self.busy { return; }
        if self.project.is_none() {
            self.set_status("请先点左侧「起名字」创建或打开字体项目，再拍照补字。", true, cx);
            return;
        }
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.set_status(format!("读取照片失败：{e}"), true, cx);
                return;
            }
        };
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "照片".into());
        let is_heic = path.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case("heic")).unwrap_or(false);
        self.start_photo_sheet_from_bytes(bytes, name, is_heic, preset_char, cx);
    }

    pub fn start_photo_sheet_from_bytes(
        &mut self,
        bytes: Vec<u8>,
        source_name: String,
        is_heic: bool,
        preset_char: Option<char>,
        cx: &mut Context<Self>,
    ) {
        if self.busy { return; }
        if self.project.is_none() {
            self.set_status("请先点左侧「起名字」创建或打开字体项目，再拍照补字。", true, cx);
            return;
        }
        // 若校样面板已打开（换照片 / 再粘贴一张），保留用户已经输入的字符
        let keep_char = preset_char.or_else(|| {
            self.photo_sheet.as_ref().and_then(|s| {
                let v = s.char_input.read(cx).value().to_string();
                let mut it = v.trim().chars();
                let c = it.next()?;
                if it.next().is_none() { Some(c) } else { None }
            })
        });
        self.photo_sheet = None;
        self.spawn_bg(
            "正在提取照片中的笔迹……",
            move || -> Result<PendingPhotoData, String> {
                if is_heic {
                    return Err("这张是 iPhone HEIC 格式，软件暂时读不了。请截个屏再点「粘贴截图」（粘贴会自动转成 PNG），或把照片导出成 JPG。".into());
                }
                let dyn_img = image::load_from_memory(&bytes).map_err(|_| {
                    "图片解码失败：请换一张 JPG 或 PNG 照片（如果是 HEIC 格式，请先截图再粘贴）。".to_string()
                })?;
                // 手机照片动辄 4000px，先等比缩到最长边 1200 再提笔画：单字清晰度足够且矢量化快 10 倍
                let rgb = dyn_img.thumbnail(1200, 1200).to_rgb8();
                let thumb_img = dyn_img.thumbnail(360, 360).to_rgba8();
                let photo_thumb = rgba_to_render_image(thumb_img);
                let mask = core_vision::binarize_single_image(&rgb)?;
                let v = core_vector::vectorize_photo_mask(&mask).map_err(|e| e.to_string())?;
                if !v.non_empty {
                    return Err("这张照片里没提取到清楚的笔画。请用黑笔写在白纸上，光线均匀、镜头正对字拍。".into());
                }
                let sha = sha256_hex(&bytes);
                Ok(PendingPhotoData { source_name, source_sha256: sha, base_bez: v.bez_path, photo_thumb })
            },
            move |this, res: Result<PendingPhotoData, String>, cx| match res {
                Ok(data) => {
                    this.pending_photo_open = Some((data, keep_char));
                    cx.notify();
                }
                Err(e) => this.set_status(e, true, cx),
            },
            cx,
        );
    }

    /// 后台预处理完成后在主线程带 Window 创建输入框/滑块（在 render 开头调用）。
    pub fn flush_pending_photo_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((data, preset_char)) = self.pending_photo_open.take() else { return };
        let char_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("写的是什么字？填 1 个字符");
            if let Some(ch) = preset_char { s = s.default_value(ch.to_string()); }
            s
        });
        let s_scale = cx.new(|_| SliderState::new().min(0.2).max(3.0).step(0.01).default_value(1.0f32));
        let s_offx = cx.new(|_| SliderState::new().min(-500.0).max(500.0).step(5.0).default_value(0.0f32));
        let s_offy = cx.new(|_| SliderState::new().min(-500.0).max(500.0).step(5.0).default_value(0.0f32));
        let s_adv = cx.new(|_| SliderState::new().min(50.0).max(1500.0).step(10.0).default_value(1000.0f32));

        let mut subs = Vec::new();
        subs.push(cx.subscribe(&char_input, |_this: &mut Self, _e, _ev: &InputEvent, cx| cx.notify()));
        for sl in [&s_scale, &s_offx, &s_offy, &s_adv] {
            subs.push(cx.subscribe(sl, |_this: &mut Self, _e: Entity<SliderState>, _ev: &SliderEvent, cx| cx.notify()));
        }

        self.photo_sheet = Some(PhotoSheet {
            source_name: data.source_name,
            source_sha256: data.source_sha256,
            neutral_bez: data.base_bez,
            photo_thumb: data.photo_thumb,
            paper_bg: rgba_to_render_image(paper_guide_canvas(280)),
            char_input, s_scale, s_offx, s_offy, s_adv,
            last_rec_adv: 1000,
            preview_cache: None,
            compare_cache: None,
            error: None,
            _subs: subs,
        });
        self.apply_photo_defaults_for_current_char(window, cx);
    }

    fn sheet_sliders(&self, cx: &App) -> (u16, i16, i16, f32) {
        let Some(s) = &self.photo_sheet else { return (1000, 0, 0, 1.0) };
        let adv = one_slider(&s.s_adv.read(cx).value()).round().clamp(50.0, 1500.0) as u16;
        let ox = one_slider(&s.s_offx.read(cx).value()).round().clamp(-500.0, 500.0) as i16;
        let oy = one_slider(&s.s_offy.read(cx).value()).round().clamp(-500.0, 500.0) as i16;
        let sc = one_slider(&s.s_scale.read(cx).value()).clamp(0.2, 3.0);
        (adv, ox, oy, sc)
    }

    fn current_char_opt(&self, cx: &App) -> Option<char> {
        let s = self.photo_sheet.as_ref()?;
        let txt = s.char_input.read(cx).value().to_string();
        let mut it = txt.trim().chars();
        let c = it.next()?;
        if it.next().is_some() || c.is_control() || !core_template::is_writable_char(c) { None } else { Some(c) }
    }

    /// 把滑块刻度同步为当前字符的推荐值（仅改变刻度显示；预览与提交不依赖这次同步是否已执行）。
    fn apply_photo_defaults_for_current_char(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = &self.photo_sheet else { return };
        let ch = self.current_char_opt(cx).unwrap_or('中');
        let neutral = sheet.neutral_bez.clone();
        let (_, adv_rec) = core_vector::photo_initial_layout(ch, &neutral);
        if let Some(s) = self.photo_sheet.as_mut() {
            s.last_rec_adv = adv_rec;
            s.error = None;
            s.s_scale.update(cx, |s, cx| s.set_value(1.0f32, window, cx));
            s.s_offx.update(cx, |s, cx| s.set_value(0.0f32, window, cx));
            s.s_offy.update(cx, |s, cx| s.set_value(0.0f32, window, cx));
            s.s_adv.update(cx, |s, cx| s.set_value(adv_rec as f32, window, cx));
        }
    }

    /// 预览与收进字库共用的纯计算：现场读当前输入字符（未填时先用 '中' 落位，保证预览不压在基线下），
    /// 从不变的 neutral_bez 现场算推荐落位，再叠加用户实际改过的滑块值。返回 (最终轮廓, adv, ox, oy, sc, 预览字符)。
    fn current_final_bez(&self, cx: &App) -> (BezPath, u16, i16, i16, f32, char) {
        let Some(sheet) = &self.photo_sheet else { return (BezPath::new(), 1000, 0, 0, 1.0, '中') };
        let ch = self.current_char_opt(cx).unwrap_or('中');
        let (placed, adv_rec) = core_vector::photo_initial_layout(ch, &sheet.neutral_bez);
        let (adv_s, ox_s, oy_s, sc_s) = self.sheet_sliders(cx);
        let pos_default = (sc_s - 1.0).abs() < 1e-3 && ox_s == 0 && oy_s == 0;
        let adv_untouched = adv_s == adv_rec || adv_s == sheet.last_rec_adv;
        if pos_default && adv_untouched {
            (placed, adv_rec, 0, 0, 1.0, ch)
        } else {
            let adv = if adv_untouched { adv_rec } else { adv_s };
            let (ox, oy, sc) = if pos_default { (0, 0, 1.0) } else { (ox_s, oy_s, sc_s) };
            let final_bez = if pos_default { placed } else { core_font::apply_adjustment(&placed, adv, sc, ox, oy) };
            (final_bez, adv, ox, oy, sc, ch)
        }
    }

    /// 把滑块刻度显示同步到当前实际生效的预览参数（有变化才 set_value，收敛一次不会循环）。
    fn sync_photo_slider_readouts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (_, adv, ox, oy, sc, _) = self.current_final_bez(cx);
        let (ca, co_x, co_y, cs) = self.sheet_sliders(cx);
        if let Some(sheet) = self.photo_sheet.as_mut() {
            sheet.last_rec_adv = adv;
            if ca != adv { sheet.s_adv.update(cx, |s, cx| s.set_value(adv as f32, window, cx)); }
            if co_x != ox { sheet.s_offx.update(cx, |s, cx| s.set_value(ox as f32, window, cx)); }
            if co_y != oy { sheet.s_offy.update(cx, |s, cx| s.set_value(oy as f32, window, cx)); }
            if (cs - sc).abs() > 1e-4 { sheet.s_scale.update(cx, |s, cx| s.set_value(sc, window, cx)); }
        }
    }

    pub fn pick_photo_for_sheet(&mut self, preset_char: Option<char>, cx: &mut Context<Self>) {
        if self.busy { return; }
        if self.project.is_none() {
            self.set_status("请先点左侧「起名字」创建或打开字体项目，再拍照补字。", true, cx);
            return;
        }
        let keep = preset_char.or_else(|| self.photo_sheet.as_ref().and_then(|s| {
            let v = s.char_input.read(cx).value().to_string();
            let mut it = v.trim().chars();
            let c = it.next()?;
            if it.next().is_none() { Some(c) } else { None }
        }));
        let me = cx.entity();
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let opts = PathPromptOptions {
                files: true, directories: false, multiple: false,
                prompt: Some("选择你写的这个字的清晰照片（JPG / PNG）".into()),
            };
            let rx = acx.update(|app| app.prompt_for_paths(opts));
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(first) = paths.into_iter().next() {
                    me.update(acx, |this, cx| this.start_photo_sheet_from_file(first, keep, cx));
                }
            }
        }).detach();
    }

    pub fn paste_photo_into_sheet(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let Some(item) = cx.read_from_clipboard() else {
            self.set_status("剪贴板里还没有图片。先截图（Mac：Cmd+Shift+4，Windows：Win+Shift+S）再点粘贴。", true, cx);
            return;
        };
        for entry in item.entries {
            match entry {
                ClipboardEntry::Image(img) => {
                    self.start_photo_sheet_from_bytes(img.bytes.clone(), "剪贴板照片".into(), false, None, cx);
                    return;
                }
                ClipboardEntry::ExternalPaths(paths) => {
                    if let Some(first) = paths.paths().iter().find(|p| is_image_ext(p)) {
                        self.start_photo_sheet_from_file(first.clone(), None, cx);
                        return;
                    }
                }
                _ => {}
            }
        }
        self.set_status("剪贴板里没有可识别的图片。可以先截图再粘贴，或点「选择照片」挑一张 JPG / PNG。", true, cx);
    }

    pub fn commit_photo_sheet(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let Some(sheet) = &self.photo_sheet else { return };
        let txt = sheet.char_input.read(cx).value().trim().to_string();
        let mut it = txt.chars();
        let Some(ch) = it.next() else {
            if let Some(s) = &mut self.photo_sheet { s.error = Some("先填一下你写的是什么字（1 个字符）。".into()); }
            cx.notify();
            return;
        };
        if it.next().is_some() || ch.is_control() || !core_template::is_writable_char(ch) {
            if let Some(s) = &mut self.photo_sheet {
                s.error = Some("一次只能收 1 个可手写的字符（例如「猫」、「A」、「，」）；空格不用手写。".into());
            }
            cx.notify();
            return;
        }

        let Some(project) = self.project.clone() else { return };
        // 现场用与预览完全相同的函数算出最终轮廓，确保「你看到的就是存进去的」（不受输入框是否发过事件影响）
        let (final_bez, adv, _, _, _, _) = self.current_final_bez(cx);
        let existing = self.glyphs.get(&codepoint_key(ch));
        let (e_scale, e_ox, e_oy) = existing.map(|e| (e.scale, e.offset_x, e.offset_y)).unwrap_or((1.0, 0, 0));
        // 抵消 entry 已有的共享 scale/offset 微调（若新条目则 e_scale=1,e_ox=e_oy=0，M 即单位矩阵），
        // 使 compile_ttf 对存盘 SVG 施加 entry 参数后精确还原 final_bez，同时旧候选参数分毫不动。
        let s = e_scale.clamp(0.2, 3.0) as f64;
        let e_tx = (1.0 - s) * (adv as f64) / 2.0 + e_ox as f64;
        let m = kurbo::Affine::new([s, 0.0, 0.0, s, e_tx, e_oy as f64]);
        let mut stored_bez = final_bez.clone();
        stored_bez.apply_affine(m.inverse());
        let svg = core_vector::write_glyph_svg(&stored_bez, core_vector::SVG_BASELINE_Y);
        let sha = sheet.source_sha256.clone();
        let had_before = existing.map(|e| e.candidates.len()).unwrap_or(0);
        let old_ratio = {
            let done = self.glyphs.values().filter(|e| e.active_candidate().is_some()).count();
            let target = self.target_chars.len();
            if target > 0 { done as f32 / target as f32 } else { 0.0 }
        };

        self.spawn_bg(
            &format!("正在把「{ch}」收进字库……"),
            move || -> Result<(char, usize), String> {
                project.merge_glyphs(
                    vec![ImportItem {
                        ch,
                        svg,
                        source_pdf_sha256: sha.clone(),
                        page_id: format!("IMG-{:04X}", ch as u32),
                        preset_id: "photo_sheet".into(),
                        default_advance: adv,
                    }],
                    ConflictPolicy::KeepAsCandidate,
                )?;
                project.update_adjustment(ch, Some(adv), None, None, None)?;
                let glyphs = project.load_glyphs()?;
                let entry = glyphs.get(&codepoint_key(ch)).ok_or("入库后未找到该字符条目")?;
                let cand = entry.candidates.iter()
                    .find(|c| c.source_pdf_sha256 == sha && c.page_id == format!("IMG-{:04X}", ch as u32))
                    .ok_or("未找到刚入库的候选")?;
                // 用户拍板：显示新写法，同时保留旧候选可随时切回
                project.set_active_candidate(ch, &cand.id)?;
                let ord = entry.candidates.iter().position(|c| c.id == cand.id).map(|i| i + 1).unwrap_or(1);
                Ok((ch, ord))
            },
            move |this, res: Result<(char, usize), String>, cx| match res {
                Ok((ch, ord)) => {
                    this.photo_sheet = None;
                    this.refresh_from_project();
                    let target = this.target_chars.len();
                    let new_done = this.glyphs.values().filter(|e| e.active_candidate().is_some()).count();
                    let new_ratio = if target > 0 { new_done as f32 / target as f32 } else { 0.0 };
                    this.progress_anim = Some((old_ratio, new_ratio));
                    this.just_added_char = Some(ch);
                    this.selected_char = Some(ch);
                    this.pending_slider_sync = Some(ch);
                    this.step = Step::Library;
                    this.set_status(
                        if had_before == 0 {
                            format!("已收进字库：补上了「{ch}」。下面可以拖动滑块继续微调，旧字帖补印不影响它。")
                        } else {
                            format!("已收进字库：「{ch}」存为「第 {ord} 次」并已显示，原来的写法保留在「第 1 次」可一键切回。")
                        },
                        false, cx,
                    );
                }
                Err(e) => {
                    if let Some(s) = &mut this.photo_sheet { s.error = Some(e.clone()); }
                    this.set_status(format!("收进字库失败：{e}"), true, cx);
                }
            },
            cx,
        );
    }

    pub(crate) fn render_photo_sheet_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.photo_sheet.is_none() { return None; }
        self.sync_photo_slider_readouts(window, cx);

        let (final_bez, adv, ox, oy, sc, cur_ch) = self.current_final_bez(cx);
        let (
            source_sha256, paper_bg, thumb, char_input,
            s_scale, s_offx, s_offy, s_adv, error, preview_cache, compare_cache, source_name,
        ) = {
            let sheet = self.photo_sheet.as_ref()?;
            (
                sheet.source_sha256.clone(), sheet.paper_bg.clone(), sheet.photo_thumb.clone(),
                sheet.char_input.clone(), sheet.s_scale.clone(), sheet.s_offx.clone(), sheet.s_offy.clone(), sheet.s_adv.clone(),
                sheet.error.clone(), sheet.preview_cache.clone(), sheet.compare_cache.clone(), sheet.source_name.clone(),
            )
        };

        let bb = final_bez.bounding_box();
        let preview_key = format!(
            "{cur_ch}|{adv}|{ox}|{oy}|{sc:.4}|{:.2}|{:.2}|{}|{}",
            bb.width(), bb.height(), final_bez.elements().len(), &source_sha256[..8.min(source_sha256.len())]
        );
        let stroke_arc = match &preview_cache {
            Some((k, arc)) if *k == preview_key => arc.clone(),
            _ => {
                // scale=1,ox=0,oy=0 时 apply_adjustment 是恒等变换，原样画 final_bez
                let arc = rgba_to_render_image(render_hand_glyph_paper(&final_bez, adv, 1.0, 0, 0, 280, false, true));
                if let Some(s) = self.photo_sheet.as_mut() { s.preview_cache = Some((preview_key.clone(), arc.clone())); }
                arc
            }
        };
        let compare_arc = match &compare_cache {
            Some((k, arc)) if *k == preview_key => arc.clone(),
            _ => {
                let arc = rgba_to_render_image(render_photo_comparison(&final_bez, adv));
                if let Some(s) = self.photo_sheet.as_mut() { s.compare_cache = Some((preview_key.clone(), arc.clone())); }
                arc
            }
        };

        let busy = self.busy;
        let reveal_id = format!("photo-ink-reveal-{}", &source_sha256[..8.min(source_sha256.len())]);

        let compact_slider = |label: &str, val: String, st: &Entity<SliderState>| {
            div().flex_1().min_w(px(0.)).flex().flex_col().gap_1()
                .child(div().flex().justify_between().pr_1()
                    .child(div().text_size(px(12.)).text_color(rgb(INK)).child(label.to_string()))
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(val)))
                .child(Slider::new(st).w_full())
        };

        let left_col = div().w(px(292.)).flex_none().flex().flex_col().gap_2()
            .child(section_title("写的是什么字"))
            .child(Input::new(&char_input).id("input-photo-char"))
            .child(muted_text("只填 1 个字符（如「猫」或「A」）。软件不自动认字，也不会联网。"))
            .child(div().pt_2().child(muted_text("原照片对照（小图）")))
            .child(div().h(px(156.)).bg(rgb(0xF4F6F3)).border_1().border_color(rgb(RULE)).rounded_md()
                .flex().items_center().justify_center()
                .child(img(thumb).max_h(px(150.)).max_w(px(270.))))
            .child(div().flex().gap_2().pt_1()
                .child(outline_btn("btn-photo-pick-file", "选择照片", busy)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_photo_for_sheet(None, cx))))
                .child(outline_btn("btn-photo-paste", "粘贴截图或照片", busy)
                    .on_click(cx.listener(|this, _, _, cx| this.paste_photo_into_sheet(cx)))));

        // 落墨显影：纸面与参考线静止，只有笔迹墨层 280ms 从纸白里显出来（位置从第 0 帧就在基线上）
        let ink_layer = div().w(px(280.)).h(px(280.)).child(img(stroke_arc).w(px(280.)).h(px(280.)))
            .with_animation(
                SharedString::from(reveal_id),
                Animation::new(Duration::from_millis(280)).with_easing(ease_out_quint()),
                |el: Div, d: f32| el.opacity(0.08 + 0.92 * d),
            );

        let right_col = div().flex_1().min_w(px(0.)).flex().flex_col().gap_2()
            .child(section_title("收进字体后的样子"))
            .child(
                div().flex().justify_center()
                    .child(
                        div().w(px(280.)).h(px(280.)).border_1().border_color(rgb(RULE)).rounded_sm()
                            .child(div().relative().w(px(280.)).h(px(280.))
                                .child(div().absolute().top(px(0.)).left(px(0.)).child(img(paper_bg).w(px(280.)).h(px(280.))))
                                .child(div().absolute().top(px(0.)).left(px(0.)).child(ink_layer))),
                    ),
            )
            .child(div().flex().gap_3().child(compact_slider("大小", format!("{:.0}%", sc * 100.0), &s_scale))
                .child(compact_slider("高低", format!("{oy}"), &s_offy)))
            .child(div().flex().gap_3().child(compact_slider("左右位置", format!("{ox}"), &s_offx))
                .child(compact_slider("字间距", format!("{adv}"), &s_adv)))
            .child(div().flex().items_center().justify_between()
                .child(muted_text("对着浅青基线对齐；换字会自动摆推荐大小。"))
                .child(outline_btn("btn-photo-reset-adjust", "恢复推荐位置", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.apply_photo_defaults_for_current_char(window, cx);
                        cx.notify();
                    }))));

        let action_col = div().flex().flex_col().gap_1().items_end()
            .child(div().flex().gap_3()
                .child(outline_btn("btn-photo-cancel", "取消", busy)
                    .on_click(cx.listener(|this, _, _, cx| { this.photo_sheet = None; cx.notify(); })))
                .child(primary_btn("btn-photo-commit", "收进字库", busy)
                    .on_click(cx.listener(|this, _, _, cx| this.commit_photo_sheet(cx)))));

        let footer_left: AnyElement = match &error {
            Some(msg) => div().text_size(px(12.)).text_color(rgb(CINNABAR)).child(msg.clone()).into_any_element(),
            None => muted_text("笔用黑/蓝黑/铅笔，别用红笔；也可以直接把照片拖进这块面板。").into_any_element(),
        };

        let card = div()
            .w(px(868.)).bg(rgb(SHEET)).rounded_md().p(px(22.)).border_1().border_color(rgb(RULE))
            .flex().flex_col().gap_3()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _w, cx| {
                if let Some(p) = paths.paths().iter().find(|p| is_image_ext(p)) {
                    this.start_photo_sheet_from_file(p.clone(), None, cx);
                }
            }))
            .child(
                div().flex().items_start().justify_between()
                    .child(div().flex().flex_col().gap_1()
                        .child(page_title("拍照补一个字"))
                        .child(muted_text("临时在纸上写一个字拍清楚，填上是什么字，就能直接收进当前字库。")))
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).max_w(px(300.))
                        .child(format!("原文件：{source}", source = truncate_name(&source_name, 30)))),
            )
            .child(div().flex().gap_5().child(left_col).child(right_col))
            .child(
                div().flex().flex_col().gap_1()
                    .child(muted_text("跟旁边的范字比比大小和高低（「山」「河」是提示字，不是你的手迹）"))
                    .child(div().w_full().border_1().border_color(rgb(RULE)).rounded_sm().flex().justify_center()
                        .child(img(compare_arc).max_w_full())),
            )
            .child(div().flex().items_center().justify_between().gap_4().child(footer_left).child(action_col));

        let animated = card.with_animation(
            "photo-sheet-card-enter",
            Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
            |el: Div, d: f32| el.opacity(d),
        );

        Some(crate::overlay_center(animated.into_any_element()))
    }
}

fn truncate_name(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { format!("{}…", s.chars().take(max).collect::<String>()) }
}
