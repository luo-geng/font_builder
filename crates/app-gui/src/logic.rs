//! 纯业务辅助函数（不依赖 GPUI 类型，可在无头测试和后台线程中直接运行）。

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use core_font::{FontMetricsInput, GlyphInput, collect_project_glyphs, compile_ttf};
use core_model::{GlyphEntry, Project, codepoint_key};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step { Name, Print, Import, Library }

impl Step {
    pub const ALL: [Step; 4] = [Step::Name, Step::Print, Step::Import, Step::Library];
    pub fn label(self) -> &'static str {
        match self { Step::Name => "起名字", Step::Print => "印字帖", Step::Import => "收手迹", Step::Library => "看字导出" }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Step::Name => "给字体起个名字，或新建、打开项目",
            Step::Print => "挑选想写的字印成练习纸，在纸上手写后扫描回来",
            Step::Import => "导入写好的扫描件核对编号，把笔迹收进字库",
            Step::Library => "调整笔迹大小与位置，打字预览并导出字体",
        }
    }
}

/// 「看字导出」分类分级筛选：与内置字池一一对应，不含书写进度概念。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter { All, AlphaNum, Level1, Level2, Level3, Trad, Symbol }

impl Filter {
    pub const ALL: [Filter; 7] = [Filter::All, Filter::AlphaNum, Filter::Level1, Filter::Level2, Filter::Level3, Filter::Trad, Filter::Symbol];
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "全部", Filter::AlphaNum => "英文数字",
            Filter::Level1 => "一级", Filter::Level2 => "二级", Filter::Level3 => "三级",
            Filter::Trad => "繁体", Filter::Symbol => "符号",
        }
    }
}

// 字池成员集合首用构建一次缓存（分级筛选在万级字表上做 O(1) 判定，不每次新建 Vec）
static L1_SET: LazyLock<HashSet<char>> = LazyLock::new(|| core_template::hanzi_simp_common().into_iter().collect());
static L2_SET: LazyLock<HashSet<char>> = LazyLock::new(|| core_template::hanzi_tgh_level2().into_iter().collect());
static L3_SET: LazyLock<HashSet<char>> = LazyLock::new(|| core_template::hanzi_tgh_level3().into_iter().collect());
/// 繁体专属字集：Big5 繁体扩展池中不在通规简体三级字池（共 8105 字）里的字。
/// 简繁同形字（如山、人）只在一/二/三级出现，避免「繁体」里大半都是已在一级看过的简体同形字。
static TRAD_ONLY_SET: LazyLock<HashSet<char>> = LazyLock::new(|| {
    core_template::hanzi_trad_ext().into_iter()
        .filter(|ch| !L1_SET.contains(ch) && !L2_SET.contains(ch) && !L3_SET.contains(ch))
        .collect()
});

pub fn char_is_done(glyphs: &std::collections::BTreeMap<String, core_model::GlyphEntry>, ch: char) -> bool {
    glyphs.get(&codepoint_key(ch)).and_then(|e| e.active_candidate()).is_some()
}

/// 已写好（有可用选用候选）的字数：空占位条目不计算在内。
pub fn done_char_count(glyphs: &std::collections::BTreeMap<String, core_model::GlyphEntry>) -> usize {
    glyphs.values().filter(|e| e.active_candidate().is_some()).count()
}

/// 支持的常见图片扩展名（拖入识别、照片入口过滤统一口径）。
pub fn is_image_ext(p: &Path) -> bool {
    p.extension().map(|e| {
        matches!(e.to_string_lossy().to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "heic")
    }).unwrap_or(false)
}

pub fn is_cjk_ideograph(ch: char) -> bool {
    let u = ch as u32;
    (0x4E00..=0x9FFF).contains(&u) || (0x20000..=0x3FFFD).contains(&u)
}

/// 分类筛选判定：汉字一/二/三级按简体通规字池判定，「繁体」只匹配繁体专属字（同形字归简体分级，两边不重复展示）；
/// 英文数字、符号用字符属性判定，保证字库中额外补写的标点也能在「符号」里找到。
pub fn glyph_matches_filter(ch: char, filter: Filter) -> bool {
    match filter {
        Filter::All => true,
        Filter::AlphaNum => ch.is_ascii_alphanumeric(),
        Filter::Level1 => L1_SET.contains(&ch),
        Filter::Level2 => L2_SET.contains(&ch),
        Filter::Level3 => L3_SET.contains(&ch),
        Filter::Trad => TRAD_ONLY_SET.contains(&ch),
        Filter::Symbol => !is_cjk_ideograph(ch) && !ch.is_ascii_alphanumeric() && !ch.is_whitespace() && !ch.is_control(),
    }
}

