use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::base::input::TextareaState;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::*;
use kurbo::BezPath;

use core_model::{
    ConflictPolicy, GlyphAdjustUpdate, GlyphEntry, Project, codepoint_key,
};
use core_template::{ascii_alnum_set, dedupe_writable, get_preset, hanzi_simp_common, Preset};

use crate::logic::{
    BatchKey, BatchSummary, Filter, Step, safe_dir_name,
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
    /// 顶栏「新建项目」弹出的模态框开关（全应用唯一新建入口；「起名字」页不再内嵌新建表单）。
    pub show_new_project_modal: bool,
    /// 新建模态框内的错误提示（模态背板会遮住全局底部状态条，创建失败原因必须在模态框内直接显示）。
    pub new_project_notice: Option<String>,
    /// 顶栏「打开项目」弹出的项目管理面板（最近项目登记簿：多选批量移除记录 / 确认后彻底删除 / 单窗口切换打开）。
    pub show_project_manager: bool,
    pub pm_confirm_delete: bool,
    pub pm_checked: BTreeSet<PathBuf>,
    pub pm_notice: Option<(String, bool)>,
    /// 最近项目列表是否已从 `recent_store_path` 读过盘：未读盘时禁止直接拿空内存表覆盖磁盘文件。
    pub recent_loaded: bool,
    pub recent_projects: Vec<core_model::RecentProject>,
    /// 最近项目列表文件路径（默认系统配置目录，测试必须改指临时目录，严禁写真实 HOME）。
    pub recent_store_path: PathBuf,
    pub preset_id: String,
    pub policy: ConflictPolicy,
    pub filter: Filter,
    /// 字符搜索框与当前已生效的搜索文本（非空时网格跨字库只显示搜索匹配的字）。
    pub search_input: Entity<InputState>,
    /// 网格滚动面板窗口内 bounds（用于测试点击字格间空白触发清空选择）。
    pub library_grid_bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
    /// 按时间批次筛选（None = 全部时间）；批次行与分类筛选正交叠加。
    pub selected_batch: Option<BatchKey>,
    /// 唯一选择集合：字格点击即切换勾选，全选/清空也改它；不存在「多选模式」开关。
    pub selected_chars: BTreeSet<char>,
    /// 「删除杂笔」点选会话（None = 未开启；切换选中字/候选时清空）。
    pub stroke_edit: Option<crate::stroke_edit::StrokeEditSession>,
    /// 「删除杂笔」画布最近一次 prepaint 的窗口内位置，供 on_click 换算局部坐标及测试模拟真实点击。
    pub inspector_stroke_canvas_bounds: gpui_kit::Bounds<gpui_kit::Pixels>,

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
    pub pm_list_scroll: ScrollHandle,
    pub pm_delete_scroll: ScrollHandle,
    pub print_left_scroll: ScrollHandle,
    pub print_right_scroll: ScrollHandle,
    pub import_list_scroll: ScrollHandle,
    pub library_grid_scroll: UniformListScrollHandle,
    pub batch_scroll: ScrollHandle,
    pub kern_pair_scroll: ScrollHandle,

    pub kerning: core_model::KerningData,
    pub kerning_rev: u64,
    pub show_kerning_panel: bool,
    pub kerning_left_input: Entity<InputState>,
    pub kerning_right_input: Entity<InputState>,

    pub name_zh: Entity<InputState>,
    pub name_en: Entity<InputState>,
    /// 切换/打开项目后把「印字帖」字框清回默认空（`set_value` 需要 `Window`，在下次 render 执行）。
    pub(crate) pending_chars_clear: bool,
    /// 「起名字」页修改当前项目名字的独立输入缓冲：刻意不与新建表单的 `name_zh/name_en` 共用，
    /// 避免改了当前项目名后，下次新建项目被预填成旧项目的名字。
    pub rename_zh: Entity<InputState>,
    pub rename_en: Entity<InputState>,
    /// 打开/新建项目后需要 `Window` 才能把名称写进 `rename_*` 输入框，挂起在下次 render 开头执行。
    pub(crate) pending_rename_sync: Option<(String, String)>,
    /// 顶栏改名输入框按了回车（订阅回调没有 `Window`），在下次 render 开头执行保存。
    pub(crate) pending_name_save: bool,
    pub chars_input: Entity<TextareaState>,
    pub phrase_input: Entity<InputState>,

    pub s_scale: Entity<SliderState>,
    pub s_offx: Entity<SliderState>,
    pub s_offy: Entity<SliderState>,
    pub live_adjust: Option<char>,
    /// 后台任务结束后需要同步滑块值的字符，在下次 render 拿到 Window 时执行。
    pub pending_slider_sync: Option<char>,

    /// 多选批量微调滑块（松手叠加到全部选中字后复位，不复位各字原值差异）。
    pub b_scale: Entity<SliderState>,
    pub b_offx: Entity<SliderState>,
    pub b_offy: Entity<SliderState>,
    pub pending_batch_slider_reset: bool,

    _subscriptions: Vec<Subscription>,

    pub(crate) thumb_cache: crate::lru::LruMap<(String, u16, i16, i16, u32), Arc<RenderImage>>,
    missing_thumb_cache: crate::lru::LruMap<char, Arc<RenderImage>>,
    pub(crate) bez_cache: crate::lru::LruMap<String, Arc<BezPath>>,
    /// 后台并发任务计数（替代先结束的任务把共享 busy 提前清 false 的竞态）
    pub bg_task_count: usize,
    pub print_schematic_cache: Option<(String, Arc<RenderImage>)>,
    pub inspector_cache: Option<(String, Arc<RenderImage>)>,
    pub typing_strip_cache: Option<((String, u32, u64, Vec<(char, u16, i16, i16, u32, Option<String>)>), Arc<RenderImage>, u32, u32)>,
    pub lib_filter_cache: Option<(u64, Filter, Option<BatchKey>, Arc<Vec<char>>, String)>,
    pub batch_list_cache: Option<(u64, Arc<Vec<BatchSummary>>)>,
}

