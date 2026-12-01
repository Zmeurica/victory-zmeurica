//! Rodie, step 0 (`docs/rodie-architecture.md`): which of the title's own
//! code makes the buffers whose memory the layer copies to the card every
//! frame (`VICTORY_RODIE_TRACE=1`; off by default).
//!
//! Each title buffer is noted when the title creates it (its title memory,
//! and the first return address on the stack outside this executable: the
//! title's code that called the device, as `module+offset`); each refresh
//! that copies bytes of title memory to a card copy is counted to the
//! buffer it lies in. A line every few seconds names the sites the most
//! bytes are copied for. Those are the title's allocators to port first:
//! give them memory the card uses as it is, and their copies go.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// `VICTORY_RODIE_TRACE=1`.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_RODIE_TRACE").is_some_and(|v| v == "1"))
}

/// A creation site: the title image's first two return addresses on the
/// stack (offsets into it), past any other module's frames (a shared helper
/// that every buffer is made through, `+0x6dd8b` in the first run, says
/// nothing of the allocator behind it).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Site {
    module: usize,
    offset: usize,
    then: usize,
}

/// Title buffers by the start of their memory: the end and the site.
static BUFFERS: Mutex<BTreeMap<u64, (u64, Site)>> = Mutex::new(BTreeMap::new());

/// Per site since the last line: refreshes, bytes copied; and since the
/// start: buffers made, their bytes.
static COPIED: Mutex<Option<HashMap<Site, [u64; 4]>>> = Mutex::new(None);


/// Title memory by the start of each allocation (`XMemVirtualAlloc`, kind
/// 0) or mapping (`XMemMapPhysicalPages`, kind 1): the end and the site.
/// Copies of memory no buffer covers (windows) are counted to the newest
/// mapping that covers them, else to the allocation.
static REGIONS: [Mutex<BTreeMap<u64, (u64, Site)>>; 2] = [const { Mutex::new(BTreeMap::new()) }; 2];

/// Per site of [`REGIONS`] since the last line: refreshes and bytes, kind.
static WINDOW_COPIED: Mutex<Option<HashMap<(u8, Site, u64, u64), [u64; 2]>>> = Mutex::new(None);

/// The title allocated (`kind` 0) or mapped pages into (1) `[start, start + len)`.
pub(crate) fn region(start: u64, len: u64, kind: u8) {
    if !on() || len == 0 {
        return;
    }
    let Some(site) = title_site() else { return };
    let mut regions = REGIONS[usize::from(kind.min(1))].lock().unwrap_or_else(|e| e.into_inner());
    // (A mapping over pages mapped before: the newest says.)
    let end = start + len;
    let covered: Vec<u64> = regions.range(start..end).map(|(s, _)| *s).collect();
    for s in covered {
        regions.remove(&s);
    }
    regions.insert(start, (end, site));
}

fn region_site(kind: usize, at: u64) -> Option<(Site, u64, u64)> {
    let regions = REGIONS[kind].lock().unwrap_or_else(|e| e.into_inner());
    regions.range(..=at).next_back().filter(|(_, (end, _))| at < *end).map(|(start, (end, site))| (*site, *start, *end - *start))
}
/// Refreshes counted to no known buffer since the last line, and bytes.
static UNKNOWN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The first return address outside this executable on the calling
/// thread's stack: the title's code that called the device.
#[cfg(windows)]
fn title_site() -> Option<Site> {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
        GetModuleHandleW,
    };
    let _ = GetModuleHandleW;
    let title = title_image();
    let mut frames = [std::ptr::null_mut(); 32];
    // SAFETY: room for the frames asked for.
    let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) };
    let mut found_first: Option<usize> = None;
    for &frame in &frames[..usize::from(n)] {
        let mut module = std::ptr::null_mut();
        // SAFETY: looks up the module holding the address, no reference taken.
        let found = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                frame as *const u16,
                &mut module,
            )
        };
        if found == 0 || Some(module as usize) != title {
            continue;
        }
        let offset = frame as usize - module as usize;
        match found_first {
            None => found_first = Some(offset),
            Some(first) => return Some(Site { module: module as usize, offset: first, then: offset }),
        }
    }
    found_first.zip(title).map(|(offset, module)| Site { module, offset, then: 0 })
}

