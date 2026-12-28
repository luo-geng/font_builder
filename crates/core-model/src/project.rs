use crate::storage::{atomic_write, atomic_write_json, read_json};

// 进程内 glyphs.json 写锁：把「读 JSON -> 改内存 -> 原子落盘」整段串行化，
// 防止后台合并入库与主线程滑块/切候选并发读改写同一旧快照导致整批新候选被覆盖丢失。
static GLYPHS_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn glyphs_write_lock() -> std::sync::MutexGuard<'static, ()> {
    GLYPHS_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

// template_map.json 同样可能在后台生成字帖时被并发「读-改-写」，用独立的 Monitor 锁串行化（不与 glyphs 锁嵌套，避免锁顺序耦合）
static TEMPLATE_MAP_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// 项目目录内固定文件名/相对路径的唯一来源：保证 open/load/save 各处读写的是同一个文件
const PROJECT_META_FILE: &str = "project.json";
const GLYPHS_FILE: &str = "glyphs.json";
const KERNING_FILE: &str = "kerning.json";
const TEMPLATE_MAP_FILE: &str = "templates/template_map.json";
use crate::timefmt::now_stamp;
use crate::types::{
    Candidate, ConflictPolicy, GlyphAdjustUpdate, GlyphEntry, ProjectMeta, TemplateMap, codepoint_key,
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
        let meta: ProjectMeta = read_json(&root.join(PROJECT_META_FILE))?;
        Ok(Self { root, meta })
    }

    pub fn create(
        root: impl AsRef<Path>,
        family_zh: impl Into<String>,
        family_en: impl Into<String>,
        ps_name: impl Into<String>,
    ) -> Result<Self, String> {
        let root = root.as_ref().to_path_buf();
        if root.join(PROJECT_META_FILE).exists() {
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
            adjust_center_model: true,
        };
        atomic_write_json(&root.join(PROJECT_META_FILE), &meta).map_err(|e| e.to_string())?;
        atomic_write_json(&root.join(GLYPHS_FILE), &BTreeMap::<String, GlyphEntry>::new()).map_err(|e| e.to_string())?;
        atomic_write_json(&root.join(TEMPLATE_MAP_FILE), &TemplateMap::new()).map_err(|e| e.to_string())?;
        Ok(Self { root, meta })
    }

    pub fn save_meta(&self) -> Result<(), String> {
        atomic_write_json(&self.root.join(PROJECT_META_FILE), &self.meta).map_err(|e| e.to_string())
    }

    /// 修改项目的中英文名称：先在克隆体上改好并原子写 `project.json`，成功才返回新的 `Project`（失败时磁盘与内存原对象都不变）。
    /// 规则与 `Project::create` 一致：两边至少填一个、单边为空用另一边补齐，`ps_name` 由新英文名清洗生成（不叠加 `-Regular`）。
    /// 刻意**不改 `project_id`**：已印字帖 QR 里的 `proj8` 与 `template_map.json` 都绑 `project_id`，改名后历史字帖照常能收。
    pub fn update_names(&self, family_zh: &str, family_en: &str) -> Result<Self, String> {
        let zh = family_zh.trim();
        let en = family_en.trim();
        if zh.is_empty() && en.is_empty() {
            return Err("中文名称和英文名称至少填一个。".into());
        }
        let family_en = if en.is_empty() { zh.to_string() } else { en.to_string() };
        let family_zh = if zh.is_empty() { family_en.clone() } else { zh.to_string() };
        let ps_name = sanitize_ps_name(&family_en);

        let mut next = self.clone();
        next.meta.family_zh = family_zh;
        next.meta.family_en = family_en;
        next.meta.ps_name = ps_name;
        next.save_meta()?;
        Ok(next)
    }

    /// 读取项目的 Kerning 微调表：老项目主文件与备份都不存在时返回默认空表；
    /// 主文件缺失或损坏但 .bak 存在时自动回退 .bak（read_json 内置）；两者都损坏时返回 Err，绝不静默返回空表覆写备份。
    pub fn load_kerning(&self) -> Result<crate::KerningData, String> {
        let main_p = self.root.join(KERNING_FILE);
        let bak_p = self.root.join(format!("{KERNING_FILE}.bak"));
        if !main_p.exists() && !bak_p.exists() {
            return Ok(crate::KerningData::default());
        }
        read_json(&main_p)
    }

    /// 原子保存 Kerning 微调表（走项目统一的 .tmp -> .bak -> rename 流程）。
    pub fn save_kerning(&self, data: &crate::KerningData) -> Result<(), String> {
        atomic_write_json(&self.root.join(KERNING_FILE), data).map_err(|e| e.to_string())
    }

    pub fn load_template_map(&self) -> Result<TemplateMap, String> {
        read_json(&self.root.join(TEMPLATE_MAP_FILE))
    }

    /// 只追加新页：若任一 page_id 已存在且内容不同则整体拒绝；完全相同则幂等跳过。
    /// 返回实际新追加的 page_id 列表。
    pub fn append_template_pages(
        &self,
        entries: Vec<(String, crate::types::TemplateEntry)>,
    ) -> Result<Vec<String>, String> {
        let _guard = TEMPLATE_MAP_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
            atomic_write_json(&self.root.join(TEMPLATE_MAP_FILE), &map).map_err(|e| e.to_string())?;
        }
        Ok(added)
    }

    pub fn load_glyphs(&self) -> Result<BTreeMap<String, GlyphEntry>, String> {
        read_json(&self.root.join(GLYPHS_FILE))
    }

    pub fn save_glyphs(&self, glyphs: &BTreeMap<String, GlyphEntry>) -> Result<(), String> {
        atomic_write_json(&self.root.join(GLYPHS_FILE), glyphs).map_err(|e| e.to_string())
    }

    /// 增量合并一批矢量化结果。只有本次涉及的码点文件和 `glyphs.json` 会被更新。
    pub fn merge_glyphs(
        &self,
        items: Vec<ImportItem>,
        policy: ConflictPolicy,
    ) -> Result<MergeStats, String> {
        let _guard = glyphs_write_lock();
        let mut glyphs = self.load_glyphs()?;
        let (mut stats, orphan_svgs) = self.merge_batch_into_map(&mut glyphs, items, policy)?;
        self.save_glyphs(&glyphs)?;

        // 只清理本次替换且不再被任何条目引用的旧 SVG 文件：必须在 glyphs.json 写盘成功后再删（精准清理自己的孤儿文件）。
        if !orphan_svgs.is_empty() {
            let referenced: BTreeSet<&str> = glyphs
                .values()
                .flat_map(|g| g.candidates.iter().map(|c| c.svg_path.as_str()))
                .collect();
            for rel in orphan_svgs {
                if !referenced.contains(rel.as_str()) {
                    let _ = fs::remove_file(self.root.join(rel));
                }
            }
        }
        stats.total_chars_written = stats.added_new + stats.added_candidate + stats.overwritten;
        Ok(stats)
    }

    /// 在持锁状态把一批导入项合并进内存表（并写入新增 SVG 文件），返回统计与被替换的旧 SVG 相对路径。
    fn merge_batch_into_map(
        &self,
        glyphs: &mut BTreeMap<String, GlyphEntry>,
        items: Vec<ImportItem>,
        policy: ConflictPolicy,
    ) -> Result<(MergeStats, BTreeSet<String>), String> {
        let mut stats = MergeStats::default();
        let mut orphan_svgs: BTreeSet<String> = BTreeSet::new();

        // 同一次合并入库共用一个时间戳：既让界面「按时间批次」看到完整的一批，
        // 也避免大批量逐字写 SVG 跨过整秒被拆成多个碎批次。
        let imported_at = now_stamp().1;
        for item in items {
            let key = codepoint_key(item.ch);
            if let Some(existing) = glyphs.get(&key) {
                // 幂等：同源文件同一页同一字已存在候选则跳过；Skip 策略遇已有字也跳过。先判跳再建 UUID 避免白构造。
                let duplicate = existing.candidates.iter().any(|c| {
                    c.source_pdf_sha256 == item.source_pdf_sha256 && c.page_id == item.page_id
                });
                if duplicate || policy == ConflictPolicy::Skip {
                    stats.skipped += 1;
                    continue;
                }
            }

            let cand_id = Uuid::new_v4().simple().to_string()[..8].to_string();
            let rel_svg = format!("glyphs/{key}/{cand_id}.svg");
            let cand = Candidate {
                id: cand_id,
                svg_path: rel_svg.clone(),
                source_pdf_sha256: item.source_pdf_sha256.clone(),
                page_id: item.page_id.clone(),
                preset_id: item.preset_id.clone(),
                imported_at: imported_at.clone(),
            };

            if let Some(existing) = glyphs.get_mut(&key) {
                if policy == ConflictPolicy::Overwrite {
                    for old in existing.candidates.drain(..) {
                        orphan_svgs.insert(old.svg_path);
                    }
                }
                let activate = policy == ConflictPolicy::Overwrite || existing.candidates.is_empty();
                atomic_write(&self.root.join(&rel_svg), item.svg.as_bytes()).map_err(|e| e.to_string())?;
                let cid = cand.id.clone();
                existing.candidates.push(cand);
                if activate { existing.active_id = cid; }
                if policy == ConflictPolicy::Overwrite {
                    // 覆盖时保留用户调好的位置/比例微调与字宽。
                    stats.overwritten += 1;
                } else {
                    stats.added_candidate += 1;
                }
                continue;
            }

            // 新码点首次出现：无轮廓占位条目（若 svg 为空）不写 SVG 文件。
            let (active_id, candidates) = if item.svg.is_empty() {
                (String::new(), Vec::new())
            } else {
                atomic_write(&self.root.join(&rel_svg), item.svg.as_bytes()).map_err(|e| e.to_string())?;
                (cand.id.clone(), vec![cand])
            };
            glyphs.insert(
                key,
                GlyphEntry {
                    active_id,
                    candidates,
                    advance_width: item.default_advance,
                    offset_x: 0,
                    offset_y: 0,
                    scale: 1.0,
                    locked: false,
                },
            );
            stats.added_new += 1;
        }
        Ok((stats, orphan_svgs))
    }

    /// 确保空格等无轮廓字在 `glyphs.json` 中显式登记字宽（空格不需写 SVG）。
    pub fn ensure_space_glyph(&self, advance: u16) -> Result<(), String> {
        let _guard = glyphs_write_lock();
        let mut glyphs = self.load_glyphs()?;
        let key = codepoint_key(' ');
        let mut changed = !glyphs.contains_key(&key);
        let entry = glyphs.entry(key).or_insert_with(|| GlyphEntry {
            active_id: String::new(),
            candidates: Vec::new(),
            advance_width: advance,
            offset_x: 0,
            offset_y: 0,
            scale: 1.0,
            locked: false,
        });
        if entry.candidates.is_empty() && entry.advance_width != advance {
            entry.advance_width = advance;
            changed = true;
        }
        // 数值与条目本就已就绪时不重复整表落盘（多 PDF 连续导入会反复调这里）。
        if changed { self.save_glyphs(&glyphs) } else { Ok(()) }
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

    /// 批量更新字符级共享微调参数：一次持锁读表、批量改内存、一次原子写盘，
    /// 避免多选/整批调整时对每个字各做一次整表读改写（既慢又会多次刷 `.bak`）。
    /// **锁定硬保护**：已 `locked` 的条目若本次未显式要求 `locked = Some(false)` 解锁，整项跳过并计入返回的跳过数。
    /// 返回 `(实际更新的条目数, 因锁定跳过的条目数)`；不存在的码点直接忽略。
    pub fn update_adjustments_batch(&self, updates: &[(char, GlyphAdjustUpdate)]) -> Result<(usize, usize), String> {
        if updates.is_empty() { return Ok((0, 0)); }
        let _guard = glyphs_write_lock();
        let mut glyphs = self.load_glyphs()?;
        let mut changed = 0usize;
        let mut skipped_locked = 0usize;
        for (ch, update) in updates {
            if let Some(entry) = glyphs.get_mut(&codepoint_key(*ch)) {
                if entry.locked && update.locked != Some(false) {
                    skipped_locked += 1;
                    continue;
                }
                update.apply_to(entry);
                changed += 1;
            }
        }
        if changed > 0 {
            self.save_glyphs(&glyphs)?;
        }
        Ok((changed, skipped_locked))
    }

    pub fn update_adjustment(
        &self,
        ch: char,
        advance: Option<u16>,
        offset_x: Option<i16>,
        offset_y: Option<i16>,
        scale: Option<f32>,
    ) -> Result<bool, String> {
        let update = GlyphAdjustUpdate { advance, offset_x, offset_y, scale, locked: None };
        Ok(self.update_adjustments_batch(&[(ch, update)])?.0 > 0)
    }

    /// 坐标模型一次性等价迁移专用：在写锁内批量改写 `(scale 不变, ox, oy)` 并落盘（不受 locked 拦截，
    /// 因为换算本身保持每个字的最终视觉轮廓逐点不变，锁定字同样要换算以保证屏幕外观不变）。
    pub fn remap_adjust_offsets(&self, remaps: &[(char, i16, i16)]) -> Result<usize, String> {
        if remaps.is_empty() { return Ok(0); }
        let _guard = glyphs_write_lock();
        let mut glyphs = self.load_glyphs()?;
        let mut n = 0usize;
        for (ch, ox, oy) in remaps {
            if let Some(e) = glyphs.get_mut(&codepoint_key(*ch)) {
                e.offset_x = *ox;
                e.offset_y = *oy;
                n += 1;
            }
        }
        if n > 0 { self.save_glyphs(&glyphs)?; }
        Ok(n)
    }

    /// 锁定或解锁指定字符（不受锁定拦截，原子批量落盘）；返回更新的条目数。
    pub fn set_locked_batch(&self, chars: &[char], locked: bool) -> Result<usize, String> {
        let updates: Vec<(char, GlyphAdjustUpdate)> = chars.iter().map(|&ch| {
            (ch, GlyphAdjustUpdate { locked: Some(locked), ..Default::default() })
        }).collect();
        Ok(self.update_adjustments_batch(&updates)?.0)
    }
}

/// PostScript 名称只允许 ASCII 字母数字与连字符，长度 <= 63，且不含空格。
pub fn sanitize_ps_name(raw: &str) -> String {
    let mut s: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    while s.starts_with('-') { s.remove(0); }
    if s.is_empty() { s = "HandwritingFont".to_string(); }
    s.truncate(60);
    format!("{s}-Regular")
}
