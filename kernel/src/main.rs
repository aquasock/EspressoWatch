#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]
#![allow(dead_code, unused_imports, unused_variables)]

extern crate alloc;

mod arch;
mod coredump;
mod drivers;
mod fs;
mod klog;
mod mm;
mod ota;
mod prelude;
mod scheduler;
mod session;
mod shell;
mod syscall;
mod vfs;

mod wifi_credentials;

mod userland_bin {
    include!(concat!(env!("OUT_DIR"), "/userland_bin.rs"));
}

use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::main;
use esp_println::println;

use crate::prelude::*;

const PRIO_DEFAULT: u8 = 20;

const HEARTBEAT_MS: u64 = 500;

pub static BOOT_VFS_MS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub static BOOT_USERLAND_MS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub static BOOT_READY_MS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

// El `net` task es el más profundo del sistema: hace el trabajo de radio bloqueante
// (scan_n / connect / DHCP) Y ahora, tras R2, drena la cola de ioctls de wifi (D-4). El
// watermark (D-10) lo midió en 12960/16384 = 21% libre bajo scan/connect — por debajo del
// umbral del 25% (ver DECISIONES.md, invariante de margen). Subido a 24K: ~47% libre.
const NET_STACK_SIZE: usize = 24 * 1024;

/// Priority for the GNSS reader: above `PRIO_DEFAULT`, so a 200 ms delay does not
/// cost a FIFO.
const GNSS_PRIO: u8 = 24;

/// Whether to run the PSRAM instruction-execution selftest at boot.
///
/// Off because it faults on this board while PSRAM itself is healthy: the same
/// pages serve the kernel heap and accept a copy, but a call through the
/// instruction-bus alias dies at `USER_IBUS_BASE + 3` with `LoadProhibited`.
/// Turn it on to reproduce that fault as a crash, not to boot.
const RUN_PSRAM_EXEC_SELFTEST: bool = true;
const PSRAM_EXEC_ALT_WINDOW_TEST: bool = false;

