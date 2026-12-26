use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;
use gpui_kit::component::input::InputState;

use core_model::{
    ConflictPolicy, ImportItem, MergeStats, Project, codepoint_key, sha256_hex,
};
use core_template::{GeneratedBatch, Preset, generate_template_pdf, get_preset};
use core_vision::{PageOk, PageOutcome, PdfAnalysis, analyze_pdf_bytes, binarize_single_image, commit_pages};

use crate::logic::{Step, default_projects_root, export_font_bytes};
use crate::render_img::decode_png_render_image;
use crate::studio::{AppModal, PendingBatch, PendingPage, StudioApp, starter_daily_chars, starter_small_chars};

fn unique_pdf_path(project: &Project, preset: &Preset) -> PathBuf {
    let dir = project.root.join("templates_pdf");
    let date = core_model::now_stamp().0;
    let mut seq = 1u32;
    loop {
        let p = dir.join(format!("{}-{}-{seq:03}.pdf", preset.code, date));
        if !p.exists() { return p; }
        seq += 1;
    }
}

fn analysis_to_batch(a: PdfAnalysis) -> PendingBatch {
    let mut pages = Vec::new();
    for outcome in a.pages {
        match outcome {
            PageOutcome::Ok(ok) => {
                let preview = decode_png_render_image(&ok.preview_png);
                let summary_text = format!(
                    "识别出 {} 个字格{}",
                    ok.cells.len(),
                    if ok.blank_cells_skipped > 0 { format!("，{} 个空格未写已跳过", ok.blank_cells_skipped) } else { String::new() }
                );
                pages.push(PendingPage {
                    pdf_page_index: ok.pdf_page_index,
                    included: true,
                    preview,
                    summary_text,
                    ok: Some(ok),
                });
            }
            PageOutcome::Failed { pdf_page_index, message } => {
                pages.push(PendingPage {
                    pdf_page_index,
                    included: false,
                    preview: None,
                    ok: None,
                    summary_text: message,
                });
            }
        }
    }
    PendingBatch { source_name: a.source_name, source_sha256: a.source_sha256, pages }
}

fn analyze_files_sync(project: &Arc<Project>, paths: &[PathBuf]) -> Vec<PendingBatch> {
    paths.iter().filter_map(|p| {
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                return Some(PendingBatch {
                    source_name: p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                    source_sha256: String::new(),
                    pages: vec![PendingPage {
                        pdf_page_index: 0, included: false, preview: None, ok: None,
                        summary_text: format!("读取文件失败：{e}"),
                    }],
                });
            }
        };
        let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "扫描件.pdf".into());
        let out = match analyze_pdf_bytes(&bytes, &name, project, 300.0) {
            Ok(analysis) => analysis_to_batch(analysis),
            Err(e) => PendingBatch {
                source_name: name, source_sha256: String::new(),
                pages: vec![PendingPage {
                    pdf_page_index: 0, included: false, preview: None, ok: None,
                    summary_text: format!("PDF 无法解析：{e}"),
                }],
            },
        };
        Some(out)
    }).collect()
}

impl StudioApp {
    pub fn create_project_with_choice(&mut self, daily: bool, window: &mut Window, cx: &mut Context<Self>) {
        let en = self.name_en.read(cx).value().to_string();
        let zh = self.name_zh.read(cx).value().to_string();
        let root = self.projects_root_override.clone().unwrap_or_else(default_projects_root);
        let base = crate::logic::safe_dir_name(if zh.trim().is_empty() { &en } else { &zh });
        let mut dir = root.join(&base);
        let mut n = 2;
        while dir.join("project.json").exists() {
            dir = root.join(format!("{base}-{n}"));
            n += 1;
        }
        let initial = if daily { starter_daily_chars() } else { starter_small_chars() };
        if let Err(e) = self.create_project_at(&dir, initial, window, cx) {
            self.set_status(format!("创建项目失败：{e}"), true, cx);
        }
    }

