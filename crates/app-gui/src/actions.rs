use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;

use core_model::{MergeStats, Project};
use core_template::{GeneratedBatch, Preset, generate_template_pdf, get_preset};
use core_vision::{PageOk, PageOutcome, PdfAnalysis, analyze_pdf_bytes, commit_pages};

use crate::logic::{Step, export_font_bytes, unique_project_dir};
use crate::render_img::decode_png_render_image;
use crate::studio::{PendingBatch, PendingPage, StudioApp};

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

fn failed_batch(source_name: String, summary_text: String) -> PendingBatch {
    PendingBatch {
        source_name,
        source_sha256: String::new(),
        pages: vec![PendingPage {
            pdf_page_index: 0, included: false, preview: None, ok: None,
            summary_text,
        }],
    }
}

fn analyze_files_sync(project: &Arc<Project>, paths: &[PathBuf]) -> Vec<PendingBatch> {
    paths.iter().map(|p| {
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                return failed_batch(name, format!("读取文件失败：{e}"));
            }
        };
        let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "扫描件.pdf".into());
        match analyze_pdf_bytes(&bytes, &name, project, 300.0) {
            Ok(analysis) => analysis_to_batch(analysis),
            Err(e) => failed_batch(name, format!("PDF 无法解析：{e}")),
        }
    }).collect()
}

