//! Windows collection: a Toolhelp32 process list, then per process its memory counters, owner,
//! command line, working folder and environment. Shared split reads each working-set page.
//!
//! Without administrator rights some processes (other users', protected ones) cannot be opened
//! fully; they still appear with whatever could be read, and shared split leaves them unsplit.
use super::parallel_map;
use super::regions::WorkingSetTally;
use crate::model::{file_name, Owner, Platform, ProcessRecord, Snapshot, SystemTotals};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;
use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::{
    CloseHandle, LocalFree, FILETIME, HANDLE, INVALID_HANDLE_VALUE, UNICODE_STRING,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{
    GetTokenInformation, LookupAccountSidW, TokenUser, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, QueryWorkingSet, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_BASIC_INFORMATION, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};

const PROCESS_COMMAND_LINE_INFORMATION: i32 = 60;
const SYSTEM_PAGE_FILE_INFORMATION: i32 = 18;
const ERROR_BAD_LENGTH: u32 = 24;
const MAX_ENVIRONMENT_BYTES: usize = 1 << 20;
const MAX_ARGS_CHARS: usize = super::parsers::MAX_ARGS_CHARS;

/// Offsets into the 64-bit PEB and RTL_USER_PROCESS_PARAMETERS. They have not changed since Vista.
const PEB_PROCESS_PARAMETERS: usize = 0x20;
const PARAMS_CURRENT_DIRECTORY: usize = 0x38;
const PARAMS_ENVIRONMENT: usize = 0x80;
const PARAMS_ENVIRONMENT_SIZE: usize = 0x3F0;

/// A process handle that closes itself.
struct Handle(HANDLE);

impl Handle {
    fn open(pid: u32, access: u32) -> Option<Handle> {
        let h = unsafe { OpenProcess(access, 0, pid) };
        (!h.is_null()).then_some(Handle(h))
    }

    /// Opens with the most access we can get, falling back to query-only.
    fn open_best(pid: u32) -> Option<(Handle, bool)> {
        if let Some(h) = Handle::open(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ) {
            return Some((h, true));
        }
        if let Some(h) = Handle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ) {
            return Some((h, true));
        }
        Handle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION).map(|h| (h, false))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn wide_to_string(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Entry {
    pid: u32,
    ppid: u32,
    exe: String,
}

fn list_processes() -> Result<Vec<Entry>, String> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err("CreateToolhelp32Snapshot failed".into());
        }
        let snap = Handle(snap);
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut entries = Vec::new();
        let mut ok = Process32FirstW(snap.0, &mut entry);
        while ok != 0 {
            entries.push(Entry {
                pid: entry.th32ProcessID,
                ppid: entry.th32ParentProcessID,
                exe: wide_to_string(&entry.szExeFile),
            });
            ok = Process32NextW(snap.0, &mut entry);
        }
        Ok(entries)
    }
}

fn image_path(h: &Handle) -> Option<String> {
    let mut buffer = vec![0u16; 32_768];
    let mut size = buffer.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut size)
    };
    (ok != 0).then(|| String::from_utf16_lossy(&buffer[..size as usize]))
}

fn creation_time(h: &Handle) -> Option<u64> {
    unsafe {
        let (mut created, mut exited, mut kernel, mut user): (
            FILETIME,
            FILETIME,
            FILETIME,
            FILETIME,
        ) = (zeroed(), zeroed(), zeroed(), zeroed());
        let ok = GetProcessTimes(h.0, &mut created, &mut exited, &mut kernel, &mut user);
        (ok != 0).then_some((created.dwHighDateTime as u64) << 32 | created.dwLowDateTime as u64)
    }
}

/// (working set, private commit)
fn memory_counters(h: &Handle) -> Option<(i64, i64)> {
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = zeroed();
        counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = GetProcessMemoryInfo(
            h.0,
            &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            counters.cb,
        );
        (ok != 0).then_some((counters.WorkingSetSize as i64, counters.PrivateUsage as i64))
    }
}

fn sid_string(sid: *mut c_void) -> Option<String> {
    unsafe {
        let mut text: *mut u16 = null_mut();
        if ConvertSidToStringSidW(sid, &mut text) == 0 || text.is_null() {
            return None;
        }
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text as *mut c_void);
        Some(s)
    }
}

