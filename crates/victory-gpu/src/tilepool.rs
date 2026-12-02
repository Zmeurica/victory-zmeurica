//! Rodie's tile-pool port (`VICTORY_RODIE_TILEPOOL=1`, off;
//! `docs/rodie/memory-sites.md`): the title's page pool is one D3D12 heap
//! in the PC's memory from the start, its CPU mapping the pool the title
//! writes, and its GPU address spaces (0x100000000 and 0x500000000, 16 GB
//! each) are reserved buffers whose tiles the title's `CopyPageMappings`
//! maps onto the heap's pages, as the console maps them. Title memory there
//! is then read by the card where the title wrote it: no window, no copy, no
//! write watch, whatever pages it spans.
//!
//! What it rests on (each measured, see the notes): the title's CPU never
//! touches the 16 GB spaces; every pool page shows its own physical page,
//! none of them shown anywhere else by the CPU; the title takes its pool at
//! the address the heap's mapping has (above 1 TiB); the card takes tile
//! mappings into a heap it made in the PC's memory (not into one opened on
//! the PC's memory: that removes the device).

use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

/// `VICTORY_RODIE_TILEPOOL`: 0 off; 1 the pool one D3D12 heap of ours (the
/// title's second CPU view of the pool breaks it: shelved); 2 the pool left
/// xmem's sections, each opened as a heap (on vkd3d-proton: Windows' own
/// Direct3D 12 refuses tile mappings into such heaps).
pub fn mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| std::env::var("VICTORY_RODIE_TILEPOOL").ok().and_then(|v| v.trim().parse().ok()).filter(|&m| m <= 2).unwrap_or(0))
}

/// Mode 1: the pool is a heap of ours.
pub fn on() -> bool {
    mode() == 1
}

const PAGE: u64 = 64 << 10;

/// The parts of the title's tiled memory each with a reserved buffer of its
/// own: 4 GiB (a raw view at an offset past 4 GiB of one buffer of a 16 GB
/// space was refused and removed the device), from 0x100000000 to
/// 0x900000000 (the title's two 16 GB spaces).
const SPACE: u64 = 4 << 30;
const SPACES: std::ops::Range<u64> = 0x1_0000_0000..0x9_0000_0000;

/// The pool's heap and the buffer over it whose mapping the title has.
struct Pool {
    heap: ID3D12Heap,
    _whole: ID3D12Resource,
    at: u64,
    bytes: u64,
}

// SAFETY: D3D12 objects are free-threaded; the mapping is the title's memory.
unsafe impl Send for Pool {}
unsafe impl Sync for Pool {}

static POOL: OnceLock<Pool> = OnceLock::new();

/// A space's reserved buffer and its GPU address.
struct Space {
    base: u64,
    buffer: ID3D12Resource,
    gpu: u64,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Space {}

static RESERVED: Mutex<Vec<Space>> = Mutex::new(Vec::new());

/// Since the start: tile ranges mapped, tiles mapped, tiles unmapped,
/// batches refused (not of the pool), asks served by a space.
static STATS: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];