impl StudioApp {
    pub fn create_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let en = self.name_en.read(cx).value().to_string();
        let zh = self.name_zh.read(cx).value().to_string();
        let base = if zh.trim().is_empty() { en } else { zh };
        let dir = unique_project_dir(&self.save_dir, &base);
        // 「要手写的字」默认留空让用户自己挑；起步 362 字可在印字帖页一键填入（这里仍保留 starter_chars 供按钮与测试用）
        if let Err(e) = self.create_project_at(&dir, Vec::new(), window, cx) {
            self.set_status(format!("在 {} 创建项目失败：{e}", dir.display()), true, cx);
        }
    }

    pub fn pick_project_save_dir(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        self.prompt_pick_paths(
            PathPromptOptions {
                files: false, directories: true, multiple: false,
                prompt: Some("选择字体项目保存位置".into()),
            },
            |this, paths, cx| {
                if let Some(first) = paths.into_iter().next() {
                    this.save_dir = first;
                    cx.notify();
                }
            },
            cx,
        );
    }

    /// 保存「起名字」页修改后的中英文名称：`Project::update_names` 原子写 `project.json` 成功后才替换内存 `self.project`。
    pub fn save_project_names(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy { return; }
        let Some(cur) = self.project.clone() else { return };
        let zh = self.rename_zh.read(cx).value().to_string();
        let en = self.rename_en.read(cx).value().to_string();
        if zh.trim().is_empty() && en.trim().is_empty() {
            self.set_status("中文名称和英文名称至少填一个，再点「保存名称」。", true, cx);
            return;
        }
        if zh.trim() == cur.meta.family_zh && en.trim() == cur.meta.family_en {
            return;
        }
        match cur.update_names(&zh, &en) {
            Ok(next) => {
                let (saved_zh, saved_en, new_root) =
                    (next.meta.family_zh.clone(), next.meta.family_en.clone(), next.root.clone());
                self.project = Some(std::sync::Arc::new(next));
                // 最近列表内存缓存顺手改名（按真实路径比较兼容 /tmp 软链；下次开面板也会从 project.json 重读）
                let canon_new = std::fs::canonicalize(&new_root).unwrap_or(new_root);
                for item in &mut self.recent_projects {
                    let canon_item = std::fs::canonicalize(&item.root).unwrap_or_else(|_| item.root.clone());
                    if canon_item == canon_new {
                        item.family_zh = saved_zh.clone();
                        item.family_en = saved_en.clone();
                    }
                }
                self.rename_zh.update(cx, |s, cx| s.set_value(saved_zh.clone(), window, cx));
                self.rename_en.update(cx, |s, cx| s.set_value(saved_en, window, cx));
                // 保存成功后退出编辑状态（光标移出输入框）；失败时不 blur，方便用户直接在原位改完重试
                window.blur(cx);
                self.set_status(
                    format!("项目名称已保存为「{saved_zh}」。已经印好的字帖照常能扫进来；如果旧名字的字体已安装到电脑，重新导出并安装后才会显示新名字。"),
                    false, cx,
                );
            }
            Err(e) => self.set_status(format!("保存名称失败：{e}"), true, cx),
        }
    }

    pub fn start_generate_chars(&mut self, chars: Vec<char>, preset_id: &str, cx: &mut Context<Self>) {
        if self.busy { return; }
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
                    let warn = batch.prompt_font_warning.clone();
                    this.last_exported_pdf = Some(batch.pdf_path.clone());
                    this.refresh_from_project();
                    let base_msg = format!("字帖 PDF 已生成：共 {} 页（{} 个字），已自动登记字帖编号。下一步：点「打开 PDF 查看」打印手写，写完去「收手迹」导入。", batch.pages, batch.chars.len());
                    match warn {
                        Some(w) => this.set_status(format!("{base_msg}注意：{w}"), true, cx),
                        None => this.set_status(base_msg, false, cx),
                    }
                }
                Err(e) => this.set_status(format!("生成字帖失败：{e}"), true, cx),
            },
            cx,
        );
    }

    pub fn generate_sheet_from_input(&mut self, cx: &mut Context<Self>) {
        let chars = self.current_chars(cx);
        if chars.is_empty() {
            self.set_status("左边输入框里还没有要写的字：点左边「帮我填 100 个常用字」一键填入，或自己打字后再生成。", true, cx);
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
        self.prompt_pick_paths(
            PathPromptOptions {
                files: true, directories: false, multiple: true,
                prompt: Some("选择扫描好的字帖 PDF（可多选）".into()),
            },
            |this, paths, cx| this.start_import_paths(paths, cx),
            cx,
        );
    }

    pub fn start_import_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.busy {
            self.set_status("正在处理上一个任务，请等当前任务完成后再拖入或选择文件。", true, cx);
            return;
        }
        let Some(project) = self.project.clone() else {
            self.set_status("请先创建或打开字体项目，再导入扫描件或照片。", true, cx);
            return;
        };
        let is_img = crate::logic::is_image_ext;
        let pdf_paths: Vec<PathBuf> = paths.iter().filter(|p| {            p.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case("pdf")).unwrap_or(false)
        }).cloned().collect();
        if pdf_paths.is_empty() {
            // 拖进来的是照片（JPG/PNG 等）：直接进入「写单个字 + 拍照」校样面板，不再拒绝
            if let Some(first_img) = paths.iter().find(|p| is_img(p)) {
                self.start_photo_sheet_from_file(first_img.clone(), None, cx);
            } else {
                self.set_status("请拖入扫描好的字帖 PDF（整页）或手写字的照片（JPG / PNG）。", true, cx);
            }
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
        for batch in std::mem::take(&mut self.import_batches) {
            let (selected, kept): (Vec<_>, Vec<_>) = batch.pages.into_iter().partition(|p| p.included);
            for page in selected {
                if let Some(ok) = page.ok {
                    grouped.entry(batch.source_sha256.clone()).or_default().push(ok);
                }
            }
            if !kept.is_empty() {
                remaining_batches.push(PendingBatch { pages: kept, ..batch });
            }
        }
        self.import_batches = remaining_batches;

        if grouped.is_empty() {
            self.set_status("没有勾选了可入库的有效页面。", false, cx);
            return;
        }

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
                        this.selected_chars.clear();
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

    /// 把「打字试试」句子里还没写的缺字去重追加进「印字帖」输入框，并跳转到「印字帖」让用户确认后自己印。
    pub fn add_missing_to_print_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy { return; }
        let phrase = self.phrase_input.read(cx).value().to_string();
        let missing = crate::logic::compute_missing(&phrase, &self.glyphs);
        if missing.is_empty() { return; }
        let cur = self.chars_input.read(cx).value().to_string();
        let missing_text: String = missing.iter().collect();
        let merged: String = core_template::dedupe_writable(&format!("{cur}{missing_text}")).into_iter().collect();
        self.set_chars_text(merged, window, cx);
        self.step = Step::Print;
        self.set_status(
            format!("已把 {} 个缺字放进印字帖输入框（与框里已有的字自动去重）。确认后点右侧「生成字帖 PDF」就能印补字练习纸。", missing.len()),
            false, cx,
        );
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
            let rx = acx.update(|app| app.prompt_for_new_path(&project.root, Some(&suggested)));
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
}