#[main]
fn main() -> ! {
    let peripherals = esp_hal::init(
        esp_hal::Config::default()
            .with_cpu_clock(CpuClock::max())
            .with_psram(esp_hal::psram::PsramConfig {
                size: esp_hal::psram::PsramSize::Size(8 * 1024 * 1024),
                // Programs execute from PSRAM and the kernel from flash, so
                // this sets how much every cache miss costs. 120 MHz needs the
                // read delay measured at boot; if that finds no clear answer
                // the vendored esp-hal runs both chips at 80 MHz instead.
                core_clock: esp_hal::psram::SpiTimingConfigCoreClock::SpiTimingConfigCoreClock120m,
                flash_frequency: esp_hal::psram::FlashFreq::FlashFreq120m,
                ram_frequency: esp_hal::psram::SpiRamFreq::Freq120m,
                ..Default::default()
            }),
    );

    let (psram_base, psram_len) = esp_hal::psram::psram_raw_parts(&peripherals.PSRAM);
    mm::mspi::check_at_boot(psram_base, psram_len);

    // 2 MB: 32 slots of 44 KB text on the instruction bus and 20 KB data
    // direct. See mm::psram_exec for the split and why it is not 1 MB.
    let user_psram_size = mm::psram_exec::USER_REGION_SIZE as usize;
    let heap_psram_base = unsafe { psram_base.add(user_psram_size) };
    let heap_psram_len = psram_len - user_psram_size;

    mm::heap::add_psram(heap_psram_base, heap_psram_len);
    mm::heap::init();

    mm::psram_exec::set_data_base(psram_base as usize as u32);
    println!(
        "[kernel] PSRAM added to heap: {} bytes @ {:p} ({} KB reserved for Userland @ {:p})",
        heap_psram_len, heap_psram_base, user_psram_size / 1024, psram_base
    );

    let user_pages = (user_psram_size / mm::psram_exec::MMU_PAGE_SIZE as usize) as u32;

    // Diagnostic: does the fetch fault follow the virtual window or the PSRAM?
    // The reserved region is mapped at 0x42800000, whose MMU entries are also
    // aliased by the data window for PSRAM pages that the heap already owns. This
    // maps one page at 0x43800000 instead -- same physical PSRAM, a virtual
    // address whose data-side alias (0x3d800000) is past the end of the fitted
    // PSRAM and therefore owned by nothing -- and calls the probe there. Returning
    // 42 means the instruction cache fetches PSRAM correctly and the choice of
    // window is the fault; a fault here means quad PSRAM cannot be executed from
    // at all and the exec pool has to move.
    if PSRAM_EXEC_ALT_WINDOW_TEST {
        match mm::psram_exec::map_instruction_at(0x4380_0000, 0, 1) {
            Ok(()) => {
                let v = mm::psram_exec::selftest_at(0x4380_0000, psram_base as usize as u32);
                println!("[psram-exec] alt window 0x43800000 returned {} (42 = fetch works)", v);
            }
            Err(code) => println!("[psram-exec] alt window map failed: {}", code),
        }
    }
    match mm::psram_exec::map_instruction(0, user_pages) {
        Ok(()) => {
            println!(
                "[psram-exec] reserved PSRAM mapped to the instruction bus @ {:#x} ({} pages)",
                mm::psram_exec::USER_IBUS_BASE,
                user_pages
            );
            // The selftest copies a two-instruction probe into PSRAM and calls it
            // through the instruction-bus alias. On the T-Watch Ultra that call
            // faults with LoadProhibited at USER_IBUS_BASE + 3, while the same
            // PSRAM is writable and readable through the data window and the heap
            // above it is already serving as RAM -- so the mapping is not proven to
            // carry executable code here even though it carries data. Running it
            // is therefore opt-in: a fault inside the diagnostic would take the
            // whole kernel down before it can report anything, which is the one
            // thing a diagnostic must never do.
            if RUN_PSRAM_EXEC_SELFTEST {
                let v = mm::psram_exec::selftest(psram_base as usize as u32);
                if v == 42 {
                    println!(
                        "[psram-exec] OK: code EXECUTED from PSRAM returned {} (expected 42)",
                        v
                    );
                } else {
                    println!("[psram-exec] FAILED: returned {} (expected 42)", v);
                }
            } else {
                println!("[psram-exec] selftest skipped (RUN_PSRAM_EXEC_SELFTEST = false)");
            }
        }
        Err(code) => println!("[psram-exec] ERROR: Cache_Ibus_MMU_Set returned {}", code),
    }

    drivers::power::init(peripherals.LPWR);
    drivers::watchdog::init();
    drivers::device::init();

    if let Err(e) = drivers::uart::init() {
        println!("[kernel] warning: drivers::uart::init failed: {:?}", e);
    }

    banner();

    arch::xtensa::interrupts::init();

    mm::mpu::init();

    if let Err(e) = vfs::init() {
        println!("[kernel] warning: vfs::init failed: {:?}", e);
    }

    match vfs::devfs::init() {
        Ok(devfs) => {
            if let Err(e) = vfs::mount("/dev", devfs) {
                println!("[kernel] warning: mount /dev failed: {:?}", e);
            }
        }
        Err(e) => println!("[kernel] warning: devfs::init failed: {:?}", e),
    }

    // The BOOT button. Configured here rather than lazily so the counters
    // start from a known level: a first sample taken by `poll` while the pin
    // was still a strapping input would be indistinguishable from a settled
    // one, and a press held across boot would otherwise count as an edge the
    // moment sampling began.
    match drivers::button::init() {
        Ok(()) => println!(
            "[button] BOOT on GPIO{} ready as /dev/btn0",
            drivers::button::BTN_GPIO
        ),
        Err(e) => println!("[kernel] warning: button::init failed: {:?}", e),
    }

    let flash_cap = drivers::flash::capacity() as u32;
    println!("[kernel] flash: {} MB usable", flash_cap / (1024 * 1024));
    if flash_cap < layout::FLASH_SIZE {
        println!(
            "[kernel] warning: image header declares {} MB but layout needs {} MB; \
             espfs (0x{:X}) and ota_0 (0x{:X}) are unreachable. Reflash with espflash.toml (size = \"16MB\").",
            flash_cap / (1024 * 1024),
            layout::FLASH_SIZE / (1024 * 1024),
            layout::FS_OFFSET,
            layout::OTA0_OFFSET
        );
    }

    match fs::EspFs::mount() {
        Ok(espfs) => match vfs::mount("/", espfs) {
            Ok(()) => println!("[kernel] / mounted on flash (espfs)"),
            Err(e) => {
                println!(
                    "[kernel] warning: mount / (espfs) failed: {:?}; using ramfs",
                    e
                );
                let _ = vfs::mount("/", fs::ramfs::RamFs::new());
            }
        },
        Err(e) => {
            println!(
                "[kernel] warning: EspFs::mount failed: {:?}; using ramfs on /",
                e
            );
            if let Err(e2) = vfs::mount("/", fs::ramfs::RamFs::new()) {
                println!("[kernel] warning: mount / (ramfs) failed: {:?}", e2);
            }
        }
    }
    if let Err(e) = vfs::mount("/tmp", fs::ramfs::RamFs::new()) {
        println!("[kernel] warning: mount /tmp failed: {:?}", e);
    }
    if let Err(e) = vfs::mount("/run", fs::ramfs::RamFs::new()) {
        println!("[kernel] warning: mount /run failed: {:?}", e);
    }
    if let Err(e) = vfs::mount("/proc", alloc::sync::Arc::new(fs::ProcFs::new())) {
        println!("[kernel] warning: mount /proc failed: {:?}", e);
    }
    if let Err(e) = vfs::mount("/sys", alloc::sync::Arc::new(fs::SysFs::new())) {
        println!("[kernel] warning: mount /sys failed: {:?}", e);
    }
    if let Err(e) = vfs::mount("/mnt", fs::ramfs::RamFs::new()) {
        println!("[kernel] warning: mount /mnt failed: {:?}", e);
    }

    // The watchdog was armed before any of this. Every step from here to the
    // scheduler is individually shorter than its timeout, so each one that ends
    // feeds: a hang inside a step is then a hang the timer can still see, and a
    // slow boot is not mistaken for one.
    drivers::watchdog::feed();

    // Every task with no process of its own -- this boot code, the net task, the
    // heartbeat -- shares pid 0's fd table, via `get_current_pid().unwrap_or(0)` in
    // vfs. It used to spring into existence on first use, and conjuring it is exactly
    // what forced the VFS to resolve /dev/console while holding the fd lock. Seeding
    // it here makes it something that was decided instead of something that happened,
    // and it must be here: install_userland and init_etc_files below open files, and
    // a missing table is now BadFd rather than a fresh one.
    //
    // The resolve is deliberately out here, not inside seed_fd_table -- resolving a
    // path is what the fd lock must never be holding.
    match vfs::mount::resolve("/dev/console") {
        Ok(console) => {
            if let Err(e) = vfs::seed_fd_table(0, console) {
                println!("[kernel] warning: seeding the kernel fd table failed: {:?}", e);
            }
        }
        Err(e) => println!("[kernel] warning: no /dev/console for the kernel fd table: {:?}", e),
    }

    let _ = vfs::mkdir("/run/lock");
    let _ = vfs::mkdir("/run/systemd");
    let _ = vfs::mkdir("/root");
    let _ = vfs::mkdir("/sbin");
    let _ = vfs::mkdir("/var");
    let _ = vfs::mkdir("/var/tmp");
    let _ = vfs::mkdir("/var/log");
    let _ = vfs::mkdir("/var/lib");
    let _ = vfs::mkdir("/home");
    let _ = vfs::mkdir("/mnt");
    let _ = vfs::mkdir("/mnt/lfs");
    let _ = vfs::mkdir("/etc/services.d");
    let _ = vfs::mkdir("/etc/tmpfiles.d");
    coredump::init();

    match fs::littlefs::LittleFs::mount_default() {
        Ok(lfs) => {
            if let Err(e) = vfs::mount("/mnt/lfs", lfs) {
                println!("[kernel] warning: mount /mnt/lfs failed: {:?}", e);
            }
        }
        Err(e) => println!("[kernel] warning: LittleFs::mount_default failed: {:?}", e),
    }

    // LFS 13.1 §7.5 directory modes & canonical symlinks (/var/run -> /run, /var/lock -> /run/lock)
    let _ = vfs::chmod("/tmp", 0o1777);
    let _ = vfs::chmod("/var/tmp", 0o1777);
    let _ = vfs::chmod("/root", 0o0750);

    if let Ok(meta) = vfs::lstat("/var/run") {
        if meta.kind != 4 {
            let _ = vfs::unlink("/var/run");
        }
    }
    let _ = vfs::symlink("/run", "/var/run");

    if let Ok(meta) = vfs::lstat("/var/lock") {
        if meta.kind != 4 {
            let _ = vfs::unlink("/var/lock");
        }
    }
    let _ = vfs::symlink("/run/lock", "/var/lock");

    klog::log_msg("EspressoOS 0.2.0-dev (xtensa-esp32s3-none-elf) kernel initialized");
    klog::log_msg("Memory: 128 KB SRAM heap + 8 MB Quad PSRAM (32 x 32 KB PSRAM-Exec slots)");
    klog::log_msg("VFS: mounted devfs, espfs (/), littlefs (/mnt/lfs), ramfs (/tmp, /run, /mnt), procfs, sysfs");
    BOOT_VFS_MS.store(
        arch::xtensa::timer::uptime_ms() as u32,
        core::sync::atomic::Ordering::Relaxed,
    );

    install_userland();

    init_etc_files();
    drivers::watchdog::feed();
    BOOT_USERLAND_MS.store(
        arch::xtensa::timer::uptime_ms() as u32,
        core::sync::atomic::Ordering::Relaxed,
    );

    // I2C on the T-Watch Ultra: SDA GPIO 3, SCL GPIO 2.
    //
    // These are this board's own pins, taken from its schematic and from the
    // TinyDesk port's board.conf rather than carried over from the Waveshare
    // board, whose header I2C was GPIO 4/5. Everything the watch has that the
    // node does not sits on this one bus -- the AXP2101 PMU at 0x34, which also
    // gates the SD card's and the display's power rails, the XL9555 expander at
    // 0x20 that gates panel power, the PCF85063A RTC at 0x51, the CST9217 touch
    // controller at 0x1A and the DRV2605 haptic driver at 0x5A -- so with the
    // bus on the wrong pins every one of those is unreachable at once, and an
    // empty scan looks the same as hardware that is not fitted.
    //
    // The node's own sensor set is deliberately not driven here: the BMP581 at
    // 0x47, LIS3MDL at 0x1c and SHT4x at 0x44 are parts on the Waveshare board
    // and are not fitted to the watch.
    if let Err(e) = drivers::i2c::init(peripherals.I2C0, peripherals.GPIO3, peripherals.GPIO2) {
        println!("[kernel] warning: i2c::init failed: {:?}", e);
    }

    // Seed the clock from the PCF85063A before anything asks for the time.
    //
    // This is the lowest tier of the clock ladder and the only one that works
    // with no Wi-Fi and no sky view, which is the state a watch boots in on a
    // table. It runs here, ahead of `rns::init`, so the announce path already
    // has a plausible date to stamp with instead of deferring until the network
    // answers. Every source above it replaces it as soon as one speaks.
    drivers::pcf85063a::seed_clock();

    // The PMU first and read-only. This board's rails, including the microSD
    // slot's and the display's, come from the AXP2101, and the point of this
    // dump is to learn whether they are already generating at boot before any
    // code writes to a chip that also feeds the SoC. Nothing here sets a bit.
    if drivers::axp2101::present() {
        drivers::axp2101::dump();
        // Then, and only then, move the card's rail. Order matters: the dump
        // records the state the board booted with, which is the evidence that
        // ALDO1 was enabled at 1.8 V rather than absent.
        let _ = drivers::axp2101::bring_up_card_rail();
        match drivers::axp2101::enable_power_key() {
            Ok(true) => println!("[axp2101] power key (Pusher A) IRQ enabled"),
            Ok(false) => println!("[axp2101] warning: power key IRQ enable did not read back"),
            Err(e) => println!("[axp2101] warning: power key IRQ enable failed: {:?}", e),
        }
    } else {
        println!("[axp2101] not present at {:#04x}", drivers::axp2101::ADDR);
    }

    // The GNSS receiver: raise its rail, open its port, and let `service` read
    // it from the heartbeat.
    //
    // Boot is not delayed waiting for a sky view. The module needs about thirty
    // seconds of reception before it reports UTC at all, so the clock gains its
    // best source whenever that happens rather than the machine waiting on it.
    // BLDO1 is raised here because this tree inherited 1.8 V on it and the
    // receiver stays silent at that voltage.
    drivers::gnss::init(peripherals.UART1, peripherals.GPIO43, peripherals.GPIO44);

    // Telemetry sources. A failure is reported and leaves the fields absent.
    drivers::sensors::init();
    // SPI2 is this board's second general-purpose bus, shared by the microSD
    // slot, the LoRa radio and the NFC reader: SCK 35, MOSI 34, MISO 33, with
    // the card selected on its own GPIO 21. The previous pins were the Waveshare
    // board's TF slot (14/15/16), and on this board GPIO 14 is not a bus line at
    // all -- it is the LoRa radio's IRQ.
    //
    // MISO is shared between those three devices, so every other chip select has
    // to be parked high before the card is talked to. A CS left floating low
    // keeps its device driving the shared line, which corrupts every transaction
    // and presents as a card that will not answer rather than as bus contention.
    // The card's own select is handled by the SD driver; these two are parked
    // here because nothing on this port drives LoRa or NFC yet.
    if let Err(e) = drivers::spi::init(
        peripherals.SPI2,
        peripherals.GPIO35,
        peripherals.GPIO34,
        peripherals.GPIO33,
    ) {
        println!("[kernel] warning: spi::init failed: {:?}", e);
    }
    let _ = drivers::gpio::configure(36, drivers::gpio::PinMode::Output); // LoRa CS
    let _ = drivers::gpio::write(36, true);
    let _ = drivers::gpio::configure(4, drivers::gpio::PinMode::Output); // NFC CS
    let _ = drivers::gpio::write(4, true);
    println!("[spi2] card bus on SCK 35 / MOSI 34 / MISO 33, CS 21; LoRa and NFC selects parked high");

    // The T-Watch Ultra's AMOLED: a CO5300 on four QSPI lanes, not an ST7789 on
    // one SPI lane. The pins are the panel's own -- SCLK 40, D0..D3 38/39/42/45,
    // CS 41, RST 37 -- and the ST7789 driver that used to run here was driving
    // a controller this board does not have.
    // The panel's power switch is on the expander, not on a SoC pin, and it has
    // to be closed BEFORE the controller is spoken to: a CO5300 sent an init
    // sequence while unpowered discards every command, with no error, and the
    // driver then reports success against a dark screen. On a cold boot every
    // expander pin is an input, so nothing is driving this switch until here.
    if drivers::xl9555::present() {
        drivers::xl9555::dump();
        if !drivers::xl9555::display_power_on() {
            println!("[lcd] panel power did not come on; the screen will stay dark");
        }
        // The touch controller's reset is one port over and is held high as an
        // input at boot; released here so a later touch driver can talk to it.
        let _ = drivers::xl9555::touch_reset_release();
    } else {
        println!("[xl9555] not present at {:#04x}", drivers::xl9555::ADDR);
    }

    // The DRV2605 haptic amplifier on the same I2C bus. Its rail is XL9555
    // P06, raised inside init before the chip is probed; an unpowered part
    // still answers I2C, so the rail readback is the only evidence the motor
    // can actually move.
    drivers::haptic::init();

    // The CO5300 is driven through SPI3 here, from a framebuffer.
    //
    // Bit-banging drove this panel successfully and was the way to find out what
    // "correct" looks like on the wire, but it takes seconds per frame and so
    // cannot be anything but a static bring-up pattern. The SPI driver is built
    // against the wire shape the bit-bang driver established and recorded --
    // opcode 0x32 and address 0x002C00 single-lane, then a four-lane payload,
    // high byte first -- which is the one combination that has ever produced a
    // picture on this glass.
    //
    // `LCD_BITBANG` is kept as a one-line escape hatch rather than deleted,
    // because a write-only panel cannot confirm its own correct operation: if
    // this comes up dark, flipping the constant restores the path that is known
    // to draw, and the fault is then known to be in the transfer rather than in
    // the panel or the wiring.
    const LCD_BITBANG: bool = false;
    /// Text instead of colour bars, to judge Lumen on this glass.
    ///
    /// A write-only panel cannot tell you whether a font is readable; only the
    /// person wearing it can. This asks that question directly, at the smallest
    /// the font goes and with nothing scaled.
    /// The console owns the screen now, so neither boot pattern is drawn.
    ///
    /// Both exist to answer questions that are answered: the bands proved the
    /// transfer path, and the page proved the font is readable at 45x40. Leaving
    /// them on would paint over the console at every boot.
    const LCD_TEST_TEXT: bool = false;
    /// Colour bars instead of a text page, if the page is ever wanted back.
    const LCD_BOOT_BARS: bool = false;

    /// One page of Lumen at one font dot per pixel inside the 320x400 window.
    ///
    /// Deliberately ordinary content. A page of lorem ipsum says less than a page
    /// of the things a shell actually prints -- commands, paths, a table with
    /// columns, a line of every ASCII character -- because the question is
    /// whether this is usable to read, not whether it is legible in principle.
    const PAGE: &[&str] = &[
        "Lumen 1x in the 320x400 window",
        "45 cols x 40 rows, cell 7x10",
        "---------------------------------------------",
        "123456789012345678901234567890123456789012345",
        "The quick brown fox jumps over the lazy",
        "THE QUICK BROWN FOX JUMPS OVER THE LAZY",
        "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ +-_",
        "---------------------------------------------",
        "esp32s3:~$ uname -a",
        "EspressoOS esp32s3 0.2.0-dev #1 PREEMPT",
        "esp32s3:~$ ls /",
        "bin/  etc/  home/  root/  sbin/  var/  dev/",
        "tmp/  run/  proc/  sys/  mnt/",
        "esp32s3:~$ cat /proc/interrupts",
        "           CPU0       CPU1   source",
        "  1:       5807          0   SYSTIMER",
        "  4:        122          0   RTC_WDT feeds",
        "---------------------------------------------",
        "ASCII 32..126:",
        " !\"#$%&'()*+,-./01234567",
        "89:;<=>?@ABCDEFGHIJKLMNO",
        "PQRSTUVWXYZ[\\]^_`abcdefg",
        "hijklmnopqrstuvwxyz{|}~",
        "---------------------------------------------",
        "Row numbers to check the full 40-row height:",
        "  0    1    2    3    4",
        "  012345678901234567890123456789012345678901234",
        "row 27  ............................",
        "row 28  ............................",
        "row 29  ............................",
        "row 30  ............................",
        "row 31  ............................",
        "row 32  ............................",
        "row 33  ............................",
        "row 34  ............................",
        "row 35  ............................",
        "row 36  ............................",
        "row 37  ............................",
        "row 38  ............................",
        "row 39  ............................",
    ];


    // Six bars so a wrong colour or a wrong order is visible by name.
    const BARS: [u16; 6] = [0xF800, 0x07E0, 0x001F, 0xFFFF, 0x0000, 0x8410];

    if LCD_BITBANG {
        println!("[lcd] CO5300 bring-up by bit-bang on GPIO 40/38/41/37");
        drivers::co5300_bb::run(&BARS);
        println!("[lcd] bit-bang bring-up finished");
    } else {
        println!("[lcd] CO5300 bring-up on SPI3 (SCLK 40, D0-D3 38/39/42/45)");
        match drivers::co5300::init(
            peripherals.SPI3,
            peripherals.GPIO40,
            peripherals.GPIO38,
            peripherals.GPIO39,
            peripherals.GPIO42,
            peripherals.GPIO45,
            peripherals.GPIO41,
            peripherals.GPIO37,
            peripherals.DMA_CH0,
        ) {
            Ok(()) => {
                match drivers::co5300::bring_up() {
                    Ok(()) => {
                        println!("[lcd] init sequence sent");
                        match drivers::co5300::clear_panel() {
                            Ok(()) => println!("[lcd] panel cleared to black"),
                            Err(e) => println!("[lcd] panel clear failed: {:?}", e),
                        }
                        match drivers::margins::paint() {
                            Ok(()) => println!("[lcd] margin buttons painted"),
                            Err(e) => println!("[lcd] margin paint failed: {:?}", e),
                        }
                        if drivers::status_strip::paint() {
                            println!("[lcd] top status strip painted");
                        } else {
                            println!("[lcd] top status strip not painted");
                        }
                    }
                    Err(e) => println!("[lcd] init failed: {:?}", e),
                }
                // The frame lives in PSRAM; a failure here leaves the panel up
                // and blank, which is a better state than not initialising it.
                match drivers::fb::init() {
                    Ok(()) => {
                        let t0 = arch::xtensa::timer::uptime_ms();
                        if LCD_TEST_TEXT {
                            let rows = drivers::fb::draw_text_page(PAGE, 0xFFFF, 0x0000);
                            println!(
                                "[lcd] Lumen page: {} cols x {} rows of {}x{} cells",
                                drivers::fb::TEXT_COLS,
                                rows,
                                drivers::font_lumen::FONT_CELL_W,
                                drivers::font_lumen::FONT_CELL_H
                            );
                        } else if LCD_BOOT_BARS {
                            drivers::fb::bands(&BARS);
                        }
                        if LCD_TEST_TEXT || LCD_BOOT_BARS {
                            match drivers::fb::present() {
                                Ok(()) => println!(
                                    "[lcd] frame presented from framebuffer ({}x{}, {} KiB) in {} ms",
                                    drivers::fb::FB_WIDTH,
                                    drivers::fb::FB_HEIGHT,
                                    drivers::fb::FB_BYTES / 1024,
                                    arch::xtensa::timer::uptime_ms().saturating_sub(t0)
                                ),
                                Err(e) => println!("[lcd] present failed: {:?}", e),
                            }
                        } else {
                            println!(
                                "[lcd] framebuffer {}x{} ({} KiB) ready; the console owns it",
                                drivers::fb::FB_WIDTH,
                                drivers::fb::FB_HEIGHT,
                                drivers::fb::FB_BYTES / 1024
                            );
                        }

                    }
                    Err(e) => println!("[lcd] framebuffer allocation failed: {:?}", e),
                }
            }
            Err(e) => println!("[lcd] spi init failed: {:?}", e),
        }
    }

    // The CST9217 touch controller at I2C 0x1A. Its reset line (XL9555 P08)
    // was pulsed and released before the panel came up; the attribute reads in
    // init need command mode, and the poll task updates the shared point that
    // /dev/touch0 reports.
    drivers::touch::init();

    // The RGB driver is NOT initialised on this board, and that is a
    // correctness decision rather than a simplification. It drives a WS2812B
    // bead on GPIO 38, which is the Waveshare board's wiring; on the T-Watch
    // Ultra GPIO 38 is the AMOLED's QSPI data line D0. Claiming it would put RMT
    // pulse trains down a display lane and corrupt every frame the panel
    // receives. The bead does not exist on this board.
    let _ = &peripherals.RMT; // kept claimed so nothing else reaches for it
    println!("[rgb] not initialised: GPIO 38 is the panel's QSPI D0 on this board");

    // No panel is brought up, and no panel pin is touched.
    //
    // On the carrier the SSD1351 shared SCLK and MOSI with the card, so its
    // select and reset had to be driven to keep it off the bus. That wiring is
    // gone with the carrier, and on this board the two pins it used are the TF
    // slot's own data lines -- GPIO 18 is D1 and GPIO 17 is D2. Driving them
    // would be driving the card, so neither is configured and the panel driver
    // is not called. SPI mode leaves D1 and D2 unused, which is why the probe
    // still passes, but that is no reason to hold a data line at a fixed level.
    //
    // The display this board actually has is an ST7789 on GPIO 45/40/42/41/39
    // with its backlight on GPIO 46. It needs a driver of its own rather than a
    // port of the SSD1351 one, and it stays dark until it gets one.
    println!("[panel] no panel driver on this board; ST7789 not yet supported");

    // The card is brought up here rather than on first use so a boot log says
    // whether storage exists. A missing card is not a warning: the socket is
    // empty by design most of the time, and a node with no card is a normal node.
    match drivers::sd::init() {
        Ok(g) => {
            let mode = if g.high_capacity {
                "SDHC/SDXC"
            } else {
                "SDSC"
            };
            if g.sectors != 0 {
                println!(
                    "[sd] card ready: {}, {} sectors of 512 B ({} MiB)",
                    mode,
                    g.sectors,
                    (g.sectors as u64 * 512) / (1024 * 1024)
                );
            } else {
                println!("[sd] card ready: {}, capacity not reported", mode);
            }
        }
        Err(e) => println!("[sd] no card ({:?})", e),
    }

    // The volume goes up only if the card did. Trying it without a card would
    // read garbage from an absent bus and report a corrupt filesystem, which
    // would send the next person looking at the wrong layer.
    drivers::watchdog::feed();
    if drivers::sd::is_ready() {
        match crate::fs::Fat32::mount() {
            Ok(fs) => {
                let st = crate::vfs::inode::FileSystem::stat(&*fs);
                match crate::vfs::mount::mount("/mnt/sd", fs) {
                    Ok(()) => println!(
                        "[fat32] mounted on /mnt/sd, {} MiB",
                        st.total_bytes / (1024 * 1024)
                    ),
                    Err(e) => println!("[fat32] mount failed: {:?}", e),
                }
            }
            Err(e) => println!("[fat32] no volume ({:?})", e),
        }
    }

    drivers::watchdog::feed();
    scheduler::init();

    println!("[kernel] starting interactive console (kernel shell) on UART0...");

    // The serial console is session 0, built before the scheduler runs so the
    // shell task can be seeded with it. This is what makes the serial shell and
    // an SSH shell structurally identical: both own a pid, both own an fd table
    // whose 0/1/2 point at their own channel, and both hand that channel to their
    // children through clone_fd_table. The only difference left is which arm of
    // SessionChannel::write runs.
    let uart_chan = session::create(session::ChannelKind::Uart, None);
    match scheduler::spawn_blocked(
        "init-sup",
        init_supervisor_task,
        uart_chan.id as usize,
        layout::DEFAULT_STACK_SIZE,
        PRIO_DEFAULT,
        false,
    ) {
        Ok(tid) => {
            let pid = scheduler::process::register_process("init-sup", tid, false, None);
            scheduler::process::set_process_session(pid, uart_chan.id);
            if let Err(e) = vfs::seed_fd_table(pid, session::SessionConsole::new(uart_chan)) {
                println!("[kernel] warning: could not seed supervisor fd table: {:?}", e);
            }
            scheduler::unblock_task(tid);
            println!("[kernel] task 'init-sup' created (tid={}, pid={})", tid, pid);
            klog::log_msg("Process: init-sup registered as PID 1 with console session 0");
        }
        Err(e) => println!("[kernel] ERROR: could not create init supervisor: {:?}", e),
    }

    // The GNSS reader gets its own task. The receiver produces 3840 bytes a
    // second into a 128-byte FIFO, so it must be drained every 33 ms; the
    // heartbeat's 500 ms and the net loop's effective rate both fell short and
    // corrupted sentences. Spawned after `gnss::init` has taken the port.
    // Above the default priority: this task must not be starved for the ~200 ms
    // it takes the receiver's 128-byte FIFO to fill, and the corruption measured
    // on 2026-12-13 came from exactly that kind of delay rather than from the
    // line rate.
    match scheduler::spawn(
        "gnss",
        drivers::gnss::task,
        0,
        layout::DEFAULT_STACK_SIZE,
        GNSS_PRIO,
        false,
    ) {
        Ok(tid) => println!("[kernel] task 'gnss' created (tid={})", tid),
        Err(e) => println!("[kernel] warning: could not create gnss: {:?}", e),
    }

    if drivers::touch::is_ready() {
        match scheduler::spawn(
            "touch",
            drivers::touch::task,
            0,
            layout::DEFAULT_STACK_SIZE,
            PRIO_DEFAULT,
            false,
        ) {
            Ok(_) => println!("[kernel] task 'touch' created"),
            Err(e) => println!("[kernel] warning: could not create touch: {:?}", e),
        }
    }

    // The MAX98357A speaker on I2S0, with its BLDO2 rail raised in the driver.
    // It shares the scheduler, so init is called after `scheduler::init()`.
    if !drivers::audio::init(
        peripherals.I2S0,
        peripherals.GPIO9,
        peripherals.GPIO10,
        peripherals.GPIO11,
        peripherals.DMA_CH1,
    ) {
        println!("[snd] audio unavailable; /dev/snd0 will refuse playback");
    }

    if drivers::co5300::is_ready() {
        drivers::co5300::init_te_sync();
        match drivers::frame_sender::start() {
            Ok(tid) => println!("[kernel] task 'framesend' created (tid={})", tid),
            Err(e) => println!("[kernel] warning: could not create framesend: {:?}", e),
        }
        match scheduler::spawn(
            "statusbar",
            drivers::status_strip::task,
            0,
            layout::DEFAULT_STACK_SIZE,
            PRIO_DEFAULT,
            false,
        ) {
            Ok(tid) => println!("[kernel] task 'statusbar' created (tid={})", tid),
            Err(e) => println!("[kernel] warning: could not create statusbar: {:?}", e),
        }
    }

    match scheduler::spawn(
        "heartbeat",
        heartbeat_task,
        0,
        layout::DEFAULT_STACK_SIZE,
        PRIO_DEFAULT,
        false,
    ) {
        Ok(tid) => println!("[kernel] task 'heartbeat' created (tid={})", tid),
        Err(e) => println!("[kernel] warning: could not create heartbeat: {:?}", e),
    }

    // The status heartbeat on the RGB bead: one 0.25 s flash per status bit
    // every 10 s (drivers::statusled). Only started if the bead came up, so a
    // dark bead after boot with `rgb::init failed` above is the driver, not
    // this task.
    if drivers::rgb::is_ready() {
        match scheduler::spawn(
            "statusled",
            drivers::statusled::task,
            0,
            layout::DEFAULT_STACK_SIZE,
            PRIO_DEFAULT,
            false,
        ) {
            Ok(tid) => println!("[kernel] task 'statusled' created (tid={})", tid),
            Err(e) => println!("[kernel] warning: could not create statusled: {:?}", e),
        }
    }

    // Nodo Reticulum: identidad y announce. Va ANTES de ceder `peripherals.RNG`
    // a la pila Wi-Fi porque `drivers::rns` toma su propio handle de RNG con
    // `steal` (fuente sin estado, no colisiona). No necesita red todavía: este
    // ciclo solo construye y valida el paquete.
    drivers::rns::init();

    drivers::wifi::provide_peripherals(
        peripherals.TIMG0,
        peripherals.RNG,
        peripherals.RADIO_CLK,
        peripherals.WIFI,
        peripherals.BT,
    );
    match scheduler::spawn(
        "net",
        drivers::wifi::net_task,
        0,
        NET_STACK_SIZE,
        PRIO_DEFAULT,
        false,
    ) {
        Ok(tid) => println!("[kernel] task 'net' created (tid={})", tid),
        Err(e) => println!("[kernel] warning: could not create net: {:?}", e),
    }

    let _ = arch::xtensa::interrupts::disable();
    arch::xtensa::timer::init();

    #[cfg(feature = "smp")]
    {
        // The second core runs only the emulator task (pinned by affinity); no
        // placeholder worker is spawned here.
        scheduler::core_sync::start_secondary_core(peripherals.CPU_CTRL);
    }

    // Seat0: the panel and the BLE keyboard as one terminal, separate from the
    // serial console and from any SSH channel. Started here rather than with the
    // other tasks because it needs both the panel driver and a scheduler, and a
    // failure leaves the machine reachable over serial rather than dead.
    match drivers::panelterm::start() {
        Ok(id) => {
            drivers::panelterm::draw_status();
            println!("[panel] seat0 up as session {}", id);
        }
        Err(e) => println!("[kernel] warning: panel seat not started: {:?}", e),
    }

    println!("[kernel] starting the scheduler...");
    // Last feed before the heartbeat task takes over as the steady-state feeder.
    drivers::watchdog::feed();
    BOOT_READY_MS.store(
        arch::xtensa::timer::uptime_ms() as u32,
        core::sync::atomic::Ordering::Relaxed,
    );

    scheduler::run();
}