/// The pool's heap, `bytes` long (a multiple of 64 KiB), mapped for the CPU:
/// its address, which the title is given as its pool. `None` (the title's
/// pool made as before) without the switch or the host.
pub fn make_pool(bytes: u64) -> Option<usize> {
    if !on() || POOL.get().is_some() {
        return None;
    }
    let host = crate::host::host()?;
    let device = &host.device;
    let props = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_CUSTOM,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
        MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
        ..Default::default()
    };
    let desc = D3D12_HEAP_DESC { SizeInBytes: bytes, Properties: props, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation; the mapping lives as long as the buffer, kept
    // for the run.
    let made = unsafe {
        device.CreateHeap(&desc, &mut heap).and_then(|()| {
            let heap = heap.clone().ok_or_else(windows::core::Error::empty)?;
            let mut whole: Option<ID3D12Resource> = None;
            device.CreatePlacedResource(&heap, 0, &buffer_desc(bytes, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut whole)?;
            let whole = whole.ok_or_else(windows::core::Error::empty)?;
            let mut data = std::ptr::null_mut();
            whole.Map(0, None, Some(&mut data))?;
            Ok((heap, whole, data as u64))
        })
    };
    match made {
        Ok((heap, whole, at)) => {
            tracing::info!(at = format_args!("{at:#x}"), bytes, "rodie tile pool: the title's page pool is a D3D12 heap in the PC's memory, its mapping the title's");
            let _ = POOL.set(Pool { heap, _whole: whole, at, bytes });
            Some(at as usize)
        }
        Err(e) => {
            tracing::warn!(bytes, error = %e, "rodie tile pool: no heap for the title's page pool; the pool as before");
            None
        }
    }
}

/// Whether `at` is in the pool's heap mapping (the title's pool): private
/// memory, not a view, which the guards watch as they watch views (its pages
/// take page protection; `crate::watch::is_view`).
pub(crate) fn in_pool(at: usize) -> bool {
    POOL.get().is_some_and(|p| (p.at..p.at + p.bytes).contains(&(at as u64)))
}

/// Whether `pool` (of `bytes`), given to `CopyPageMappings`, is the tile
/// pool: the heap of mode 1, or in mode 2 the first pool the title gives.
pub(crate) fn is_pool(pool: u64, bytes: u64) -> bool {
    match mode() {
        1 => POOL.get().is_some_and(|p| p.at == pool),
        2 => SOURCE.get().is_some() && *POOL2.get_or_init(|| (pool, bytes)) == (pool, bytes),
        _ => false,
    }
}

/// The base of the space holding `at`, with the pool known.
fn space_of(at: u64) -> Option<u64> {
    (pool_range().is_some() && SPACES.contains(&at)).then(|| SPACES.start + (at - SPACES.start) / SPACE * SPACE)
}

/// Whether `at` is served by the reserved buffers.
pub(crate) fn covers(at: u64) -> bool {
    space_of(at).is_some()
}

/// The reserved buffer of the space at `base` (made the first time).
fn space(base: u64) -> Option<(ID3D12Resource, u64)> {
    let mut spaces = RESERVED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = spaces.iter().find(|s| s.base == base) {
        return Some((s.buffer.clone(), s.gpu));
    }
    let host = crate::host::host()?;
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain creation.
    let made = unsafe {
        host.device.CreateReservedResource(&buffer_desc(SPACE, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_COMMON, None, &mut buffer)
    };
    if let Err(e) = made {
        tracing::warn!(base = format_args!("{base:#x}"), error = %e, "rodie tile pool: no reserved buffer for a space");
        return None;
    }
    let buffer = buffer?;
    crate::host::name(&buffer, || format!("rodie tile pool: the title's tiled memory {base:#x}+4 GiB"));
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    tracing::info!(base = format_args!("{base:#x}"), gpu = format_args!("{gpu:#x}"), "rodie tile pool: 4 GiB of the title's tiled memory are a reserved buffer");
    spaces.push(Space { base, buffer: buffer.clone(), gpu });
    Some((buffer, gpu))
}

/// The part of a space one shadow shows: a view with no length reaches to
/// its shadow's end, and a view of the whole 16 GB was refused and removed
/// the device (`CreateShaderResourceView`, a raw view of 4,167,827,456
/// elements; run of 1 December 16:47 with the debug layer).
const CHUNK: u64 = 64 << 20;

/// The most bytes one shadow shows (asks longer than that stay copies).
const MOST: u64 = 1 << 30;

/// Title memory `[start, start + len)` in a space: the 64 MiB parts of the
/// space's reserved buffer that hold it, as title memory in place
/// (`crate::shadow`): the buffer, and the title start and bytes the shadow
/// shows. `None` if not in one space or too long.
pub(crate) fn placed(start: u64, len: u64) -> Option<(crate::inplace::Placed, u64, u64)> {
    let base = space_of(start)?;
    let end = start + len.max(1);
    if space_of(end - 1) != Some(base) {
        return None;
    }
    let first = base + (start - base) / CHUNK * CHUNK;
    let last = (base + (end - base).div_ceil(CHUNK) * CHUNK).min(base + SPACE);
    if last - first > MOST {
        return None;
    }
    let (buffer, gpu) = space(base)?;
    let heap = any_heap()?;
    STATS[4].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::inplace::counted(true, last - first);
    let bias = first - base;
    Some((crate::inplace::Placed { buffer, heap, gpu: gpu + bias, bias }, first, last - first))
}

/// One tile mapping, planned outside the queue's lock ([`plan`]) and made
/// under it ([`apply`]): the reserved buffer, its first tile, how many, the
/// range's flags, the heap and the heap's first page (none for NULL tiles).
pub(crate) struct Bind {
    buffer: ID3D12Resource,
    tile: u32,
    n: u32,
    flags: D3D12_TILE_RANGE_FLAGS,
    heap: Option<ID3D12Heap>,
    offset: u32,
}

/// The title's `CopyPageMappings` ranges at `destination`, as (kind, first
/// pool page, pages), as tile mappings, cut where they cross from one part's
/// reserved buffer to the next and (mode 2) from one pool section to the
/// next. `None` if the destination is not in a space (the caller maps as
/// before).
pub(crate) fn plan(destination: u64, ranges: &[(u32, u32, u32)]) -> Option<Vec<Bind>> {
    use std::sync::atomic::Ordering::Relaxed;
    // `VICTORY_RODIE_TILEPOOL_NOMAP=1`: no tile mapped (to tell whether the
    // tile mappings are what removes the device).
    static NOMAP: OnceLock<bool> = OnceLock::new();
    if *NOMAP.get_or_init(|| std::env::var_os("VICTORY_RODIE_TILEPOOL_NOMAP").is_some_and(|v| v == "1")) {
        return Some(Vec::new());
    }
    if space_of(destination).is_none() {
        // Where they go (26,523 batches in the run of 2 December 00:20).
        if STATS[3].fetch_add(1, Relaxed) < 6 {
            tracing::info!(destination = format_args!("{destination:#x}"), ranges = ranges.len(), "rodie tile pool: a page batch outside the spaces (mapped as before)");
        }
        return None;
    }
    let (pool_at, pool_bytes) = pool_range()?;
    let pool_pages = (pool_bytes / PAGE) as u32;
    let mut binds = Vec::new();
    let mut at = destination;
    for &(kind, start, count) in ranges {
        let flags = match kind {
            0 if start.checked_add(count).is_some_and(|e| e <= pool_pages) => D3D12_TILE_RANGE_FLAG_NONE,
            // One pool page, `count` times.
            1 if start < pool_pages => D3D12_TILE_RANGE_FLAG_REUSE_SINGLE_TILE,
            2 => D3D12_TILE_RANGE_FLAG_NULL,
            _ => {
                at += u64::from(count) * PAGE;
                continue;
            }
        };
        let mut left = count;
        let mut page = start;
        while left > 0 {
            let base = space_of(at)?;
            let (buffer, _) = space(base)?;
            let tile = ((at - base) / PAGE) as u32;
            let mut n = left.min((SPACE / PAGE) as u32 - tile);
            let (heap, offset) = if kind == 2 {
                (None, 0)
            } else {
                // The pool page's heap and page in it; a run goes on while
                // the pages go on in that heap.
                let (heap, offset, run) = source_of(pool_at + u64::from(page) * PAGE)?;
                if kind == 0 {
                    n = n.min(run.max(1));
                }
                (Some(heap), offset)
            };
            binds.push(Bind { buffer, tile, n, flags, heap, offset });
            STATS[0].fetch_add(1, Relaxed);
            STATS[if kind == 2 { 2 } else { 1 }].fetch_add(u64::from(n), Relaxed);
            if kind == 0 {
                page += n;
            }
            left -= n;
            at += u64::from(n) * PAGE;
        }
    }
    Some(binds)
}

/// Makes the planned tile mappings on `queue` (the one submissions go to).
pub(crate) fn apply(queue: &ID3D12CommandQueue, binds: &[Bind]) {
    for b in binds {
        let coordinate = D3D12_TILED_RESOURCE_COORDINATE { X: b.tile, Y: 0, Z: 0, Subresource: 0 };
        let size = D3D12_TILE_REGION_SIZE { NumTiles: b.n, UseBox: false.into(), Width: b.n, Height: 1, Depth: 1 };
        // SAFETY: live objects; one region, one range of `n` tiles.
        unsafe {
            queue.UpdateTileMappings(&b.buffer, 1, Some(&coordinate), Some(&size), b.heap.as_ref(), 1, Some(&b.flags), Some(&b.offset), Some(&b.n), D3D12_TILE_MAPPING_FLAG_NONE);
        }
    }
}

/// The pool's address and bytes: the heap's (mode 1) or the one the title
/// gave `CopyPageMappings` (mode 2).
fn pool_range() -> Option<(u64, u64)> {
    POOL.get().map(|p| (p.at, p.bytes)).or_else(|| POOL2.get().copied())
}

// Mode 2 (`VICTORY_RODIE_TILEPOOL=2`, on vkd3d-proton, whose Direct3D 12
// takes tile mappings into heaps opened on the PC's memory): the pool stays
// xmem's sections, every view the title makes of them as it was; each pool
// section is opened as a heap through a view of ours, and the tiles show
// the pool's pages from those heaps.

/// The pool the title gave `CopyPageMappings` first (mode 2).
static POOL2: OnceLock<(u64, u64)> = OnceLock::new();

/// Where a page of title memory is, from the runtime's books (xmem): its
/// section's handle, the page's offset in the section, the section's bytes.
pub type PageSource = fn(usize) -> Option<(usize, u64, u64)>;

static SOURCE: OnceLock<PageSource> = OnceLock::new();

/// The runtime's way to say where a page of title memory is (mode 2).
pub fn use_page_source(source: PageSource) {
    let _ = SOURCE.set(source);
}

/// Sections of the pool opened as heaps: handle, heap.
static SECTIONS: Mutex<Vec<(usize, ID3D12Heap)>> = Mutex::new(Vec::new());

/// The heap of the section that page `at` of title memory shows, the page's
/// page in it, and how many pages from it on are in that heap.
fn source_of(at: u64) -> Option<(ID3D12Heap, u32, u32)> {
    if let Some(p) = POOL.get() {
        let page = ((at - p.at) / PAGE) as u32;
        return Some((p.heap.clone(), page, ((p.bytes / PAGE) as u32).saturating_sub(page)));
    }
    let (handle, offset, bytes) = (SOURCE.get()?)(at as usize)?;
    let page = (offset / PAGE) as u32;
    let run = ((bytes / PAGE) as u32).saturating_sub(page);
    let mut sections = SECTIONS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, heap)) = sections.iter().find(|s| s.0 == handle) {
        return Some((heap.clone(), page, run));
    }
    let heap = open_section(handle, bytes, sections.len() + 1)?;
    sections.push((handle, heap.clone()));
    Some((heap, page, run))
}

