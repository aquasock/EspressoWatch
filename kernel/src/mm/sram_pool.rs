//! Internal-SRAM pool for opted-in userland processes.
//!
//! The kernel's 128 KiB internal heap is consumed by esp-wifi's capability
//! allocations, and generic allocations land in PSRAM because that region is
//! registered first. Userland that keeps a large, frequently touched working
//! set (the Game Boy emulator's wram, vram, frames and state) can instead ask
//! for this pool through the internal-placement form of the `Heap` syscall.
//!
//! It is a bump arena over two static regions: 52 KiB in `.dram2_uninit`, an
//! otherwise unused internal-DRAM section, and 48 KiB in `.bss`, which leaves
//! the boot stack about 25 KiB. Chunks are handed out 16-byte aligned and
//! zeroed. Individual chunks are not freed; when the last process holding pool
//! chunks exits the arena resets to the start. The same internal-DRAM section
//! also holds one 16 KiB task-stack slot for the Game Boy emulator, whose stack
//! is otherwise allocated from PSRAM by the scheduler. A process whose request
//! does not fit falls back to the PSRAM heap, so overlap or exhaustion degrades
//! to the previous allocation path instead of failing.

use crate::arch::xtensa::sync::Mutex;

const DRAM2_SIZE: usize = 52 * 1024;
const BSS_SIZE: usize = 48 * 1024;
const TOTAL: usize = DRAM2_SIZE + BSS_SIZE;
const ALIGN: usize = 16;

/// Task-stack slot size; matches `layout::DEFAULT_STACK_SIZE`.
pub const STACK_SLOT_SIZE: usize = 16 * 1024;

#[repr(C, align(16))]
struct PoolBuf<const N: usize>([u8; N]);

/// Placed in the internal-DRAM section the linker script defines but nothing
/// else uses. `(NOLOAD)`, so it takes no flash space and is zeroed per
/// allocation rather than at boot.
#[link_section = ".dram2_uninit"]
static mut POOL_DRAM2: PoolBuf<DRAM2_SIZE> = PoolBuf([0; DRAM2_SIZE]);

/// One task stack in internal DRAM for the emulator, so its hot call frames do
/// not pay PSRAM latency. `Task::new` paints the slot before use.
#[link_section = ".dram2_uninit"]
static mut STACK_SLOT: PoolBuf<STACK_SLOT_SIZE> = PoolBuf([0; STACK_SLOT_SIZE]);

static STACK_IN_USE: Mutex<bool> = Mutex::new(false);

/// The remainder of the pool; in `.bss` and therefore internal DRAM. Sized so
/// the main boot stack still has about 25 KiB, above the 16 KiB task stacks.
static mut POOL_BSS: PoolBuf<BSS_SIZE> = PoolBuf([0; BSS_SIZE]);

static OFFSET: Mutex<usize> = Mutex::new(0);

/// Allocates `size` zeroed bytes from the internal pool, or returns null when
/// the arena has no contiguous room left.
pub fn alloc(size: usize) -> *mut u8 {
    let size = (size + ALIGN - 1) & !(ALIGN - 1);
    if size == 0 {
        return core::ptr::null_mut();
    }
    let mut off = OFFSET.lock();
    let mut at = *off;
    // Keep each allocation inside one static array; skip the remainder of the
    // first region if the request would straddle the boundary.
    if at < DRAM2_SIZE && at + size > DRAM2_SIZE {
        at = DRAM2_SIZE;
    }
    if at.checked_add(size).map_or(true, |end| end > TOTAL) {
        return core::ptr::null_mut();
    }
    let ptr = if at < DRAM2_SIZE {
        (core::ptr::addr_of_mut!(POOL_DRAM2) as *mut u8).wrapping_add(at)
    } else {
        (core::ptr::addr_of_mut!(POOL_BSS) as *mut u8).wrapping_add(at - DRAM2_SIZE)
    };
    *off = at + size;
    unsafe {
        core::ptr::write_bytes(ptr, 0, size);
    }
    ptr
}

/// Takes the internal-DRAM task-stack slot when `size` fits, or returns null
/// so the scheduler can fall back to the PSRAM heap. Only one task can use the
/// slot at a time.
pub fn alloc_stack(size: usize) -> *mut u8 {
    if size > STACK_SLOT_SIZE {
        return core::ptr::null_mut();
    }
    let mut used = STACK_IN_USE.lock();
    if *used {
        return core::ptr::null_mut();
    }
    *used = true;
    core::ptr::addr_of_mut!(STACK_SLOT) as *mut u8
}

/// Returns the internal task-stack slot to the pool. Ignores pointers that did
/// not come from [`alloc_stack`].
pub fn free_stack(ptr: *mut u8) {
    let base = core::ptr::addr_of_mut!(STACK_SLOT) as *mut u8;
    if ptr == base {
        *STACK_IN_USE.lock() = false;
    }
}

/// Rewinds the arena once no process holds a pool chunk.
pub fn reset() {
    *OFFSET.lock() = 0;
}
