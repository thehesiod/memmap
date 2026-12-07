//! Reading every process's memory use. One module per OS, each producing the same `Snapshot`.
use crate::model::Snapshot;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::collect;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::collect;

#[cfg(not(any(target_os = "macos", windows)))]
pub fn collect(_split: bool) -> Result<Snapshot, String> {
    Err("memmap can only collect on macOS and Windows".into())
}

pub mod parsers;
pub mod regions;

/// Runs `work` for each item on a few threads and keeps the results in order.
pub(crate) fn parallel_map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(16);
    let chunk = items.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(|| part.iter().map(&work).collect::<Vec<R>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

#[allow(dead_code)]
fn _assert_snapshot_is_send(s: Snapshot) -> impl Send {
    s
}
