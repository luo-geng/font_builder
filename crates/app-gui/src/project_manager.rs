//! 顶栏「新建项目」模态框与「打开项目」多项目管理面板（最近项目登记簿）。
//! 设计要点：
//! - 新建项目全应用只保留顶栏右上角这一处入口，表单不再内嵌在页面里；
//! - 项目列表做成带细横线的纸面登记簿（行间 1px 分隔线，不套卡片盒子），左侧勾选框多选，点行在当前窗口打开；
//! - 模态背板会遮住主窗口底部的全局状态条，所以本模块所有结果与报错都写进弹层内联提示（`pm_notice` / `new_project_notice`）。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::*;

use core_model::{
    Project, RecentProject, load_recent, remove_project_folder, remove_recent, save_recent,
    upsert_recent,
};

use crate::logic::unique_project_dir;
use crate::page_print::TGH_OFFICIAL_URL;
use crate::studio::StudioApp;
use crate::theme::{CINNABAR, INK, MUTED, PINE, RULE, SHEET, SOFT_PINE_BG};
use crate::ui_parts::*;

fn same_dir(a: &Path, b: &Path) -> bool {
    let ca = fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    ca == cb
}

/// 勾选方框：用 `.text()` 无边框按钮包一个固定 22×22 方格自绘边框与底色——
/// 不用 `.outline()` Button 直接改 border_color（其 hover/按下主题态会覆盖自绘边框导致各格样式不一致）。
fn checked_btn(id: String, checked: bool) -> Button {
    Button::new(SharedString::from(id))
        .text()
        .w(px(24.)).h(px(24.)).flex_none()
        .accessibility_label(if checked { "取消勾选" } else { "勾选项目" })
        .child(
            div().w(px(22.)).h(px(22.)).rounded(px(4.)).border_1()
                .bg(rgb(if checked { SOFT_PINE_BG } else { SHEET }))
                .border_color(rgb(if checked { PINE } else { RULE }))
                .flex().items_center().justify_center()
                .text_size(px(13.)).text_color(rgb(PINE)).child(if checked { "✓" } else { "" }),
        )
}

impl StudioApp {
    fn ensure_recent_loaded(&mut self) -> Result<(), String> {
        if self.recent_loaded {
            return Ok(());
        }
        let list = load_recent(&self.recent_store_path)?;
        self.recent_projects = list;
        self.recent_loaded = true;
        Ok(())
    }

    /// 先落盘成功再替换内存列表（与 `kerning` 同一纪律），失败时磁盘原表不动、内存也不漂移。
    fn persist_recent_list(&mut self, next: Vec<RecentProject>) -> Result<(), String> {
        save_recent(&self.recent_store_path, &next)?;
        self.recent_projects = next;
        self.recent_loaded = true;
        Ok(())
    }

    fn set_pm_notice(&mut self, msg: impl Into<String>, is_err: bool) {
        self.pm_notice = Some((msg.into(), is_err));
    }

    /// 把当前已打开/新建的项目记入最近列表（只从用户主动的界面入口调用；内部直接 `create_project_at` 不碰列表文件）。
    pub fn record_recent_current(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.project.as_ref().map(|p| p.root.clone()) else { return };
        if let Err(e) = self.ensure_recent_loaded() {
            self.set_status(e, true, cx);
            return;
        }
        match RecentProject::from_dir(&root) {
            Ok(item) => {
                let mut next = self.recent_projects.clone();
                upsert_recent(&mut next, item);
                if let Err(e) = self.persist_recent_list(next) {
                    self.set_status(e, true, cx);
                }
            }
            Err(e) => self.set_status(format!("记录最近项目失败：{e}"), true, cx),
        }
    }

