use core_model::{
    ConflictPolicy, Project, TemplateCell, TemplateEntry, codepoint_key,
};

fn new_project(dir: &std::path::Path) -> Project {
    Project::create(dir, "阿林的手写", "Alin Handwriting", "AlinHand").unwrap()
}

fn entry(p: &Project, page_index: u32, codepoints: &[char]) -> (String, TemplateEntry) {
    (
        format!("H1-20261226-{}-{:03}", &p.meta.project_id[..4], page_index),
        TemplateEntry {
            project_id: p.meta.project_id.clone(),
            preset_id: "pen_a4".into(),
            cols: 8,
            rows: 10,
            page_index,
            cells: codepoints.iter().enumerate().map(|(i, ch)| TemplateCell {
                row: (i / 8) as u16,
                col: (i % 8) as u16,
                codepoint: *ch as u32,
            }).collect(),
        },
    )
}

fn item(ch: char, svg: &str, sha: &str, page: &str) -> core_model::ImportItem {
    core_model::ImportItem {
        ch,
        svg: svg.to_string(),
        source_pdf_sha256: sha.into(),
        page_id: page.into(),
        preset_id: "pen_a4".into(),
        default_advance: 1000,
    }
}

#[test]
fn codepoint_roundtrip_and_fullwidth_distinct() {
    assert_eq!(codepoint_key('中'), "U+4E2D");
    assert_eq!(codepoint_key('A'), "U+0041");
    assert_eq!(codepoint_key('，'), "U+FF0C");
    assert_eq!(codepoint_key(','), "U+002C");
    assert_ne!(codepoint_key('，'), codepoint_key(','));
    for ch in ['A', '中', '，', ',', '𠀀'] {
        assert_eq!(core_model::parse_codepoint_key(&codepoint_key(ch)), Some(ch));
    }
}

#[test]
fn template_map_append_only_and_atomic_backup_recovery() {
    let tmp = tempfile::tempdir().unwrap();
    let p = new_project(tmp.path());
    let (id1, e1) = entry(&p, 1, &['中', '，']);
    let (id2, e2) = entry(&p, 2, &['A']);

    assert_eq!(p.append_template_pages(vec![(id1.clone(), e1.clone())]).unwrap(), vec![id1.clone()]);
    // 同一内容重复提交是幂等的，不报错也不重复追加
    assert!(p.append_template_pages(vec![(id1.clone(), e1.clone())]).unwrap().is_empty());
    // 同 ID 不同内容被拒绝，且原映射不变
    let (_, mut bad) = entry(&p, 1, &['坏']);
    bad.page_index = 99;
    assert!(p.append_template_pages(vec![(id1.clone(), bad)]).is_err());

    p.append_template_pages(vec![(id2.clone(), e2)]).unwrap();
    let map = p.load_template_map().unwrap();
    assert_eq!(map.len(), 2);
    assert_eq!(map[&id1].cells[0].ch(), Some('中'));

    // 第二次写入已产生 .bak；人为把正式文件写坏后能自动从 .bak 恢复映射
    let map_path = tmp.path().join("templates/template_map.json");
    assert!(map_path.with_file_name("template_map.json.bak").exists());
    std::fs::write(&map_path, b"{ broken").unwrap();
    let recovered: core_model::TemplateMap = core_model::read_json(&map_path).unwrap();
    assert_eq!(recovered.len(), 1, ".bak 是上一次写入前的快照，应包含第 1 页");
    assert!(recovered.contains_key(&id1));
}

