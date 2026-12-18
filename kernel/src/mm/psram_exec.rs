#![allow(dead_code)]

const MMU_ACCESS_SPIRAM: u32 = 1 << 15;

pub const MMU_PAGE_SIZE: u32 = 0x1_0000;

/// Where the reserved PSRAM region is mapped for execution.
///
/// Not 0x42800000, which is where this region used to live: on the ESP32-S3 an
/// instruction-cache MMU entry `i` serves both IROM `0x42000000 + i*64K` and DROM
/// `0x3C000000 + i*64K`, so a window at 0x42800000 occupies entries 128..159,
/// which the data cache already uses for the PSRAM pages behind 0x3C800000 --
/// inside this project's own heap. Remapping them to point at the exec region
/// makes the instruction cache fetch from pages it does not own, and the
/// resulting fault reads as a bare LoadProhibited inside whatever ran first.
///
/// 0x43800000 occupies entries 384..415, whose data-side aliases start at
/// 0x3D800000, past the end of the 8 MiB part, so nothing else claims them.
/// Measured on the T-Watch Ultra: the same probe that faults at 0x42800000
/// returns 42 at 0x43800000, which is what establishes this as the cause.
pub const USER_IBUS_BASE: u32 = 0x4380_0000;

pub const USER_REGION_SIZE: u32 = 0x20_0000;

use crate::arch::xtensa::interrupts;
use crate::arch::xtensa::quiesce::with_other_core_held;
use core::sync::atomic::{AtomicU32, Ordering};

static DATA_BASE: AtomicU32 = AtomicU32::new(0);

pub fn set_data_base(base: u32) {
    DATA_BASE.store(base, Ordering::Relaxed);
}

pub fn user_data_base() -> u32 {
    DATA_BASE.load(Ordering::Relaxed)
}

pub fn ibus_to_data(instr_addr: u32) -> u32 {
    user_data_base() + (instr_addr - USER_IBUS_BASE)
}

pub fn is_ibus(addr: u32, size: u32) -> bool {
    addr >= USER_IBUS_BASE && addr.saturating_add(size) <= USER_IBUS_BASE + USER_REGION_SIZE
}

/// Which bus a link-time address belongs to. Only the bus matters, not whether the
/// address is in range: a binary is linked for slot 0 and the loader moves it, so
/// its addresses are not expected to land anywhere in particular.
pub fn is_ibus_range(addr: u32) -> bool {
    addr >= IBUS_MIN
}

/// Everything at or above this is instruction bus on the ESP32-S3; PSRAM data is
/// far below at 0x3c......
const IBUS_MIN: u32 = 0x4200_0000;

extern "C" {

    fn Cache_Ibus_MMU_Set(
        ext_ram: u32,
        vaddr: u32,
        paddr: u32,
        psize: u32,
        num: u32,
        fixed: u32,
    ) -> i32;

    fn Cache_Invalidate_ICache_All();
    fn Cache_Invalidate_ICache_Items(addr: u32, items: u32);
    fn Cache_Get_ICache_Line_Size() -> u32;
    fn Cache_Suspend_DCache_Autoload() -> u32;
    fn Cache_Resume_DCache_Autoload(autoload: u32);
}

pub fn map_instruction(phys_page0: u32, num_pages: u32) -> Result<(), i32> {
    map_instruction_at(USER_IBUS_BASE, phys_page0, num_pages)
}

/// Maps `num_pages` of PSRAM at an arbitrary instruction-bus virtual address.
///
/// Split out for a diagnostic: the reserved region is normally mapped at
/// `USER_IBUS_BASE` (0x43800000), which on the ESP32-S3 aliases MMU entries that
/// the data window already uses for its own PSRAM pages. Mapping a second window
/// at a virtual address whose entries are not otherwise in use is how that
/// aliasing is tested without disturbing the live mapping.
pub fn map_instruction_at(vaddr: u32, phys_page0: u32, num_pages: u32) -> Result<(), i32> {
    let r = unsafe {
        Cache_Ibus_MMU_Set(
            MMU_ACCESS_SPIRAM,
            vaddr,
            phys_page0 * MMU_PAGE_SIZE,
            64,
            num_pages,
            0,
        )
    };
    if r != 0 {
        Err(r)
    } else {
        Ok(())
    }
}

#[inline]
pub fn ibus_addr(offset: u32) -> u32 {
    USER_IBUS_BASE + offset
}