/// The title's image: the module whose file name starts `victory-image`
/// (the title's executable as mapped here), found once.
#[cfg(windows)]
fn title_image() -> Option<usize> {
    static AT: OnceLock<Option<usize>> = OnceLock::new();
    *AT.get_or_init(|| {
        use windows_sys::Win32::System::ProcessStatus::{EnumProcessModules, GetModuleBaseNameW};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut modules = vec![std::ptr::null_mut(); 1024];
        let mut needed = 0u32;
        // SAFETY: this process; the buffer's size in bytes is passed.
        let ok = unsafe {
            EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), (modules.len() * size_of::<usize>()) as u32, &mut needed)
        };
        if ok == 0 {
            return None;
        }
        let n = (needed as usize / size_of::<usize>()).min(modules.len());
        modules[..n].iter().copied().find(|&m| {
            let mut name = [0u16; 260];
            // SAFETY: a module of this process; the buffer's length is passed.
            let len = unsafe { GetModuleBaseNameW(GetCurrentProcess(), m, name.as_mut_ptr(), name.len() as u32) };
            String::from_utf16_lossy(&name[..len as usize]).to_ascii_lowercase().starts_with("victory-image")
        }).map(|m| m as usize)
    })
}

#[cfg(not(windows))]
fn title_site() -> Option<Site> {
    None
}

/// The title made a buffer over `[start, start + len)`.
pub(crate) fn made(start: u64, len: u64) {
    if !on() || len == 0 {
        return;
    }
    let Some(site) = title_site() else { return };
    BUFFERS.lock().unwrap_or_else(|e| e.into_inner()).insert(start, (start + len, site));
    let mut copied = COPIED.lock().unwrap_or_else(|e| e.into_inner());
    let entry = copied.get_or_insert_with(HashMap::new).entry(site).or_insert([0; 4]);
    entry[2] += 1;
    entry[3] += len;
}

/// `bytes` of title memory at `at` were copied to a card copy.
pub(crate) fn copied(at: u64, bytes: u64) {
    if !on() || bytes == 0 {
        return;
    }
    count_kind(at, bytes);
    let site = {
        let buffers = BUFFERS.lock().unwrap_or_else(|e| e.into_inner());
        buffers.range(..=at).next_back().filter(|(_, (end, _))| at < *end).map(|(_, (_, site))| *site)
    };
    match site {
        Some(site) => {
            let mut copied = COPIED.lock().unwrap_or_else(|e| e.into_inner());
            let entry = copied.get_or_insert_with(HashMap::new).entry(site).or_insert([0; 4]);
            entry[0] += 1;
            entry[1] += bytes;
        }
        None => {
            UNKNOWN[0].fetch_add(1, Ordering::Relaxed);
            UNKNOWN[1].fetch_add(bytes, Ordering::Relaxed);
            count_age(at, bytes);
            // A window: to the mapping of its pages, else its allocation.
            let found = region_site(1, at).map(|(s, a, l)| (1u8, s, a, l)).or_else(|| region_site(0, at).map(|(s, a, l)| (0u8, s, a, l)));
            if let Some(key) = found {
                let mut w = WINDOW_COPIED.lock().unwrap_or_else(|e| e.into_inner());
                let e = w.get_or_insert_with(HashMap::new).entry(key).or_insert([0; 2]);
                e[0] += 1;
                e[1] += bytes;
            }
        }
    }
}



/// Buffers by the title's own buffer creation (`+0x6dc20`, rodie's hook on
/// it): by the start of their memory, the end and the kind the title gave
/// them (`docs/rodie/memory-sites.md`). A buffer made over memory another
/// one had takes its place (the older is gone: the title reuses its pools).
static TITLE_BUFFERS: std::sync::RwLock<BTreeMap<u64, (u64, u16)>> = std::sync::RwLock::new(BTreeMap::new());

/// Per kind: refreshes and bytes copied since the last line; buffers made
/// and their bytes since the start.
static BY_KIND: Mutex<Option<BTreeMap<u16, [u64; 4]>>> = Mutex::new(None);

/// Bytes copied since the last line that lie in no buffer the title's
/// creation made.
static NO_KIND: AtomicU64 = AtomicU64::new(0);

