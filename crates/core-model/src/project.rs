use crate::storage::{atomic_write, atomic_write_json, read_json};

// 进程内 glyphs.json 写锁：把「读 JSON -> 改内存 -> 原子落盘」整段串行化，
// 防止后台合并入库与主线程滑块/切候选并发读改写同一旧快照导致整批新候选被覆盖丢失。
static GLYPHS_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn glyphs_write_lock() -> std::sync::MutexGuard<'static, ()> {
    GLYPHS_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
use crate::timefmt::now_stamp;
use crate::types::{
    Candidate, ConflictPolicy, GlyphEntry, ProjectMeta, TemplateMap, codepoint_key,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub meta: ProjectMeta,
}

/// 一个待入库的单字结果（矢量化后的 SVG 已生成）。
pub struct ImportItem {
    pub ch: char,
    pub svg: String,
    pub source_pdf_sha256: String,
    pub page_id: String,
    pub preset_id: String,
    /// 新字的默认字宽（如全角 1000 / 空格 500 / 半角动态宽度）。
    pub default_advance: u16,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MergeStats {
    pub added_new: usize,
    pub added_candidate: usize,
    pub overwritten: usize,
    pub skipped: usize,
    pub total_chars_written: usize,
}

impl Project {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, String> {
        let root = root.as_ref().to_path_buf();
        let meta: ProjectMeta = read_json(&root.join("project.json"))?;
        Ok(Self { root, meta })
    }

    pub fn create(
        root: impl AsRef<Path>,
        family_zh: impl Into<String>,
        family_en: impl Into<String>,
        ps_name: impl Into<String>,
    ) -> Result<Self, String> {
        let root = root.as_ref().to_path_buf();
        if root.join("project.json").exists() {
            return Err(format!("目录下已存在项目文件：{}", root.display()));
        }
        fs::create_dir_all(root.join("templates")).map_err(|e| e.to_string())?;
        fs::create_dir_all(root.join("glyphs")).map_err(|e| e.to_string())?;
        let family_zh = family_zh.into();
        let family_en = family_en.into();
        let ps_raw = ps_name.into();
        let ps_name = sanitize_ps_name(if ps_raw.trim().is_empty() { &family_en } else { &ps_raw });
        let family_en = if family_en.trim().is_empty() { ps_name.clone() } else { family_en };
        let family_zh = if family_zh.trim().is_empty() { family_en.clone() } else { family_zh };
        let (_, now_iso) = now_stamp();
        let meta = ProjectMeta {
            family_en,
            family_zh,
            ps_name,
            project_id: Uuid::new_v4().simple().to_string(),
            units_per_em: 1000,
            ascender: 850,
            descender: -200,
            created_at: now_iso,
            prompt_font_path: None,
            prompt_font_index: 0,
            prompt_font_label: None,
        };
        atomic_write_json(&root.join("project.json"), &meta).map_err(|e| e.to_string())?;
        atomic_write_json(&root.join("glyphs.json"), &crate::types::GlyphsIndex::new()).map_err(|e| e.to_string())?;
        atomic_write_json(&root.join("templates/template_map.json"), &TemplateMap::new()).map_err(|e| e.to_string())?;
        Ok(Self { root, meta })
    }

    pub fn save_meta(&self) -> Result<(), String> {
        atomic_write_json(&self.root.join("project.json"), &self.meta).map_err(|e| e.to_string())
    }

    /// 读取项目的 Kerning 微调表：老项目主文件与备份都不存在时返回默认空表；
    /// 主文件缺失或损坏但 .bak 存在时自动回退 .bak（read_json 内置）；两者都损坏时返回 Err，绝不静默返回空表覆写备份。
    pub fn load_kerning(&self) -> Result<crate::KerningData, String> {
        let main_p = self.root.join("kerning.json");
        let bak_p = self.root.join("kerning.json.bak");
        if !main_p.exists() && !bak_p.exists() {
            return Ok(crate::KerningData::default());
        }
        read_json(&main_p)
    }

    /// 原子保存 Kerning 微调表（走项目统一的 .tmp -> .bak -> rename 流程）。
    pub fn save_kerning(&self, data: &crate::KerningData) -> Result<(), String> {
        atomic_write_json(&self.root.join("kerning.json"), data).map_err(|e| e.to_string())
    }

