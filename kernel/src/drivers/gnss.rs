//! The u-blox MIA-M10Q GNSS receiver on UART1, and the top tiers of the clock
//! ladder.
//!
//! ## What this part is
//!
//! A u-blox MIA-M10Q multi-constellation receiver: UART1 at 38400 8N1, from the
//! SoC's point of view TX 43, RX 44, PPS 13. Its supply is the AXP2101's BLDO1,
//! voltage register 0x96 and enable bit 4 of 0x90 -- one register below the
//! speaker's BLDO2 in both, which is the kind of adjacency where a wrong write
//! lights the amplifier and leaves the receiver dark, so the rail is read back
//! rather than trusted.
//!
//! Everything above comes from TinyDesk's `ports/twatchultra/main/gps.c` and
//! `power.c` and from Escapement's GPS-001, all verified on this board on
//! 2026-11-12. GPS-003 records that this unit answers NMEA but not the
//! UBX-MON-VER poll, so nothing here gates on UBX.
//!
//! ## The rail was the reason this tree saw nothing
//!
//! This tree's boot PMU dump read `BLDO1=0x0d` -- 1.8 V by the AXP2101's rule of
//! 500 mV plus 100 mV per step -- where TinyDesk writes 3.3 V, and GPS-001
//! records that nothing raised this rail before 2026-11-12. Raising it is what
//! made the receiver speak here: with the rail at 3.3 V a probe read 3280 bytes
//! in 65 s with zero checksum failures, where before there was silence.
//! `init` raises it for that reason, and reads it back rather than trusting the
//! write.
//!
//! ## Time needs no fix
//!
//! Escapement's GPS-005: the receiver reports valid UTC once it has decoded
//! ephemeris from the satellites, which needs roughly thirty seconds of
//! continuous reception and no position solution at all. Measured here on
//! 2026-12-13: the first RMC after start carries an empty time field and status
//! V, and by 65 s it was `$GNRMC,062508.00,V,,,,,,,141226,,,N,V*12` -- a real
//! UTC time with no fix, in a windowless room, with GGA reporting quality 0 and
//! no satellites in view.
//!
//! Because of that the rung depends on the RMC status field, not on a position:
//! status A is a fix and goes in at `GpsFix`, anything else is time-only and
//! goes in at `GpsRtc`. Both already sit above SNTP and above the PCF85063A in
//! `drivers::clock`.
//!
//! ## How it runs
//!
//! `init` takes the port once at boot, so the peripheral is owned by this module
//! rather than stolen. `task` drains the port every 5 ms and offers a new second
//! to the clock. Nothing here waits for the receiver: a boot is not delayed by a
//! module that needs half a minute to find the sky, and the clock gains its best
//! source when that happens.
//!
//! ## Why the port needs its own task, and what the numbers actually are
//!
//! The obvious arithmetic is wrong and was believed for one cycle: 38400 baud is
//! 3840 bytes a second, the hardware FIFO is 128, so it must be emptied every
//! 33 ms. Measured, the module emits about 650 bytes a second -- roughly 13.6
//! sentences at 48 bytes each, matching Escapement's GPS-002 count of 12.5 a
//! second -- so the FIFO takes about 197 ms to fill and a 5 ms drain has a
//! twentyfold margin. The task is still necessary because 500 ms (the heartbeat)
//! and the net loop's real cadence both exceeded that 197 ms, but the margin is
//! much wider than the line rate implies.
//!
//! What remains is that a drain delayed by more than about 200 ms loses bytes,
//! and a lost byte usually takes a newline with it, so the sentence that follows
//! is spliced onto the previous one and fails its checksum. `gnss_fifo_full`
//! counts drains that returned a full buffer, which is the direct measurement of
//! that starvation; `gnss_bad` is its symptom, not its cause.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use esp_hal::uart::{Config, Uart};
use esp_hal::Blocking;
use esp_println::println;

use crate::arch::xtensa::sync::Mutex;
use crate::drivers::clock;
use crate::prelude::*;

type Port = Uart<'static, Blocking>;

const UART_BAUD: u32 = 38_400;