fn account_name(sid: *mut c_void) -> Option<String> {
    unsafe {
        let mut name = vec![0u16; 256];
        let mut domain = vec![0u16; 256];
        let (mut name_len, mut domain_len) = (name.len() as u32, domain.len() as u32);
        let mut use_: i32 = 0;
        let ok = LookupAccountSidW(
            null(),
            sid,
            name.as_mut_ptr(),
            &mut name_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut use_,
        );
        if ok == 0 {
            return None;
        }
        let name = wide_to_string(&name);
        let domain = wide_to_string(&domain);
        Some(if domain.is_empty() {
            name
        } else {
            format!("{domain}\\{name}")
        })
    }
}

fn account_names() -> &'static Mutex<HashMap<String, String>> {
    static NAMES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    NAMES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The owner bucket and a display name, from the process token.
fn owner(h: &Handle) -> Option<(Owner, String)> {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(h.0, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let token = Handle(token);
        let mut buffer = vec![0u8; 256];
        let mut needed = 0u32;
        if GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr() as *mut c_void,
            buffer.len() as u32,
            &mut needed,
        ) == 0
        {
            buffer.resize(needed as usize, 0);
            if GetTokenInformation(
                token.0,
                TokenUser,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
                &mut needed,
            ) == 0
            {
                return None;
            }
        }
        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        let sid = user.User.Sid;
        let sid_text = sid_string(sid)?;
        let owner = match sid_text.as_str() {
            "S-1-5-18" => Owner::System,
            "S-1-5-19" | "S-1-5-20" => Owner::Service,
            s if s.starts_with("S-1-5-80-")
                || s.starts_with("S-1-5-90-")
                || s.starts_with("S-1-5-96-") =>
            {
                Owner::Service
            }
            _ => Owner::User,
        };
        let cached = account_names()
            .lock()
            .ok()
            .and_then(|m| m.get(&sid_text).cloned());
        let name = match cached {
            Some(name) => name,
            None => {
                let name = account_name(sid).unwrap_or_else(|| sid_text.clone());
                if let Ok(mut m) = account_names().lock() {
                    m.insert(sid_text, name.clone());
                }
                name
            }
        };
        Some((owner, name))
    }
}

fn query_info(h: &Handle, class: i32, buffer: &mut Vec<u8>) -> bool {
    unsafe {
        let mut needed = 0u32;
        let mut status = NtQueryInformationProcess(
            h.0,
            class,
            buffer.as_mut_ptr() as *mut c_void,
            buffer.len() as u32,
            &mut needed,
        );
        if status < 0 && needed as usize > buffer.len() && (needed as usize) < (1 << 20) {
            buffer.resize(needed as usize, 0);
            status = NtQueryInformationProcess(
                h.0,
                class,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
                &mut needed,
            );
        }
        status >= 0
    }
}

fn read_unicode_string_at(buffer: &[u8]) -> String {
    let us = unsafe { &*(buffer.as_ptr() as *const UNICODE_STRING) };
    if us.Buffer.is_null() || us.Length == 0 {
        return String::new();
    }
    // The string's buffer follows the header inside the same allocation.
    let len = us.Length as usize / 2;
    let start = (us.Buffer as usize).wrapping_sub(buffer.as_ptr() as usize);
    if start + len * 2 > buffer.len() {
        return String::new();
    }
    let chars: Vec<u16> = buffer[start..start + len * 2]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&chars)
}

fn command_line(h: &Handle) -> Option<String> {
    let mut buffer = vec![0u8; 4096];
    if !query_info(h, PROCESS_COMMAND_LINE_INFORMATION, &mut buffer) {
        return None;
    }
    let text = read_unicode_string_at(&buffer);
    Some(text.chars().take(MAX_ARGS_CHARS).collect())
}

fn read_remote(h: &Handle, address: usize, len: usize) -> Option<Vec<u8>> {
    let mut buffer = vec![0u8; len];
    let mut read = 0usize;
    let ok = unsafe {
        ReadProcessMemory(
            h.0,
            address as *const c_void,
            buffer.as_mut_ptr() as *mut c_void,
            len,
            &mut read,
        )
    };
    (ok != 0 && read == len).then_some(buffer)
}

