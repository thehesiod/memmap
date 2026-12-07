use serde::{Deserialize, Serialize};

/// The operating system a snapshot came from. It decides the few rules that differ by OS,
/// such as which process is init and what the owner groups are called.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    #[default]
    Mac,
    Windows,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Mac
        }
    }

    /// The pid that adopts orphans. A parent of init does not make a process part of a Claude session.
    pub fn init_pid(self) -> Option<i32> {
        match self {
            Platform::Mac => Some(1),
            Platform::Windows => None,
        }
    }

    pub fn has_per_process_compressed(self) -> bool {
        matches!(self, Platform::Mac)
    }

    pub fn owner_group(self, owner: Owner) -> &'static str {
        match (self, owner) {
            (Platform::Mac, Owner::System) => "System (root)",
            (Platform::Windows, Owner::System) => "System (SYSTEM)",
            (_, Owner::Service) => "System services",
            (_, Owner::User) => "Other user processes",
        }
    }

    pub fn footprint_label(self) -> &'static str {
        match self {
            Platform::Mac => "Footprint",
            Platform::Windows => "Commit",
        }
    }

    pub fn user_label(self) -> &'static str {
        match self {
            Platform::Mac => "uid",
            Platform::Windows => "user",
        }
    }

    pub fn swap_label(self) -> &'static str {
        match self {
            Platform::Mac => "swap",
            Platform::Windows => "page file",
        }
    }
}

/// Who owns a process, in the three buckets that app grouping falls back to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Owner {
    System,
    Service,
    #[default]
    User,
}

impl Owner {
    pub fn from_uid(uid: u32) -> Owner {
        match uid {
            0 => Owner::System,
            1..=499 => Owner::Service,
            _ => Owner::User,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitFigures {
    pub private_resident: i64,
    pub private_compressed: i64,
    pub shared_resident: i64,
    pub shared_split: i64,
    pub shared_compressed_split: i64,
    /// How many other processes map the largest shared region. None where the OS cannot tell.
    pub largest_shared_also_in: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessRecord {
    pub pid: i32,
    pub ppid: i32,
    pub owner: Owner,
    /// The owner as shown to people: a uid on macOS, an account name on Windows.
    pub user: String,
    pub name: String,
    pub path: String,
    pub args: String,
    pub app: Option<String>,
    pub session: Option<String>,
    pub cwd: Option<String>,
    pub xpc_service: Option<String>,
    pub rss: i64,
    pub footprint: i64,
    pub compressed: i64,
    pub split: Option<SplitFigures>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemTotals {
    pub used: i64,
    pub compressor: i64,
    pub physical: i64,
    pub swap_used: i64,
    pub swap_total: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub platform: Platform,
    pub processes: Vec<ProcessRecord>,
    pub system: SystemTotals,
    pub inspected: usize,
    pub collected_ms: u64,
}

/// The last path component, for either separator.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The name of the outermost `.app` bundle on a macOS path.
pub fn outermost_mac_app(path: &str) -> Option<String> {
    path.split('/')
        .find(|c| c.ends_with(".app"))
        .map(|c| c[..c.len() - 4].to_string())
}
