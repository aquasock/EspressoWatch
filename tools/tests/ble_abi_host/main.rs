//! Host harness for `kernel/src/drivers/ble_abi.rs`, the binary records
//! `/dev/ble0` hands to programs. Built and run by `tools/tests/ble_abi_tests.py`.

#[path = "../../../kernel/src/drivers/ble_abi.rs"]
mod ble_abi;

use ble_abi::*;

fn case_info() {
    let i = BleInfo {
        step: STEP_CONNECTED,
        flags: F_ENABLED | F_LINKED | F_ENCRYPTED | F_REMEMBERED,
        seen_count: 3,
        last_disconnect: 0x13,
        handle: 0x0201,
        peer: [0xFF, 0x3A, 0xF6, 0x38, 0x12, 0xD1],
        remembered: [1, 2, 3, 4, 5, 6],
    };
    let b = i.encode();
    // The layout is an interface: pin every offset.
    let want: [u8; INFO_LEN] = [
        INFO_VERSION, 7, 0x1D, 3, 0x13, 0, 0x01, 0x02, 0xFF, 0x3A, 0xF6, 0x38, 0x12, 0xD1,
        1, 2, 3, 4, 5, 6, 0, 0, 0, 0,
    ];
    assert_eq!(b, want);
    assert_eq!(BleInfo::decode(&b), Some(i));
    assert!(i.has(F_LINKED) && !i.has(F_SCANNING));
    assert_eq!(BleInfo::decode(&b[..INFO_LEN - 1]), None, "short");
    let mut other = b;
    other[0] = INFO_VERSION + 1;
    assert_eq!(BleInfo::decode(&other), None, "other version");
    // Flag bits are distinct.
    let all = [F_ENABLED, F_LINKED, F_ENCRYPTED, F_REMEMBERED, F_SCANNING, F_WATCHING, F_ATT_READY];
    assert_eq!(all.iter().fold(0u8, |a, f| { assert_eq!(a & f, 0); a | f }), 0xFD);
}

fn case_seen() {
    let mut name = [0u8; NAME_MAX];
    name[..16].copy_from_slice(b"K06 BLE Keyboard");
    let r = SeenRecord { slot: 5, rssi: -47, addr: [0xFF, 0x3A, 0xF6, 0x38, 0x12, 0xD1], name_len: 16, name };
    let b = r.encode();
    assert_eq!(&b[..10], &[5, (-47i8) as u8, 16, 0, 0xFF, 0x3A, 0xF6, 0x38, 0x12, 0xD1]);
    assert_eq!(&b[10..26], b"K06 BLE Keyboard");
    assert_eq!(SeenRecord::decode(&b), Some(r));
    assert_eq!(SeenRecord::decode(&b).unwrap().name(), b"K06 BLE Keyboard");
    assert_eq!(SeenRecord::decode(&b).unwrap().rssi, -47);
    assert_eq!(SeenRecord::decode(&b[..SEEN_LEN - 1]), None, "short");
    let mut bad = b;
    bad[0] = SEEN_MAX as u8;
    assert_eq!(SeenRecord::decode(&bad), None, "slot out of range");
    let mut bad = b;
    bad[2] = NAME_MAX as u8 + 1;
    assert_eq!(SeenRecord::decode(&bad), None, "name too long");
    // A nameless device.
    let r = SeenRecord { slot: 0, rssi: -90, addr: [0; 6], name_len: 0, name: [0; NAME_MAX] };
    assert_eq!(SeenRecord::decode(&r.encode()).unwrap().name(), b"");
    // An oversized length is clamped when encoding.
    let r = SeenRecord { slot: 1, rssi: 0, addr: [0; 6], name_len: 200, name: [b'x'; NAME_MAX] };
    assert_eq!(SeenRecord::decode(&r.encode()).unwrap().name().len(), NAME_MAX);
}

fn case_addr() {
    let mut t = [0u8; 17];
    format_addr(&[0xFF, 0x3A, 0xF6, 0x38, 0x12, 0xD1], &mut t);
    assert_eq!(&t, b"D1:12:38:F6:3A:FF");
    format_addr(&[0x00, 0x01, 0x0a, 0xb0, 0x7f, 0x80], &mut t);
    assert_eq!(&t, b"80:7F:B0:0A:01:00");
}

fn case_replace() {
    assert_eq!(slot_to_replace(&[(0, -50), (0, -90), (4, -99), (0, -90)]), Some(1), "weakest nameless");
    assert_eq!(slot_to_replace(&[(4, -99), (0, -40)]), Some(1), "names are kept");
    assert_eq!(slot_to_replace(&[(4, -99), (1, -98)]), None);
    assert_eq!(slot_to_replace(&[]), None);
}

fn main() {
    let case = std::env::args().nth(1).unwrap_or_default();
    match case.as_str() {
        "info" => case_info(),
        "seen" => case_seen(),
        "addr" => case_addr(),
        "replace" => case_replace(),
        _ => {
            eprintln!("unknown case {case}");
            std::process::exit(2);
        }
    }
}