/// BLDO1's target code: 500 mV + 28 x 100 mV = 3.3 V.
const BLDO1_3300MV: u8 = 0x1c;

/// How long the module needs after its rail before it answers. Its own
/// oscillator has to start and its firmware to boot; opening the port earlier
/// reads as a wiring fault. TinyDesk uses the same 300 ms.
const RAIL_SETTLE_MS: u32 = 300;

/// Longest NMEA sentence kept. The longest this receiver emits is a GSV with
/// four satellite blocks, well under 100 octets; the rest is room for a talker
/// this driver does not know.
const LINE_MAX: usize = 128;

/// How many bytes one `service` call will drain.
///
/// The heartbeat runs every 500 ms and the receiver emits about 480 bytes a
/// second, so this leaves margin for a late call. The read goes to empty every
/// time, so a short budget only means the rest is picked up on the next pass.
const DRAIN_MAX: usize = 512;

/// How many completed sentences one pass will hand to the parser.
const BATCH: usize = 24;

/// A reading further behind our own clock than this is a buffer artefact rather
/// than a measurement, and correcting toward it would drag time backwards. Same
/// rule and threshold the retired I2C reader used.
const STALE_SECS: u64 = 3;

/// A constellation whose GSV has not been heard within this many sentences is
/// dropped from the in-view sum. At roughly twelve sentences a second this is
/// about half a minute: longer than any real sky-view change and short enough
/// that a lost antenna stops claiming satellites.
const GSV_STALE_SENTENCES: u32 = 400;

/// How many constellation talkers' GSV counts are tracked at once.
const GSV_TALKERS: usize = 8;

static PORT: Mutex<Option<Port>> = Mutex::new(None);

/// Partial line carried between calls, because a sentence can arrive split.
struct Rx {
    line: [u8; LINE_MAX],
    len: usize,
}

static RX: Mutex<Rx> = Mutex::new(Rx {
    line: [0u8; LINE_MAX],
    len: 0,
});

/// Counters, so a silent receiver is visible rather than inferred.
static BYTES: AtomicU32 = AtomicU32::new(0);
/// How many times `service` has run, and the largest single read it ever got.
///
/// These exist to answer one question the byte counter cannot: whether the
/// stream is being lost because the drain runs too rarely for the FIFO, which
/// is arithmetic (fifo bytes x polls per second against bytes per second on the
/// wire) rather than inference.
static POLLS: AtomicU32 = AtomicU32::new(0);
static PEAK: AtomicU32 = AtomicU32::new(0);
/// Drains that returned a full buffer, which means the FIFO was already at its
/// limit when this call arrived -- bytes were lost before it. This is the direct
/// measurement of a starved reader; a failing checksum is only its symptom.
static FIFO_FULL: AtomicU32 = AtomicU32::new(0);
static SENTENCES: AtomicU32 = AtomicU32::new(0);
static RX_ERRORS: AtomicU32 = AtomicU32::new(0);
static BAD_CHECKSUM: AtomicU32 = AtomicU32::new(0);
/// RMCs that were well formed and passed their checksum but carried no usable
/// time or date, which is what the receiver sends before it has decoded
/// ephemeris. Counted apart from `BAD_CHECKSUM` because it is not corruption
/// and not a parser fault: it is a sentence that is correctly saying "no time
/// yet", and lumping the two together makes a healthy receiver look faulty.
static NO_TIME_YET: AtomicU32 = AtomicU32::new(0);
static SUBMITS: AtomicU32 = AtomicU32::new(0);
static REFUSED: AtomicU32 = AtomicU32::new(0);
static STALE: AtomicU32 = AtomicU32::new(0);
static OVERFLOW: AtomicU32 = AtomicU32::new(0);
static LAST_UNIX: AtomicU32 = AtomicU32::new(0);
static LAST_MS: AtomicU32 = AtomicU32::new(0);
static SATELLITES: AtomicU32 = AtomicU32::new(0);
static FIX: AtomicBool = AtomicBool::new(false);
static RAIL_OK: AtomicBool = AtomicBool::new(false);
/// The second last offered, so the same reading is not offered twice. A receiver
/// repeats its last time until the next second ticks, and re-offering it would
/// restart the slew against a moving target.
static LAST_SUBMITTED: Mutex<Option<u64>> = Mutex::new(None);
/// Last sentence seen, for the console readout.
static LAST_SENTENCE: Mutex<[u8; 96]> = Mutex::new([0u8; 96]);
static LAST_SENTENCE_LEN: AtomicU32 = AtomicU32::new(0);
/// The last RMC seen and what came of it. RMC is the sentence the clock reads
/// and it is emitted far less often than GSV, so it needs its own slot: keeping
/// only "the last sentence" reports a GSV and says nothing about the one that
/// matters.
/// The last sentence whose checksum failed, verbatim. A truncated sentence, a
/// spliced pair and a bit-flipped one all look the same in a counter and
/// completely different here, which is the difference between guessing at the
/// cause and reading it.
static LAST_BAD: Mutex<[u8; 128]> = Mutex::new([0u8; 128]);
static LAST_BAD_LEN: AtomicU32 = AtomicU32::new(0);
static LAST_RMC: Mutex<[u8; 96]> = Mutex::new([0u8; 96]);
static LAST_RMC_LEN: AtomicU32 = AtomicU32::new(0);
static RMCS: AtomicU32 = AtomicU32::new(0);
/// Complete sentences dropped because one pass produced more than `BATCH`.
static DROPPED: AtomicU32 = AtomicU32::new(0);

