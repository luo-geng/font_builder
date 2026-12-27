use std::collections::BTreeSet;
use core_vector::{hit_stroke_group, point_in_poly, remove_stroke_groups, stroke_groups};
use kurbo::{BezPath, Point, Shape};

fn rect(x0: f64, y0: f64, x1: f64, y1: f64, ccw: bool) -> BezPath {
    let pts = if ccw {
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    } else {
        [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]
    };
    let mut p = BezPath::new();
    p.move_to(pts[0]);
    for &pt in &pts[1..] { p.line_to(pt); }
    p.close_path();
    p
}

fn append(dst: &mut BezPath, src: &BezPath) {
    for el in src.elements() { dst.push(*el); }
}

#[test]
fn groups_pair_holes_with_outer_and_delete_only_selected_stray_dot() {
    // 「口」外框 + 内孔 + 下方一颗孤立杂点
    let mut bez = BezPath::new();
    append(&mut bez, &rect(100.0, 100.0, 500.0, 500.0, true));
    append(&mut bez, &rect(180.0, 180.0, 420.0, 420.0, false));
    append(&mut bez, &rect(280.0, -250.0, 305.0, -225.0, true));

    let groups = stroke_groups(&bez);
    assert_eq!(groups.len(), 2, "口 外框和内孔应归为同一块，下方杂点单独一块");

    // 点在杂点中心或离杂点很近（容差内）都能命中杂点；点在内孔正中不应误选杂点
    let dot_idx = hit_stroke_group(&groups, Point::new(292.0, -238.0), 30.0).expect("应命中杂点");
    let miss_idx = hit_stroke_group(&groups, Point::new(292.0, -212.0), 15.0);
    assert_eq!(miss_idx, Some(dot_idx), "小点给容差时稍偏一点也不难命中");
    let inside_hole = hit_stroke_group(&groups, Point::new(300.0, 300.0), 5.0);
    assert_ne!(inside_hole, Some(dot_idx));

    let mut del = BTreeSet::new();
    del.insert(dot_idx);
    let cleaned = remove_stroke_groups(&bez, &del);
    assert_eq!(stroke_groups(&cleaned).len(), 1);
    let bb = Shape::bounding_box(&cleaned);
    assert!(bb.min_y() >= 99.0, "删完杂点后底边应回到口字底部，实测 {}", bb.min_y());
    assert_eq!(cleaned.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count(), 2, "剩余外框 + 内孔共两条闭合轮廓");
    // 光栅化验证字腔仍空心（非零环绕不因删杂点被破坏）
    let m = core_vector::render_bez_mask(&cleaned, kurbo::Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, 850.0]), 1000, 1050);
    assert_eq!(m.get_pixel(300, 550).0[0], 0, "口字中心字腔应保持空白不被填死");
    assert!(m.get_pixel(140, 550).0[0] > 200, "口字外框笔画应保持实心");

    // 删整个「口」块时外框和内孔一起消失（只剩杂点 1 条轮廓）
    let other = 1 - dot_idx;
    let mut del_kou = BTreeSet::new();
    del_kou.insert(other);
    let only_dot = remove_stroke_groups(&bez, &del_kou);
    let min_move = only_dot.elements().iter().filter(|e| matches!(e, kurbo::PathEl::MoveTo(_))).count();
    assert_eq!(min_move, 1, "删口字块后外框和内孔都消失，只留杂点轮廓，实测 {min_move} 条");
}

#[test]
fn nested_island_and_hole_form_disjoint_partition() {
    // 「回」式三层嵌套：外框(depth0)+中孔(depth1) 一块，内岛(depth2)+内孔(depth3) 另一块
    let mut bez = BezPath::new();
    append(&mut bez, &rect(0.0, 0.0, 600.0, 600.0, true));
    append(&mut bez, &rect(100.0, 100.0, 500.0, 500.0, false));
    append(&mut bez, &rect(200.0, 200.0, 400.0, 400.0, true));
    append(&mut bez, &rect(260.0, 260.0, 340.0, 340.0, false));
    let groups = stroke_groups(&bez);
    assert_eq!(groups.len(), 2, "两层嵌套应分为外框块与内岛块两组");
    let mut del = BTreeSet::new();
    del.insert(0);
    let remain = remove_stroke_groups(&bez, &del);
    let bbs = stroke_groups(&remain);
    assert_eq!(bbs.len(), 1);
    assert!(point_in_poly(Point::new(250.0, 250.0), &[Point::new(200.0, 200.0), Point::new(400.0, 200.0), Point::new(400.0, 400.0), Point::new(200.0, 400.0)]));
}