    pub fn open_project_manager(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        self.persist_live_adjust(cx);
        self.show_new_project_modal = false;
        self.new_project_notice = None;
        self.pm_confirm_delete = false;
        self.pm_checked.clear();
        self.pm_notice = None;
        match load_recent(&self.recent_store_path) {
            Ok(mut list) => {
                // 顺手刷新磁盘上仍存在的项目的最新名称（不重写文件，纯展示最新值）
                for item in &mut list {
                    if let Ok(meta_p) = Project::open(&item.root) {
                        item.family_zh = meta_p.meta.family_zh;
                        item.family_en = meta_p.meta.family_en;
                    }
                }
                self.recent_projects = list;
                self.recent_loaded = true;
            }
            Err(e) => {
                self.recent_projects = Vec::new();
                self.recent_loaded = false;
                self.set_pm_notice(e, true);
            }
        }
        self.show_project_manager = true;
        cx.notify();
    }

    pub fn close_project_manager(&mut self, cx: &mut Context<Self>) {
        self.show_project_manager = false;
        self.pm_confirm_delete = false;
        self.pm_checked.clear();
        self.pm_notice = None;
        cx.notify();
    }

    pub fn toggle_pm_checked(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        if self.pm_checked.contains(&root) {
            self.pm_checked.remove(&root);
        } else {
            self.pm_checked.insert(root);
        }
        cx.notify();
    }

    pub fn toggle_pm_check_all(&mut self, cx: &mut Context<Self>) {
        if !self.recent_projects.is_empty() && self.pm_checked.len() >= self.recent_projects.len() {
            self.pm_checked.clear();
        } else {
            self.pm_checked = self.recent_projects.iter().map(|it| it.root.clone()).collect();
        }
        cx.notify();
    }

    /// 批量把一个或多个项目文件夹加入最近列表（供系统多选对话框回调与测试直接调用）。
    /// 返回 `(有效加入的项目数, 非项目文件夹跳过数)`；落盘失败时内存列表保持不变。
    pub fn add_project_folders(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) -> (usize, usize) {
        if paths.is_empty() {
            return (0, 0);
        }
        let mut next = match self.ensure_recent_loaded() {
            Ok(()) => self.recent_projects.clone(),
            Err(e) => {
                self.set_pm_notice(e, true);
                cx.notify();
                return (0, paths.len());
            }
        };
        let mut ok_count = 0usize;
        let mut skipped = 0usize;
        let mut added_roots = BTreeSet::new();
        for path in paths {
            match RecentProject::from_dir(&path) {
                Ok(item) => {
                    added_roots.insert(item.root.clone());
                    upsert_recent(&mut next, item);
                    ok_count += 1;
                }
                Err(_) => skipped += 1,
            }
        }
        if ok_count > 0 {
            if let Err(e) = self.persist_recent_list(next) {
                self.set_pm_notice(e, true);
                cx.notify();
                return (0, skipped);
            }
            for root in added_roots {
                self.pm_checked.insert(root);
            }
        }
        let msg = match (ok_count, skipped) {
            (0, _) => format!("所选文件夹里没有可用的字体项目（{skipped} 个已跳过），请选带有 project.json 的项目文件夹。"),
            (_, 0) => format!("已把 {ok_count} 个项目放进列表（已帮你勾选）。点列表里的项目名称就能打开。"),
            _ => format!("已加入 {ok_count} 个项目，另有 {skipped} 个不是字体项目的文件夹已自动跳过。"),
        };
        let is_err = ok_count == 0 && skipped > 0;
        self.set_pm_notice(msg, is_err);
        cx.notify();
        (ok_count, skipped)
    }

    pub fn pick_folders_for_manager(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        self.prompt_pick_paths(
            PathPromptOptions {
                files: false, directories: true, multiple: true,
                prompt: Some("选择一个或多个手写字体项目文件夹".into()),
            },
            |this, paths, cx| {
                this.add_project_folders(paths, cx);
            },
            cx,
        );
    }

    pub fn open_pm_entry(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        if self.busy { return; }
        match self.open_project_at(&root, cx) {
            Ok(()) => {
                self.record_recent_current(cx);
                self.close_project_manager(cx);
            }
            Err(e) => {
                self.set_pm_notice(format!("打开失败：{e}"), true);
                cx.notify();
            }
        }
    }