/// Section `handle` of `bytes` opened as a heap through a view of ours (kept
/// for the run: the heap holds its pages while it stands).
fn open_section(handle: usize, bytes: u64, n: usize) -> Option<ID3D12Heap> {
    use windows_sys::Win32::System::Memory as mem;
    let host = crate::host::host()?;
    // SAFETY: a section of the runtime's, whose handle it keeps open.
    let view = unsafe { mem::MapViewOfFile(handle as _, mem::FILE_MAP_WRITE, 0, 0, bytes as usize) }.Value as usize;
    if view == 0 {
        tracing::warn!(handle = format_args!("{handle:#x}"), bytes, error = %std::io::Error::last_os_error(), "rodie tile pool: no view of a pool section");
        return None;
    }
    match crate::inplace::open(&host.device, crate::inplace::From::Part(view, bytes as usize)) {
        Ok(heap) => {
            if n <= 4 || n.is_power_of_two() {
                tracing::info!(handle = format_args!("{handle:#x}"), bytes, view = format_args!("{view:#x}"), n, "rodie tile pool: a pool section opened as a heap through a view of ours");
            }
            Some(heap)
        }
        Err(e) => {
            tracing::warn!(handle = format_args!("{handle:#x}"), bytes, error = %e, "rodie tile pool: a pool section not opened as a heap");
            // SAFETY: our own view, nothing opened on it.
            unsafe { mem::UnmapViewOfFile(mem::MEMORY_MAPPED_VIEW_ADDRESS { Value: view as *mut _ }) };
            None
        }
    }
}

/// The first heap there is, for what in place holds (`Placed::heap`).
fn any_heap() -> Option<ID3D12Heap> {
    POOL.get().map(|p| p.heap.clone()).or_else(|| SECTIONS.lock().ok()?.first().map(|s| s.1.clone()))
}

/// For the frame-rate line.
pub(crate) fn line() {
    if pool_range().is_none() {
        return;
    }
    let s = STATS.each_ref().map(|s| s.load(std::sync::atomic::Ordering::Relaxed));
    let sections = SECTIONS.lock().map(|s| s.len()).unwrap_or(0);
    tracing::info!(
        "rodie tile pool (VICTORY_RODIE_TILEPOOL={}), since the start: {} tile ranges mapped ({} tiles, {} unmapped), {} page batches not in a space (mapped as before), {} asks of title memory served by a space's reserved buffer, {sections} pool sections opened as heaps",
        mode(),
        s[0],
        s[1],
        s[2],
        s[3],
        s[4]
    );
}

fn buffer_desc(size: u64, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    }
}
