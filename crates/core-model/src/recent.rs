//! 最近项目登记簿（跨项目独立保存的列表记录）与安全删除护栏。
//! 与项目文件夹内的 `project.json` 分开存放：移除列表记录绝不删除磁盘项目，彻底删除文件夹则走单独确认入口。

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::project::Project;
use crate::storage::{atomic_write_json, bak_path, read_json};
use crate::timefmt::now_stamp;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub root: PathBuf,
    pub family_zh: String,
    pub family_en: String,
    pub last_opened: String,
}

impl RecentProject {
    /// 从项目目录的 `project.json` 构造条目（只读名称元数据，不执行迁移或载入字库，适合批量添加时轻量校验）。
    pub fn from_dir(root: &Path) -> Result<Self, String> {
        let p = Project::open(root)?;
        let (_, now_iso) = now_stamp();
        Ok(Self {
            root: canonical_or_self(&p.root),
            family_zh: p.meta.family_zh,
            family_en: p.meta.family_en,
            last_opened: now_iso,
        })
    }
}

fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// 同一项目文件夹在列表里只出现一次（按真实路径去重，兼容符号链接/路径写法差异），并移到最前面。
pub fn upsert_recent(list: &mut Vec<RecentProject>, item: RecentProject) {
    let key = canonical_or_self(&item.root);
    list.retain(|it| canonical_or_self(&it.root) != key);
    let mut normalized = item;
    normalized.root = key;
    list.insert(0, normalized);
}

/// 从列表批量移除记录，只改内存列表；调用方负责先 `save_recent` 落盘成功后替换内存副本。
pub fn remove_recent(list: &mut Vec<RecentProject>, roots: &BTreeSet<PathBuf>) {
    let keys: BTreeSet<PathBuf> = roots.iter().map(|p| canonical_or_self(p)).collect();
    list.retain(|it| !keys.contains(&canonical_or_self(&it.root)));
}

/// 读最近项目列表：正式文件与 `.bak` 都不存在时返回空列表；主文件损坏自动回退 `.bak`；
/// 两者都存在但读不出来时返回 Err，绝不静默返回空表覆盖掉用户备份。
pub fn load_recent(path: &Path) -> Result<Vec<RecentProject>, String> {
    if !path.exists() && !bak_path(path).exists() {
        return Ok(Vec::new());
    }
    read_json(path)
}

/// 原子保存最近项目列表（同目录 `.tmp` -> `.bak` -> rename）。
pub fn save_recent(path: &Path, items: &[RecentProject]) -> Result<(), String> {
    atomic_write_json(path, items).map_err(|e| format!("保存最近项目列表失败：{e}"))
}

/// 保护判断：只有当「待删目标 target 等于保护路径 P，或 target 是 P 的祖先目录（删掉 target 会连带删掉 P）」时拦截。
/// 注意方向不能反过来——字体项目本来就放在 Documents/默认项目根目录里面，子目录当然要允许删。
/// 用路径组件比较（`starts_with` 对 Path 按组件匹配），避免 `/Users/foo` 误伤兄弟目录 `/Users/foo2`。
fn touches_protected(target: &Path, protected: &Path) -> bool {
    protected.starts_with(target)
}

/// 安全地彻底删除一个项目文件夹（不可恢复，调用方必须已让用户二次确认）。
///
/// 护栏（防止手滑或路径异常酿成数据灾难）：
/// 1. 必须真实存在且目录下有 `project.json`——普通文件夹一律拒绝删除；
/// 2. 拒绝删除 `protect` 列出的保护路径及其祖先目录（调用方应传 HOME、Documents、当前工作目录、
///    默认项目根目录、最近列表所在目录等）；即使误传 `/` 或用户主目录也会被拦下；
/// 3. 目标路径先 canonicalize 解开符号链接，避免删软链路径时误伤链接指向的真实目录判断。
pub fn remove_project_folder(root: &Path, protect: &[&Path]) -> Result<(), String> {
    if !root.exists() {
        // 目录已经被外部删掉时视为删除成功，便于顺手清理列表里的失效记录。
        return Ok(());
    }
    let canon = fs::canonicalize(root).map_err(|e| format!("无法解析目录 {}：{e}", root.display()))?;
    if !canon.is_dir() || !canon.join("project.json").is_file() {
        return Err(format!("{} 里没有 project.json，不像字体项目文件夹，已拒绝删除。", canon.display()));
    }

    let cwd = std::env::current_dir().ok();
    let mut all_protect: Vec<PathBuf> = protect.iter().map(|p| canonical_or_self(p)).collect();
    if let Some(cwd) = cwd {
        all_protect.push(canonical_or_self(&cwd));
    }
    if let Some(home) = dirs_home() {
        all_protect.push(home);
    }
    for sys_root in ["/", "/Users", "/home", "/System", "/Applications", "C:\\"] {
        all_protect.push(PathBuf::from(sys_root));
    }

    for protected in &all_protect {
        if touches_protected(&canon, protected) {
            return Err(format!(
                "{} 是受保护的系统/工作目录或包含保护目录，已拒绝删除。",
                canon.display()
            ));
        }
    }

    fs::remove_dir_all(&canon).map_err(|e| format!("删除文件夹 {} 失败：{e}", canon.display()))
}

#[cfg(unix)]
fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| canonical_or_self(Path::new(&h)))
}

#[cfg(windows)]
fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|h| canonical_or_self(Path::new(&h)))
}