    pub fn remove_checked_recent(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.pm_checked.is_empty() { return; }
        if let Err(e) = self.ensure_recent_loaded() {
            self.set_pm_notice(e, true);
            cx.notify();
            return;
        }
        let count = self.pm_checked.len();
        let mut next = self.recent_projects.clone();
        remove_recent(&mut next, &self.pm_checked);
        match self.persist_recent_list(next) {
            Ok(()) => {
                self.pm_checked.clear();
                self.pm_confirm_delete = false;
                self.set_pm_notice(format!("已从列表移除 {count} 条记录，磁盘上的项目文件夹没有动。"), false);
            }
            Err(e) => self.set_pm_notice(e, true),
        }
        cx.notify();
    }

    /// 二次确认后彻底删除磁盘项目文件夹。当前正在编辑的项目自动跳过并保留在列表里。
    pub fn confirm_delete_checked(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.pm_checked.is_empty() {
            self.pm_confirm_delete = false;
            cx.notify();
            return;
        }
        let mut protect_owned: Vec<PathBuf> = vec![
            self.save_dir.clone(),
            crate::logic::default_projects_root(),
        ];
        if let Some(parent) = self.recent_store_path.parent() {
            protect_owned.push(parent.to_path_buf());
        }
        if let Some(doc) = dirs::document_dir() {
            protect_owned.push(doc);
        }
        let protect: Vec<&Path> = protect_owned.iter().map(|p| p.as_path()).collect();

        let cur_root = self.project.as_ref().map(|p| p.root.clone());
        let mut next = self.recent_projects.clone();
        let mut done_roots = BTreeSet::new();
        let mut deleted = 0usize;
        let mut skipped_current = 0usize;
        let mut errors: Vec<String> = Vec::new();

        for item in &self.recent_projects {
            if !self.pm_checked.contains(&item.root) {
                continue;
            }
            if let Some(cur) = &cur_root {
                if same_dir(&item.root, cur) {
                    skipped_current += 1;
                    continue;
                }
            }
            match remove_project_folder(&item.root, &protect) {
                Ok(()) => {
                    deleted += 1;
                    done_roots.insert(item.root.clone());
                }
                Err(e) => errors.push(format!("{}：{e}", item.family_zh)),
            }
        }

        if deleted > 0 {
            remove_recent(&mut next, &done_roots);
            if let Err(e) = save_recent(&self.recent_store_path, &next) {
                // 文件夹已删，但列表落盘失败：把失效记录从内存清掉以便界面立即一致，并把落盘错误明确告知用户。
                self.recent_projects = next;
                errors.push(e);
            } else {
                self.recent_projects = next;
            }
            self.pm_checked.retain(|k| !done_roots.contains(k));
        }

        self.pm_confirm_delete = false;
        let mut parts = Vec::new();
        if deleted > 0 {
            parts.push(format!("已永久删除 {deleted} 个项目文件夹"));
        }
        if skipped_current > 0 {
            parts.push(format!("当前正在编辑的 {skipped_current} 个项目已跳过（先打开别的项目再删它）"));
        }
        if !errors.is_empty() {
            parts.push(format!("未成功 {} 项：{}", errors.len(), errors.join("；")));
        }
        if parts.is_empty() {
            parts.push("没有可删除的项目文件夹。".into());
        }
        let is_err = !errors.is_empty();
        self.set_pm_notice(parts.join("。"), is_err);
        cx.notify();
    }

