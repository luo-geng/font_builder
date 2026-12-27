//! Kerning 自动估算与 GPOS 编译测试：ttf-parser 回读结构 + HarfBuzz(hb-shape) 真实排版引擎生效断言。

use std::collections::BTreeMap;
use std::process::Command;

use core_font::{FontMetricsInput, GlyphInput, auto_kern_pairs, compile_ttf};
use core_model::{kerning_key, KerningData};
use kurbo::{BezPath, Point, Shape};
use ttf_parser::Face;

fn metrics() -> FontMetricsInput {
    FontMetricsInput {
        family_en: "KernTest".into(), family_zh: "字偶距测试".into(), ps_name: "KernTest-Regular".into(),
        units_per_em: 1000, ascender: 850, descender: -200,
    }
}

fn poly_path(pts: &[(f64, f64)]) -> BezPath {
    let mut b = BezPath::new();
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i == 0 { b.move_to(Point::new(x, y)); } else { b.line_to(Point::new(x, y)); }
    }
    b.close_path();
    b
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> BezPath {
    poly_path(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

fn ellipse_poly(cx: f64, cy: f64, rx: f64, ry: f64) -> BezPath {
    let n = 32;
    let pts: Vec<(f64, f64)> = (0..n).map(|i| {
        let a = std::f64::consts::TAU * i as f64 / n as f64;
        (cx + rx * a.cos(), cy + ry * a.sin())
    }).collect();
    poly_path(&pts)
}

fn gi(ch: char, path: BezPath, adv: u16) -> GlyphInput {
    GlyphInput { ch, outline: Some(path), advance_width: adv, offset_x: 0, offset_y: 0, scale: 1.0 }
}

/// 模拟一套典型比例的手写英文字形夹具（宽字 T 横梁宽 600 但中竖窄、窄字 l 直竖居中）：
fn sample_letter_glyphs() -> Vec<GlyphInput> {
    vec![
        // T：横梁 x∈[0,600] y∈[540,680]，中竖 x∈[230,370] y∈[0,540]，字宽 620
        gi('T', poly_path(&[(0.0, 680.0), (600.0, 680.0), (600.0, 540.0), (370.0, 540.0), (370.0, 0.0), (230.0, 0.0), (230.0, 540.0), (0.0, 540.0)]), 620),
        // l：直竖 x∈[60,140] y∈[0,680]，字宽 200（左右各 60 留白，l+l 自然间隙 120 本来就很合适）
        gi('l', rect(60.0, 0.0, 140.0, 680.0), 200),
        // o：椭圆 cx=250 cy=235 rx=200 ry=235（x∈[50,450]），字宽 540（左右各 ~45 留白）
        gi('o', ellipse_poly(250.0, 235.0, 200.0, 235.0), 540),
        // A：实心斜三角（下宽上窄），字宽 640
        gi('A', poly_path(&[(0.0, 0.0), (640.0, 0.0), (320.0, 700.0)]), 640),
        // V：实心倒三角（上宽下窄），字宽 640
        gi('V', poly_path(&[(0.0, 680.0), (640.0, 680.0), (320.0, 0.0)]), 640),
        // 右弯引号：放在高位的小块，字宽 240
        gi('\'', rect(80.0, 560.0, 170.0, 680.0), 240),
        // 中文字形不应生成 Kerning
        gi('中', rect(80.0, 20.0, 900.0, 800.0), 1000),
    ]
}

#[test]
fn auto_kern_tightens_slanted_and_crossbar_pairs_not_straight_stems() {
    let glyphs = sample_letter_glyphs();
    let auto = auto_kern_pairs(&glyphs);

    let to_k = auto.get(&kerning_key('T', 'o')).copied();
    assert!(matches!(to_k, Some(k) if k < -50), "T+o 横梁下有视觉空洞应明显收紧，实际 {to_k:?}");

    let av_k = auto.get(&kerning_key('A', 'V')).copied();
    assert!(matches!(av_k, Some(k) if k < 0), "A+V 斜边互补应有收紧，实际 {av_k:?}");

    // l+l 自然净空本来就接近目标，不应被大幅收紧（不在 auto 表里或值接近 0）
    let ll_k = auto.get(&kerning_key('l', 'l')).copied().unwrap_or(0);
    assert!(ll_k.abs() < (to_k.unwrap().abs() / 3).max(20), "直竖 l+l 不应被像 T+o 那样大幅收紧: ll_k={ll_k}");

    // 中文全角不参与；白名单标点 T+’ 应能生成
    assert!(!auto.contains_key(&kerning_key('中', '中')));
    assert!(!auto.contains_key(&kerning_key('中', 'o')));
    assert!(auto.contains_key(&kerning_key('T', '\'')), "白名单英文引号 T+' 应生成 Kerning，实际 auto={auto:?}");
}

#[test]
fn compile_ttf_with_gpos_keeps_hmtx_and_outlines_and_hb_shape_applies_pair_kern() {
    let glyphs = sample_letter_glyphs();
    let plain_ttf = compile_ttf(&metrics(), glyphs.clone(), &BTreeMap::new()).unwrap();
    assert!(Face::parse(&plain_ttf, 0).unwrap().raw_face().table(ttf_parser::Tag(u32::from_be_bytes(*b"GPOS"))).is_none(), "无 Kerning 时不应写 GPOS");

    let mut km = BTreeMap::new();
    km.insert(('T', 'o'), -80i16);
    km.insert(('A', 'V'), -50i16);
    let kern_ttf = compile_ttf(&metrics(), glyphs, &km).unwrap();

    let f_plain = Face::parse(&plain_ttf, 0).unwrap();
    let f_kern = Face::parse(&kern_ttf, 0).unwrap();
    assert!(f_kern.raw_face().table(ttf_parser::Tag(u32::from_be_bytes(*b"GPOS"))).is_some(), "非空 Kerning 必须生成 GPOS 表");

    // hmtx 字宽与轮廓完全不变（Kerning 只在 GPOS，不动 advance_width）
    for ch in ['T', 'o', 'A', 'V', 'l'] {
        let g0 = f_plain.glyph_index(ch).unwrap();
        let g1 = f_kern.glyph_index(ch).unwrap();
        assert_eq!(g0, g1, "两次编译 GID 顺序应一致");
        assert_eq!(f_plain.glyph_hor_advance(g0), f_kern.glyph_hor_advance(g1), "Kerning 不得改动 hmtx 字宽 {ch}");
        assert_eq!(f_plain.glyph_bounding_box(g0), f_kern.glyph_bounding_box(g1), "Kerning 不得改动字形 bbox {ch}");
    }

    // HarfBuzz 真实排版引擎验证（本机已装 hb-shape；CI 未装时跳过并提示，与 pdftoppm 测试同策略）
    if Command::new("hb-shape").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("kern_test.ttf");
        std::fs::write(&p, &kern_ttf).unwrap();

        let shape_advance = |extra_args: &[&str], text: &str| -> i32 {
            let mut args: Vec<&str> = vec![p.to_str().unwrap()];
            args.extend_from_slice(extra_args);
            args.push(text);
            let out = Command::new("hb-shape").args(&args).output().expect("运行 hb-shape");
            assert!(out.status.success(), "hb-shape 退出失败: {}", String::from_utf8_lossy(&out.stderr));
            let s = String::from_utf8_lossy(&out.stdout);
            // 输出形如 [glyph=0+552|...]，取第一个 glyph 的 +advance 值（单位 font units）
            let first = s.trim().trim_start_matches('[').split('|').next().unwrap_or("");
            let plus = first.split('+').nth(1).unwrap_or("").trim_end_matches(']').to_string();
            plus.split_whitespace().next().unwrap_or("0").parse::<i32>().unwrap_or_else(|e| panic!("解析 hb-shape 输出 {s} 失败: {e}"))
        };

        let adv_to_on = shape_advance(&[], "To");
        let adv_to_off = shape_advance(&["--features=-kern"], "To");
        assert_eq!(adv_to_on, adv_to_off - 80, "开启 kern 时 T+o 的第一个字步进应比关闭时精确减少 80: on={adv_to_on} off={adv_to_off}");

        // 未配置的字母对 l+T 不受 Kerning 影响
        let adv_lt_on = shape_advance(&[], "lT");
        let adv_lt_off = shape_advance(&["--features=-kern"], "lT");
        assert_eq!(adv_lt_on, adv_lt_off, "未配置 Kerning 的字母对 l+T 不应被改动");
    } else {
        eprintln!("本机未安装 hb-shape，跳过 HarfBuzz 排版引擎实测（开发 Mac 已装必跑）");
    }

    // KerningData enabled=false 时上层传空 map 语义已在 compile 覆盖
    let mut kd = KerningData::default();
    kd.manual.insert(kerning_key('T', 'o'), -80);
    assert_eq!(kd.effective_char_pairs().get(&('T', 'o')), Some(&-80));
}

#[test]
fn auto_kern_handles_vertically_offset_punct_comma_and_quote() {
    // 场景 1（英文半角）：逗号（底 -70 顶 25）与半角撇号 '（底 540 顶 680）垂直不相交但水平可嵌套
    let comma_raw = poly_path(&[(0.0, 0.0), (80.0, 0.0), (80.0, 100.0), (20.0, 60.0), (0.0, 20.0)]);
    let squote_raw = poly_path(&[(0.0, 0.0), (50.0, 0.0), (50.0, 140.0), (0.0, 140.0)]);
    let (p_comma, adv_comma) = core_vector::photo_initial_layout(',', &comma_raw);
    let (p_sq, adv_sq) = core_vector::photo_initial_layout('\'', &squote_raw);
    assert!(p_comma.bounding_box().y1 < p_sq.bounding_box().y0 + 10.0);
    let glyphs1 = vec![
        GlyphInput { ch: ',', outline: Some(p_comma), advance_width: adv_comma, offset_x: 0, offset_y: 0, scale: 1.0 },
        GlyphInput { ch: '\'', outline: Some(p_sq), advance_width: adv_sq, offset_x: 0, offset_y: 0, scale: 1.0 },
    ];
    let auto1 = auto_kern_pairs(&glyphs1);
    let k1 = auto1.get(&kerning_key(',', '\'')).copied();
    assert!(matches!(k1, Some(v) if v < 0), "英文半角逗号与撇号应生成收紧 Kerning，实际 {k1:?} (auto={auto1:?})");

    // 场景 2（中文全角标点挤压）：全角句号「。」与全角右双引号「”」上方空白嵌套
    let fw_dot = poly_path(&[(0.0, 0.0), (160.0, 0.0), (160.0, 150.0), (0.0, 150.0)]);
    let fw_quote = poly_path(&[(0.0, 0.0), (180.0, 0.0), (180.0, 200.0), (0.0, 200.0)]);
    let (p_fw_dot, adv_fw_dot) = core_vector::photo_initial_layout('。', &fw_dot);
    let (p_fw_q, adv_fw_q) = core_vector::photo_initial_layout('”', &fw_quote);
    let glyphs2 = vec![
        GlyphInput { ch: '。', outline: Some(p_fw_dot), advance_width: adv_fw_dot, offset_x: 0, offset_y: 0, scale: 1.0 },
        GlyphInput { ch: '”', outline: Some(p_fw_q), advance_width: adv_fw_q, offset_x: 0, offset_y: 0, scale: 1.0 },
    ];
    let auto2 = auto_kern_pairs(&glyphs2);
    let k2 = auto2.get(&kerning_key('。', '”')).copied();
    assert!(matches!(k2, Some(v) if v < 0), "中文全角句号+后双引号挤压应生成收紧 Kerning，实际 {k2:?} (auto={auto2:?})");
}
