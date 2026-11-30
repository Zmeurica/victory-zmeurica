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
use victory_loader::hooks::TitleHook;

/// The ports switched on (`VICTORY_RODIE_<NAME>=1`), for the known build.
#[cfg(windows)]
fn ports() -> Vec<TitleHook> {
    // (None yet: the first, the title's GPU memory allocators, waits for
    // their functions' offsets: `docs/rodie/memory-sites.md`.)
    Vec::new()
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