    pub fn create_project_from_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy { return; }
        self.create_project(window, cx);
        if self.show_new_project_modal {
            // `create_project` 失败时只改了全局 status；模态框还开着说明没建成，把原因放进模态框内。
            if let Some((msg, is_err)) = self.status.clone() {
                self.new_project_notice = Some(if is_err { msg } else { format!("新建未完成：{msg}") });
            }
        } else {
            self.new_project_notice = None;
            self.record_recent_current(cx);
        }
        cx.notify();
    }

    pub(crate) fn render_new_project_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.show_new_project_modal {
            return None;
        }
        let zh = self.name_zh.read(cx).value().to_string();
        let en = self.name_en.read(cx).value().to_string();
        let raw_name = if zh.trim().is_empty() { en.as_str() } else { zh.as_str() };
        let preview_dir = unique_project_dir(&self.save_dir, raw_name).display().to_string();

        let mut card = div()
            .w(px(640.)).bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p(px(24.))
            .flex().flex_col().gap_3()
            .child(page_title("新建项目"))
            .child(muted_text("把想写的字印成练习纸，写完扫描回来就能生成你的字体。全程本地离线，不上传任何数据。"));

        if self.project.is_some() {
            card = card.child(muted_text("当前打开的项目已保存在磁盘上，新建不会改动它。"));
        }
        if let Some(err) = &self.new_project_notice {
            card = card.child(
                div().bg(rgb(0xFBECEA)).rounded(px(4.)).px_3().py_2()
                    .text_size(px(12.)).text_color(rgb(CINNABAR)).child(err.clone()),
            );
        }

        card = card
            .child(body_text("中文名称").font_weight(FontWeight::MEDIUM))
            .child(Input::new(&self.name_zh).id("input-name-zh"))
            .child(body_text("英文或拼音名称（安装到电脑后显示）").font_weight(FontWeight::MEDIUM))
            .child(Input::new(&self.name_en).id("input-name-en"))
            .child(body_text("保存位置").font_weight(FontWeight::MEDIUM))
            .child(
                div().flex().items_center().gap_3()
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(muted_text(preview_dir)))
                    .child(compact_btn("btn-pick-save-dir", "更改位置", self.busy).flex_none()
                        .on_click(cx.listener(|this, _, _, cx| this.pick_project_save_dir(cx)))),
            )
            .child(muted_text("建好后在「印字帖」打字或用快捷加字挑第一批字（自动跳过已写过的字），之后分级补字。"))
            .child(div().h(px(1.)).bg(rgb(RULE)).my_1())
            .child(
                div().flex().items_center().flex_wrap().gap_2()
                    .child(primary_btn("btn-create-small", "新建项目", self.busy).flex_none()
                        .on_click(cx.listener(|this, _, window, cx| this.create_project_from_modal(window, cx))))
                    .child(compact_btn("btn-cancel-new-project", "取消", self.busy).flex_none()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_new_project_modal = false;
                            this.new_project_notice = None;
                            cx.notify();
                        })))
                    .child(compact_btn("btn-open-tgh-name", "查看官方规范字表", false).flex_none()
                        .on_click(|_, _, cx| cx.open_url(TGH_OFFICIAL_URL))),
            );

        Some(crate::overlay_center(card.into_any_element()))
    }

    pub(crate) fn render_project_manager_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.show_project_manager {
            return None;
        }
        if self.pm_confirm_delete {
            return Some(self.render_pm_delete_confirm(cx));
        }

        let cur_root = self.project.as_ref().map(|p| p.root.clone());
        let mut list = div()
            .id("pm-list")
            .w_full().h(px(316.))
            .overflow_y_scroll().track_scroll(&self.pm_list_scroll).vertical_scrollbar(&self.pm_list_scroll)
            .pr(px(12.)).flex().flex_col();

        if self.recent_projects.is_empty() {
            list = list.child(
                div().py_8().px_4().flex().flex_col().gap_2()
                    .child(body_text("列表里还没有项目。"))
                    .child(muted_text("点上方「选择文件夹添加（可多选）」把已有的项目文件夹放进来（可以一次框选好几个文件夹），下次打开软件就能直接点名字打开。没有项目时也可以点右上角「新建项目」先建一个。")),
            );
        } else {
            for (idx, item) in self.recent_projects.iter().enumerate() {
                let root = item.root.clone();
                let root_for_open = root.clone();
                let checked = self.pm_checked.contains(&root);
                let exists_ok = root.join("project.json").is_file();
                let is_current = cur_root.as_ref().is_some_and(|cur| same_dir(&root, cur));

                let (badge_text, badge_color) = if !exists_ok {
                    ("文件夹不存在", CINNABAR)
                } else if is_current {
                    ("当前打开", PINE)
                } else {
                    ("", MUTED)
                };

                // 单行横向内容放进 Button，避免多行子视图被 Button 单行内容区裁切（同 prompt_font_ui.rs 行写法）
                let inner = div()
                    .w_full().h(px(44.)).flex().items_center().justify_between().gap_3()
                    .child(
                        div().flex_1().min_w(px(0.)).flex().items_center().gap_3()
                            .child(
                                div().flex_none().max_w(px(240.)).overflow_hidden().whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(if is_current { PINE } else { INK }))
                                    .child(item.family_zh.clone()),
                            )
                            .child(
                                div().flex_1().min_w(px(0.)).whitespace_nowrap().text_ellipsis_middle()
                                    .text_size(px(12.)).text_color(rgb(MUTED))
                                    .child(root.display().to_string()),
                            ),
                    )
                    .when(!badge_text.is_empty(), |d| {
                        d.child(div().flex_none().text_size(px(12.)).text_color(rgb(badge_color)).child(badge_text))
                    });

                let open_btn = Button::new(SharedString::from(format!("pm-open-{idx}")))
                    .text()
                    .w_full()
                    .accessibility_label(format!("打开项目 {}", item.family_zh))
                    .child(inner)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_pm_entry(root_for_open.clone(), cx);
                    }));

                list = list.child(
                    div()
                        .w_full().flex().items_center().gap_3().py(px(6.))
                        .border_b_1().border_color(rgb(RULE))
                        .child(checked_btn(format!("pm-check-{idx}"), checked)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_pm_checked(root.clone(), cx);
                            })))
                        .child(div().flex_1().min_w(px(0.)).child(open_btn)),
                );
            }
        }

        let none_checked = self.pm_checked.is_empty() || self.busy;
        let all_checked = !self.recent_projects.is_empty() && self.pm_checked.len() >= self.recent_projects.len();
        let card = div()
            .w(px(760.)).bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md()
            .flex().flex_col()
            .child(
                div().px(px(20.)).pt(px(18.)).pb(px(14.)).border_b_1().border_color(rgb(RULE))
                    .flex().items_center().justify_between().gap_3()
                    .child(
                        div().flex().flex_col().gap_1()
                            .child(page_title("打开项目"))
                            .child(muted_text("点项目名称在当前窗口打开（会先自动保存当前修改）；勾选左边小方框可以一次选多个批量处理。")),
                    )
                    .child(compact_btn("btn-pm-top-close", "关闭", false).flex_none()
                        .on_click(cx.listener(|this, _, _, cx| this.close_project_manager(cx)))),
            )
            .child(
                div().px(px(20.)).py(px(12.)).border_b_1().border_color(rgb(RULE))
                    .flex().items_center().justify_between().gap_3()
                    .child(compact_btn("btn-pm-pick-folders", "选择文件夹添加（可多选）", self.busy).flex_none()
                        .on_click(cx.listener(|this, _, _, cx| this.pick_folders_for_manager(cx))))
                    .child(compact_btn("btn-pm-check-all", if all_checked { "取消全选" } else { "全选" }, self.recent_projects.is_empty()).flex_none()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_pm_check_all(cx)))),
            )
            .when(self.pm_notice.is_some(), |d| {
                let (msg, is_err) = self.pm_notice.clone().unwrap_or_default();
                d.child(
                    div().mx(px(20.)).mt(px(10.)).bg(rgb(if is_err { 0xFBECEA } else { SOFT_PINE_BG })).rounded(px(4.))
                        .px_3().py_2().text_size(px(12.)).text_color(rgb(if is_err { CINNABAR } else { INK }))
                        .child(msg),
                )
            })
            .child(div().px(px(20.)).py(px(8.)).child(list))
            .child(
                div().px(px(20.)).py(px(12.)).border_t_1().border_color(rgb(RULE))
                    .flex().items_center().justify_between().gap_3()
                    .child(muted_text(format!("共 {} 个项目，已勾选 {} 个", self.recent_projects.len(), self.pm_checked.len())))
                    .child(
                        div().flex().items_center().flex_wrap().gap_2()
                            .child(compact_btn("btn-pm-remove-selected", "移除记录", none_checked).flex_none()
                                .on_click(cx.listener(|this, _, _, cx| this.remove_checked_recent(cx))))
                            // 朱砂警示色只在可点击时上色：禁用时保持灰色，避免看着像还能点的红按钮
                            .child(compact_btn("btn-pm-delete-folders", "删除文件夹…", none_checked).flex_none()
                                .when(!none_checked, |b| b.text_color(rgb(CINNABAR)).border_color(rgb(CINNABAR)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !this.pm_checked.is_empty() {
                                        this.pm_confirm_delete = true;
                                        cx.notify();
                                    }
                                })))
                            .child(compact_btn("btn-pm-close", "完成", false).flex_none()
                                .on_click(cx.listener(|this, _, _, cx| this.close_project_manager(cx)))),
                    ),
            );

        Some(crate::overlay_center(card.into_any_element()))
    }

    fn render_pm_delete_confirm(&self, cx: &mut Context<Self>) -> AnyElement {
        let cur_root = self.project.as_ref().map(|p| p.root.clone());
        let targets: Vec<&RecentProject> = self.recent_projects.iter()
            .filter(|it| self.pm_checked.contains(&it.root))
            .collect();
        let skip_count = targets.iter().filter(|it| cur_root.as_ref().is_some_and(|cur| same_dir(&it.root, cur))).count();
        let delete_count = targets.len() - skip_count;

        let mut list = div()
            .id("pm-delete-list")
            .w_full().h(px(180.))
            .overflow_y_scroll().track_scroll(&self.pm_delete_scroll).vertical_scrollbar(&self.pm_delete_scroll)
            .pr(px(12.)).flex().flex_col();
        for item in &targets {
            let is_cur = cur_root.as_ref().is_some_and(|cur| same_dir(&item.root, cur));
            list = list.child(
                div().py(px(6.)).border_b_1().border_color(rgb(RULE))
                    .flex().flex_col().gap_1()
                    .child(
                        div().flex().items_center().gap_2()
                            .child(body_text(item.family_zh.clone()))
                            .when(is_cur, |d| d.child(div().text_size(px(12.)).text_color(rgb(MUTED)).child("（当前正在编辑，自动跳过）"))),
                    )
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(item.root.display().to_string())),
            );
        }

        let confirm_disabled = delete_count == 0 || self.busy;
        let card = div()
            .w(px(680.)).bg(rgb(SHEET)).border_1().border_color(rgb(RULE)).rounded_md().p(px(24.))
            .flex().flex_col().gap_3()
            .child(page_title("确认删除文件夹"))
            .child(
                div().bg(rgb(0xFBECEA)).rounded(px(4.)).px_3().py_2()
                    .text_size(px(13.)).text_color(rgb(CINNABAR))
                    .child("下面勾选的文件夹会被从电脑里永久删除，里面的手写笔迹和设置都无法恢复。只是想从列表里拿掉、保留文件以后再用，请点「返回」改用「移除记录」。"),
            )
            .child(muted_text(format!("本次将永久删除 {delete_count} 个文件夹{}", if skip_count > 0 { format!("；其中 {skip_count} 个是当前正在编辑的项目，会自动跳过") } else { String::new() })))
            .child(list)
            .child(
                div().flex().items_center().flex_wrap().gap_2().pt_2()
                    .child(primary_btn("btn-pm-back", "返回", false).flex_none()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pm_confirm_delete = false;
                            cx.notify();
                        })))
                    .child(compact_btn("btn-pm-confirm-delete", format!("永久删除 {delete_count} 个文件夹"), confirm_disabled).flex_none()
                        .when(!confirm_disabled, |b| b.text_color(rgb(CINNABAR)).border_color(rgb(CINNABAR)))
                        .on_click(cx.listener(|this, _, _, cx| this.confirm_delete_checked(cx)))),
            );
        crate::overlay_center(card.into_any_element())
    }
}