    pub fn load_template_map(&self) -> Result<TemplateMap, String> {
        read_json(&self.root.join("templates/template_map.json"))
    }

    /// 只追加新页：若任一 page_id 已存在且内容不同则整体拒绝；完全相同则幂等跳过。
    /// 返回实际新追加的 page_id 列表。
    pub fn append_template_pages(
        &self,
        entries: Vec<(String, crate::types::TemplateEntry)>,
    ) -> Result<Vec<String>, String> {
        let mut map = self.load_template_map()?;
        for (id, entry) in &entries {
            if let Some(old) = map.get(id) {
                if old != entry {
                    return Err(format!("page_id {id} 已存在且内容不同，拒绝覆盖已打印字帖映射"));
                }
            }
        }
        let mut added = Vec::new();
        for (id, entry) in entries {
            if !map.contains_key(&id) {
                map.insert(id.clone(), entry);
                added.push(id);
            }
        }
        if !added.is_empty() {
            atomic_write_json(&self.root.join("templates/template_map.json"), &map).map_err(|e| e.to_string())?;
        }
        Ok(added)
    }

    pub fn load_glyphs(&self) -> Result<BTreeMap<String, GlyphEntry>, String> {
        read_json(&self.root.join("glyphs.json"))
    }

    pub fn save_glyphs(&self, glyphs: &BTreeMap<String, GlyphEntry>) -> Result<(), String> {
        atomic_write_json(&self.root.join("glyphs.json"), glyphs).map_err(|e| e.to_string())
    }

    /// 增量合并一批矢量化结果。只有本次涉及的码点文件和 `glyphs.json` 会被更新。
    pub fn merge_glyphs(
        &self,
        items: Vec<ImportItem>,
        policy: ConflictPolicy,
    ) -> Result<MergeStats, String> {
        let _guard = glyphs_write_lock();
        let mut glyphs = self.load_glyphs()?;
        let mut stats = MergeStats::default();
        // 收集被替换后不再被引用的旧 SVG，确认 JSON 写盘成功后再清理。
        let mut orphan_svgs: BTreeSet<String> = BTreeSet::new();

        for item in items {
            let key = codepoint_key(item.ch);
            let now_iso = now_stamp().1;
            let cand_id = Uuid::new_v4().simple().to_string()[..8].to_string();
            let rel_svg = format!("glyphs/{key}/{cand_id}.svg");
            let cand = Candidate {
                id: cand_id,
                svg_path: rel_svg.clone(),
                source_pdf_sha256: item.source_pdf_sha256.clone(),
                page_id: item.page_id.clone(),
                preset_id: item.preset_id.clone(),
                imported_at: now_iso,
            };

            if let Some(existing) = glyphs.get_mut(&key) {
                // 幂等：同源文件同一页同一字已存在候选（或刚覆盖过）则跳过。
                let duplicate = existing.candidates.iter().any(|c| {
                    c.source_pdf_sha256 == item.source_pdf_sha256 && c.page_id == item.page_id
                });
                if duplicate {
                    stats.skipped += 1;
                    continue;
                }
                match policy {
                    ConflictPolicy::Skip => {
                        stats.skipped += 1;
                        continue;
                    }
                    ConflictPolicy::Overwrite => {
                        for old in existing.candidates.drain(..) {
                            orphan_svgs.insert(old.svg_path);
                        }
                        atomic_write(&self.root.join(&rel_svg), item.svg.as_bytes()).map_err(|e| e.to_string())?;
                        let cid = cand.id.clone();
                        existing.candidates.push(cand);
                        existing.active_id = cid;
                        // 覆盖时保留用户调好的位置/比例微调；若此前字宽是默认经验值则更新默认字宽。
                        stats.overwritten += 1;
                    }
                    ConflictPolicy::KeepAsCandidate => {
                        // 若该项目此前只有占位/空候选则直接激活，否则不改动当前选用。
                        let was_empty = existing.candidates.is_empty();
                        atomic_write(&self.root.join(&rel_svg), item.svg.as_bytes()).map_err(|e| e.to_string())?;
                        let cid = cand.id.clone();
                        existing.candidates.push(cand);
                        if was_empty {
                            existing.active_id = cid;
                        }
                        stats.added_candidate += 1;
                    }
                }
                continue;
            }

            // 新码点首次出现：连同 U+0020 这类无轮廓字符的显式条目可不走这里（见 ensure_space_glyph）。
            let mut cands = Vec::new();
            if !item.svg.is_empty() {
                atomic_write(&self.root.join(&rel_svg), item.svg.as_bytes()).map_err(|e| e.to_string())?;
                cands.push(cand);
            }
            glyphs.insert(
                key,
                GlyphEntry {
                    active_id: cand_id_or_none(cands.first()),
                    candidates: cands,
                    advance_width: item.default_advance,
                    offset_x: 0,
                    offset_y: 0,
                    scale: 1.0,
                },
            );
            stats.added_new += 1;
        }

        self.save_glyphs(&glyphs)?;

        // 只清理本次替换且不再被任何条目引用的旧 SVG 文件（精准清理自己的孤儿文件）。
        let referenced: BTreeSet<&str> = glyphs
            .values()
            .flat_map(|g| g.candidates.iter().map(|c| c.svg_path.as_str()))
            .collect();
        for rel in orphan_svgs {
            if !referenced.contains(rel.as_str()) {
                let _ = fs::remove_file(self.root.join(rel));
            }
        }
        stats.total_chars_written = stats.added_new + stats.added_candidate + stats.overwritten;
        Ok(stats)
    }

