use memmap_core::app::{effects, Action, AppState, Settings, Tone};
use memmap_core::demo;
use memmap_core::grouping::{Grouping, Mode};
use memmap_core::model::Platform;

fn demo_app(settings: Settings) -> AppState {
    let mut app = AppState::new(settings);
    app.dispatch(Action::SetViewport {
        width: 1000.0,
        height: 700.0,
    });
    app.apply_snapshot(demo::snapshot());
    app
}

fn center_of(app: &AppState, key: &str) -> (f64, f64) {
    let b = app
        .scene()
        .boxes
        .into_iter()
        .find(|b| b.key == key)
        .unwrap_or_else(|| panic!("{key} not drawn"));
    (b.rect.x + b.rect.w / 2.0, b.rect.y + b.rect.h - 3.0)
}

#[test]
fn scene_covers_demo_and_labels_big_boxes() {
    let app = demo_app(Settings::default());
    let scene = app.scene();
    assert!(scene.boxes.len() > 20);
    let browser = scene.boxes.iter().find(|b| b.key == "app:Browser").unwrap();
    assert!(browser.is_group && browser.depth == 1);
    assert!(browser.title.as_deref().unwrap().starts_with("Browser · "));
    assert!(browser.title.as_deref().unwrap().ends_with("(10)"));
    for b in &scene.boxes {
        assert!(
            b.rect.x >= 0.0
                && b.rect.max_x() <= 1000.0
                && b.rect.y >= 0.0
                && b.rect.max_y() <= 700.0
        );
        assert!(b.fill.iter().all(|c| (0.0..=1.0).contains(c)));
        assert!((0.0..=1.0).contains(&b.compressed_fraction));
    }
    assert!(scene.boxes.iter().any(|b| b.compressed_fraction > 0.0));
}

#[test]
fn children_share_their_top_level_hue() {
    let app = demo_app(Settings::default());
    let scene = app.scene();
    let group = scene.boxes.iter().find(|b| b.key == "app:Browser").unwrap();
    let child = scene.boxes.iter().find(|b| b.key == "pid:502").unwrap();
    // Same hue, lighter: the child's channels keep the same order.
    let order = |c: [f64; 3]| {
        let mut idx = [0, 1, 2];
        idx.sort_by(|&a, &b| c[a].partial_cmp(&c[b]).unwrap());
        idx
    };
    assert_eq!(order(group.fill), order(child.fill));
    assert!(child.fill.iter().sum::<f64>() > group.fill.iter().sum::<f64>());
}

#[test]
fn hover_click_and_double_click_zoom() {
    let mut app = demo_app(Settings::default());
    let (x, y) = center_of(&app, "pid:502");
    assert_eq!(app.dispatch(Action::Hover { x, y }), effects::PANEL);
    assert_eq!(app.panel().hover_key.as_deref(), Some("pid:502"));
    assert_eq!(
        app.dispatch(Action::Hover { x, y }),
        0,
        "same box again changes nothing"
    );

    assert_eq!(
        app.dispatch(Action::Click { x, y, count: 1 }),
        effects::PANEL
    );
    let panel = app.panel();
    assert_eq!(panel.pinned_key.as_deref(), Some("pid:502"));
    let details = panel.details.unwrap();
    assert!(details.pinned && details.process.as_ref().unwrap().owner_text == "uid 501");
    assert!(details.process.unwrap().parent_selectable);

    let bits = app.dispatch(Action::Click { x, y, count: 2 });
    assert_eq!(bits, effects::SCENE | effects::PANEL);
    assert_eq!(app.navigation.zoom_path, ["app:Browser"]);
    let crumbs = app.panel().breadcrumbs;
    assert_eq!(crumbs.len(), 2);
    assert!(
        crumbs[0].title.starts_with("All processes (") && crumbs[1].title.starts_with("Browser (")
    );

    assert_eq!(
        app.dispatch(Action::ZoomTo { depth: 0 }),
        effects::SCENE | effects::PANEL
    );
    assert!(app.navigation.zoom_path.is_empty());
    assert_eq!(app.dispatch(Action::ZoomTo { depth: 0 }), 0);
}

#[test]
fn settings_changes_report_effects() {
    let mut app = demo_app(Settings::default());
    let bits = app.dispatch(Action::SetMode {
        mode: Mode::SharedSplit,
    });
    assert_eq!(
        bits,
        effects::SCENE | effects::PANEL | effects::SAVE_SETTINGS | effects::REFRESH_NOW
    );
    assert!(app.wants_split());
    assert_eq!(
        app.dispatch(Action::SetMode {
            mode: Mode::SharedSplit
        }),
        0
    );
    let bits = app.dispatch(Action::SetMode {
        mode: Mode::Footprint,
    });
    assert_ne!(
        bits & effects::REFRESH_NOW,
        0,
        "leaving shared split refreshes without the slow walk"
    );
    assert_eq!(
        app.dispatch(Action::SetGrouping {
            grouping: Grouping::ProcessTree
        }),
        effects::SCENE | effects::PANEL | effects::SAVE_SETTINGS
    );
    assert_eq!(
        app.dispatch(Action::SetInterval { value: 0.1 }),
        0,
        "below the minimum is ignored"
    );
    assert_eq!(
        app.dispatch(Action::SetInterval { value: 10.0 }),
        effects::PANEL | effects::SAVE_SETTINGS | effects::RESCHEDULE
    );
    assert_eq!(
        app.dispatch(Action::SetPaused { value: true }),
        effects::PANEL | effects::RESCHEDULE
    );
    assert!(app.panel().status.text.ends_with("paused"));
    assert_eq!(
        app.dispatch(Action::SetPaused { value: false }),
        effects::PANEL | effects::RESCHEDULE | effects::REFRESH_NOW
    );
}

