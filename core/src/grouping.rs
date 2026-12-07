use crate::model::{Platform, ProcessRecord};
use crate::squarify::TreeNode;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Rss,
    SharedSplit,
    Footprint,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Grouping {
    ProcessTree,
    #[default]
    App,
    ClaudeSession,
}

impl Grouping {
    pub const ALL: [Grouping; 3] = [
        Grouping::ProcessTree,
        Grouping::App,
        Grouping::ClaudeSession,
    ];
}

/// The box size of a process and the compressed part of it.
pub fn measure(p: &ProcessRecord, mode: Mode, include_compressed: bool) -> (i64, i64) {
    match mode {
        Mode::Footprint => (p.footprint, p.compressed.min(p.footprint)),
        Mode::SharedSplit if p.split.is_some() => {
            let s = p.split.as_ref().unwrap();
            let compressed = if include_compressed {
                s.private_compressed + s.shared_compressed_split
            } else {
                0
            };
            (s.private_resident + s.shared_split + compressed, compressed)
        }
        Mode::SharedSplit | Mode::Rss => {
            let compressed = if include_compressed { p.compressed } else { 0 };
            (p.rss + compressed, compressed)
        }
    }
}

const MAX_ANCESTOR_HOPS: usize = 64;

struct Builder {
    mode: Mode,
    include_compressed: bool,
    platform: Platform,
}

impl Builder {
    fn leaf(&self, p: &ProcessRecord, id: String, name: Option<String>) -> TreeNode {
        let (value, compressed) = measure(p, self.mode, self.include_compressed);
        TreeNode::new(
            id,
            name.unwrap_or_else(|| p.name.clone()),
            Some(p.clone()),
            value,
            compressed,
            vec![],
        )
    }

    fn forest(&self, procs: &[&ProcessRecord], attach_to: Option<i32>) -> Vec<TreeNode> {
        let pids: HashSet<i32> = procs.iter().map(|p| p.pid).collect();
        let mut kids: HashMap<i32, Vec<&ProcessRecord>> = HashMap::new();
        let mut tops: Vec<&ProcessRecord> = Vec::new();
        for &p in procs {
            let parent = if p.ppid != p.pid && pids.contains(&p.ppid) {
                Some(p.ppid)
            } else if attach_to.is_some_and(|a| p.pid != a) {
                attach_to
            } else {
                None
            };
            match parent {
                Some(parent) => kids.entry(parent).or_default().push(p),
                None => tops.push(p),
            }
        }

        let mut reached: HashSet<i32> = HashSet::new();
        fn reach(pid: i32, kids: &HashMap<i32, Vec<&ProcessRecord>>, reached: &mut HashSet<i32>) {
            if !reached.insert(pid) {
                return;
            }
            if let Some(children) = kids.get(&pid) {
                for child in children {
                    reach(child.pid, kids, reached);
                }
            }
        }
        for top in &tops {
            reach(top.pid, &kids, &mut reached);
        }
        // Processes in a parent cycle are never reached from a top; break the cycle at each.
        for &p in procs {
            if reached.contains(&p.pid) {
                continue;
            }
            if let Some(siblings) = kids.get_mut(&p.ppid) {
                siblings.retain(|s| s.pid != p.pid);
            }
            tops.push(p);
            reach(p.pid, &kids, &mut reached);
        }

        tops.iter()
            .map(|p| self.make(p, &kids, &HashSet::new()))
            .collect()
    }

    fn make(
        &self,
        p: &ProcessRecord,
        kids: &HashMap<i32, Vec<&ProcessRecord>>,
        visited: &HashSet<i32>,
    ) -> TreeNode {
        let Some(children) = kids.get(&p.pid) else {
            return self.leaf(p, format!("pid:{}", p.pid), None);
        };
        let mut visited = visited.clone();
        visited.insert(p.pid);
        let mut nodes = vec![self.leaf(
            p,
            format!("self:{}", p.pid),
            Some(format!("{} (itself)", p.name)),
        )];
        nodes.extend(
            children
                .iter()
                .filter(|c| !visited.contains(&c.pid))
                .map(|c| self.make(c, kids, &visited)),
        );
        TreeNode::new(
            format!("pid:{}", p.pid),
            p.name.clone(),
            Some(p.clone()),
            0,
            0,
            nodes,
        )
    }

    fn app_nodes(&self, procs: &[&ProcessRecord]) -> Vec<TreeNode> {
        let by_pid = by_pid(procs);
        let mut order: Vec<String> = Vec::new();
        let mut groups: HashMap<String, Vec<&ProcessRecord>> = HashMap::new();
        for &p in procs {
            let name = app_of(p, &by_pid)
                .unwrap_or_else(|| self.platform.owner_group(p.owner).to_string());
            if !groups.contains_key(&name) {
                order.push(name.clone());
            }
            groups.entry(name).or_default().push(p);
        }
        order
            .into_iter()
            .map(|name| {
                let ps = &groups[&name];
                if ps.len() == 1 {
                    return self.leaf(ps[0], format!("pid:{}", ps[0].pid), None);
                }
                let children = ps
                    .iter()
                    .map(|p| self.leaf(p, format!("pid:{}", p.pid), None))
                    .collect();
                TreeNode::new(format!("app:{name}"), name.clone(), None, 0, 0, children)
            })
            .collect()
    }

