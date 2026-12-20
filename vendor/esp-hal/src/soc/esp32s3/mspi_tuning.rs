//! EspressoWatch patch: 120 MHz flash and quad PSRAM.
//!
//! Above 80 MHz the data returned by the chips arrives too late for the default
//! sampling point, so the controller has to be told how long to wait, and the
//! right wait is a property of the board. This is a port of ESP-IDF v5.3.1's
//! `mspi_timing_flash_tuning` and `mspi_timing_psram_tuning` for that case
//! (Apache-2.0, Espressif Systems). Known data is read through SPI1 at every
//! candidate sampling point and the middle of the passing run is used.
//!
//! Two things differ from ESP-IDF. A sweep without a clear answer leaves the bus
//! at 80 MHz rather than guessing. And because SPI0 (the caches) and SPI1 (flash
//! commands) share the delay registers, flash commands are not run at 120 MHz at
//! all: [`with_flash_command_timing`] drops the whole bus to the 80 MHz settings
//! around them.
//!
//! While the bus is being retimed nothing may be fetched from flash or PSRAM,
//! so every function here is in RAM and uses no constant data that is not.

use core::ptr::addr_of_mut;

use procmacros::ram;

#[path = "mspi_select.rs"]
mod select;

const SPI0: usize = 0x6000_3000;
const SPI1: usize = 0x6000_2000;

const CLOCK: usize = 0x14;
const USER: usize = 0x18;
const USER1: usize = 0x1C;
const CACHE_SCTRL: usize = 0x40;
const SRAM_CLK: usize = 0x50;
const TIMING_CALI: usize = 0xA8;
const DIN_MODE: usize = 0xAC;
const DIN_NUM: usize = 0xB0;
const SMEM_TIMING_CALI: usize = 0xBC;
const SMEM_DIN_MODE: usize = 0xC0;
const SMEM_DIN_NUM: usize = 0xC4;
const DDR: usize = 0xE0;
const CORE_CLK_SEL: usize = 0xEC;

const VAR_DUMMY: u32 = 1 << 1;
const EQU_SYSCLK: u32 = 1 << 31;
/// Divide by four: 20 MHz from the 80 MHz core clock.
const CLOCK_DIV4: u32 = (3 << 16) | (1 << 8) | 3;
const CORE_80M: u32 = 0;
const CORE_120M: u32 = 1;

/// All nine `DINx_MODE` (3 bits each) and `DINx_NUM` (2 bits each) fields.
const ALL_DIN_MODE: u32 = 0o111_111_111;
const ALL_DIN_NUM: u32 = 0x1_5555;

const FLASH_TEST_ADDR: u32 = 0;
const FLASH_TEST_WORDS: usize = 64;
const PSRAM_TEST_BYTES: u32 = 1024;
const CHUNK_WORDS: usize = 8;
const PASSES: u32 = 4;

/// What the sweep found. Bit `i` of a mask is candidate `i`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimingReport {
    /// The bus runs at 120 MHz.
    pub fast: bool,
    /// Candidates at which flash read back correctly.
    pub flash_passed: u16,
    /// Candidates at which PSRAM read back correctly.
    pub psram_passed: u16,
    /// Candidate in use for flash.
    pub flash_choice: u8,
    /// Candidate in use for PSRAM.
    pub psram_choice: u8,
}

static mut REPORT: TimingReport = TimingReport {
    fast: false,
    flash_passed: 0,
    psram_passed: 0,
    flash_choice: 0,
    psram_choice: 0,
};

const SETTINGS: usize = 9;

/// One complete bus setting: `(register address, value)`, applied in order.
#[repr(C)]
struct BusTiming([[u32; 2]; SETTINGS]);

static mut SAFE: BusTiming = BusTiming([[0; 2]; SETTINGS]);
static mut FAST: BusTiming = BusTiming([[0; 2]; SETTINGS]);