#[test]
fn candidate_merge_policies_dedupe_and_preserve_adjustments() {
    let tmp = tempfile::tempdir().unwrap();
    let p = new_project(tmp.path());

    // 首次导入两个非重叠字
    let s1 = p.merge_glyphs(
        vec![item('中', "<svg>A</svg>", "sha1", "P1"), item('文', "<svg>W</svg>", "sha1", "P1")],
        ConflictPolicy::KeepAsCandidate,
    ).unwrap();
    assert_eq!(s1.added_new, 2);

    // 第二次导入重复字：默认保留为候选且不改变当前选用
    let s2 = p.merge_glyphs(vec![item('中', "<svg>A2</svg>", "sha2", "P2")], ConflictPolicy::KeepAsCandidate).unwrap();
    assert_eq!(s2.added_candidate, 1);
    p.update_adjustment('中', Some(980), Some(25), Some(-12), Some(1.05)).unwrap();

    let g1 = p.load_glyphs().unwrap();
    let e = &g1[&codepoint_key('中')];
    assert_eq!(e.candidates.len(), 2);
    assert_eq!(e.candidates[0].id, e.active_id, "新增候选不应挤掉用户当前选用");

    // 切换选用候选时，位置/比例微调保留
    let second_id = e.candidates[1].id.clone();
    assert!(p.set_active_candidate('中', &second_id).unwrap());
    let e_after = p.load_glyphs().unwrap()[&codepoint_key('中')].clone();
    assert_eq!(e_after.active_id, second_id);
    assert_eq!((e_after.advance_width, e_after.offset_x, e_after.offset_y), (980, 25, -12));
    assert!((e_after.scale - 1.05).abs() < 1e-6);

    // 同一来源同一页重复导入：幂等跳过，不新增候选
    let s_dup = p.merge_glyphs(vec![item('中', "<svg>A2</svg>", "sha2", "P2")], ConflictPolicy::KeepAsCandidate).unwrap();
    assert_eq!(s_dup.skipped, 1);
    assert_eq!(p.load_glyphs().unwrap()[&codepoint_key('中')].candidates.len(), 2);

    // Skip 策略不动已有字
    let s_skip = p.merge_glyphs(vec![item('中', "<svg>A3</svg>", "sha3", "P3")], ConflictPolicy::Skip).unwrap();
    assert_eq!(s_skip.skipped, 1);
    assert_eq!(p.load_glyphs().unwrap()[&codepoint_key('中')].candidates.len(), 2);

    // Overwrite 策略替换候选并清理不再引用的旧 SVG 文件
    let old_svgs: Vec<_> = e_after.candidates.iter().map(|c| tmp.path().join(&c.svg_path)).collect();
    assert!(old_svgs.iter().all(|p| p.exists()));
    let s_over = p.merge_glyphs(vec![item('中', "<svg>NEW</svg>", "sha4", "P4")], ConflictPolicy::Overwrite).unwrap();
    assert_eq!(s_over.overwritten, 1);
    assert!(old_svgs.iter().all(|p| !p.exists()), "被覆盖的旧 SVG 孤儿文件应被清理");
    // 非重叠的「文」不受覆盖「中」影响
    assert!(p.load_glyphs().unwrap().contains_key(&codepoint_key('文')));

    // 空格显式登记字宽且无轮廓
    p.ensure_space_glyph(500).unwrap();
    let sp = &p.load_glyphs().unwrap()[&codepoint_key(' ')];
    assert_eq!(sp.advance_width, 500);
    assert!(sp.candidates.is_empty());
}

#[test]
fn old_project_json_without_prompt_font_fields_still_opens() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let raw = std::fs::read_to_string(project.root.join("project.json")).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let obj = v.as_object_mut().unwrap();
    obj.remove("prompt_font_path");
    obj.remove("prompt_font_index");
    obj.remove("prompt_font_label");
    std::fs::write(project.root.join("project.json"), serde_json::to_vec(&v).unwrap()).unwrap();
    let opened = Project::open(&project.root).unwrap();
    assert!(opened.meta.prompt_font_path.is_none());
    assert_eq!(opened.meta.prompt_font_index, 0);
}