// ---------------------------------------------------------------------------
// Slot pool
//
// The reserved 2 MB is split into two regions: the lower part is the text image,
// reachable for execution through the instruction-bus alias at USER_IBUS_BASE, and
// the upper part is the data image, addressed directly. A slot is one index into
// both regions at once. The two region sizes are independent: text and data never
// needed to be the same size, and the binaries are very asymmetric (gbc is all
// text, while gzip and sh are mostly data). 44 KB of text and 20 KB of data per
// slot keeps 32 slots inside the same 2 MB reserved region.
//
// Both strides are multiples of 4096, which is the largest p_align any binary
// declares, so slot bases stay aligned for the loader's placement. They are also
// multiples of 4, which L32R needs: a slot bias of i * stride must be word-aligned
// because L32R addresses its literal pool as (label - ((PC + 3) & !3)) >> 2 and an
// unaligned bias would shift that rounding and break every literal load.
//
// The region was raised from 1 MB to 2 MB on 2026-12-10 for concurrency, after
// measuring the alternative. At 1 MB the pool was 16 slots, which was the only
// count that fit every binary at the time. It was briefly doubled to 4 MB (32 slots
// of 64 KB) on 2026-12-14 for the ratatui TUI demos, and returned to 2 MB on
// 2026-12-15 when ratatui was dropped from the tree. The MMU has room: the
// instruction-bus window is 32 MB of 64 KB pages and this maps 32 of 512 entries
// at 0x43800000, entries 384..415, whose data-side aliases begin at 0x3D800000
// and end at 0x3DC00000 -- past the end of the 8 MB part, so nothing else claims
// them. SLOT_COUNT is bounded at 32 by SLOTS_USED being one u32, so a wider pool
// needs a wider bitmap before it needs more silicon.
//
// A binary can run in ANY slot, which is the whole point: two instances of the
// same program can coexist. That works because the loader relocates with the
// fixup table built by kernel/build.rs -- there is no PIE on this target, the
// LLVM Xtensa backend refuses to emit it.
// ---------------------------------------------------------------------------

/// Code budget of one slot.
pub const TEXT_SLOT_SIZE: u32 = 44 * 1024;
/// Data budget of one slot (rodata, data, bss and the argv blob).
pub const DATA_SLOT_SIZE: u32 = 20 * 1024;

pub const SLOT_COUNT: u32 = 32;

/// Size of the text region and of the data region; their sum is the reserved region.
const TEXT_REGION_SIZE: u32 = TEXT_SLOT_SIZE * SLOT_COUNT;
const DATA_REGION_SIZE: u32 = DATA_SLOT_SIZE * SLOT_COUNT;

const _: () = assert!(TEXT_REGION_SIZE + DATA_REGION_SIZE == USER_REGION_SIZE);
const _: () = assert!(SLOT_COUNT <= 32, "the free bitmap is one u32");
const _: () = assert!(
    TEXT_SLOT_SIZE % 4096 == 0 && DATA_SLOT_SIZE % 4096 == 0,
    "slot strides must keep the ELFs' 4096 p_align"
);
const _: () = assert!(TEXT_SLOT_SIZE % 4 == 0 && DATA_SLOT_SIZE % 4 == 0);

// The linker script kernel/build.rs writes has to describe the same geometry this
// pool hands out. If it does not, a binary that outgrows a slot links fine and
// overflows into the neighbouring one on the board.
const _: () = assert!(
    TEXT_SLOT_SIZE == crate::userland_bin::USERLAND_TEXT_SLOT_SIZE,
    "userland linker script text slot size disagrees with the pool"
);
const _: () = assert!(
    DATA_SLOT_SIZE == crate::userland_bin::USERLAND_DATA_SLOT_SIZE,
    "userland linker script data slot size disagrees with the pool"
);
const _: () = assert!(
    USER_IBUS_BASE == crate::userland_bin::USERLAND_LINK_TEXT,
    "userland links its text somewhere other than slot 0"
);

/// A claim on one slot. Only `slot_alloc` makes one, so an index can never name a
/// slot that was not reserved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SlotIndex(u32);

impl SlotIndex {
    pub fn get(self) -> u32 {
        self.0
    }
}

const SLOT_MASK: u32 = if SLOT_COUNT == 32 {
    u32::MAX
} else {
    (1u32 << SLOT_COUNT) - 1
};

static SLOTS_USED: AtomicU32 = AtomicU32::new(0);