/// `VICTORY_RODIE_LENGTHS=1`: asks for title memory with no length (root
/// views) inside a buffer the title's creation made are given that buffer's
/// end (`crate::shadow`), so they can be placed like any sized ask instead
/// of copied. Off by default.
pub(crate) fn lengths() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_RODIE_LENGTHS").is_ok_and(|v| v.trim() == "1"))
}

/// Asks given a length by [`buffer_end`] since the start, and asks with no
/// length it found no buffer for.
static LENGTHS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The title's buffer creation made a buffer of `kind` over `[start, start + len)`.
pub(crate) fn title_buffer(start: u64, len: u64, kind: u16) {
    if !(on() || lengths()) || len == 0 {
        return;
    }
    insert_buffer(&mut TITLE_BUFFERS.write().unwrap_or_else(|e| e.into_inner()), start, len, kind);
    if !on() {
        return;
    }
    let mut by = BY_KIND.lock().unwrap_or_else(|e| e.into_inner());
    let e = by.get_or_insert_with(BTreeMap::new).entry(kind).or_insert([0; 4]);
    e[2] += 1;
    e[3] += len;
}

/// Puts a buffer in `map`, taking the place of every one it overlaps.
fn insert_buffer(map: &mut BTreeMap<u64, (u64, u16)>, start: u64, len: u64, kind: u16) {
    let end = start + len;
    if let Some((&s, &(e, _))) = map.range(..start).next_back()
        && e > start
    {
        map.remove(&s);
    }
    let over: Vec<u64> = map.range(start..end).map(|(s, _)| *s).collect();
    for s in over {
        map.remove(&s);
    }
    map.insert(start, (end, kind));
}

fn buffer_in(map: &BTreeMap<u64, (u64, u16)>, at: u64) -> Option<(u64, u16)> {
    map.range(..=at).next_back().filter(|(_, (end, _))| at < *end).map(|(_, v)| *v)
}

/// The end of the title's buffer holding `at`, with [`lengths`] on.
pub(crate) fn buffer_end(at: u64) -> Option<u64> {
    if !lengths() {
        return None;
    }
    let found = buffer_in(&TITLE_BUFFERS.read().unwrap_or_else(|e| e.into_inner()), at).map(|(end, _)| end);
    LENGTHS[usize::from(found.is_none())].fetch_add(1, Ordering::Relaxed);
    found
}

/// For the frame-rate line.
pub(crate) fn lengths_line() {
    if !lengths() {
        return;
    }
    tracing::info!(
        "rodie lengths (VICTORY_RODIE_LENGTHS=1): asks with no length given their title buffer's end since the start: {}, none found for: {}; title buffers known: {}",
        LENGTHS[0].load(Ordering::Relaxed),
        LENGTHS[1].load(Ordering::Relaxed),
        TITLE_BUFFERS.read().unwrap_or_else(|e| e.into_inner()).len()
    );
}

/// Counts a copy to the kind of the title's buffer it lies in.
fn count_kind(at: u64, bytes: u64) {
    let kind = buffer_in(&TITLE_BUFFERS.read().unwrap_or_else(|e| e.into_inner()), at).map(|(_, k)| k);
    match kind {
        Some(k) => {
            let mut by = BY_KIND.lock().unwrap_or_else(|e| e.into_inner());
            let e = by.get_or_insert_with(BTreeMap::new).entry(k).or_insert([0; 4]);
            e[0] += 1;
            e[1] += bytes;
        }
        None => {
            NO_KIND.fetch_add(bytes, Ordering::Relaxed);
        }
    }
}

