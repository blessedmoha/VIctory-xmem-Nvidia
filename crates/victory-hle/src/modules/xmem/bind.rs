use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Open,
    Replace,
    Close,
    Empty,
}

fn mode(physical: &Physical, op: &Op) -> Mode {
    match (physical.views.contains_key(&op.at), op.slice.is_some()) {
        (true, true) => Mode::Replace,
        (true, false) => Mode::Close,
        (false, true) => Mode::Open,
        (false, false) => Mode::Empty,
    }
}

fn compatible(first: &Op, next: &Op, n: usize) -> bool {
    first.at.checked_add(n * PAGE) == Some(next.at)
        && match (&first.slice, &next.slice) {
            (Some(a), Some(b)) => {
                Arc::ptr_eq(&a.section, &b.section) && a.index.checked_add(n) == Some(b.index)
            }
            (None, None) => true,
            _ => false,
        }
}

fn run(physical: &mut Physical, ops: &[Op], mode: Mode) -> bool {
    if mode == Mode::Empty {
        return true;
    }
    let base = ops[0].at;
    let len = ops.len() * PAGE;
    if mode != Mode::Open {
        victory_gpu::title_memory_unmapping(base, len);
    }
    let Some(first) = &ops[0].slice else {
        let Some(gone) = victory_gpu::um::lazy::unbind(base, len) else {
            return false;
        };
        for op in ops {
            physical.views.remove(&op.at);
        }
        return gone;
    };
    first.section.settle(base);
    match victory_gpu::um::lazy::bind(first.section.um, (first.index * PAGE) as u64, len, base) {
        Some(true) => {}
        _ => return false,
    }
    for op in ops {
        let s = op.slice.as_ref().unwrap();
        physical.views.insert(op.at, s.clone());
    }
    victory_gpu::title_memory_remapped(base, len);
    for op in ops {
        let s = op.slice.as_ref().unwrap();
        victory_gpu::title_memory_view(
            op.at,
            PAGE,
            s.section.handle as usize,
            (s.index * PAGE) as u64,
        );
    }
    static CALLS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
    let pages = CALLS[0].fetch_add(ops.len() as u64, Ordering::Relaxed) + ops.len() as u64;
    if mode == Mode::Replace {
        CALLS[2].fetch_add(ops.len() as u64, Ordering::Relaxed);
    }
    let runs = CALLS[1].fetch_add(1, Ordering::Relaxed) + 1;
    if runs.is_power_of_two() {
        tracing::info!(
            pages,
            runs,
            replacements = CALLS[2].load(Ordering::Relaxed),
            "lazy page binding runs"
        );
    }
    true
}

/// A diagnosis (`VICTORY_HEAT_LOG=1`), every 10 s at a mapping call: the
/// mapped pages by GiB of title address (pages, whether the reservation is
/// write-combined, the sections), and how many addresses show each page.
fn summary(physical: &Physical) {
    use std::collections::BTreeMap;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("VICTORY_HEAT_LOG").is_some_and(|v| v == "1")) {
        return;
    }
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|t| t.elapsed().as_secs() < 10) {
        return;
    }
    *last = Some(std::time::Instant::now());
    let mut regions: BTreeMap<usize, (usize, usize, BTreeMap<u32, usize>)> = BTreeMap::new();
    let mut shown: HashMap<(u32, usize), u32> = HashMap::new();
    for (&at, slice) in &physical.views {
        let r = regions.entry(at >> 30).or_default();
        r.0 += 1;
        if combined_at(at) {
            r.1 += 1;
        }
        *r.2.entry(slice.section.um).or_default() += 1;
        *shown.entry((slice.section.um, slice.index)).or_default() += 1;
    }
    let mut times = [0usize; 4];
    for &n in shown.values() {
        times[(n as usize).min(4) - 1] += 1;
    }
    let text = regions
        .iter()
        .map(|(gib, (pages, combined, sections))| {
            format!(
                "{:#x}:{}MB(wc {}MB; pools {:?})",
                gib << 30,
                pages * PAGE >> 20,
                combined * PAGE >> 20,
                sections.iter().map(|(id, n)| (*id, n * PAGE >> 20)).collect::<Vec<_>>()
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    tracing::info!(
        "heat: physical pages mapped by GiB of address: {text}; distinct pages {} MB, shown at 1/2/3/4+ addresses: {:?} MB",
        shown.len() * PAGE >> 20,
        times.map(|n| n * PAGE >> 20)
    );
}

pub(super) fn apply(physical: &mut Physical, ops: Vec<Op>) -> bool {
    summary(physical);
    let mut ops = ops.into_iter().peekable();
    let mut ok = true;
    while let Some(first) = ops.next() {
        let kind = mode(physical, &first);
        let mut group = vec![first];
        while ops
            .peek()
            .is_some_and(|p| mode(physical, p) == kind && compatible(&group[0], p, group.len()))
        {
            group.push(ops.next().unwrap());
        }
        if !run(physical, &group, kind) {
            tracing::warn!(
                at = format_args!("{:#x}", group[0].at),
                pages = group.len(),
                "the driver did not map pages in the table"
            );
            ok = false;
        }
    }
    ok
}
