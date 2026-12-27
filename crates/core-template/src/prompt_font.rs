//! 本机提示字体：枚举系统里含中文字形的字体、读取指定字体文件字节。
//! 安全与许可边界：只读取本机字体文件的轮廓画成 PDF 矢量图形，绝不把字体文件嵌入 PDF 或打包进安装包。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use kurbo::BezPath;
use ttf_parser::{Face, GlyphId, OutlineBuilder};

#[derive(Default)]
struct BezCollector {
    path: BezPath,
}

impl OutlineBuilder for BezCollector {
    fn move_to(&mut self, x: f32, y: f32) { self.path.move_to((x as f64, y as f64)); }
    fn line_to(&mut self, x: f32, y: f32) { self.path.line_to((x as f64, y as f64)); }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.quad_to((x1 as f64, y1 as f64), (x as f64, y as f64));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path.curve_to((x1 as f64, y1 as f64), (x2 as f64, y2 as f64), (x as f64, y as f64));
    }
    fn close(&mut self) { self.path.close_path(); }
}

/// 把指定 gid 的字形轮廓读成 kurbo `BezPath`（字体单位坐标，Y 向上、基线 y=0）；无轮廓时返回 None。
/// PDF 提示字与界面缺字参照字共用这一份 `ttf-parser -> kurbo` 桥接，GID 0 判断策略由各调用方自定。
pub fn outline_glyph_bez(face: &Face, gid: GlyphId) -> Option<BezPath> {
    let mut b = BezCollector::default();
    face.outline_glyph(gid, &mut b)?;
    Some(b.path)
}

/// 传入 PDF 生成器的本地提示字体数据（字节 + 合集内子字体索引）。
#[derive(Debug, Clone)]
pub struct PromptFontData {
    pub bytes: Vec<u8>,
    pub index: u32,
}

/// 界面列表里的一项可选本机字体。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFontItem {
    /// 显示名（优先字体家族名，手动选文件时为文件名/家族名）。
    pub label: String,
    pub family: String,
    pub path: PathBuf,
    pub index: u32,
}

fn family_name_of(face: &Face) -> Option<String> {
    face.names()
        .into_iter()
        .find(|n| n.name_id == ttf_parser::name_id::FAMILY && n.is_unicode())
        .and_then(|n| n.to_string())
        .or_else(|| {
            face.names()
                .into_iter()
                .find(|n| n.name_id == ttf_parser::name_id::FAMILY)
                .and_then(|n| n.to_string())
        })
        .filter(|s| !s.trim().is_empty())
}

fn path_from_fontdb_source(src: &fontdb::Source) -> Option<PathBuf> {
    match src {
        fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) => Some(p.clone()),
        _ => None,
    }
}

fn face_has_cjk(face: &Face) -> bool {
    face.glyph_index('中').map(|g| g.0 != 0).unwrap_or(false)
}

/// 列出本机安装的支持中文字形的字体（每个字体家族只保留一个字重代表，过滤掉纯英文字体）。
pub fn list_system_cjk_fonts() -> Vec<LocalFontItem> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut best: HashMap<String, (u32, LocalFontItem)> = HashMap::new();
    for info in db.faces() {
        let path = path_from_fontdb_source(&info.source);
        let Some(path) = path else { continue };
        let italic_penalty = if info.style == fontdb::Style::Normal { 0 } else { 1000 };
        let score = (info.weight.0 as u32).abs_diff(400) + italic_penalty;
        let found = db.with_face_data(info.id, |data, index| {
            let face = Face::parse(data, index).ok()?;
            if !face_has_cjk(&face) {
                return None;
            }
            let family = info.families.first().map(|(s, _)| s.clone())
                .or_else(|| family_name_of(&face))
                .unwrap_or_default();
            if family.trim().is_empty() {
                return None;
            }
            let label = family_name_of(&face).unwrap_or_else(|| family.clone());
            Some(LocalFontItem { label, family, path: path.clone(), index })
        }).flatten();
        if let Some(item) = found {
            let key = item.family.to_lowercase();
            // 跳过 macOS 以 "." 开头的内部字体与 LastResort 兜底字体（后者缺字全画同一个灰框，不能印提示字）
            if key.starts_with('.') || key == "lastresort" {
                continue;
            }
            match best.get(&key) {
                Some((old_score, _)) if *old_score <= score => {}
                _ => {
                    best.insert(key, (score, item));
                }
            }
        }
    }
    let mut out: Vec<LocalFontItem> = best.into_values().map(|(_, v)| v).collect();
    out.sort_by(|a, b| a.family.to_lowercase().cmp(&b.family.to_lowercase()).then(a.index.cmp(&b.index)));
    out
}

/// 在候选列表里挑「系统默认中文字体」（按平台常见家族优先级匹配；找不到返回 None）。
pub fn system_default_cjk_font(fonts: &[LocalFontItem]) -> Option<LocalFontItem> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &["PingFang SC", "Hiragino Sans GB", "STHeiti"]
    } else if cfg!(target_os = "windows") {
        &["Microsoft YaHei", "DengXian", "SimHei", "SimSun"]
    } else {
        &["Noto Sans CJK SC", "Noto Serif CJK SC", "Source Han Sans SC", "WenQuanYi Micro Hei", "Droid Sans Fallback"]
    };
    for cand in candidates {
        if let Some(f) = fonts.iter().find(|f| f.family.eq_ignore_ascii_case(cand)) {
            return Some(f.clone());
        }
    }
    // 平台首选名找不到时，退到列表里第一个非衬线/黑体家族
    fonts.iter().find(|f| f.family.to_lowercase().contains("noto") || f.family.contains("黑")).cloned()
}

/// 校验并包装一个用户手动选择的字体文件（支持 .ttf / .otf / .ttc，.ttc 默认取第 0 个字体）。
pub fn local_font_from_file(path: &Path) -> Result<LocalFontItem, String> {
    let ext_ok = path.extension()
        .map(|e| matches!(e.to_string_lossy().to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc"))
        .unwrap_or(false);
    if !ext_ok {
        return Err("请选择 .ttf、.otf 或 .ttc 格式的字体文件。".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("读取字体文件失败：{e}"))?;
    let face = Face::parse(&bytes, 0).map_err(|_| "这个文件不是有效的字体文件（无法解析字形数据）。".to_string())?;
    let family = family_name_of(&face).unwrap_or_else(|| {
        path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "本地字体".into())
    });
    Ok(LocalFontItem { label: family.clone(), family, path: path.to_path_buf(), index: 0 })
}

/// 从持久化的项目设置加载提示字体；文件不存在或损坏时返回 Err（调用方回退内置霞鹜文楷并提示）。
pub fn load_prompt_font_data(path: &str, index: u32) -> Result<PromptFontData, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取提示字体失败：{e}"))?;
    Face::parse(&bytes, index).map_err(|_| "提示字体文件内容无法解析".to_string())?;
    Ok(PromptFontData { bytes, index })
}