extern "C" {
    fn esp_rom_spiflash_read(src: u32, dest: *mut u32, len: u32) -> i32;
    /// The ROM flash driver's data: six words describing the chip, then the
    /// extra dummy cycles for SPI0 and SPI1, one byte each.
    static rom_spiflash_legacy_data: *mut u8;
}

#[inline(always)]
fn rd(addr: usize) -> u32 {
    unsafe { (addr as *const u32).read_volatile() }
}

#[inline(always)]
fn wr(addr: usize, value: u32) {
    unsafe { (addr as *mut u32).write_volatile(value) }
}

#[inline(always)]
fn candidate(index: usize) -> (u32, u32, u32) {
    unsafe {
        let p = core::ptr::addr_of!(select::TABLE) as *const u8;
        (
            p.add(index * 3).read_volatile() as u32,
            p.add(index * 3 + 1).read_volatile() as u32,
            p.add(index * 3 + 2).read_volatile() as u32,
        )
    }
}

/// Test word for a PSRAM address: alternately ESP-IDF's pattern, which toggles
/// every data line, and a value that depends on the address.
#[inline(always)]
fn pattern(addr: u32) -> u32 {
    if addr & 4 == 0 {
        0xa5ff_005a
    } else {
        addr.wrapping_mul(0x9E37_79B1) ^ 0x3C5A_A5C3
    }
}