    pub fn open_project_dialog(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let me = cx.entity();
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let opts = PathPromptOptions {
                files: false, directories: true, multiple: false,
                prompt: Some("选择手写字体项目文件夹".into()),
            };
            let rx = acx.update(|app| app.prompt_for_paths(opts));
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(first) = paths.into_iter().next() {
                    me.update(acx, |this, cx| {
                        if let Err(e) = this.open_project_at(&first, cx) {
                            this.set_status(format!("打开失败：{e}"), true, cx);
                        }
                    });
                }
            }
        }).detach();
    }

    pub fn start_generate_chars(&mut self, chars: Vec<char>, preset_id: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            self.set_status("请先创建或打开字体项目。", true, cx);
            return;
        };
        let preset = get_preset(preset_id).unwrap_or_else(|| self.current_preset());
        self.preset_id = preset.id.to_string();
        let out_path = unique_pdf_path(&project, &preset);
        self.spawn_bg(
            "正在排版并生成字帖 PDF……",
            move || generate_template_pdf(&project, &preset, &chars, &out_path),
            |this, res: Result<GeneratedBatch, String>, cx| match res {
                Ok(batch) => {
                    this.last_exported_pdf = Some(batch.pdf_path.clone());
                    this.refresh_from_project();
                    this.set_status(
                        format!("字帖 PDF 已生成：共 {} 页（{} 个字），已自动登记字帖编号。", batch.pages, batch.chars.len()),
                        false, cx,
                    );
                }
                Err(e) => this.set_status(format!("生成字帖失败：{e}"), true, cx),
            },
            cx,
        );
    }

    pub fn generate_sheet_from_input(&mut self, cx: &mut Context<Self>) {
        let chars = self.current_chars(cx);
        if chars.is_empty() {
            self.set_status("请先在左侧输入或选择一些要手写的字。", true, cx);
            return;
        }
        let pid = self.preset_id.clone();
        self.start_generate_chars(chars, &pid, cx);
    }

    pub fn pick_import_files(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        if self.project.is_none() {
            self.set_status("请先创建或打开字体项目，再导入扫描件。", true, cx);
            return;
        }
        let me = cx.entity();
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let opts = PathPromptOptions {
                files: true, directories: false, multiple: true,
                prompt: Some("选择扫描好的字帖 PDF（可多选）".into()),
            };
            let rx = acx.update(|app| app.prompt_for_paths(opts));
            if let Ok(Ok(Some(paths))) = rx.await {
                me.update(acx, |this, cx| this.start_import_paths(paths, cx));
            }
        }).detach();
    }

    pub fn start_import_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            self.set_status("请先创建或打开字体项目，再导入扫描件。", true, cx);
            return;
        };
        let pdf_paths: Vec<PathBuf> = paths.into_iter().filter(|p| {
            p.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case("pdf")).unwrap_or(false)
        }).collect();
        if pdf_paths.is_empty() {
            self.set_status("请拖入 PDF 扫描件。单张手机照片请到「看字导出」里点选字格后点「换一张图替换」。", true, cx);
            return;
        }
        self.import_batches.clear();
        self.spawn_bg(
            &format!("正在分析 {} 份扫描 PDF（识别角标、二维码与切格）……", pdf_paths.len()),
            move || analyze_files_sync(&project, &pdf_paths),
            |this, batches: Vec<PendingBatch>, cx| {
                let ok_pages: usize = batches.iter().flat_map(|b| b.pages.iter()).filter(|p| p.ok.is_some()).count();
                let bad_pages: usize = batches.iter().flat_map(|b| b.pages.iter()).filter(|p| p.ok.is_none()).count();
                this.import_batches = batches;
                if ok_pages == 0 && bad_pages > 0 {
                    this.set_status(format!("读到了 {bad_pages} 页，但没有能成功识别的页面，请查看下方原因。"), true, cx);
                } else {
                    this.set_status(format!("扫描件分析好了：{ok_pages} 页可以入库，{bad_pages} 页需要你确认。核对后点底部「收进字库」。"), false, cx);
                }
            },
            cx,
        );
    }

    pub fn commit_import(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let Some(project) = self.project.clone() else { return };
        let policy = self.policy;

        // 把用户勾选保留的页按来源 PDF 摘要分组取出，剩余未确认页继续留在列表里
        let mut grouped: BTreeMap<String, Vec<PageOk>> = BTreeMap::new();
        let mut remaining_batches = Vec::new();
        for mut batch in std::mem::take(&mut self.import_batches).into_iter() {
            let mut kept_pages = Vec::new();
            for page in batch.pages.drain(..) {
                if page.included {
                    if let Some(ok) = page.ok {
                        grouped.entry(batch.source_sha256.clone()).or_default().push(ok);
                    }
                } else {
                    kept_pages.push(page);
                }
            }
            batch.pages = kept_pages;
            if !batch.pages.is_empty() { remaining_batches.push(batch); }
        }

        if grouped.is_empty() {
            self.import_batches = remaining_batches;
            self.set_status("没有勾选了可入库的有效页面。", false, cx);
            return;
        }
        self.import_batches = remaining_batches;

        self.spawn_bg(
            "正在矢量化笔迹并写入字形库……",
            move || {
                let mut total = MergeStats::default();
                for (sha, pages) in grouped {
                    match commit_pages(&project, pages, &sha, policy) {
                        Ok(s) => {
                            total.added_new += s.added_new;
                            total.added_candidate += s.added_candidate;
                            total.overwritten += s.overwritten;
                            total.skipped += s.skipped;
                            total.total_chars_written += s.total_chars_written;
                        }
                        Err(e) => return Err(e),
                    }
                }
                Ok(total)
            },
            |this, res: Result<MergeStats, String>, cx| match res {
                Ok(s) => {
                    this.refresh_from_project();
                    if s.total_chars_written > 0 || s.skipped > 0 {
                        this.step = Step::Library;
                        this.selected_char = None;
                        this.set_status(
                            format!("已收进字库：新增 {} 字，保留新写法 {} 个，覆盖 {} 字{}。",
                                s.added_new, s.added_candidate, s.overwritten,
                                if s.skipped > 0 { format!("，跳过重复/未选 {} 字", s.skipped) } else { String::new() }),
                            false, cx,
                        );
                    } else {
                        this.set_status("本次没有写入新字。", false, cx);
                    }
                }
                Err(e) => this.set_status(format!("入库失败：{e}"), true, cx),
            },
            cx,
        );
    }

    pub fn make_patch_from_phrase(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.project.is_none() { return; }
        let phrase = self.phrase_input.read(cx).value().to_string();
        let missing = crate::logic::compute_missing(&phrase, &self.glyphs);
        if missing.is_empty() {
            self.set_status("这句话里的字都已经写进字库啦，不需要补字。", false, cx);
            return;
        }
        self.start_generate_chars(missing, "patch_a4", cx);
    }

    pub fn pick_export_ttf(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let Some(project) = self.project.clone() else {
            self.set_status("请先创建或打开字体项目。", true, cx);
            return;
        };
        let suggested = format!("{}.ttf", project.meta.ps_name);
        let me = cx.entity();
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let rx = acx.update(|app| app.prompt_for_new_path(&default_projects_root(), Some(&suggested)));
            if let Ok(Ok(Some(mut path))) = rx.await {
                if path.extension().map(|e| e.is_empty()).unwrap_or(true) {
                    path.set_extension("ttf");
                }
                me.update(acx, |this, cx| this.export_ttf_to(path, cx));
            }
        }).detach();
    }

    pub fn export_ttf_to(&mut self, out_path: PathBuf, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else { return };
        self.persist_live_adjust(cx);
        self.spawn_bg(
            "正在编译 TTF 字体……",
            move || {
                let (bytes, count) = export_font_bytes(&project)?;
                core_model::atomic_write(&out_path, &bytes).map_err(|e| format!("写入 TTF 失败：{e}"))?;
                Ok::<(PathBuf, usize), String>((out_path, count))
            },
            |this, res: Result<(PathBuf, usize), String>, cx| match res {
                Ok((path, count)) => {
                    this.last_exported_font = Some(path.clone());
                    this.set_status(
                        format!("字体已导出（{count} 个字形）：{}。可用系统字体册安装。", path.display()),
                        false, cx,
                    );
                }
                Err(e) => this.set_status(format!("导出失败：{e}"), true, cx),
            },
            cx,
        );
    }

    pub fn start_pick_replace_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ch) = self.selected_char else { return };
        self.persist_live_adjust(cx);
        self.replace_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(ch.to_string())
        });
        let me = cx.entity();
        cx.spawn(async move |_weak, acx: &mut AsyncApp| {
            let opts = PathPromptOptions {
                files: true, directories: false, multiple: false,
                prompt: Some("选择一张这个字的清晰书写照片（JPG / PNG）".into()),
            };
            let rx = acx.update(|app| app.prompt_for_paths(opts));
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(first) = paths.into_iter().next() {
                    me.update(acx, |this, cx| {
                        this.modal = Some(AppModal::ReplaceImage { image_path: first });
                        cx.notify();
                    });
                }
            }
        }).detach();
    }

    /// 确认把外部图片替换为某个用户确认的字符（绝不 OCR 猜测）。
    pub fn confirm_replace_image(&mut self, cx: &mut Context<Self>) {
        let Some(AppModal::ReplaceImage { image_path }) = self.modal.clone() else { return };
        let txt = self.replace_input.read(cx).value().to_string();
        let mut chars = txt.trim().chars();
        let Some(ch) = chars.next() else {
            self.set_status("请确认要替换的字符后再点确定。", true, cx);
            return;
        };
        if chars.next().is_some() {
            self.set_status("一次只能替换 1 个字符，请输入单个汉字或字母（例如「永」或「A」）。", true, cx);
            return;
        }
        self.modal = None;
        self.import_image_for_char(image_path, ch, cx);
    }

    /// 同步/后台核心入口：把一张外部图片作为指定 ch 的新候选入库并立即选为当前写法。
    pub fn import_image_for_char(&mut self, image_path: PathBuf, ch: char, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else { return };
        self.spawn_bg(
            &format!("正在处理「{ch}」的图片并入库……"),
            move || {
                let bytes = std::fs::read(&image_path).map_err(|e| format!("读取图片失败：{e}"))?;
                let rgb = image::load_from_memory(&bytes).map_err(|e| format!("图片解码失败：{e}"))?.to_rgb8();
                let mask = binarize_single_image(&rgb)?;
                let v = core_vector::vectorize_square_image(&mask, ch).map_err(|e| e.to_string())?;
                if !v.non_empty { return Err("矢量化后为空，请换一张笔画更清晰的照片。".to_string()); }
                let sha = sha256_hex(&bytes);
                let page_tag = format!("IMG-{}", ch as u32);
                project.merge_glyphs(
                    vec![ImportItem {
                        ch, svg: v.svg, source_pdf_sha256: sha.clone(),
                        page_id: page_tag.clone(), preset_id: "manual_image".into(),
                        default_advance: v.advance_width,
                    }],
                    ConflictPolicy::KeepAsCandidate,
                )?;
                let glyphs = project.load_glyphs()?;
                if let Some(entry) = glyphs.get(&codepoint_key(ch)) {
                    if let Some(new_cand) = entry.candidates.iter().rev().find(|c| c.source_pdf_sha256 == sha && c.page_id == page_tag) {
                        project.set_active_candidate(ch, &new_cand.id)?;
                    }
                }
                Ok::<char, String>(ch)
            },
            |this, res: Result<char, String>, cx| match res {
                Ok(ch) => {
                    this.selected_char = Some(ch);
                    this.pending_slider_sync = Some(ch);
                    this.refresh_from_project();
                    this.set_status(format!("已把新图片收为「{ch}」的字形并选中，可拖动滑块微调位置。"), false, cx);
                }
                Err(e) => this.set_status(format!("替换图片失败：{e}"), true, cx),
            },
            cx,
        );
    }
}
