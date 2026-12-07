//! A fixed, made-up snapshot for screenshots and tests. It uses no real brand names.
use crate::model::*;

const KB: i64 = 1024;
const MB: i64 = 1024 * KB;
const GB: i64 = 1024 * MB;

const SESSION_A: &str = "11111111-2222-4333-8444-555555555555";
const SESSION_B: &str = "66666666-7777-4888-9999-aaaaaaaaaaaa";
const PROJECT_A: &str = "/Users/example/project-a";
const PROJECT_B: &str = "/Users/example/project-b";

const BROWSER: &str = "/Applications/Browser.app/Contents";
const EDITOR: &str = "/Applications/Editor.app/Contents";
const CHAT: &str = "/Applications/Chat.app/Contents";

fn helper(base: &str, app: &str, kind: &str) -> String {
    format!("{base}/Frameworks/{app} Helper ({kind}).app/Contents/MacOS/{app} Helper ({kind})")
}

#[derive(Default)]
struct P<'a> {
    args: Option<&'a str>,
    compressed: i64,
    session: Option<&'a str>,
    cwd: Option<&'a str>,
}

fn proc(
    pid: i32,
    ppid: i32,
    uid: u32,
    path: impl Into<String>,
    rss: i64,
    extra: P,
) -> ProcessRecord {
    let path = path.into();
    let compressed = extra.compressed;
    let split = (uid == 501).then(|| SplitFigures {
        private_resident: rss * 3 / 5,
        private_compressed: compressed * 4 / 5,
        shared_resident: rss * 2 / 5,
        shared_split: rss / 10,
        shared_compressed_split: compressed / 20,
        largest_shared_also_in: Some((pid % 7) as i64 + 2),
    });
    ProcessRecord {
        pid,
        ppid,
        owner: Owner::from_uid(uid),
        user: uid.to_string(),
        name: file_name(&path).to_string(),
        args: extra
            .args
            .map(str::to_string)
            .unwrap_or_else(|| path.clone()),
        app: outermost_mac_app(&path),
        session: extra.session.map(str::to_string),
        cwd: extra.cwd.map(str::to_string),
        xpc_service: None,
        rss,
        footprint: rss * 9 / 10 + compressed,
        compressed,
        split,
        path,
    }
}

fn c(compressed: i64) -> P<'static> {
    P {
        compressed,
        ..P::default()
    }
}

fn a(args: &str, compressed: i64) -> P<'_> {
    P {
        args: Some(args),
        compressed,
        ..P::default()
    }
}

fn s<'a>(args: &'a str, compressed: i64, session: &'a str, cwd: &'a str) -> P<'a> {
    P {
        args: Some(args),
        compressed,
        session: Some(session),
        cwd: Some(cwd),
    }
}

