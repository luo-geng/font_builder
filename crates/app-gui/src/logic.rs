//! 纯业务辅助函数（不依赖 GPUI 类型，可在无头测试和后台线程中直接运行）。

use std::collections::BTreeSet;
use std::path::PathBuf;

use core_font::{FontMetricsInput, GlyphInput, collect_project_glyphs, compile_ttf};
use core_model::{Project, TemplateMap, codepoint_key};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step { Name, Print, Import, Library }

impl Step {
    pub const ALL: [Step; 4] = [Step::Name, Step::Print, Step::Import, Step::Library];
    pub fn label(self) -> &'static str {
        match self { Step::Name => "起名字", Step::Print => "印字帖", Step::Import => "收手迹", Step::Library => "看字导出" }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Step::Name => "① 项目与字体信息",
            Step::Print => "② 选字并生成字帖 PDF",
            Step::Import => "③ 导入扫描件并校对",
            Step::Library => "④ 调整字形、打字预览与导出",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter { All, Done, Missing, Cjk, Latin, Punctuation }

impl Filter {
    pub const ALL: [Filter; 6] = [Filter::All, Filter::Done, Filter::Missing, Filter::Cjk, Filter::Latin, Filter::Punctuation];
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "全部", Filter::Done => "已写好", Filter::Missing => "还缺",
            Filter::Cjk => "汉字", Filter::Latin => "拉丁", Filter::Punctuation => "标点",
        }
    }
}

pub fn char_is_done(glyphs: &std::collections::BTreeMap<String, core_model::GlyphEntry>, ch: char) -> bool {
    glyphs.get(&codepoint_key(ch)).and_then(|e| e.active_candidate()).is_some()
}

pub fn is_cjk_ideograph(ch: char) -> bool {
    let u = ch as u32;
    (0x4E00..=0x9FFF).contains(&u) || (0x20000..=0x3FFFD).contains(&u)
}

pub fn glyph_matches_filter(ch: char, done: bool, filter: Filter) -> bool {
    match filter {
        Filter::All => true,
        Filter::Done => done,
        Filter::Missing => !done,
        Filter::Cjk => is_cjk_ideograph(ch),
        Filter::Latin => ch.is_alphabetic() && !is_cjk_ideograph(ch),
        Filter::Punctuation => !ch.is_alphanumeric(),
    }
}

/// 目标字集：本项目已生成过的所有字帖格子字符去重并集（保持首次出现顺序）。
pub fn target_chars_from_map(map: &TemplateMap) -> Vec<char> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut entries: Vec<_> = map.values().collect();
    entries.sort_by_key(|e| e.page_index);
    for e in entries {
        let mut cells = e.cells.clone();
        cells.sort_by_key(|c| (c.row, c.col));
        for c in &cells {
            if let Some(ch) = c.ch() {
                if seen.insert(ch) { out.push(ch); }
            }
        }
    }
    out
}

/// 从一句话中挑出当前字库中尚未完成、需要去补写的字符（去重保序）。
pub fn compute_missing(text: &str, glyphs: &std::collections::BTreeMap<String, core_model::GlyphEntry>) -> Vec<char> {
    let mut out = Vec::new();
    for ch in text.chars() {
        if core_template::is_writable_char(ch) && !char_is_done(glyphs, ch) && !out.contains(&ch) {
            out.push(ch);
        }
    }
    out
}

pub fn default_projects_root() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    home.join("手写字体工坊")
}

/// 把一个字符转成安全的文件/目录名片段。
pub fn safe_dir_name(s: &str) -> String {
    let cleaned: String = s.chars().filter(|c| !c.is_control() && !"/\\:*?\"<>| ".contains(*c)).take(32).collect();
    if cleaned.is_empty() { "MyFont".into() } else { cleaned }
}

/// 导出项目当前所有选用字形为 TTF 字节流（后台线程执行）。
pub fn export_font_bytes(project: &Project) -> Result<(Vec<u8>, usize), String> {
    let glyphs: Vec<GlyphInput> = collect_project_glyphs(project)?
        .into_iter()
        .map(|(ch, outline, e)| GlyphInput {
            ch, outline, advance_width: e.advance_width,
            offset_x: e.offset_x, offset_y: e.offset_y, scale: e.scale,
        }).collect();
    if glyphs.is_empty() {
        return Err("字库里还没有完成的手写字，请先导入扫描件或替换图片。".into());
    }
    let count = glyphs.iter().filter(|g| g.outline.is_some()).count();
    let bytes = compile_ttf(&FontMetricsInput {
        family_en: project.meta.family_en.clone(),
        family_zh: project.meta.family_zh.clone(),
        ps_name: project.meta.ps_name.clone(),
        units_per_em: project.meta.units_per_em,
        ascender: project.meta.ascender,
        descender: project.meta.descender,
    }, glyphs).map_err(|e| e.to_string())?;
    Ok((bytes, count))
}