fn banner() {
    println!();
    println!("========================================");
    println!("   EspressoOS   ·   kernel");
    println!("   Live console. Starting subsystems.");
    println!("   Kernel heap: {} bytes", mm::heap::size());
    println!("========================================");
}

fn init_supervisor_task(_arg: usize) {
    // Consola primaria de userland: corre /bin/init de forma permanente. Si init sale,
    // se reinicia automáticamente sin necesidad del shell del kernel.
    //
    // This loop is deliberately non-blocking. `run_program("init")` used to park
    // PID 1 in `sys_wait(0)` until any child became a zombie, including children
    // reparented to PID 1 when their own parent exited. When one of those exited
    // first, its zombie was mistaken for init exiting: the slot was not reaped
    // while init kept running, and another `/bin/init` was started alongside the
    // live one. Draining adopted zombies every pass and checking only the
    // supervised init pid keeps slots returning and leaves init alone.
    let mut init_pid: Option<scheduler::process::Pid> = None;
    let mut restart_at: u64 = 0;

    loop {
        // Drain zombies adopted by PID 1 (and any parentless zombies), never the
        // live /bin/init child whose exit is handled below.
        let keep = init_pid.unwrap_or(0);
        scheduler::process::reap_zombie_children_except(1, keep);
        scheduler::process::reap_orphans();

        if let Some(pid) = init_pid {
            if scheduler::process::has_exited(pid) {
                let _ = scheduler::process::reap_zombie_child(1, pid);
                init_pid = None;
                // A crash loop should not re-fork init as fast as the scheduler
                // runs; 250 ms keeps restarting prompt without monopolising CPU.
                restart_at = arch::xtensa::timer::uptime_ms().saturating_add(250);
            }
        }

        if init_pid.is_none() && arch::xtensa::timer::uptime_ms() >= restart_at {
            match shell::commands::spawn_program("init", &[]) {
                Ok(pid) => init_pid = Some(pid),
                Err(_) => {
                    restart_at = arch::xtensa::timer::uptime_ms().saturating_add(250);
                }
            }
        }

        scheduler::sleep_ms(40);
    }
}