fn kind_line(frames: f64) -> String {
    let mut kinds: Vec<(u16, [u64; 4])> = {
        let mut by = BY_KIND.lock().unwrap_or_else(|e| e.into_inner());
        let Some(map) = by.as_mut() else { return String::new() };
        let out = map.iter().map(|(k, v)| (*k, *v)).collect();
        for v in map.values_mut() {
            (v[0], v[1]) = (0, 0);
        }
        out
    };
    kinds.sort_by_key(|(_, v)| std::cmp::Reverse(v[1]));
    let none = NO_KIND.swap(0, Ordering::Relaxed);
    let list = kinds
        .iter()
        .map(|(k, v)| {
            format!(
                "kind {k:#06x} {:.2} MB in {:.0} refreshes ({} buffers, {:.1} MB made)",
                v[1] as f64 / frames / 1048576.0,
                v[0] as f64 / frames,
                v[2],
                v[3] as f64 / 1048576.0
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "title memory copied to the card per frame by the kind the title's buffer creation gave it: {:.2} MB in no buffer it made; {list}",
        none as f64 / frames / 1048576.0
    )
}

/// Page-mapping copies (`CopyPageMappings`) since the last line: batches,
/// ranges of pool pages (kind 0), their pages, ranges by length (1, 2-3,
/// 4-15, 16-63, 64 and more pages), batches whose ranges follow one
/// another in the pool (one run), and the breaks in the others.
static PAGE_MAPS: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

/// Pages of page-mapping copies by the range's kind (0, 1, 2, 3, other).
static KINDS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// A batch of a page-mapping copy: its pool ranges as (kind, first pool
/// page, pages), in order.
pub(crate) fn page_batch(destination: u64, ranges: &[(u32, u32, u32)]) {
    if !on() {
        return;
    }
    // When each destination page was mapped (or unmapped), for [`copied`].
    {
        let frame = crate::frame::current();
        let mut mapped = MAPPED_AT.lock().unwrap_or_else(|e| e.into_inner());
        let mapped = mapped.get_or_insert_with(HashMap::new);
        let mut at = destination;
        for &(kind, _, count) in ranges {
            for _ in 0..count {
                if kind == 2 {
                    mapped.remove(&(at >> 16));
                } else {
                    mapped.insert(at >> 16, frame);
                }
                at += 1 << 16;
            }
        }
    }
    PAGE_MAPS[0].fetch_add(1, Ordering::Relaxed);
    let mut next: Option<u32> = None;
    let mut breaks = 0u64;
    for &(kind, start, count) in ranges {
        KINDS[(kind as usize).min(4)].fetch_add(u64::from(count), Ordering::Relaxed);
        // (Kind 1 repeats one pool page `count` times; a page alone is
        // a range of one.)
        if kind != 0 && !(kind == 1 && count == 1) {
            next = None;
            continue;
        }
        PAGE_MAPS[1].fetch_add(1, Ordering::Relaxed);
        PAGE_MAPS[2].fetch_add(u64::from(count), Ordering::Relaxed);
        let bucket = match count {
            0..=1 => 3,
            2..=3 => 4,
            4..=15 => 5,
            16..=63 => 6,
            _ => 7,
        };
        PAGE_MAPS[bucket].fetch_add(1, Ordering::Relaxed);
        if next.is_some_and(|n| n != start) {
            breaks += 1;
        }
        next = start.checked_add(count);
    }
    if breaks == 0 {
        PAGE_MAPS[8].fetch_add(1, Ordering::Relaxed);
    }
    PAGE_MAPS[9].fetch_add(breaks, Ordering::Relaxed);
}


/// The frame each 64 KiB page of a page-mapping copy's destination was last
/// mapped in, by page number.
static MAPPED_AT: Mutex<Option<HashMap<u64, u64>>> = Mutex::new(None);

/// Window copies by the age of their page's mapping, since the last line:
/// refreshes and bytes in the frame it was mapped or the next (0), 2 to 30
/// frames after (1), later (2), on a page no page-mapping copy mapped (3).
static AGE: [[AtomicU64; 2]; 4] = [const { [const { AtomicU64::new(0) }; 2] }; 4];

fn count_age(at: u64, bytes: u64) {
    let frame = crate::frame::current();
    let mapped = MAPPED_AT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&(at >> 16)).copied());
    let bucket = match mapped.map(|f| frame.saturating_sub(f)) {
        Some(0..=1) => 0,
        Some(2..=30) => 1,
        Some(_) => 2,
        None => 3,
    };
    AGE[bucket][0].fetch_add(1, Ordering::Relaxed);
    AGE[bucket][1].fetch_add(bytes, Ordering::Relaxed);
}