/// Last known navigation state for telemetry, filled by GGA, RMC and GSV.
#[derive(Clone, Copy)]
struct GsvTalker {
    talker: [u8; 2],
    in_view: u16,
    last_seen: u32,
    used: bool,
}

impl GsvTalker {
    const fn new() -> Self {
        Self {
            talker: [0; 2],
            in_view: 0,
            last_seen: 0,
            used: false,
        }
    }
}

struct Nav {
    have_pos: bool,
    lat: f64,
    lon: f64,
    alt_m: Option<f64>,
    hdop: Option<f64>,
    speed_mps: Option<f64>,
    course_deg: Option<f64>,
    unix_secs: u64,
    gsv: [GsvTalker; GSV_TALKERS],
    sats_in_view: u32,
}

impl Nav {
    const fn new() -> Self {
        Self {
            have_pos: false,
            lat: 0.0,
            lon: 0.0,
            alt_m: None,
            hdop: None,
            speed_mps: None,
            course_deg: None,
            unix_secs: 0,
            gsv: [GsvTalker::new(); GSV_TALKERS],
            sats_in_view: 0,
        }
    }
}

static NAV: Mutex<Nav> = Mutex::new(Nav::new());

/// A valid position with a fix, ready for the LXMf LOCATION sensor.
#[derive(Clone, Copy, Debug)]
pub struct PositionFix {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude_m: Option<f64>,
    pub speed_mps: Option<f64>,
    pub course_deg: Option<f64>,
    pub hdop: Option<f64>,
    pub unix_secs: u64,
}

/// The last position with a valid fix, or `None` without one.
///
/// Telemetry runs on a client's request and must not touch the receiver; it
/// reads the snapshot this driver's task publishes instead. A position is only
/// reported while the receiver currently reports a fix, so a momentary loss of
/// fix withdraws LOCATION rather than sending a stale point.
pub fn position() -> Option<PositionFix> {
    if !FIX.load(Ordering::Relaxed) {
        return None;
    }
    let nav = NAV.lock();
    if !nav.have_pos {
        return None;
    }
    Some(PositionFix {
        latitude: nav.lat,
        longitude: nav.lon,
        altitude_m: nav.alt_m,
        speed_mps: nav.speed_mps,
        course_deg: nav.course_deg,
        hdop: nav.hdop,
        unix_secs: nav.unix_secs,
    })
}