/// Sweeps both chips and fills in the report, with `fast` set if each has a
/// usable sampling point. SPI1 must already have put the PSRAM in QPI mode.
/// Leaves the core clock at 80 MHz, both flash clocks at 20 MHz and all delays
/// clear, so the caller has to configure the bus afterwards either way.
#[ram]
pub(super) fn sweep(
    psram_write: fn(u32, &[u32; CHUNK_WORDS]),
    psram_read: fn(u32, u32, &mut [u32; CHUNK_WORDS]),
) {
    let ps: u32;
    unsafe { core::arch::asm!("rsil {0}, 15", out(reg) ps, options(nostack)) };

    let saved_user = rd(SPI1 + USER);
    let saved_user1 = rd(SPI1 + USER1);
    let rom_dummy = unsafe {
        core::ptr::addr_of!(rom_spiflash_legacy_data)
            .read_volatile()
            .add(25)
    };
    let saved_rom_dummy = unsafe { rom_dummy.read_volatile() };

    let set_core = |sel: u32| wr(SPI0 + CORE_CLK_SEL, (rd(SPI0 + CORE_CLK_SEL) & !3) | sel);
    // The ROM read adds this to the dummy cycles of whichever read mode is set.
    let set_flash_dummy =
        |extra: u32| unsafe { rom_dummy.write_volatile(saved_rom_dummy.wrapping_add(extra as u8)) };

    // Reference data, at a speed that needs no tuning.
    wr(SPI0 + DIN_MODE, 0);
    wr(SPI0 + DIN_NUM, 0);
    wr(SPI0 + SMEM_DIN_MODE, 0);
    wr(SPI0 + SMEM_DIN_NUM, 0);
    wr(SPI0 + CLOCK, CLOCK_DIV4);
    wr(SPI1 + CLOCK, CLOCK_DIV4);
    set_core(CORE_80M);
    wr(SPI1 + DDR, rd(SPI1 + DDR) & !VAR_DUMMY);

    let mut reference = [0u32; FLASH_TEST_WORDS];
    let read_ok = unsafe {
        esp_rom_spiflash_read(
            FLASH_TEST_ADDR,
            reference.as_mut_ptr(),
            FLASH_TEST_WORDS as u32 * 4,
        )
    } == 0;

    let mut addr = 0;
    while addr < PSRAM_TEST_BYTES {
        let mut chunk = [0u32; CHUNK_WORDS];
        let mut i = 0;
        while i < CHUNK_WORDS {
            chunk[i] = pattern(addr + i as u32 * 4);
            i += 1;
        }
        psram_write(addr, &chunk);
        addr += CHUNK_WORDS as u32 * 4;
    }

    // Same commands at 120 MHz. SPI0 is idle: this core is running from RAM
    // with interrupts masked and the other has not started.
    wr(SPI0 + TIMING_CALI, rd(SPI0 + TIMING_CALI) | 1);
    wr(SPI0 + SMEM_TIMING_CALI, rd(SPI0 + SMEM_TIMING_CALI) | 1);
    set_core(CORE_120M);
    wr(SPI1 + CLOCK, EQU_SYSCLK);

    let mut flash_passed = 0u32;
    let mut psram_passed = 0u32;
    let mut index = 0;
    while index < select::CANDIDATES {
        let (mode, num, extra) = candidate(index);

        wr(SPI0 + DIN_MODE, mode * ALL_DIN_MODE);
        wr(SPI0 + DIN_NUM, num * ALL_DIN_NUM);
        set_flash_dummy(extra);
        let mut ok = read_ok;
        let mut pass = 0;
        while pass < PASSES {
            let mut data = [0u32; FLASH_TEST_WORDS];
            let rc = unsafe {
                esp_rom_spiflash_read(
                    FLASH_TEST_ADDR,
                    data.as_mut_ptr(),
                    FLASH_TEST_WORDS as u32 * 4,
                )
            };
            ok &= rc == 0;
            let mut i = 0;
            while i < FLASH_TEST_WORDS {
                ok &= data[i] == reference[i];
                i += 1;
            }
            pass += 1;
        }
        flash_passed |= (ok as u32) << index;

        wr(SPI0 + SMEM_DIN_MODE, mode * ALL_DIN_MODE);
        wr(SPI0 + SMEM_DIN_NUM, num * ALL_DIN_NUM);
        let mut ok = true;
        let mut pass = 0;
        while pass < PASSES {
            let mut addr = 0;
            while addr < PSRAM_TEST_BYTES {
                let mut data = [0u32; CHUNK_WORDS];
                psram_read(addr, extra, &mut data);
                let mut i = 0;
                while i < CHUNK_WORDS {
                    ok &= data[i] == pattern(addr + i as u32 * 4);
                    i += 1;
                }
                addr += CHUNK_WORDS as u32 * 4;
            }
            pass += 1;
        }
        psram_passed |= (ok as u32) << index;
        index += 1;
    }

    wr(SPI0 + DIN_MODE, 0);
    wr(SPI0 + DIN_NUM, 0);
    wr(SPI0 + SMEM_DIN_MODE, 0);
    wr(SPI0 + SMEM_DIN_NUM, 0);
    wr(SPI1 + CLOCK, CLOCK_DIV4);
    set_core(CORE_80M);
    set_flash_dummy(0);
    wr(SPI1 + USER, saved_user);
    wr(SPI1 + USER1, saved_user1);
    unsafe { core::arch::asm!("wsr.ps {0}", "rsync", in(reg) ps, options(nostack)) };

    let flash = select::pick(flash_passed);
    let psram = select::pick(psram_passed);
    unsafe {
        let report = addr_of_mut!(REPORT);
        (*report).flash_passed = flash_passed as u16;
        (*report).psram_passed = psram_passed as u16;
        if let (Some(flash), Some(psram)) = (flash, psram) {
            (*report).flash_choice = flash as u8;
            (*report).psram_choice = psram as u8;
            (*report).fast = true;
        }
    }
}

