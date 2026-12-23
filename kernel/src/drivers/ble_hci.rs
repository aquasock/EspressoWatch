#![allow(dead_code)]

//! A BLE central-role HCI layer over the controller esp-wifi already provides.
//!
//! ## What was there before this
//!
//! `drivers::ble` advertises by writing raw HCI command bytes by hand: LE Set
//! Advertising Parameters, LE Set Advertising Data, LE Set Advertising Enable.
//! That is the whole of BLE support in this kernel, and it is all peripheral
//! role. There is no host stack, so nothing above the controller exists to
//! drive a scan, a connection or any attribute traffic.
//!
//! ## Why this file is not `trouble`
//!
//! `trouble-host` is the obvious Rust BLE host stack, but the version that
//! speaks the `bt-hci 0.2` that esp-wifi 0.12 requires is 0.1.0, from March
//! 2025, and it is async throughout with `embassy-time` underneath. This kernel
//! is a preemptive scheduler with no executor. Rather than adopt a 21-month-old
//! host plus an async runtime, this file drives the controller directly and the
//! host logic above it is ours.
//!
//! ## The property that makes it work without an executor
//!
//! The controller is read with `bt_hci`'s own synchronous parser rather than
//! its `Transport::read` future. `esp_wifi::ble::have_hci_read_data()` is public,
//! so a poll becomes: if that is false, report `Busy` and let the caller come
//! back next tick; if it is true, a whole packet is already queued and
//! `ControllerToHostPacket::read_hci` returns without waiting. That is a
//! non-blocking read with no waker, no future and no unsafe, which is what a
//! preemptive scheduler can actually use.
//!
//! ## Locking
//!
//! `ble.rs` records the lesson the hard way: HCI writes performed while the
//! kernel `Mutex` is held hang the board, because that mutex masks interrupts
//! and the controller needs them to complete. Every operation here follows the
//! same shape -- take the connector out of the mutex, do the work with no lock
//! held, put it back.

use crate::prelude::*;
use bt_hci::cmd::le::{LeCreateConn, LeSetScanEnable, LeSetScanParams};
use bt_hci::cmd::Cmd;
use bt_hci::param::{
    AddrKind, BdAddr, ConnHandle, Duration, LeScanKind, ScanningFilterPolicy,
};
use bt_hci::transport::WithIndicator;
use bt_hci::{ControllerToHostPacket, ReadHci, WriteHci};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use esp_wifi::ble::controller::BleConnector;

use crate::arch::xtensa::sync::Mutex;

/// Largest HCI packet this driver will accept. `ControllerToHostPacket::MAX_LEN`
/// is 258, and the buffer must cover it or a full-length report is refused.
const HCI_BUF: usize = 258;

/// Advertising reports are the only event this layer interprets so far; the
/// rest are counted so an unexpected stream is visible rather than silent.
static SCANNING: AtomicBool = AtomicBool::new(false);
static REPORTS: AtomicU32 = AtomicU32::new(0);
static EVENTS_OTHER: AtomicU32 = AtomicU32::new(0);
static LAST_ADDR: Mutex<Option<([u8; 6], i8)>> = Mutex::new(None);

/// What the scan driver is waiting for.
///
/// The first version ran each command synchronously: write it, then spin until
/// its Command Complete appeared. That never worked, and the reason is worth
/// recording. Draining *queued* events works fine (advertising leaves three, and
/// they read back correctly), but a *reply to a command just written* does not
/// arrive while the caller spins, because event delivery needs the net task to
/// keep running. Spinning therefore starved the very thing it was waiting for,
/// and every scan attempt timed out with `WouldBlock` while the controller sat
/// idle and healthy.
///
/// So the scan is a state machine instead: issue one command, return, and let
/// `poll` observe the reply on a later iteration when the loop is free again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Idle,
    ScanParamsPending,
    ScanEnablePending,
    Scanning,
    /// A connect was requested while scanning; the scan is being stopped first
    /// and LE Create Connection follows on the disable acknowledgement.
    ///
    /// Issuing both commands back to back would put two replies in the queue,
    /// and the state machine would have no way to tell which acknowledgement
    /// belonged to which command.
    ConnectPending,
    /// LE Create Connection issued; waiting for Connection Complete.
    Connecting,
    /// Connected; ATT traffic above this point is not implemented yet.
    Connected,
    /// Watching for a named device: idle between attempts, with a deadline so a
    /// device that is switched off does not spin the radio.
    WatchWait,
}

static STEP: Mutex<Step> = Mutex::new(Step::Idle);

/// Writes one command. Does not wait for its reply -- see `Step`.
///
/// The packet goes out wrapped in `WithIndicator`. That is not cosmetic and its
/// absence cost a debugging cycle: `Cmd::write_hci` emits only the opcode and
/// parameters, while the HCI wire format starts with a one-byte packet-kind
/// indicator (0x01 for a command). Writing the command bare put the opcode's low
/// byte where the indicator belongs, so the controller saw a packet type it does
/// not recognise and dropped it without error -- no reply, no error, and a state
/// machine that waited forever for an acknowledgement that was never coming.
///
/// The raw advertising path in `ble.rs` never hit this because it types the
/// leading 0x01 into its byte arrays by hand.
fn send<C: Cmd>(conn: &mut BleConnector<'static>, cmd: C) -> KResult<()> {
    WithIndicator::new(&cmd)
        .write_hci(&mut *conn)
        .map_err(|_| KError::IoError)
}

/// Asks for a scan. The first command goes out here; the rest follow in `poll`.
pub fn start_scan() -> KResult<()> {
    // A create is outstanding only until its Connection Complete arrives, and
    // the step has to keep describing it while it is (see `issue_connect`).
    // Overwriting the step here would lose the attempt, and the next scan could
    // then issue a create the controller refuses with 0x0B, Connection Already
    // Exists. The watch already avoids this by scanning only from `WatchWait` or
    // `Idle`; this is the same rule for an explicit `ble scan`. Nothing is held
    // across the write below -- no kernel Mutex may cover HCI I/O.
    if *STEP.lock() == Step::Connecting {
        return Err(KError::Busy);
    }
    let mut conn = match take_connector() {
        Some(c) => c,
        None => return Err(KError::NotSupported),
    };
    let r = send(
        &mut conn,
        LeSetScanParams::new(
            // Active, not passive. A BLE HID keyboard puts its flags in the
            // advertising packet and its name -- "K06 BLE Keyboard" -- in the scan
            // response, which only an active scan asks for. Under passive scanning
            // `name_matches` therefore never matched, the ten attempts of the boot
            // window all came back empty, and the watch dropped to its
            // paced scan: that is the minute-long delay between boot and the first
            // keystroke reaching the console. The link was never the problem.
            //
            // This is the scan kind, not the cadence. The interval and window below
            // are unchanged, so the duty cycle -- and with it the airtime argument
            // in `WATCH_SCAN_MS` and `WATCH_GAP_MS` -- is exactly as it was. Active only asks the
            // advertiser to send its scan response during the window already open.
            // It is applied to every scan rather than just the boot window, because
            // a passive retry would fail for the same reason a passive boot scan
            // failed, and the keyboard would only ever be found by luck.
            LeScanKind::Active,
            Duration::<10_000>::from_u16(0x0010), // 10 ms interval, 625 us units
            Duration::<10_000>::from_u16(0x0010), // 10 ms window: continuous
            AddrKind::PUBLIC,
            ScanningFilterPolicy::BasicUnfiltered,
        ),
    );
    put_connector(conn);

    if r.is_ok() {
        *STEP.lock() = Step::ScanParamsPending;
    }
    r
}

pub fn stop_scan() -> KResult<()> {
    let mut conn = match take_connector() {
        Some(c) => c,
        None => return Err(KError::NotSupported),
    };
    let r = send(&mut conn, LeSetScanEnable::new(false, false));
    put_connector(conn);
    if r.is_ok() {
        // The scan is over as soon as the disable is written; the reply only
        // confirms it. Waiting for that reply is what left `SCANNING` set
        // forever: `ble scanstop` reported success, `ble scanstat` still said
        // "scanning: yes", and the controller kept delivering reports at ~18 a
        // second, because the acknowledgement had already been consumed in an
        // earlier poll while the machine was still in `Scanning` (core-log
        // entry 79). A pending connect owns the next acknowledgement, so its
        // state is left alone.
        SCANNING.store(false, Ordering::Release);
        if *STEP.lock() != Step::ConnectPending {
            *STEP.lock() = if WATCH_ON.load(Ordering::Acquire) {
                Step::WatchWait
            } else {
                Step::Idle
            };
        }
    }
    r
}

