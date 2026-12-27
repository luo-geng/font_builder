//! 字帖预设、字符集、不可变页 ID 与模板 PDF 生成。

mod charset;
mod ids;
mod pdf;
pub mod preset;
pub mod prompt_font;

pub use charset::{
    ascii_alnum_set, ascii_punct_set, ascii_set, dedupe_writable, hanzi_level1, hanzi_level1_all,
    hanzi_simp_common, hanzi_simp_tgh_all, hanzi_tgh_level2, hanzi_tgh_level3, hanzi_trad_common, hanzi_trad_ext, is_writable_char,
    paginate_chars, symbol_set, zh_punctuation_set,
};
pub use ids::{decode_qr_payload, encode_qr_payload, next_page_id};
pub use pdf::{GeneratedBatch, PROMPT_FONT_TTF, build_template_pdf_bytes, generate_template_pdf};
pub use prompt_font::{
    LocalFontItem, PromptFontData, list_system_cjk_fonts, load_prompt_font_data,
    local_font_from_file, outline_glyph_bez, system_default_cjk_font,
};

pub use preset::{all_presets, get_preset, BRUSH_A4_ID, CellToEm, PATCH_A4_ID, PEN_A4_ID, Preset};