    fn session_nodes(&self, procs: &[&ProcessRecord]) -> Vec<TreeNode> {
        let by_pid = by_pid(procs);
        let mut session_order: Vec<&str> = Vec::new();
        let mut carriers: HashMap<&str, Vec<&ProcessRecord>> = HashMap::new();
        for &p in procs {
            let Some(s) = p.session.as_deref().filter(|s| !s.is_empty()) else {
                continue;
            };
            if !carriers.contains_key(s) {
                session_order.push(s);
            }
            carriers.entry(s).or_default().push(p);
        }

        // A session's root is the parent most of its outermost members point at.
        let init = self.platform.init_pid();
        let mut root_of: HashMap<&str, i32> = HashMap::new();
        for &s in &session_order {
            let mut vote_order: Vec<i32> = Vec::new();
            let mut votes: HashMap<i32, usize> = HashMap::new();
            for p in &carriers[s] {
                if Some(p.ppid) == init
                    || by_pid.get(&p.ppid).and_then(|q| q.session.as_deref()) == Some(s)
                {
                    continue;
                }
                if !votes.contains_key(&p.ppid) {
                    vote_order.push(p.ppid);
                }
                *votes.entry(p.ppid).or_default() += 1;
            }
            let mut best: Option<i32> = None;
            for pid in vote_order {
                if best.is_none_or(|b| votes[&pid] > votes[&b]) {
                    best = Some(pid);
                }
            }
            if let Some(best) = best.filter(|b| by_pid.contains_key(b)) {
                root_of.insert(s, best);
            }
        }
        let mut claimed_roots: HashMap<i32, &str> = HashMap::new();
        for &s in &session_order {
            if let Some(&pid) = root_of.get(s) {
                claimed_roots.insert(pid, s);
            }
        }

        let relaunched_as_app = |p: &ProcessRecord| -> bool {
            let Some(xpc) = p
                .xpc_service
                .as_deref()
                .filter(|x| x.starts_with("application."))
            else {
                return false;
            };
            let root_xpc = p
                .session
                .as_deref()
                .and_then(|s| root_of.get(s))
                .and_then(|pid| by_pid.get(pid))
                .and_then(|r| r.xpc_service.as_deref());
            Some(xpc) != root_xpc
        };

        let mut members: HashMap<&str, Vec<&ProcessRecord>> = HashMap::new();
        let mut assigned: HashSet<i32> = HashSet::new();
        for &p in procs {
            let session = if let Some(&claimed) = claimed_roots.get(&p.pid) {
                Some(claimed)
            } else {
                p.session
                    .as_deref()
                    .filter(|s| !s.is_empty() && !relaunched_as_app(p))
            };
            let Some(session) = session else { continue };
            members.entry(session).or_default().push(p);
            assigned.insert(p.pid);
        }

        let mut nodes = Vec::new();
        for &s in &session_order {
            let Some(ps) = members.get(s).filter(|ps| !ps.is_empty()) else {
                continue;
            };
            let root_pid = root_of.get(s).copied();
            let with_cwd: Vec<&&ProcessRecord> = ps
                .iter()
                .filter(|p| p.cwd.as_deref().is_some_and(|c| !c.is_empty()))
                .collect();
            let top = with_cwd
                .iter()
                .find(|p| Some(p.ppid) == root_pid)
                .or(with_cwd.first());
            let mut label = format!("Claude session {}", s.chars().take(8).collect::<String>());
            if let Some(cwd) = top.and_then(|p| p.cwd.as_deref()) {
                label += &format!(" · {}", short_path(cwd));
            }
            if root_pid.is_none() {
                label += " (ended)";
            }
            nodes.push(TreeNode::new(
                format!("session:{s}"),
                label,
                None,
                0,
                0,
                self.forest(ps, root_pid),
            ));
        }
        let rest: Vec<&ProcessRecord> = procs
            .iter()
            .copied()
            .filter(|p| !assigned.contains(&p.pid))
            .collect();
        nodes.extend(self.app_nodes(&rest));
        nodes
    }
}

fn by_pid<'a>(procs: &[&'a ProcessRecord]) -> HashMap<i32, &'a ProcessRecord> {
    procs.iter().map(|&p| (p.pid, p)).collect()
}

fn app_of(p: &ProcessRecord, by_pid: &HashMap<i32, &ProcessRecord>) -> Option<String> {
    let mut cur = Some(p);
    let mut hops = 0;
    while let Some(c) = cur {
        if hops >= MAX_ANCESTOR_HOPS {
            break;
        }
        if let Some(app) = &c.app {
            return Some(app.clone());
        }
        if c.ppid == c.pid {
            break;
        }
        cur = by_pid.get(&c.ppid).copied();
        hops += 1;
    }
    None
}

/// The last two components of a path, for either separator.
pub fn short_path(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

pub fn build_tree(
    records: &[ProcessRecord],
    platform: Platform,
    grouping: Grouping,
    mode: Mode,
    include_compressed: bool,
) -> TreeNode {
    let builder = Builder {
        mode,
        include_compressed,
        platform,
    };
    let procs: Vec<&ProcessRecord> = records.iter().collect();
    let children = match grouping {
        Grouping::ProcessTree => builder.forest(&procs, None),
        Grouping::App => builder.app_nodes(&procs),
        Grouping::ClaudeSession => builder.session_nodes(&procs),
    };
    TreeNode::new("root", "All processes", None, 0, 0, children)
}
