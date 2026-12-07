#![allow(dead_code)]
use memmap_core::model::*;
use memmap_core::squarify::TreeNode;

pub struct Rec {
    pub pid: i32,
    pub ppid: i32,
    pub uid: u32,
    pub path: &'static str,
    pub rss: i64,
    pub session: Option<&'static str>,
    pub xpc: Option<&'static str>,
    pub cwd: Option<&'static str>,
}

impl Default for Rec {
    fn default() -> Rec {
        Rec {
            pid: 0,
            ppid: 0,
            uid: 501,
            path: "/usr/bin/example",
            rss: 0,
            session: None,
            xpc: None,
            cwd: None,
        }
    }
}

impl Rec {
    pub fn build(self) -> ProcessRecord {
        ProcessRecord {
            pid: self.pid,
            ppid: self.ppid,
            owner: Owner::from_uid(self.uid),
            user: self.uid.to_string(),
            name: file_name(self.path).to_string(),
            path: self.path.to_string(),
            args: self.path.to_string(),
            app: outermost_mac_app(self.path),
            session: self.session.map(str::to_string),
            cwd: self.cwd.map(str::to_string),
            xpc_service: self.xpc.map(str::to_string),
            rss: self.rss,
            footprint: self.rss,
            compressed: 10,
            split: None,
        }
    }
}

pub fn rec(pid: i32, ppid: i32, rss: i64) -> ProcessRecord {
    Rec {
        pid,
        ppid,
        rss,
        ..Rec::default()
    }
    .build()
}

pub fn leaf_pids(node: &TreeNode) -> Vec<i32> {
    if !node.children.is_empty() {
        return node.children.iter().flat_map(leaf_pids).collect();
    }
    node.id
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .into_iter()
        .collect()
}

pub fn assert_each_pid_once(tree: &TreeNode, recs: &[ProcessRecord]) {
    let mut got = leaf_pids(tree);
    got.sort();
    let mut want: Vec<i32> = recs.iter().map(|r| r.pid).collect();
    want.sort();
    assert_eq!(got, want);
}