/// Feeds the watchdog and runs the housekeeping below every 500 ms.
///
/// Upstream EspressoOS also toggled an LED on GPIO 2 here. On the Waveshare
/// ESP32-S3-LCD-1.47B GPIO 2 is a header pin (BRD-001), so the toggle drove a
/// 1 Hz square wave into whatever was wired to it; it was removed in core-log
/// entry 78, and the visible heartbeat is now the RGB bead's
/// (drivers::statusled).
fn heartbeat_task(_arg: usize) {
    loop {
        drivers::watchdog::feed();

        // Foreign frames are recorded by the timer interrupt and must be
        // formatted here, from a task: the interrupt caught the CPU on an
        // esp-wifi heap stack, where allocating and printing is not safe.
        crate::scheduler::report_foreign_frame();

        // Deferred chain freeing also runs here, not only in the net task.
        crate::fs::fat32::service_pending_frees(20);

        // Write the clock back into the PCF85063A once a minute, if something
        // better than the chip has set it. Rate-limited inside, so the I2C bus
        // is not touched on every pass.
        crate::drivers::pcf85063a::service();

        // The receiver is on UART1 and serviced by its own `gnss::task`; nothing
        // is polled from the heartbeat, which also avoids the old I2C-at-0x10
        // path that wedged this task once on hardware the watch does not have.

        sleep_ms(HEARTBEAT_MS);
    }
}