#[test]
fn kerning_keys_and_persistence_work_without_colliding_on_commas() {
    use core_model::{KerningData, kerning_key, parse_kerning_key};

    // 逗号、空格、弯引号作为字符时 key 都能无歧义还原
    for (l, r) in [(',', ','), (' ', ','), ('T', '’'), ('“', 'A'), ('中', '.')] {
        let k = kerning_key(l, r);
        assert_eq!(parse_kerning_key(&k), Some((l, r)));
    }
    assert_eq!(parse_kerning_key("不是合法key"), None);
    assert_eq!(parse_kerning_key("U+XXXX U+0041"), None);

    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    // 老项目无 kerning.json 时不生成文件、返回默认空表
    assert!(!project.root.join("kerning.json").exists());
    let loaded0 = project.load_kerning().unwrap();
    assert!(loaded0.enabled && loaded0.auto.is_empty() && loaded0.manual.is_empty());
    assert!(!project.root.join("kerning.json").exists(), "只读加载不应主动创建文件");

    let mut d = KerningData::default();
    d.auto.insert(kerning_key('T', 'o'), -60);
    d.auto.insert(kerning_key('A', 'V'), -50);
    d.manual.insert(kerning_key('T', 'o'), -20); // 手动覆盖自动
    d.manual.insert(kerning_key('A', 'V'), 0);   // 手动归零覆盖自动非零
    project.save_kerning(&d).unwrap();
    assert!(project.root.join("kerning.json.bak").exists() == false, "首次写入没有旧文件可备份");
    let loaded = project.load_kerning().unwrap();
    assert_eq!(loaded, d);
    let eff = loaded.effective_char_pairs();
    assert_eq!(eff.get(&('T', 'o')), Some(&-20));
    assert!(!eff.contains_key(&('A', 'V')), "manual=0 应真正清零 auto 的 -50");
    assert_eq!(loaded.pair_value('T', 'o'), (-20, "手动"));
    assert_eq!(loaded.pair_value('x', 'z'), (0, "未设置"));

    // 第二次保存触发 .bak 原子备份存在
    project.save_kerning(&loaded).unwrap();
    assert!(project.root.join("kerning.json.bak").exists());
}

#[test]
fn kerning_load_recovers_from_bak_and_errors_when_both_corrupt() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let mut d = core_model::KerningData::default();
    d.manual.insert(kerning_key_pub('T', 'o'), -75);
    project.save_kerning(&d).unwrap();
    project.save_kerning(&d).unwrap(); // 第二次写生成含数据的 .bak

    // 模拟主文件被云同步删掉、只剩 .bak：必须恢复 .bak 的 50 组式手动值，而不是空默认表
    std::fs::remove_file(project.root.join("kerning.json")).unwrap();
    let recovered = project.load_kerning().unwrap();
    assert_eq!(recovered.manual.get(&kerning_key_pub('T', 'o')), Some(&-75));

    // 主文件与 .bak 都损坏时必须返回 Err（调用方据此报错不落盘空表毁掉备份）
    std::fs::write(project.root.join("kerning.json"), b"{broken").unwrap();
    std::fs::write(project.root.join("kerning.json.bak"), b"{broken too").unwrap();
    assert!(project.load_kerning().is_err(), "主备皆损坏时应返回 Err 而不是默认空表");
}

fn kerning_key_pub(a: char, b: char) -> String { core_model::kerning_key(a, b) }

