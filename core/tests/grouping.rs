mod common;
use common::*;
use memmap_core::grouping::*;
use memmap_core::model::*;

fn tree(recs: &[ProcessRecord], g: Grouping) -> memmap_core::squarify::TreeNode {
    build_tree(recs, Platform::Mac, g, Mode::Rss, false)
}

#[test]
fn measures_each_mode() {
    let mut p = rec(1, 0, 100);
    p.footprint = 150;
    p.compressed = 30;
    assert_eq!(measure(&p, Mode::Rss, true), (130, 30));
    assert_eq!(measure(&p, Mode::Rss, false), (100, 0));
    assert_eq!(measure(&p, Mode::Footprint, false), (150, 30));
    p.split = Some(SplitFigures {
        private_resident: 50,
        private_compressed: 5,
        shared_resident: 400,
        shared_split: 20,
        shared_compressed_split: 2,
        largest_shared_also_in: Some(3),
    });
    assert_eq!(measure(&p, Mode::SharedSplit, true), (77, 7));
    p.split = None;
    assert_eq!(measure(&p, Mode::SharedSplit, false), (100, 0));
}

#[test]
fn process_tree_adds_itself_child_and_survives_cycles() {
    let recs = vec![
        rec(1, 0, 10),
        rec(2, 1, 20),
        rec(3, 3, 5),
        rec(0, 0, 1),
        rec(7, 8, 2),
        rec(8, 7, 3),
    ];
    let t = tree(&recs, Grouping::ProcessTree);
    assert_each_pid_once(&t, &recs);
    let p0 = t.children.iter().find(|c| c.id == "pid:0").unwrap();
    let p1 = p0.children.iter().find(|c| c.id == "pid:1").unwrap();
    assert_eq!(
        p1.children
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ["self:1", "pid:2"]
    );
    assert!(p1.children[0].name.ends_with("(itself)"));
    assert!(t.children.iter().any(|c| c.id == "pid:3"));
}

#[test]
fn app_grouping_inherits_from_ancestors_and_falls_back() {
    let r = |pid, uid, path| {
        Rec {
            pid,
            ppid: 1,
            uid,
            path,
            rss: 5,
            ..Rec::default()
        }
        .build()
    };
    let mut example = r(10, 501, "/Applications/Example.app/Contents/MacOS/Example");
    example.rss = 50;
    let mut helper = r(11, 501, "/usr/bin/helper");
    helper.ppid = 10;
    let mut loner = r(22_000, 501, "/x");
    loner.ppid = 22_000;
    let recs = vec![
        example,
        helper,
        r(20, 0, "/usr/libexec/daemon"),
        r(21, 200, "/usr/libexec/svc"),
        r(22, 501, "/usr/bin/tool"),
        r(23, 0, "/usr/libexec/daemon2"),
        r(24, 200, "/usr/libexec/svc2"),
        loner,
    ];
    let t = tree(&recs, Grouping::App);
    let names: Vec<&str> = t.children.iter().map(|c| c.name.as_str()).collect();
    for want in ["Example", "System (root)", "System services"] {
        assert!(names.contains(&want), "{names:?}");
    }
    let ex = t.children.iter().find(|c| c.name == "Example").unwrap();
    let mut ids: Vec<&str> = ex.children.iter().map(|c| c.id.as_str()).collect();
    ids.sort();
    assert_eq!(ids, ["pid:10", "pid:11"]);
}

#[test]
fn windows_owner_groups_have_windows_names() {
    let mut p = rec(5, 4, 1);
    p.owner = Owner::System;
    let mut q = rec(6, 4, 1);
    q.owner = Owner::System;
    let t = build_tree(&[p, q], Platform::Windows, Grouping::App, Mode::Rss, false);
    assert_eq!(t.children[0].name, "System (SYSTEM)");
}

#[test]
fn claude_session_reattaches_orphans_and_excludes_relaunched_apps() {
    let s = "0123abcd-0000-0000-0000-000000000000";
    let recs = vec![
        Rec {
            pid: 100,
            ppid: 1,
            path: "/usr/local/bin/claude",
            rss: 300,
            xpc: Some("0"),
            ..Rec::default()
        }
        .build(),
        Rec {
            pid: 101,
            ppid: 100,
            path: "/bin/zsh",
            rss: 5,
            session: Some(s),
            xpc: Some("0"),
            cwd: Some("/Users/example/project"),
            ..Rec::default()
        }
        .build(),
        Rec {
            pid: 102,
            ppid: 1,
            path: "/bin/bash",
            rss: 7,
            session: Some(s),
            xpc: Some("0"),
            ..Rec::default()
        }
        .build(),
        Rec {
            pid: 103,
            ppid: 1,
            path: "/Applications/Example.app/Contents/MacOS/Example",
            rss: 900,
            session: Some(s),
            xpc: Some("application.com.example.app.1.2"),
            ..Rec::default()
        }
        .build(),
    ];
    let t = tree(&recs, Grouping::ClaudeSession);
    let session = t
        .children
        .iter()
        .find(|c| c.id == format!("session:{s}"))
        .unwrap();
    assert_eq!(session.name, "Claude session 0123abcd · example/project");
    let root = session.children.iter().find(|c| c.id == "pid:100").unwrap();
    let mut ids: Vec<&str> = root.children.iter().map(|c| c.id.as_str()).collect();
    ids.sort();
    assert_eq!(ids, ["pid:101", "pid:102", "self:100"]);
    assert!(t.children.iter().any(|c| c.id == "pid:103"));
    assert!(!t.children.iter().any(|c| c.id == "app:Example"));
    assert_each_pid_once(&t, &recs);
    assert!(!session.children.iter().any(|c| c.id == "pid:103"));
}

#[test]
fn claude_session_without_root_is_marked_ended() {
    let s = "feedbeef-0000";
    let recs = vec![Rec {
        pid: 5,
        ppid: 1,
        rss: 1,
        session: Some(s),
        cwd: Some("/a/b/c"),
        ..Rec::default()
    }
    .build()];
    let t = tree(&recs, Grouping::ClaudeSession);
    assert_eq!(
        t.children
            .iter()
            .find(|c| c.id == format!("session:{s}"))
            .unwrap()
            .name,
        "Claude session feedbeef · b/c (ended)"
    );
}

#[test]
fn windows_session_root_can_be_any_parent() {
    // There is no init on Windows, so a session's parent is its root whatever its pid.
    let s = "abcdef12-0000";
    let mut root = rec(1, 0, 100);
    root.name = "claude.exe".into();
    let mut child = Rec {
        pid: 9,
        ppid: 1,
        rss: 5,
        session: Some(s),
        cwd: Some("C:\\Users\\me\\proj"),
        ..Rec::default()
    }
    .build();
    child.owner = Owner::User;
    let t = build_tree(
        &[root, child],
        Platform::Windows,
        Grouping::ClaudeSession,
        Mode::Rss,
        false,
    );
    assert_eq!(t.children[0].name, "Claude session abcdef12 · me/proj");
}

#[test]
fn short_path_handles_both_separators() {
    assert_eq!(short_path("C:\\Users\\me\\proj"), "me/proj");
    assert_eq!(short_path("/a/b/c"), "b/c");
}