fn sleep_ms(ms: u64) {
    // The heartbeat has to keep sampling the button and the UART signal lines
    // while it waits: a press on this board measured as short as 90 ms, so a
    // single 500 ms block would miss real presses. Sampling every 50 ms bounds
    // that, and each slice is a real sleep in which the task leaves the ready
    // queue.
    //
    // This used to be a loop over `uptime_ms()` with `yield_now()` in it, which
    // is not waiting at all: the task stayed runnable for the whole 500 ms, so
    // the idle task never ran and the CPU spun. It was one of the five loops
    // behind the 33,000 context switches per second measured in core-log entry
    // 38.
    const SLICE_MS: u64 = 50;
    let inicio = arch::xtensa::timer::uptime_ms();
    loop {
        session::poll_uart_signals();
        drivers::button::poll();

        let elapsed = arch::xtensa::timer::uptime_ms().saturating_sub(inicio);
        if elapsed >= ms {
            return;
        }
        scheduler::sleep_ms(SLICE_MS.min(ms - elapsed).max(1));
    }
}

/// Whether the file open at `fd` is byte-for-byte `want`, read from wherever its
/// offset currently sits.
///
/// The caller checks the length first, so this only has to walk it. 512 bytes at a
/// time: the boot task's stack has to hold this, and the alternative -- one buffer the
/// size of the biggest binary -- would be 16 KB of it.
fn content_matches(fd: vfs::Fd, want: &[u8]) -> bool {
    let mut off = 0usize;
    let mut buf = [0u8; 512];
    while off < want.len() {
        let n = match vfs::read(fd, &mut buf) {
            // Short of `want` and out of file: a mismatch, not a match by exhaustion.
            Ok(0) => return false,
            Ok(n) => n,
            Err(_) => return false,
        };
        let end = off + n;
        if end > want.len() || buf[..n] != want[off..end] {
            return false;
        }
        off = end;
    }
    true
}

