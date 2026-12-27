use std::collections::HashSet;

use crate::preset::Preset;

/// 官方《通用规范汉字表》（2013）一级字表，共 3500 字（按官方笔画顺序）。
const HANZI_LEVEL1: &str = include_str!("../assets/hanzi_level1_3500.txt");

/// 字帖不需要手写的字符：控制字符、半角空格 `' '`、全角空格 `'\u{3000}'`。
/// 空格的字宽由字体编译直接定义（`U+0020` 默认 500，全角空格默认 1000），不画空框让人对着空气描。
pub fn is_writable_char(ch: char) -> bool {
    !ch.is_control() && !ch.is_whitespace()
}

/// 去重且保持输入顺序，同时剔除不需要手写的空白/控制字符。
pub fn dedupe_writable(input: &str) -> Vec<char> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for ch in input.chars() {
        if is_writable_char(ch) && seen.insert(ch) {
            out.push(ch);
        }
    }
    out
}

/// 94 个可打印 ASCII 图形字符（`!` 到 `~`）。
pub fn ascii_set() -> Vec<char> { ('!'..='~').collect() }

/// 常用中文标点（含全角逗号句号等，与半角严格分开）。
pub fn zh_punctuation_set() -> Vec<char> {
    "，。！？；：、“”‘’（）《》【】—…、·～".chars().collect()
}

/// 取官方一级字表前 n 个字（n > 3500 时截到 3500）。
pub fn hanzi_level1(n: usize) -> Vec<char> {
    HANZI_LEVEL1.chars().filter(|c| !c.is_whitespace()).take(n.min(3500)).collect()
}

pub fn hanzi_level1_all() -> Vec<char> { hanzi_level1(3500) }

// 以下分层字池由 scripts/build_charsets.py 离线生成并内嵌，运行时不读外部文件、不联网。
// 所有字均已用内置霞鹜文楷 cmap 过滤（保证提示字一定能画出来），扩展池以常用池为前缀，
// 便于「快捷加 N 字」先取未写的常用字、再加扩展字。
const HANZI_SIMP_COMMON: &str = include_str!("../assets/charset/hanzi_simp_common.txt");
const HANZI_TGH_LEVEL2: &str = include_str!("../assets/charset/hanzi_tgh_level2.txt");
const HANZI_TGH_LEVEL3: &str = include_str!("../assets/charset/hanzi_tgh_level3.txt");
const HANZI_SIMP_TGH_ALL: &str = include_str!("../assets/charset/hanzi_simp_tgh_all.txt");
const HANZI_TRAD_COMMON: &str = include_str!("../assets/charset/hanzi_trad_common.txt");
const HANZI_TRAD_EXT: &str = include_str!("../assets/charset/hanzi_trad_ext.txt");

/// 简体常用 3500（通规一级全集，按真实语料字频降序，首字为「的」）。
pub fn hanzi_simp_common() -> Vec<char> { dedupe_writable(HANZI_SIMP_COMMON) }

/// 通用规范汉字表二级字表（3000 字，次常用字，按语料字频优先排序）。
pub fn hanzi_tgh_level2() -> Vec<char> { dedupe_writable(HANZI_TGH_LEVEL2) }

/// 通用规范汉字表三级字表（1605 字，特定领域用字，按语料字频优先排序）。
pub fn hanzi_tgh_level3() -> Vec<char> { dedupe_writable(HANZI_TGH_LEVEL3) }

/// 通用规范汉字表全量池（一级 3500 + 二级 3000 + 三级 1605 = 8105，以常用池为前缀）。
pub fn hanzi_simp_tgh_all() -> Vec<char> { dedupe_writable(HANZI_SIMP_TGH_ALL) }

/// 繁体常用池（Big5 标准常用区 5401 字，按对应简体字频重排）。
pub fn hanzi_trad_common() -> Vec<char> { dedupe_writable(HANZI_TRAD_COMMON) }

/// 繁体扩展池（繁体常用 5401 + 通规字对应的其它繁体写法，共 6444 字，以繁体常用池为前缀）。
pub fn hanzi_trad_ext() -> Vec<char> { dedupe_writable(HANZI_TRAD_EXT) }

/// 英文字母与数字 62 个（A–Z、a–z、0–9）；半角标点归入符号池。
pub fn ascii_alnum_set() -> Vec<char> {
    ('A'..='Z').chain('a'..='z').chain('0'..='9').collect()
}

/// 32 个半角 ASCII 标点。
pub fn ascii_punct_set() -> Vec<char> {
    ('!'..='/').chain(':'..='@').chain('['..='`').chain('{'..='~').collect()
}

/// 符号池：中文常用标点 + 半角标点 + 常用通用符号（均已确认霞鹜文楷有字形）。
pub fn symbol_set() -> Vec<char> {
    let zh_extra = "「」『』〔〕〈〉";
    let misc = "￥€£°℃×÷±≈≠";
    let all: String = zh_punctuation_set().into_iter()
        .chain(zh_extra.chars())
        .chain(ascii_punct_set())
        .chain(misc.chars())
        .collect();
    dedupe_writable(&all)
}

/// 按预设容量分页（行优先填格）。
pub fn paginate_chars(chars: &[char], preset: &Preset) -> Vec<Vec<char>> {
    chars.chunks(preset.capacity()).map(|c| c.to_vec()).collect()
}
