//! A quick look at all processes. Asking for their commands is slow, so only this tells which ones are new.

use std::collections::HashMap;
use std::mem::{size_of, MaybeUninit};

/// What changes when a number belongs to another process, when a script becomes the agent, or when the parent ends.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mark {
    /// In unix seconds.
    pub started: u64,
    micros: u64,
    parent: u32,
    name: [libc::c_char; 16],
}

/// The processes of this user by their numbers. Those of others tell nothing about themselves.
pub fn marks() -> HashMap<u32, Mark> {
    // SAFETY: without a buffer it only counts.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    // Some may start in between.
    let mut pids = vec![0 as libc::pid_t; usize::try_from(count).unwrap_or(0) + 64];
    // SAFETY: the size is that of the buffer, in bytes.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * size_of::<libc::pid_t>()) as i32) };
    pids.truncate(usize::try_from(count).unwrap_or(0));
    pids.into_iter().filter(|p| *p > 0).filter_map(|p| Some((p as u32, mark(p)?))).collect()
}

fn mark(pid: libc::pid_t) -> Option<Mark> {
    const SIZE: i32 = size_of::<libc::proc_bsdinfo>() as i32;
    let mut info = MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    // SAFETY: the size is that of the buffer, and only a full answer is read.
    let info = unsafe {
        if libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), SIZE) != SIZE {
            return None;
        }
        info.assume_init()
    };
    Some(Mark { started: info.pbi_start_tvsec, micros: info.pbi_start_tvusec, parent: info.pbi_ppid, name: info.pbi_comm })
}