/// Records the bus setting in force, which must be the working 80 MHz one, and
/// derives the 120 MHz one from it and the sweep. Does nothing if the sweep
/// failed.
#[ram]
pub(super) fn enter_fast() {
    let report = unsafe { addr_of_mut!(REPORT).read() };
    if !report.fast {
        return;
    }
    let (f_mode, f_num, f_extra) = candidate(report.flash_choice as usize);
    let (p_mode, p_num, p_extra) = candidate(report.psram_choice as usize);
    unsafe {
        let mut n = 0;
        let mut setting = |addr: usize, fast: u32| {
            (*addr_of_mut!(SAFE)).0[n] = [addr as u32, rd(addr)];
            (*addr_of_mut!(FAST)).0[n] = [addr as u32, fast];
            n += 1;
        };
        setting(SPI0 + DIN_MODE, f_mode * ALL_DIN_MODE);
        setting(SPI0 + DIN_NUM, f_num * ALL_DIN_NUM);
        setting(SPI0 + SMEM_DIN_MODE, p_mode * ALL_DIN_MODE);
        setting(SPI0 + SMEM_DIN_NUM, p_num * ALL_DIN_NUM);
        // The dummy lengths are the low six bits here and bits 6..12 there.
        setting(SPI0 + USER1, rd(SPI0 + USER1) + f_extra);
        setting(SPI0 + CACHE_SCTRL, rd(SPI0 + CACHE_SCTRL) + (p_extra << 6));
        setting(SPI0 + CLOCK, EQU_SYSCLK);
        setting(SPI0 + SRAM_CLK, EQU_SYSCLK);
        setting(
            SPI0 + CORE_CLK_SEL,
            (rd(SPI0 + CORE_CLK_SEL) & !3) | CORE_120M,
        );
        apply(addr_of_mut!(FAST));
    }
}

/// Switches the bus with both caches frozen.
///
/// One block of assembly because the caller's stack may be in PSRAM: between
/// the freeze and its release it uses registers only.
#[ram]
unsafe fn apply(timing: *const BusTiming) {
    // EXTMEM: DCACHE_FREEZE at +0x150, ICACHE_FREEZE at +0x154. Bit 0 enables,
    // bit 1 clear makes a miss wait, bit 2 reports that the cache is quiet.
    const EXTMEM: usize = 0x600C_4000;
    core::arch::asm!(
        "rsil {ps}, 15",
        "movi.n {v}, 1",
        "memw",
        "s32i {v}, {ext}, 0x150",
        "s32i {v}, {ext}, 0x154",
        "memw",
        "1:",
        "l32i {v}, {ext}, 0x150",
        "bbci {v}, 2, 1b",
        "2:",
        "l32i {v}, {ext}, 0x154",
        "bbci {v}, 2, 2b",
        "3:",
        "l32i.n {a}, {p}, 0",
        "l32i.n {v}, {p}, 4",
        "memw",
        "s32i.n {v}, {a}, 0",
        "addi.n {p}, {p}, 8",
        "addi.n {n}, {n}, -1",
        "bnez {n}, 3b",
        // Read the last register back so the writes have landed, then let the
        // new clock run for a microsecond.
        "memw",
        "l32i.n {v}, {a}, 0",
        "movi {n}, 80",
        "4:",
        "addi.n {n}, {n}, -1",
        "bnez {n}, 4b",
        "movi.n {v}, 0",
        "memw",
        "s32i {v}, {ext}, 0x150",
        "s32i {v}, {ext}, 0x154",
        "memw",
        "wsr.ps {ps}",
        "rsync",
        ps = out(reg) _,
        v = out(reg) _,
        a = out(reg) _,
        p = inout(reg) timing => _,
        n = inout(reg) SETTINGS => _,
        ext = in(reg) EXTMEM,
        options(nostack),
    );
}

/// Runs `f` with the bus at its untuned 80 MHz settings.
///
/// Every SPI1 flash command has to go through this. The caller must also keep
/// the other core off the bus, as for any flash command, and must not nest it.
pub fn with_flash_command_timing<R>(f: impl FnOnce() -> R) -> R {
    if !timing_report().fast {
        return f();
    }
    unsafe { apply(addr_of_mut!(SAFE)) };
    let res = f();
    unsafe { apply(addr_of_mut!(FAST)) };
    res
}

/// Leaves 120 MHz for good, after a check found bad data.
///
/// The other core must be held or not started.
pub fn abandon_fast_timing() {
    if timing_report().fast {
        unsafe {
            apply(addr_of_mut!(SAFE));
            (*addr_of_mut!(REPORT)).fast = false;
        }
    }
}

/// What the boot-time sweep found and whether the bus runs at 120 MHz.
pub fn timing_report() -> TimingReport {
    unsafe { addr_of_mut!(REPORT).read_volatile() }
}