fn age_line(frames: f64) -> String {
    let a: [[f64; 2]; 4] = std::array::from_fn(|i| std::array::from_fn(|j| AGE[i][j].swap(0, Ordering::Relaxed) as f64 / frames));
    format!(
        "windows' copies by the age of their page's mapping, per frame (refreshes / MB): mapped this frame or the last {:.0} / {:.2}, 2-30 frames ago {:.0} / {:.2}, older {:.0} / {:.2}, never mapped by a page-mapping copy {:.0} / {:.2}",
        a[0][0], a[0][1] / 1048576.0, a[1][0], a[1][1] / 1048576.0, a[2][0], a[2][1] / 1048576.0, a[3][0], a[3][1] / 1048576.0
    )
}

/// Guard write faults by the writing instruction's address (inside the
/// title image, as an offset; outside it, the address), counted lock-free
/// from the fault handler: [writer, faults in the 16 GB GPU space, other].
/// A writer's first fault on a guarded block opens it for the rest of the
/// frame, so faults count blocks written, not bytes.
const WRITERS: usize = 1024;
static WRITER: [[AtomicU64; 3]; WRITERS] = [const { [const { AtomicU64::new(0) }; 3] }; WRITERS];

/// The title's 16 GB GPU address space (`docs/rodie/memory-sites.md`).
const GPU_SPACE: std::ops::Range<u64> = 0x5_0000_0000..0x9_0000_0000;

/// A guard write fault at `at` by the instruction at `rip` (from the fault
/// handler: no lock, no allocation).
pub(crate) fn write_fault(at: usize, rip: usize) {
    if !on() {
        return;
    }
    let key = rip as u64;
    let column = if GPU_SPACE.contains(&(at as u64)) { 1 } else { 2 };
    let mut slot = (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54) as usize % WRITERS;
    for _ in 0..WRITERS {
        let w = &WRITER[slot];
        let owner = match w[0].compare_exchange(0, key, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => key,
            Err(now) => now,
        };
        if owner == key {
            w[column].fetch_add(1, Ordering::Relaxed);
            return;
        }
        slot = (slot + 1) % WRITERS;
    }
}

