//! Parsers for the output of macOS tools and kernel buffers. They are plain text and byte
//! functions, so they are tested on every OS.
use std::collections::HashMap;

pub const MAX_ARGS_CHARS: usize = 4000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsRow {
    pub ppid: i32,
    pub uid: u32,
    pub rss: i64,
    pub comm: String,
}

/// "1.5G" and the like, in bytes, using powers of 1024.
pub fn parse_size(text: &str) -> i64 {
    let digits: String = text
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let Ok(value) = digits.parse::<f64>() else {
        return 0;
    };
    let multiplier: i64 = match text[digits.len()..].chars().next() {
        Some('K') => 1 << 10,
        Some('M') => 1 << 20,
        Some('G') => 1 << 30,
        Some('T') => 1 << 40,
        _ => 1,
    };
    (value * multiplier as f64) as i64
}

/// Splits on runs of spaces into at most `max` fields; the last field keeps the rest of the line.
fn split_fields(line: &str, max: usize) -> Vec<&str> {
    let mut fields = Vec::new();
    let mut rest = line.trim_start_matches(' ');
    while !rest.is_empty() {
        if fields.len() == max - 1 {
            fields.push(rest);
            break;
        }
        match rest.find(' ') {
            Some(end) => {
                fields.push(&rest[..end]);
                rest = rest[end..].trim_start_matches(' ');
            }
            None => {
                fields.push(rest);
                break;
            }
        }
    }
    fields
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// `ps -axo pid=,ppid=,uid=,rss=,comm=`
pub fn parse_ps(output: &str) -> HashMap<i32, PsRow> {
    let mut rows = HashMap::new();
    for line in output.lines() {
        let f = split_fields(line, 5);
        if f.len() != 5 {
            continue;
        }
        let (Ok(pid), Ok(ppid), Ok(uid), Ok(rss_kib)) = (
            f[0].parse::<i32>(),
            f[1].parse(),
            f[2].parse(),
            f[3].parse::<i64>(),
        ) else {
            continue;
        };
        rows.insert(
            pid,
            PsRow {
                ppid,
                uid,
                rss: rss_kib * 1024,
                comm: f[4].to_string(),
            },
        );
    }
    rows
}

/// `ps -axww -o pid=,args=`
pub fn parse_ps_args(output: &str) -> HashMap<i32, String> {
    let mut rows = HashMap::new();
    for line in output.lines() {
        let f = split_fields(line, 2);
        let Some(pid) = f.first().and_then(|p| p.parse::<i32>().ok()) else {
            continue;
        };
        rows.insert(
            pid,
            f.get(1)
                .map(|a| truncate_chars(a, MAX_ARGS_CHARS))
                .unwrap_or_default(),
        );
    }
    rows
}

fn is_size(token: &str) -> bool {
    let Some(unit) = token.chars().last() else {
        return false;
    };
    let number = &token[..token.len() - 1];
    "BKMGT".contains(unit)
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The size token right before `" keyword"` in a line, such as "15G" in "15G used".
fn size_before(keyword: &str, line: &str) -> Option<i64> {
    let needle = format!(" {keyword}");
    let mut search = 0;
    while let Some(found) = line[search..].find(&needle) {
        let at = search + found;
        let token = line[..at].rsplit([' ', '(', ',']).next().unwrap_or("");
        if is_size(token) {
            return Some(parse_size(token));
        }
        search = at + needle.len();
    }
    None
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TopOutput {
    /// pid to (footprint, compressed)
    pub per_pid: HashMap<i32, (i64, i64)>,
    pub used: i64,
    pub compressor: i64,
}

/// `top -l 1 -stats pid,mem,cmprs`
pub fn parse_top(output: &str) -> TopOutput {
    let mut top = TopOutput::default();
    let mut in_table = false;
    for line in output.lines() {
        if line.starts_with("PhysMem:") {
            top.used = size_before("used", line).unwrap_or(0);
            top.compressor = size_before("compressor", line).unwrap_or(0);
        } else if line.starts_with("PID") {
            in_table = true;
        } else if in_table {
            let f: Vec<&str> = line.split(' ').filter(|s| !s.is_empty()).collect();
            if f.len() < 3 {
                continue;
            }
            let Ok(pid) = f[0].parse::<i32>() else {
                continue;
            };
            top.per_pid
                .insert(pid, (parse_size(f[1]), parse_size(f[2])));
        }
    }
    top
}

/// `sysctl -n vm.swapusage`: (used, total)
pub fn parse_swap_usage(line: &str) -> (i64, i64) {
    let value = |key: &str| -> i64 {
        let needle = format!("{key} = ");
        line.find(&needle)
            .map(|at| &line[at + needle.len()..])
            .and_then(|rest| rest.split(' ').next())
            .filter(|t| is_size(t))
            .map(parse_size)
            .unwrap_or(0)
    };
    (value("used"), value("total"))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcArgs {
    pub args: String,
    pub env: HashMap<String, String>,
}

const ALLOWED_ENV_KEYS: [&str; 3] = ["CLAUDE_CODE_SESSION_ID", "PWD", "XPC_SERVICE_NAME"];

/// The `KERN_PROCARGS2` buffer: argc, the exec path, NUL padding, argv, then the environment.
pub fn parse_procargs2(buffer: &[u8]) -> Option<ProcArgs> {
    if buffer.len() < 4 {
        return None;
    }
    let argc = i32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]);
    if argc < 0 {
        return None;
    }
    let mut pos = 4;
    let next_string = |pos: &mut usize| -> Option<String> {
        if *pos >= buffer.len() {
            return None;
        }
        let end = buffer[*pos..]
            .iter()
            .position(|&b| b == 0)
            .map(|i| *pos + i)
            .unwrap_or(buffer.len());
        let text = String::from_utf8_lossy(&buffer[*pos..end]).into_owned();
        *pos = (end + 1).min(buffer.len());
        Some(text)
    };

    next_string(&mut pos);
    // The kernel pads the exec path with NULs before argv begins.
    while pos < buffer.len() && buffer[pos] == 0 {
        pos += 1;
    }

    let mut args = Vec::new();
    for _ in 0..argc {
        let Some(arg) = next_string(&mut pos) else {
            break;
        };
        args.push(arg);
    }

    let mut env = HashMap::new();
    while let Some(entry) = next_string(&mut pos) {
        if entry.is_empty() {
            break;
        }
        let Some((key, value)) = entry.split_once('=') else {
            continue;
        };
        if ALLOWED_ENV_KEYS.contains(&key) {
            env.insert(key.to_string(), value.to_string());
        }
    }
    Some(ProcArgs {
        args: truncate_chars(&args.join(" "), MAX_ARGS_CHARS),
        env,
    })
}