#[test]
fn concurrent_glyphs_read_modify_write_never_loses_entries_or_corrupts_json() {
    use std::sync::{Arc, Barrier};
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let svg = "<svg><path d=\"M50 0L350 0L350 500L50 500Z\"/></svg>".to_string();

    // 8 个线程同时写不同的字（读-改-写 glyphs.json），若不加互斥锁会互相覆盖丢条目
    let chars: Vec<char> = "ABCDEFGH".chars().collect();
    let barrier = Arc::new(Barrier::new(chars.len()));
    let handles: Vec<_> = chars.iter().enumerate().map(|(i, &ch)| {
        let p = project.clone();
        let svg = svg.clone();
        let b = barrier.clone();
        std::thread::spawn(move || {
            b.wait();
            p.merge_glyphs(vec![core_model::ImportItem {
                ch, svg,
                source_pdf_sha256: format!("sha-conc-{i}"), page_id: format!("CONC-{i}"),
                preset_id: "test".into(), default_advance: 500,
            }], ConflictPolicy::KeepAsCandidate).unwrap();
        })
    }).collect();
    for h in handles { h.join().unwrap(); }

    // 再并发对 8 个不同字符反复改 advance_width，验证读-改-写互不丢更新
    let barrier2 = Arc::new(Barrier::new(chars.len()));
    let handles2: Vec<_> = chars.iter().enumerate().map(|(i, &ch)| {
        let p = project.clone();
        let b = barrier2.clone();
        std::thread::spawn(move || {
            b.wait();
            for round in 0..5 {
                let adv = 400 + (i as u16) * 30 + round;
                p.update_adjustment(ch, Some(adv), None, None, None).unwrap();
            }
        })
    }).collect();
    for h in handles2 { h.join().unwrap(); }

    let map = project.load_glyphs().expect("并发写后 glyphs.json 必须是合法 JSON");
    assert_eq!(map.len(), 8, "并发 merge 后 8 个字一个都不能丢");
    for (i, &ch) in chars.iter().enumerate() {
        let e = map.get(&core_model::codepoint_key(ch)).unwrap_or_else(|| panic!("缺字 {ch}"));
        assert_eq!(e.advance_width, 400 + (i as u16) * 30 + 4, "并发 update_adjustment 后 {ch} 的字宽不能是别的线程覆盖的值");
    }
}

#[test]
fn batch_adjustment_updates_selected_fields_atomically_and_keeps_same_batch_timestamp() {
    use core_model::{ADJUST_SCALE_MAX, GlyphAdjustUpdate};
    let tmp = tempfile::tempdir().unwrap();
    let p = new_project(tmp.path());
    let svg = "<svg><path d=\"M0 0L10 0L10 10Z\"/></svg>";
    p.merge_glyphs(
        vec![item('中', svg, "sha1", "P1"), item('国', svg, "sha1", "P1"), item('人', svg, "sha1", "P1")],
        ConflictPolicy::KeepAsCandidate,
    ).unwrap();
    let g0 = p.load_glyphs().unwrap();
    // 同一次 merge 的所有候选必须共享同一个 imported_at（时间批次分组的前提）
    assert_eq!(g0["U+4E2D"].candidates[0].imported_at, g0["U+56FD"].candidates[0].imported_at);
    assert_eq!(g0["U+4E2D"].candidates[0].imported_at, g0["U+4EBA"].candidates[0].imported_at);

    let (n, skipped_locked) = p.update_adjustments_batch(&[
        ('中', GlyphAdjustUpdate { advance: None, offset_x: Some(600), offset_y: Some(-800), scale: Some(4.5), locked: None }),
        ('国', GlyphAdjustUpdate { advance: Some(980), offset_x: None, offset_y: None, scale: Some(99.0), locked: None }),
        ('未', GlyphAdjustUpdate { offset_x: Some(10), ..Default::default() }),
    ]).unwrap();
    assert_eq!(n, 2, "不存在的字不计入更新数");
    assert_eq!(skipped_locked, 0);
    let g1 = p.load_glyphs().unwrap();
    let zh = &g1[&codepoint_key('中')];
    assert_eq!((zh.advance_width, zh.offset_x, zh.offset_y, zh.scale), (1000, 600, -800, 4.5), "未指定的 advance 保持原值，超旧范围 600/4.5 不再被旧钳制截断");
    let guo = &g1[&codepoint_key('国')];
    assert_eq!((guo.advance_width, guo.offset_x, guo.offset_y), (980, 0, 0));
    assert!((guo.scale - ADJUST_SCALE_MAX).abs() < 1e-6);
    // 单字接口与批量接口走同一规则
    assert!(p.update_adjustment('人', None, Some(2500), None, None).unwrap());
    assert_eq!(p.load_glyphs().unwrap()[&codepoint_key('人')].offset_x, 2500);
}


