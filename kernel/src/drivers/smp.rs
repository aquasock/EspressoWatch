//! Security Manager: LE legacy pairing, Just Works, central role, with bonding.
//!
//! ## Why this exists
//!
//! The K06 keyboard, unpaired, withholds every input report for 45 to 47 s
//! after the link comes up, and after a watch reset it refuses to reconnect to
//! a host it is not bonded to (DEV-010, core-log entry 55). A normal HID host
//! -- TinyTang's, BlueZ, a phone -- asks for encryption as soon as the link is
//! up, pairs if it has no key, and only then discovers and subscribes. This
//! host did none of that. This module does the pairing and the encryption; the
//! ATT handshake in `att.rs` waits for it (`settled`).
//!
//! ## What is implemented
//!
//! LE legacy pairing with Just Works (TK = 0, IO capability NoInputNoOutput),
//! because it needs only AES-128, which the `aes` crate already in this tree
//! provides synchronously. Bonding: the responder's LTK, EDIV and Rand are
//! requested, stored in the settings sector (FLS-003), and used on the next
//! connection to the same address with LE Enable Encryption, skipping pairing.
//! LE Secure Connections (P-256 ECDH) is not implemented; a device that insists
//! on it answers the Pairing Request with Pairing Failed, which is logged, and
//! the link then falls back to the unencrypted behaviour it had before.
//!
//! ## Byte order
//!
//! Every value here is kept least-significant byte first, which is how SMP and
//! HCI carry them on the wire. The spec's `e` function is AES-128 on
//! most-significant-first blocks, so `e` reverses on the way in and out.
//! `selftest` checks `c1` and `s1` against the spec's sample data
//! (Core Vol 3 Part H 2.2.3 and 2.2.4) at boot, and pairing is refused if it
//! fails, so a byte-order mistake shows up as a named failure instead of a
//! keyboard that silently rejects the confirm value.

use crate::arch::xtensa::sync::Mutex;
use crate::prelude::*;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use bt_hci::param::ConnHandle;
use bt_hci::transport::WithIndicator;
use bt_hci::WriteHci;
use esp_wifi::ble::controller::BleConnector;

const CID_SMP: u16 = 0x0006;

const PAIRING_REQUEST: u8 = 0x01;
const PAIRING_RESPONSE: u8 = 0x02;
const PAIRING_CONFIRM: u8 = 0x03;
const PAIRING_RANDOM: u8 = 0x04;
const PAIRING_FAILED: u8 = 0x05;
const ENCRYPTION_INFORMATION: u8 = 0x06;
const CENTRAL_IDENTIFICATION: u8 = 0x07;
const SECURITY_REQUEST: u8 = 0x0B;

/// Pairing Failed reasons this side sends.
const ERR_CONFIRM_VALUE_FAILED: u8 = 0x04;
const ERR_UNSPECIFIED: u8 = 0x08;

/// IO capability NoInputNoOutput, no OOB, AuthReq = bonding only (no MITM, no
/// SC, no keypress), 16-octet keys, we distribute nothing, the responder
/// distributes its encryption key (LTK + EDIV + Rand).
const IO_NO_INPUT_NO_OUTPUT: u8 = 0x03;
const AUTH_BONDING: u8 = 0x01;
const KEY_DIST_ENC: u8 = 0x01;

/// Pairing is abandoned after this long without progress. The spec's SMP
/// timeout is 30 s; this is shorter because the fallback -- carry on
/// unencrypted -- is what the keyboard does by itself at about 45 s anyway.
const SMP_TIMEOUT_MS: u32 = 15_000;

/// Settings tag for the bond. Layout, 34 octets: peer address type (1), peer
/// address LSB first (6), key size (1), EDIV (2, LE), Rand (8), LTK (16).
const BOND_LEN: usize = 34;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// No link, or a link that has not been handed to this module yet.
    Idle,
    /// Pairing Request sent.
    WaitResponse,
    /// Our confirm sent; waiting for the responder's.
    WaitConfirm,
    /// Our random sent; waiting for the responder's.
    WaitRandom,
    /// LE Enable Encryption issued with the STK; waiting for Encryption Change.
    WaitStkEncryption,
    /// Encrypted with the STK; waiting for the responder's distributed keys.
    WaitKeys,
    /// LE Enable Encryption issued with a stored LTK.
    WaitLtkEncryption,
    /// Encrypted; ATT may proceed.
    Done,
    /// Pairing or encryption failed or timed out; ATT proceeds unencrypted.
    Failed,
}