/// Writes `bytes` to `path` unless the file already holds exactly them, and
/// reads the result back. Returns whether it wrote. A short write or a failed
/// read-back removes the file, so a corrupt copy is never left to run.
fn install_file(path: &str, bytes: &[u8]) -> bool {
    let mut match_exists = false;
    let read_flags = vfs::OpenFlags(vfs::OpenFlags::RDONLY.0);
    if let Ok(fd) = vfs::open(&path, read_flags) {
        // Length first because it is free and rules out most of the work -- but
        // length was the ENTIRE test, and it is blind to every change that does not
        // move it, which is most of them. Changing list("/") to list(".") in ls.rs
        // builds a 13440-byte binary either way (measured, both ways), so /bin/ls
        // went on running the previous build across reflash after reflash. EspFs
        // persists, so "for now" meant "until someone erases the flash".
        //
        // A deployer that silently ships the last build is worse than one that
        // always rewrites: it makes every test downstream a test of the wrong code,
        // and says nothing.
        let size_ok = vfs::get_inode(fd)
            .map(|i| i.size() == bytes.len() as u64)
            .unwrap_or(false);
        match_exists = size_ok && content_matches(fd, bytes);
        let _ = vfs::close(fd);
    }

    // The diagnostic forced-redeploy that lived here has done its job: two boots of
    // rewriting all twelve binaries showed every one passing read-back verification
    // and never triggered a compaction. The write path is exonerated. Leaving it on
    // was actively harmful -- it appended ~180 KB to the log every boot, marching the
    // active half toward the compaction that is the remaining suspect.
    // One binary is a bounded step: a full rewrite on a fresh espfs is a
    // couple of thousand erase-and-write calls, and no single one of them
    // may be what the watchdog sees as a stall. Only a rewrite feeds: the
    // up-to-date path is a read and a compare per binary, which is bounded
    // as a whole and would otherwise inflate the feed count by the size of
    // the userland set on every boot.
    if match_exists {
        return false;
    }
    drivers::watchdog::feed();

    let _ = vfs::unlink(&path);

    let flags = vfs::OpenFlags(
        vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::TRUNC.0,
    );
    match vfs::open(&path, flags) {
        Ok(fd) => {
            // The write result used to be discarded. A short write -- a record that
            // did not fit, a NoSpace after a compaction -- left the binary truncated
            // and still logged "Deployed", and a truncated ELF is exactly the kind
            // of thing that loads far enough to jump into and then wanders off into
            // an instruction that neither faults nor returns.
            let wrote = vfs::write(fd, bytes);
            let _ = vfs::close(fd);
            match wrote {
                Ok(w) if w == bytes.len() => {}
                Ok(w) => {
                    println!(
                        "[kernel] ERROR: {} short write: {} of {} bytes -- removing",
                        path, w, bytes.len()
                    );
                    let _ = vfs::unlink(&path);
                    return false;
                }
                Err(e) => {
                    println!("[kernel] ERROR: {} write failed: {:?} -- removing", path, e);
                    let _ = vfs::unlink(&path);
                    return false;
                }
            }

            // Read it straight back. If what the filesystem returns now is not what
            // was just written, the file on flash is corrupt, and running it would
            // hang or fault. Better to find that here, loudly, at boot, than to hand
            // load_elf a bad image. Removing it turns a silent hang into an honest
            // "command not found".
            let verified = match vfs::open(&path, read_flags) {
                Ok(vfd) => {
                    let ok = vfs::get_inode(vfd)
                        .map(|i| i.size() == bytes.len() as u64)
                        .unwrap_or(false)
                        && content_matches(vfd, bytes);
                    let _ = vfs::close(vfd);
                    ok
                }
                Err(_) => false,
            };
            if !verified {
                println!(
                    "[kernel] ERROR: {} FAILED read-back verification -- removing. \
                     The write reached flash wrong; this is the deploy corruption.",
                    path
                );
                let _ = vfs::unlink(&path);
                return false;
            }

            println!(
                "[kernel] Deployed {} ({} bytes) to EspFs [verified]",
                path,
                bytes.len()
            );
        }
        Err(e) => {
            println!("[kernel] warning: install {} failed: {:?}", path, e);
            return false;
        }
    }
    true
}

