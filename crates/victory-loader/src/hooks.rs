//! Rodie's replaced platform functions (`docs/rodie-architecture.md`): a
//! function of the title's, by its offset in the image, made to jump into
//! a PC implementation of ours, with the title's own version still callable
//! through a trampoline.
//!
//! How: the function's first [`JUMP`] bytes (or more, to a whole
//! instruction: the hook says how many) are checked against what the hook
//! expects there (another build of the title, or a byte changed, refuses
//! the hook), copied into a trampoline followed by an absolute jump back to
//! the rest of the function, and replaced by an absolute jump to ours. What
//! a hook must make sure of (in IDA): the bytes it moves are whole
//! instructions, none of them addresses relative to the instruction pointer
//! (they would point elsewhere from the trampoline), and nothing jumps into
//! them from inside the function.
//!
//! Installed once, after the image is mapped and bound and before any of
//! the title's threads runs (`install`).

/// Bytes of the absolute jump written over a function's start:
/// `jmp qword ptr [rip+0]` and the 8-byte target.
pub const JUMP: usize = 14;

/// One replaced function of the title.
pub struct TitleHook {
    /// Our name for it, as logged.
    pub name: &'static str,
    /// Its offset in the title's image.
    pub rva: u32,
    /// The bytes it starts with, whole instructions, at least [`JUMP`]
    /// long: checked, then moved to the trampoline.
    pub expect: &'static [u8],
    /// Our implementation (an `extern "system"` function with the title
    /// function's own arguments and result).
    pub target: fn() -> usize,
    /// Where the trampoline's address is put: calling it runs the title's
    /// own function.
    pub original: &'static std::sync::atomic::AtomicUsize,
}

/// Why a hook was not installed.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The expected bytes are fewer than [`JUMP`].
    TooShort,
    /// The function does not start with the expected bytes.
    NotThere,
    /// No executable memory for the trampoline, or the code could not be
    /// made writable.
    Memory,
}

/// `jmp qword ptr [rip+0]; dq to`.
fn jump(to: usize) -> [u8; JUMP] {
    let mut j = [0u8; JUMP];
    j[..6].copy_from_slice(&[0xff, 0x25, 0, 0, 0, 0]);
    j[6..].copy_from_slice(&(to as u64).to_le_bytes());
    j
}