/// Applies a GGA sentence: fix quality, satellites used, HDOP, altitude and position.
fn handle_gga(sentence: &str) {
    let g = match crate::drivers::gps::parse_gga(sentence) {
        Some(g) => g,
        None => return,
    };
    FIX.store(g.fix_quality > 0, Ordering::Relaxed);
    SATELLITES.store(g.sats_used, Ordering::Relaxed);
    let mut nav = NAV.lock();
    if let Some(hd) = g.hdop {
        nav.hdop = Some(hd);
    }
    if g.fix_quality > 0 {
        if let (Some(lat), Some(lon)) = (g.latitude, g.longitude) {
            nav.have_pos = true;
            nav.lat = lat;
            nav.lon = lon;
        }
        if let Some(alt) = g.altitude_m {
            nav.alt_m = Some(alt);
        }
    }
}

/// Applies a GSV sentence and recomputes satellites in view across talkers.
fn handle_gsv(sentence: &str) {
    let g = match crate::drivers::gps::parse_gsv(sentence) {
        Some(g) => g,
        None => return,
    };
    let seq = SENTENCES.load(Ordering::Relaxed);
    let mut nav = NAV.lock();
    let mut slot = None;
    let mut spare = None;
    for i in 0..GSV_TALKERS {
        if !nav.gsv[i].used {
            if spare.is_none() {
                spare = Some(i);
            }
            continue;
        }
        if nav.gsv[i].talker == g.talker {
            slot = Some(i);
            break;
        }
    }
    let idx = match slot.or(spare) {
        Some(i) => i,
        None => return,
    };
    nav.gsv[idx].used = true;
    nav.gsv[idx].talker = g.talker;
    nav.gsv[idx].in_view = g.in_view;
    nav.gsv[idx].last_seen = seq;

    let mut total = 0u32;
    for t in &nav.gsv {
        if t.used && seq.saturating_sub(t.last_seen) <= GSV_STALE_SENTENCES {
            total += t.in_view as u32;
        }
    }
    nav.sats_in_view = total;
}

fn now_ms() -> u32 {
    (crate::arch::xtensa::timer::uptime_ms() & 0xFFFF_FFFF) as u32
}

/// Raises BLDO1 to 3.3 V if it is not already there, and reports what it read
/// back. Returns the code the register held afterwards.
fn raise_rail() -> Option<u8> {
    if !crate::drivers::axp2101::present() {
        println!("[gnss] the PMU did not answer; the receiver has no rail");
        return None;
    }
    let before = crate::drivers::axp2101::read_rail_voltage(crate::drivers::axp2101::BLDO1).ok()?;
    if before & crate::drivers::axp2101::VOLTAGE_MASK != BLDO1_3300MV {
        println!(
            "[gnss] BLDO1 was at {} mV; raising to 3300 mV for the receiver",
            crate::drivers::axp2101::code_to_mv(before)
        );
    }
    let code =
        crate::drivers::axp2101::set_rail_voltage(crate::drivers::axp2101::BLDO1, BLDO1_3300MV)
            .ok()?;
    crate::drivers::axp2101::set_rail_enabled(crate::drivers::axp2101::BLDO1, true).ok()?;
    Some(code)
}

/// Opens the receiver's port for good.
///
/// Takes the UART peripheral so this module owns it, raises the rail, waits for
/// the module's firmware and installs the port. A silent receiver is not a
/// failure here: the rail and the port can be perfect with no sky in view, and
/// `service` reports what it hears.
pub fn init<U, TX, RXP>(uart: U, tx: TX, rx: RXP) -> bool
where
    U: esp_hal::peripheral::Peripheral + 'static,
    U::P: esp_hal::uart::Instance,
    TX: esp_hal::peripheral::Peripheral + 'static,
    TX::P: esp_hal::gpio::interconnect::PeripheralOutput,
    RXP: esp_hal::peripheral::Peripheral + 'static,
    RXP::P: esp_hal::gpio::interconnect::PeripheralInput,
{
    match raise_rail() {
        Some(code) => {
            RAIL_OK.store(true, Ordering::Release);
            println!(
                "[gnss] BLDO1 reads {:#04x} ({} mV)",
                code,
                crate::drivers::axp2101::code_to_mv(code)
            );
        }
        None => println!("[gnss] could not confirm the rail; the receiver may stay silent"),
    }

    esp_hal::delay::Delay::new().delay_millis(RAIL_SETTLE_MS);

    let config = Config::default().with_baudrate(UART_BAUD);
    let port = match Uart::new(uart, config) {
        Ok(u) => u.with_rx(rx).with_tx(tx),
        Err(e) => {
            println!("[gnss] UART1 could not be configured: {:?}", e);
            return false;
        }
    };
    *PORT.lock() = Some(port);
    println!("[gnss] listening on UART1 at {} 8N1", UART_BAUD);
    true
}

