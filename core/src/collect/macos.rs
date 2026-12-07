//! macOS collection: libproc for each process, plus `ps`, `top` and `sysctl` for what libproc
//! cannot see (other users' processes, compressed memory and system totals).
use super::parallel_map;
use super::parsers::{
    parse_procargs2, parse_ps, parse_ps_args, parse_swap_usage, parse_top, ProcArgs, PsRow,
};
use super::regions::{split_figures, RegionTally};
use crate::model::{
    file_name, outermost_mac_app, Owner, Platform, ProcessRecord, Snapshot, SystemTotals,
};
use std::collections::{BTreeSet, HashMap};
use std::ffi::{c_int, c_void};
use std::mem::{size_of, zeroed};
use std::process::{Command, Stdio};
use std::time::Instant;

const PROC_PIDREGIONINFO: c_int = 7;

/// `struct proc_regioninfo` from `<sys/proc_info.h>`.
#[repr(C)]
#[derive(Default)]
struct ProcRegionInfo {
    pri_protection: u32,
    pri_max_protection: u32,
    pri_inheritance: u32,
    pri_flags: u32,
    pri_offset: u64,
    pri_behavior: u32,
    pri_user_wired_count: u32,
    pri_user_tag: u32,
    pri_pages_resident: u32,
    pri_pages_shared_now_private: u32,
    pri_pages_swapped_out: u32,
    pri_pages_dirtied: u32,
    pri_ref_count: u32,
    pri_shadow_depth: u32,
    pri_share_mode: u32,
    pri_private_pages_resident: u32,
    pri_shared_pages_resident: u32,
    pri_obj_id: u32,
    pri_depth: u32,
    pri_address: u64,
    pri_size: u64,
}

fn run_tool(path: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("{path}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{path}: exit status {}",
            output.status.code().unwrap_or(-1)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn list_pids() -> Vec<i32> {
    unsafe {
        let count = libc::proc_listallpids(std::ptr::null_mut(), 0);
        if count <= 0 {
            return vec![];
        }
        let mut pids = vec![0i32; count as usize * 2];
        let filled = libc::proc_listallpids(
            pids.as_mut_ptr() as *mut c_void,
            (pids.len() * size_of::<i32>()) as c_int,
        );
        if filled <= 0 {
            return vec![];
        }
        pids.truncate(filled as usize);
        pids.retain(|&p| p > 0);
        pids
    }
}

fn pid_info<T>(pid: i32, flavor: c_int, arg: u64) -> Option<T> {
    unsafe {
        let mut info: T = zeroed();
        let size = size_of::<T>() as c_int;
        let got = libc::proc_pidinfo(pid, flavor, arg, &mut info as *mut T as *mut c_void, size);
        (got == size).then_some(info)
    }
}

fn bsd_info(pid: i32) -> Option<(i32, u32)> {
    pid_info::<libc::proc_bsdinfo>(pid, libc::PROC_PIDTBSDINFO, 0)
        .map(|i| (i.pbi_ppid as i32, i.pbi_uid))
}

fn resident_size(pid: i32) -> Option<i64> {
    pid_info::<libc::proc_taskinfo>(pid, libc::PROC_PIDTASKINFO, 0)
        .map(|i| i.pti_resident_size.min(i64::MAX as u64) as i64)
}

fn phys_footprint(pid: i32) -> Option<i64> {
    unsafe {
        let mut info: libc::rusage_info_v4 = zeroed();
        let status = libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V4,
            &mut info as *mut _ as *mut libc::rusage_info_t,
        );
        (status == 0).then(|| info.ri_phys_footprint.min(i64::MAX as u64) as i64)
    }
}

fn executable_path(pid: i32) -> Option<String> {
    let mut buffer = vec![0u8; 4096];
    let n =
        unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr() as *mut c_void, buffer.len() as u32) };
    if n <= 0 {
        return None;
    }
    buffer.truncate(n as usize);
    Some(String::from_utf8_lossy(&buffer).into_owned())
}

