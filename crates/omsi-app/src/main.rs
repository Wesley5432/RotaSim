//! `openomsi` - the game and its launcher (the game itself is the `openomsi_game` library).

// a game, not a console program: no console window opens beside it on Windows (a start
// from a terminal still prints there, see attach_parent_console)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

/// Laptops with two graphics chips (NVIDIA Optimus, AMD's switchable graphics): these two
/// exports ask their drivers for the graphics card rather than the processor's graphics,
/// as a game asks (build.rs exports them from the executable). Without them such a driver
/// could hand the game the weaker chip, or a card it then would not open.
#[cfg(windows)]
#[unsafe(no_mangle)]
#[used]
pub static NvOptimusEnablement: u32 = 1;

#[cfg(windows)]
#[unsafe(no_mangle)]
#[used]
pub static AmdPowerXpressRequestHighPerformance: u32 = 1;

/// mimalloc in place of the system's allocator: the frame allocates and frees many small
/// and middle-sized blocks (traffic, people, scripts, the render lists), which the system
/// allocators serve slowly - Windows' heap especially, and macOS's with its large-block
/// cache turned off (see `startup::restart_with_allocator_settings`), where every big
/// block was a call into the kernel. (Not on Android: the game is a library there.)
#[cfg(not(target_os = "android"))]
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// mimalloc, counting allocations while `OMSI_ALLOC_PROFILE` is set (see
/// `omsi_cfg::alloc_profile`): off, one relaxed atomic load per allocation.
#[cfg(not(target_os = "android"))]
struct CountingAllocator;

#[cfg(not(target_os = "android"))]
unsafe impl std::alloc::GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        omsi_cfg::alloc_profile::note_alloc(layout.size());
        unsafe { std::alloc::GlobalAlloc::alloc(&mimalloc::MiMalloc, layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        omsi_cfg::alloc_profile::note_dealloc(layout.size());
        unsafe { std::alloc::GlobalAlloc::dealloc(&mimalloc::MiMalloc, ptr, layout) }
    }

    unsafe fn realloc(
        &self,
        ptr: *mut u8,
        layout: std::alloc::Layout,
        new_size: usize,
    ) -> *mut u8 {
        omsi_cfg::alloc_profile::note_dealloc(layout.size());
        omsi_cfg::alloc_profile::note_alloc(new_size);
        unsafe { std::alloc::GlobalAlloc::realloc(&mimalloc::MiMalloc, ptr, layout, new_size) }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        omsi_cfg::alloc_profile::note_alloc(layout.size());
        unsafe { std::alloc::GlobalAlloc::alloc_zeroed(&mimalloc::MiMalloc, layout) }
    }
}

fn main() -> anyhow::Result<()> {
    if omsi_cfg::flags::OMSI_ALLOC_PROFILE.is_set() {
        omsi_cfg::alloc_profile::enable();
    }
    // Before anything that could break (see omsi-guard): `--self-test`, the start guard's
    // watcher, and safe mode's switches.
    if let Some(code) = omsi_guard::early() {
        std::process::exit(code);
    }
    omsi_guard::apply_safe_mode();
    // A launcher start (a double click: no arguments) gets its watcher, or is healed right
    // now when this version failed here before.
    if std::env::args_os().len() == 1 {
        if !omsi_guard::start(omsi_guard::journal::Kind::Launcher) {
            return Ok(());
        }
        omsi_guard::test_break();
    }
    let r = openomsi_game::run();
    omsi_guard::exited(r.is_ok());
    r
}