/// Keeps the last sentence for the console readout, truncated to fit.
fn remember(s: &str) {
    let bytes = s.as_bytes();
    let n = core::cmp::min(bytes.len(), 96);
    let mut buf = LAST_SENTENCE.lock();
    buf[..n].copy_from_slice(&bytes[..n]);
    LAST_SENTENCE_LEN.store(n as u32, Ordering::Release);
}

/// Keeps the last RMC for the console readout.
fn remember_rmc(s: &str) {
    let bytes = s.as_bytes();
    let n = core::cmp::min(bytes.len(), 96);
    let mut buf = LAST_RMC.lock();
    buf[..n].copy_from_slice(&bytes[..n]);
    LAST_RMC_LEN.store(n as u32, Ordering::Release);
}

/// Offers one decoded reading to the clock at the rung its status deserves.
fn offer(sentence: &str) {
    // The service loop already rejected sentences whose checksum fails. A
    // sentence that checksums but has an empty time field is the receiver
    // honestly reporting that it does not know the time yet, which is normal
    // for the first half-minute after power-on.
    let r = match crate::drivers::gps::parse_rmc(sentence) {
        Some(r) => r,
        None => {
            NO_TIME_YET.fetch_add(1, Ordering::Relaxed);
            return;
        }
    };
    LAST_UNIX.store(r.unix_secs as u32, Ordering::Relaxed);
    LAST_MS.store(now_ms(), Ordering::Relaxed);
    FIX.store(r.fix, Ordering::Relaxed);

    // Publish the position, motion and UTC time for telemetry. Coordinates and
    // motion are only meaningful when the RMC status says the fix is valid.
    {
        let mut nav = NAV.lock();
        nav.unix_secs = r.unix_secs;
        if r.fix {
            if let (Some(lat), Some(lon)) = (r.latitude, r.longitude) {
                nav.have_pos = true;
                nav.lat = lat;
                nav.lon = lon;
            }
            if let Some(sp) = r.speed_mps {
                nav.speed_mps = Some(sp);
            }
            if let Some(co) = r.course_deg {
                nav.course_deg = Some(co);
            }
        }
    }

    {
        let mut last = LAST_SUBMITTED.lock();
        if *last == Some(r.unix_secs) {
            return;
        }
        *last = Some(r.unix_secs);
    }

    // A reading well behind our own clock is a stale buffer, not a measurement.
    // The ladder forbids a backwards step anyway; this only saves the attempt
    // and counts it.
    let have = clock::wall_secs();
    if have >= clock::MIN_PLAUSIBLE_SECS && have.saturating_sub(r.unix_secs) > STALE_SECS {
        STALE.fetch_add(1, Ordering::Relaxed);
        return;
    }

    let src = if r.fix {
        clock::Source::GpsFix
    } else {
        clock::Source::GpsRtc
    };
    match clock::submit(src, r.unix_secs) {
        Ok(()) => {
            SUBMITS.fetch_add(1, Ordering::Relaxed);
        }
        Err(_) => {
            REFUSED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Drains the receiver in its own task, at a rate the wire rate demands.
///
/// This is the fix for the throughput the polled model could not reach. At
/// 38400 baud the module produces 3840 bytes a second and the hardware FIFO
/// holds 128, so it must be emptied every 33 ms. Draining from the heartbeat
/// (500 ms) lost about 94% of the stream; draining from the net loop reached
/// about 640 bytes a second because that loop does not actually iterate at its
/// 10 ms idle, which is 1/6 of the wire rate and still corrupts sentences. A
/// task of its own sleeping 5 ms empties the FIFO roughly seven times per fill,
/// which is the margin this needs.
pub fn task(_arg: usize) {
    loop {
        if crate::drivers::wifi::emu_mode() {
            crate::scheduler::sleep_ms(50);
            continue;
        }
        let n = service();
        // Nothing to do and no more waiting: the loop must spin fast enough to
        // beat the FIFO. `sleep_ms(5)` is a real block, so the idle task still
        // runs and this costs no measurable power.
        if n == 0 {
            crate::scheduler::sleep_ms(5);
        }
    }
}

/// Reads whatever has arrived and offers any new time. Never blocks.
///
/// Called from the heartbeat. Returns the number of bytes read, so a caller that
/// wants to know whether the receiver is alive can ask.
pub fn service() -> usize {
    let mut buf = [0u8; DRAIN_MAX];
    let n = {
        let mut port = PORT.lock();
        let p = match port.as_mut() {
            Some(p) => p,
            None => return 0,
        };
        match p.read_buffered_bytes(&mut buf) {
            Ok(n) => n,
            // A framing or FIFO error is worth counting but not fatal: the next
            // pass picks up wherever the stream resumed.
            Err(_) => {
                RX_ERRORS.fetch_add(1, Ordering::Relaxed);
                return 0;
            }
        }
    };
    POLLS.fetch_add(1, Ordering::Relaxed);
    if n == 0 {
        return 0;
    }
    if (n as u32) > PEAK.load(Ordering::Relaxed) {
        PEAK.store(n as u32, Ordering::Relaxed);
    }
    if n >= DRAIN_MAX {
        FIFO_FULL.fetch_add(1, Ordering::Relaxed);
    }
    BYTES.fetch_add(n as u32, Ordering::Relaxed);

    // Complete the lines under the lock, then parse outside it: nothing below
    // touches the UART, and the lock is a kernel one that masks interrupts.
    let mut done: [Option<alloc::string::String>; BATCH] = Default::default();
    let mut found = 0usize;
    {
        let mut rx = RX.lock();
        for &b in &buf[..n] {
            if b == b'\n' {
                if rx.len > 0 {
                    if let Ok(s) = core::str::from_utf8(&rx.line[..rx.len]) {
                        let s = s.trim_end_matches('\r');
                        if s.starts_with('$') {
                            SENTENCES.fetch_add(1, Ordering::Relaxed);
                            if found < BATCH {
                                done[found] = Some(alloc::string::String::from(s));
                                found += 1;
                            } else {
                                DROPPED.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                }
                rx.len = 0;
            } else if rx.len < LINE_MAX {
                let at = rx.len;
                rx.line[at] = b;
                rx.len = at + 1;
            } else {
                // Longer than any sentence this receiver emits: drop it rather
                // than let it wrap and produce a plausible-looking tail.
                rx.len = 0;
                OVERFLOW.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    for s in done.into_iter().flatten() {
        remember(&s);
        // Validate every sentence before dispatching it, not only RMC: a
        // damaged GGA or GSV would otherwise update fix, satellites or
        // altitude from corrupted fields.
        if !crate::drivers::gps::checksum_ok(&s) {
            BAD_CHECKSUM.fetch_add(1, Ordering::Relaxed);
            let bytes = s.as_bytes();
            let n = core::cmp::min(bytes.len(), 128);
            let mut buf = LAST_BAD.lock();
            buf[..n].copy_from_slice(&bytes[..n]);
            LAST_BAD_LEN.store(n as u32, Ordering::Release);
            continue;
        }
        match s.get(3..6) {
            Some("RMC") => {
                RMCS.fetch_add(1, Ordering::Relaxed);
                remember_rmc(&s);
                offer(&s);
            }
            Some("GGA") => handle_gga(&s),
            Some("GSV") => handle_gsv(&s),
            _ => {}
        }
    }
    n
}

/// State for `/proc/net/rns`, next to the clock block it feeds.
pub fn render() -> alloc::string::String {
    let now = now_ms();
    let last = LAST_MS.load(Ordering::Relaxed);
    let sentence = {
        let n = LAST_SENTENCE_LEN.load(Ordering::Acquire) as usize;
        let buf = LAST_SENTENCE.lock();
        alloc::string::String::from(
            core::str::from_utf8(&buf[..n.min(buf.len())]).unwrap_or("?"),
        )
    };
    let rmc = {
        let n = LAST_RMC_LEN.load(Ordering::Acquire) as usize;
        let buf = LAST_RMC.lock();
        alloc::string::String::from(
            core::str::from_utf8(&buf[..n.min(buf.len())]).unwrap_or("?"),
        )
    };
    let bad = {
        let n = LAST_BAD_LEN.load(Ordering::Acquire) as usize;
        let buf = LAST_BAD.lock();
        alloc::string::String::from(
            core::str::from_utf8(&buf[..n.min(buf.len())]).unwrap_or("<not utf8>"),
        )
    };
    let (have_pos, lat, lon, alt_m, hdop, sats_view) = {
        let nav = NAV.lock();
        (
            nav.have_pos,
            nav.lat,
            nav.lon,
            nav.alt_m,
            nav.hdop,
            nav.sats_in_view,
        )
    };
    let lat_s = if have_pos {
        alloc::format!("{:.6}", lat)
    } else {
        alloc::string::String::from("-")
    };
    let lon_s = if have_pos {
        alloc::format!("{:.6}", lon)
    } else {
        alloc::string::String::from("-")
    };
    let alt_s = alt_m
        .map(|v| alloc::format!("{:.1}", v))
        .unwrap_or_else(|| alloc::string::String::from("-"));
    let hdop_s = hdop
        .map(|v| alloc::format!("{:.2}", v))
        .unwrap_or_else(|| alloc::string::String::from("-"));
    let ported = PORT.lock().is_some();
    alloc::format!(
        "gnss_rail: {}\ngnss_port: {}\ngnss_bytes: {}\ngnss_sentences: {}\ngnss_rx_errors: {}\
         \ngnss_bad: {}\ngnss_time: {}\ngnss_age: {}s\ngnss_fix: {}\ngnss_sats: {}\
         \ngnss_sats_view: {}\ngnss_lat: {}\ngnss_lon: {}\ngnss_alt_m: {}\ngnss_hdop: {}\
         \ngnss_submits: {}\ngnss_refused: {}\ngnss_stale: {}\ngnss_overflow: {}\ngnss_rmcs: {}\ngnss_dropped: {}\ngnss_no_time_yet: {}\ngnss_last: {}\ngnss_last_rmc: {}\ngnss_last_bad: [{}] ({})\ngnss_polls: {}\ngnss_peak_drain: {}\ngnss_fifo_full: {}\n",
        if RAIL_OK.load(Ordering::Acquire) { "3.3V" } else { "unset" },
        if ported { "38400 8N1" } else { "closed" },
        BYTES.load(Ordering::Relaxed),
        SENTENCES.load(Ordering::Relaxed),
        RX_ERRORS.load(Ordering::Relaxed),
        BAD_CHECKSUM.load(Ordering::Relaxed),
        LAST_UNIX.load(Ordering::Relaxed),
        if last == 0 { 0 } else { now.wrapping_sub(last) / 1000 },
        if FIX.load(Ordering::Relaxed) { "yes" } else { "no" },
        SATELLITES.load(Ordering::Relaxed),
        sats_view,
        lat_s,
        lon_s,
        alt_s,
        hdop_s,
        SUBMITS.load(Ordering::Relaxed),
        REFUSED.load(Ordering::Relaxed),
        STALE.load(Ordering::Relaxed),
        OVERFLOW.load(Ordering::Relaxed),
        RMCS.load(Ordering::Relaxed),
        DROPPED.load(Ordering::Relaxed),
        NO_TIME_YET.load(Ordering::Relaxed),
        sentence,
        rmc,
        bad,
        LAST_BAD_LEN.load(Ordering::Acquire),
        POLLS.load(Ordering::Relaxed),
        PEAK.load(Ordering::Relaxed),
        FIFO_FULL.load(Ordering::Relaxed),
    )
}

/// Bytes received since boot, so "silent" and "speaking" are distinguishable.
pub fn bytes() -> u32 {
    BYTES.load(Ordering::Relaxed)
}
