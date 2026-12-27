use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unicode 码点转项目主键，如 `'中'` -> `"U+4E2D"`，`'A'` -> `"U+0041"`。
pub fn codepoint_key(ch: char) -> String {
    format!("U+{:04X}", ch as u32)
}

/// `"U+4E2D"` / `"4e2d"` 解析回 char，非法输入返回 None。
pub fn parse_codepoint_key(s: &str) -> Option<char> {
    let hex = s.strip_prefix("U+").or_else(|| s.strip_prefix("u+")).unwrap_or(s);
    let v = u32::from_str_radix(hex.trim(), 16).ok()?;
    char::from_u32(v)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectMeta {
    pub family_en: String,
    pub family_zh: String,
    pub ps_name: String,
    pub project_id: String,
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub created_at: String,
    /// 提示字选用的本机字体文件路径（None = 内置霞鹜文楷）。仅在本机读取轮廓画矢量图形，绝不嵌入 PDF。
    #[serde(default)]
    pub prompt_font_path: Option<String>,
    /// 字体合集（.ttc）内的子字体索引，普通字体为 0。
    #[serde(default)]
    pub prompt_font_index: u32,
    /// 提示字在界面里显示的名称（如「霞鹜文楷」「PingFang SC」或所选文件名）。
    #[serde(default)]
    pub prompt_font_label: Option<String>,
    /// 微调是否使用「绕墨迹中心缩放」模型（老项目默认 false，首次打开由 core-font 做一次性等价换算后置 true）。
    #[serde(default)]
    pub adjust_center_model: bool,
}

impl ProjectMeta {
    pub fn proj8(&self) -> String {
        self.project_id.chars().take(8).collect()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct TemplateCell {
    pub row: u16,
    pub col: u16,
    /// Unicode 标量值（u32 存数，避免 JSON 里全角逗号和 ASCII 逗号视觉混淆）。
    pub codepoint: u32,
}

impl TemplateCell {
    pub fn ch(&self) -> Option<char> {
        char::from_u32(self.codepoint)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TemplateEntry {
    pub project_id: String,
    pub preset_id: String,
    pub cols: u16,
    pub rows: u16,
    /// 在一份多页 PDF 中的页序号（从 1 开始）。
    pub page_index: u32,
    pub cells: Vec<TemplateCell>,
}

/// key 为不可变 `page_id`，只追加、绝不覆盖。
pub type TemplateMap = BTreeMap<String, TemplateEntry>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Candidate {
    pub id: String,
    /// 相对项目根目录的 SVG 路径，如 `glyphs/U+4E2D/1a2b3c4d.svg`。
    pub svg_path: String,
    pub source_pdf_sha256: String,
    pub page_id: String,
    pub preset_id: String,
    pub imported_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GlyphEntry {
    pub active_id: String,
    pub candidates: Vec<Candidate>,
    pub advance_width: u16,
    pub offset_x: i16,
    pub offset_y: i16,
    pub scale: f32,
    /// 已确认锁定：批量/统一大小/滑块微调一律跳过它（老工程 JSON 无此字段默认 false）。
    #[serde(default)]
    pub locked: bool,
}

impl GlyphEntry {
    pub fn active_candidate(&self) -> Option<&Candidate> {
        self.candidates.iter().find(|c| c.id == self.active_id)
    }

}

/// 判断字符是否属于排版上默认全角（advance = UPM）的字符。
pub fn is_cjk_or_fullwidth(ch: char) -> bool {
    // 中文标点表里特殊码区的符号（破折号、省略号、弯引号、间隔号）同样按全角字宽处理，避免「——」「……」断开错位
    if matches!(ch, '\u{2014}' | '\u{2026}' | '\u{2018}' | '\u{2019}' | '\u{201C}' | '\u{201D}' | '\u{00B7}') {
        return true;
    }
    let u = ch as u32;
    // CJK 统一表意文字及扩展、日文假名、韩文音节、中文标点与全角形式。
    (0x2E80..=0x9FFF).contains(&u)
        || (0xAC00..=0xD7AF).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0xFF00..=0xFF60).contains(&u)
        || (0xFFE0..=0xFFE6).contains(&u)
        || (0x20000..=0x3FFFD).contains(&u)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConflictPolicy {
    /// 默认：保留为新候选，不改动用户当前选中的写法。
    #[default]
    KeepAsCandidate,
    Overwrite,
    Skip,
}

/// 半角字左右标准边距（font units，1000 upm）。
pub const HALF_GLYPH_LSB: f64 = 45.0;

/// 缩放与位移的共享范围（模型落盘、TTF 编译仿射与界面滑块统一引用，避免三处钳制不一致）。
/// 只保留防 0/负缩放与 i16 存储溢出的底线，不限制用户把偏位字拉回中心。
pub const ADJUST_SCALE_MIN: f32 = 0.02;
pub const ADJUST_SCALE_MAX: f32 = 20.0;
pub const ADJUST_OFFSET_LIMIT: i32 = 32_000;
pub const ADVANCE_WIDTH_MIN: u16 = 50;
pub const ADVANCE_WIDTH_MAX: u16 = 3_000;

/// 一次微调更新中需要修改的字段（None 表示保持该字段原值）。
#[derive(Debug, Clone, Copy, Default)]
pub struct GlyphAdjustUpdate {
    pub advance: Option<u16>,
    pub offset_x: Option<i16>,
    pub offset_y: Option<i16>,
    pub scale: Option<f32>,
    /// Some(true/false) 锁定或解锁；None 保持原锁定状态。
    pub locked: Option<bool>,
}

impl GlyphAdjustUpdate {
    /// 把非空字段按统一范围规则写入 entry（NaN/无穷缩放忽略，防止写出无法光栅化的轮廓）。
    pub fn apply_to(self, entry: &mut GlyphEntry) {
        if let Some(v) = self.locked { entry.locked = v; }
        if let Some(v) = self.advance {
            entry.advance_width = v.clamp(ADVANCE_WIDTH_MIN, ADVANCE_WIDTH_MAX);
        }
        let off_limit = ADJUST_OFFSET_LIMIT as i16;
        if let Some(v) = self.offset_x {
            entry.offset_x = v.clamp(-off_limit, off_limit);
        }
        if let Some(v) = self.offset_y {
            entry.offset_y = v.clamp(-off_limit, off_limit);
        }
        if let Some(v) = self.scale.filter(|s| s.is_finite()) {
            entry.scale = (v.clamp(ADJUST_SCALE_MIN, ADJUST_SCALE_MAX) * 1000.0).round() / 1000.0;
        }
    }
}

/// 字符未设置自定义字宽时的默认经验字宽：全角 1000、半角 500。
pub fn default_advance_fallback(ch: char) -> u16 {
    if is_cjk_or_fullwidth(ch) { 1000 } else { 500 }
}

/// 按墨迹实际宽度推导的自然字宽：全角固定 1000，半角为墨迹宽 + 左右各 45 边距（钳在 50..1500）。
pub fn natural_advance_for_ink(ch: char, ink_width: f64) -> u16 {
    if is_cjk_or_fullwidth(ch) {
        1000
    } else {
        (ink_width + 2.0 * HALF_GLYPH_LSB).round().clamp(50.0, 1500.0) as u16
    }
}
