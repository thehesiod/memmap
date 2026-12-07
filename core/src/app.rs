//! The view state both apps share: settings, the tree, navigation, the laid-out scene and
//! the text of the toolbar and details panel. Each app only draws what this produces and
//! runs its own refresh timer.
use crate::format::{format_bytes, REFRESH_INTERVAL_MAX, REFRESH_INTERVAL_MIN};
use crate::grouping::{build_tree, Grouping, Mode};
use crate::model::{Platform, Snapshot};
use crate::navigation::{focus_node, trail, Navigation};
use crate::squarify::{layout_treemap, PlacedNode, Rect, TreeNode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub mode: Mode,
    pub include_compressed: bool,
    pub grouping: Grouping,
    pub interval: f64,
    pub paused: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            mode: Mode::Rss,
            include_compressed: true,
            grouping: Grouping::App,
            interval: 2.0,
            paused: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    SetMode {
        mode: Mode,
    },
    SetGrouping {
        grouping: Grouping,
    },
    #[serde(rename_all = "camelCase")]
    SetIncludeCompressed {
        value: bool,
    },
    SetInterval {
        value: f64,
    },
    SetPaused {
        value: bool,
    },
    SetViewport {
        width: f64,
        height: f64,
    },
    Hover {
        x: f64,
        y: f64,
    },
    HoverEnd,
    Click {
        x: f64,
        y: f64,
        count: u32,
    },
    /// Zoom out to the breadcrumb at this index; 0 is the root.
    ZoomTo {
        depth: usize,
    },
    SelectPid {
        pid: i32,
    },
    SetError {
        message: String,
    },
}

