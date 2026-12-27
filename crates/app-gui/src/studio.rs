use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::base::input::TextareaState;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::*;
use kurbo::BezPath;

use core_model::{
    ConflictPolicy, GlyphEntry, Project, codepoint_key,
};
use core_template::{ascii_alnum_set, dedupe_writable, get_preset, hanzi_simp_common, Preset};

use crate::logic::{
    Filter, Step, safe_dir_name,
};

pub struct PendingPage {
    pub pdf_page_index: usize,
    pub included: bool,
    pub preview: Option<Arc<RenderImage>>,
    pub ok: Option<core_vision::PageOk>,
    pub summary_text: String,
}

pub struct PendingBatch {
    pub source_name: String,
    pub source_sha256: String,
    pub pages: Vec<PendingPage>,
}

pub struct StudioApp {
    pub project: Option<Arc<Project>>,
    pub glyphs: BTreeMap<String, GlyphEntry>,
    pub glyphs_rev: u64,

    pub step: Step,
    /// 已打开项目时用户主动切到「新建项目」表单（不丢失当前 project，可取消返回）。
    pub show_new_project_form: bool,
    pub preset_id: String,
    pub policy: ConflictPolicy,
    pub filter: Filter,
    pub selected_char: Option<char>,

    pub status: Option<(String, bool)>,
    pub busy: bool,
    pub last_exported_pdf: Option<PathBuf>,
    pub last_exported_font: Option<PathBuf>,
    pub photo_sheet: Option<crate::photo_sheet::PhotoSheet>,
    pub pending_photo_open: Option<(crate::photo_sheet::PendingPhotoData, Option<char>)>,
    pub prompt_font_picker: Option<crate::prompt_font_ui::PromptFontPicker>,
    /// 刚通过拍照补字入库的字符：在网格里给 900ms 松绿细框定位回执。
    pub just_added_char: Option<char>,
    /// 左栏邮箱被点击复制后短暂显示「已复制邮箱」（1.6 秒还原），seq 防止旧定时器覆盖新点击。
    pub email_copied: bool,
    pub email_copy_seq: u64,
    pub show_help_overlay: bool,
    /// 新建项目的保存父目录（用户在「起名字」页可改）；默认系统「文档/手写字体工坊」。
    pub save_dir: PathBuf,

    pub import_batches: Vec<PendingBatch>,

    /// 各滚动区共享的句柄：同时喂给滚动容器（track_scroll）和常驻滚动条（vertical_scrollbar）。
    pub name_left_scroll: ScrollHandle,
    pub print_left_scroll: ScrollHandle,
    pub print_right_scroll: ScrollHandle,
    pub import_list_scroll: ScrollHandle,
    pub library_grid_scroll: UniformListScrollHandle,
    pub kern_pair_scroll: ScrollHandle,

    pub kerning: core_model::KerningData,
    pub kerning_rev: u64,
    pub show_kerning_panel: bool,
    pub kerning_left_input: Entity<InputState>,
    pub kerning_right_input: Entity<InputState>,

    pub name_zh: Entity<InputState>,
    pub name_en: Entity<InputState>,
    pub chars_input: Entity<TextareaState>,
    pub phrase_input: Entity<InputState>,

    pub s_scale: Entity<SliderState>,
    pub s_offx: Entity<SliderState>,
    pub s_offy: Entity<SliderState>,
    pub s_adv: Entity<SliderState>,
    pub live_adjust: Option<char>,
    /// 后台任务结束后需要同步滑块值的字符，在下次 render 拿到 Window 时执行。
    pub pending_slider_sync: Option<char>,

    _subscriptions: Vec<Subscription>,

    thumb_cache: crate::lru::LruMap<(String, u16, i16, i16, u32), Arc<RenderImage>>,
    missing_thumb_cache: crate::lru::LruMap<char, Arc<RenderImage>>,
    bez_cache: crate::lru::LruMap<String, Arc<BezPath>>,
    /// 后台并发任务计数（替代先结束的任务把共享 busy 提前清 false 的竞态）
    pub bg_task_count: usize,
    pub print_schematic_cache: Option<(String, Arc<RenderImage>)>,
    pub inspector_cache: Option<(String, Arc<RenderImage>)>,
    pub typing_strip_cache: Option<((String, u32, u64, Vec<(char, u16, i16, i16, u32, Option<String>)>), Arc<RenderImage>, u32, u32)>,
    pub lib_filter_cache: Option<(u64, Filter, Arc<Vec<char>>)>,
}

