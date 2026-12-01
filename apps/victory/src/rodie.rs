//! Rodie's ports (`docs/rodie-architecture.md`): the title's functions
//! replaced by PC implementations, installed when the image is mapped
//! (`victory_loader::hooks`). Each port is off unless its switch says so,
//! and needs the known build (`victory_game::KNOWN_BUILDS`): its bytes are
//! checked before anything is written.
//!
//! Adding one: the function's offset and first bytes (whole instructions,
//! at least 14, none relative to the instruction pointer) from IDA, a PC
//! implementation with the same signature (`extern "system"`), and an
//! `AtomicUsize` for the original; then a line in [`ports`].

#[cfg(windows)]
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

#[cfg(windows)]
use victory_loader::hooks::TitleHook;

/// The title's buffer creation, `+0x6dc20` (every buffer the layer copies
/// goes through it: `docs/rodie/memory-sites.md`; its four allocators call
/// it through the jump at `+0x4ec54f0`). Its start: `push r15; push r14;
/// push rsi; push rdi; push rbp; push rbx; sub rsp, 0x98`.
#[cfg(windows)]
const MAKE_BUFFER: u32 = 0x6dc20;
#[cfg(windows)]
const MAKE_BUFFER_START: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x98, 0x00, 0x00, 0x00];

#[cfg(windows)]
static MAKE_BUFFER_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// `VICTORY_RODIE_SPY_BUFFERS=<n>`: the first `n` calls of the title's
/// buffer creation are logged (its four register arguments, 64 bytes at
/// each that points at readable memory, what it returned, its caller) and
/// passed on to the title's own function unchanged. Reverse engineering by
/// watching: what a port of it must take and give.
#[cfg(windows)]
fn spy_buffers() -> u64 {
    static N: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_RODIE_SPY_BUFFERS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

#[cfg(windows)]
static SPIED: AtomicU64 = AtomicU64::new(0);

/// The eight words at `at`, if this process can read them all.
#[cfg(windows)]
fn words(at: usize) -> Option<[u64; 8]> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x10000 {
        return None;
    }
    let mut words = [0u64; 8];
    let mut read = 0usize;
    // SAFETY: reads through the kernel, which fails instead of faulting.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, words.as_mut_ptr().cast(), 64, &mut read) };
    (ok != 0 && read == 64).then_some(words)
}

/// 64 bytes at `at` as hex, if this process can read them.
#[cfg(windows)]
fn peek(at: usize) -> String {
    match words(at) {
        Some(w) => format!(" [{}]", w.map(|x| format!("{x:016x}")).join(" ")),
        None => String::new(),
    }
}

/// The spy of the title's buffer creation: the original with up to eight
/// arguments passed through (the four in registers and four on the stack).
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
extern "system" fn make_buffer_spy(a: usize, b: usize, c: usize, d: usize, e: usize, f: usize, g: usize, h: usize) -> usize {
    // SAFETY: the trampoline runs the title's own function, installed
    // before this can be called.
    let original: extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(MAKE_BUFFER_ORIGINAL.load(Ordering::Acquire)) };
    let n = SPIED.fetch_add(1, Ordering::Relaxed);
    let before = if n < spy_buffers() { [a, b, c, d].map(peek) } else { Default::default() };
    let r = original(a, b, c, d, e, f, g, h);
    // Every buffer made (made: `al` = 1) is told to the trace by its kind:
    // the object holds `count: u32, stride: u16, kind: u16` at +0x08, its
    // GPU address at +0x18 and its CPU address at +0x38.
    if r & 0xff == 1
        && let Some(o) = words(a)
    {
        let len = (o[1] & 0xffff_ffff) * ((o[1] >> 32) & 0xffff);
        let kind = (o[1] >> 48) as u16;
        victory_hle::rodie_title_buffer(o[3], len, kind);
        if o[7] != o[3] && o[7] != 0 {
            victory_hle::rodie_title_buffer(o[7], len, kind);
        }
    }
    if n < spy_buffers() {
        let after = [a, b, c, d].map(peek);
        tracing::info!(
            "rodie spy: the title's buffer creation (+0x6dc20) call {n}: rcx={a:#x}{} rdx={b:#x}{} r8={c:#x}{} r9={d:#x}{} -> {r:#x}{}; after: rcx{} rdx{}",
            before[0],
            before[1],
            before[2],
            before[3],
            peek(r),
            after[0],
            after[1]
        );
    }
    r
}

/// The ports switched on (`VICTORY_RODIE_<NAME>=1`), for the known build.
#[cfg(windows)]
fn ports() -> Vec<TitleHook> {
    let mut ports = Vec::new();
    if spy_buffers() > 0 {
        ports.push(TitleHook {
            name: "buffer creation, spied (VICTORY_RODIE_SPY_BUFFERS)",
            rva: MAKE_BUFFER,
            expect: MAKE_BUFFER_START,
            target: || make_buffer_spy as usize,
            original: &MAKE_BUFFER_ORIGINAL,
        });
    }
    ports
}

/// Installs the ports switched on into the title mapped at `base`.
///
/// # Safety
/// The image is mapped and bound, and no title thread runs yet.
#[cfg(windows)]
pub unsafe fn install(base: usize, known: bool) {
    let ports = ports();
    if ports.is_empty() {
        return;
    }
    if !known {
        println!("rodie hook     none: not the known build of the title");
        return;
    }
    // SAFETY: the caller's.
    unsafe { victory_loader::hooks::install(base, &ports) };
}