/// Programs that were once installed into /bin and have left the build. /bin
/// persists across flashes and install_userland only adds and replaces, so a
/// retired program would otherwise stay runnable at its old version; the names
/// are listed, rather than /bin swept, so files installed there by hand stay.
/// `export` left when the shell's `export` became the only one: a child cannot
/// change its parent's environment.
const RETIRED_BINARIES: &[&str] = &["export"];

fn install_userland() {
    if userland_bin::USERLAND_BINARIES.is_empty() {
        println!("[kernel] userland not embedded");
        return;
    }

    let _ = vfs::mkdir("/bin");
    for name in RETIRED_BINARIES {
        let path = alloc::format!("/bin/{}", name);
        if vfs::unlink(&path).is_ok() {
            println!("[kernel] removed retired /bin/{}", name);
        }
    }

    let mut n = 0u32;
    for (name, bytes) in userland_bin::USERLAND_BINARIES {
        let path = alloc::format!("/bin/{}", name);
        if install_file(&path, bytes) {
            n += 1;
        }
    }
    if n > 0 {
        println!(
            "[kernel] userland: {} binaries installed/updated in EspFs",
            n
        );
    } else {
        println!("[kernel] userland: all binaries are up to date in EspFs");
    }

    install_share();

    // LFS 13.1 canonical /bin symlinks ([ -> test, gunzip/zcat -> gzip, lastb -> last, egrep/fgrep -> grep)
    for (link, target) in [
        ("/bin/[", "/bin/test"),
        ("/bin/gunzip", "/bin/gzip"),
        ("/bin/zcat", "/bin/gzip"),
        ("/bin/lastb", "/bin/last"),
        ("/bin/egrep", "/bin/grep"),
        ("/bin/fgrep", "/bin/grep"),
    ] {
        let _ = vfs::symlink(target, link);
    }
}

/// Installs the data files in `userland/share/` at the paths they mirror
/// (desktop entries, the system mimeapps.list, /etc/mime.types). Like /bin,
/// these belong to the image: a file that differs is replaced at boot. Local
/// overrides go where the image never writes -- /etc/xdg/mimeapps.list and
/// ~/.config/mimeapps.list -- as on a freedesktop system.
fn install_share() {
    let mut n = 0u32;
    for (path, bytes) in userland_bin::USERLAND_SHARE {
        // mkdir -p the parents; an existing directory is not an error here.
        let mut at = 0usize;
        while let Some(slash) = path[at + 1..].find('/') {
            at += 1 + slash;
            let _ = vfs::mkdir(&path[..at]);
        }
        if install_file(path, bytes) {
            n += 1;
        }
    }
    if n > 0 {
        println!("[kernel] share: {} data files installed/updated", n);
    }
}