fn read_usize(h: &Handle, address: usize) -> Option<usize> {
    read_remote(h, address, size_of::<usize>()).map(|b| usize::from_le_bytes(b.try_into().unwrap()))
}

fn read_remote_unicode(h: &Handle, header: usize) -> Option<String> {
    let raw = read_remote(h, header, size_of::<UNICODE_STRING>())?;
    let us = unsafe { &*(raw.as_ptr() as *const UNICODE_STRING) };
    if us.Buffer.is_null() || us.Length == 0 {
        return Some(String::new());
    }
    let bytes = read_remote(h, us.Buffer as usize, us.Length as usize)?;
    let chars: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(String::from_utf16_lossy(&chars))
}

/// The working folder and the environment variables memmap uses, read from the process's PEB.
#[cfg(target_pointer_width = "64")]
fn peb_details(h: &Handle) -> Option<(Option<String>, HashMap<String, String>)> {
    let mut info = vec![0u8; size_of::<PROCESS_BASIC_INFORMATION>()];
    if !query_info(h, ProcessBasicInformation, &mut info) {
        return None;
    }
    let basic = unsafe { &*(info.as_ptr() as *const PROCESS_BASIC_INFORMATION) };
    let peb = basic.PebBaseAddress as usize;
    if peb == 0 {
        return None;
    }
    let params = read_usize(h, peb + PEB_PROCESS_PARAMETERS)?;
    let cwd = read_remote_unicode(h, params + PARAMS_CURRENT_DIRECTORY)
        .map(|c| c.trim_end_matches('\\').to_string())
        .filter(|c| !c.is_empty());
    let mut env = HashMap::new();
    if let (Some(block), Some(size)) = (
        read_usize(h, params + PARAMS_ENVIRONMENT),
        read_usize(h, params + PARAMS_ENVIRONMENT_SIZE),
    ) {
        if block != 0 && size > 0 {
            if let Some(bytes) = read_remote(h, block, size.min(MAX_ENVIRONMENT_BYTES)) {
                env = parse_environment_block(&bytes);
            }
        }
    }
    Some((cwd, env))
}

#[cfg(not(target_pointer_width = "64"))]
fn peb_details(_h: &Handle) -> Option<(Option<String>, HashMap<String, String>)> {
    None
}

const ALLOWED_ENV_KEYS: [&str; 1] = ["CLAUDE_CODE_SESSION_ID"];

/// A UTF-16 environment block: NAME=value entries separated by NULs, ending with an empty one.
pub fn parse_environment_block(bytes: &[u8]) -> HashMap<String, String> {
    let chars: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let mut env = HashMap::new();
    for entry in chars.split(|&c| c == 0) {
        if entry.is_empty() {
            break;
        }
        let text = String::from_utf16_lossy(entry);
        // Entries such as "=C:=C:\" start with '=': skip past it when looking for the separator.
        let Some(eq) = text
            .char_indices()
            .skip(1)
            .find(|&(_, c)| c == '=')
            .map(|(i, _)| i)
        else {
            continue;
        };
        let key = &text[..eq];
        if let Some(allowed) = ALLOWED_ENV_KEYS
            .iter()
            .find(|k| k.eq_ignore_ascii_case(key))
        {
            env.insert(allowed.to_string(), text[eq + 1..].to_string());
        }
    }
    env
}

fn page_size() -> i64 {
    let mut info: SYSTEM_INFO = unsafe { zeroed() };
    unsafe { GetSystemInfo(&mut info) };
    info.dwPageSize as i64
}

/// Shared split from the working set: every resident page with its shared flag and share count.
fn working_set_split(h: &Handle, page_size: i64) -> Option<crate::model::SplitFigures> {
    let mut entries: usize = 4096;
    loop {
        let mut buffer = vec![0usize; entries + 1];
        let ok = unsafe {
            QueryWorkingSet(
                h.0,
                buffer.as_mut_ptr() as *mut c_void,
                (buffer.len() * size_of::<usize>()) as u32,
            )
        };
        let count = buffer[0];
        if ok == 0 {
            let error = unsafe { windows_sys::Win32::Foundation::GetLastError() };
            if error == ERROR_BAD_LENGTH && count > entries && count < (1 << 28) {
                entries = count + count / 8 + 256;
                continue;
            }
            return None;
        }
        let mut tally = WorkingSetTally::default();
        for &flags in &buffer[1..=count.min(entries)] {
            let share_count = ((flags >> 5) & 0b111) as u32;
            let shared = (flags >> 8) & 1 == 1;
            tally.add_page(shared, share_count);
        }
        return Some(tally.figures(page_size));
    }
}

