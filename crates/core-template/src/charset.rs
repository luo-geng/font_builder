use std::collections::HashSet;

use crate::preset::Preset;

/// 官方《通用规范汉字表》（2013）一级字表，共 3500 字（按官方笔画顺序）。
const HANZI_LEVEL1: &str = include_str!("../assets/hanzi_level1_3500.txt");

/// 字帖不需要手写的字符：控制字符、半角空格 `' '`、全角空格 `'\u{3000}'`。
/// 空格的字宽由字体编译直接定义（`U+0020` 默认 500，全角空格默认 1000），不画空框让人对着空气描。
pub fn is_writable_char(ch: char) -> bool {
    !ch.is_control() && ch != ' ' && ch != '\u{3000}' && !ch.is_whitespace()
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

/// 常用半角英文标点（已包含在 ascii_set 中，单独提供便于只补标点）。
pub fn ascii_punctuation_set() -> Vec<char> {
    ascii_set().into_iter().filter(|c| !c.is_ascii_alphanumeric()).collect()
}

pub fn digits_set() -> Vec<char> { ('0'..='9').collect() }

/// 取官方一级字表前 n 个字（n > 3500 时截到 3500）。
pub fn hanzi_level1(n: usize) -> Vec<char> {
    HANZI_LEVEL1.chars().filter(|c| !c.is_whitespace()).take(n.min(3500)).collect()
}

pub fn hanzi_level1_all() -> Vec<char> { hanzi_level1(3500) }

/// 按预设容量分页（行优先填格）。
pub fn paginate_chars(chars: &[char], preset: &Preset) -> Vec<Vec<char>> {
    chars.chunks(preset.capacity()).map(|c| c.to_vec()).collect()
}
