use crate::squarify::{PlacedNode, TreeNode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Navigation {
    pub zoom_path: Vec<String>,
    pub pinned_key: Option<String>,
    pub hover_key: Option<String>,
}

impl Navigation {
    pub fn details_key(&self) -> Option<&str> {
        self.pinned_key.as_deref().or(self.hover_key.as_deref())
    }

    pub fn toggle_pin(&mut self, key: &str) {
        self.pinned_key = if self.pinned_key.as_deref() == Some(key) {
            None
        } else {
            Some(key.to_string())
        };
    }

    pub fn zoom_into(&mut self, placed: &PlacedNode) {
        self.zoom_path.extend(placed.ancestor_keys.iter().cloned());
        if placed.is_group {
            self.zoom_path.push(placed.key.clone());
        }
    }

    pub fn select_pid(&mut self, pid: i32, tree: &TreeNode) {
        let key = format!("pid:{pid}");
        let Some(ancestors) = ancestor_keys(&key, tree) else {
            return;
        };
        self.pinned_key = Some(key);
        if !ancestors.starts_with(&self.zoom_path) {
            self.zoom_path = ancestors;
        }
    }

    pub fn reconcile(&mut self, tree: &TreeNode) {
        let mut node = tree;
        let mut kept = 0;
        for key in &self.zoom_path {
            let Some(child) = node.children.iter().find(|c| &c.id == key) else {
                break;
            };
            node = child;
            kept += 1;
        }
        self.zoom_path.truncate(kept);
        if let Some(pinned) = &self.pinned_key {
            if ancestor_keys(pinned, tree).is_none() {
                self.pinned_key = None;
            }
        }
    }
}

pub fn focus_node<'a>(tree: &'a TreeNode, path: &[String]) -> &'a TreeNode {
    let mut node = tree;
    for key in path {
        let Some(child) = node.children.iter().find(|c| &c.id == key) else {
            break;
        };
        node = child;
    }
    node
}

/// The trail of nodes from the root to the zoomed node.
pub fn trail<'a>(tree: &'a TreeNode, path: &[String]) -> Vec<&'a TreeNode> {
    let mut nodes = vec![tree];
    for key in path {
        let Some(child) = nodes.last().unwrap().children.iter().find(|c| &c.id == key) else {
            break;
        };
        nodes.push(child);
    }
    nodes
}

fn ancestor_keys(key: &str, tree: &TreeNode) -> Option<Vec<String>> {
    fn search(node: &TreeNode, key: &str, trail: &mut Vec<String>) -> bool {
        for child in &node.children {
            if child.id == key {
                return true;
            }
            trail.push(child.id.clone());
            if search(child, key, trail) {
                return true;
            }
            trail.pop();
        }
        false
    }
    let mut trail = Vec::new();
    search(tree, key, &mut trail).then_some(trail)
}