/// What changed after an action, so the app redraws, saves or refreshes only what it must.
pub mod effects {
    pub const SCENE: u32 = 1;
    pub const PANEL: u32 = 2;
    pub const SAVE_SETTINGS: u32 = 4;
    /// Collect a new snapshot now.
    pub const REFRESH_NOW: u32 = 8;
    /// The interval or pause changed: restart the wait before the next refresh.
    pub const RESCHEDULE: u32 = 16;
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneBox {
    pub key: String,
    pub rect: Rect,
    pub depth: usize,
    pub is_group: bool,
    /// Red, green and blue from 0 to 1.
    pub fill: [f64; 3],
    /// Opacity of the black outline.
    pub stroke_alpha: f64,
    /// Drawn at the top left, clipped to the box. None when the box is too small for text.
    pub title: Option<String>,
    /// A second line under the title, for processes in tall enough boxes.
    pub subtitle: Option<String>,
    /// How much of the box, from the bottom, to hatch as compressed. 0 for none.
    pub compressed_fraction: f64,
    /// Draw a dashed inner outline: the process could not be inspected for shared split.
    pub uninspected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub width: f64,
    pub height: f64,
    pub boxes: Vec<SceneBox>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeOption {
    pub mode: Mode,
    pub label: &'static str,
    pub help: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupingOption {
    pub grouping: Grouping,
    pub label: &'static str,
    pub help: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Toggle {
    pub checked: bool,
    pub enabled: bool,
    pub help: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub text: String,
    pub is_error: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crumb {
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    Normal,
    /// Memory went up: shown in red.
    Up,
    /// Memory went down: shown in green.
    Down,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailRow {
    pub label: String,
    pub value: String,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessHeader {
    pub pid: i32,
    /// None when the parent is unknown, such as a Windows parent that exited and whose pid was reused.
    pub ppid: Option<i32>,
    /// The parent is in the tree, so the app can offer to select it.
    pub parent_selectable: bool,
    /// "uid 501" on macOS, "user NAME" on Windows.
    pub owner_text: String,
    pub args: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub key: String,
    pub name: String,
    pub process: Option<ProcessHeader>,
    pub rows: Vec<DetailRow>,
    pub pinned: bool,
    pub footer: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Panel {
    pub settings: Settings,
    pub platform: Platform,
    pub modes: Vec<ModeOption>,
    pub groupings: Vec<GroupingOption>,
    pub compressed_toggle: Toggle,
    pub interval_min: f64,
    pub interval_max: f64,
    pub status: Status,
    pub has_tree: bool,
    pub breadcrumbs: Vec<Crumb>,
    pub hover_key: Option<String>,
    pub pinned_key: Option<String>,
    pub details: Option<Details>,
    pub hint: &'static str,
}

const CHANGE_THRESHOLD: i64 = 1_048_576;

pub struct AppState {
    pub settings: Settings,
    pub snapshot: Option<Snapshot>,
    pub tree: Option<TreeNode>,
    pub navigation: Navigation,
    previous_totals: HashMap<String, i64>,
    baseline_stale: bool,
    last_error: Option<String>,
    viewport: (f64, f64),
    placed: Vec<PlacedNode>,
}

impl AppState {
    pub fn new(settings: Settings) -> AppState {
        let mut settings = settings;
        if !(REFRESH_INTERVAL_MIN..=REFRESH_INTERVAL_MAX).contains(&settings.interval) {
            settings.interval = Settings::default().interval;
        }
        AppState {
            settings,
            snapshot: None,
            tree: None,
            navigation: Navigation::default(),
            previous_totals: HashMap::new(),
            baseline_stale: false,
            last_error: None,
            viewport: (0.0, 0.0),
            placed: Vec::new(),
        }
    }

    pub fn platform(&self) -> Platform {
        self.snapshot
            .as_ref()
            .map(|s| s.platform)
            .unwrap_or_else(Platform::current)
    }

    /// Whether the next snapshot should include shared-split figures.
    pub fn wants_split(&self) -> bool {
        self.settings.mode == Mode::SharedSplit
    }

    pub fn apply_snapshot(&mut self, snapshot: Snapshot) -> u32 {
        self.snapshot = Some(snapshot);
        self.last_error = None;
        self.rebuild(false);
        effects::SCENE | effects::PANEL
    }

    pub fn dispatch(&mut self, action: Action) -> u32 {
        use effects::*;
        match action {
            Action::SetMode { mode } => {
                if mode == self.settings.mode {
                    return 0;
                }
                let crossed =
                    (mode == Mode::SharedSplit) != (self.settings.mode == Mode::SharedSplit);
                self.settings.mode = mode;
                self.rebuild(true);
                SCENE | PANEL | SAVE_SETTINGS | if crossed { REFRESH_NOW } else { 0 }
            }
            Action::SetGrouping { grouping } => {
                if grouping == self.settings.grouping {
                    return 0;
                }
                self.settings.grouping = grouping;
                self.rebuild(true);
                SCENE | PANEL | SAVE_SETTINGS
            }
            Action::SetIncludeCompressed { value } => {
                if value == self.settings.include_compressed {
                    return 0;
                }
                self.settings.include_compressed = value;
                self.rebuild(true);
                SCENE | PANEL | SAVE_SETTINGS
            }
            Action::SetInterval { value } => {
                if value == self.settings.interval
                    || !(REFRESH_INTERVAL_MIN..=REFRESH_INTERVAL_MAX).contains(&value)
                {
                    return 0;
                }
                self.settings.interval = value;
                PANEL | SAVE_SETTINGS | RESCHEDULE
            }
            Action::SetPaused { value } => {
                if value == self.settings.paused {
                    return 0;
                }
                self.settings.paused = value;
                PANEL | RESCHEDULE | if value { 0 } else { REFRESH_NOW }
            }
            Action::SetViewport { width, height } => {
                if (width, height) == self.viewport {
                    return 0;
                }
                self.viewport = (width, height);
                self.relayout();
                SCENE
            }
            Action::Hover { x, y } => {
                let key = self.hit(x, y).map(|n| n.key.clone());
                self.set_hover(key)
            }
            Action::HoverEnd => self.set_hover(None),
            Action::Click { x, y, count } => {
                let Some(node) = self.hit(x, y).cloned() else {
                    return 0;
                };
                self.navigation.toggle_pin(&node.key);
                if count >= 2 {
                    self.navigation.zoom_into(&node);
                    self.relayout();
                    SCENE | PANEL
                } else {
                    PANEL
                }
            }
            Action::ZoomTo { depth } => {
                if depth >= self.navigation.zoom_path.len() {
                    return 0;
                }
                self.navigation.zoom_path.truncate(depth);
                self.relayout();
                SCENE | PANEL
            }
            Action::SelectPid { pid } => {
                let Some(tree) = &self.tree else { return 0 };
                let before = self.navigation.zoom_path.clone();
                self.navigation.select_pid(pid, tree);
                if self.navigation.zoom_path != before {
                    self.relayout();
                    SCENE | PANEL
                } else {
                    PANEL
                }
            }
            Action::SetError { message } => {
                self.last_error = Some(message);
                PANEL
            }
        }
    }

    fn set_hover(&mut self, key: Option<String>) -> u32 {
        if self.navigation.hover_key == key {
            return 0;
        }
        self.navigation.hover_key = key;
        effects::PANEL
    }

    fn hit(&self, x: f64, y: f64) -> Option<&PlacedNode> {
        self.placed.iter().rev().find(|n| n.rect.contains(x, y))
    }

    fn rebuild(&mut self, reset_baseline: bool) {
        if reset_baseline {
            self.previous_totals.clear();
            self.baseline_stale = true;
        } else {
            self.previous_totals = match (&self.tree, self.baseline_stale) {
                (Some(tree), false) => totals(tree),
                _ => HashMap::new(),
            };
            self.baseline_stale = false;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let s = &self.settings;
        let tree = build_tree(
            &snapshot.processes,
            snapshot.platform,
            s.grouping,
            s.mode,
            s.include_compressed,
        );
        self.navigation.reconcile(&tree);
        self.tree = Some(tree);
        self.relayout();
    }

    fn relayout(&mut self) {
        self.placed = match &self.tree {
            Some(tree) => {
                let focus = focus_node(tree, &self.navigation.zoom_path);
                layout_treemap(focus, Rect::new(0.0, 0.0, self.viewport.0, self.viewport.1))
            }
            None => Vec::new(),
        };
    }

    pub fn scene(&self) -> Scene {
        let (width, height) = self.viewport;
        let Some(tree) = &self.tree else {
            return Scene {
                width,
                height,
                boxes: vec![],
            };
        };
        let focus = focus_node(tree, &self.navigation.zoom_path);
        let show_uninspected = self.settings.mode == Mode::SharedSplit
            && self.snapshot.as_ref().is_some_and(|s| s.inspected > 0);

        let mut hues: HashMap<&str, usize> = HashMap::new();
        for node in self.placed.iter().filter(|n| n.depth == 1) {
            let next = hues.len() % PALETTE.len();
            hues.insert(&node.key, next);
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        fn count(node: &TreeNode, counts: &mut HashMap<String, usize>) -> usize {
            if node.children.is_empty() {
                return 1;
            }
            let n = node.children.iter().map(|c| count(c, counts)).sum();
            counts.insert(node.id.clone(), n);
            n
        }
        count(focus, &mut counts);

        let boxes = self
            .placed
            .iter()
            .map(|node| {
                let top = if node.depth == 1 {
                    node.key.as_str()
                } else {
                    node.ancestor_keys.first().unwrap_or(&node.key)
                };
                let lightness = (0.62
                    + 0.07 * (node.depth as f64 - 1.0)
                    + if node.is_group { 0.0 } else { 0.06 })
                .min(0.9);
                let fill =
                    Hsl::from_hex(PALETTE[hues.get(top).copied().unwrap_or(0)]).rgb(lightness);
                let r = node.rect;
                let (title, subtitle) = if r.w >= 36.0 && r.h >= 12.0 {
                    let title = if node.is_group {
                        format!(
                            "{} · {} ({})",
                            node.name,
                            format_bytes(node.total),
                            counts.get(&node.key).unwrap_or(&0)
                        )
                    } else {
                        node.name.clone()
                    };
                    let subtitle =
                        (!node.is_group && r.h >= 26.0).then(|| format_bytes(node.total));
                    (Some(title), subtitle)
                } else {
                    (None, None)
                };
                let compressed_fraction = if !node.is_group && node.compressed > 0 && node.total > 0
                {
                    (node.compressed as f64 / node.total as f64).min(1.0)
                } else {
                    0.0
                };
                SceneBox {
                    key: node.key.clone(),
                    rect: r,
                    depth: node.depth,
                    is_group: node.is_group,
                    fill,
                    stroke_alpha: if node.is_group { 0.35 } else { 0.15 },
                    title,
                    subtitle,
                    compressed_fraction,
                    uninspected: show_uninspected
                        && !node.is_group
                        && node.record_has_split == Some(false),
                }
            })
            .collect();
        Scene {
            width,
            height,
            boxes,
        }
    }

    pub fn panel(&self) -> Panel {
        let platform = self.platform();
        let s = &self.settings;
        let footprint_mode = s.mode == Mode::Footprint;
        let compressed_toggle = Toggle {
            checked: platform.has_per_process_compressed()
                && (footprint_mode || s.include_compressed),
            enabled: platform.has_per_process_compressed() && !footprint_mode,
            help: if !platform.has_per_process_compressed() {
                Some("This system does not report compressed memory per process")
            } else if footprint_mode {
                Some("Footprint already includes compressed memory")
            } else {
                None
            },
        };
        let breadcrumbs = match &self.tree {
            Some(tree) => trail(tree, &self.navigation.zoom_path)
                .into_iter()
                .map(|n| Crumb {
                    title: format!("{} ({})", n.name, format_bytes(n.total)),
                })
                .collect(),
            None => vec![],
        };
        Panel {
            settings: s.clone(),
            platform,
            modes: vec![
                ModeOption { mode: Mode::Rss, label: "RSS", help: None },
                ModeOption {
                    mode: Mode::SharedSplit,
                    label: "Shared split",
                    help: Some("Private memory plus an even share of each shared region. Processes that can't be inspected (dashed outline) show RSS."),
                },
                ModeOption { mode: Mode::Footprint, label: platform.footprint_label(), help: None },
            ],
            groupings: vec![
                GroupingOption { grouping: Grouping::ProcessTree, label: "Process tree", help: None },
                GroupingOption { grouping: Grouping::App, label: "App", help: None },
                GroupingOption {
                    grouping: Grouping::ClaudeSession,
                    label: "Claude session",
                    help: Some("Processes started from each Claude Code session, including ones whose parent has exited"),
                },
            ],
            compressed_toggle,
            interval_min: REFRESH_INTERVAL_MIN,
            interval_max: REFRESH_INTERVAL_MAX,
            status: self.status(),
            has_tree: self.tree.is_some(),
            breadcrumbs,
            hover_key: self.navigation.hover_key.clone(),
            pinned_key: self.navigation.pinned_key.clone(),
            details: self.details(),
            hint: "Hover a box for details. Click to pin it. Double-click a group to zoom in.",
        }
    }

    fn status(&self) -> Status {
        if let Some(error) = &self.last_error {
            return Status {
                text: format!("Refresh failed: {error}"),
                is_error: true,
            };
        }
        let Some(snapshot) = &self.snapshot else {
            return Status {
                text: "Loading…".into(),
                is_error: false,
            };
        };
        let sys = &snapshot.system;
        let platform = snapshot.platform;
        let mut parts = vec![format!(
            "Used {} of {}",
            format_bytes(sys.used),
            format_bytes(sys.physical)
        )];
        match platform {
            Platform::Mac => parts.push(format!("compressor {}", format_bytes(sys.compressor))),
            // Windows keeps compressed pages in the Memory Compression process, which only an
            // administrator can read. Leave the figure out rather than show a false 0.
            Platform::Windows if sys.compressor > 0 => {
                parts.push(format!("compressed {}", format_bytes(sys.compressor)))
            }
            Platform::Windows => {}
        }
        parts.push(format!(
            "{} {} of {}",
            platform.swap_label(),
            format_bytes(sys.swap_used),
            format_bytes(sys.swap_total)
        ));
        parts.push(format!("{} procs", snapshot.processes.len()));
        if self.settings.mode == Mode::SharedSplit {
            parts.push(if snapshot.inspected > 0 {
                format!("{} inspected", snapshot.inspected)
            } else {
                "collecting…".into()
            });
        }
        parts.push(format!("{} ms", snapshot.collected_ms));
        if self.settings.paused {
            parts.push("paused".into());
        }
        Status {
            text: parts.join(" · "),
            is_error: false,
        }
    }

    fn details(&self) -> Option<Details> {
        let tree = self.tree.as_ref()?;
        let key = self.navigation.details_key()?;
        let node = tree.find(key)?;
        let platform = self.platform();
        let pinned = self.navigation.pinned_key.as_deref() == Some(node.id.as_str());
        let process = node.record.as_ref().map(|p| ProcessHeader {
            pid: p.pid,
            ppid: (p.ppid >= 0).then_some(p.ppid),
            parent_selectable: p.ppid != p.pid && tree.find(&format!("pid:{}", p.ppid)).is_some(),
            owner_text: format!("{} {}", platform.user_label(), p.user),
            args: p.args.clone(),
        });
        Some(Details {
            key: node.id.clone(),
            name: node.name.clone(),
            process,
            rows: self.detail_rows(node, platform),
            pinned,
            footer: if pinned {
                "Pinned. Click the box again to unpin."
            } else {
                "Click to pin. Double-click a group to zoom in."
            },
        })
    }

    fn detail_rows(&self, node: &TreeNode, platform: Platform) -> Vec<DetailRow> {
        let row = |label: &str, value: String| DetailRow {
            label: label.into(),
            value,
            tone: Tone::Normal,
        };
        let counted = if node.is_group() && node.record.is_some() {
            "Counted here, with children"
        } else {
            "Counted here"
        };
        let mut rows = vec![row(counted, format_bytes(node.total))];
        if let Some(&previous) = self.previous_totals.get(&node.id) {
            let delta = node.total - previous;
            if delta.abs() >= CHANGE_THRESHOLD {
                rows.push(DetailRow {
                    label: "Change since last refresh".into(),
                    value: format!(
                        "{}{}",
                        if delta > 0 { "+" } else { "−" },
                        format_bytes(delta.abs())
                    ),
                    tone: if delta > 0 { Tone::Up } else { Tone::Down },
                });
            }
        }
        if node.is_group() {
            rows.push(row("Processes", node.leaf_count().to_string()));
        }
        let Some(p) = &node.record else { return rows };
        if let Some(session) = &p.session {
            rows.push(row("Claude session", session.chars().take(8).collect()));
        }
        rows.push(row("RSS", format_bytes(p.rss)));
        if platform.has_per_process_compressed() {
            rows.push(row("Compressed", format_bytes(p.compressed)));
        }
        rows.push(row(platform.footprint_label(), format_bytes(p.footprint)));
        if self.settings.mode == Mode::SharedSplit {
            if let Some(s) = &p.split {
                rows.push(row("Private resident", format_bytes(s.private_resident)));
                rows.push(row("Shared resident", format_bytes(s.shared_resident)));
                rows.push(row("Shared, its split", format_bytes(s.shared_split)));
                if let Some(n) = s.largest_shared_also_in {
                    rows.push(row(
                        "Largest shared region also in",
                        format!("{n} other processes"),
                    ));
                }
            }
        }
        rows
    }
}

fn totals(root: &TreeNode) -> HashMap<String, i64> {
    let mut result = HashMap::new();
    fn walk(node: &TreeNode, out: &mut HashMap<String, i64>) {
        out.insert(node.id.clone(), node.total);
        for c in &node.children {
            walk(c, out);
        }
    }
    walk(root, &mut result);
    result
}

const PALETTE: [u32; 10] = [
    0x4e79a7, 0xf28e2c, 0xe15759, 0x76b7b2, 0x59a14f, 0xedc949, 0xaf7aa1, 0xff9da7, 0x9c755f,
    0xbab0ab,
];

struct Hsl {
    h: f64,
    s: f64,
}

impl Hsl {
    fn from_hex(hex: u32) -> Hsl {
        let r = ((hex >> 16) & 0xff) as f64 / 255.0;
        let g = ((hex >> 8) & 0xff) as f64 / 255.0;
        let b = (hex & 0xff) as f64 / 255.0;
        let hi = r.max(g).max(b);
        let lo = r.min(g).min(b);
        let l = (hi + lo) / 2.0;
        let d = hi - lo;
        if d <= 0.0 {
            return Hsl { h: 0.0, s: 0.0 };
        }
        let s = if l < 0.5 {
            d / (hi + lo)
        } else {
            d / (2.0 - hi - lo)
        };
        let h = if hi == r {
            ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
        } else if hi == g {
            ((b - r) / d + 2.0) * 60.0
        } else {
            ((r - g) / d + 4.0) * 60.0
        };
        Hsl { h, s }
    }

    fn rgb(&self, lightness: f64) -> [f64; 3] {
        let sat = (self.s * 0.75).max(0.35);
        let c = (1.0 - (2.0 * lightness - 1.0).abs()) * sat;
        let x = c * (1.0 - ((self.h / 60.0) % 2.0 - 1.0).abs());
        let m = lightness - c / 2.0;
        let (r, g, b) = match self.h {
            h if h < 60.0 => (c, x, 0.0),
            h if h < 120.0 => (x, c, 0.0),
            h if h < 180.0 => (0.0, c, x),
            h if h < 240.0 => (0.0, x, c),
            h if h < 300.0 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        [r + m, g + m, b + m]
    }
}