/// Replaces the function at `code` (its first `expect.len()` bytes) with a
/// jump to `target`; returns the trampoline that runs the original.
///
/// # Safety
/// `code` must be the start of a function, executable, at least
/// `expect.len()` bytes long, not running on any thread, and its first
/// bytes must be whole instructions with no instruction-pointer-relative
/// operands (see the module).
#[cfg(windows)]
pub unsafe fn detour(code: *mut u8, expect: &[u8], target: usize) -> Result<usize, Refused> {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualProtect,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if expect.len() < JUMP {
        return Err(Refused::TooShort);
    }
    // SAFETY: the caller vouches for `expect.len()` readable bytes.
    let now = unsafe { std::slice::from_raw_parts(code, expect.len()) };
    if now != expect {
        return Err(Refused::NotThere);
    }
    let size = expect.len() + JUMP;
    // SAFETY: a fresh allocation of our own.
    let tramp = unsafe { VirtualAlloc(std::ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) }.cast::<u8>();
    if tramp.is_null() {
        return Err(Refused::Memory);
    }
    let back = jump(code as usize + expect.len());
    // SAFETY: `size` bytes were just allocated at `tramp`.
    unsafe {
        std::ptr::copy_nonoverlapping(expect.as_ptr(), tramp, expect.len());
        std::ptr::copy_nonoverlapping(back.as_ptr(), tramp.add(expect.len()), JUMP);
    }
    let mut old = 0u32;
    // SAFETY: the caller vouches for the code's bytes; protection is put back below.
    if unsafe { VirtualProtect(code.cast(), expect.len(), PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
        return Err(Refused::Memory);
    }
    let to = jump(target);
    // SAFETY: made writable above; no thread runs it (the caller).
    unsafe {
        std::ptr::copy_nonoverlapping(to.as_ptr(), code, JUMP);
        // The bytes past the jump, up to the moved instructions' end, are
        // never reached: filled with `int3`.
        std::ptr::write_bytes(code.add(JUMP), 0xcc, expect.len() - JUMP);
        VirtualProtect(code.cast(), expect.len(), old, &mut old);
        let mut was = 0u32;
        VirtualProtect(tramp.cast(), size, PAGE_EXECUTE_READ, &mut was);
        FlushInstructionCache(GetCurrentProcess(), code.cast(), expect.len());
        FlushInstructionCache(GetCurrentProcess(), tramp.cast(), size);
    }
    Ok(tramp as usize)
}

/// Installs `hooks` into the title image mapped at `base`, each on its own:
/// one refused is said and left out. Returns how many were installed.
///
/// # Safety
/// The image is mapped and bound, and none of the title's threads runs.
#[cfg(windows)]
pub unsafe fn install(base: usize, hooks: &[TitleHook]) -> usize {
    let mut n = 0;
    for h in hooks {
        let code = (base + h.rva as usize) as *mut u8;
        // SAFETY: the caller's; each hook names a function of the image.
        match unsafe { detour(code, h.expect, (h.target)()) } {
            Ok(tramp) => {
                h.original.store(tramp, std::sync::atomic::Ordering::Release);
                n += 1;
                println!("rodie hook     +{:#x} {}: the title's function now runs ours", h.rva, h.name);
            }
            Err(why) => println!("rodie hook     +{:#x} {}: not installed ({why:?})", h.rva, h.name),
        }
    }
    n
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

    /// A function of 16 bytes of whole instructions with nothing relative:
    /// `lea eax, [rcx+1]` (3), 12 one-byte `nop`s, `ret` (1): returns its
    /// first argument plus one.
    const PLUS_ONE: [u8; 16] = [0x8d, 0x41, 0x01, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0xc3];

    static ORIGINAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    extern "system" fn times_ten(x: u32) -> u32 {
        x * 10
    }

    extern "system" fn through_original(x: u32) -> u32 {
        // SAFETY: the trampoline runs the moved `PLUS_ONE`.
        let original: extern "system" fn(u32) -> u32 =
            unsafe { std::mem::transmute(ORIGINAL.load(std::sync::atomic::Ordering::Acquire)) };
        original(x) + 1000
    }

    fn code() -> *mut u8 {
        // SAFETY: a fresh allocation of our own, filled before use.
        let p = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) }.cast::<u8>();
        assert!(!p.is_null());
        // SAFETY: 4096 bytes were just allocated.
        unsafe { std::ptr::copy_nonoverlapping(PLUS_ONE.as_ptr(), p, PLUS_ONE.len()) };
        p
    }

    #[test]
    fn a_hooked_function_runs_ours_and_the_trampoline_runs_the_original() {
        let p = code();
        // SAFETY: `p` holds `PLUS_ONE`, which nothing runs yet.
        let f: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(p) };
        assert_eq!(f(41), 42);
        // SAFETY: as above; its first 15 bytes are whole, non-relative instructions.
        let tramp = unsafe { detour(p, &PLUS_ONE[..15], through_original as usize) }.unwrap();
        ORIGINAL.store(tramp, std::sync::atomic::Ordering::Release);
        assert_eq!(f(41), 1042);
        let t: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(tramp) };
        assert_eq!(t(41), 42);
        let _ = times_ten;
    }

    #[test]
    fn a_hook_is_refused_where_the_bytes_differ_or_are_too_few() {
        let p = code();
        let mut other = PLUS_ONE;
        other[0] = 0x8b;
        // SAFETY: `p` holds `PLUS_ONE`, which nothing runs.
        assert_eq!(unsafe { detour(p, &other[..15], times_ten as usize) }, Err(Refused::NotThere));
        // SAFETY: as above.
        assert_eq!(unsafe { detour(p, &PLUS_ONE[..8], times_ten as usize) }, Err(Refused::TooShort));
        // SAFETY: refused hooks wrote nothing: the function is as it was.
        let f: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(p) };
        assert_eq!(f(1), 2);
    }
}
