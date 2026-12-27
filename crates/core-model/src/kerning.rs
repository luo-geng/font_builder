//! 英文间距（字偶距 Kerning）微调的项目级数据模型。
//! 独立于以码点为键的 glyphs.json，单独存 `<project>/kerning.json`，避免污染码点字典。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 单条 Kerning 调整的允许范围（单位 font units：字母 auto 限制在 [-150,180]，全角标点挤压或手动上限 -600）。
pub const KERNING_MIN: i16 = -600;
pub const KERNING_MAX: i16 = 200;

fn default_enabled() -> bool { true }

/// 生成一对字符的存储键：用两个码点 U+XXXX 加单个空格分隔。
/// 为什么不用逗号拼接？因为英文逗号「,」本身就可能参与 Kerning 对（例如标点与引号搭配），用空格分隔永远无歧义。
pub fn kerning_key(left: char, right: char) -> String {
    format!("U+{:04X} U+{:04X}", left as u32, right as u32)
}

/// 严格解析 kerning_key 格式的字符串，非法字符串返回 None（不会 panic）。
pub fn parse_kerning_key(s: &str) -> Option<(char, char)> {
    let (a, b) = s.split_once(' ')?;
    let parse_one = |part: &str| -> Option<char> {
        let hex = part.strip_prefix("U+")?;
        if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
    };
    Some((parse_one(a)?, parse_one(b)?))
}

/// 项目 Kerning 表：拆 auto（自动估算）与 manual（手动覆盖）两层。
/// 这样用户点「重新按笔迹生成推荐」时只刷新 auto，手动调过的字对永不被冲掉。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KerningData {
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub auto: BTreeMap<String, i16>,
    #[serde(default)]
    pub manual: BTreeMap<String, i16>,
}

impl Default for KerningData {
    fn default() -> Self {
        Self { enabled: true, auto: BTreeMap::new(), manual: BTreeMap::new() }
    }
}

impl KerningData {
    /// 合并后的生效键值（已解析成字符对，过滤 0 值并把数值钳制到安全范围）。
    /// 手动层覆盖自动层同名字对；为 0 的手动值表示明确覆盖回「不调整」。
    pub fn effective_char_pairs(&self) -> BTreeMap<(char, char), i16> {
        let mut out = BTreeMap::new();
        for (k, &v) in &self.auto {
            if let Some(pair) = parse_kerning_key(k) {
                let clamped = v.clamp(KERNING_MIN, KERNING_MAX);
                if clamped != 0 { out.insert(pair, clamped); }
            }
        }
        for (k, &v) in &self.manual {
            if let Some(pair) = parse_kerning_key(k) {
                out.remove(&pair); // 先清掉 auto 的非零项，保证 manual=0 能真正归零
                let clamped = v.clamp(KERNING_MIN, KERNING_MAX);
                if clamped != 0 { out.insert(pair, clamped); }
            }
        }
        out
    }

    /// 查询某一对当前生效的值与来源（manual / auto / 默认 0）。
    pub fn pair_value(&self, left: char, right: char) -> (i16, &'static str) {
        let key = kerning_key(left, right);
        if let Some(&v) = self.manual.get(&key) {
            return (v.clamp(KERNING_MIN, KERNING_MAX), "手动");
        }
        if let Some(&v) = self.auto.get(&key) {
            return (v.clamp(KERNING_MIN, KERNING_MAX), "自动");
        }
        (0, "未设置")
    }

    /// 按 Kerning key 升序返回非零生效对列表（供界面展示列表用）。
    pub fn effective_display_rows(&self) -> Vec<(char, char, i16, bool)> {
        let mut rows = Vec::new();
        for ((l, r), v) in self.effective_char_pairs() {
            let is_manual = self.manual.contains_key(&kerning_key(l, r));
            rows.push((l, r, v, is_manual));
        }
        rows
    }
}