struct Ctx {
    state: State,
    handle: u16,
    started_ms: u32,
    peer: [u8; 6],
    peer_type: u8,
    preq: [u8; 7],
    pres: [u8; 7],
    mrand: [u8; 16],
    sconfirm: [u8; 16],
    key_size: u8,
    ltk: [u8; 16],
    have_ltk: bool,
    ediv: u16,
    rand: [u8; 8],
    have_id: bool,
}

static CTX: Mutex<Ctx> = Mutex::new(Ctx {
    state: State::Idle,
    handle: 0,
    started_ms: 0,
    peer: [0; 6],
    peer_type: 0,
    preq: [0; 7],
    pres: [0; 7],
    mrand: [0; 16],
    sconfirm: [0; 16],
    key_size: 16,
    ltk: [0; 16],
    have_ltk: false,
    ediv: 0,
    rand: [0; 8],
    have_id: false,
});

/// This controller's public address, LSB first, from HCI Read BD_ADDR.
static OWN_ADDR: Mutex<Option<[u8; 6]>> = Mutex::new(None);
static SELFTEST_OK: AtomicBool = AtomicBool::new(false);
static SELFTEST_RAN: AtomicBool = AtomicBool::new(false);

/// Encryption Change, recorded by the event handler (which holds no connector)
/// and acted on by `service` (which does). 0 none, 1 enabled, 2 failed.
static ENC_EVENT: AtomicU32 = AtomicU32::new(0);
static ENC_EVENT_STATUS: AtomicU32 = AtomicU32::new(0);

/// Flash work deferred to `persist`, which runs before the connector is taken
/// (settings::set must not run with a kernel Mutex held, and ble_hci keeps
/// flash writes out of the connector-held section). 0 none, 1 save, 2 forget.
static PERSIST: AtomicU32 = AtomicU32::new(0);
static PENDING_BOND: Mutex<Option<Bond>> = Mutex::new(None);

static PAIRINGS: AtomicU32 = AtomicU32::new(0);
static BONDS_SAVED: AtomicU32 = AtomicU32::new(0);
static ENCRYPTIONS: AtomicU32 = AtomicU32::new(0);
static FAILURES: AtomicU32 = AtomicU32::new(0);
static LAST_FAIL_REASON: AtomicU32 = AtomicU32::new(0);

fn now_ms() -> u32 {
    crate::arch::xtensa::timer::uptime_ms() as u32
}

// ---------------------------------------------------------------- crypto ----

/// The spec's `e`: AES-128 of a most-significant-first block. Inputs and
/// output here are least-significant first, so all three are reversed.
fn e(key_le: &[u8; 16], m_le: &[u8; 16]) -> [u8; 16] {
    use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
    let mut k = *key_le;
    k.reverse();
    let mut b = *m_le;
    b.reverse();
    let c = aes::Aes128::new(GenericArray::from_slice(&k));
    let mut blk = GenericArray::clone_from_slice(&b);
    c.encrypt_block(&mut blk);
    let mut out = [0u8; 16];
    out.copy_from_slice(&blk);
    out.reverse();
    out
}

fn xor16(a: &[u8; 16], b: &[u8; 16]) -> [u8; 16] {
    let mut o = [0u8; 16];
    for i in 0..16 {
        o[i] = a[i] ^ b[i];
    }
    o
}