fn writer_line(frames: f64) -> String {
    let base = title_image().unwrap_or(0) as u64;
    let mut rows: Vec<(u64, u64, u64)> = WRITER
        .iter()
        .filter_map(|w| {
            let key = w[0].load(Ordering::Relaxed);
            let (a, b) = (w[1].swap(0, Ordering::Relaxed), w[2].swap(0, Ordering::Relaxed));
            (key != 0 && a + b > 0).then_some((key, a, b))
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1));
    rows.iter()
        .take(12)
        .map(|&(key, gpu, other)| {
            let at = if base != 0 && key >= base && key < base + (256 << 20) { format!("+{:#x}", key - base) } else { format!("{key:#x}") };
            format!("{at} {:.1} blocks in the GPU space, {:.1} elsewhere", gpu as f64 / frames, other as f64 / frames)
        })
        .collect::<Vec<_>>()
        .join("; ")
}
fn page_line(frames: f64) -> String {
    let v: [f64; 10] = std::array::from_fn(|i| PAGE_MAPS[i].swap(0, Ordering::Relaxed) as f64 / frames);
    let k: [f64; 5] = std::array::from_fn(|i| KINDS[i].swap(0, Ordering::Relaxed) as f64 / frames);
    format!(
        "page-mapping copies per frame (pages by kind 0 / 1 / 2 / 3 / other: {:.0} / {:.0} / {:.0} / {:.0} / {:.0}): ",
        k[0], k[1], k[2], k[3], k[4]
    ) + &format!(
        "{:.1} batches, {:.1} pool ranges of {:.0} pages; ranges by pages 1 / 2-3 / 4-15 / 16-63 / 64+: {:.1} / {:.1} / {:.1} / {:.1} / {:.1}; batches all one run of the pool {:.1}, breaks in the others {:.1}",
        v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9]
    )
}
/// The windows' part of [`line`]: the allocations and mappings the most
/// bytes of windows were copied for.
fn window_line(frames: f64) -> String {
    let mut sites: Vec<((u8, Site, u64, u64), [u64; 2])> = {
        let mut w = WINDOW_COPIED.lock().unwrap_or_else(|e| e.into_inner());
        let Some(map) = w.take() else { return String::new() };
        map.into_iter().collect()
    };
    sites.sort_by_key(|(_, v)| std::cmp::Reverse(v[1]));
    sites
        .iter()
        .take(10)
        .map(|((kind, s, start, len), v)| {
            format!(
                "{} +{:#x} <- +{:#x} ({:#x}+{:#x}) {:.2} MB in {:.0} refreshes",
                if *kind == 1 { "mapped at" } else { "allocated at" },
                s.offset,
                s.then,
                start,
                len,
                v[1] as f64 / frames / 1048576.0,
                v[0] as f64 / frames
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The line: the sites the most bytes were copied for, per frame.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let mut sites: Vec<(Site, [u64; 4])> = {
        let mut copied = COPIED.lock().unwrap_or_else(|e| e.into_inner());
        let Some(map) = copied.as_mut() else { return };
        let out = map.iter().map(|(s, v)| (*s, *v)).collect();
        for v in map.values_mut() {
            (v[0], v[1]) = (0, 0);
        }
        out
    };
    sites.sort_by_key(|(_, v)| std::cmp::Reverse(v[1]));
    let all: u64 = sites.iter().map(|(_, v)| v[1]).sum();
    let unknown = [0, 1].map(|i| UNKNOWN[i].swap(0, Ordering::Relaxed));
    let top = sites
        .iter()
        .take(12)
        .filter(|(_, v)| v[1] > 0)
        .map(|(s, v)| {
            format!(
                "+{:#x} <- +{:#x} {:.2} MB in {:.0} refreshes ({} buffers, {} MB made)",
                s.offset,
                s.then,
                v[1] as f64 / frames / 1048576.0,
                v[0] as f64 / frames,
                v[2],
                v[3] >> 20
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    tracing::info!(
        "rodie: title memory copied to the card per frame by the title's code that made the buffer (VICTORY_RODIE_TRACE): {:.2} MB to known buffers, {:.2} MB in {:.0} refreshes to none; {top}",
        all as f64 / frames / 1048576.0,
        unknown[1] as f64 / frames / 1048576.0,
        unknown[0] as f64 / frames
    );
    let kinds = kind_line(frames);
    if !kinds.is_empty() {
        tracing::info!("rodie: {kinds}");
    }
    tracing::info!("rodie: {}", page_line(frames));
    tracing::info!("rodie: {}", age_line(frames));
    tracing::info!("rodie: guard write faults per frame by the title's writing instruction (64 KiB blocks first written in a frame): {}", writer_line(frames));
    let windows = window_line(frames);
    if !windows.is_empty() {
        tracing::info!("rodie: windows (title memory no buffer covers) copied to the card per frame by the title's code that allocated or mapped it: {windows}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_buffer_made_over_older_ones_takes_their_place() {
        let mut m = std::collections::BTreeMap::new();
        super::insert_buffer(&mut m, 0x1000, 0x1000, 9);
        super::insert_buffer(&mut m, 0x3000, 0x100, 9);
        assert_eq!(super::buffer_in(&m, 0x1800), Some((0x2000, 9)));
        // Over the end of the first and the start of the second: both go.
        super::insert_buffer(&mut m, 0x1800, 0x1900, 8);
        assert_eq!(super::buffer_in(&m, 0x1000), None);
        assert_eq!(super::buffer_in(&m, 0x30ff), Some((0x3100, 8)));
        assert_eq!(super::buffer_in(&m, 0x3100), None);
        assert_eq!(m.len(), 1);
    }
    #[test]
    fn copies_are_counted_to_the_buffer_they_lie_in() {
        let site = super::Site { module: 1, offset: 0x1234, then: 0 };
        super::BUFFERS.lock().unwrap().insert(0x1000, (0x2000, site));
        let found = {
            let b = super::BUFFERS.lock().unwrap();
            b.range(..=0x1800u64).next_back().filter(|(_, (end, _))| 0x1800 < *end).map(|(_, (_, s))| *s)
        };
        assert!(found == Some(site));
        let past = {
            let b = super::BUFFERS.lock().unwrap();
            b.range(..=0x2000u64).next_back().filter(|(_, (end, _))| 0x2000 < *end).map(|(_, (_, s))| *s)
        };
        assert!(past.is_none());
    }
}