/// 「看字导出」字库全集：工程默认面向分类分级全套字（与是否生成过字帖、印过多少格无关）。
/// 顺序：英文数字 → 简体一级（字频序）→ 二级 → 三级 → 繁体扩展 → 符号，最后追加字库里已写但不在内置池中的其它字。
/// 全程去重保序（每个字符只出现一次，简繁同形字共用同一码位只排一次）。
pub fn library_pool_chars(glyphs: &BTreeMap<String, GlyphEntry>) -> Vec<char> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let push_pool = |pool: Vec<char>, seen: &mut HashSet<char>, out: &mut Vec<char>| {
        for ch in pool {
            if seen.insert(ch) { out.push(ch); }
        }
    };
    push_pool(core_template::ascii_alnum_set(), &mut seen, &mut out);
    push_pool(core_template::hanzi_simp_common(), &mut seen, &mut out);
    push_pool(core_template::hanzi_tgh_level2(), &mut seen, &mut out);
    push_pool(core_template::hanzi_tgh_level3(), &mut seen, &mut out);
    push_pool(core_template::hanzi_trad_ext(), &mut seen, &mut out);
    push_pool(core_template::symbol_set(), &mut seen, &mut out);

    let mut extra: Vec<char> = glyphs.keys().filter_map(|k| core_model::parse_codepoint_key(k)).collect();
    extra.sort();
    for ch in extra {
        if core_template::is_writable_char(ch) && seen.insert(ch) { out.push(ch); }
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

/// 默认项目保存的父目录：优先各平台「文档」目录（macOS 文稿 / Windows 文档），拿不到再退主目录。
/// 绝不退回系统临时目录——临时目录会被系统清理，不能拿来存用户手写的字。
pub fn default_projects_root() -> PathBuf {
    let base = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("手写字体工坊")
}

/// 计算新项目目录：<save_dir>/<安全名称>；若已有 project.json 则自动追加 -2、-3。
/// 界面路径预览与实际创建共用此函数，保证用户看到的路径就是最终落盘路径。
pub fn unique_project_dir(save_dir: &Path, raw_name: &str) -> PathBuf {
    let base = safe_dir_name(raw_name);
    let mut dir = save_dir.join(&base);
    let mut n = 2;
    while dir.join("project.json").exists() {
        dir = save_dir.join(format!("{base}-{n}"));
        n += 1;
    }
    dir
}

/// 从候选字池里按顺序挑出「既不在输入框、也不在已写字库里」的前 `limit` 个新字。
/// 供「简体常用 +100 / +300」等快捷按钮使用：字池传完整字池，每次点击都会接着往后取新字，不再重复加前 100 个。
pub fn pick_new_chars(
    pool: &[char],
    input_text: &str,
    glyphs: &std::collections::BTreeMap<String, core_model::GlyphEntry>,
    limit: usize,
) -> Vec<char> {
    let mut seen: std::collections::BTreeSet<char> = input_text.chars().collect();
    let mut out = Vec::new();
    for &ch in pool {
        if out.len() >= limit { break; }
        if !core_template::is_writable_char(ch) { continue; }
        if seen.contains(&ch) { continue; }
        if char_is_done(glyphs, ch) { continue; }
        seen.insert(ch);
        out.push(ch);
    }
    out
}

/// 示意图前 6 格优先挑汉字再补字母：如果前几个字符全是 !、" 等细标点，不同提示字体的差别看不出来。
pub fn schematic_sample_chars(chars: &[char]) -> Vec<char> {
    let mut picked: Vec<char> = chars.iter().copied().filter(|c| is_cjk_ideograph(*c)).take(4).collect();
    for &c in chars {
        if picked.len() >= 6 { break; }
        if !picked.contains(&c) && c.is_alphabetic() { picked.push(c); }
    }
    for &c in chars {
        if picked.len() >= 6 { break; }
        if !picked.contains(&c) { picked.push(c); }
    }
    picked
}

/// 把一个字符转成安全的文件/目录名片段。
pub fn safe_dir_name(s: &str) -> String {
    let cleaned: String = s.chars().filter(|c| !c.is_control() && !"/\\:*?\"<>| ".contains(*c)).take(32).collect();
    if cleaned.is_empty() { "MyFont".into() } else { cleaned }
}

/// 导出项目当前所有选用字形为 TTF 字节流（后台线程执行）。
pub fn export_font_bytes(project: &Project) -> Result<(Vec<u8>, usize), String> {
    let glyphs: Vec<GlyphInput> = collect_project_glyphs(project)?;
    if glyphs.is_empty() {
        return Err("字库里还没有完成的手写字，请先导入扫描件或替换图片。".into());
    }
    let count = glyphs.iter().filter(|g| g.outline.is_some()).count();
    // 加载项目 Kerning 表（关闭或未设置时传空表）
    let kd = project.load_kerning()?;
    let km = kd.active_char_pairs();
    let bytes = compile_ttf(&FontMetricsInput {
        family_en: project.meta.family_en.clone(),
        family_zh: project.meta.family_zh.clone(),
        ps_name: project.meta.ps_name.clone(),
        units_per_em: project.meta.units_per_em,
        ascender: project.meta.ascender,
        descender: project.meta.descender,
    }, glyphs, &km).map_err(|e| e.to_string())?;
    Ok((bytes, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_levels_and_pools_classify_chars_consistently() {
        let simp = core_template::hanzi_simp_common();
        let l2 = core_template::hanzi_tgh_level2();
        let l3 = core_template::hanzi_tgh_level3();
        assert_eq!(l2.len(), 3000);
        assert_eq!(l3.len(), 1605);
        // 三级字池两两不交，且各自只命中自己的分级筛选（不串级）
        for (pool, own) in [(&simp, Filter::Level1), (&l2, Filter::Level2), (&l3, Filter::Level3)] {
            for ch in pool.iter().take(80) {
                for f in [Filter::Level1, Filter::Level2, Filter::Level3] {
                    assert_eq!(glyph_matches_filter(*ch, f), f == own, "字 {ch} 分级筛选错位");
                }
            }
        }
        assert!(glyph_matches_filter('國', Filter::Trad) && !glyph_matches_filter('國', Filter::Level1));
        // 繁体筛选只放繁体专属字，与一/二/三级完全不交；简繁同形字只在简体分级里
        assert_eq!(TRAD_ONLY_SET.len(), 3035);
        for ch in L1_SET.iter().chain(L2_SET.iter()).chain(L3_SET.iter()) {
            assert!(!glyph_matches_filter(*ch, Filter::Trad), "简繁同形/共有字 {ch} 不应出现在繁体专属筛选");
        }
        for ch in ['人', '山', '的'] {
            assert!(!glyph_matches_filter(ch, Filter::Trad));
        }
        for ch in ['A', 'z', '0', '9'] {
            assert!(glyph_matches_filter(ch, Filter::AlphaNum) && !glyph_matches_filter(ch, Filter::Symbol));
        }
        for ch in [',', '，', '!', '￥', '☆'] {
            assert!(glyph_matches_filter(ch, Filter::Symbol) && !glyph_matches_filter(ch, Filter::AlphaNum));
        }
    }

    #[test]
    fn library_pool_is_full_categorized_set_independent_of_printed_pages() {
        let empty = BTreeMap::new();
        // 一个字没写、一张字帖没生成时，字库全集依然是分类分级全套字
        let all = library_pool_chars(&empty);
        assert_eq!(&all[..62], core_template::ascii_alnum_set().as_slice());
        assert_eq!(&all[62..62 + 3500], core_template::hanzi_simp_common().as_slice());
        assert_eq!(&all[3562..6562], core_template::hanzi_tgh_level2().as_slice());
        assert_eq!(&all[6562..8167], core_template::hanzi_tgh_level3().as_slice());
        assert!(all.len() < 16000 && all.len() > 11000, "全套字池规模合理: {}", all.len());
        assert_eq!(all.iter().copied().collect::<HashSet<_>>().len(), all.len(), "全集不能出现重复字");

        // 字库里有内置池外的字符（如拍照补的特殊符号）时追加在末尾且不重复
        let mut glyphs = empty;
        glyphs.insert(codepoint_key('中'), core_model::GlyphEntry {
            active_id: String::new(), candidates: vec![], advance_width: 1000, offset_x: 0, offset_y: 0, scale: 1.0,
        });
        glyphs.insert(codepoint_key('☃'), core_model::GlyphEntry {
            active_id: String::new(), candidates: vec![], advance_width: 1000, offset_x: 0, offset_y: 0, scale: 1.0,
        });
        let all2 = library_pool_chars(&glyphs);
        assert_eq!(all2.len(), all.len() + 1, "池内已有字不重复，池外字追加 1 个");
        assert_eq!(all2.last(), Some(&'☃'));
    }

    #[test]
    fn unique_project_dir_handles_conflicts_and_unsafe_names() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("不存在的新目录");

        // 目标不存在时直接用原名，且不预先创建目录
        let d1 = unique_project_dir(&root, "阿林的手写/字体");
        assert_eq!(d1, root.join("阿林的手写字体"));
        assert!(!d1.exists());

        // 仅有同名空目录（无 project.json）时沿用原名（与原创建逻辑一致）
        std::fs::create_dir_all(&d1).unwrap();
        assert_eq!(unique_project_dir(&root, "阿林的手写/字体"), d1);

        // 已是项目目录时自动追加 -2
        std::fs::write(d1.join("project.json"), "{}").unwrap();
        assert_eq!(unique_project_dir(&root, "阿林的手写/字体"), root.join("阿林的手写字体-2"));

        // 名字全是非法字符时回退默认名
        assert_eq!(unique_project_dir(&root, " / "), root.join("MyFont"));

        // 默认保存根目录不落在系统临时目录里
        let def = default_projects_root();
        assert_eq!(def.file_name().and_then(|s| s.to_str()), Some("手写字体工坊"));
        assert!(!def.starts_with(std::env::temp_dir()), "默认项目目录不能落在临时目录: {def:?}");
    }

    #[test]
    fn schematic_sample_prefers_hanzi_then_letters() {
        let chars: Vec<char> = "!”#abc中山河口".chars().collect();
        let sample = schematic_sample_chars(&chars);
        assert_eq!(sample, "中山河口ab".chars().collect::<Vec<_>>());
        assert_eq!(sample.len(), 6);
    }

    #[test]
    fn pick_new_chars_skips_input_and_written_library() {
        let pool: Vec<char> = "的一是在不了有我最他她你".chars().collect();
        let cand = core_model::Candidate {
            id: "c1".into(), svg_path: "g/1.svg".into(),
            source_pdf_sha256: "s".into(), page_id: "p".into(),
            preset_id: core_template::PEN_A4_ID.into(), imported_at: "2026".into(),
        };
        let mut glyphs = std::collections::BTreeMap::new();
        // 「是」已经在本地字库里写过；「也」只有占位空候选不算写过
        glyphs.insert(codepoint_key('是'), core_model::GlyphEntry {
            active_id: "c1".into(), candidates: vec![cand], advance_width: 1000, offset_x: 0, offset_y: 0, scale: 1.0,
        });
        glyphs.insert(codepoint_key('最'), core_model::GlyphEntry {
            active_id: "c2".into(), candidates: vec![], advance_width: 1000, offset_x: 0, offset_y: 0, scale: 1.0,
        });

        let first = pick_new_chars(&pool, "的一", &glyphs, 4);
        assert_eq!(first, vec!['在', '不', '了', '有'], "应跳过输入框的『的一』和已写字库的『是』");

        // 模拟把第一轮结果放进输入框后再点一次：必须接着往后取不重复的新字（空候选占位不算已写，'最' 可以加）
        let input2: String = "的一在不有了".chars().collect();
        let second = pick_new_chars(&pool, &input2, &glyphs, 4);
        assert_eq!(second, vec!['我', '最', '他', '她']);

        // 字池快用完时返回不足 limit 的剩余新字，不重复也不报错
        let input3: String = "的一是在不有了我最他她".chars().collect();
        assert_eq!(pick_new_chars(&pool, &input3, &glyphs, 4), vec!['你']);
    }
}