fn product_names() -> &'static Mutex<HashMap<String, Option<String>>> {
    static NAMES: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    NAMES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn version_string(data: &[u8], name: &str) -> Option<String> {
    unsafe {
        // Look up the first translation, then fall back to US English, Unicode.
        let mut ptr: *mut c_void = null_mut();
        let mut len = 0u32;
        let mut langs = vec![];
        if VerQueryValueW(
            data.as_ptr() as *const c_void,
            to_wide("\\VarFileInfo\\Translation").as_ptr(),
            &mut ptr,
            &mut len,
        ) != 0
            && !ptr.is_null()
        {
            let pairs = std::slice::from_raw_parts(ptr as *const u16, len as usize / 2);
            for pair in pairs.as_chunks::<2>().0 {
                langs.push(format!("{:04x}{:04x}", pair[0], pair[1]));
            }
        }
        langs.push("040904b0".into());
        for lang in langs {
            let key = to_wide(&format!("\\StringFileInfo\\{lang}\\{name}"));
            if VerQueryValueW(
                data.as_ptr() as *const c_void,
                key.as_ptr(),
                &mut ptr,
                &mut len,
            ) != 0
                && !ptr.is_null()
                && len > 1
            {
                let text =
                    wide_to_string(std::slice::from_raw_parts(ptr as *const u16, len as usize));
                let text = text
                    .replace(['®', '™'], "")
                    .replace("(R)", "")
                    .replace("(TM)", "");
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
        None
    }
}

fn read_product_name(path: &str) -> Option<String> {
    unsafe {
        let wide = to_wide(path);
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr() as *mut c_void) == 0 {
            return None;
        }
        version_string(&data, "ProductName").or_else(|| version_string(&data, "FileDescription"))
    }
}

fn windows_dir() -> &'static str {
    static DIR: OnceLock<String> = OnceLock::new();
    DIR.get_or_init(|| {
        std::env::var("SystemRoot")
            .unwrap_or_else(|_| "C:\\Windows".into())
            .to_ascii_lowercase()
            + "\\"
    })
}

/// The app a process belongs to: the product name of executables outside the Windows folder.
/// Windows's own programs get none, so they inherit their parent's app, like command-line tools on macOS.
fn app_for(path: &str) -> Option<String> {
    if path.is_empty() || path.to_ascii_lowercase().starts_with(windows_dir()) {
        return None;
    }
    if let Some(cached) = product_names()
        .lock()
        .ok()
        .and_then(|m| m.get(path).cloned())
    {
        return cached;
    }
    let name = read_product_name(path).or_else(|| {
        Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
    });
    if let Ok(mut m) = product_names().lock() {
        m.insert(path.to_string(), name.clone());
    }
    name
}

struct Probe {
    record: ProcessRecord,
    created: Option<u64>,
}

fn probe(entry: &Entry, split: bool, page_size: i64) -> Probe {
    let opened = Handle::open_best(entry.pid);
    let h = opened.as_ref().map(|(h, _)| h);
    let can_read = opened.as_ref().is_some_and(|(_, read)| *read);
    let path = h.and_then(image_path).unwrap_or_default();
    let name = if path.is_empty() {
        entry.exe.clone()
    } else {
        file_name(&path).to_string()
    };
    let (rss, commit) = h.and_then(memory_counters).unwrap_or((0, 0));
    let (owner, user) = h
        .and_then(owner)
        .unwrap_or((Owner::System, "unknown".into()));
    let (cwd, env) = if can_read {
        h.and_then(peb_details).unwrap_or_default()
    } else {
        Default::default()
    };
    let args = h
        .and_then(command_line)
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| {
            if path.is_empty() {
                name.clone()
            } else {
                path.clone()
            }
        });
    let split_figures = if split && can_read {
        h.and_then(|h| working_set_split(h, page_size))
    } else {
        None
    };
    Probe {
        created: h.and_then(creation_time),
        record: ProcessRecord {
            pid: entry.pid as i32,
            ppid: entry.ppid as i32,
            owner,
            user,
            app: app_for(&path),
            name,
            args,
            session: env.get("CLAUDE_CODE_SESSION_ID").cloned(),
            cwd,
            xpc_service: None,
            rss,
            footprint: commit,
            compressed: 0,
            split: split_figures,
            path,
        },
    }
}

