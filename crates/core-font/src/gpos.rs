//! OpenType GPOS 表构建：PairPos Format 1 + kern feature（DFLT 与 latn script）。
//! 调整量统一放在左字 valueRecord1.x_advance 上（右字与后续所有字整体平移，不会第三个字错位重叠）。

use std::collections::BTreeMap;

use write_fonts::OffsetMarker;
use write_fonts::tables::gpos::{
    Gpos, PairPos, PairSet, PairValueRecord, PositionLookup, PositionLookupList, ValueRecord,
};
use write_fonts::tables::layout::{
    CoverageTable, Feature, FeatureList, FeatureRecord, LangSys, Lookup, LookupFlag,
    Script, ScriptList, ScriptRecord,
};
use write_fonts::types::{GlyphId, GlyphId16, Tag};

/// 把按 GID 给出的 Kerning 对编译为 GPOS 表。无有效非零对时返回 None（不写空表）。
pub fn build_gpos(kerning_gids: &BTreeMap<(u16, u16), i16>) -> Option<Gpos> {
    // 聚合成 left_gid -> (right_gid -> k)，BTreeMap 自动按键升序满足 OpenType 顺序要求
    let mut by_left: BTreeMap<u16, BTreeMap<u16, i16>> = BTreeMap::new();
    for (&(l, r), &k) in kerning_gids {
        if l == 0 || r == 0 || k == 0 { continue; }
        by_left.entry(l).or_default().insert(r, k);
    }
    if by_left.is_empty() { return None; }

    let mut cover_gids: Vec<GlyphId> = Vec::with_capacity(by_left.len());
    let mut pair_sets: Vec<PairSet> = Vec::with_capacity(by_left.len());
    for (&left_gid, rights) in &by_left {
        cover_gids.push(GlyphId::new(left_gid as u32));
        let records = rights.iter()
            .map(|(&right_gid, &k)| PairValueRecord::new(
                GlyphId16::new(right_gid),
                ValueRecord::new().with_x_advance(k),
                ValueRecord::new(),
            ))
            .collect();
        pair_sets.push(PairSet::new(records));
    }
    let coverage: CoverageTable = cover_gids.into_iter().collect();
    let pair_pos = PairPos::format_1(coverage, pair_sets);

    // 单 Lookup（type = 2 PairPos，PairPos 类型由 LookupSubtable 自动推导写入）、单 Feature（kern）
    let lookup = PositionLookup::Pair(Lookup {
        lookup_flag: LookupFlag::empty(),
        subtables: vec![OffsetMarker::new(pair_pos)],
        mark_filtering_set: None,
    });
    let lookup_list = PositionLookupList {
        lookups: vec![OffsetMarker::new(lookup)],
    };
    let feature_list = FeatureList::new(vec![FeatureRecord::new(
        Tag::new(b"kern"),
        Feature::new(None, vec![0]),
    )]);

    // LangSys::new 的 default 已带 required_feature_index = 0xFFFF；同时挂 DFLT 与 latn（升序）
    let lang_sys = LangSys::new(vec![0]);
    let script_default = Script::new(Some(lang_sys), vec![]);
    let script_list = ScriptList::new(vec![
        ScriptRecord::new(Tag::new(b"DFLT"), script_default.clone()),
        ScriptRecord::new(Tag::new(b"latn"), script_default),
    ]);

    Some(Gpos::new(script_list, feature_list, lookup_list))
}