/// Claims a free slot, or None when all are in use.
///
/// A CAS loop rather than a Mutex on purpose: this kernel's Mutex disables
/// interrupts for the whole guard, and there is no reason to pay that to flip a
/// bit.
pub fn slot_alloc() -> Option<SlotIndex> {
    loop {
        let cur = SLOTS_USED.load(Ordering::Acquire);
        let free = !cur & SLOT_MASK;
        if free == 0 {
            return None;
        }
        let i = free.trailing_zeros();
        let next = cur | (1u32 << i);
        if SLOTS_USED
            .compare_exchange_weak(cur, next, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return Some(SlotIndex(i));
        }
    }
}

/// Releases a slot. Idempotent, so a double free wastes nothing rather than
/// handing the same slot to two processes.
pub fn slot_free(idx: SlotIndex) {
    SLOTS_USED.fetch_and(!(1u32 << idx.0), Ordering::AcqRel);
}

pub fn slots_in_use() -> u32 {
    SLOTS_USED.load(Ordering::Relaxed).count_ones()
}

/// Where this slot's code EXECUTES: an instruction-bus address.
///
/// This is the number the loader biases against (`text_bias = this - the address
/// the binary was linked for`), and the value to jump to. It is NOT writable --
/// the mapping is for instruction fetch. Use `slot_text_write` to put bytes there.
pub fn slot_text_exec(idx: SlotIndex) -> u32 {
    USER_IBUS_BASE + idx.0 * TEXT_SLOT_SIZE
}

/// Where this slot's code is WRITTEN: the data alias of the very same bytes.
///
/// Split from `slot_text_exec` deliberately. They are two addresses for one
/// piece of PSRAM, and writing through the wrong one is silent: the store lands
/// somewhere harmless-looking and the CPU keeps fetching the old instructions.
/// After writing here, `sync_caches()` before executing -- the icache still holds
/// what was there before.
pub fn slot_text_write(idx: SlotIndex) -> *mut u8 {
    ibus_to_data(slot_text_exec(idx)) as *mut u8
}

/// Where this slot's data lives. One address for both writing and access; the
/// data image needs no alias.
pub fn slot_data(idx: SlotIndex) -> *mut u8 {
    (user_data_base() + TEXT_REGION_SIZE + idx.0 * DATA_SLOT_SIZE) as *mut u8
}

/// Writes the whole data cache back with the cache frozen, so the other core
/// cannot touch a line while it is in flight (ESP32-S3 cache write-back
/// erratum). The register sequence mirrors ESP-IDF's
/// `cache_writeback_items_freeze`, with addr/size 0 meaning all lines as the
/// ROM's `Cache_WriteBack_All` passes them.
///
/// Interrupts must already be masked by the caller. This block makes no calls
/// and touches no stack or cached data between freeze and unfreeze, because
/// the frozen core itself would busy-wait on any cache access.
#[inline(never)]
#[link_section = ".rwtext"]
unsafe fn dcache_writeback_all_frozen() {
    let freeze = 0x600c_4150usize;
    let ctrl = 0x600c_4028usize;
    let addr = 0x600c_402cusize;
    core::arch::asm!(
        // Set the all-lines address/size before freezing, like the ROM path.
        "movi {scratch}, 0",
        "memw",
        "s32i {scratch}, {addr}, 0",
        "s32i {scratch}, {addr}, 4",
        // Freeze DCache with mode=0 (a miss on the other core busy-waits).
        "l32i {scratch}, {freeze}, 0",
        "movi {tmp}, -3",
        "and {scratch}, {scratch}, {tmp}",
        "movi {tmp}, 1",
        "or {scratch}, {scratch}, {tmp}",
        "memw",
        "s32i {scratch}, {freeze}, 0",
        "movi {tmp}, 4",
        "1:",
        "l32i {scratch}, {freeze}, 0",
        "memw",
        "bnone {scratch}, {tmp}, 1b",
        // Trigger the write-back and wait for completion.
        "movi {tmp}, 2",
        "l32i {scratch}, {ctrl}, 0",
        "or {scratch}, {scratch}, {tmp}",
        "memw",
        "s32i {scratch}, {ctrl}, 0",
        "movi {tmp}, 8",
        "2:",
        "l32i {scratch}, {ctrl}, 0",
        "memw",
        "bnone {scratch}, {tmp}, 2b",
        // Unfreeze and wait until the freeze is reported done.
        "l32i {scratch}, {freeze}, 0",
        "movi {tmp}, -2",
        "and {scratch}, {scratch}, {tmp}",
        "memw",
        "s32i {scratch}, {freeze}, 0",
        "movi {tmp}, 4",
        "3:",
        "l32i {scratch}, {freeze}, 0",
        "memw",
        "bany {scratch}, {tmp}, 3b",
        addr = in(reg) addr,
        ctrl = in(reg) ctrl,
        freeze = in(reg) freeze,
        tmp = out(reg) _,
        scratch = out(reg) _,
        options(nostack),
    );
}

