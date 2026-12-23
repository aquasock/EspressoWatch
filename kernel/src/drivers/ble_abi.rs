//! Binary records `/dev/ble0` hands to programs: the controller state
//! (`BLE_INFO`) and the list of devices seen (`BLE_SEEN_LIST`).
//!
//! Shared by the kernel, which fills them, and by userland, which includes this
//! file by path and decodes them, so the two sides cannot drift apart. Plain
//! fixed-size little-endian layouts with no allocation and no formatting, so a
//! graphical program reads them without carrying text parsing.
//!
//! Both ioctls take the same `{ buf, len }` request as the text ioctls: the
//! kernel copies what fits into `buf` and returns the number of bytes copied
//! for `BLE_INFO` and the number of whole records copied for `BLE_SEEN_LIST`.

/// Fills a [`BleInfo`] record.
pub const BLE_INFO: u32 = 19;
/// Fills up to [`SEEN_MAX`] [`SeenRecord`]s, one per remembered advertiser.
pub const BLE_SEEN_LIST: u32 = 20;

/// Layout version in byte 0 of a [`BleInfo`] record.
pub const INFO_VERSION: u8 = 1;
/// Bytes in an encoded [`BleInfo`].
pub const INFO_LEN: usize = 24;
/// Bytes in an encoded [`SeenRecord`].
pub const SEEN_LEN: usize = 32;
/// Most advertisers the kernel remembers, and so most records returned.
pub const SEEN_MAX: usize = 8;
/// Longest advertised name kept, in bytes.
pub const NAME_MAX: usize = 20;

/// The controller has been brought up.
pub const F_ENABLED: u8 = 1 << 0;
// Bit 1 is unused. Advertising is not reported: the watch's advertising
// commands do not reach the air, and nothing on the watch serves a connection
// made to it, so a flag would only claim a state that does not exist.
/// A link is up; `peer` and `handle` are valid.
pub const F_LINKED: u8 = 1 << 2;
/// The link is encrypted.
pub const F_ENCRYPTED: u8 = 1 << 3;
/// A device is remembered for reconnection; `remembered` is valid.
pub const F_REMEMBERED: u8 = 1 << 4;
/// A scan is running.
pub const F_SCANNING: u8 = 1 << 5;
/// Waiting for a named device to appear (`ble watch`).
pub const F_WATCHING: u8 = 1 << 6;
/// The link's GATT subscriptions are set up, so a keyboard's keys arrive.
pub const F_ATT_READY: u8 = 1 << 7;

/// The `ble_hci` step numbers, as [`BleInfo::step`] carries them.
pub const STEP_IDLE: u8 = 0;
pub const STEP_SCANNING: u8 = 3;
pub const STEP_CONNECT_PENDING: u8 = 5;
pub const STEP_CONNECTING: u8 = 6;
pub const STEP_CONNECTED: u8 = 7;
pub const STEP_WATCHING: u8 = 8;

/// Controller and link state at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct BleInfo {
    /// `ble_hci::step_number`.
    pub step: u8,
    /// `F_*` bits.
    pub flags: u8,
    /// Advertisers currently remembered.
    pub seen_count: u8,
    /// HCI reason of the last disconnection, 0 if none yet.
    pub last_disconnect: u8,
    /// Link handle, valid with `F_LINKED`.
    pub handle: u16,
    /// Peer address as the controller reports it (least significant octet
    /// first), valid with `F_LINKED`.
    pub peer: [u8; 6],
    /// Remembered device address, least significant octet first, valid with
    /// `F_REMEMBERED`.
    pub remembered: [u8; 6],
}

impl BleInfo {
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    pub fn encode(&self) -> [u8; INFO_LEN] {
        let mut b = [0u8; INFO_LEN];
        b[0] = INFO_VERSION;
        b[1] = self.step;
        b[2] = self.flags;
        b[3] = self.seen_count;
        b[4] = self.last_disconnect;
        b[6..8].copy_from_slice(&self.handle.to_le_bytes());
        b[8..14].copy_from_slice(&self.peer);
        b[14..20].copy_from_slice(&self.remembered);
        b
    }

    /// None if the record is short or of another layout version.
    pub fn decode(b: &[u8]) -> Option<BleInfo> {
        if b.len() < INFO_LEN || b[0] != INFO_VERSION {
            return None;
        }
        let mut i = BleInfo {
            step: b[1],
            flags: b[2],
            seen_count: b[3],
            last_disconnect: b[4],
            handle: u16::from_le_bytes([b[6], b[7]]),
            ..BleInfo::default()
        };
        i.peer.copy_from_slice(&b[8..14]);
        i.remembered.copy_from_slice(&b[14..20]);
        Some(i)
    }
}

/// One remembered advertiser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeenRecord {
    /// The index `BLE_CONNECT_INDEX` takes to connect to this device.
    pub slot: u8,
    /// Signal strength of its last advertisement, in dBm.
    pub rssi: i8,
    /// Address, least significant octet first.
    pub addr: [u8; 6],
    /// Bytes of `name` in use; 0 for a device that advertised no name.
    pub name_len: u8,
    pub name: [u8; NAME_MAX],
}

impl SeenRecord {
    pub fn name(&self) -> &[u8] {
        &self.name[..(self.name_len as usize).min(NAME_MAX)]
    }

    pub fn encode(&self) -> [u8; SEEN_LEN] {
        let mut b = [0u8; SEEN_LEN];
        b[0] = self.slot;
        b[1] = self.rssi as u8;
        b[2] = (self.name_len as usize).min(NAME_MAX) as u8;
        b[4..10].copy_from_slice(&self.addr);
        b[10..10 + NAME_MAX].copy_from_slice(&self.name);
        b
    }

    pub fn decode(b: &[u8]) -> Option<SeenRecord> {
        if b.len() < SEEN_LEN || b[0] as usize >= SEEN_MAX || b[2] as usize > NAME_MAX {
            return None;
        }
        let mut r = SeenRecord {
            slot: b[0],
            rssi: b[1] as i8,
            addr: [0; 6],
            name_len: b[2],
            name: [0; NAME_MAX],
        };
        r.addr.copy_from_slice(&b[4..10]);
        r.name.copy_from_slice(&b[10..10 + NAME_MAX]);
        Some(r)
    }
}

/// Which slot of a full seen list a new advertiser called something should take:
/// the weakest device without a name, or `None` when every slot has one.
/// `slots` gives each slot's name length and signal strength.
pub fn slot_to_replace(slots: &[(u8, i8)]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, &(name_len, rssi)) in slots.iter().enumerate() {
        if name_len == 0 && best.map_or(true, |b| rssi < slots[b].1) {
            best = Some(i);
        }
    }
    best
}

/// Writes `addr` (least significant octet first) as `AA:BB:CC:DD:EE:FF`, most
/// significant first, the way Bluetooth addresses are read.
pub fn format_addr(addr: &[u8; 6], out: &mut [u8; 17]) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for i in 0..6 {
        let b = addr[5 - i];
        out[i * 3] = HEX[(b >> 4) as usize];
        out[i * 3 + 1] = HEX[(b & 15) as usize];
        if i < 5 {
            out[i * 3 + 2] = b':';
        }
    }
}
