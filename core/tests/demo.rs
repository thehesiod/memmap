mod common;
use common::assert_each_pid_once;
use memmap_core::demo;
use memmap_core::grouping::*;

#[test]
fn demo_snapshot_is_deterministic() {
    let (a, b) = (demo::snapshot(), demo::snapshot());
    assert_eq!(a, b);
    assert_eq!(
        a.inspected,
        a.processes.iter().filter(|p| p.split.is_some()).count()
    );
}

#[test]
fn demo_tree_places_each_pid_once() {
    let s = demo::snapshot();
    for g in Grouping::ALL {
        assert_each_pid_once(
            &build_tree(&s.processes, s.platform, g, Mode::Rss, true),
            &s.processes,
        );
    }
}

#[test]
fn demo_shows_two_claude_sessions() {
    let s = demo::snapshot();
    let t = build_tree(
        &s.processes,
        s.platform,
        Grouping::ClaudeSession,
        Mode::Rss,
        true,
    );
    assert_eq!(
        t.children
            .iter()
            .filter(|c| c.id.starts_with("session:"))
            .count(),
        2
    );
}

// "claude" alone is allowed: it is the generic name of the Claude Code CLI that session grouping looks for.
#[test]
fn demo_uses_no_real_brand_names() {
    let blocked = [
        "chrome",
        "slack",
        "docker",
        "claude.app",
        "1password",
        "jetbrains",
    ];
    for p in demo::snapshot().processes {
        let text = [
            &p.name,
            &p.path,
            &p.args,
            p.app.as_deref().unwrap_or(""),
            p.cwd.as_deref().unwrap_or(""),
        ]
        .map(|s| s.to_lowercase())
        .join("\n");
        for word in blocked {
            assert!(!text.contains(word), "pid {} mentions {word}", p.pid);
        }
    }
}
