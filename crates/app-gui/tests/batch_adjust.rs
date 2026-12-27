use std::time::Duration;

use app_gui::{Step, StudioApp};
use core_model::{ConflictPolicy, ImportItem, codepoint_key};
use gpui_kit::base::Root;
use gpui_kit::test::{TestAppContextExt, TestWindowExt};
use kurbo::BezPath;
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, TestAppContext, Window, WindowHandle, px, size};

fn on_window(handle: &WindowHandle<Root>, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
    let h: AnyWindowHandle = (*handle).into();
    cx.update_window(h, |_root, window, app| f(window, app)).unwrap();
}

fn rect_bez(x0: f64, y0: f64, x1: f64, y1: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((x0, y0));
    p.line_to((x1, y0));
    p.line_to((x1, y1));
    p.line_to((x0, y1));
    p.close_path();
    p
}

fn open_studio_with_glyphs(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<StudioApp>, tempfile::TempDir) {
    cx.update(|app| {
        gpui_kit::init(app);
        app_gui::theme::apply_theme(app);
    });
    let tmp = tempfile::tempdir().unwrap();
    let mut holder = None;
    let handle = cx.open_window(size(px(1200.), px(780.)), |window, cx| {
        let v = cx.new(|cx| StudioApp::new(window, cx));
        holder = Some(v.clone());
        Root::new(v, window, cx)
    });
    let view = holder.unwrap();

    let svg_small = core_vector::write_glyph_svg(&rect_bez(360.0, 140.0, 640.0, 540.0), core_vector::SVG_BASELINE_Y);
    on_window(&handle, cx, |window, app| {
        view.update(app, |this, cx| {
            this.save_dir = tmp.path().to_path_buf();
            this.create_project_at(&tmp.path().join("proj"), vec![], window, cx).unwrap();
            let p = this.project.as_ref().unwrap().as_ref().clone();
            for (ch, sha) in [('中', "shaA"), ('国', "shaA"), ('人', "shaB"), ('大', "shaB")] {
                p.merge_glyphs(vec![ImportItem {
                    ch, svg: svg_small.clone(), source_pdf_sha256: sha.into(),
                    page_id: format!("PAGE-{sha}-{}", ch as u32), preset_id: "pen_a4".into(), default_advance: 1000,
                }], ConflictPolicy::KeepAsCandidate).unwrap();
            }
            this.refresh_from_project();
            this.step = Step::Library;
        });
        window.render_frame(app);
    });
    (handle, view, tmp)
}

#[test]
fn halfwidth_preview_centers_on_its_own_advance_box() {
    // '0' 墨迹 [45, 234]、adv=276：新预览应把字宽中线 adv/2=138 放在画布中心 x=100（200px 画布）
    let bez = rect_bez(45.0, 175.0, 234.0, 427.0);
    let img = app_gui::render_img::render_ink_overlay(&bez, 276, 1.0, 0, 0, 200);
    let mut min_x = u32::MAX;
    let mut max_x = 0u32;
    for (x, _, p) in img.enumerate_pixels() {
        if p.0[3] > 0 {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
        }
    }
    let cx = (min_x + max_x) as f64 / 2.0;
    assert!((cx - 100.0).abs() < 2.0, "半角英文缩略图应按自身字宽居中在画布中央，实测墨迹中心 x={cx}（{min_x}..{max_x}）");

    // 汉字 adv=1000 时行为保持不变
    let hanzi = rect_bez(200.0, 50.0, 800.0, 800.0);
    let h_img = app_gui::render_img::render_ink_overlay(&hanzi, 1000, 1.0, 0, 0, 200);
    let xs: Vec<u32> = h_img.enumerate_pixels().filter(|(_, _, p)| p.0[3] > 0).map(|(x, _, _)| x).collect();
    let h_cx = (xs.iter().min().unwrap() + xs.iter().max().unwrap()) as f64 / 2.0;
    assert!((h_cx - 100.0).abs() < 2.0);
}