#[test]
fn locked_glyph_persists_and_is_hard_protected_from_adjustments() {
    use core_model::GlyphAdjustUpdate;
    let tmp = tempfile::tempdir().unwrap();
    let p = new_project(tmp.path());
    let svg = "<svg><path d=\"M0 0L10 0L10 10Z\"/></svg>";
    p.merge_glyphs(vec![item('中', svg, "s", "P1"), item('国', svg, "s", "P2")], ConflictPolicy::KeepAsCandidate).unwrap();

    // 老 JSON 无 locked 字段反序列化为 false（serde(default) 生效）
    assert!(!p.load_glyphs().unwrap()[&codepoint_key('中')].locked);
    assert_eq!(p.set_locked_batch(&['中'], true).unwrap(), 1);
    let g = p.load_glyphs().unwrap();
    assert!(g[&codepoint_key('中')].locked && !g[&codepoint_key('国')].locked);

    // 单字 update_adjustment 与批量 update_adjustments_batch 对锁定字全部失效，未锁定字照常更新
    assert!(!p.update_adjustment('中', Some(900), Some(50), Some(60), Some(1.5)).unwrap());
    let (changed, skipped) = p.update_adjustments_batch(&[
        ('中', GlyphAdjustUpdate { scale: Some(2.0), offset_x: Some(999), ..Default::default() }),
        ('国', GlyphAdjustUpdate { scale: Some(1.4), ..Default::default() }),
    ]).unwrap();
    assert_eq!((changed, skipped), (1, 1));
    let g2 = p.load_glyphs().unwrap();
    let zh = &g2[&codepoint_key('中')];
    assert_eq!((zh.scale, zh.offset_x, zh.advance_width, zh.locked), (1.0, 0, 1000, true), "锁定字 scale/offset/advance 必须原封不动");
    assert!((g2[&codepoint_key('国')].scale - 1.4).abs() < 1e-6);

    // 显式解锁后可恢复调整
    assert_eq!(p.set_locked_batch(&['中'], false).unwrap(), 1);
    assert!(p.update_adjustment('中', None, Some(50), None, None).unwrap());
}

#[test]
fn update_names_persists_ps_name_keeps_project_id_and_rejects_blank() {
    let tmp = tempfile::tempdir().unwrap();
    let p = new_project(tmp.path());
    let pid_before = p.meta.project_id.clone();

    let renamed = p.update_names("  阿林新字  ", "Alin New Script").unwrap();
    assert_eq!(renamed.meta.family_zh, "阿林新字", "首尾空白应修剪");
    assert_eq!(renamed.meta.family_en, "Alin New Script");
    assert_eq!(renamed.meta.ps_name, "AlinNewScript-Regular");
    assert_eq!(renamed.meta.project_id, pid_before, "改名不能改 project_id，否则已印字帖二维码认不出项目");

    let on_disk = Project::open(&p.root).unwrap();
    assert_eq!(on_disk.meta.family_zh, "阿林新字");
    assert_eq!(on_disk.meta.ps_name, "AlinNewScript-Regular");
    assert_eq!(on_disk.meta.project_id, pid_before);

    // 单边留空用另一边补齐
    let zh_only = on_disk.update_names("只写中文名", "").unwrap();
    assert_eq!(zh_only.meta.family_zh, "只写中文名");
    assert_eq!(zh_only.meta.family_en, "只写中文名");
    // 英文留空时中文若含非 ASCII，ps_name 走 sanitize 兜底而不是空串或含非法字符
    assert!(!zh_only.meta.ps_name.is_empty() && !zh_only.meta.ps_name.contains(' '));

    // 两边全空拒绝且不写盘
    assert!(zh_only.update_names("  ", " ").is_err());
    assert_eq!(Project::open(&p.root).unwrap().meta.family_zh, "只写中文名");
}