fn page_file_usage(page_size: i64) -> (i64, i64) {
    let mut buffer = vec![0u8; 4096];
    let mut needed = 0u32;
    let status = unsafe {
        NtQuerySystemInformation(
            SYSTEM_PAGE_FILE_INFORMATION,
            buffer.as_mut_ptr() as *mut c_void,
            buffer.len() as u32,
            &mut needed,
        )
    };
    if status < 0 {
        return (0, 0);
    }
    let (mut used, mut total) = (0i64, 0i64);
    let mut offset = 0usize;
    loop {
        if offset + 16 > buffer.len() {
            break;
        }
        let field = |at: usize| {
            u32::from_le_bytes(buffer[offset + at..offset + at + 4].try_into().unwrap())
        };
        let (next, size, in_use) = (field(0), field(4), field(8));
        total += size as i64 * page_size;
        used += in_use as i64 * page_size;
        if next == 0 {
            break;
        }
        offset += next as usize;
    }
    (used, total)
}

pub fn collect(split: bool) -> Result<Snapshot, String> {
    let start = Instant::now();
    let page_size = page_size();
    // pid 0 is the System Idle Process, which holds no memory.
    let entries: Vec<Entry> = list_processes()?
        .into_iter()
        .filter(|e| e.pid != 0)
        .collect();
    let probes = parallel_map(&entries, |e| probe(e, split, page_size));

    // Windows reuses pids: a "parent" created after its child is a different process.
    let created: HashMap<i32, u64> = probes
        .iter()
        .filter_map(|p| p.created.map(|c| (p.record.pid, c)))
        .collect();
    let mut records: Vec<ProcessRecord> = probes
        .into_iter()
        .map(|p| {
            let mut r = p.record;
            if let (Some(child), Some(&parent)) = (p.created, created.get(&r.ppid)) {
                if parent > child {
                    r.ppid = -1;
                }
            }
            r
        })
        .collect();
    records.sort_by_key(|r| r.pid);

    let mut status: MEMORYSTATUSEX = unsafe { zeroed() };
    status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    unsafe { GlobalMemoryStatusEx(&mut status) };
    let physical = status.ullTotalPhys as i64;
    let used = physical - status.ullAvailPhys as i64;
    let compressor = records
        .iter()
        .find(|r| r.name == "Memory Compression")
        .map(|r| r.rss)
        .unwrap_or(0);
    let (swap_used, swap_total) = page_file_usage(page_size);
    let inspected = records.iter().filter(|r| r.split.is_some()).count();

    Ok(Snapshot {
        platform: Platform::Windows,
        processes: records,
        system: SystemTotals {
            used,
            compressor,
            physical,
            swap_used,
            swap_total,
        },
        inspected,
        collected_ms: start.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_environment_block() {
        let text = "=C:=C:\\work\0Path=C:\\bin\0claude_code_session_id=abc\0\0junk=1\0";
        let bytes: Vec<u8> = text.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        let env = parse_environment_block(&bytes);
        assert_eq!(
            env.get("CLAUDE_CODE_SESSION_ID").map(String::as_str),
            Some("abc")
        );
        assert_eq!(env.len(), 1);
    }

    #[test]
    fn collects_this_process() {
        let snap = collect(true).expect("collect");
        let me = std::process::id() as i32;
        let mine = snap
            .processes
            .iter()
            .find(|p| p.pid == me)
            .expect("own process listed");
        assert!(mine.rss > 0 && mine.footprint > 0);
        assert!(!mine.path.is_empty() && !mine.args.is_empty());
        assert!(mine.cwd.is_some(), "own working folder read from the PEB");
        let split = mine.split.as_ref().expect("own process inspected");
        assert!(split.private_resident > 0);
        assert!(snap.system.physical > 0 && snap.system.used > 0);
        assert!(snap.processes.len() > 20);
    }
}