/// Legacy confirm value (Core Vol 3 Part H 2.2.3).
/// p1 = pres || preq || rat' || iat', p2 = padding || ia || ra.
fn c1(
    k: &[u8; 16],
    r: &[u8; 16],
    preq: &[u8; 7],
    pres: &[u8; 7],
    iat: u8,
    ia: &[u8; 6],
    rat: u8,
    ra: &[u8; 6],
) -> [u8; 16] {
    let mut p1 = [0u8; 16];
    p1[0] = iat;
    p1[1] = rat;
    p1[2..9].copy_from_slice(preq);
    p1[9..16].copy_from_slice(pres);
    let mut p2 = [0u8; 16];
    p2[0..6].copy_from_slice(ra);
    p2[6..12].copy_from_slice(ia);
    let t = e(k, &xor16(r, &p1));
    e(k, &xor16(&t, &p2))
}

/// Legacy STK generation (Core Vol 3 Part H 2.2.4): r' = r1[0..8] || r2[0..8]
/// with r1 in the upper half, so LSB first r2's low half comes first.
fn s1(k: &[u8; 16], r1: &[u8; 16], r2: &[u8; 16]) -> [u8; 16] {
    let mut r = [0u8; 16];
    r[0..8].copy_from_slice(&r2[0..8]);
    r[8..16].copy_from_slice(&r1[0..8]);
    e(k, &r)
}

/// Parses a most-significant-first hex constant from the spec into LSB first.
fn le_from_be_hex<const N: usize>(hex: &str) -> [u8; N] {
    let b = hex.as_bytes();
    let mut out = [0u8; N];
    let nib = |c: u8| match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    };
    for i in 0..N {
        out[N - 1 - i] = (nib(b[2 * i]) << 4) | nib(b[2 * i + 1]);
    }
    out
}

/// Checks c1 and s1 against the spec's sample data. Run once; pairing is
/// refused if it fails.
pub fn selftest() -> bool {
    if SELFTEST_RAN.swap(true, Ordering::AcqRel) {
        return SELFTEST_OK.load(Ordering::Acquire);
    }
    let k = [0u8; 16];
    let r: [u8; 16] = le_from_be_hex("5783D52156AD6F0E6388274EC6702EE0");
    let preq: [u8; 7] = le_from_be_hex("07071000000101");
    let pres: [u8; 7] = le_from_be_hex("05000800000302");
    let ia: [u8; 6] = le_from_be_hex("A1A2A3A4A5A6");
    let ra: [u8; 6] = le_from_be_hex("B1B2B3B4B5B6");
    let want_c1: [u8; 16] = le_from_be_hex("1e1e3fef878988ead2a74dc5bef13b86");
    let got_c1 = c1(&k, &r, &preq, &pres, 1, &ia, 0, &ra);

    let r1: [u8; 16] = le_from_be_hex("000F0E0D0C0B0A091122334455667788");
    let r2: [u8; 16] = le_from_be_hex("010203040506070899AABBCCDDEEFF00");
    let want_s1: [u8; 16] = le_from_be_hex("9a1fe1f0e8b0f49b5b4216ae796da062");
    let got_s1 = s1(&k, &r1, &r2);

    let ok = got_c1 == want_c1 && got_s1 == want_s1;
    SELFTEST_OK.store(ok, Ordering::Release);
    esp_println::println!(
        "[smp] selftest c1 {} s1 {}",
        if got_c1 == want_c1 { "ok" } else { "MISMATCH" },
        if got_s1 == want_s1 { "ok" } else { "MISMATCH" }
    );
    ok
}

fn random16() -> [u8; 16] {
    let mut rng = esp_hal::rng::Rng::new(unsafe { esp_hal::peripherals::RNG::steal() });
    let mut b = [0u8; 16];
    rng.read(&mut b);
    b
}

// ------------------------------------------------------------- transport ----

