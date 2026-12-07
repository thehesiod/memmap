const GIB: f64 = (1u64 << 30) as f64;
const MIB: f64 = (1u64 << 20) as f64;

pub fn format_bytes(bytes: i64) -> String {
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GB", b / GIB)
    } else if b >= MIB {
        format!("{:.0} MB", b / MIB)
    } else {
        format!("{:.0} KB", b / 1024.0)
    }
}

/// Seconds between refreshes that the apps accept.
pub const REFRESH_INTERVAL_MIN: f64 = 0.5;
pub const REFRESH_INTERVAL_MAX: f64 = 3600.0;