pub(crate) fn slider_single(v: &SliderValue) -> f32 {
    match v { SliderValue::Single(x) => *x, SliderValue::Range(a, _) => *a }
}

/// 新建项目默认预填的起始字帖：英文与数字 62 字 + 通规一级字表最高频前 300 字 = 362 字。
/// 不设多档选择（避免用户纠结），后续在「印字帖」按通用规范一/二/三级逐级参考加字。
pub fn starter_chars() -> Vec<char> {
    let s: String = ascii_alnum_set().into_iter().chain(hanzi_simp_common().into_iter().take(300)).collect();
    dedupe_writable(&s)
}

impl StudioApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name_zh = cx.new(|cx| InputState::new(window, cx).placeholder("例如：阿林的日常手写").default_value("我的手写字"));
        let name_en = cx.new(|cx| InputState::new(window, cx).placeholder("例如：Alin Handwriting").default_value("My Handwriting"));
        let starter: String = starter_chars().into_iter().collect();
        let chars_input = cx.new(|cx| TextareaState::new(window, cx).placeholder("粘贴或输入想写的字（自动去重，空格无需手写）").default_value(starter).rows(4));
        let phrase_input = cx.new(|cx| InputState::new(window, cx).placeholder("输入一句话试试你的笔迹……").default_value("山河故人，来日方长。"));
        let kerning_left_input = cx.new(|cx| InputState::new(window, cx).placeholder("左字").default_value("T"));
        let kerning_right_input = cx.new(|cx| InputState::new(window, cx).placeholder("右字").default_value("o"));

        let s_scale = cx.new(|_| SliderState::new().min(0.5).max(1.6).step(0.01).default_value(1.0f32));
        let s_offx = cx.new(|_| SliderState::new().min(-200.0).max(200.0).step(5.0).default_value(0.0f32));
        let s_offy = cx.new(|_| SliderState::new().min(-200.0).max(200.0).step(5.0).default_value(0.0f32));
        let s_adv = cx.new(|_| SliderState::new().min(200.0).max(1500.0).step(10.0).default_value(500.0f32));

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(&chars_input, |_this: &mut Self, _e, _ev: &InputEvent, cx| cx.notify()));
        // 中英文名变化时刷新新建面板上的「保存位置」路径预览；其余输入框变化只触发界面重绘
        for input in [&phrase_input, &name_zh, &name_en, &kerning_left_input, &kerning_right_input] {
            subscriptions.push(cx.subscribe(input, |_this: &mut Self, _e, _ev: &InputEvent, cx| cx.notify()));
        }

        for s in [&s_scale, &s_offx, &s_offy, &s_adv] {
            subscriptions.push(cx.subscribe(s, |this: &mut Self, _e: Entity<SliderState>, ev: &SliderEvent, cx| {
                let Some(ch) = this.selected_char else { return };
                match ev {
                    SliderEvent::Change(_) => {
                        // 只标记哪个字在调滑块，数值统一由 SliderState 提供；不 bump glyphs_rev 以免无关列表/缓存跟着每帧失效
                        this.live_adjust = Some(ch);
                        cx.notify();
                    }
                    SliderEvent::Release(_) => {
                        this.persist_live_adjust(cx);
                    }
                }
            }));
        }

        Self {
            project: None,
            glyphs: BTreeMap::new(),
            glyphs_rev: 0,
            step: Step::Name,
            show_new_project_form: false,
            preset_id: core_template::PEN_A4_ID.to_string(),
            policy: ConflictPolicy::KeepAsCandidate,
            filter: Filter::All,
            selected_char: None,
            status: Some(("先做一小批字就能打出自己的笔迹，之后随时可以补字扩充。".into(), false)),
            busy: false,
            last_exported_pdf: None,
            last_exported_font: None,
            photo_sheet: None,
            pending_photo_open: None,
            prompt_font_picker: None,
            just_added_char: None,
            email_copied: false,
            email_copy_seq: 0,
            show_help_overlay: false,
            save_dir: crate::logic::default_projects_root(),
            import_batches: Vec::new(),
            name_left_scroll: ScrollHandle::default(),
            print_left_scroll: ScrollHandle::default(),
            print_right_scroll: ScrollHandle::default(),
            import_list_scroll: ScrollHandle::default(),
            library_grid_scroll: UniformListScrollHandle::default(),
            kern_pair_scroll: ScrollHandle::default(),
            kerning: core_model::KerningData::default(), kerning_rev: 0, show_kerning_panel: false,
            kerning_left_input, kerning_right_input,
            name_zh, name_en, chars_input, phrase_input,
            s_scale, s_offx, s_offy, s_adv,
            live_adjust: None,
            pending_slider_sync: None,
            _subscriptions: subscriptions,
            thumb_cache: crate::lru::LruMap::new(1500),
            missing_thumb_cache: crate::lru::LruMap::new(2000),
            bez_cache: crate::lru::LruMap::new(2000),
            bg_task_count: 0,
            print_schematic_cache: None,
            inspector_cache: None,
            typing_strip_cache: None,
            lib_filter_cache: None,
        }
    }

    pub fn refresh_from_project(&mut self) {
        if let Some(p) = &self.project {
            self.glyphs = p.load_glyphs().unwrap_or_default();
        }
        self.glyphs_rev += 1;
    }

    pub fn set_status(&mut self, msg: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        self.status = Some((msg.into(), is_error));
        cx.notify();
    }

    /// 弹出系统文件/目录选择框并在选定后于主线程执行 `on_pick`（统一各入口重复的异步对话框脚手架）。
    pub(crate) fn prompt_pick_paths(
        &mut self,
        opts: PathPromptOptions,
        on_pick: impl FnOnce(&mut Self, Vec<PathBuf>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let me = cx.entity();
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let rx = acx.update(|app| app.prompt_for_paths(opts));
            if let Ok(Ok(Some(paths))) = rx.await {
                me.update(acx, |this, cx| on_pick(this, paths, cx));
            }
        }).detach();
    }

    /// 挂载一个已打开/新建的项目对象并清空项目级会话状态（各入口特有的 UI 覆盖层清理由调用方补充）。
    fn attach_project(&mut self, p: Project) -> Result<(), String> {
        self.kerning = p.load_kerning()?;
        self.project = Some(Arc::new(p));
        self.import_batches.clear();
        self.selected_char = None;
        self.kerning_rev += 1;
        self.show_kerning_panel = false;
        self.show_new_project_form = false;
        self.refresh_from_project();
        Ok(())
    }

    /// 打开「新建项目」表单（顶栏与项目信息页共用）：保留当前已打开项目，允许用户取消返回。
    pub fn open_new_project_form(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        self.persist_live_adjust(cx);
        self.show_new_project_form = true;
        self.step = Step::Name;
        cx.notify();
    }

    pub fn open_project_at(&mut self, dir: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        if self.busy {
            return Err("后台任务正在处理中，请等当前任务完成后再打开其他项目。".into());
        }
        let p = Project::open(dir)?;
        let root_str = p.root.display().to_string();
        self.attach_project(p)?;
        self.photo_sheet = None;
        self.prompt_font_picker = None;
        self.just_added_char = None;
        let done = crate::logic::done_char_count(&self.glyphs);
        self.step = if done > 0 { Step::Library } else { Step::Print };
        self.status = Some((format!("已打开项目（目录 {root_str}）"), false));
        cx.notify();
        Ok(())
    }

    pub fn create_project_at(&mut self, dir: &Path, initial_chars: Vec<char>, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if self.busy {
            return Err("后台任务正在处理中，请等当前任务完成后再新建项目。".into());
        }
        let fz = self.name_zh.read(cx).value().to_string();
        let fe = self.name_en.read(cx).value().to_string();
        let fz = if fz.trim().is_empty() { fe.clone() } else { fz };
        // ps_name 交给 Project::create 内部统一 sanitize 一次，避免预清洗导致 -Regular 叠加两次
        let p = Project::create(dir, &fz, &fe, &fe)?;
        self.attach_project(p)?;
        let text: String = initial_chars.into_iter().collect();
        self.set_chars_text(text, window, cx);
        self.preset_id = core_template::PEN_A4_ID.to_string();
        self.step = Step::Print;
        self.status = Some(("项目已建好。确认右侧字帖纸样后，点「生成字帖 PDF」打印出来。".into(), false));
        cx.notify();
        Ok(())
    }

    pub fn set_chars_text(&self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.chars_input.update(cx, |s, cx| s.set_value(text, window, cx));
    }

    /// 快捷加字：从候选字池里挑未与输入框重复、也未在本地字库写过的新字追加进输入框。
    /// 字池传完整字表（如 3500 字），limit 控制本次最多新加多少个（如 100 / 300），保证连续点击每次都往后加新字。
    pub fn append_new_chars(&mut self, pool: &[char], limit: usize, window: &mut Window, cx: &mut Context<Self>) {
        let cur = self.chars_input.read(cx).value().to_string();
        let picked = crate::logic::pick_new_chars(pool, &cur, &self.glyphs, limit);
        if picked.is_empty() {
            self.set_status("没有可继续加的新字了：候选字都已经在你输入框里或字库里写过了。想补别的字可以直接粘贴或打字到输入框。", false, cx);
            return;
        }
        let merged = dedupe_writable(&(cur + &picked.iter().collect::<String>()));
        let added = picked.len();
        self.set_chars_text(merged.into_iter().collect(), window, cx);
        self.set_status(format!("新加了 {added} 个字（已自动跳过输入框里和字库中已有的字）。"), false, cx);
    }

    /// 当前生效的 Kerning 字符对映射（关闭总开关时返回空表，预览与导出共用）。
    pub fn kerning_char_map(&self) -> BTreeMap<(char, char), i16> {
        self.kerning.active_char_pairs()
    }

    pub fn current_preset(&self) -> Preset {
        get_preset(&self.preset_id).unwrap_or(core_template::preset::PEN_A4)
    }

    pub fn current_chars(&self, cx: &App) -> Vec<char> {
        dedupe_writable(&self.chars_input.read(cx).value())
    }

    pub fn select_char(&mut self, ch: char, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_char != Some(ch) {
            self.just_added_char = None;
        }
        self.selected_char = Some(ch);
        self.live_adjust = None;
        let (adv, ox, oy, sc) = self.stored_adjust_for(ch);
        self.s_scale.update(cx, |s, cx| s.set_value(sc, window, cx));
        self.s_offx.update(cx, |s, cx| s.set_value(ox as f32, window, cx));
        self.s_offy.update(cx, |s, cx| s.set_value(oy as f32, window, cx));
        self.s_adv.update(cx, |s, cx| s.set_value(adv as f32, window, cx));
        cx.notify();
    }

    fn stored_adjust_for(&self, ch: char) -> (u16, i16, i16, f32) {
        self.glyphs.get(&codepoint_key(ch)).map(|e| (e.advance_width, e.offset_x, e.offset_y, e.scale))
            .unwrap_or_else(|| (core_model::default_advance_fallback(ch), 0, 0, 1.0))
    }

    fn slider_values(&self, cx: &App) -> (u16, i16, i16, f32) {
        let adv = slider_single(&self.s_adv.read(cx).value()).round() as u16;
        let ox = slider_single(&self.s_offx.read(cx).value()).round() as i16;
        let oy = slider_single(&self.s_offy.read(cx).value()).round() as i16;
        let sc = slider_single(&self.s_scale.read(cx).value());
        (adv, ox, oy, sc)
    }

    pub fn current_adjust_for(&self, ch: char, cx: &App) -> (u16, i16, i16, f32) {
        if self.live_adjust == Some(ch) { return self.slider_values(cx); }
        self.stored_adjust_for(ch)
    }

    pub fn persist_live_adjust(&mut self, cx: &mut Context<Self>) {
        let Some(ch) = self.live_adjust else { return };
        if let Some(p) = &self.project {
            let (adv, ox, oy, sc) = self.slider_values(cx);
            // 写盘成功就同步更新内存里已加载的 entry（与 update_adjustment 内钳制公式一致），不再整表读盘重解析
            if p.update_adjustment(ch, Some(adv), Some(ox), Some(oy), Some(sc)).unwrap_or(false) {
                if let Some(e) = self.glyphs.get_mut(&codepoint_key(ch)) {
                    e.advance_width = adv.clamp(50, 3000);
                    e.offset_x = ox.clamp(-2000, 2000);
                    e.offset_y = oy.clamp(-2000, 2000);
                    e.scale = (sc.clamp(0.2, 3.0) * 1000.0).round() / 1000.0;
                }
                self.glyphs_rev += 1;
            }
        }
        self.live_adjust = None;
        cx.notify();
    }

    pub fn reset_adjust_for(&mut self, ch: char, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.project.clone() {
            let natural_adv = self.normalize_active_candidate_for_reset(ch, &p);
            if p.update_adjustment(ch, Some(natural_adv), Some(0), Some(0), Some(1.0)).unwrap_or(false) {
                if let Some(e) = self.glyphs.get_mut(&codepoint_key(ch)) {
                    e.advance_width = natural_adv.clamp(50, 3000);
                    e.offset_x = 0;
                    e.offset_y = 0;
                    e.scale = 1.0;
                }
                self.glyphs_rev += 1;
            }
        }
        self.select_char(ch, window, cx);
    }

    /// 恢复默认前把当前选用候选「当前屏幕上看到的最终轮廓」烘焙回它自己的 SVG，
    /// 并返回自然默认字宽（全角 1000；半角按墨迹宽 + 左右各 45 边距计算），
    /// 这样随后把 scale/offset 归零既不撤掉拍照逆补偿也不改变当前笔迹形状，且宽字不会被硬压成 500。
    fn normalize_active_candidate_for_reset(&mut self, ch: char, p: &Project) -> u16 {
        let (svg_rel, cand_id, adv, ox, oy, sc) = match self.glyphs.get(&codepoint_key(ch)).and_then(|e| e.active_candidate().map(|c| (e, c))) {
            Some((e, c)) => (c.svg_path.clone(), c.id.clone(), e.advance_width, e.offset_x, e.offset_y, e.scale),
            None => return core_model::default_advance_fallback(ch),
        };
        let Some(base) = self.active_bez(ch) else { return core_model::default_advance_fallback(ch) };
        let final_bez = core_font::apply_adjustment(&base, adv, sc, ox, oy);
        if sc != 1.0 || ox != 0 || oy != 0 {
            let svg = core_vector::write_glyph_svg(&final_bez, core_vector::SVG_BASELINE_Y);
            let _ = core_model::atomic_write(&p.root.join(&svg_rel), svg.as_bytes());
            self.bez_cache.remove(&cand_id);
        }
        core_model::natural_advance_for_ink(ch, kurbo::Shape::bounding_box(&final_bez).width())
    }

    pub fn switch_candidate(&mut self, ch: char, cand_id: &str, cx: &mut Context<Self>) {
        if let Some(p) = &self.project {
            self.live_adjust = None;
            if p.set_active_candidate(ch, cand_id).unwrap_or(false) {
                if let Some(e) = self.glyphs.get_mut(&codepoint_key(ch)) {
                    e.active_id = cand_id.to_string();
                }
                self.glyphs_rev += 1;
            }
            cx.notify();
        }
    }

    pub fn active_bez(&mut self, ch: char) -> Option<Arc<BezPath>> {
        let entry = self.glyphs.get(&codepoint_key(ch))?;
        let cand = entry.active_candidate()?;
        let key = cand.id.clone();
        if let Some(b) = self.bez_cache.get(&key) { return Some(b); }
        let root = self.project.as_ref()?.root.clone();
        let bez = crate::render_img::load_candidate_bez(&root, cand)?;
        self.bez_cache.insert(key, bez.clone());
        Some(bez)
    }

    pub fn glyph_thumb(&mut self, ch: char, cx: &App) -> Option<Arc<RenderImage>> {
        let entry = self.glyphs.get(&codepoint_key(ch))?;
        let cand = entry.active_candidate()?;
        let (adv, ox, oy, sc) = self.current_adjust_for(ch, cx);
        let key = (cand.id.clone(), adv, ox, oy, sc.to_bits());
        if let Some(t) = self.thumb_cache.get(&key) { return Some(t); }
        let bez = self.active_bez(ch)?;
        let img = crate::render_img::render_ink_overlay(&bez, adv, sc, ox, oy, 96);
        let arc = crate::render_img::rgba_to_render_image(img);
        self.thumb_cache.insert(key, arc.clone());
        Some(arc)
    }

    pub fn missing_thumb(&mut self, ch: char) -> Arc<RenderImage> {
        if let Some(t) = self.missing_thumb_cache.get(&ch) { return t; }
        let img = crate::render_img::render_missing_thumb(ch);
        let arc = crate::render_img::rgba_to_render_image(img);
        self.missing_thumb_cache.insert(ch, arc.clone());
        arc
    }

    pub(crate) fn spawn_bg<T: Send + 'static>(
        &mut self,
        label: &str,
        job: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.bg_task_count += 1;
        self.busy = true;
        self.status = Some((label.to_string(), false));
        cx.notify();
        // 用 GPUI 原生后台执行器：真机走后台线程池不阻塞 UI；无头测试走测试调度器保持确定性时序
        let bg_task = cx.background_executor().spawn(async move { job() });
        let me = cx.entity();
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let res = bg_task.await;
            me.update(acx, |this, cx| {
                this.bg_task_count = this.bg_task_count.saturating_sub(1);
                this.busy = this.bg_task_count > 0;
                done(this, res, cx);
                cx.notify();
            });
        }).detach();
    }

    pub fn default_dir_name(&self, cx: &App) -> String {
        let zh = self.name_zh.read(cx).value().to_string();
        let en = self.name_en.read(cx).value().to_string();
        safe_dir_name(if zh.trim().is_empty() { &en } else { &zh })
    }

    pub fn phrase_input_text(&self, cx: &App) -> String {
        self.phrase_input.read(cx).value().to_string()
    }
}