fn init_etc_files() {
    let _ = vfs::mkdir("/etc");

    // /etc/rc es PROPIEDAD DEL SISTEMA: se REESCRIBE en cada boot (CREATE|WRONLY|TRUNC),
    // versionado con la imagen. La lección de /etc/passwd fue que seed-if-absent deja
    // copias obsoletas vivas tras el reflasheo (aquella traía root:root); por eso el rc
    // del sistema se sobreescribe, no se siembra-si-falta. El hook editable del usuario
    // es /etc/rc.local, que este kernel NUNCA escribe: si existe, es porque el usuario
    // lo creó (mismo principio que /etc/passwd). La última línea del rc lo invoca; si no
    // existe, sh imprime "sh: cannot open /etc/rc.local" y el arranque sigue — esa línea
    // es, de paso, cómo el usuario descubre que el hook existe.
    if let Ok(fd) = vfs::open(
        "/etc/rc",
        vfs::OpenFlags(
            vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
        ),
    ) {
        let rc_content = b"# EspressoOS Startup Script (system-owned, rewritten every boot)\n/bin/echo [rc] System started!\nsh /etc/rc.local\n";
        let _ = vfs::write(fd, rc_content);
        let _ = vfs::close(fd);
    }

    if vfs::mount::resolve("/etc/rc.local").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/rc.local",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"# EspressoOS User Startup Hook (/etc/rc.local)\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/hostname").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/hostname",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            // The prompt shows this, with PS1's `\h` semantics: everything
            // before the first dot. `esp32s3` is the operator's choice; it names
            // the chip family, and on a board whose whole identity is that chip
            // the hostname is one more place to say so rather than to invent a
            // second name for the same thing.
            let _ = vfs::write(fd, b"esp32s3\n");
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/profile").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/profile",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"# EspressoOS Default System Profile (/etc/profile)\nexport PATH=/bin:/sbin\nexport OS=EspressoOS\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/crontab").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/crontab",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"# EspressoOS Scheduled Tasks Table (/etc/crontab)\n# interval_sec command\n60 /bin/wdt ping\n300 /bin/sntp\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/hosts").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/hosts",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"# EspressoOS Static Host Table (/etc/hosts)\n127.0.0.1 localhost\n192.168.4.1 espressoos\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/resolv.conf").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/resolv.conf",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"# EspressoOS DNS Configuration (/etc/resolv.conf)\nnameserver 8.8.8.8\nnameserver 1.1.1.1\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/os-release").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/os-release",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"NAME=\"EspressoOS\"\nID=espressoos\nPRETTY_NAME=\"EspressoOS 0.2.0-dev (ESP32-S3 Xtensa LX7)\"\nVERSION=\"0.2.0-dev\"\nVERSION_ID=\"0.2.0\"\nARCH=\"xtensa\"\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/issue").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/issue",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"EspressoOS 0.2.0-dev (\\n) (\\l)\n\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/group").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/group",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"root:x:0:\ndaemon:x:1:\nbin:x:2:\nsys:x:3:\nadm:x:4:\nwheel:x:10:root,youareme\nusers:x:100:youareme\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/shells").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/shells",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(fd, b"/bin/sh\n/bin/bash\n");
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/etc/fstab").is_err() {
        if let Ok(fd) = vfs::open(
            "/etc/fstab",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"# /etc/fstab: static file system information\n/dev/flash0 /        espfs    defaults 0 0\n/dev/flash1 /mnt/lfs littlefs defaults 0 0\nramfs       /tmp     tmpfs    defaults 0 0\nramfs       /run     tmpfs    defaults 0 0\nprocfs      /proc    procfs   defaults 0 0\nsysfs       /sys     sysfs    defaults 0 0\ndevfs       /dev     devfs    defaults 0 0\n",
            );
            let _ = vfs::close(fd);
        }
    }

    // LFS 13.1 §7.6: /etc/mtab -> /proc/self/mounts symbolic link
    if let Ok(meta) = vfs::lstat("/etc/mtab") {
        if meta.kind != 4 {
            let _ = vfs::unlink("/etc/mtab");
        }
    }
    let _ = vfs::symlink("/proc/self/mounts", "/etc/mtab");

    let seed_if_missing = |path: &str, content: &[u8]| {
        if vfs::mount::resolve(path).is_err() {
            if let Ok(fd) = vfs::open(
                path,
                vfs::OpenFlags(
                    vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
                ),
            ) {
                let _ = vfs::write(fd, content);
                let _ = vfs::close(fd);
            }
        }
    };

    seed_if_missing(
        "/etc/nsswitch.conf",
        b"# /etc/nsswitch.conf (LFS 13.1)\npasswd: files\ngroup: files\nhosts: files dns\n",
    );
    seed_if_missing(
        "/etc/locale.conf",
        b"LANG=C.UTF-8\n",
    );
    seed_if_missing(
        "/etc/inputrc",
        b"# /etc/inputrc (LFS 13.1)\nset horizontal-scroll-mode Off\nset meta-flag On\nset input-meta On\nset convert-meta Off\nset output-meta On\nset bell-style none\n",
    );
    seed_if_missing(
        "/etc/network.conf",
        b"# EspressoOS Network Configuration (/etc/network.conf)\nIFACE=wlan0\nMODE=dhcp\nHOSTNAME=esp32s3\n",
    );
    seed_if_missing(
        "/etc/services.conf",
        b"# Enabled Micro-Systemd units at boot (one unit per line)\nsyslog.service\n",
    );
    seed_if_missing(
        "/etc/adjtime",
        b"0.0 0 0.0\n0\nUTC\n",
    );
    seed_if_missing(
        "/etc/timezone",
        b"America/Phoenix\n",
    );
    seed_if_missing(
        "/etc/tmpfiles.d/tmp.conf",
        b"# /etc/tmpfiles.d/tmp.conf (LFS 13.1-systemd)\nd /tmp 1777 root root -\nd /var/tmp 1777 root root -\nd /run/lock 0755 root root -\nd /run/systemd 0755 root root -\n",
    );
    seed_if_missing(
        "/etc/protocols",
        b"# /etc/protocols (LFS 13.1 Iana-Etc subset)\nip\t0\tIP\nicmp\t1\tICMP\ntcp\t6\tTCP\nudp\t17\tUDP\nipv6\t41\tIPv6\n",
    );
    seed_if_missing(
        "/etc/services",
        b"# /etc/services (LFS 13.1 Iana-Etc subset)\nssh\t\t22/tcp\ndomain\t\t53/udp\ndomain\t\t53/tcp\nhttp\t\t80/tcp\nntp\t\t123/udp\nhttps\t\t443/tcp\nsyslog\t\t514/udp\n",
    );

    seed_if_missing(
        "/etc/services.d/syslog.service",
        b"[Unit]\nDescription=EspressoOS Kernel & System Logger\n\n[Service]\nType=oneshot\nExecStart=/bin/logger -t systemd boot-journal-online\nRestart=no\n\n[Install]\nWantedBy=multi-user.target\n",
    );
    seed_if_missing(
        "/etc/services.d/cron.service",
        b"[Unit]\nDescription=Periodic Command Scheduler\nAfter=syslog.service\nRequires=syslog.service\n\n[Service]\nExecStart=/bin/cron\nRestart=always\nRestartSec=5\n\n[Install]\nWantedBy=multi-user.target\n",
    );
    seed_if_missing(
        "/etc/services.d/sntp.service",
        b"[Unit]\nDescription=SNTP Clock Synchronization\nAfter=syslog.service\n\n[Service]\nType=oneshot\nExecStart=/bin/sntp\nRestart=no\n\n[Install]\nWantedBy=multi-user.target\n",
    );
    seed_if_missing(
        "/etc/services.d/httpd.service",
        b"[Unit]\nDescription=Embedded HTTP Server (:80)\nAfter=syslog.service\nRequires=syslog.service\n\n[Service]\nExecStart=/bin/httpd\nRestart=on-failure\nRestartSec=3\n\n[Install]\nWantedBy=multi-user.target\n",
    );
    seed_if_missing(
        "/etc/services.d/ble.service",
        b"[Unit]\nDescription=BLE Advertising Daemon\nAfter=syslog.service\n\n[Service]\nExecStart=/bin/ble adv on\nRestart=on-failure\nRestartSec=5\n\n[Install]\nWantedBy=multi-user.target\n",
    );

    let launcher_unit_new = vfs::mount::resolve("/etc/services.d/launcher.service").is_err();
    seed_if_missing(
        "/etc/services.d/launcher.service",
        b"[Unit]\nDescription=EspressoOS Home Launcher\nAfter=syslog.service\n\n[Service]\nExecStart=/bin/launcher\nRestart=no\n\n[Install]\nWantedBy=multi-user.target\n",
    );
    if launcher_unit_new {
        // First boot with this unit: enable it in /etc/services.conf if the
        // operator's list does not already mention it. Subsequent boots see
        // the unit file present, so a later `systemctl disable launcher` is
        // left alone.
        let mut conf = [0u8; 512];
        let mut n = 0usize;
        if let Ok(fd) = vfs::open("/etc/services.conf", vfs::OpenFlags(vfs::OpenFlags::RDONLY.0)) {
            n = vfs::read(fd, &mut conf).unwrap_or(0);
            let _ = vfs::close(fd);
        }
        let text = core::str::from_utf8(&conf[..n]).unwrap_or("");
        let present = text.lines().any(|l| {
            let t = l.trim();
            t == "launcher" || t == "launcher.service"
        });
        if !present {
            if let Ok(fd) = vfs::open(
                "/etc/services.conf",
                vfs::OpenFlags(vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::APPEND.0),
            ) {
                let prefix: &[u8] = if n > 0 && conf[n - 1] != b'\n' { b"\n" } else { b"" };
                let _ = vfs::write(fd, prefix);
                let _ = vfs::write(fd, b"launcher.service\n");
                let _ = vfs::close(fd);
            }
        }
    }

    if vfs::mount::resolve("/var/log/messages").is_err() {
        if let Ok(fd) = vfs::open(
            "/var/log/messages",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"[system] EspressoOS syslog service initialized\n",
            );
            let _ = vfs::close(fd);
        }
    }

    if vfs::mount::resolve("/var/log/dmesg").is_err() {
        if let Ok(fd) = vfs::open(
            "/var/log/dmesg",
            vfs::OpenFlags(
                vfs::OpenFlags::CREATE.0 | vfs::OpenFlags::WRONLY.0 | vfs::OpenFlags::TRUNC.0,
            ),
        ) {
            let _ = vfs::write(
                fd,
                b"[boot] EspressoOS kernel initialized\n[boot] VFS mounted: /dev, /, /tmp, /proc, /sys, /mnt\n[boot] Userland applications ready\n",
            );
            let _ = vfs::close(fd);
        }
    }

    // Never seed /etc/passwd, and never remove one. drivers/ssh/auth.rs answers
    // password logins ONLY from this file, with no compiled-in fallback, so a board
    // without it cannot be reached over SSH at all -- which is the safe default for
    // a fresh image, and why the console is the provisioning path.
    //
    // Seeding it was previously forbidden because the compiled credential was the
    // fallback and a seeded file would shadow it. Now the reason is the opposite and
    // stronger: a seeded default would be a working account on every board that
    // nobody chose. Say what the state is, and how to fix it, without suggesting
    // anything that would remove access.
    if vfs::mount::resolve("/etc/passwd").is_ok() {
        println!("[kernel] SSH password login: enabled from /etc/passwd");
    } else {
        println!(
            "[kernel] SSH password login: DISABLED, no /etc/passwd. \
             Provision from this console with 'useradd' or 'passwd', or log in by key"
        );
    }
    if vfs::mount::resolve("/etc/authorized_keys").is_ok() {
        println!(
            "[kernel] NOTICE: /etc/authorized_keys exists and enables SSH public-key authentication"
        );
    }

    let slot = crate::ota::active_slot();
    let state = crate::ota::get_state().unwrap_or(crate::ota::OtaImgState::Undefined);
    println!("[kernel] OTA boot slot: {:?}, state: {:?}", slot, state);
    if state == crate::ota::OtaImgState::PendingVerify {
        println!(
            "[kernel] NOTICE: candidate image in PendingVerify state; run 'ota mark-valid' to confirm"
        );
    }
}
