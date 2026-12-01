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

/// `VICTORY_RODIE_TILEPOOL=1`.
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_RODIE_TILEPOOL").is_ok_and(|v| v.trim() == "1"))
}

const PAGE: u64 = 64 << 10;

/// The GPU address spaces of the title's tiled memory: 16 GB each, from
/// 0x100000000 to 0x900000000.
const SPACE: u64 = 16 << 30;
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

/// Whether the tile pool is made and `pool` is it.
pub(crate) fn is_pool(pool: u64) -> bool {
    POOL.get().is_some_and(|p| p.at == pool)
}

/// The base of the space holding `at`, with the pool made.
fn space_of(at: u64) -> Option<u64> {
    (POOL.get().is_some() && SPACES.contains(&at)).then(|| SPACES.start + (at - SPACES.start) / SPACE * SPACE)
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
    crate::host::name(&buffer, || format!("rodie tile pool: the title's space {base:#x}+16 GB"));
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    tracing::info!(base = format_args!("{base:#x}"), gpu = format_args!("{gpu:#x}"), "rodie tile pool: a 16 GB space of the title's is a reserved buffer");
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
    let heap = POOL.get()?.heap.clone();
    STATS[4].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::inplace::counted(true, last - first);
    let bias = first - base;
    Some((crate::inplace::Placed { buffer, heap, gpu: gpu + bias, bias }, first, last - first))
}

/// The title's `CopyPageMappings` ranges at `destination`, as (kind, first
/// pool page, pages), made tile mappings on `queue`. False if the
/// destination is not in a space (the caller maps as before).
pub(crate) fn map(queue: &ID3D12CommandQueue, destination: u64, ranges: &[(u32, u32, u32)]) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    // `VICTORY_RODIE_TILEPOOL_NOMAP=1`: the pool a heap, no tile mapped (to
    // tell whether the tile mappings are what removes the device).
    static NOMAP: OnceLock<bool> = OnceLock::new();
    if *NOMAP.get_or_init(|| std::env::var_os("VICTORY_RODIE_TILEPOOL_NOMAP").is_some_and(|v| v == "1")) {
        return true;
    }
    let Some(base) = space_of(destination) else {
        STATS[3].fetch_add(1, Relaxed);
        return false;
    };
    let Some((buffer, _)) = space(base) else { return false };
    let Some(pool) = POOL.get() else { return false };
    let pool_pages = (pool.bytes / PAGE) as u32;
    let mut tile = ((destination - base) / PAGE) as u32;
    for &(kind, start, count) in ranges {
        let (flags, offset, n) = match kind {
            0 if start.checked_add(count).is_some_and(|e| e <= pool_pages) => (D3D12_TILE_RANGE_FLAG_NONE, start, count),
            // One pool page, `count` times.
            1 if start < pool_pages => (D3D12_TILE_RANGE_FLAG_REUSE_SINGLE_TILE, start, count),
            2 => (D3D12_TILE_RANGE_FLAG_NULL, 0, count),
            _ => {
                tile += count;
                continue;
            }
        };
        if u64::from(tile) + u64::from(count) > SPACE / PAGE {
            break;
        }
        if count == 0 {
            continue;
        }
        let coordinate = D3D12_TILED_RESOURCE_COORDINATE { X: tile, Y: 0, Z: 0, Subresource: 0 };
        let size = D3D12_TILE_REGION_SIZE { NumTiles: count, UseBox: false.into(), Width: count, Height: 1, Depth: 1 };
        // SAFETY: live objects; one region, one range of `n` tiles.
        unsafe {
            queue.UpdateTileMappings(
                &buffer,
                1,
                Some(&coordinate),
                Some(&size),
                &pool.heap,
                1,
                Some(&flags),
                Some(&offset),
                Some(&n),
                D3D12_TILE_MAPPING_FLAG_NONE,
            );
        }
        // Which call removed the device, if one did (said once).
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Some(host) = crate::host::host()
            // SAFETY: a plain query of the live device.
            && let Err(e) = unsafe { host.device.GetDeviceRemovedReason() }
            && !SAID.swap(true, Relaxed)
        {
            tracing::error!(
                destination = format_args!("{destination:#x}"),
                tile,
                kind,
                start,
                count,
                pool_pages,
                error = %e,
                "rodie tile pool: the device was removed at this tile mapping (or before it)"
            );
        }
        STATS[0].fetch_add(1, Relaxed);
        STATS[if kind == 2 { 2 } else { 1 }].fetch_add(u64::from(count), Relaxed);
        tile += count;
    }
    true
}

/// For the frame-rate line.
pub(crate) fn line() {
    if POOL.get().is_none() {
        return;
    }
    let s = STATS.each_ref().map(|s| s.load(std::sync::atomic::Ordering::Relaxed));
    tracing::info!(
        "rodie tile pool (VICTORY_RODIE_TILEPOOL=1), since the start: {} tile ranges mapped ({} tiles, {} unmapped), {} page batches not in a space (mapped as before), {} asks of title memory served by a space's reserved buffer",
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
