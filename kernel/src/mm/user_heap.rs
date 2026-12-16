//! Per-process heap blocks allocated through the `Heap` syscall (51).
//!
//! Userland's image lives in a fixed 32 KB data slot, which is enough for code and
//! static data but not for a heap. A process that needs memory calls the `Heap` syscall and gets a
//! zeroed block from the kernel's PSRAM heap; the block is directly addressable
//! because there is no MMU, and is recorded here so `validate_user` accepts pointers
//! into it and the reaper frees it when the process is gone.
//!
//! Each call returns one block; the userland allocator asks for chunks as it grows.
//! Blocks are freed as a set on process reap -- there is no per-block free syscall
//! because userland keeps its own allocator on top and never needs one.

use alloc::alloc::{alloc_zeroed, dealloc, Layout};
use alloc::vec::Vec;

use crate::arch::xtensa::sync::Mutex;
use crate::prelude::*;

/// Alignment of every block handed to userland. Matches the 16-byte alignment of
/// the kernel heap's own chunks and covers every normal userland allocation.
const HEAP_ALIGN: usize = 16;

/// Largest single request. A Game Boy cartridge image can be up to 4 MB and is
/// loaded as one heap block, so the cap sits above that while still stopping a
/// runaway allocator from asking for more than the whole PSRAM heap.
const MAX_REQUEST: usize = 5 * 1024 * 1024;

struct Chunk {
    pid: u32,
    ptr: usize,
    size: usize,
    /// True for a chunk from the internal-SRAM bump pool (not a heap block).
    pool: bool,
}

static CHUNKS: Mutex<Vec<Chunk>> = Mutex::new(Vec::new());

/// Allocates `size` zeroed bytes for `pid`. Returns the address or an error.
pub fn alloc_for(pid: u32, size: usize) -> KResult<usize> {
    if size == 0 || size > MAX_REQUEST {
        return Err(KError::InvalidArgument);
    }
    let layout =
        Layout::from_size_align(size, HEAP_ALIGN).map_err(|_| KError::InvalidArgument)?;
    let ptr = unsafe { alloc_zeroed(layout) };
    if ptr.is_null() {
        return Err(KError::NoMem);
    }
    CHUNKS.lock().push(Chunk {
        pid,
        ptr: ptr as usize,
        size,
        pool: false,
    });
    Ok(ptr as usize)
}

/// Allocates `size` zeroed bytes for `pid` from the internal-SRAM pool,
/// falling back with `NoMem` so the caller can retry the PSRAM path.
///
/// The block is tracked in the same per-pid list as [`alloc_for`] so
/// `validate_user` and process reap treat both kinds identically.
pub fn alloc_internal_for(pid: u32, size: usize) -> KResult<usize> {
    if size == 0 || size > MAX_REQUEST {
        return Err(KError::InvalidArgument);
    }
    let ptr = crate::mm::sram_pool::alloc(size);
    if ptr.is_null() {
        return Err(KError::NoMem);
    }
    CHUNKS.lock().push(Chunk {
        pid,
        ptr: ptr as usize,
        size,
        pool: true,
    });
    Ok(ptr as usize)
}

/// The end address of the chunk of `pid` that contains `ptr`, if any.
///
/// `user_region_end` uses this to bound a pointer: a pointer into a heap block is
/// validated against that block's end, not against the data slot.
pub fn end_of(pid: u32, ptr: usize) -> Option<usize> {
    let chunks = CHUNKS.lock();
    for c in chunks.iter() {
        if c.pid == pid && ptr >= c.ptr && ptr < c.ptr.saturating_add(c.size) {
            return Some(c.ptr.saturating_add(c.size));
        }
    }
    None
}

/// Frees every heap block owned by `pid`. Safe to call for a pid with none.
pub fn free_all(pid: u32) {
    let taken: Vec<Chunk> = {
        let mut chunks = CHUNKS.lock();
        let mut keep: Vec<Chunk> = Vec::new();
        let mut out: Vec<Chunk> = Vec::new();
        for c in chunks.drain(..) {
            if c.pid == pid {
                out.push(c);
            } else {
                keep.push(c);
            }
        }
        *chunks = keep;
        out
    };
    let mut released_pool = false;
    for c in &taken {
        if c.pool {
            released_pool = true;
            continue;
        }
        if let Ok(layout) = Layout::from_size_align(c.size, HEAP_ALIGN) {
            unsafe {
                dealloc(c.ptr as *mut u8, layout);
            }
        }
    }
    if released_pool && !CHUNKS.lock().iter().any(|c| c.pool) {
        crate::mm::sram_pool::reset();
    }
}
