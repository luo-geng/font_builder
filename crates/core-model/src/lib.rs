//! 项目数据模型、原子持久化与增量候选合并规则。
//! 纯 Rust，不依赖 GUI 或图像算法，供核心管线、测试与 GUI 共用。

mod project;
mod recent;
mod storage;
mod timefmt;
mod types;
pub mod kerning;

pub use kerning::{KERNING_MAX, KERNING_MIN, KerningData, kerning_key, parse_kerning_key};
pub use recent::{
    RecentProject, load_recent, remove_project_folder, remove_recent, save_recent, upsert_recent,
};

pub use project::{ImportItem, MergeStats, Project, sanitize_ps_name};
pub use storage::{atomic_write, atomic_write_json, read_json};
pub use timefmt::now_stamp;
pub use types::{
    ADJUST_OFFSET_LIMIT, ADJUST_SCALE_MAX, ADJUST_SCALE_MIN, ADVANCE_WIDTH_MAX, ADVANCE_WIDTH_MIN,
    Candidate, ConflictPolicy, GlyphAdjustUpdate, GlyphEntry, ProjectMeta, TemplateCell, TemplateEntry,
    TemplateMap, HALF_GLYPH_LSB, codepoint_key, default_advance_fallback, is_cjk_or_fullwidth,
    natural_advance_for_ink, parse_codepoint_key,
};

/// 计算字节串的 SHA-256 十六进制摘要（用于扫描 PDF 幂等去重）。
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