    /// 确保空格等无轮廓字在 `glyphs.json` 中显式登记字宽（空格不需写 SVG）。
    pub fn ensure_space_glyph(&self, advance: u16) -> Result<(), String> {
        let _guard = glyphs_write_lock();
        let mut glyphs = self.load_glyphs()?;
        let entry = glyphs.entry(codepoint_key(' ')).or_insert_with(|| GlyphEntry {
            active_id: String::new(),
            candidates: Vec::new(),
            advance_width: advance,
            offset_x: 0,
            offset_y: 0,
            scale: 1.0,
        });
        if entry.candidates.is_empty() {
            entry.advance_width = advance;
        }
        self.save_glyphs(&glyphs)
    }

    /// 在切换选用候选时保留用户的位置、比例、字宽微调。
    pub fn set_active_candidate(&self, ch: char, candidate_id: &str) -> Result<bool, String> {
        let _guard = glyphs_write_lock();
        let mut glyphs = self.load_glyphs()?;
        let Some(entry) = glyphs.get_mut(&codepoint_key(ch)) else { return Ok(false) };
        if !entry.candidates.iter().any(|c| c.id == candidate_id) {
            return Ok(false);
        }
        entry.active_id = candidate_id.to_string();
        self.save_glyphs(&glyphs)?;
        Ok(true)
    }

    pub fn update_adjustment(
        &self,
        ch: char,
        advance: Option<u16>,
        offset_x: Option<i16>,
        offset_y: Option<i16>,
        scale: Option<f32>,
    ) -> Result<bool, String> {
        let _guard = glyphs_write_lock();
        let mut glyphs = self.load_glyphs()?;
        let Some(entry) = glyphs.get_mut(&codepoint_key(ch)) else { return Ok(false) };
        if let Some(v) = advance { entry.advance_width = v.clamp(50, 3000); }
        if let Some(v) = offset_x { entry.offset_x = v.clamp(-2000, 2000); }
        if let Some(v) = offset_y { entry.offset_y = v.clamp(-2000, 2000); }
        if let Some(v) = scale { entry.scale = (v.clamp(0.2, 3.0) * 1000.0).round() / 1000.0; }
        self.save_glyphs(&glyphs)?;
        Ok(true)
    }
}

fn cand_id_or_none(first: Option<&Candidate>) -> String {
    first.map(|c| c.id.clone()).unwrap_or_default()
}

/// PostScript 名称只允许 ASCII 字母数字与连字符，长度 <= 63，且不含空格。
pub fn sanitize_ps_name(raw: &str) -> String {
    let mut s: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    while s.starts_with('-') { s.remove(0); }
    if s.is_empty() { s = "HandwritingFont".to_string(); }
    s.truncate(60);
    format!("{s}-Regular")
}
