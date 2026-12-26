use core_model::TemplateMap;

use crate::preset::Preset;

pub const QR_PREFIX: &str = "HF1";

/// QR 编码载荷：短、纯 ASCII，模块少方块大，适合 24mm 见方纸面印刷容错。
pub fn encode_qr_payload(proj8: &str, page_id: &str) -> String {
    format!("{QR_PREFIX}|{proj8}|{page_id}")
}

/// 解码 QR 文本 -> `(proj8, page_id)`。非本项目格式或字段不全返回 None。
pub fn decode_qr_payload(text: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = text.trim().split('|').collect();
    if parts.len() != 3 || parts[0] != QR_PREFIX {
        return None;
    }
    let proj8 = parts[1];
    let page_id = parts[2];
    if proj8.len() != 8 || !proj8.chars().all(|c| c.is_ascii_hexdigit()) || page_id.is_empty() {
        return None;
    }
    Some((proj8.to_ascii_lowercase(), page_id.to_string()))
}

/// 生成一个全新的不可变 page_id，保证不在 `existing` 中碰撞。
/// 形如 `H1-20261226-1a2b-007`。
pub fn next_page_id(preset: &Preset, project_id: &str, yyyymmdd: &str, existing: &TemplateMap) -> String {
    let proj4 = project_id.get(..4).unwrap_or("0000").to_ascii_lowercase();
    let prefix = format!("{}-{}-{}-", preset.code, yyyymmdd, proj4);
    let mut max_seq = 0u32;
    for key in existing.keys() {
        if let Some(rest) = key.strip_prefix(&prefix) {
            if let Ok(n) = rest.parse::<u32>() {
                max_seq = max_seq.max(n);
            }
        }
    }
    let mut seq = max_seq + 1;
    loop {
        let candidate = format!("{prefix}{seq:03}");
        if !existing.contains_key(&candidate) {
            return candidate;
        }
        seq += 1;
    }
}
