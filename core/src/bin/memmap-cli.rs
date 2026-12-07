//! Prints what memmap sees, for debugging collectors without an app.
//!
//!   memmap-cli [--demo] [--split] [--json] [--group tree|app|session] [--top N]
use memmap_core::format::format_bytes;
use memmap_core::grouping::{build_tree, Grouping, Mode};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let split = has("--split");
    let snapshot = if has("--demo") {
        memmap_core::demo::snapshot()
    } else {
        match memmap_core::collect::collect(split) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("memmap-cli: {e}");
                std::process::exit(1);
            }
        }
    };
    if has("--json") {
        println!("{}", serde_json::to_string_pretty(&snapshot).unwrap());
        return;
    }
    let grouping = match value("--group").as_deref() {
        Some("tree") => Grouping::ProcessTree,
        Some("session") => Grouping::ClaudeSession,
        _ => Grouping::App,
    };
    let mode = if split { Mode::SharedSplit } else { Mode::Rss };
    let top: usize = value("--top").and_then(|n| n.parse().ok()).unwrap_or(25);
    let tree = build_tree(&snapshot.processes, snapshot.platform, grouping, mode, true);
    let s = &snapshot.system;
    println!(
        "{} processes, {} inspected, {} ms. Used {} of {}, compressed {}, swap {} of {}",
        snapshot.processes.len(),
        snapshot.inspected,
        snapshot.collected_ms,
        format_bytes(s.used),
        format_bytes(s.physical),
        format_bytes(s.compressor),
        format_bytes(s.swap_used),
        format_bytes(s.swap_total)
    );
    let mut groups: Vec<_> = tree.children.iter().collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.total));
    for g in groups.into_iter().take(top) {
        println!(
            "{:>10}  {:>4}  {}",
            format_bytes(g.total),
            g.leaf_count(),
            g.name
        );
    }
}
