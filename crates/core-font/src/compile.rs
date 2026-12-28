use std::collections::BTreeMap;

use kurbo::{BezPath, Point};
use write_fonts::types::{FWord, Fixed, GlyphId, NameId, Tag, UfWord, Version16Dot16};
use crate::gpos::build_gpos;
use write_fonts::{
    FontBuilder, OffsetMarker,
    tables::{
        cmap::Cmap,
        glyf::{Bbox, Glyph, GlyfLocaBuilder, SimpleGlyph},
        head::Head,
        hhea::Hhea,
        hmtx::{Hmtx, LongMetric},
        loca::LocaFormat,
        maxp::Maxp,
        name::{Name, NameRecord},
        os2::{Os2, SelectionFlags},
        post::Post,
    },
};

use crate::convert::{apply_adjustment, to_quadratic_bezpath};

#[derive(Debug, Clone)]
pub struct FontMetricsInput {
    pub family_en: String,
    pub family_zh: String,
    pub ps_name: String,
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
}

#[derive(Debug, Clone)]
pub struct GlyphInput {
    pub ch: char,
    /// 已映射到 Y-up 字身坐标（基线 y=0）的轮廓；None 表示无轮廓字（如空格）。
    pub outline: Option<BezPath>,
    pub advance_width: u16,
    pub offset_x: i16,
    pub offset_y: i16,
    pub scale: f32,
}