/// Drains queued HCI events, advances the scan state machine, and records any
/// advertising report. Called from the net task loop, where the esp-wifi runtime
/// is live and event delivery actually happens.
pub fn poll() -> usize {
    // Before the connector is taken and before anything else can re-store an
    // address: this may write flash, and a forget must not be undone by
    // `remember_subscribed_keyboard` in the same pass.
    service_forget();
    remember_subscribed_keyboard();
    crate::drivers::smp::persist();

    let step = *STEP.lock();
    let watching = WATCH_ON.load(Ordering::Acquire);

    // While watching, the machine must keep ticking even when it has nothing to
    // read, because the decision to start the next scan is a timeout rather than
    // an event. Without this the watch would issue one scan, see nothing, and
    // stop forever.
    if watching && (step == Step::Idle || step == Step::WatchWait) {
        let now = now_ms();
        begin_watch_attempt(now);
        // Re-read the state: the attempt above issues a command and moves the
        // machine on. Carrying the value read before it is what stalled the
        // watch at "wait scan-params ack" forever -- the acknowledgement arrived,
        // but the `match step` below was still looking at Idle and no arm
        // matched. This is the second time a stale read of this variable has
        // silently dropped a transition; the state is re-read after anything
        // that can change it.
        let after = *STEP.lock();
        if (after == Step::Idle || after == Step::WatchWait) && !esp_wifi::ble::have_hci_read_data() {
            return 0;
        }
    }

    let step = *STEP.lock();
    // Idle is only a reason to stop when there is also no link. A live link
    // outlives the scan state -- `Connected` is not the only way to have a
    // handle, and returning here on Idle stopped every ACL packet from being
    // read, so ATT notifications were never delivered while the link looked
    // healthy. The handle, not the scan state, decides whether there is traffic
    // to collect.
    //
    // Data already waiting is always read. After `disconnect` there is no handle
    // and the step is Idle, but the Disconnection Complete is still to come; left
    // unread it was collected by the next scan instead, whose steps it reset.
    if step == Step::Idle && handle().is_none() && !esp_wifi::ble::have_hci_read_data() {
        return 0;
    }

    let mut conn = match take_connector() {
        Some(c) => c,
        None => {
            NO_CONNECTOR.fetch_add(1, Ordering::Relaxed);
            return 0;
        }
    };

    // The once-a-second `[hci]` line lived here and is gone.
    //
    // It was added to answer one question -- whether the 45 s silence after
    // link-up was packets not arriving or packets arriving and not being read --
    // and it printed for the first 90 s of every boot thereafter, several hundred
    // lines per boot, long after the answer was known. The counters it carried
    // are kept and are now read on demand through `ble hci`, which is the right
    // shape for a diagnostic: nothing prints unless someone asks.
    //
    // `HCI_READS` counts poll iterations where the controller reported data
    // waiting, `HCI_EMPTY` where it reported none, and `NO_CONNECTOR` where the
    // driver could not get the connector to ask at all.
    let mut consumed = 0usize;
    let mut command_complete = false;
    let mut buf = [0u8; HCI_BUF];
    // Bounded so a flooding device cannot hold the loop; the rest is picked up
    // next iteration.
    for _ in 0..16 {
        if !esp_wifi::ble::have_hci_read_data() {
            if consumed == 0 {
                HCI_EMPTY.fetch_add(1, Ordering::Relaxed);
            }
            break;
        }
        HCI_READS.fetch_add(1, Ordering::Relaxed);
        match ControllerToHostPacket::read_hci(&mut conn, &mut buf) {
            Ok(ControllerToHostPacket::Event(ev)) => {
                consumed += 1;
                use bt_hci::event::Event;
                match &ev {
                    Event::CommandComplete(_) | Event::CommandStatus(_) => command_complete = true,
                    _ => {}
                }
                note_event(&ev);
            }
            Ok(ControllerToHostPacket::Acl(acl)) => {
                consumed += 1;
                // ATT traffic arrives here once a link is up. Anything that is not
                // ATT is counted rather than dropped silently, because a keyboard
                // may send other L2CAP channels and their absence would be
                // invisible otherwise.
                if crate::drivers::att::handle_acl(acl.data()) {
                    ACL_TO_ATT.fetch_add(1, Ordering::Relaxed);
                } else {
                    // The LE signalling channel needs an answer, not a counter:
                    // see `handle_signalling`. Copied out first so the reply is
                    // written with nothing borrowed from the read buffer.
                    let d = acl.data();
                    let h = acl.handle().into_inner();
                    let mut sig = [0u8; 32];
                    let n = core::cmp::min(d.len(), sig.len());
                    sig[..n].copy_from_slice(&d[..n]);
                    if crate::drivers::smp::handle_acl(&mut conn, h, &sig[..n]) {
                        ACL_TO_SMP.fetch_add(1, Ordering::Relaxed);
                    } else if !handle_signalling(&mut conn, h, &sig[..n]) {
                        ACL_OTHER.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            Ok(_) => {
                consumed += 1;
                EVENTS_OTHER.fetch_add(1, Ordering::Relaxed);
            }
            Err(_) => break,
        }
    }

    // Advance only on a reply, so a command is never issued twice because a
    // single poll saw no answer.
    if command_complete {
        match step {
            Step::Connecting => {
                // Connection Complete arrives as its own event, handled in
                // note_event; the command's own reply only confirms the attempt
                // started. If a handle appeared, the link is up.
                if HANDLE.lock().is_some() {
                    *STEP.lock() = Step::Connected;
                }
            }
            Step::ScanParamsPending => {
                if send(&mut conn, LeSetScanEnable::new(true, false)).is_ok() {
                    *STEP.lock() = Step::ScanEnablePending;
                }
            }
            Step::ScanEnablePending => {
                SCANNING.store(true, Ordering::Release);
                *STEP.lock() = Step::Scanning;
            }
            Step::ConnectPending => {
                // This acknowledgement is the scan-disable sent by `connect`.
                //
                // `connect` sets ConnectPending and then calls `stop_scan`, which
                // leaves the state alone so the pending connect is not lost --
                // but that meant the acknowledgement arrived while the machine
                // was in ConnectPending, so the ScanDisablePending arm above
                // never ran and the connect was never issued. A scan that stopped
                // successfully and then nothing happened was the symptom.
                SCANNING.store(false, Ordering::Release);
                // Whether a create was already outstanding before this
                // acknowledgement arrived decides what a refusal means: if one
                // was, the state must stay `Connecting` and the live attempt
                // owns its completion; if none was, a refusal leaves nothing to
                // wait for and the watch has to be handed back.
                let was_outstanding = *STEP.lock() == Step::Connecting;
                let mut issued = false;
                if let Some((addr, _)) = peer() {
                    // The connector held here is the one to use; taking another
                    // would fail because this one is out of the mutex.
                    issued = issue_connect(&mut conn, addr).is_ok();
                }
                if !issued && !was_outstanding {
                    *STEP.lock() = if WATCH_ON.load(Ordering::Acquire) {
                        Step::WatchWait
                    } else {
                        Step::Idle
                    };
                }
            }
            _ => {}
        }
    }

    // Reconcile the scanning flag against the state machine.
    //
    // A disconnection that lands while a scan is running moves the state to
    // `WatchWait`, and the end-of-window arm below only runs from `Scanning`, so
    // the disable was never written and `SCANNING` stayed true for the rest of
    // the boot. The controller then scanned continuously -- every bit of that
    // airtime taken from the Wi-Fi station, which is precisely what the paced
    // scan exists to prevent -- and `ble status` reported `scanning: yes`
    // while the state machine sat in `WatchWait`. Measured on 2026-12-13: after
    // a `ble disconnect` the flag stayed set across two status reads nine
    // seconds apart. The connector is held here, so the disable is written and
    // the flag cleared; the counter is what makes a recurrence visible.
    if SCANNING.load(Ordering::Acquire) {
        let st = *STEP.lock();
        if st != Step::Scanning && st != Step::ScanEnablePending && st != Step::ScanParamsPending {
            if send(&mut conn, LeSetScanEnable::new(false, false)).is_ok() {
                SCANNING.store(false, Ordering::Release);
                let n = SCAN_RECONCILES.fetch_add(1, Ordering::Relaxed);
                if n < 5 {
                    esp_println::println!(
                        "[ble] scan was left running in step {}; disabled",
                        step_number()
                    );
                }
            }
        }
    }

    // ATT discovery for a link that just came up, then whatever the ATT state
    // machine asked for last time it advanced. Both need the connector this call
    // already holds.
    // Only consume the request when it can actually be acted on.
    //
    // This used to clear the flag first and then check for a handle. When the
    // connection completed but the handle had not been published yet, the request
    // was discarded and never re-raised: the link was up, `att_step` stayed Idle,
    // the MTU exchange never ran and no key ever arrived -- while the link
    // itself looked perfectly healthy. Clearing first and testing second is the
    // same shape of bug as the CCCD scan that stopped early, and both produced a
    // connected keyboard that could not type.
    //
    // Security comes first. A HID host encrypts before it discovers (TinyTang
    // hid_connected, BlueZ); the K06 unpaired withholds input for 45 s and,
    // unbonded, refuses to reconnect at all (DEV-010). SMP needs this
    // controller's own address for the confirm value, so it is read once.
    if let Some(h) = handle() {
        if PENDING_SMP_BEGIN.load(Ordering::Acquire) {
            if crate::drivers::smp::own_addr_known()
                || now_ms().saturating_sub(LINK_UP_MS.load(Ordering::Acquire)) > 2_000
            {
                // Past 2 s without an address, begin() records the failure and
                // ATT proceeds unencrypted, as it did before this module.
                PENDING_SMP_BEGIN.store(false, Ordering::Release);
                if let Some((peer, _)) = peer() {
                    let kind = PEER_KIND.load(Ordering::Acquire) as u8;
                    crate::drivers::smp::begin(&mut conn, h, peer, kind);
                }
            } else if !BDADDR_ASKED.swap(true, Ordering::AcqRel) {
                let _ = send(&mut conn, bt_hci::cmd::info::ReadBdAddr::new());
            }
        }
        crate::drivers::smp::service(&mut conn, h);
    }
    let secure = crate::drivers::smp::settled();

    if secure && PENDING_ATT_BEGIN.load(Ordering::Acquire) {
        if let Some(h) = handle() {
            PENDING_ATT_BEGIN.store(false, Ordering::Release);
            let _ = crate::drivers::att::begin(&mut conn, h);
        }
    }

    // Restart a handshake that died.
    //
    // Discovery can fall back to Idle without ever reaching Ready -- an MTU or
    // service request the peer refuses ends the sequence by design, and so does a
    // begin() that runs before the handle is published. Nothing restarted it: the
    // link stayed up, `att_step` sat at 0, `att_mtu` stayed at its default 23, and
    // the keyboard was connected but silent. That is the reported fault exactly.
    //
    // A link that exists and has not subscribed is not a finished state, so it is
    // retried on a slow timer: slow enough not to flood a peer that keeps refusing,
    // fast enough that a lost handshake costs a second rather than a minute.
    if let Some(h) = handle() {
        if secure && !crate::drivers::att::is_ready() && crate::drivers::att::step_number() == 0 {
            let now = now_ms();
            if now >= ATT_RETRY_AT.load(Ordering::Acquire) {
                ATT_RETRY_AT.store(now.saturating_add(ATT_RETRY_MS), Ordering::Release);
                ATT_RESTARTS.fetch_add(1, Ordering::Relaxed);
                let _ = crate::drivers::att::begin(&mut conn, h);
            }
        }
    }
    if let Some(h) = handle() {
        crate::drivers::att::service(&mut conn, h);
    }

    // A create that never completes would otherwise pin the machine in
    // `Connecting` for the rest of the boot: the watch gate below refuses to act
    // from there and `issue_connect` refuses a second command, so nothing would
    // ever move again. The create is issued with a 4 s supervision timeout, so a
    // completion this late was lost rather than still coming.
    if *STEP.lock() == Step::Connecting {
        let now = now_ms();
        if handle().is_some() {
            // The link came up and only the step behind it did not follow. That
            // happens whenever Connection Complete arrives after the create's
            // own command reply, which is the usual ordering. Repairing it here
            // keeps this branch from mistaking a live link for a lost event.
            *STEP.lock() = Step::Connected;
        } else {
            let since = CONNECT_SINCE_MS.load(Ordering::Acquire);
            if since != 0 && now.wrapping_sub(since) > CONNECT_LOST_MS {
                CREATE_FAILS.fetch_add(1, Ordering::Relaxed);
                CREATE_LOST.fetch_add(1, Ordering::Relaxed);
                *STEP.lock() = if WATCH_ON.load(Ordering::Acquire) {
                    NEXT_ATTEMPT_MS.store(now.saturating_add(retry_gap(now)), Ordering::Release);
                    Step::WatchWait
                } else {
                    Step::Idle
                };
                // The old attempt may still be running in the controller, which
                // is why `issue_connect` would have been rejected with 0x0B. Say
                // so rather than leaving the next attempt to look like a fresh
                // fault.
                esp_println::println!(
                    "[ble] no Connection Complete {} ms after the create; dropping the attempt",
                    CONNECT_LOST_MS
                );
            }
        }
    }

    // A watch that has found its device stops scanning and connects. Done after
    // the drain so the last reports of this pass are already accounted for.
    //
    // The gate here used to be `STEP == Scanning`, which quietly discarded most
    // matches. Attempts are one second long and each one begins by issuing
    // SetScanParams, so the machine spends a good part of every attempt in
    // `ScanParamsPending` and `ScanEnablePending` rather than in `Scanning`. An
    // advertising report that matched during that round trip set `TARGET`, the
    // block below never ran because the step was not `Scanning`, and the next
    // attempt cleared `TARGET` at `begin_watch_attempt` -- so the match was
    // thrown away and the keyboard stayed unfound. Ten attempts, ten discards,
    // and the ten-second boot window reported that no keyboard was present while
    // its own counters had just seen the match. What matters is whether a target
    // is known and a link is not up, not which scan phase we happen to be in.
    //
    // It must not, however, act while a connection attempt already owns the
    // controller. A match that arrives mid-attempt used to arm a second create,
    // which the controller refused with 0x0B and which left the machine's state
    // describing an attempt that had never been issued.
    let step_now = *STEP.lock();
    if WATCH_ON.load(Ordering::Acquire)
        && handle().is_none()
        && step_now != Step::Connecting
        && step_now != Step::ConnectPending
        && step_now != Step::Connected
    {
        let target = *TARGET.lock();
        if let Some(addr) = target {
            // Consume the match: one connect per sighting, so a link that fails
            // to establish does not re-issue the command on every poll.
            *TARGET.lock() = None;
            WATCH_CONNECTS.fetch_add(1, Ordering::Relaxed);
            *PEER.lock() = Some((addr, 0));
            // The disable goes out on the connector already held -- calling
            // `stop_scan` here would take it from the mutex a second time and get
            // None, which is the same double-take that stopped the first connect
            // from ever being written.
            if send(&mut conn, LeSetScanEnable::new(false, false)).is_ok() {
                *STEP.lock() = Step::ConnectPending;
            }
            put_connector(conn);
            return consumed;
        }
    }

    if WATCH_ON.load(Ordering::Acquire) && *STEP.lock() == Step::Scanning {

        // The attempt's window is over and nothing matched. Nothing used to end
        // it, so the first watch after boot scanned until a keyboard appeared --
        // for hours on a bench where it never did -- and every one of those
        // seconds came out of the Wi-Fi radio's airtime. Ending it here is the
        // other half of the fix; the shorter window above only reduces the cost
        // of a bug that never stopped scanning at all.
        let now = now_ms();
        if now >= NEXT_ATTEMPT_MS.load(Ordering::Acquire) {
            if send(&mut conn, LeSetScanEnable::new(false, false)).is_ok() {
                SCANNING.store(false, Ordering::Release);
                *STEP.lock() = Step::WatchWait;
                // Inside the boot window this is zero, so the next attempt begins
                // on the following poll and the window is spent scanning.
                NEXT_ATTEMPT_MS.store(now.saturating_add(retry_gap(now)), Ordering::Release);
            }
        }
    }

    put_connector(conn);
    consumed
}

/// L2CAP LE signalling channel (Core 5.x Vol 3 Part A, section 4).
const CID_LE_SIGNALLING: u16 = 0x0005;
const SIG_COMMAND_REJECT: u8 = 0x01;
const SIG_CONN_PARAM_UPDATE_REQ: u8 = 0x12;
const SIG_CONN_PARAM_UPDATE_RSP: u8 = 0x13;

/// Connection Parameter Update Requests received, and how many were accepted.
static CONN_PARAM_REQS: AtomicU32 = AtomicU32::new(0);
static CONN_PARAM_ACCEPTED: AtomicU32 = AtomicU32::new(0);
/// Signalling commands answered with Command Reject.
static SIG_REJECTS: AtomicU32 = AtomicU32::new(0);

/// Writes one L2CAP basic-frame on `cid`, on a connector the caller holds.
fn send_l2cap(conn: &mut BleConnector<'static>, handle: u16, cid: u16, payload: &[u8]) -> KResult<()> {
    let mut frame = [0u8; 32];
    let n = payload.len();
    if n + 4 > frame.len() {
        return Err(KError::InvalidArgument);
    }
    frame[0..2].copy_from_slice(&(n as u16).to_le_bytes());
    frame[2..4].copy_from_slice(&cid.to_le_bytes());
    frame[4..4 + n].copy_from_slice(payload);
    let pkt = bt_hci::data::AclPacket::new(
        ConnHandle::new(handle),
        bt_hci::data::AclPacketBoundary::FirstFlushable,
        bt_hci::data::AclBroadcastFlag::PointToPoint,
        &frame[..4 + n],
    );
    WithIndicator::new(&pkt)
        .write_hci(&mut *conn)
        .map_err(|_| KError::IoError)
}

/// Answers a command on the LE signalling channel. Returns false if `data` is
/// not an LE signalling frame.
///
/// This is the keyboard delay. A peripheral may ask the central to change the
/// connection timing with a Connection Parameter Update Request, and the central
/// must answer it. The K06 sends one about a second after connecting and then
/// withholds every input report until the request is resolved. This driver used
/// to count the frame in `ACL_OTHER` and drop it, so the keyboard waited out its
/// own timeouts -- silence from 5.75 s to 45.8 s, five more requests one second
/// apart, first keystroke at 50.9 s -- while the operator typed into nothing
/// (trace of 2026-12-13). The answer is accept-and-apply: the response on this
/// channel, then LE Connection Update, because the central owns the timing.
/// Anything else we do not implement gets a Command Reject rather than silence,
/// since an unanswered signalling request stalls the peer the same way.
fn handle_signalling(conn: &mut BleConnector<'static>, handle: u16, data: &[u8]) -> bool {
    if data.len() < 8 {
        return false;
    }
    let len = u16::from_le_bytes([data[0], data[1]]) as usize;
    let cid = u16::from_le_bytes([data[2], data[3]]);
    if cid != CID_LE_SIGNALLING || data.len() < 4 + len || len < 4 {
        return false;
    }
    let sig = &data[4..4 + len];
    let code = sig[0];
    let id = sig[1];
    let dlen = u16::from_le_bytes([sig[2], sig[3]]) as usize;

    if code == SIG_CONN_PARAM_UPDATE_REQ && dlen == 8 && sig.len() >= 12 {
        CONN_PARAM_REQS.fetch_add(1, Ordering::Relaxed);
        let rd = |i: usize| u16::from_le_bytes([sig[i], sig[i + 1]]);
        let (min, max, lat, to) = (rd(4), rd(6), rd(8), rd(10));
        // Core Vol 4 Part E 7.8.18 ranges, and the rule that the supervision
        // timeout exceed (1 + latency) * interval_max * 2:
        // to * 10 ms > (1 + lat) * max * 1.25 ms * 2  <=>  4 * to > (1 + lat) * max.
        let ok = (6..=3200).contains(&min)
            && (6..=3200).contains(&max)
            && min <= max
            && lat <= 499
            && (10..=3200).contains(&to)
            && 4 * (to as u32) > (1 + lat as u32) * (max as u32);
        let result: u16 = if ok { 0x0000 } else { 0x0001 };
        let rsp = [
            SIG_CONN_PARAM_UPDATE_RSP, id, 2, 0,
            result as u8, (result >> 8) as u8,
        ];
        let sent = send_l2cap(conn, handle, CID_LE_SIGNALLING, &rsp).is_ok();
        let applied = ok
            && send(
                conn,
                bt_hci::cmd::le::LeConnUpdate::new(
                    ConnHandle::new(handle),
                    Duration::<1_250>::from_u16(min),
                    Duration::<1_250>::from_u16(max),
                    lat,
                    Duration::<10_000>::from_u16(to),
                    Duration::<625>::from_u16(0),
                    Duration::<625>::from_u16(0),
                ),
            )
            .is_ok();
        if ok && applied {
            CONN_PARAM_ACCEPTED.fetch_add(1, Ordering::Relaxed);
        }
        esp_println::println!(
            "[ble] conn param update req id={} interval {}..{} x1.25ms latency {} timeout {}0 ms -> {} (rsp {}, update {})",
            id, min, max, lat, to,
            if ok { "accepted" } else { "rejected" },
            if sent { "sent" } else { "FAILED" },
            if !ok { "n/a" } else if applied { "issued" } else { "FAILED" }
        );
        return true;
    }

    // Responses and indications need no answer. Everything else is a request we
    // do not implement: reject it, reason 0x0000 "command not understood".
    let no_answer = matches!(code, 0x01 | 0x07 | 0x13 | 0x15 | 0x16 | 0x18 | 0x1A);
    if !no_answer {
        SIG_REJECTS.fetch_add(1, Ordering::Relaxed);
        let rej = [SIG_COMMAND_REJECT, id, 2, 0, 0x00, 0x00];
        let _ = send_l2cap(conn, handle, CID_LE_SIGNALLING, &rej);
        esp_println::println!("[ble] signalling code 0x{:02x} id={} rejected", code, id);
    }
    true
}

/// Records what an event says. Advertising reports are counted and the most
/// recent address kept; everything else is counted and otherwise ignored, which
/// is honest about how little of the event set this layer understands.
fn note_event(ev: &bt_hci::event::Event<'_>) {
    use bt_hci::event::le::LeEvent;
    use bt_hci::event::Event;

    match ev {
        Event::Le(LeEvent::LeAdvertisingReport(reports)) => {
            for r in reports.reports.iter() {
                // The iterator yields a Result per report, because each one is
                // length-prefixed and a truncated tail is possible. A report that
                // will not parse is skipped rather than aborting the batch: one
                // malformed entry should not cost the well-formed ones.
                if let Ok(rep) = r {
                    REPORTS.fetch_add(1, Ordering::Relaxed);
                    let addr: BdAddr = rep.addr;
                    let mut a = [0u8; 6];
                    let raw = addr.raw();
                    let n = core::cmp::min(raw.len(), 6);
                    a[..n].copy_from_slice(&raw[..n]);
                    *LAST_ADDR.lock() = Some((a, rep.rssi));
                    note_peer(a, rep.rssi, rep.data);
                    // A matching advertisement during a watch becomes the
                    // connection target, so the scan can be stopped as soon as
                    // the right device is seen rather than running its term.
                    if WATCH_ON.load(Ordering::Acquire) {
                        // The stored keyboard, by address: the only way to
                        // recognise it in reconnect mode, where it carries no
                        // name. Only connectable PDUs, since a connect to a
                        // scan response or non-connectable advert would fail.
                        let connectable = matches!(
                            rep.event_kind,
                            bt_hci::param::LeAdvEventKind::AdvInd
                                | bt_hci::param::LeAdvEventKind::AdvDirectInd
                        );
                        if connectable && *KNOWN_KBD.lock() == Some(a) {
                            let n = KNOWN_HITS.fetch_add(1, Ordering::Relaxed);
                            if n == 0 {
                                esp_println::println!(
                                    "[ble] known keyboard advertising at uptime {} ms ({:?}, {} dBm)",
                                    now_ms(), rep.event_kind, rep.rssi
                                );
                            }
                            if TARGET.lock().is_none() {
                                *TARGET.lock() = Some(a);
                            }
                        }
                        if let Some(nm) = adv_name(rep.data) {
                            NAME_HITS.fetch_add(1, Ordering::Relaxed);
                            if name_matches(nm) {
                                MATCH_HITS.fetch_add(1, Ordering::Relaxed);
                                if TARGET.lock().is_none() {
                                    *TARGET.lock() = Some(a);
                                }
                            }
                        }
                    }
                } else {
                    EVENTS_OTHER.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        Event::Le(LeEvent::LeConnectionComplete(cc)) => {
            if cc.status == bt_hci::param::Status::SUCCESS {
                *HANDLE.lock() = Some(cc.handle.into_inner());
                // Discovery begins here rather than from the caller: the link is
                // only usable for ATT once this event has arrived, and starting
                // it anywhere else would race the handle's existence.
                PENDING_ATT_BEGIN.store(true, Ordering::Release);
                PENDING_SMP_BEGIN.store(true, Ordering::Release);
                LINK_UP_MS.store(now_ms(), Ordering::Release);
                PEER_KIND.store(cc.peer_addr_kind.into_inner() as u32, Ordering::Release);
                crate::drivers::smp::reset();
                // The peer address the controller reports is authoritative: it is
                // what the link is actually bound to, which for a random address
                // need not be byte-identical to what the scan saw if the device
                // rotated it between report and connect.
                let mut a = [0u8; 6];
                let n = core::cmp::min(cc.peer_addr.raw().len(), 6);
                a[..n].copy_from_slice(&cc.peer_addr.raw()[..n]);
                *PEER.lock() = Some((a, 0));
            } else {
                // A create that ended without a link. The step has to leave
                // `Connecting`, or the machine believes an attempt is still in
                // flight: it refuses the next one and never retries, which is
                // how one refused connection became a keyboard that stayed gone
                // until the watch was reset. The retry is paced by the same gap
                // a scan uses, so a peer that keeps saying no is not hammered
                // once a poll.
                let n = CREATE_FAILS.fetch_add(1, Ordering::Relaxed);
                EVENTS_OTHER.fetch_add(1, Ordering::Relaxed);
                let now = now_ms();
                *STEP.lock() = if WATCH_ON.load(Ordering::Acquire) {
                    NEXT_ATTEMPT_MS.store(now.saturating_add(retry_gap(now)), Ordering::Release);
                    Step::WatchWait
                } else {
                    Step::Idle
                };
                // Entry 55 watched a keyboard refuse every create for a minute
                // while its links dropped with 0x3E; one line per attempt there
                // would have been a hundred. The first few are worth seeing.
                if n < 5 {
                    esp_println::println!(
                        "[ble] connection attempt failed (status {:?}); retrying",
                        cc.status
                    );
                }
            }
        }
        Event::DisconnectionComplete(dc) => {
            DISCONNECTS.fetch_add(1, Ordering::Relaxed);
            LAST_DISC_REASON.store(dc.reason.into_inner() as u32, Ordering::Relaxed);
            KNOWN_CHECKED_FOR_LINK.store(false, Ordering::Release);
            *HANDLE.lock() = None;
            crate::drivers::att::reset();
            crate::drivers::smp::reset();
            PENDING_SMP_BEGIN.store(false, Ordering::Release);
            if dc.status == bt_hci::param::Status::SUCCESS {
                // The keyboard went away or was hung up. Hand back to the watch,
                // which will resume scanning after its retry interval; if nothing
                // is watching, stop cleanly instead of pretending to be connected.
                if WATCH_ON.load(Ordering::Acquire) {
                    let now = now_ms();
                    *STEP.lock() = Step::WatchWait;
                    NEXT_ATTEMPT_MS.store(now.saturating_add(retry_gap(now)), Ordering::Release);
                } else {
                    *STEP.lock() = Step::Idle;
                }
            } else {
                EVENTS_OTHER.fetch_add(1, Ordering::Relaxed);
            }
        }
        Event::EncryptionChangeV1(ec) => {
            ENC_CHANGES.fetch_add(1, Ordering::Relaxed);
            LAST_ENC_STATUS.store(ec.status.into_inner() as u32, Ordering::Relaxed);
            let ok = ec.status == bt_hci::param::Status::SUCCESS && ec.enabled;
            crate::drivers::smp::note_encryption_change(ok, ec.status.into_inner());
        }
        Event::CommandStatus(cs)
            if cs.cmd_opcode.to_raw()
                == <bt_hci::cmd::le::LeCreateConn as Cmd>::OPCODE.to_raw() =>
        {
            // The authoritative answer to the create this driver just wrote.
            //
            // A second LE Create Connection issued while the first is still
            // outstanding comes back as 0x0B, Connection Already Exists. That is
            // not a failure of the new request -- it is the controller saying an
            // attempt is already running -- so the state stays at `Connecting`
            // and the completion that matters is still the older one's. Counting
            // it as a failure here is what turned a duplicate create into a
            // machine with no attempt on record.
            if cs.status == bt_hci::param::Status::SUCCESS {
                // Accepted; the completion follows as its own event.
            } else if cs.status == bt_hci::param::Status::CONN_ALREADY_EXISTS {
                CREATE_BUSY.fetch_add(1, Ordering::Relaxed);
                let mut step = STEP.lock();
                if *step == Step::ConnectPending || *step == Step::Connecting {
                    *step = Step::Connecting;
                }
            } else {
                let n = CREATE_FAILS.fetch_add(1, Ordering::Relaxed);
                EVENTS_OTHER.fetch_add(1, Ordering::Relaxed);
                let now = now_ms();
                *STEP.lock() = if WATCH_ON.load(Ordering::Acquire) {
                    NEXT_ATTEMPT_MS.store(now.saturating_add(retry_gap(now)), Ordering::Release);
                    Step::WatchWait
                } else {
                    Step::Idle
                };
                if n < 5 {
                    esp_println::println!(
                        "[ble] controller refused the create (status {:?}); retrying",
                        cs.status
                    );
                }
            }
        }
        Event::CommandComplete(cc)
            if cc.cmd_opcode.to_raw()
                == <bt_hci::cmd::info::ReadBdAddr as Cmd>::OPCODE.to_raw() =>
        {
            let r = cc.return_param_bytes.as_ref();
            if cc.status == bt_hci::param::Status::SUCCESS && r.len() >= 6 {
                let mut a = [0u8; 6];
                a.copy_from_slice(&r[..6]);
                crate::drivers::smp::set_own_addr(a);
            } else {
                esp_println::println!("[ble] Read BD_ADDR failed ({:?})", cc.status);
            }
        }
        _ => {
            EVENTS_OTHER.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn take_connector() -> Option<BleConnector<'static>> {
    crate::drivers::ble::take_connector()
}

fn put_connector(c: BleConnector<'static>) {
    crate::drivers::ble::put_connector(c);
}

/// True when the controller has queued HCI data waiting to be read.
///
/// Exposed as a diagnostic because the first scan attempt returned `WouldBlock`
/// and there are two very different reasons that could be: the controller never
/// answered, or it answered and this driver fails to see it. Reporting the raw
/// availability separates them without guessing.
pub fn hci_data_pending() -> bool {
    esp_wifi::ble::have_hci_read_data()
}

/// Reads and discards everything queued, returning how many packets were there.
///
/// Used to prove the read path works at all: advertising commands each produce a
/// Command Complete, and if `ble advertise` leaves packets pending then the
/// controller does emit events and only the scan path is at fault.
pub fn drain_all() -> usize {
    let mut conn = match take_connector() {
        Some(c) => c,
        None => return 0,
    };
    let mut n = 0usize;
    let mut buf = [0u8; HCI_BUF];
    while esp_wifi::ble::have_hci_read_data() && n < 64 {
        match ControllerToHostPacket::read_hci(&mut conn, &mut buf) {
            Ok(_) => n += 1,
            Err(_) => break,
        }
    }
    put_connector(conn);
    n
}

/// Connection handle once established, and the peer it belongs to.
///
/// Eight-bit address and int8 RSSI, matching what an advertising report carries,
/// so a caller can scan, pick a report and connect to it without re-encoding.
static HANDLE: Mutex<Option<u16>> = Mutex::new(None);
static PEER: Mutex<Option<([u8; 6], u8)>> = Mutex::new(None);

/// Set when a connection completes, so ATT discovery starts on a poll where the
/// link exists rather than inside the event handler.
static PENDING_ATT_BEGIN: AtomicBool = AtomicBool::new(false);

/// When the next handshake restart may be attempted, and how many have happened.
const ATT_RETRY_MS: u32 = 1_000;
static ATT_RETRY_AT: AtomicU32 = AtomicU32::new(0);

/// Read-path accounting for the boot-delay diagnosis.
static HCI_READS: AtomicU32 = AtomicU32::new(0);
static HCI_EMPTY: AtomicU32 = AtomicU32::new(0);
static NO_CONNECTOR: AtomicU32 = AtomicU32::new(0);

/// Security first, then ATT (DEV-010): set when a link comes up, consumed when
/// `smp::begin` runs. ATT discovery waits for `smp::settled`.
static PENDING_SMP_BEGIN: AtomicBool = AtomicBool::new(false);
/// Read BD_ADDR sent; its reply gives SMP the initiator address for c1.
static BDADDR_ASKED: AtomicBool = AtomicBool::new(false);
/// Uptime at the last LE Connection Complete, for the BD_ADDR give-up.
static LINK_UP_MS: AtomicU32 = AtomicU32::new(0);
/// Peer address type from LE Connection Complete (1 random, 0 public).
static PEER_KIND: AtomicU32 = AtomicU32::new(1);
static ATT_RESTARTS: AtomicU32 = AtomicU32::new(0);

/// Connection attempts that ended without a link, and creates whose
/// Connection Complete never came.
///
/// Kept apart because the remedies differ: a refusal means the controller or the
/// peer said no and the attempt genuinely ended, while a missing completion
/// means this driver lost the event and had to time the attempt out. The
/// controller answers a second LE Create Connection with 0x0B, Connection
/// Already Exists, whenever a first one is still outstanding, so this count is
/// also the place to look if that reason ever appears again.
static CREATE_FAILS: AtomicU32 = AtomicU32::new(0);
static CREATE_LOST: AtomicU32 = AtomicU32::new(0);
/// Creates the controller refused with 0x0B because an earlier one is still
/// outstanding. Not a failure: it is the controller telling this driver that an
/// attempt of its own is already running.
static CREATE_BUSY: AtomicU32 = AtomicU32::new(0);
/// Scans that had to be stopped because the state machine had already left
/// `Scanning` while the flag still said the radio was on the air.
static SCAN_RECONCILES: AtomicU32 = AtomicU32::new(0);

/// Uptime at which the outstanding create was issued.
static CONNECT_SINCE_MS: AtomicU32 = AtomicU32::new(0);

/// How long a create may stay outstanding before its completion is presumed
/// lost.
///
/// `issue_connect` asks for a 4 s supervision timeout, so a real attempt has
/// long finished by then; the controller's own establish window is not stated in
/// the vendored headers beyond `CONFIG_BLE_ESTABLISH_LINK_CONNECTION_TIMEOUT`,
/// whose unit they do not give, so this is deliberately generous. It is a last
/// resort for a dropped event rather than the normal end of an attempt: a real
/// one ends with a Connection Complete, and if a create is ever refused with
/// 0x0B because the older one is genuinely still running, `note_event` keeps the
/// state at `Connecting` instead of treating it as a fresh failure.
const CONNECT_LOST_MS: u32 = 12_000;

/// How many times the handshake has been restarted. Diagnostics only.
pub fn att_restarts() -> u32 {
    ATT_RESTARTS.load(Ordering::Relaxed)
}
/// ACL packets handed to ATT, and ACL packets that were not ATT.
///
/// These two are the difference between a transport fault and everything
/// downstream of it. If `acl_to_att` stays at zero while the link is up, no
/// inbound traffic is reaching the ATT layer at all and no amount of work on
/// notification decoding can matter.
static ACL_TO_ATT: AtomicU32 = AtomicU32::new(0);
static ACL_OTHER: AtomicU32 = AtomicU32::new(0);
static ACL_TO_SMP: AtomicU32 = AtomicU32::new(0);

/// Link teardowns, and the reason byte the controller gave for the last one.
///
/// A keyboard that links, completes discovery, and then vanishes is
/// indistinguishable from one that never sent anything unless the reason is
/// kept. `0x05` is authentication failure and `0x06` is PIN or key missing,
/// which is exactly what a peer holding a bond this host does not share would
/// produce -- so this counter is what will confirm or kill that hypothesis.
static DISCONNECTS: AtomicU32 = AtomicU32::new(0);
static LAST_DISC_REASON: AtomicU32 = AtomicU32::new(0);

/// Encryption Change events, and the last status one carried.
///
/// Nothing in this driver asks for encryption today. A non-zero count here
/// would mean the peer is requesting it, which changes the diagnosis from "no
/// security layer was needed" to "one is being asked for and ignored".
static ENC_CHANGES: AtomicU32 = AtomicU32::new(0);
static LAST_ENC_STATUS: AtomicU32 = AtomicU32::new(0);

/// Up to this many distinct advertisers are remembered, with the name from
/// their advertising data when one is present.
///
/// A list rather than only the most recent report, because the whole point is to
/// pick one device out of a crowd: a keyboard is identified by what it calls
/// itself, and a single "last seen" is whatever advertised most recently.
const SEEN_MAX: usize = 8;

struct Seen {
    addr: [u8; 6],
    rssi: i8,
    name: [u8; 20],
    name_len: usize,
}

static SEEN: Mutex<[Option<Seen>; SEEN_MAX]> = Mutex::new([const { None }; SEEN_MAX]);
static SEEN_COUNT: AtomicU32 = AtomicU32::new(0);

/// Automatic reconnection.
///
/// Driven by name, not address, because the K06's address rotates: it was
/// `D1:13:38:F6:3A:FF` before a reboot and `D1:12:38:F6:3A:FF` after, five of
/// six octets unchanged. A watch that matched on address would fail every time
/// the keyboard re-advertised, and watching by name is also what makes this
/// survive a reflash without anyone touching the keyboard.
///
/// The state machine is the same one manual use drives; the watch only decides
/// when to start a scan and when to give up and wait. That matters because it
/// means the automatic path exercises the code the manual path exercises, rather
/// than being a second implementation that can rot.
static WATCH_NAME: Mutex<[u8; 20]> = Mutex::new([0u8; 20]);
static WATCH_NAME_LEN: AtomicU32 = AtomicU32::new(0);
static WATCH_ON: AtomicBool = AtomicBool::new(false);
/// A device whose advertised name matched, waiting to be connected to.
static TARGET: Mutex<Option<[u8; 6]>> = Mutex::new(None);
/// When the next scan attempt may begin, in uptime milliseconds.
static NEXT_ATTEMPT_MS: AtomicU32 = AtomicU32::new(0);
static WATCH_SCANS: AtomicU32 = AtomicU32::new(0);
static WATCH_CONNECTS: AtomicU32 = AtomicU32::new(0);

/// The keyboard this watch last subscribed to, persisted in the settings sector.
///
/// Matching by name alone cannot reconnect after a watch reset: the K06 then
/// advertises in reconnect mode, connectable but with a one-byte payload and no
/// name in either the advert or the scan response, so `name_matches` never
/// succeeds and the keyboard sits advertising beside a watch that ignores it.
/// Measured on 2026-12-13: advertising from 6.5 s after reset at -46 to -52 dBm,
/// and still unconnected 125 s later. The address it advertises then is the
/// address of the last link, so the watch remembers that address and connects to
/// it on sight. Name matching remains for a first pairing or a re-pair, after
/// which the new address replaces the stored one.
static KNOWN_KBD: Mutex<Option<[u8; 6]>> = Mutex::new(None);
static KNOWN_LOADED: AtomicBool = AtomicBool::new(false);
/// Adverts accepted because their address was the stored keyboard's.
static KNOWN_HITS: AtomicU32 = AtomicU32::new(0);
/// Set once the current link's address has been checked against the store.
static KNOWN_CHECKED_FOR_LINK: AtomicBool = AtomicBool::new(false);

/// Set by `request_forget`, consumed by `service_forget` at the top of `poll`.
///
/// The ioctl cannot do the work itself: forgetting a bond means erasing and
/// rewriting the settings sector, which must not happen under a kernel Mutex and
/// has no business blocking a userland syscall for the 45 to 50 ms a write
/// takes. This flag hands the job to the net task, the same context that already
/// performs the bond and address writes.
static FORGET_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Asks the net task to forget the bond and the remembered keyboard address.
pub fn request_forget() {
    FORGET_REQUESTED.store(true, Ordering::Release);
}

/// Forgets the bond and the remembered keyboard address, then drops the link.
///
/// Both records go, not just the bond, and that is deliberate. Keeping the
/// address would leave the watch matching the keyboard on sight and re-pairing
/// the moment the link came back, so `ble forget` would read as "pair again"
/// rather than "stop using this keyboard". Clearing it returns the watch to the
/// state it was in before any pairing: the name watch is untouched, so a
/// keyboard put into pairing mode is still found by name, and a keyboard that is
/// not advertises nameless in reconnect mode and is correctly ignored.
///
/// Runs with no lock and no connector held; it takes the connector itself for the
/// disconnect. Called from `poll` before the connector is taken.
fn service_forget() {
    if !FORGET_REQUESTED.swap(false, Ordering::AcqRel) {
        return;
    }
    let bond = crate::drivers::smp::forget_bond();
    let addr = crate::drivers::settings::set(
        crate::drivers::settings::tag::BLE_KEYBOARD,
        &[],
    );
    *KNOWN_KBD.lock() = None;
    *TARGET.lock() = None;
    *PEER.lock() = None;
    esp_println::println!(
        "[ble] forget: bond {}, remembered address {}; dropping the link if one is up",
        match bond {
            Ok(()) => "erased",
            Err(_) => "FAILED to erase",
        },
        match addr {
            Ok(()) => "erased",
            Err(_) => "FAILED to erase",
        }
    );
    // After the erase, so a disconnect cannot race a re-store of the address.
    // The Disconnection Complete clears the handle and hands the watch back to
    // its paced scan; with no stored address it will match only by name.
    if handle().is_some() {
        let _ = disconnect();
    }
}

fn load_known_keyboard() {
    if KNOWN_LOADED.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut v = [0u8; 7];
    match crate::drivers::settings::get(crate::drivers::settings::tag::BLE_KEYBOARD, &mut v) {
        Some(7) => {
            let mut a = [0u8; 6];
            a.copy_from_slice(&v[1..7]);
            *KNOWN_KBD.lock() = Some(a);
            esp_println::println!(
                "[ble] known keyboard {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} (from settings)",
                a[5], a[4], a[3], a[2], a[1], a[0]
            );
        }
        _ => esp_println::println!("[ble] no known keyboard in settings; matching by name only"),
    }
}

/// Records the subscribed peer as the known keyboard if it is not already.
/// Called from `poll` with no lock and no connector held, because it may erase
/// and write flash (API-001).
fn remember_subscribed_keyboard() {
    if KNOWN_CHECKED_FOR_LINK.load(Ordering::Acquire) {
        return;
    }
    if handle().is_none() || !crate::drivers::att::is_ready() {
        return;
    }
    KNOWN_CHECKED_FOR_LINK.store(true, Ordering::Release);
    let addr = match *PEER.lock() {
        Some((a, _)) => a,
        None => return,
    };
    if *KNOWN_KBD.lock() == Some(addr) {
        return;
    }
    // Address type 0x01, random: the K06 uses a random static address and
    // `issue_connect` connects with AddrKind::RANDOM.
    let mut v = [0u8; 7];
    v[0] = 0x01;
    v[1..7].copy_from_slice(&addr);
    let t0 = now_ms();
    match crate::drivers::settings::set(crate::drivers::settings::tag::BLE_KEYBOARD, &v) {
        Ok(()) => {
            *KNOWN_KBD.lock() = Some(addr);
            esp_println::println!(
                "[ble] remembered keyboard {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} in settings ({} ms)",
                addr[5], addr[4], addr[3], addr[2], addr[1], addr[0],
                now_ms().saturating_sub(t0)
            );
        }
        Err(e) => esp_println::println!("[ble] could not store keyboard address: {:?}", e),
    }
}

/// Advertising reports that carried a name at all (AD type 0x08 or 0x09).
///
/// The boot window failed ten times in a row while the operator watched the
/// keyboard sit in pairing mode six feet away, and there was no way to tell
/// "the name never arrived" from "the name arrived and matched badly". Active
/// scanning was added for the first of those; this counts it.
static NAME_HITS: AtomicU32 = AtomicU32::new(0);

/// Reports whose name satisfied `name_matches`. Should equal `WATCH_CONNECTS`
/// for a watch that is working.
static MATCH_HITS: AtomicU32 = AtomicU32::new(0);

/// How long one watch attempt scans, how long it then stays off the air, and
/// the full cycle between scan starts.
///
/// These are airtime figures, not politeness. Wi-Fi and BLE share this chip's
/// antenna, so every microsecond spent scanning is a microsecond the station is
/// not listening for its access point: with the old ten-second window that never
/// ended (nothing expired it), the board dropped 50 to 75 percent of the frames
/// sent to it and answered ICMP in 28 to 272 ms, and a Reticulum client could
/// only establish one link in six, because a lost LINKREQUEST is retried by
/// nobody (core-log entry 79). The budget that fixed that was one second of
/// scanning every sixteen, about six percent of the radio, but it put the gap in
/// the wrong place: a keyboard dropped at the wrong moment waited up to sixteen
/// seconds to be seen again.
///
/// The same budget divided into shorter, more frequent windows cuts that worst
/// case without costing the Wi-Fi station any extra airtime. Three hundred
/// milliseconds every five seconds is six percent of the radio, slightly under
/// the old duty cycle, and still catches a keyboard advertising every 100 ms
/// (two or three adverts plus the active scan response fit inside one window).
/// A dropped keyboard is therefore rediscovered within about five seconds
/// instead of sixteen.
const WATCH_SCAN_MS: u32 = 300;
const WATCH_GAP_MS: u32 = 4_700;
const WATCH_PERIOD_MS: u32 = WATCH_SCAN_MS + WATCH_GAP_MS;

/// The full scan cycle in whole seconds, for reporting.
pub const WATCH_RETRY_SECS: u32 = WATCH_PERIOD_MS / 1000;

// The airtime budget is the reason this pacing exists; a future edit that
// stretches the window without stretching the gap would be visible here.
const _: () = assert!(
    WATCH_SCAN_MS * 100 <= WATCH_PERIOD_MS * 7,
    "watch scan duty cycle must stay at or below 7 percent of the radio"
);

/// Deadline of the dedicated boot window, in `now_ms` terms. Zero means none.
///
/// The retry interval above exists because scanning costs the Wi-Fi radio
/// airtime: the two share one antenna, and a board that scanned continuously
/// dropped 50 to 75 percent of the frames addressed to it. That trade only makes
/// sense while Wi-Fi is actually up.
///
/// At boot it is not. The radio is idle until the net task starts the station, so
/// a scan during that window costs nothing at all. This is the whole point of the
/// window: spend the free airtime looking for the keyboard once, continuously,
/// instead of rationing it into short windows and making the operator wait a
/// cycle for a keyboard that was advertising the entire time.
static BOOT_WINDOW_UNTIL_MS: AtomicU32 = AtomicU32::new(0);

/// How long the caller should wait before the next scan attempt.
///
/// Zero inside the boot window, so an attempt that finds nothing is followed
/// immediately by another and the window is spent scanning rather than waiting.
#[inline]
fn retry_gap(now: u32) -> u32 {
    let until = BOOT_WINDOW_UNTIL_MS.load(Ordering::Acquire);
    if until != 0 && now < until {
        0
    } else {
        WATCH_GAP_MS
    }
}

/// Opens the dedicated pre-Wi-Fi window: scan continuously for `ms`, with no
/// retry gap, and then fall back to the paced interval.
///
/// Called from the net task before the station is started. The caller is
/// responsible for pumping `poll`; this only sets the policy.
pub fn begin_boot_window(ms: u32) {
    let until = now_ms().saturating_add(ms);
    BOOT_WINDOW_UNTIL_MS.store(until, Ordering::Release);
    // Let the first attempt start on the next poll rather than after a retry.
    NEXT_ATTEMPT_MS.store(0, Ordering::Release);
    WATCH_SCANS.store(0, Ordering::Release);
    WATCH_CONNECTS.store(0, Ordering::Release);
}

/// How many scans the watch has started. Exposed so a boot window can be shown to
/// have actually scanned rather than to have merely been configured.
pub fn watch_scans() -> u32 {
    WATCH_SCANS.load(Ordering::Relaxed)
}

/// How many times the watch has decided to connect.
pub fn watch_connects() -> u32 {
    WATCH_CONNECTS.load(Ordering::Relaxed)
}

/// True while the pre-Wi-Fi window is still open.
pub fn in_boot_window() -> bool {
    let until = BOOT_WINDOW_UNTIL_MS.load(Ordering::Acquire);
    until != 0 && now_ms() < until
}

/// When set, `poll` still services the link but starts no new scan.
///
/// Two different things are being protected and they must not be confused.
/// Servicing an existing link -- reading connection events, running the ATT
/// handshake, draining ACL notifications into the key ring -- costs nothing the
/// Wi-Fi station can notice, and not doing it is why a keyboard that had already
/// connected went silent for the length of an association. Starting a *scan* is
/// different: it puts the radio back on the air and that is what took frames away
/// from the station.
///
/// During association the net task therefore polls continuously with scanning
/// suppressed, and lifts the suppression once it is associated.
static SCAN_SUPPRESSED: AtomicBool = AtomicBool::new(false);

pub fn set_scan_suppressed(on: bool) {
    SCAN_SUPPRESSED.store(on, Ordering::Release);
}

/// True while new scans are being held off.
pub fn scan_suppressed() -> bool {
    SCAN_SUPPRESSED.load(Ordering::Acquire)
}

/// Finds the length-type entry for a device name in advertising data.
///
/// AD structures are a length byte, a type byte, then that many bytes minus one
/// of payload. Types 0x08 and 0x09 are shortened and complete local name; a
/// keyboard that is not connectable yet often sends the shortened form.
fn adv_name(data: &[u8]) -> Option<&[u8]> {
    let mut i = 0usize;
    while i < data.len() {
        let len = data[i] as usize;
        if len == 0 || i + 1 + len > data.len() {
            return None;
        }
        let ty = data[i + 1];
        if ty == 0x08 || ty == 0x09 {
            let start = i + 2;
            let end = i + 1 + len;
            if end > start {
                return Some(&data[start..end]);
            }
        }
        i += 1 + len;
    }
    None
}

/// Records or refreshes an advertiser.
fn note_peer(addr: [u8; 6], rssi: i8, data: &[u8]) {
    let mut seen = SEEN.lock();
    let mut free: Option<usize> = None;
    for i in 0..SEEN_MAX {
        match &mut seen[i] {
            Some(s) if s.addr == addr => {
                s.rssi = rssi;
                if let Some(found) = adv_name(data) {
                    let n = core::cmp::min(found.len(), s.name.len());
                    s.name[..n].copy_from_slice(&found[..n]);
                    s.name_len = n;
                }
                return;
            }
            Some(_) => {}
            None => {
                if free.is_none() {
                    free = Some(i);
                }
            }
        }
    }
    let mut name = [0u8; 20];
    let mut name_len = 0usize;
    if let Some(n) = adv_name(data) {
        name_len = core::cmp::min(n.len(), name.len());
        name[..name_len].copy_from_slice(&n[..name_len]);
    }
    // A full list makes room for a device with a name: passing phones and
    // trackers advertise without one and would otherwise hold every slot. The
    // remembered keyboard also reconnects without a name, so it both displaces
    // others and is never displaced.
    let known = *KNOWN_KBD.lock();
    if free.is_none() && (name_len != 0 || known == Some(addr)) {
        let mut slots = [(1u8, 0i8); SEEN_MAX];
        for (slot, s) in slots.iter_mut().zip(seen.iter()) {
            if let Some(s) = s {
                if known != Some(s.addr) {
                    *slot = (s.name_len as u8, s.rssi);
                }
            }
        }
        free = crate::drivers::ble_abi::slot_to_replace(&slots);
    }
    if let Some(i) = free {
        // Print the first handful of distinct names seen after boot, so the boot
        // window can be asked directly whether the keyboard was advertising at
        // all rather than inferred from a match count of zero.
        {
            static NAMES_PRINTED: AtomicU32 = AtomicU32::new(0);
            if name_len != 0 && now_ms() < 15_000 && NAMES_PRINTED.load(Ordering::Relaxed) < 12 {
                NAMES_PRINTED.fetch_add(1, Ordering::Relaxed);
                esp_println::println!(
                    "[scan] name t={}ms {:02X}:{:02X}.. {}",
                    now_ms(), addr[5], addr[4],
                    core::str::from_utf8(&name[..name_len]).unwrap_or("<non-utf8>")
                );
            }
        }
        seen[i] = Some(Seen { addr, rssi, name, name_len });
        SEEN_COUNT.fetch_add(1, Ordering::Relaxed);
    }
}

/// Empties the seen list, so a scan the user asks for shows what is here now.
pub fn clear_seen() {
    *SEEN.lock() = [const { None }; SEEN_MAX];
}

/// Address of the nth remembered advertiser, if present.
///
/// Exists because a six-byte address does not fit the single `usize` an ioctl
/// carries on this 32-bit target. The first version packed the address into that
/// word and the top two octets were silently dropped, so a request for
/// D1:13:38:F6:3A:FF became a connection attempt to FF:FB:F6:38:FF:FB -- an
/// address belonging to nothing. Passing an index avoids the encoding entirely.
pub fn seen_addr(index: usize) -> Option<[u8; 6]> {
    let seen = SEEN.lock();
    seen.get(index).and_then(|s| s.as_ref()).map(|s| s.addr)
}

/// The remembered advertisers as `BLE_SEEN_LIST` records, in slot order.
/// Returns how many were written; each carries its slot, so a caller connects
/// with `BLE_CONNECT_INDEX` to exactly the record it shows.
pub fn seen_records(out: &mut [crate::drivers::ble_abi::SeenRecord]) -> usize {
    use crate::drivers::ble_abi::{SeenRecord, NAME_MAX};
    let seen = SEEN.lock();
    let mut n = 0;
    for (i, s) in seen.iter().enumerate() {
        if n == out.len() {
            break;
        }
        if let Some(p) = s {
            let len = p.name_len.min(NAME_MAX);
            let mut name = [0u8; NAME_MAX];
            name[..len].copy_from_slice(&p.name[..len]);
            out[n] = SeenRecord { slot: i as u8, rssi: p.rssi, addr: p.addr, name_len: len as u8, name };
            n += 1;
        }
    }
    n
}

/// Controller and link state for `BLE_INFO`. Like `status_summary`, every value
/// comes from a counter or a brief Mutex; nothing writes HCI or reads flash, so
/// a program may poll it.
pub fn info() -> crate::drivers::ble_abi::BleInfo {
    use crate::drivers::ble_abi::*;
    let mut i = BleInfo { step: step_number() as u8, last_disconnect: last_disconnect_reason(), ..BleInfo::default() };
    let mut f = 0;
    if crate::drivers::ble::is_enabled() { f |= F_ENABLED; }
    if is_scanning() { f |= F_SCANNING; }
    if is_watching() { f |= F_WATCHING; }
    if let Some(h) = handle() {
        f |= F_LINKED;
        i.handle = h;
        if let Some((a, _)) = peer() { i.peer = a; }
        if crate::drivers::smp::is_encrypted() { f |= F_ENCRYPTED; }
        if crate::drivers::att::is_ready() { f |= F_ATT_READY; }
    }
    if let Some(a) = known_keyboard() {
        f |= F_REMEMBERED;
        i.remembered = a;
    }
    i.flags = f;
    i.seen_count = SEEN.lock().iter().filter(|s| s.is_some()).count() as u8;
    i
}

/// Renders the remembered advertisers, newest slot first, for the console.
pub fn render_seen() -> alloc::string::String {
    let seen = SEEN.lock();
    let mut s = alloc::string::String::new();
    for i in 0..SEEN_MAX {
        if let Some(p) = &seen[i] {
            let a = p.addr;
            let mut line = alloc::format!(
                "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}  {:4} dBm  ",
                a[5], a[4], a[3], a[2], a[1], a[0], p.rssi
            );
            if p.name_len > 0 {
                if let Ok(n) = core::str::from_utf8(&p.name[..p.name_len]) {
                    line.push_str(n);
                }
            }
            line.push('\n');
            s.push_str(&line);
        }
    }
    if s.is_empty() {
        s.push_str("(no advertisers seen)\n");
    }
    s
}

/// 0 idle, 1 params pending, 2 enable pending, 3 scanning, 5 connecting,
/// 6 connected, 8 watching. Four is unused: the disable-pending state is gone,
/// because the scan is over when the disable is written, not when its reply
/// arrives.
pub fn step_number() -> usize {
    match *STEP.lock() {
        Step::Idle => 0,
        Step::ScanParamsPending => 1,
        Step::ScanEnablePending => 2,
        Step::Scanning => 3,
        Step::ConnectPending => 5,
        Step::Connecting => 6,
        Step::Connected => 7,
        Step::WatchWait => 8,
    }
}

/// Connects to a peer found by scanning.
///
/// The address comes from an advertising report, so the caller passes what the
/// scan already saw rather than a value typed in: a K06 reports a random static
/// address, and two pairings of the same keyboard were recorded with different
/// addresses (DB:88:A7:81:DA:44 by the T-Watch and D1:0E:38:F6:3A:FF by the
/// Tang), so hard-coding one would be wrong the next time it is re-paired.
///
/// Scanning stops first. A controller that is scanning while asked to connect
/// either refuses the command or keeps reporting advertisements that the state
/// machine has to interleave with connection events, and neither is useful here.
pub fn connect(addr: [u8; 6]) -> KResult<()> {
    // Refuse before recording the peer. A create is outstanding only until its
    // Connection Complete arrives, and overwriting `PEER` in that window would
    // point the scan-disable acknowledgement in `poll` at a different address
    // than the one the live attempt is using.
    if *STEP.lock() == Step::Connecting {
        return Err(KError::Busy);
    }
    *PEER.lock() = Some((addr, 0));

    // Stop scanning first, and let the state machine issue the connection once
    // the disable has been acknowledged. `poll` does that from `ConnectPending`.
    if SCANNING.load(Ordering::Acquire) || *STEP.lock() == Step::Scanning {
        *STEP.lock() = Step::ConnectPending;
        return stop_scan();
    }

    let mut conn = match take_connector() {
        Some(c) => c,
        None => return Err(KError::NotSupported),
    };
    let r = issue_connect(&mut conn, addr);
    put_connector(conn);
    r
}

/// Writes LE Create Connection on a connector the caller already owns.
///
/// Taking the connector from the mutex inside here was a defect: `connect` calls
/// this after `stop_scan` has returned it, but `poll` calls it while it is still
/// holding one, so `take_connector` returned None and the connection was never
/// issued -- the state fell back to idle and the keyboard saw nothing.
fn issue_connect(conn: &mut BleConnector<'static>, addr: [u8; 6]) -> KResult<()> {
    // One create at a time, enforced here because both callers come through
    // this function: the scan-disable acknowledgement in `poll` and the
    // explicit `connect`. A second LE Create Connection issued while the first
    // is outstanding is refused by the controller with 0x0B, Connection Already
    // Exists, and the rejected command used to leave the machine believing it
    // had started an attempt that never existed.
    if *STEP.lock() == Step::Connecting {
        return Err(KError::Busy);
    }
    let r = send(
        conn,
        LeCreateConn::new(
            Duration::<10_000>::from_u16(0x0060), // 60 ms scan interval
            Duration::<10_000>::from_u16(0x0030), // 30 ms scan window
            false,
            AddrKind::RANDOM, // a K06 reports a random static address
            BdAddr::new(addr),
            AddrKind::PUBLIC,
            Duration::<1_250>::from_u16(24),  // 30 ms min interval
            Duration::<1_250>::from_u16(40),  // 50 ms max interval
            0,                                 // no peripheral latency
            Duration::<10_000>::from_u16(400), // 4 s supervision timeout
            Duration::<625>::from_u16(0),
            Duration::<625>::from_u16(0),
        ),
    );

    if r.is_ok() {
        CONNECT_SINCE_MS.store(now_ms(), Ordering::Release);
        *STEP.lock() = Step::Connecting;
    }
    r
}

/// The connection handle, once a link is up.
pub fn handle() -> Option<u16> {
    *HANDLE.lock()
}

/// The peer this link belongs to, as scanned.
pub fn peer() -> Option<([u8; 6], u8)> {
    *PEER.lock()
}

pub fn disconnect() -> KResult<()> {
    let h = match handle() {
        Some(h) => h,
        None => return Err(KError::NotSupported),
    };
    let mut conn = match take_connector() {
        Some(c) => c,
        None => return Err(KError::NotSupported),
    };
    // Handle 0x0000 terminating a connection is not portable; ask for a
    // deliberate disconnect so the keyboard drops the link and can be reused.
    let cmd = bt_hci::cmd::link_control::Disconnect::new(
        ConnHandle::new(h),
        // No "local host terminated" variant exists in this enum; the remote
        // user-terminated reason is the closest that a keyboard will treat as
        // a deliberate hang-up rather than an error.
        bt_hci::param::DisconnectReason::RemoteUserTerminatedConn,
    );
    let r = send(&mut conn, cmd);
    put_connector(conn);
    if r.is_ok() {
        *HANDLE.lock() = None;
        *STEP.lock() = Step::Idle;
    }
    r
}

/// Starts watching for a device by advertised name.
///
/// Matching is a case-insensitive substring, so "K06" finds
/// "K06 BLE Keyboard" without the caller spelling the whole name. The first
/// attempt begins immediately; later attempts are paced by the scan cycle.
pub fn watch_start(name: &str) -> KResult<()> {
    let b = name.as_bytes();
    let n = core::cmp::min(b.len(), 20);
    {
        let mut w = WATCH_NAME.lock();
        w[..n].copy_from_slice(&b[..n]);
        WATCH_NAME_LEN.store(n as u32, Ordering::Release);
    }
    // Reads flash only; no HCI traffic, so it is safe on the caller's stack.
    load_known_keyboard();
    WATCH_ON.store(true, Ordering::Release);
    NEXT_ATTEMPT_MS.store(0, Ordering::Release);
    WATCH_SCANS.store(0, Ordering::Release);
    WATCH_CONNECTS.store(0, Ordering::Release);
    // The first attempt is not started from here. `NEXT_ATTEMPT_MS` is zero, so
    // the next `poll` begins one, a few milliseconds later at worst.
    //
    // Starting it eagerly was a defect: `watch_start` is reached from the shell's
    // `BLE_WATCH` ioctl, so this ran -- and wrote HCI commands through
    // `start_scan` -- on the caller's stack, outside the net task where the
    // esp-wifi runtime is live. `ble watch K06` did not return, the console went
    // silent, and the board reset (core-log entry 79, the same hazard as D-4).
    Ok(())
}

pub fn watch_stop() -> KResult<()> {
    WATCH_ON.store(false, Ordering::Release);
    *TARGET.lock() = None;
    WATCH_NAME_LEN.store(0, Ordering::Release);
    // Leave any live link up: stopping the watch is not the same as hanging up.
    Ok(())
}

pub fn is_watching() -> bool {
    WATCH_ON.load(Ordering::Acquire)
}

fn now_ms() -> u32 {
    crate::arch::xtensa::timer::uptime_ms() as u32
}

/// True when `name` contains the watch pattern, ignoring ASCII case.
fn name_matches(name: &[u8]) -> bool {
    let len = WATCH_NAME_LEN.load(Ordering::Acquire) as usize;
    if len == 0 || name.len() < len {
        return false;
    }
    let pat = WATCH_NAME.lock();
    let lower = |b: u8| if b.is_ascii_uppercase() { b + 32 } else { b };
    for start in 0..=(name.len() - len) {
        let mut hit = true;
        for i in 0..len {
            if lower(name[start + i]) != lower(pat[i]) {
                hit = false;
                break;
            }
        }
        if hit {
            return true;
        }
    }
    false
}

/// Starts a scan if the watch is on and the machine is free.
fn begin_watch_attempt(now: u32) {
    if !WATCH_ON.load(Ordering::Acquire) {
        return;
    }
    // A live link is serviced regardless; only a new scan is held off.
    if SCAN_SUPPRESSED.load(Ordering::Acquire) {
        return;
    }
    if *STEP.lock() != Step::WatchWait && *STEP.lock() != Step::Idle {
        return;
    }
    if now < NEXT_ATTEMPT_MS.load(Ordering::Acquire) {
        return;
    }
    *TARGET.lock() = None;
    if start_scan().is_ok() {
        WATCH_SCANS.fetch_add(1, Ordering::Relaxed);
        // The scan window is WATCH_SCAN_MS, which with WATCH_GAP_MS keeps the
        // duty cycle inside the airtime budget while Wi-Fi shares the radio.
        // During the boot window the gap is zero, so an attempt that ends
        // restarts immediately and the free airtime is spent scanning.
        NEXT_ATTEMPT_MS.store(now.saturating_add(WATCH_SCAN_MS), Ordering::Release);
    } else {
        NEXT_ATTEMPT_MS.store(now.saturating_add(retry_gap(now)), Ordering::Release);
    }
}

pub fn is_scanning() -> bool {
    SCANNING.load(Ordering::Acquire)
}

pub fn report_count() -> u32 {
    REPORTS.load(Ordering::Relaxed)
}

pub fn other_event_count() -> u32 {
    EVENTS_OTHER.load(Ordering::Relaxed)
}

pub fn acl_to_att_count() -> u32 {
    ACL_TO_ATT.load(Ordering::Relaxed)
}

pub fn acl_other_count() -> u32 {
    ACL_OTHER.load(Ordering::Relaxed)
}

pub fn disconnect_count() -> u32 {
    DISCONNECTS.load(Ordering::Relaxed)
}

pub fn last_disconnect_reason() -> u8 {
    LAST_DISC_REASON.load(Ordering::Relaxed) as u8
}

pub fn encryption_change_count() -> u32 {
    ENC_CHANGES.load(Ordering::Relaxed)
}

pub fn last_encryption_status() -> u8 {
    LAST_ENC_STATUS.load(Ordering::Relaxed) as u8
}

/// Most recent advertising address and RSSI, if any report has arrived.
pub fn last_seen() -> Option<([u8; 6], i8)> {
    *LAST_ADDR.lock()
}

/// The keyboard this watch remembers, if one has been stored.
pub fn known_keyboard() -> Option<[u8; 6]> {
    *KNOWN_KBD.lock()
}

/// A one-glance summary of what the BLE host is doing, for `ble status`.
///
/// The read path used to report advertising state and nothing else, so a watch
/// with a connected, typing keyboard answered `state: inactive` -- the console
/// worked while the status line said it did not. The link comes first because
/// that is the question being asked; advertising and scanning are reported as
/// separate facts rather than collapsed into one misleading state, because this
/// board does all three at different times and often two at once.
///
/// Every value is read from a counter or a brief Mutex, and nothing here writes
/// HCI or touches flash, so it is safe to call from a syscall and from the
/// kernel shell alike.
pub fn status_summary() -> alloc::string::String {
    let step = step_number();
    let step_name = match step {
        0 => "idle",
        1 => "waiting for scan-params ack",
        2 => "waiting for scan-enable ack",
        3 => "scanning",
        5 => "waiting for scan-disable ack",
        6 => "connecting",
        7 => "connected",
        8 => "watching",
        _ => "unknown",
    };
    let mut s = match handle() {
        Some(h) => alloc::format!("state: connected (handle 0x{:04x}, step {} {})\n", h, step, step_name),
        None => alloc::format!("state: no link (step {} {})\n", step, step_name),
    };
    // Everything below the link line is only meaningful with a link. Without
    // one the peer address lingers from the last connection, the CCCD count
    // lingers from the last subscription and the SMP state reads `Idle`, which
    // this used to print as "negotiating" -- three stale facts dressed up as
    // current ones, which is how the old `state: inactive` misled in the first
    // place.
    if handle().is_none() {
        s.push_str("peer: none (no link)\n");
        s.push_str("security: n/a (no link)\n");
    } else {
        match peer() {
            Some((a, _)) => s.push_str(&alloc::format!(
                "peer: {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}\n",
                a[5], a[4], a[3], a[2], a[1], a[0]
            )),
            None => s.push_str("peer: none\n"),
        }
        s.push_str(&alloc::format!(
            "security: {}\n",
            if crate::drivers::smp::is_encrypted() {
                "encrypted"
            } else if crate::drivers::smp::settled() {
                "unencrypted (pairing failed or refused)"
            } else {
                "negotiating"
            }
        ));
    }
    // The CCCD count is per subscription, so it is reported only once a
    // subscription exists. A count left over from the previous link is not
    // evidence that this one is subscribed.
    if crate::drivers::att::is_ready() {
        s.push_str(&alloc::format!(
            "att: ready ({} cccds, {} notifications)\n",
            crate::drivers::att::cccd_count(),
            crate::drivers::att::notification_count()
        ));
    } else {
        s.push_str(&alloc::format!(
            "att: not ready (step {})\n",
            crate::drivers::att::step_number()
        ));
    }
    s.push_str(&alloc::format!(
        "keys: {} taken, {} dropped, {} pending\n",
        crate::drivers::att::keys_taken(),
        crate::drivers::att::key_drops(),
        crate::drivers::att::keys_pending()
    ));
    match known_keyboard() {
        Some(a) => s.push_str(&alloc::format!(
            "keyboard: {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} (remembered)\n",
            a[5], a[4], a[3], a[2], a[1], a[0]
        )),
        None => s.push_str("keyboard: none remembered\n"),
    }
    s.push_str(&alloc::format!(
        "watch: {}, {} scans, {} connects\n",
        if is_watching() { "on" } else { "off" },
        watch_scans(),
        watch_connects()
    ));
    s.push_str(&alloc::format!(
        "advertising: {}, scanning: {}\n",
        if crate::drivers::ble::is_advertising() { "yes" } else { "no" },
        if is_scanning() { "yes" } else { "no" }
    ));
    s
}

/// Human-readable status for the console.
pub fn render() -> alloc::string::String {
    let scanning = is_scanning();
    let last = last_seen();
    let mut s = alloc::format!(
        "ble_central_scanning: {}\nble_adv_reports: {}\nble_events_other: {}\n\
         ble_acl_to_att: {}\nble_acl_other: {}\n\
         ble_disconnects: {}\nble_last_disc_reason: 0x{:02x}\n\
         ble_enc_changes: {}\nble_last_enc_status: 0x{:02x}\n",
        scanning,
        report_count(),
        other_event_count(),
        acl_to_att_count(),
        acl_other_count(),
        disconnect_count(),
        last_disconnect_reason(),
        encryption_change_count(),
        last_encryption_status()
    );
    // The address of the peer we are actually connected to, as the controller
    // reported it in Connection Complete -- not the last advertiser seen, which is
    // a different thing and was mistaken for this one during diagnosis.
    if let Some((a, _r)) = *PEER.lock() {
        s.push_str(&alloc::format!(
            "ble_peer: {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}\n",
            a[5], a[4], a[3], a[2], a[1], a[0]
        ));
    } else {
        s.push_str("ble_peer: none\n");
    }
    if let Some(a) = *KNOWN_KBD.lock() {
        s.push_str(&alloc::format!(
            "ble_known_kbd: {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}\nble_known_hits: {}\n",
            a[5], a[4], a[3], a[2], a[1], a[0],
            KNOWN_HITS.load(Ordering::Relaxed)
        ));
    } else {
        s.push_str("ble_known_kbd: none\n");
    }
    if let Some((a, rssi)) = last {
        s.push_str(&alloc::format!(
            "ble_last_addr: {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}\nble_last_rssi: {} dBm\n",
            a[5], a[4], a[3], a[2], a[1], a[0], rssi
        ));
    } else {
        s.push_str("ble_last_addr: none\n");
    }
    s.push_str(&alloc::format!("ble_acl_to_smp: {}\n", ACL_TO_SMP.load(Ordering::Relaxed)));
    s.push_str(&alloc::format!(
        "ble_create_fails: {}\nble_create_lost: {}\nble_create_busy: {}\nble_scan_reconciles: {}\n",
        CREATE_FAILS.load(Ordering::Relaxed),
        CREATE_LOST.load(Ordering::Relaxed),
        CREATE_BUSY.load(Ordering::Relaxed),
        SCAN_RECONCILES.load(Ordering::Relaxed)
    ));
    s.push_str(&alloc::format!(
        "ble_hci_reads: {}\nble_hci_empty: {}\nble_hci_no_connector: {}\n",
        HCI_READS.load(Ordering::Relaxed),
        HCI_EMPTY.load(Ordering::Relaxed),
        NO_CONNECTOR.load(Ordering::Relaxed)
    ));
    s.push_str(&alloc::format!(
        "ble_watch_scans: {}\nble_name_hits: {}\nble_match_hits: {}\n",
        WATCH_SCANS.load(Ordering::Relaxed),
        NAME_HITS.load(Ordering::Relaxed),
        MATCH_HITS.load(Ordering::Relaxed)
    ));
    s.push_str(&crate::drivers::smp::render());
    s
}