#[test]
fn compressed_toggle_follows_mode_and_platform() {
    let mut app = demo_app(Settings::default());
    let t = app.panel().compressed_toggle;
    assert!(t.enabled && t.checked && t.help.is_none());
    app.dispatch(Action::SetIncludeCompressed { value: false });
    app.dispatch(Action::SetMode {
        mode: Mode::Footprint,
    });
    let t = app.panel().compressed_toggle;
    assert!(!t.enabled && t.checked && t.help.is_some());

    let mut win = demo::snapshot();
    win.platform = Platform::Windows;
    app.apply_snapshot(win);
    let panel = app.panel();
    assert!(!panel.compressed_toggle.enabled && !panel.compressed_toggle.checked);
    assert_eq!(panel.modes[2].label, "Commit");
    assert!(panel.status.text.contains("page file"));
}

#[test]
fn shared_split_details_and_uninspected_outline() {
    let mut app = demo_app(Settings {
        mode: Mode::SharedSplit,
        ..Settings::default()
    });
    app.apply_snapshot(demo::snapshot());
    let scene = app.scene();
    // Root-owned processes have no split figures in the demo.
    assert!(scene.boxes.iter().any(|b| b.uninspected));
    assert!(
        !scene
            .boxes
            .iter()
            .find(|b| b.key == "pid:502")
            .unwrap()
            .uninspected
    );
    app.dispatch(Action::SelectPid { pid: 502 });
    let rows = app.panel().details.unwrap().rows;
    let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    assert!(
        labels.contains(&"Shared, its split") && labels.contains(&"Largest shared region also in")
    );
}

#[test]
fn change_since_last_refresh_is_shown() {
    let mut app = demo_app(Settings::default());
    let mut next = demo::snapshot();
    next.processes
        .iter_mut()
        .find(|p| p.pid == 801)
        .unwrap()
        .rss += 50 << 20;
    app.apply_snapshot(next);
    app.dispatch(Action::SelectPid { pid: 801 });
    let rows = app.panel().details.unwrap().rows;
    let change = rows
        .iter()
        .find(|r| r.label == "Change since last refresh")
        .unwrap();
    assert_eq!(change.value, "+50 MB");
    assert_eq!(change.tone, Tone::Up);

    // A settings change resets the baseline, so the next refresh shows no change.
    app.dispatch(Action::SetIncludeCompressed { value: false });
    app.apply_snapshot(demo::snapshot());
    assert!(!app
        .panel()
        .details
        .unwrap()
        .rows
        .iter()
        .any(|r| r.label == "Change since last refresh"));
}

#[test]
fn errors_show_until_the_next_snapshot() {
    let mut app = demo_app(Settings::default());
    app.dispatch(Action::SetError {
        message: "boom".into(),
    });
    let status = app.panel().status;
    assert!(status.is_error && status.text == "Refresh failed: boom");
    app.apply_snapshot(demo::snapshot());
    assert!(!app.panel().status.is_error);
}

#[test]
fn settings_round_trip_as_json() {
    let s = Settings {
        mode: Mode::Footprint,
        include_compressed: false,
        grouping: Grouping::ClaudeSession,
        interval: 7.5,
        paused: true,
    };
    let text = serde_json::to_string(&s).unwrap();
    assert_eq!(
        text,
        r#"{"mode":"footprint","includeCompressed":false,"grouping":"claudeSession","interval":7.5,"paused":true}"#
    );
    assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), s);
    // Missing or unknown fields fall back to defaults instead of failing.
    assert_eq!(
        serde_json::from_str::<Settings>(r#"{"mode":"rss","extra":1}"#).unwrap(),
        Settings::default()
    );
}

#[test]
fn actions_parse_from_json() {
    let a: Action = serde_json::from_str(r#"{"type":"click","x":1.5,"y":2,"count":2}"#).unwrap();
    assert_eq!(
        a,
        Action::Click {
            x: 1.5,
            y: 2.0,
            count: 2
        }
    );
    let a: Action =
        serde_json::from_str(r#"{"type":"setIncludeCompressed","value":true}"#).unwrap();
    assert_eq!(a, Action::SetIncludeCompressed { value: true });
    let a: Action = serde_json::from_str(r#"{"type":"hoverEnd"}"#).unwrap();
    assert_eq!(a, Action::HoverEnd);
}
