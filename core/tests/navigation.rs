mod common;
use common::*;
use memmap_core::grouping::*;
use memmap_core::model::Platform;
use memmap_core::navigation::*;
use memmap_core::squarify::{PlacedNode, Rect, TreeNode};

fn placed(key: &str, is_group: bool, ancestors: &[&str]) -> PlacedNode {
    PlacedNode {
        key: key.into(),
        name: key.into(),
        rect: Rect::ZERO,
        depth: ancestors.len() + 1,
        is_group,
        total: 1,
        compressed: 0,
        record_has_split: None,
        ancestor_keys: ancestors.iter().map(|s| s.to_string()).collect(),
    }
}

fn three() -> TreeNode {
    build_tree(
        &[rec(1, 0, 1), rec(5, 1, 1), rec(6, 5, 1)],
        Platform::Mac,
        Grouping::ProcessTree,
        Mode::Rss,
        false,
    )
}

fn nav(zoom: &[&str], pinned: Option<&str>, hover: Option<&str>) -> Navigation {
    Navigation {
        zoom_path: zoom.iter().map(|s| s.to_string()).collect(),
        pinned_key: pinned.map(str::to_string),
        hover_key: hover.map(str::to_string),
    }
}

#[test]
fn pin_toggles() {
    let mut n = nav(&[], None, Some("pid:2"));
    n.toggle_pin("pid:1");
    assert_eq!(n.details_key(), Some("pid:1"));
    n.toggle_pin("pid:3");
    assert_eq!(n.pinned_key.as_deref(), Some("pid:3"));
    n.toggle_pin("pid:3");
    assert!(n.pinned_key.is_none() && n.details_key() == Some("pid:2"));
}

#[test]
fn select_parent_outside_zoom_zooms_out() {
    let mut n = nav(&["pid:1", "pid:5"], None, None);
    n.select_pid(5, &three());
    assert_eq!(n, nav(&["pid:1"], Some("pid:5"), None));
}

#[test]
fn select_below_zoom_keeps_zoom() {
    let mut n = nav(&["pid:1"], None, None);
    n.select_pid(5, &three());
    assert_eq!(n, nav(&["pid:1"], Some("pid:5"), None));
}

#[test]
fn select_missing_pid_does_nothing() {
    let t = build_tree(
        &[rec(1, 0, 1)],
        Platform::Mac,
        Grouping::ProcessTree,
        Mode::Rss,
        false,
    );
    let mut n = nav(&["pid:1"], Some("pid:1"), None);
    n.select_pid(99, &t);
    assert_eq!(n, nav(&["pid:1"], Some("pid:1"), None));
}

#[test]
fn reconcile_drops_vanished_keys() {
    let t = build_tree(
        &[rec(1, 0, 1)],
        Platform::Mac,
        Grouping::ProcessTree,
        Mode::Rss,
        false,
    );
    let mut n = nav(&["pid:9", "pid:10"], Some("pid:10"), None);
    n.reconcile(&t);
    assert!(n.zoom_path.is_empty() && n.pinned_key.is_none());
}

#[test]
fn reconcile_truncates_at_first_missing_key_and_keeps_pin() {
    let mut n = nav(&["pid:1", "pid:5", "pid:77", "pid:6"], Some("pid:6"), None);
    n.reconcile(&three());
    assert_eq!(n, nav(&["pid:1", "pid:5"], Some("pid:6"), None));
}

#[test]
fn zoom_into_group_appends_ancestors_and_self() {
    let mut n = nav(&["pid:1"], None, None);
    n.zoom_into(&placed("pid:5", true, &["pid:2"]));
    assert_eq!(n.zoom_path, ["pid:1", "pid:2", "pid:5"]);
}

#[test]
fn zoom_into_leaf_goes_to_parent() {
    let mut n = nav(&["pid:1"], None, None);
    n.zoom_into(&placed("pid:6", false, &["pid:5"]));
    assert_eq!(n.zoom_path, ["pid:1", "pid:5"]);
}

#[test]
fn zoom_into_depth_one_leaf_does_nothing() {
    let mut n = nav(&["pid:1"], None, None);
    n.zoom_into(&placed("pid:6", false, &[]));
    assert_eq!(n.zoom_path, ["pid:1"]);
}

#[test]
fn focus_node_follows_path_and_stops_at_missing_key() {
    let t = build_tree(
        &[rec(1, 0, 1), rec(5, 1, 1)],
        Platform::Mac,
        Grouping::ProcessTree,
        Mode::Rss,
        false,
    );
    let path = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(focus_node(&t, &path(&["pid:1"])).id, "pid:1");
    assert_eq!(focus_node(&t, &path(&["pid:1", "nope"])).id, "pid:1");
    assert_eq!(focus_node(&t, &[]).id, "root");
}