fn proc_args(pid: i32) -> Option<ProcArgs> {
    unsafe {
        let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
        let mut size: libc::size_t = 0;
        if libc::sysctl(
            mib.as_mut_ptr(),
            3,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
            || size == 0
        {
            return None;
        }
        let mut buffer = vec![0u8; size];
        if libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buffer.as_mut_ptr() as *mut c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        buffer.truncate(size);
        parse_procargs2(&buffer)
    }
}

/// Walks a process's memory regions. None when the process cannot be inspected.
pub fn walk_regions(pid: i32) -> Option<RegionTally> {
    let mut tally = RegionTally::default();
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as i64;
    let mut address: u64 = 0;
    while let Some(info) = pid_info::<ProcRegionInfo>(pid, PROC_PIDREGIONINFO, address) {
        tally.add(
            info.pri_share_mode,
            info.pri_ref_count,
            info.pri_obj_id as u64,
            info.pri_pages_resident,
            info.pri_pages_shared_now_private,
            info.pri_pages_swapped_out,
            page_size,
        );
        match info.pri_address.checked_add(info.pri_size) {
            Some(next) if next > address => address = next,
            _ => break,
        }
    }
    (address != 0).then_some(tally)
}

fn build_record(
    pid: i32,
    ps: &HashMap<i32, PsRow>,
    ps_args: &HashMap<i32, String>,
    top: &HashMap<i32, (i64, i64)>,
) -> Option<ProcessRecord> {
    let row = ps.get(&pid);
    let (ppid, uid) = bsd_info(pid).or_else(|| row.map(|r| (r.ppid, r.uid)))?;
    let path = executable_path(pid)
        .or_else(|| row.map(|r| r.comm.clone()))
        .unwrap_or_default();
    let args = proc_args(pid);
    let env = |key: &str| args.as_ref().and_then(|a| a.env.get(key).cloned());
    Some(ProcessRecord {
        pid,
        ppid,
        owner: Owner::from_uid(uid),
        user: uid.to_string(),
        name: file_name(&path).to_string(),
        args: args
            .as_ref()
            .map(|a| a.args.clone())
            .or_else(|| ps_args.get(&pid).cloned())
            .unwrap_or_else(|| path.clone()),
        app: outermost_mac_app(&path),
        session: env("CLAUDE_CODE_SESSION_ID"),
        cwd: env("PWD"),
        xpc_service: env("XPC_SERVICE_NAME"),
        rss: resident_size(pid).or(row.map(|r| r.rss)).unwrap_or(0),
        footprint: phys_footprint(pid)
            .or(top.get(&pid).map(|t| t.0))
            .unwrap_or(0),
        compressed: top.get(&pid).map(|t| t.1).unwrap_or(0),
        split: None,
        path,
    })
}

pub fn collect(split: bool) -> Result<Snapshot, String> {
    let start = Instant::now();
    let (ps_text, ps_args_text, top_text, memsize_text, swap_text) = std::thread::scope(|s| {
        let ps = s.spawn(|| run_tool("/bin/ps", &["-axo", "pid=,ppid=,uid=,rss=,comm="]));
        let ps_args = s.spawn(|| run_tool("/bin/ps", &["-axww", "-o", "pid=,args="]));
        let top = s.spawn(|| run_tool("/usr/bin/top", &["-l", "1", "-stats", "pid,mem,cmprs"]));
        let memsize = s.spawn(|| run_tool("/usr/sbin/sysctl", &["-n", "hw.memsize"]));
        let swap = s.spawn(|| run_tool("/usr/sbin/sysctl", &["-n", "vm.swapusage"]));
        let join = |h: std::thread::ScopedJoinHandle<'_, Result<String, String>>| {
            h.join()
                .unwrap_or_else(|_| Err("tool thread panicked".into()))
        };
        (
            join(ps),
            join(ps_args),
            join(top),
            join(memsize),
            join(swap),
        )
    });
    let ps = parse_ps(&ps_text?);
    let ps_args = parse_ps_args(&ps_args_text?);
    let top = parse_top(&top_text?);
    let (swap_used, swap_total) = parse_swap_usage(&swap_text?);
    let physical = memsize_text?.trim().parse::<i64>().unwrap_or(0);

    let pids: Vec<i32> = ps
        .keys()
        .copied()
        .chain(list_pids())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut records: Vec<ProcessRecord> =
        parallel_map(&pids, |&pid| build_record(pid, &ps, &ps_args, &top.per_pid))
            .into_iter()
            .flatten()
            .collect();

    let mut inspected = 0;
    if split {
        let record_pids: Vec<i32> = records.iter().map(|r| r.pid).collect();
        let tallies: HashMap<i32, RegionTally> = record_pids
            .iter()
            .zip(parallel_map(&record_pids, |&pid| walk_regions(pid)))
            .filter_map(|(&pid, t)| t.map(|t| (pid, t)))
            .collect();
        inspected = tallies.len();
        let figures = split_figures(&tallies);
        for r in &mut records {
            r.split = figures.get(&r.pid).cloned();
        }
    }

    Ok(Snapshot {
        platform: Platform::Mac,
        processes: records,
        system: SystemTotals {
            used: top.used,
            compressor: top.compressor,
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
    fn reads_own_process() {
        let me = std::process::id() as i32;
        assert!(list_pids().contains(&me));
        assert_eq!(bsd_info(me).map(|b| b.1), Some(unsafe { libc::getuid() }));
        assert!(resident_size(me).unwrap_or(0) > 0 && phys_footprint(me).unwrap_or(0) > 0);
        assert!(executable_path(me).is_some_and(|p| !p.is_empty()));
        assert!(proc_args(me).is_some_and(|a| !a.args.is_empty()));
        assert!(walk_regions(me).is_some_and(|t| t.private_resident > 0));
        assert!(
            walk_regions(1).is_none(),
            "launchd is not inspectable without root"
        );
    }

    #[test]
    fn vanished_process_returns_none() {
        let mut child = Command::new("/usr/bin/true").spawn().unwrap();
        let pid = child.id() as i32;
        child.wait().unwrap();
        assert!(bsd_info(pid).is_none() && proc_args(pid).is_none());
    }

    #[test]
    fn collects_live_snapshot() {
        let snap = collect(true).unwrap();
        let me = snap
            .processes
            .iter()
            .find(|p| p.pid == std::process::id() as i32)
            .unwrap();
        assert!(me.rss > 0 && me.footprint > 0 && !me.args.is_empty() && me.split.is_some());
        assert!(snap
            .processes
            .iter()
            .any(|p| p.pid == 1 && p.split.is_none() && p.rss > 0));
        assert!(snap.system.physical > 0 && snap.system.used > 0);
        assert!(snap.inspected > 0 && snap.inspected < snap.processes.len());
        let plain = collect(false).unwrap();
        assert!(plain.inspected == 0 && plain.processes.iter().all(|p| p.split.is_none()));
    }
}