fn send_smp(conn: &mut BleConnector<'static>, handle: u16, pdu: &[u8]) -> KResult<()> {
    let mut frame = [0u8; 32];
    let n = pdu.len();
    if n + 4 > frame.len() {
        return Err(KError::InvalidArgument);
    }
    frame[0..2].copy_from_slice(&(n as u16).to_le_bytes());
    frame[2..4].copy_from_slice(&CID_SMP.to_le_bytes());
    frame[4..4 + n].copy_from_slice(pdu);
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

fn enable_encryption(
    conn: &mut BleConnector<'static>,
    handle: u16,
    rand: [u8; 8],
    ediv: u16,
    ltk: [u8; 16],
) -> KResult<()> {
    let cmd = bt_hci::cmd::le::LeEnableEncryption::new(ConnHandle::new(handle), rand, ediv, ltk);
    WithIndicator::new(&cmd)
        .write_hci(&mut *conn)
        .map_err(|_| KError::IoError)
}

// ------------------------------------------------------------------ bond ----

struct Bond {
    peer_type: u8,
    peer: [u8; 6],
    key_size: u8,
    ediv: u16,
    rand: [u8; 8],
    ltk: [u8; 16],
}

fn load_bond() -> Option<Bond> {
    let mut v = [0u8; BOND_LEN];
    match crate::drivers::settings::get(crate::drivers::settings::tag::BLE_BOND, &mut v) {
        Some(BOND_LEN) => {}
        _ => return None,
    }
    let mut b = Bond {
        peer_type: v[0],
        peer: [0; 6],
        key_size: v[7],
        ediv: u16::from_le_bytes([v[8], v[9]]),
        rand: [0; 8],
        ltk: [0; 16],
    };
    b.peer.copy_from_slice(&v[1..7]);
    b.rand.copy_from_slice(&v[10..18]);
    b.ltk.copy_from_slice(&v[18..34]);
    Some(b)
}

fn save_bond(b: &Bond) -> KResult<()> {
    let mut v = [0u8; BOND_LEN];
    v[0] = b.peer_type;
    v[1..7].copy_from_slice(&b.peer);
    v[7] = b.key_size;
    v[8..10].copy_from_slice(&b.ediv.to_le_bytes());
    v[10..18].copy_from_slice(&b.rand);
    v[18..34].copy_from_slice(&b.ltk);
    crate::drivers::settings::set(crate::drivers::settings::tag::BLE_BOND, &v)
}

/// Forgets the stored bond, so the next connection pairs afresh.
pub fn forget_bond() -> KResult<()> {
    crate::drivers::settings::set(crate::drivers::settings::tag::BLE_BOND, &[])
}

// ----------------------------------------------------------------- state ----

/// Records the controller's own address from the Read BD_ADDR reply.
pub fn set_own_addr(a: [u8; 6]) {
    *OWN_ADDR.lock() = Some(a);
    esp_println::println!(
        "[smp] own address {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} (public)",
        a[5], a[4], a[3], a[2], a[1], a[0]
    );
}

pub fn own_addr_known() -> bool {
    OWN_ADDR.lock().is_some()
}

/// Called from the Encryption Change event handler.
pub fn note_encryption_change(ok: bool, status: u8) {
    ENC_EVENT_STATUS.store(status as u32, Ordering::Relaxed);
    ENC_EVENT.store(if ok { 1 } else { 2 }, Ordering::Release);
}

/// A link went away: back to idle.
pub fn reset() {
    CTX.lock().state = State::Idle;
    ENC_EVENT.store(0, Ordering::Release);
}

/// True once ATT may start: encrypted, or pairing has definitively failed and
/// the link carries on unencrypted. False while security is being set up.
pub fn settled() -> bool {
    matches!(CTX.lock().state, State::Done | State::Failed)
}

pub fn is_encrypted() -> bool {
    CTX.lock().state == State::Done
}

fn fail(reason: u8, why: &str) {
    FAILURES.fetch_add(1, Ordering::Relaxed);
    LAST_FAIL_REASON.store(reason as u32, Ordering::Relaxed);
    CTX.lock().state = State::Failed;
    esp_println::println!(
        "[smp] FAILED at uptime {} ms: {} (reason 0x{:02x}); continuing unencrypted",
        now_ms(), why, reason
    );
}

/// Starts security on a new link: encrypt with a stored key for this peer, or
/// pair. Called once per link from `ble_hci::poll` with the connector held.
pub fn begin(conn: &mut BleConnector<'static>, handle: u16, peer: [u8; 6], peer_type: u8) {
    if OWN_ADDR.lock().is_none() {
        fail(ERR_UNSPECIFIED, "own address unknown");
        return;
    }
    if !selftest() {
        fail(ERR_UNSPECIFIED, "c1/s1 selftest failed");
        return;
    }
    ENC_EVENT.store(0, Ordering::Release);
    {
        let mut c = CTX.lock();
        c.handle = handle;
        c.peer = peer;
        c.peer_type = peer_type;
        c.started_ms = now_ms();
        c.have_ltk = false;
        c.have_id = false;
    }

    if let Some(b) = load_bond() {
        if b.peer == peer {
            CTX.lock().state = State::WaitLtkEncryption;
            let r = enable_encryption(conn, handle, b.rand, b.ediv, b.ltk);
            esp_println::println!(
                "[smp] bonded peer; encrypting with stored key at uptime {} ms ({})",
                now_ms(),
                if r.is_ok() { "issued" } else { "FAILED to issue" }
            );
            if r.is_err() {
                fail(ERR_UNSPECIFIED, "LE Enable Encryption not written");
            }
            return;
        }
    }

    let preq = [
        PAIRING_REQUEST,
        IO_NO_INPUT_NO_OUTPUT,
        0x00,
        AUTH_BONDING,
        16,
        0x00,
        KEY_DIST_ENC,
    ];
    CTX.lock().preq = preq;
    CTX.lock().state = State::WaitResponse;
    PAIRINGS.fetch_add(1, Ordering::Relaxed);
    let r = send_smp(conn, handle, &preq);
    esp_println::println!(
        "[smp] pairing request at uptime {} ms ({})",
        now_ms(),
        if r.is_ok() { "sent" } else { "FAILED to send" }
    );
    if r.is_err() {
        fail(ERR_UNSPECIFIED, "pairing request not written");
    }
}

fn send_failed(conn: &mut BleConnector<'static>, handle: u16, reason: u8, why: &str) {
    let _ = send_smp(conn, handle, &[PAIRING_FAILED, reason]);
    fail(reason, why);
}

/// Handles one inbound frame on the SMP channel. Returns false if `data` is not
/// an SMP frame.
pub fn handle_acl(conn: &mut BleConnector<'static>, handle: u16, data: &[u8]) -> bool {
    if data.len() < 5 {
        return false;
    }
    let len = u16::from_le_bytes([data[0], data[1]]) as usize;
    let cid = u16::from_le_bytes([data[2], data[3]]);
    if cid != CID_SMP || data.len() < 4 + len || len == 0 {
        return false;
    }
    let pdu = &data[4..4 + len];
    let code = pdu[0];
    let state = CTX.lock().state;

    match code {
        PAIRING_RESPONSE if state == State::WaitResponse && pdu.len() >= 7 => {
            let mut pres = [0u8; 7];
            pres.copy_from_slice(&pdu[..7]);
            let key_size = core::cmp::min(16, pres[4]);
            if key_size < 7 {
                send_failed(conn, handle, 0x06, "encryption key size too small");
                return true;
            }
            esp_println::println!(
                "[smp] pairing response io 0x{:02x} auth 0x{:02x} key {} init-dist 0x{:02x} resp-dist 0x{:02x}",
                pres[1], pres[3], pres[4], pres[5], pres[6]
            );
            let own = OWN_ADDR.lock().unwrap_or([0; 6]);
            let mrand = random16();
            let (preq, peer, peer_type) = {
                let mut c = CTX.lock();
                c.pres = pres;
                c.key_size = key_size;
                c.mrand = mrand;
                (c.preq, c.peer, c.peer_type)
            };
            // Just Works: TK = 0. Initiator is us, public address type 0.
            let mconfirm = c1(&[0u8; 16], &mrand, &preq, &pres, 0, &own, peer_type, &peer);
            let mut pdu_out = [0u8; 17];
            pdu_out[0] = PAIRING_CONFIRM;
            pdu_out[1..].copy_from_slice(&mconfirm);
            CTX.lock().state = State::WaitConfirm;
            if send_smp(conn, handle, &pdu_out).is_err() {
                fail(ERR_UNSPECIFIED, "confirm not written");
            }
        }
        PAIRING_CONFIRM if state == State::WaitConfirm && pdu.len() >= 17 => {
            let mut sc = [0u8; 16];
            sc.copy_from_slice(&pdu[1..17]);
            let mrand = {
                let mut c = CTX.lock();
                c.sconfirm = sc;
                c.state = State::WaitRandom;
                c.mrand
            };
            let mut pdu_out = [0u8; 17];
            pdu_out[0] = PAIRING_RANDOM;
            pdu_out[1..].copy_from_slice(&mrand);
            if send_smp(conn, handle, &pdu_out).is_err() {
                fail(ERR_UNSPECIFIED, "random not written");
            }
        }
        PAIRING_RANDOM if state == State::WaitRandom && pdu.len() >= 17 => {
            let mut srand = [0u8; 16];
            srand.copy_from_slice(&pdu[1..17]);
            let own = OWN_ADDR.lock().unwrap_or([0; 6]);
            let (preq, pres, peer, peer_type, sconfirm, mrand, key_size) = {
                let c = CTX.lock();
                (c.preq, c.pres, c.peer, c.peer_type, c.sconfirm, c.mrand, c.key_size)
            };
            let check = c1(&[0u8; 16], &srand, &preq, &pres, 0, &own, peer_type, &peer);
            if check != sconfirm {
                send_failed(conn, handle, ERR_CONFIRM_VALUE_FAILED, "responder confirm did not verify");
                return true;
            }
            let mut stk = s1(&[0u8; 16], &srand, &mrand);
            // Key size reduction: keep the least significant key_size octets.
            for b in stk.iter_mut().skip(key_size as usize) {
                *b = 0;
            }
            CTX.lock().state = State::WaitStkEncryption;
            let r = enable_encryption(conn, handle, [0u8; 8], 0, stk);
            esp_println::println!(
                "[smp] confirm verified; encrypting with STK at uptime {} ms ({})",
                now_ms(),
                if r.is_ok() { "issued" } else { "FAILED to issue" }
            );
            if r.is_err() {
                fail(ERR_UNSPECIFIED, "LE Enable Encryption not written");
            }
        }
        PAIRING_FAILED => {
            let reason = if pdu.len() >= 2 { pdu[1] } else { 0 };
            fail(reason, "responder sent Pairing Failed");
        }
        ENCRYPTION_INFORMATION if state == State::WaitKeys && pdu.len() >= 17 => {
            let mut c = CTX.lock();
            c.ltk.copy_from_slice(&pdu[1..17]);
            c.have_ltk = true;
        }
        CENTRAL_IDENTIFICATION if state == State::WaitKeys && pdu.len() >= 11 => {
            {
                let mut c = CTX.lock();
                c.ediv = u16::from_le_bytes([pdu[1], pdu[2]]);
                c.rand.copy_from_slice(&pdu[3..11]);
                c.have_id = true;
            }
            finish_keys();
        }
        SECURITY_REQUEST => {
            // The peripheral asking for security. Pairing is started from the
            // connect path already; if it arrives while idle, begin is due on
            // the next poll anyway, so it is only logged.
            esp_println::println!(
                "[smp] security request auth 0x{:02x} in state {:?}",
                if pdu.len() >= 2 { pdu[1] } else { 0 },
                state
            );
        }
        _ => {
            esp_println::println!("[smp] unexpected code 0x{:02x} in state {:?}", code, state);
        }
    }
    true
}

/// Both distributed keys are in: store the bond and finish.
fn finish_keys() {
    let (b, ok) = {
        let c = CTX.lock();
        (
            Bond {
                peer_type: c.peer_type,
                peer: c.peer,
                key_size: c.key_size,
                ediv: c.ediv,
                rand: c.rand,
                ltk: c.ltk,
            },
            c.have_ltk && c.have_id,
        )
    };
    CTX.lock().state = State::Done;
    if !ok {
        esp_println::println!("[smp] paired, but the responder sent no complete key; not bonded");
        return;
    }
    esp_println::println!("[smp] bonded at uptime {} ms; storing the key", now_ms());
    *PENDING_BOND.lock() = Some(b);
    PERSIST.store(1, Ordering::Release);
}

/// Does the flash work the pairing deferred. Called at the top of
/// `ble_hci::poll`, with no connector and no kernel Mutex held.
pub fn persist() {
    match PERSIST.swap(0, Ordering::AcqRel) {
        1 => {
            let b = PENDING_BOND.lock().take();
            if let Some(b) = b {
                let t0 = now_ms();
                match save_bond(&b) {
                    Ok(()) => {
                        BONDS_SAVED.fetch_add(1, Ordering::Relaxed);
                        esp_println::println!("[smp] key stored ({} ms)", now_ms().saturating_sub(t0));
                    }
                    Err(e) => esp_println::println!("[smp] could not store the key: {:?}", e),
                }
            }
        }
        2 => match forget_bond() {
            Ok(()) => esp_println::println!("[smp] bond forgotten"),
            Err(e) => esp_println::println!("[smp] could not forget the bond: {:?}", e),
        },
        _ => {}
    }
}

/// Acts on encryption results and timeouts. Called every poll with the
/// connector held.
pub fn service(_conn: &mut BleConnector<'static>, _handle: u16) {
    let ev = ENC_EVENT.swap(0, Ordering::AcqRel);
    let state = CTX.lock().state;
    if ev != 0 {
        let status = ENC_EVENT_STATUS.load(Ordering::Relaxed) as u8;
        match (state, ev) {
            (State::WaitStkEncryption, 1) => {
                ENCRYPTIONS.fetch_add(1, Ordering::Relaxed);
                let expect_keys = CTX.lock().pres[6] & KEY_DIST_ENC != 0;
                esp_println::println!(
                    "[smp] encrypted with STK at uptime {} ms; {}",
                    now_ms(),
                    if expect_keys { "waiting for keys" } else { "no keys to receive" }
                );
                if expect_keys {
                    let mut c = CTX.lock();
                    c.state = State::WaitKeys;
                    c.started_ms = now_ms();
                } else {
                    CTX.lock().state = State::Done;
                }
            }
            (State::WaitLtkEncryption, 1) => {
                ENCRYPTIONS.fetch_add(1, Ordering::Relaxed);
                CTX.lock().state = State::Done;
                esp_println::println!("[smp] encrypted with stored key at uptime {} ms", now_ms());
            }
            (State::WaitLtkEncryption, _) => {
                // 0x06 is PIN or Key Missing: the peer forgot us (re-paired
                // elsewhere or reset). Drop the stale key so the next
                // connection pairs instead of failing the same way.
                if status == 0x06 {
                    PERSIST.store(2, Ordering::Release);
                    esp_println::println!("[smp] stored key refused (0x06); forgetting the bond");
                }
                fail(status, "encryption with stored key failed");
            }
            (State::WaitStkEncryption, _) => fail(status, "encryption with STK failed"),
            (State::Done, 1) => {}
            (s, e) => esp_println::println!(
                "[smp] encryption change {} (status 0x{:02x}) in state {:?}",
                if e == 1 { "on" } else { "fail" }, status, s
            ),
        }
        return;
    }
    let busy = !matches!(state, State::Idle | State::Done | State::Failed);
    if busy {
        let started = CTX.lock().started_ms;
        if now_ms().saturating_sub(started) > SMP_TIMEOUT_MS {
            if state == State::WaitKeys {
                // Encrypted already; only the bond is missing.
                CTX.lock().state = State::Done;
                esp_println::println!("[smp] keys never arrived; encrypted but not bonded");
            } else {
                fail(ERR_UNSPECIFIED, "timed out");
            }
        }
    }
}

/// Human-readable status, for `ble hci`.
pub fn render() -> alloc::string::String {
    let c = CTX.lock();
    alloc::format!(
        "smp_state: {:?}\nsmp_pairings: {}\nsmp_bonds_saved: {}\nsmp_encryptions: {}\nsmp_failures: {}\nsmp_last_fail: 0x{:02x}\n",
        c.state,
        PAIRINGS.load(Ordering::Relaxed),
        BONDS_SAVED.load(Ordering::Relaxed),
        ENCRYPTIONS.load(Ordering::Relaxed),
        FAILURES.load(Ordering::Relaxed),
        LAST_FAIL_REASON.load(Ordering::Relaxed)
    )
}
