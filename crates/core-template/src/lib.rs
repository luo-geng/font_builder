//! 字帖预设、字符集、不可变页 ID 与模板 PDF 生成。

mod charset;
mod ids;
mod pdf;
pub mod preset;

pub use charset::{
    ascii_punctuation_set, ascii_set, dedupe_writable, digits_set, hanzi_level1, hanzi_level1_all,
    is_writable_char, paginate_chars, zh_punctuation_set,
};
pub use ids::{decode_qr_payload, encode_qr_payload, next_page_id};
pub use pdf::{GeneratedBatch, PROMPT_FONT_TTF, build_template_pdf_bytes, generate_template_pdf};

pub use preset::{all_presets, get_preset, CellToEm, Preset};