/// Flushes since boot, and the longest one in microseconds.
static SYNCS: AtomicU32 = AtomicU32::new(0);
static SYNC_MAX_US: AtomicU32 = AtomicU32::new(0);

/// `(flushes since boot, longest one in microseconds)`.
pub fn sync_stats() -> (u32, u32) {
    (SYNCS.load(Ordering::Relaxed), SYNC_MAX_US.load(Ordering::Relaxed))
}

/// Writes the data cache back to PSRAM and drops the instruction cache.
///
/// Every interrupt is masked throughout, and that is a correctness requirement.
/// The ESP32-S3 can return wrong data for a cache line the CPU touches while a
/// software-triggered write-back is in flight. Task stacks live in PSRAM, so an
/// interrupt taken during the flush saves its frame into lines being written
/// back and may reload it corrupted. That was an intermittent crash or hang at
/// boot, where programs are launched while the BLE controller is interrupting
/// constantly. ESP-IDF documents the erratum, and the mask, in
/// `esp_rom/patches/esp_rom_cache_writeback_esp32s3.S`; it also suspends the
/// data cache's autoload around the flush, as here. The other core is
/// held in internal RAM for the duration, so it can neither touch a line being
/// written back nor fetch through the instruction cache while it is invalidated.
#[inline(never)]
#[link_section = ".rwtext"]
pub fn sync_caches() {
    with_other_core_held(|| sync_caches_inner(None));
}

/// Like [`sync_caches`], but drops only the instruction lines covering the
/// freshly written slot instead of every line in the chip's ICache. The
/// AppCpu can be executing another slot's code while core 0 loads a program;
/// a global invalidate takes the other core's live lines with it.
#[inline(never)]
#[link_section = ".rwtext"]
pub fn sync_caches_text(text_exec: u32, text_size: u32) {
    with_other_core_held(|| sync_caches_inner(Some((text_exec, text_size))));
}

#[inline(never)]
#[link_section = ".rwtext"]
fn sync_caches_inner(invalidate_text: Option<(u32, u32)>) {
    let prev = interrupts::disable();
    let start = now_us();
    unsafe {
        let autoload = Cache_Suspend_DCache_Autoload();
        dcache_writeback_all_frozen();
        Cache_Resume_DCache_Autoload(autoload);
        match invalidate_text {
            Some((addr, size)) => {
                let line = Cache_Get_ICache_Line_Size();
                let items = (size + line - 1) / line;
                Cache_Invalidate_ICache_Items(addr, items);
            }
            None => Cache_Invalidate_ICache_All(),
        }
    }
    let took = now_us().wrapping_sub(start) as u32;
    SYNCS.fetch_add(1, Ordering::Relaxed);
    SYNC_MAX_US.fetch_max(took, Ordering::Relaxed);
    interrupts::restore(prev);
}

fn now_us() -> u64 {
    esp_hal::time::now().duration_since_epoch().to_micros()
}

core::arch::global_asm!(
    ".section .rwtext,\"ax\",@progbits",
    ".align 4",
    ".global __psram_probe_tpl",
    ".global __psram_probe_end",
    "__psram_probe_tpl:",
    "movi a2, 42",
    "ret",
    "__psram_probe_end:",
);

extern "C" {
    fn __psram_probe_tpl();
    fn __psram_probe_end();
}

pub fn selftest(data_base: u32) -> u32 {
    selftest_at(USER_IBUS_BASE, data_base)
}

/// Same probe, called through an arbitrary instruction-bus address.
///
/// Used to distinguish two faults that look identical from the outside: an
/// instruction cache that cannot fetch PSRAM at all, and one that fetches the
/// wrong PSRAM because the virtual window chosen aliases MMU entries another
/// mapping already owns.
pub fn selftest_at(vaddr: u32, data_base: u32) -> u32 {
    let src = __psram_probe_tpl as *const () as usize;
    let end = __psram_probe_end as *const () as usize;
    let len = end.saturating_sub(src).max(8);

    unsafe {
        core::ptr::copy_nonoverlapping(src as *const u8, data_base as *mut u8, len);
    }
    sync_caches();

    let ret: u32;
    unsafe {
        core::arch::asm!(
            "mov {t}, a0",
            "callx0 {addr}",
            "mov a0, {t}",
            addr = in(reg) vaddr,
            t = out(reg) _,
            lateout("a2") ret,
        );
    }
    ret
}