impl GlyphInput {
    pub fn from_entry(ch: char, outline: Option<BezPath>, entry: &core_model::GlyphEntry) -> Self {
        Self {
            ch, outline,
            advance_width: entry.advance_width,
            offset_x: entry.offset_x,
            offset_y: entry.offset_y,
            scale: entry.scale,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FontError {
    #[error("字体名称或坐标超出 TTF 可表示范围: {0}")]
    Bounds(String),
    #[error("轮廓转换失败: {0}")]
    Outline(String),
    #[error("cmap 映射冲突: {0}")]
    Cmap(String),
    #[error("字体表编译失败: {0}")]
    Build(String),
}

fn dot_notdef_outline() -> BezPath {
    // 标准空心矩形框作 .notdef：外轮廓逆时针、内轮廓顺时针（非零环绕相消成空心）
    let mut p = BezPath::new();
    p.move_to(Point::new(60.0, 0.0));
    p.line_to(Point::new(160.0, 0.0));
    p.line_to(Point::new(160.0, 700.0));
    p.line_to(Point::new(60.0, 700.0));
    p.close_path();

    p.move_to(Point::new(80.0, 20.0));
    p.line_to(Point::new(80.0, 680.0));
    p.line_to(Point::new(140.0, 680.0));
    p.line_to(Point::new(140.0, 20.0));
    p.close_path();
    p
}

fn i16_checked(v: f64, what: &str) -> Result<i16, FontError> {
    let r = v.round();
    if r < i16::MIN as f64 || r > i16::MAX as f64 {
        return Err(FontError::Bounds(format!("{what} 坐标 {r} 超出 i16 范围")));
    }
    Ok(r as i16)
}

pub(crate) fn u16_advance(v: u16) -> u16 { v.clamp(50, 32767) }

/// 编译期累计的全局字形统计（喂给 head/hhea/maxp/OS2 的公共极值与均值来源）。
struct GlyphStats {
    bbox_union: Bbox,
    max_points: usize,
    max_contours: usize,
    min_lsb: i32,
    min_rsb: i32,
    max_x_extent: i32,
    max_adv: u16,
    adv_sum_nonzero: u32,
    adv_count_nonzero: u32,
    max_top_y: i32,
    min_bottom_y: i32,
}

impl GlyphStats {
    fn from_notdef(nd: &SimpleGlyph, metrics: &FontMetricsInput) -> Self {
        Self {
            bbox_union: nd.bbox,
            max_points: nd.contours.iter().map(|c| c.len()).sum::<usize>(),
            max_contours: nd.contours.len(),
            min_lsb: nd.bbox.x_min as i32,
            min_rsb: 500 - nd.bbox.x_max as i32,
            max_x_extent: nd.bbox.x_max as i32,
            max_adv: 500,
            adv_sum_nonzero: 500,
            adv_count_nonzero: 1,
            max_top_y: metrics.ascender as i32,
            min_bottom_y: metrics.descender as i32,
        }
    }

    /// 记录一个字形，返回它的 lsb（空字形 lsb 记 0）。字宽极值与均值统计对空字形同样计入。
    fn record(&mut self, glyph: &Glyph, n_points: usize, n_contours: usize, adv: u16) -> Result<i16, FontError> {
        let lsb = match glyph.bbox() {
            Some(b) => {
                i16_checked(b.y_max as f64, "y_max")?;
                self.max_points = self.max_points.max(n_points);
                self.max_contours = self.max_contours.max(n_contours);
                self.bbox_union = self.bbox_union.union(b);
                self.min_lsb = self.min_lsb.min(b.x_min as i32);
                self.min_rsb = self.min_rsb.min(adv as i32 - b.x_max as i32);
                self.max_x_extent = self.max_x_extent.max(b.x_max as i32);
                self.max_top_y = self.max_top_y.max(b.y_max as i32);
                self.min_bottom_y = self.min_bottom_y.min(b.y_min as i32);
                b.x_min
            }
            None => 0,
        };
        self.max_adv = self.max_adv.max(adv);
        if adv > 0 {
            self.adv_sum_nonzero += adv as u32;
            self.adv_count_nonzero += 1;
        }
        Ok(lsb)
    }
}

/// 单个输入字形的二次曲线化与 glyf 字形构造，返回 (字形, 点数, 轮廓数)。
/// 坐标约定：`g.outline` 来自 `svg_to_bez`，读盘时已按 `baseline - y` 从 SVG（Y 向下、基线默认 850）翻成
/// em 坐标（Y 向上、基线 y=0、字身约 +850），因此这里**直接**交给 TrueType 不能再翻转一次（翻了字就倒立）。
/// 相邻二次控制点之间的隐含 on-curve 中点与 on-curve 标志由 `write-fonts` 的 `SimpleGlyph::from_bezpath` 生成；
/// 外轮廓与内孔绕行方向相反，按非零环绕规则 `o`/`口`/`日` 的字腔保持空心。
fn build_glyph_outline(g: &GlyphInput) -> Result<(Glyph, usize, usize), FontError> {
    let Some(bez) = &g.outline else { return Ok((Glyph::Empty, 0, 0)) };
    if bez.elements().is_empty() { return Ok((Glyph::Empty, 0, 0)); }
    let adjusted = apply_adjustment(bez, g.scale, g.offset_x, g.offset_y);
    let qbez = to_quadratic_bezpath(&adjusted, 0.5);
    if qbez.elements().is_empty() { return Ok((Glyph::Empty, 0, 0)); }
    let mut sg = SimpleGlyph::from_bezpath(&qbez).map_err(|e| FontError::Outline(format!("U+{:X}: {e:?}", g.ch as u32)))?;
    sg.overlaps = true;
    let n_points = sg.contours.iter().map(|c| c.len()).sum::<usize>();
    let n_contours = sg.contours.len();
    Ok((Glyph::Simple(sg), n_points, n_contours))
}

struct GlyfBuild {
    builder: GlyfLocaBuilder,
    metrics_h: Vec<LongMetric>,
    char_to_gid: BTreeMap<char, u16>,
    stats: GlyphStats,
}

/// 阶段一：准备排序后的码点（补齐两个空格）、写入 GID 0 `.notdef` 并逐字生成 glyf 轮廓与水平度量。
fn build_glyf_stage(metrics: &FontMetricsInput, glyphs: Vec<GlyphInput>) -> Result<GlyfBuild, FontError> {
    let mut sorted = BTreeMap::<u32, GlyphInput>::new();
    for g in glyphs {
        sorted.insert(g.ch as u32, g);
    }
    // 始终确保半角空格在 cmap 与 hmtx 中（即使从未写过空格样本）
    sorted.entry(' ' as u32).or_insert(GlyphInput {
        ch: ' ', outline: None, advance_width: core_model::default_advance_fallback(' '), offset_x: 0, offset_y: 0, scale: 1.0,
    });
    // 全角空格 U+3000 无轮廓但必须有 1000 字宽映射（中文缩进常用，缺失会在排版中显示为 .notdef 方框）
    sorted.entry('\u{3000}' as u32).or_insert(GlyphInput {
        ch: '\u{3000}', outline: None, advance_width: core_model::default_advance_fallback('\u{3000}'), offset_x: 0, offset_y: 0, scale: 1.0,
    });

    let mut builder = GlyfLocaBuilder::new();
    // GID 0: .notdef
    let nd_bez = to_quadratic_bezpath(&dot_notdef_outline(), 0.5);
    let nd_simple = SimpleGlyph::from_bezpath(&nd_bez).map_err(|e| FontError::Outline(format!("{e:?}")))?;
    builder.add_glyph(&Glyph::Simple(nd_simple.clone())).map_err(|e| FontError::Build(format!("{e:?}")))?;

    let mut metrics_h: Vec<LongMetric> = vec![LongMetric::new(500, nd_simple.bbox.x_min)];
    // char 升序即码点升序，直接兼作 Cmap 映射表、OS/2 首尾码点来源与 GPOS 的 GID 查找表
    let mut char_to_gid: BTreeMap<char, u16> = BTreeMap::new();
    let mut stats = GlyphStats::from_notdef(&nd_simple, metrics);

    for (idx, (_, g)) in sorted.into_iter().enumerate() {
        let gid_val = (idx + 1) as u32;
        let adv = u16_advance(g.advance_width);
        let (glyph, n_points, n_contours) = build_glyph_outline(&g)?;
        let lsb = stats.record(&glyph, n_points, n_contours, adv)?;

        metrics_h.push(LongMetric::new(adv, lsb));
        builder.add_glyph(&glyph).map_err(|e| FontError::Build(format!("GID {gid_val}: {e:?}")))?;
        char_to_gid.insert(g.ch, gid_val as u16);
    }

    Ok(GlyfBuild { builder, metrics_h, char_to_gid, stats })
}

fn build_head(metrics: &FontMetricsInput, stats: &GlyphStats, loca_format: LocaFormat) -> Head {
    let mut head = Head::default();
    head.units_per_em = metrics.units_per_em;
    head.font_revision = Fixed::from_f64(1.0);
    head.lowest_rec_ppem = 8;
    head.x_min = stats.bbox_union.x_min;
    head.y_min = stats.bbox_union.y_min;
    head.x_max = stats.bbox_union.x_max;
    head.y_max = stats.bbox_union.y_max;
    head.index_to_loc_format = match loca_format {
        LocaFormat::Short => 0,
        LocaFormat::Long => 1,
    };
    head
}

fn build_hhea(metrics: &FontMetricsInput, stats: &GlyphStats, num_glyphs: usize) -> Hhea {
    Hhea {
        ascender: FWord::new(metrics.ascender),
        descender: FWord::new(metrics.descender),
        line_gap: FWord::new(40),
        advance_width_max: UfWord::new(stats.max_adv),
        min_left_side_bearing: FWord::new(stats.min_lsb.clamp(i16::MIN as i32, i16::MAX as i32) as i16),
        min_right_side_bearing: FWord::new(stats.min_rsb.clamp(i16::MIN as i32, i16::MAX as i32) as i16),
        x_max_extent: FWord::new(stats.max_x_extent.clamp(i16::MIN as i32, i16::MAX as i32) as i16),
        caret_slope_rise: 1,
        caret_slope_run: 0,
        caret_offset: 0,
        number_of_h_metrics: num_glyphs as u16,
    }
}

fn build_maxp(stats: &GlyphStats, num_glyphs: usize) -> Maxp {
    // maxp 1.0 需填写所有点/轮廓上限字段，供 macOS Font Book 预分配校验
    let mut maxp = Maxp::new(num_glyphs as u16);
    maxp.max_points = Some(stats.max_points.min(u16::MAX as usize) as u16);
    maxp.max_contours = Some(stats.max_contours.min(u16::MAX as usize) as u16);
    maxp.max_composite_points = Some(0);
    maxp.max_composite_contours = Some(0);
    maxp.max_zones = Some(2);
    maxp.max_twilight_points = Some(0);
    maxp.max_storage = Some(0);
    maxp.max_function_defs = Some(0);
    maxp.max_instruction_defs = Some(0);
    maxp.max_stack_elements = Some(0);
    maxp.max_size_of_instructions = Some(0);
    maxp.max_component_elements = Some(0);
    maxp.max_component_depth = Some(0);
    maxp
}

fn build_os2(metrics: &FontMetricsInput, stats: &GlyphStats, char_to_gid: &BTreeMap<char, u16>) -> Os2 {
    let mut os2 = Os2::default();
    os2.x_avg_char_width = (stats.adv_sum_nonzero / stats.adv_count_nonzero) as i16;
    os2.us_weight_class = 400;
    os2.us_width_class = 5;
    os2.fs_type = 0; // Installable Embedding：用户可自由安装与嵌入
    os2.y_strikeout_size = 50;
    os2.y_strikeout_position = 300;
    os2.panose_10 = [2, 0, 5, 3, 0, 0, 0, 0, 0, 0];
    os2.ach_vend_id = Tag::new(b"HWFT");
    os2.fs_selection = SelectionFlags::REGULAR;
    os2.us_first_char_index = char_to_gid.keys().next().map(|&c| (c as u32).min(0xFFFF) as u16).unwrap_or(32);
    os2.us_last_char_index = char_to_gid.keys().next_back().map(|&c| (c as u32).min(0xFFFF) as u16).unwrap_or(32);
    os2.s_typo_ascender = metrics.ascender;
    os2.s_typo_descender = metrics.descender;
    os2.s_typo_line_gap = 40;
    os2.us_win_ascent = (stats.max_top_y.max(metrics.ascender as i32) as u32).min(u16::MAX as u32) as u16;
    os2.us_win_descent = (-stats.min_bottom_y.min(metrics.descender as i32) as u32).min(u16::MAX as u32) as u16;
    os2.ul_code_page_range_1 = Some(0x0004_0001); // bit0 Latin1 + bit18 CP936 (GB2312 简体中文)
    os2.ul_code_page_range_2 = Some(0);
    os2.sx_height = Some(480);
    os2.s_cap_height = Some(700);
    os2.us_default_char = Some(0);
    os2.us_break_char = Some(32);
    os2.us_max_context = Some(1);
    os2
}

fn build_post() -> Post {
    let mut post = Post::default();
    post.version = Version16Dot16::VERSION_3_0; // format 3：无 glyph name 表，现代 TTF 标准做法
    post.italic_angle = Fixed::from_f64(0.0);
    post.underline_position = FWord::new(-100);
    post.underline_thickness = FWord::new(50);
    post.num_glyphs = None;
    post.glyph_name_index = None;
    post.string_data = None;
    post
}

fn build_cmap(char_to_gid: &BTreeMap<char, u16>) -> Result<Cmap, FontError> {
    Cmap::from_mappings(char_to_gid.iter().map(|(&c, &g)| (c, GlyphId::new(g as u32))))
        .map_err(|e| FontError::Cmap(format!("{e:?}")))
}

/// 把字符 Kerning 对映射为 GID 对并挂载 GPOS 表（不在字库里的字符对自动跳过，绝不改动 hmtx 字宽）。
fn add_gpos_table(fb: &mut write_fonts::FontBuilder<'_>, char_to_gid: &BTreeMap<char, u16>, kerning: &BTreeMap<(char, char), i16>) -> Result<(), FontError> {
    if kerning.is_empty() { return Ok(()); }
    let mut gid_pairs: BTreeMap<(u16, u16), i16> = BTreeMap::new();
    for (&(l, r), &k) in kerning {
        if let (Some(&lg), Some(&rg)) = (char_to_gid.get(&l), char_to_gid.get(&r)) {
            gid_pairs.insert((lg, rg), k);
        }
    }
    if let Some(gpos) = build_gpos(&gid_pairs) {
        fb.add_table(&gpos).map_err(|e| FontError::Build(format!("GPOS: {e:?}")))?;
    }
    Ok(())
}

/// 编译完整的 TrueType 字体字节流。
/// `kerning` 为 (左字符, 右字符) -> X 方向微调值（负数收紧、正数拉开，单位 font units）；空 map 时不写 GPOS 表。
/// 约定：Glyph ID 0 恒为 `.notdef`；U+0020 始终有字宽；cmap 同时含 format 4 与 12。
pub fn compile_ttf(
    metrics: &FontMetricsInput,
    glyphs: Vec<GlyphInput>,
    kerning: &std::collections::BTreeMap<(char, char), i16>,
) -> Result<Vec<u8>, FontError> {
    let built = build_glyf_stage(metrics, glyphs)?;
    let num_glyphs = built.metrics_h.len();
    let (glyf, loca, loca_format) = built.builder.build();

    let head = build_head(metrics, &built.stats, loca_format);
    let hhea = build_hhea(metrics, &built.stats, num_glyphs);
    let maxp = build_maxp(&built.stats, num_glyphs);
    let os2 = build_os2(metrics, &built.stats, &built.char_to_gid);
    let name = Name::new(build_name_records(metrics));
    let post = build_post();
    let cmap = build_cmap(&built.char_to_gid)?;
    let hmtx = Hmtx::new(built.metrics_h, Vec::new());

    let mut fb = FontBuilder::new();
    fb.add_table(&head).map_err(|e| FontError::Build(format!("head: {e:?}")))?
        .add_table(&hhea).map_err(|e| FontError::Build(format!("hhea: {e:?}")))?
        .add_table(&maxp).map_err(|e| FontError::Build(format!("maxp: {e:?}")))?
        .add_table(&os2).map_err(|e| FontError::Build(format!("OS/2: {e:?}")))?
        .add_table(&hmtx).map_err(|e| FontError::Build(format!("hmtx: {e:?}")))?
        .add_table(&cmap).map_err(|e| FontError::Build(format!("cmap: {e:?}")))?
        .add_table(&loca).map_err(|e| FontError::Build(format!("loca: {e:?}")))?
        .add_table(&glyf).map_err(|e| FontError::Build(format!("glyf: {e:?}")))?
        .add_table(&name).map_err(|e| FontError::Build(format!("name: {e:?}")))?
        .add_table(&post).map_err(|e| FontError::Build(format!("post: {e:?}")))?;

    add_gpos_table(&mut fb, &built.char_to_gid, kerning)?;
    Ok(fb.build())
}

fn push_name(v: &mut Vec<NameRecord>, platform: u16, enc: u16, lang: u16, id: NameId, text: &str) {
    v.push(NameRecord::new(platform, enc, lang, id, OffsetMarker::new(text.to_string())));
}

fn build_name_records(m: &FontMetricsInput) -> Vec<NameRecord> {
    let ps = if m.ps_name.is_ascii() && !m.ps_name.contains(' ') { m.ps_name.clone() } else { "HandwritingFont-Regular".into() };
    let mac_en = if m.family_en.is_ascii() { m.family_en.as_str() } else { ps.split('-').next().unwrap_or("HandwritingFont") };
    let mut v = Vec::new();

    for (lang, fam, full) in [
        (0x0409u16, m.family_en.as_str(), format!("{} Regular", m.family_en)),
        (0x0804u16, m.family_zh.as_str(), format!("{} Regular", m.family_zh)),
    ] {
        push_name(&mut v, 3, 1, lang, NameId::FAMILY_NAME, fam);
        push_name(&mut v, 3, 1, lang, NameId::SUBFAMILY_NAME, "Regular");
        push_name(&mut v, 3, 1, lang, NameId::UNIQUE_ID, &format!("{ps};1.0"));
        push_name(&mut v, 3, 1, lang, NameId::FULL_NAME, &full);
        push_name(&mut v, 3, 1, lang, NameId::POSTSCRIPT_NAME, &ps);
    }

    // Mac (1,0) 用 ASCII/MacRoman 可编码字符串，避免中文转 MacRoman 失败
    push_name(&mut v, 1, 0, 0, NameId::FAMILY_NAME, mac_en);
    push_name(&mut v, 1, 0, 0, NameId::SUBFAMILY_NAME, "Regular");
    push_name(&mut v, 1, 0, 0, NameId::FULL_NAME, &format!("{mac_en} Regular"));
    push_name(&mut v, 1, 0, 0, NameId::POSTSCRIPT_NAME, &ps);

    // write-fonts 要求按 (platform, encoding, language, name_id) 严格排序
    v.sort_by_key(|r| (r.platform_id, r.encoding_id, r.language_id, r.name_id));
    v
}
