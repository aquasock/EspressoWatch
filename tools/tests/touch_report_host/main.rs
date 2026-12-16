//! Host harness for the pure CST9217 report decoder.
//! Built and run by `tools/tests/touch_report_tests.py`.

#[path = "../../../kernel/src/drivers/touch_report.rs"]
mod touch_report;

use touch_report::*;

fn set_point0(b: &mut [u8; REPORT_LEN], x: i32, y: i32, event: u8) {
    b[0] = event;
    b[1] = (x >> 4) as u8;
    b[2] = (y >> 4) as u8;
    b[3] = (((x & 0xF) as u8) << 4) | ((y & 0xF) as u8);
    b[6] = ACK_BYTE;
}

fn set_point1(b: &mut [u8; REPORT_LEN], x: i32, y: i32, event: u8) {
    b[7] = event;
    b[8] = (x >> 4) as u8;
    b[9] = (y >> 4) as u8;
    b[10] = (((x & 0xF) as u8) << 4) | ((y & 0xF) as u8);
    b[12] = ACK_BYTE;
}

fn case_idle() {
    let b = [0xFFu8; REPORT_LEN];
    let r = decode(&b);
    assert!(r.idle);
    assert!(!r.valid && !r.contact);
    assert_eq!(r.count, 0);
}

fn case_single() {
    let mut b = [0u8; REPORT_LEN];
    set_point0(&mut b, 118, 350, 0x06);
    b[5] = 1;
    let r = decode(&b);
    assert!(!r.idle && r.valid && r.contact);
    assert_eq!(r.fingers, 1);
    assert_eq!(r.count, 1);
    assert_eq!((r.x[0], r.y[0]), (118, 350));
}

fn case_two_fingers() {
    let mut b = [0u8; REPORT_LEN];
    set_point0(&mut b, 118, 350, 0x06);
    set_point1(&mut b, 350, 378, 0x06);
    b[5] = 2;
    let r = decode(&b);
    assert!(r.contact);
    assert_eq!(r.count, 2);
    assert_eq!((r.x[0], r.y[0]), (118, 350));
    assert_eq!((r.x[1], r.y[1]), (350, 378));
}

fn case_promotion() {
    // Lifting the first finger of a chord promotes the survivor into point 0
    // with event 0x16; it is still contact at the survivor's position.
    let mut b = [0u8; REPORT_LEN];
    set_point0(&mut b, 350, 378, 0x16);
    b[5] = 1;
    b[7] = 0xFF;
    let r = decode(&b);
    assert!(r.valid && r.contact);
    assert_eq!(r.count, 1);
    assert_eq!((r.x[0], r.y[0]), (350, 378));
}

fn case_reject() {
    // Acknowledged/no-data marker blocks carry no contact.
    let mut b = [0u8; REPORT_LEN];
    b[0] = ACK_BYTE;
    b[5] = 1;
    b[6] = ACK_BYTE;
    let r = decode(&b);
    assert!(!r.valid && !r.contact);
    assert_eq!(r.count, 0);

    let mut b = [0u8; REPORT_LEN];
    b[0] = 0x00;
    b[5] = 1;
    b[6] = ACK_BYTE;
    let r = decode(&b);
    assert!(!r.valid && !r.contact);
    assert_eq!(r.count, 0);

    // Two fingers counted but the second point's marker or event is missing:
    // only point 0 is decoded.
    let mut b = [0u8; REPORT_LEN];
    set_point0(&mut b, 118, 350, 0x06);
    b[5] = 2;
    let r = decode(&b);
    assert!(r.contact);
    assert_eq!(r.count, 1);
    assert_eq!((r.x[0], r.y[0]), (118, 350));

    let mut b = [0u8; REPORT_LEN];
    set_point0(&mut b, 118, 350, 0x06);
    set_point1(&mut b, 350, 378, 0xFF);
    b[5] = 2;
    let r = decode(&b);
    assert_eq!(r.count, 1);

    // Explicit zero-finger block: valid but not contact, so the driver
    // releases the gesture.
    let mut b = [0u8; REPORT_LEN];
    b[0] = 0x06;
    b[5] = 0;
    b[6] = ACK_BYTE;
    let r = decode(&b);
    assert!(r.valid);
    assert!(!r.contact);
    assert_eq!(r.fingers, 0);
    assert_eq!(r.count, 0);
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "idle" => case_idle(),
        "single" => case_single(),
        "two_fingers" => case_two_fingers(),
        "promotion" => case_promotion(),
        "reject" => case_reject(),
        other => panic!("unknown case {other}"),
    }
}