fn processes() -> Vec<ProcessRecord> {
    let n = P::default;
    vec![
        proc(1, 0, 0, "/sbin/launchd", 24 * MB, n()),
        proc(88, 1, 0, "/usr/libexec/logd", 41 * MB, c(9 * MB)),
        proc(95, 1, 0, "/System/Library/CoreServices/windowd", 1_210 * MB, a("windowd -daemon", 310 * MB)),
        proc(102, 1, 0, "/usr/libexec/configd", 12 * MB, n()),
        proc(110, 1, 0, "/System/Library/CoreServices/indexd", 385 * MB, c(140 * MB)),
        proc(120, 1, 0, "/System/Library/CoreServices/powerd", 6 * MB, n()),
        proc(131, 1, 0, "/usr/sbin/securityd", 18 * MB, c(2 * MB)),
        proc(145, 1, 0, "/usr/libexec/netd", 22 * MB, n()),
        proc(160, 1, 0, "/usr/libexec/diskd", 9 * MB, n()),
        proc(170, 1, 0, "/System/Library/CoreServices/backupd", 142 * MB, c(64 * MB)),
        proc(210, 1, 205, "/usr/libexec/locationd", 28 * MB, c(4 * MB)),
        proc(220, 1, 202, "/usr/sbin/audiod", 64 * MB, c(11 * MB)),
        proc(230, 1, 260, "/usr/sbin/spoold", 7 * MB, n()),
        proc(240, 1, 266, "/usr/libexec/timed", 5_120 * KB, n()),
        proc(250, 1, 265, "/usr/sbin/mdnsd", 11 * MB, c(MB)),
        proc(400, 1, 501, "/System/Library/CoreServices/Desktop.app/Contents/MacOS/Desktop", 182 * MB, c(30 * MB)),
        proc(410, 1, 501, "/System/Library/CoreServices/Files.app/Contents/MacOS/Files", 224 * MB, c(48 * MB)),
        proc(500, 1, 501, format!("{BROWSER}/MacOS/Browser"), 655 * MB, c(120 * MB)),
        proc(501, 500, 501, helper(BROWSER, "Browser", "GPU"), 420 * MB, a("Browser Helper (GPU) --type=gpu", 35 * MB)),
        proc(502, 500, 501, helper(BROWSER, "Browser", "Renderer"), 1_940 * MB, a("Browser Helper (Renderer) --type=renderer", 380 * MB)),
        proc(503, 500, 501, helper(BROWSER, "Browser", "Renderer"), 820 * MB, a("Browser Helper (Renderer) --type=renderer", 150 * MB)),
        proc(504, 500, 501, helper(BROWSER, "Browser", "Renderer"), 512 * MB, a("Browser Helper (Renderer) --type=renderer", 96 * MB)),
        proc(505, 500, 501, helper(BROWSER, "Browser", "Renderer"), 260 * MB, a("Browser Helper (Renderer) --type=renderer", 70 * MB)),
        proc(506, 500, 501, helper(BROWSER, "Browser", "Renderer"), 141 * MB, a("Browser Helper (Renderer) --type=renderer", 0)),
        proc(507, 500, 501, helper(BROWSER, "Browser", "Renderer"), 92 * MB, a("Browser Helper (Renderer) --type=renderer", 22 * MB)),
        proc(508, 500, 501, helper(BROWSER, "Browser", "Renderer"), 46 * MB, a("Browser Helper (Renderer) --type=renderer", 0)),
        proc(509, 500, 501, helper(BROWSER, "Browser", "Network"), 61 * MB, a("Browser Helper (Network) --type=utility", 8 * MB)),
        proc(600, 1, 501, format!("{EDITOR}/MacOS/Editor"), 484 * MB, c(62 * MB)),
        proc(601, 600, 501, helper(EDITOR, "Editor", "Plugin"), 905 * MB, a("Editor Helper (Plugin) --extensions", 140 * MB)),
        proc(602, 600, 501, helper(EDITOR, "Editor", "Renderer"), 352 * MB, a("Editor Helper (Renderer) --type=renderer", 44 * MB)),
        proc(603, 601, 501, format!("{EDITOR}/Resources/bin/language-server"), 1_130 * MB, a("language-server --stdio", 210 * MB)),
        proc(700, 1, 501, "/Applications/Mail.app/Contents/MacOS/Mail", 312 * MB, c(92 * MB)),
        proc(701, 700, 501, "/Applications/Mail.app/Contents/XPCServices/Mail Fetcher.xpc/Contents/MacOS/Mail Fetcher", 41 * MB, n()),
        proc(710, 1, 501, "/Applications/Music.app/Contents/MacOS/Music", 262 * MB, c(140 * MB)),
        proc(711, 710, 501, "/Applications/Music.app/Contents/XPCServices/Music Decoder.xpc/Contents/MacOS/Music Decoder", 35 * MB, c(3 * MB)),
        proc(720, 1, 501, format!("{CHAT}/MacOS/Chat"), 418 * MB, c(180 * MB)),
        proc(721, 720, 501, helper(CHAT, "Chat", "Renderer"), 612 * MB, a("Chat Helper (Renderer) --type=renderer", 150 * MB)),
        proc(722, 720, 501, helper(CHAT, "Chat", "GPU"), 181 * MB, a("Chat Helper (GPU) --type=gpu", 0)),
        proc(800, 1, 501, "/Applications/Containers.app/Contents/MacOS/Containers", 221 * MB, c(40 * MB)),
        proc(801, 800, 501, "/Applications/Containers.app/Contents/Resources/bin/vm-runtime", 4_300 * MB, a("vm-runtime --cpus 4 --memory 6g", 620 * MB)),
        proc(900, 1, 501, "/Applications/Term.app/Contents/MacOS/Term", 148 * MB, c(12 * MB)),
        proc(910, 900, 501, "/bin/zsh", 3_200 * KB, a("-zsh", 0)),
        proc(911, 910, 501, "/usr/local/bin/claude", 424 * MB, a("claude", 38 * MB)),
        proc(912, 911, 501, "/usr/local/bin/node", 118 * MB, s("node mcp-server.js", 6 * MB, SESSION_A, PROJECT_A)),
        proc(913, 911, 501, "/bin/zsh", 4_100 * KB, s("/bin/zsh -c make test", 0, SESSION_A, PROJECT_A)),
        proc(914, 913, 501, "/usr/local/bin/buildtool", 1_420 * MB, s("buildtool test --jobs 8", 96 * MB, SESSION_A, PROJECT_A)),
        proc(920, 900, 501, "/bin/zsh", 3_100 * KB, a("-zsh", 0)),
        proc(921, 920, 501, "/usr/local/bin/claude", 381 * MB, a("claude --continue", 27 * MB)),
        proc(922, 921, 501, "/usr/local/bin/node", 96 * MB, s("node mcp-server.js", 0, SESSION_B, PROJECT_B)),
        proc(923, 921, 501, "/usr/bin/python3", 212 * MB, s("python3 -m pytest", 18 * MB, SESSION_B, PROJECT_B)),
        proc(924, 1, 501, "/usr/local/bin/node", 163 * MB, s("node dev-server.js --port 3000", 14 * MB, SESSION_B, PROJECT_B)),
        proc(930, 900, 501, "/bin/zsh", 2_900 * KB, a("-zsh", 0)),
        proc(940, 1, 501, "/usr/local/bin/dbserver", 905 * MB, a("dbserver -D /Users/example/data", 250 * MB)),
        proc(941, 940, 501, "/usr/local/bin/dbserver", 62 * MB, a("dbserver: checkpointer", 0)),
        proc(942, 940, 501, "/usr/local/bin/dbserver", 58 * MB, a("dbserver: writer", 5 * MB)),
        proc(943, 940, 501, "/usr/local/bin/dbserver", 44 * MB, a("dbserver: autovacuum", 0)),
        proc(950, 1, 501, "/usr/local/bin/sync-agent", 52 * MB, a("sync-agent --daemon", 7 * MB)),
    ]
}

pub fn snapshot() -> Snapshot {
    let processes = processes();
    let inspected = processes.iter().filter(|p| p.split.is_some()).count();
    Snapshot {
        platform: Platform::Mac,
        processes,
        system: SystemTotals {
            used: 24 * GB,
            compressor: 3 * GB,
            physical: 32 * GB,
            swap_used: GB,
            swap_total: 4 * GB,
        },
        inspected,
        collected_ms: 850,
    }
}