pub(crate) fn slider_single(v: &SliderValue) -> f32 {
    match v { SliderValue::Single(x) => *x, SliderValue::Range(a, _) => *a }
}

/// 与 `GlyphAdjustUpdate::apply_to` 完全一致的 scale 精度（千分位取整），保证预览与落盘一致。
pub(crate) fn round_scale(v: f32) -> f32 {
    (v.clamp(core_model::ADJUST_SCALE_MIN, core_model::ADJUST_SCALE_MAX) * 1000.0).round() / 1000.0
}

#[derive(Clone, Copy)]
pub(crate) enum BatchDeltaKind { Scale, OffsetX, OffsetY }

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
        let rename_zh = cx.new(|cx| InputState::new(window, cx).placeholder("中文名"));
        let rename_en = cx.new(|cx| InputState::new(window, cx).placeholder("英文名"));
        let chars_input = cx.new(|cx| TextareaState::new(window, cx).placeholder("在这里打字或粘贴要写的字，或点下方「快捷加字」添加（自动去重，空格不用写）").default_value("").rows(4));
        let phrase_input = cx.new(|cx| InputState::new(window, cx).placeholder("输入一句话试试你的笔迹……").default_value("山河故人，来日方长。"));
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜字：输入字或 U+XXXX"));
        let kerning_left_input = cx.new(|cx| InputState::new(window, cx).placeholder("左字").default_value("T"));
        let kerning_right_input = cx.new(|cx| InputState::new(window, cx).placeholder("右字").default_value("o"));

        let s_scale = cx.new(|_| SliderState::new().min(0.05).max(5.0).step(0.01).default_value(1.0f32));
        let s_offx = cx.new(|_| SliderState::new().min(-2000.0).max(2000.0).step(1.0).default_value(0.0f32));
        let s_offy = cx.new(|_| SliderState::new().min(-2000.0).max(2000.0).step(1.0).default_value(0.0f32));
        let b_scale = cx.new(|_| SliderState::new().min(0.05).max(5.0).step(0.05).default_value(1.0f32));
        let b_offx = cx.new(|_| SliderState::new().min(-1500.0).max(1500.0).step(5.0).default_value(0.0f32));
        let b_offy = cx.new(|_| SliderState::new().min(-1500.0).max(1500.0).step(5.0).default_value(0.0f32));

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(&chars_input, |_this: &mut Self, _e, _ev: &InputEvent, cx| cx.notify()));
        // 搜索框值只有 InputState 一份真源（set_value 不一定发事件，不维护镜像字段），有输入事件只触发重绘
        subscriptions.push(cx.subscribe(&search_input, |_this: &mut Self, _e: Entity<InputState>, _ev: &InputEvent, cx| cx.notify()));
        // 中英文名变化时刷新新建面板上的「保存位置」路径预览；其余输入框变化只触发界面重绘
        for input in [&phrase_input, &name_zh, &name_en, &kerning_left_input, &kerning_right_input] {
            subscriptions.push(cx.subscribe(input, |_this: &mut Self, _e, _ev: &InputEvent, cx| cx.notify()));
        }
        // 顶栏内联改名框：输入刷新「保存名称」按钮可用态；按回车置标志在 render 里执行保存（订阅无 Window）
        for input in [&rename_zh, &rename_en] {
            subscriptions.push(cx.subscribe(input, |this: &mut Self, _e, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.pending_name_save = true;
                }
                cx.notify();
            }));
        }

        for s in [&s_offx, &s_offy] {
            subscriptions.push(cx.subscribe(s, |this: &mut Self, _e: Entity<SliderState>, ev: &SliderEvent, cx| {
                let Some(ch) = this.single_selected_char() else { return };
                if this.is_glyph_locked(ch) { return; }
                match ev {
                    SliderEvent::Change(_) => {
                        this.live_adjust = Some(ch);
                        cx.notify();
                    }
                    SliderEvent::Release(_) => {
                        this.persist_live_adjust(cx);
                    }
                }
            }));
        }
        subscriptions.push(cx.subscribe(&s_scale, |this: &mut Self, _e: Entity<SliderState>, ev: &SliderEvent, cx| {
            let Some(ch) = this.single_selected_char() else { return };
            if this.is_glyph_locked(ch) { return; }
            match ev {
                SliderEvent::Change(_) => { this.live_adjust = Some(ch); cx.notify(); }
                SliderEvent::Release(_) => this.persist_live_adjust(cx),
            }
        }));

        for (sl, kind) in [(&b_scale, BatchDeltaKind::Scale), (&b_offx, BatchDeltaKind::OffsetX), (&b_offy, BatchDeltaKind::OffsetY)] {
            subscriptions.push(cx.subscribe(sl, move |this: &mut Self, e: Entity<SliderState>, ev: &SliderEvent, cx| {
                if let SliderEvent::Release(_) = ev {
                    let v = slider_single(&e.read(cx).value());
                    match kind {
                        BatchDeltaKind::Scale => this.apply_batch_scale_factor(v, cx),
                        BatchDeltaKind::OffsetX => this.apply_batch_offset_delta(v.round() as i16, 0, cx),
                        BatchDeltaKind::OffsetY => this.apply_batch_offset_delta(0, v.round() as i16, cx),
                    }
                    this.pending_batch_slider_reset = true;
                }
                cx.notify();
            }));
        }

        Self {
            project: None,
            glyphs: BTreeMap::new(),
            glyphs_rev: 0,
            step: Step::Print,
            show_new_project_modal: false,
            new_project_notice: None,
            show_project_manager: false,
            pm_confirm_delete: false,
            pm_checked: BTreeSet::new(),
            pm_notice: None,
            recent_loaded: false,
            recent_projects: Vec::new(),
            recent_store_path: crate::logic::default_recent_store_path(),
            preset_id: core_template::PEN_A4_ID.to_string(),
            policy: ConflictPolicy::KeepAsCandidate,
            filter: Filter::All,
            search_input,
            library_grid_bounds: gpui_kit::Bounds::default(),
            selected_batch: None,
            selected_chars: BTreeSet::new(),
            stroke_edit: None,
            inspector_stroke_canvas_bounds: gpui_kit::Bounds::default(),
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
            pm_list_scroll: ScrollHandle::default(),
            pm_delete_scroll: ScrollHandle::default(),
            print_left_scroll: ScrollHandle::default(),
            print_right_scroll: ScrollHandle::default(),
            import_list_scroll: ScrollHandle::default(),
            library_grid_scroll: UniformListScrollHandle::default(),
            batch_scroll: ScrollHandle::default(),
            kern_pair_scroll: ScrollHandle::default(),
            kerning: core_model::KerningData::default(), kerning_rev: 0, show_kerning_panel: false,
            kerning_left_input, kerning_right_input,
            name_zh, name_en, pending_chars_clear: false, rename_zh, rename_en, pending_rename_sync: None, pending_name_save: false, chars_input, phrase_input,
            s_scale, s_offx, s_offy,
            live_adjust: None,
            pending_slider_sync: None,
            b_scale, b_offx, b_offy,
            pending_batch_slider_reset: false,
            _subscriptions: subscriptions,
            thumb_cache: crate::lru::LruMap::new(1500),
            missing_thumb_cache: crate::lru::LruMap::new(2000),
            bez_cache: crate::lru::LruMap::new(2000),
            bg_task_count: 0,
            print_schematic_cache: None,
            inspector_cache: None,
            typing_strip_cache: None,
            lib_filter_cache: None,
            batch_list_cache: None,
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
        let rename_init = (p.meta.family_zh.clone(), p.meta.family_en.clone());
        self.project = Some(Arc::new(p));
        self.import_batches.clear();
        self.selected_chars.clear();
        self.stroke_edit = None;
        self.selected_batch = None;
        self.kerning_rev += 1;
        self.show_kerning_panel = false;
        self.show_new_project_modal = false;
        self.new_project_notice = None;
        self.show_project_manager = false;
        self.pm_confirm_delete = false;
        self.pm_checked.clear();
        self.pm_notice = None;
        self.live_adjust = None;
        self.pending_rename_sync = Some(rename_init);
        self.pending_chars_clear = true;
        self.refresh_from_project();
        Ok(())
    }

    /// 在 `render` 拿到 `Window` 时把当前项目的中英文名称同步进顶栏的改名输入框。
    pub fn flush_pending_rename_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((zh, en)) = self.pending_rename_sync.take() {
            self.rename_zh.update(cx, |s, cx| s.set_value(zh, window, cx));
            self.rename_en.update(cx, |s, cx| s.set_value(en, window, cx));
        }
    }

    /// 顶栏「新建项目」唯一入口：打开新建模态框（保留当前 `step` 与项目，取消后原地返回）。
    pub fn open_new_project_form(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        self.persist_live_adjust(cx);
        self.show_new_project_modal = true;
        self.new_project_notice = None;
        self.show_project_manager = false;
        self.pm_confirm_delete = false;
        cx.notify();
    }

    pub fn open_project_at(&mut self, dir: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        if self.busy {
            return Err("后台任务正在处理中，请等当前任务完成后再打开其他项目。".into());
        }
        // 切换前先把旧项目上还没松手落盘的滑块微调写回旧项目，绝不能在 attach 新表后再写（会写进新项目或丢失）。
        self.persist_live_adjust(cx);
        let mut p = Project::open(dir)?;
        // 老工程一次性把基线/字宽中心缩放参数等价换算为绕墨迹中心模型（保持现有视觉大小位置不变）
        core_font::migrate_center_adjust_model(&mut p)?;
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
        self.status = Some(("项目已建好。在左侧打字或点「快捷加字」挑要写的字放进框里，再点右侧「生成字帖 PDF」。".into(), false));
        cx.notify();
        Ok(())
    }

    pub fn set_chars_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        // 显式设置文本时取消挂起的清空，防下一帧 render 把刚设置的内容清掉
        self.pending_chars_clear = false;
        self.chars_input.update(cx, |s, cx| s.set_value(text, window, cx));
    }

    pub fn flush_pending_chars_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.pending_chars_clear) {
            self.chars_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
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

    /// 只选中这一个字（右侧显示它的单字检查器）。批量勾选请用 `toggle_char_selection`。
    pub fn select_char(&mut self, ch: char, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_chars.clear();
        self.selected_chars.insert(ch);
        self.sync_selected_slider_ui(ch, window, cx);
    }

    /// 恰好选中 1 个字时返回该字（右侧面板据此显示单字检查器，0 个或多个时显示安静提示）。
    pub fn single_selected_char(&self) -> Option<char> {
        if self.selected_chars.len() == 1 { self.selected_chars.iter().next().copied() } else { None }
    }

    /// 只同步右侧单字滑块显示，**不改动 `selected_chars` 选择集合**（批量调整落盘后回写滑块也用它）。
    pub(crate) fn sync_selected_slider_ui(&mut self, ch: char, window: &mut Window, cx: &mut Context<Self>) {
        if self.single_selected_char() != Some(ch) {
            self.just_added_char = None;
        }
        self.stroke_edit = None;
        self.live_adjust = None;
        let (_, ox0, oy0, sc0) = self.stored_adjust_for(ch);
        self.s_scale.update(cx, |s, cx| s.set_value(sc0, window, cx));
        self.s_offx.update(cx, |s, cx| s.set_value(ox0 as f32, window, cx));
        self.s_offy.update(cx, |s, cx| s.set_value(oy0 as f32, window, cx));
        cx.notify();
    }

    pub(crate) fn stored_adjust_for(&self, ch: char) -> (u16, i16, i16, f32) {
        self.glyphs.get(&codepoint_key(ch)).map(|e| (e.advance_width, e.offset_x, e.offset_y, e.scale))
            .unwrap_or_else(|| (core_model::default_advance_fallback(ch), 0, 0, 1.0))
    }

    fn slider_values(&self, cx: &App) -> (i16, i16, f32) {
        let lim = core_model::ADJUST_OFFSET_LIMIT as f32;
        let ox = slider_single(&self.s_offx.read(cx).value()).round().clamp(-lim, lim) as i16;
        let oy = slider_single(&self.s_offy.read(cx).value()).round().clamp(-lim, lim) as i16;
        let sc = round_scale(slider_single(&self.s_scale.read(cx).value()));
        (ox, oy, sc)
    }

    pub fn current_adjust_for(&self, ch: char, cx: &App) -> (u16, i16, i16, f32) {
        let adv = self.stored_adjust_for(ch).0;
        if self.live_adjust == Some(ch) {
            let (ox, oy, sc) = self.slider_values(cx);
            return (adv, ox, oy, sc);
        }
        self.stored_adjust_for(ch)
    }

    pub fn persist_live_adjust(&mut self, cx: &mut Context<Self>) {
        let Some(ch) = self.live_adjust else { return };
        if self.is_glyph_locked(ch) { self.live_adjust = None; return; }
        let (ox, oy, sc) = self.slider_values(cx);
        self.commit_single_adjust(ch, ox, oy, sc, cx);
        cx.notify();
    }

    fn commit_single_adjust(&mut self, ch: char, ox: i16, oy: i16, sc: f32, cx: &mut Context<Self>) {
        let sc = round_scale(sc);
        if let Some(p) = &self.project {
            if p.update_adjustment(ch, None, Some(ox), Some(oy), Some(sc)).unwrap_or(false) {
                let u = GlyphAdjustUpdate { advance: None, offset_x: Some(ox), offset_y: Some(oy), scale: Some(sc), locked: None };
                if let Some(e) = self.glyphs.get_mut(&codepoint_key(ch)) { u.apply_to(e); }
                self.glyphs_rev += 1;
            }
        }
        self.live_adjust = None;
        cx.notify();
    }

    /// `render` 阶段拿到 `Window` 后，把多选批量滑块复位（松手应用后执行）。
    pub fn flush_pending_batch_slider_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_batch_slider_reset {
            self.pending_batch_slider_reset = false;
            self.b_scale.update(cx, |s, cx| s.set_value(1.0f32, window, cx));
            self.b_offx.update(cx, |s, cx| s.set_value(0.0f32, window, cx));
            self.b_offy.update(cx, |s, cx| s.set_value(0.0f32, window, cx));
        }
    }

    /// 一键把指定字集合统一为标准大小（共享落盘规则复用 `standardize_adjustment`，单锁批量写一次）。
    pub fn apply_standardize_to(&mut self, chars: &BTreeSet<char>, cx: &mut Context<Self>) {
        let skipped = self.selected_locked_count_in(chars);
        let mut updates = Vec::with_capacity(chars.len());
        for &ch in chars {
            if self.is_glyph_locked(ch) { continue; }
            if let Some(base) = self.active_bez(ch) {
                if let Some((adv, ox, oy, sc)) = core_font::standardize_adjustment(ch, &base) {
                    updates.push((ch, GlyphAdjustUpdate { advance: Some(adv), offset_x: Some(ox), offset_y: Some(oy), scale: Some(sc), locked: None }));
                }
            }
        }
        let count = self.commit_batch_updates(&updates);
        let skip_note = if skipped > 0 { format!("（已跳过 {skipped} 个锁定字）") } else { String::new() };
        if count > 0 {
            self.set_status(format!("已把 {count} 个字统一为标准大小{skip_note}。锁定字不会被改动。"), false, cx);
        } else {
            self.set_status(if skipped > 0 { format!("选中的 {skipped} 个字都已锁定，未做修改。想调整请先点右侧栏的「解锁选中」。") }
                            else { "没有可调整的手写字：请先勾选已经写过字的格子。".to_string() }, skipped > 0, cx);
        }
        self.pending_slider_sync = self.single_selected_char().filter(|ch| chars.contains(ch));
        cx.notify();
    }

    /// 多选批量高低/左右位移累加（字宽不动）。
    pub fn apply_batch_offset_delta(&mut self, dx: i16, dy: i16, cx: &mut Context<Self>) {
        if self.selected_chars.is_empty() { return; }
        let mut updates = Vec::with_capacity(self.selected_chars.len());
        for &ch in &self.selected_chars {
            if self.is_glyph_locked(ch) { continue; }
            if let Some(e) = self.glyphs.get(&codepoint_key(ch)) {
                let ox = (e.offset_x as i32 + dx as i32).clamp(-(core_model::ADJUST_OFFSET_LIMIT), core_model::ADJUST_OFFSET_LIMIT) as i16;
                let oy = (e.offset_y as i32 + dy as i32).clamp(-(core_model::ADJUST_OFFSET_LIMIT), core_model::ADJUST_OFFSET_LIMIT) as i16;
                updates.push((ch, GlyphAdjustUpdate { advance: None, offset_x: Some(ox), offset_y: Some(oy), scale: None, locked: None }));
            }
        }
        let count = self.commit_batch_updates(&updates);
        if count > 0 { self.set_status(format!("已对 {count} 个选中字调整位置。"), false, cx); }
        self.pending_slider_sync = self.single_selected_char().filter(|ch| self.selected_chars.contains(ch));
        cx.notify();
    }

    /// 多选批量按倍率缩放：在中心模型下每个字绕自身墨迹中心缩放，`ox/oy` 位移数值不变、字宽不动。
    pub fn apply_batch_scale_factor(&mut self, factor: f32, cx: &mut Context<Self>) {
        if self.selected_chars.is_empty() || !factor.is_finite() { return; }
        let factor = factor.clamp(0.05, 5.0);
        let mut updates = Vec::with_capacity(self.selected_chars.len());
        for ch in self.selected_chars.clone() {
            if self.is_glyph_locked(ch) { continue; }
            let Some(sc0) = self.glyphs.get(&codepoint_key(ch)).map(|e| e.scale) else { continue };
            let sc_new = round_scale(sc0 * factor);
            updates.push((ch, GlyphAdjustUpdate { advance: None, offset_x: None, offset_y: None, scale: Some(sc_new), locked: None }));
        }
        let count = self.commit_batch_updates(&updates);
        if count > 0 { self.set_status(format!("已对 {count} 个选中字按 {:.0}% 绕各自中心缩放。", factor * 100.0), false, cx); }
        self.pending_slider_sync = self.single_selected_char().filter(|ch| self.selected_chars.contains(ch));
        cx.notify();
    }

    fn commit_batch_updates(&mut self, updates: &[(char, GlyphAdjustUpdate)]) -> usize {
        let Some(p) = &self.project else { return 0 };
        match p.update_adjustments_batch(updates).map(|(n, _)| n) {
            Ok(n) if n > 0 => {
                for (ch, u) in updates {
                    if let Some(e) = self.glyphs.get_mut(&codepoint_key(*ch)) { u.apply_to(e); }
                }
                self.glyphs_rev += 1;
                n
            }
            Ok(_) => 0,
            Err(e) => {
                self.status = Some((format!("批量调整保存失败：{e}"), true));
                0
            }
        }
    }

    pub fn is_glyph_locked(&self, ch: char) -> bool {
        self.glyphs.get(&codepoint_key(ch)).is_some_and(|e| e.locked)
    }

    fn selected_locked_count_in(&self, set: &BTreeSet<char>) -> usize {
        set.iter().filter(|ch| self.is_glyph_locked(**ch)).count()
    }

    /// 当前选中集合中真正可被统一/批量调整修改的字数（排除锁定与不存在条目）。
    pub fn editable_selected_count(&self) -> usize {
        self.selected_chars.len() - self.selected_locked_count_in(&self.selected_chars)
    }

    /// 选中的有效条目是否已全部锁定（决定工具条按钮显示「锁定选中」还是「解锁选中」）。
    pub fn selected_all_locked(&self) -> bool {
        let total = self.selected_chars.iter().filter(|ch| self.glyphs.contains_key(&codepoint_key(**ch))).count();
        total > 0 && self.selected_locked_count_in(&self.selected_chars) == total
    }

    /// 锁定或解锁当前选中字（全未锁->全部锁定，全已锁->全部解锁；混合状态向「全部锁定」收敛）。
    pub fn toggle_lock_selected(&mut self, cx: &mut Context<Self>) {
        self.persist_live_adjust(cx);
        let targets: Vec<char> = self.selected_chars.iter().copied()
            .filter(|ch| self.glyphs.contains_key(&codepoint_key(*ch))).collect();
        if targets.is_empty() || self.project.is_none() { return; }
        let lock = !self.selected_all_locked();
        if let Some(p) = &self.project {
            match p.set_locked_batch(&targets, lock) {
                Ok(n) if n > 0 => {
                    for ch in &targets {
                        if let Some(e) = self.glyphs.get_mut(&codepoint_key(*ch)) { e.locked = lock; }
                    }
                    self.glyphs_rev += 1;
                    let msg = if lock {
                        format!("已锁定 {n} 个字：「全选当前」和统一/批量调整都会跳过它们。想改时点选后在这里「解锁选中」。")
                    } else {
                        format!("已解锁 {n} 个字，可以继续参与统一调整。")
                    };
                    self.set_status(msg, false, cx);
                }
                Ok(_) => {}
                Err(e) => self.set_status(format!("保存锁定状态失败：{e}"), true, cx),
            }
        }
        cx.notify();
    }

    pub fn toggle_char_selection(&mut self, ch: char, cx: &mut Context<Self>) {
        if !crate::logic::char_is_done(&self.glyphs, ch) {
            self.set_status(format!("「{ch}」还没有手迹，不参与批量调整。"), false, cx);
            return;
        }
        self.persist_live_adjust(cx);
        if !self.selected_chars.insert(ch) {
            self.selected_chars.remove(&ch);
        }
        self.after_selection_change(cx);
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.persist_live_adjust(cx);
        self.selected_chars.clear();
        self.after_selection_change(cx);
    }

    /// 选择条状态变更收尾：单字选择时排队同步滑块；0 个或多个选中时退出单字删杂笔会话。
    fn after_selection_change(&mut self, cx: &mut Context<Self>) {
        self.stroke_edit = None;
        self.pending_slider_sync = self.single_selected_char();
        cx.notify();
    }

    pub fn reset_adjust_for(&mut self, ch: char, window: &mut Window, cx: &mut Context<Self>) {
        self.stroke_edit = None;
        self.live_adjust = None;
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
        let (svg_rel, cand_id, ox, oy, sc) = match self.glyphs.get(&codepoint_key(ch)).and_then(|e| e.active_candidate().map(|c| (e, c))) {
            Some((e, c)) => (c.svg_path.clone(), c.id.clone(), e.offset_x, e.offset_y, e.scale),
            None => return core_model::default_advance_fallback(ch),
        };
        let Some(base) = self.active_bez(ch) else { return core_model::default_advance_fallback(ch) };
        let final_bez = core_font::apply_adjustment(&base, sc, ox, oy);
        if sc != 1.0 || ox != 0 || oy != 0 {
            let svg = core_vector::write_glyph_svg(&final_bez, core_vector::SVG_BASELINE_Y);
            let _ = core_model::atomic_write(&p.root.join(&svg_rel), svg.as_bytes());
            self.bez_cache.remove(&cand_id);
        }
        core_model::natural_advance_for_ink(ch, kurbo::Shape::bounding_box(&final_bez).width())
    }

    pub fn switch_candidate(&mut self, ch: char, cand_id: &str, cx: &mut Context<Self>) {
        self.stroke_edit = None;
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
