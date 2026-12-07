use memmap_core::squarify::*;

fn leaf(k: &str, v: i64) -> TreeNode {
    TreeNode::new(k, k, None, v, 0, vec![])
}

fn intersection_area(a: &Rect, b: &Rect) -> f64 {
    let w = a.max_x().min(b.max_x()) - a.x.max(b.x);
    let h = a.max_y().min(b.max_y()) - a.y.max(b.y);
    w.max(0.0) * h.max(0.0)
}

#[test]
fn squarify_tiles_without_overlap() {
    let rect = Rect::new(0.0, 0.0, 400.0, 300.0);
    let values = [500.0, 300.0, 120.0, 50.0, 20.0, 10.0];
    let rects = squarify(&values, rect);
    assert_eq!(rects.len(), values.len());
    let area: f64 = rects.iter().map(|r| r.w * r.h).sum();
    assert!((area - 400.0 * 300.0).abs() < 1.0);
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            assert!(intersection_area(a, b) < 0.5);
        }
    }
    for (r, v) in rects.iter().zip(values) {
        assert!((r.w * r.h / (400.0 * 300.0) - v / 1000.0).abs() < 0.001);
        assert!((r.w / r.h).max(r.h / r.w) < 6.0);
    }
}

#[test]
fn squarify_handles_zero_and_empty() {
    assert!(squarify(&[], Rect::new(0.0, 0.0, 10.0, 10.0)).is_empty());
    let rects = squarify(&[5.0, 0.0], Rect::new(0.0, 0.0, 10.0, 10.0));
    assert!(rects
        .iter()
        .all(|r| !r.w.is_nan() && !r.h.is_nan() && r.w >= 0.0 && r.h >= 0.0));
    assert_eq!(rects[1], Rect::ZERO);
}

#[test]
fn squarify_degenerate_rect_yields_zero_rects() {
    assert_eq!(
        squarify(&[3.0, 2.0, 1.0], Rect::new(0.0, 0.0, 0.0, 10.0)),
        vec![Rect::ZERO; 3]
    );
}

#[test]
fn nested_layout_reserves_header_and_omits_zero() {
    let group = TreeNode::new(
        "app:A",
        "A",
        None,
        0,
        0,
        vec![leaf("pid:1", 60), leaf("pid:2", 40), leaf("pid:3", 0)],
    );
    let root = TreeNode::new("root", "All", None, 0, 0, vec![group, leaf("pid:4", 100)]);
    let placed = layout_treemap(&root, Rect::new(0.0, 0.0, 400.0, 200.0));
    let mut keys: Vec<&str> = placed.iter().map(|p| p.key.as_str()).collect();
    keys.sort();
    assert_eq!(keys, ["app:A", "pid:1", "pid:2", "pid:4"]);
    let g = placed.iter().find(|p| p.key == "app:A").unwrap();
    let p1 = placed.iter().find(|p| p.key == "pid:1").unwrap();
    assert!(p1.rect.y >= g.rect.y + 15.0 && g.rect.contains_rect(&p1.rect));
    assert!(p1.ancestor_keys == ["app:A"] && p1.depth == 2);
    assert!(g.is_group && g.total == 100 && g.depth == 1 && g.ancestor_keys.is_empty());
}

#[test]
fn layout_omits_tiny_rects() {
    let root = TreeNode::new(
        "root",
        "All",
        None,
        0,
        0,
        vec![leaf("big", 1_000_000), leaf("tiny", 1)],
    );
    let placed = layout_treemap(&root, Rect::new(0.0, 0.0, 200.0, 200.0));
    assert_eq!(
        placed.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(),
        ["big"]
    );
}
