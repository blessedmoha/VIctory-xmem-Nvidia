//! A diagnosis (`VICTORY_HEAT_LOG=1`): which 256 MiB regions of title memory
//! the title's draws name as vertex buffers, index buffers and root views,
//! counted where the list calls are translated. It shows where the memory the
//! card reads for geometry lies, to tell it from texture sources.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;

const REGIONS: usize = 4096;
const SHIFT: u32 = 28;

pub(crate) const VERTEX: usize = 0;
pub(crate) const INDEX: usize = 1;
pub(crate) const VIEW: usize = 2;

static BYTES: [[AtomicU64; REGIONS]; 3] = [const { [const { AtomicU64::new(0) }; REGIONS] }; 3];
static CALLS: [[AtomicU64; REGIONS]; 3] = [const { [const { AtomicU64::new(0) }; REGIONS] }; 3];

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HEAT_LOG").is_some_and(|v| v == "1"))
}

pub(crate) fn note(kind: usize, address: u64, bytes: u64) {
    if !on() || address == 0 {
        return;
    }
    let region = (address >> SHIFT) as usize;
    if region < REGIONS {
        BYTES[kind][region].fetch_add(bytes, Relaxed);
        CALLS[kind][region].fetch_add(1, Relaxed);
    }
}

/// The counts since the last line, by region (its start: calls and MB named).
pub(crate) fn line() -> Option<String> {
    if !on() {
        return None;
    }
    let mut out = String::new();
    for (kind, name) in ["vertex", "index", "views"].into_iter().enumerate() {
        let mut regions: Vec<(usize, u64, u64)> = (0..REGIONS)
            .filter_map(|r| {
                let calls = CALLS[kind][r].swap(0, Relaxed);
                let bytes = BYTES[kind][r].swap(0, Relaxed);
                (calls != 0).then_some((r, calls, bytes))
            })
            .collect();
        regions.sort_by_key(|&(_, calls, _)| std::cmp::Reverse(calls));
        let total: u64 = regions.iter().map(|r| r.1).sum();
        out.push_str(&format!(" | {name} {total} calls:"));
        for (r, calls, bytes) in regions.into_iter().take(14) {
            out.push_str(&format!(" {:#x}:{calls}/{}MB", (r as u64) << SHIFT, bytes >> 20));
        }
    }
    Some(out)
}