#[gpui_kit::test]
async fn unified_selection_batch_and_standardize_without_mode_switch(cx: &mut TestAppContext) {
    let (handle, view, _tmp) = open_studio_with_glyphs(cx);
    let h_any: AnyWindowHandle = handle.into();
    cx.wait_for(h_any, Duration::from_secs(10), |w, app| {
        w.render_frame(app);
        true
    }).await;

    let batches = view.update(cx, |this, _| this.library_batches());
    assert_eq!(batches.len(), 2);
    let b_idx = batches.iter().position(|b| b.key.source_sha == "shaB").unwrap();

    // 不需要任何「多选开关」：先按批次筛选，再点同一条工具栏上的「全选当前」
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click(format!("batch-btn-{b_idx}"), app);
        window.render_frame(app);
        window.click("btn-select-all", app);
        window.render_frame(app);
    });
    assert_eq!(view.read_with(cx, |this, _| this.selected_chars.clone()), ['人', '大'].into_iter().collect(),
        "选批次后「全选当前」只选该批中已手写的字");
    assert_eq!(view.read_with(cx, |this, _| this.single_selected_char()), None, "选中 2 个字时不进入单字检查器");

    // 统一设大小只点选择条上的 btn-standardize-selected
    let zh_before = view.read_with(cx, |this, _| {
        let e = &this.glyphs[&codepoint_key('中')];
        (e.offset_x, e.offset_y, e.scale)
    });
    on_window(&handle, cx, |window, app| {
        window.click("btn-standardize-selected", app);
        window.render_frame(app);
    });
    view.read_with(cx, |this, _| {
        assert_eq!(this.selected_chars.len(), 2, "统一设大小后选择集合保留，方便接着微调或撤销式重选");
        for ch in ['人', '大'] {
            let e = &this.glyphs[&codepoint_key(ch)];
            assert!(e.scale > 1.5 && e.offset_y != 0, "{ch} 应被拉齐为标准大小");
        }
        let ze = &this.glyphs[&codepoint_key('中')];
        assert_eq!((ze.offset_x, ze.offset_y, ze.scale), zh_before, "不在选择集合里的字分毫不动");
        // 落盘与内存完全一致
        let disk = this.project.as_ref().unwrap().load_glyphs().unwrap();
        let d_ren = &disk[&codepoint_key('人')];
        let m_ren = &this.glyphs[&codepoint_key('人')];
        assert_eq!((d_ren.offset_x, d_ren.offset_y, d_ren.scale, d_ren.advance_width),
                   (m_ren.offset_x, m_ren.offset_y, m_ren.scale, m_ren.advance_width));
    });

    // 多选时右侧常驻控制条直接可用：把选中 2 字的高低统一 +120，未选中的 中 不动
    assert_eq!(view.read_with(cx, |this, _| this.single_selected_char()), None, "多选不进入单字检查器");
    let oy_before = view.read_with(cx, |this, _| this.glyphs[&codepoint_key('人')].offset_y);
    view.update(cx, |this, cx| this.apply_batch_offset_delta(0, 120, cx));
    assert_eq!(view.read_with(cx, |this, _| this.glyphs[&codepoint_key('人')].offset_y), oy_before + 120);

    // 清空选择 -> 点选 1 个字 -> 单字检查器出现（single_selected_char = 该字），点同一个主按钮只改这 1 个字
    on_window(&handle, cx, |window, app| {
        window.click("btn-clear-selection", app);
        window.render_frame(app);
    });
    assert!(view.read_with(cx, |this, _| this.selected_chars.is_empty()));

    view.update(cx, |this, cx| {
        this.toggle_char_selection('国', cx);
        cx.notify();
    });
    view.update(cx, |this, cx| {
        // 缺字（池中有、字库未写）：'鑫' 未写在 glyphs 中
        this.toggle_char_selection('鑫', cx);
        cx.notify();
    });
    assert_eq!(view.read_with(cx, |this, _| this.single_selected_char()), Some('国'), "缺字不进选择集合，仍只选中国");

    let zh_before2 = view.read_with(cx, |this, _| {
        let e = &this.glyphs[&codepoint_key('中')];
        (e.offset_x, e.offset_y, e.scale)
    });
    on_window(&handle, cx, |window, app| {
        window.render_frame(app);
        window.click("btn-standardize-selected", app);
        window.render_frame(app);
    });
    view.read_with(cx, |this, _| {
        assert_ne!(this.glyphs[&codepoint_key('国')].scale, 1.0, "只选中 国 时主按钮也作用于它");
        let ze = &this.glyphs[&codepoint_key('中')];
        assert_eq!((ze.offset_x, ze.offset_y, ze.scale), zh_before2);
    });

    // 再次点击已选中的字格对应方法即取消勾选
    view.update(cx, |this, cx| this.toggle_char_selection('国', cx));
    assert_eq!(view.read_with(cx, |this, _| this.selected_chars.len()), 0);
}
