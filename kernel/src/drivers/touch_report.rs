//! Pure decoding of the CST9217 15-byte touch report block.
//!
//! Kept free of driver dependencies so the report layout and multi-touch
//! decoding the kernel runs can be compiled and tested on the host. The layout
//! is TinyDesk's `ports/twatchultra/main/touch.c`: point 0 lives in bytes 1..3
//! with its validity marker at byte 6 and the finger count in byte 5's low
//! seven bits; a second point lives in bytes 8..10 with event byte 7 and its
//! validity marker at byte 12. An idle block is fifteen 0xFF bytes.

pub const REPORT_LEN: usize = 15;
pub const ACK_BYTE: u8 = 0xAB;
pub const MAX_FINGERS: u8 = 2;

/// What one controller block says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    /// Fifteen 0xFF bytes: nothing is touching the glass.
    pub idle: bool,
    /// A report block carrying a real event: not idle, not an acknowledged or
    /// no-data marker (0xAB / 0x00), and point 0's validity marker is present.
    pub valid: bool,
    /// `valid` with one or two fingers counted.
    pub contact: bool,
    /// Finger count from byte 5's low seven bits.
    pub fingers: u8,
    /// Points decoded from this block, 0, 1 or 2.
    pub count: u8,
    pub x: [i32; 2],
    pub y: [i32; 2],
}

/// Decodes one 15-byte report block into the points it carries.
///
/// Point 0 is decoded for any contact block, including the `0x16` event the
/// controller emits when lifting the first finger of a chord promotes the
/// survivor into the primary slot. Point 1 is read only when the count says
/// two fingers exist and its own validity marker and event byte are present.
pub fn decode(b: &[u8; REPORT_LEN]) -> Report {
    let idle = b.iter().all(|&v| v == 0xFF);
    let fingers = b[5] & 0x7F;
    let valid = !idle && b[0] != ACK_BYTE && b[0] != 0x00 && b[6] == ACK_BYTE;
    let contact = valid && fingers >= 1 && fingers <= MAX_FINGERS;
    let mut x = [0i32; 2];
    let mut y = [0i32; 2];
    let mut count = 0u8;
    if contact {
        x[0] = ((b[1] as i32) << 4) | ((b[3] >> 4) as i32);
        y[0] = ((b[2] as i32) << 4) | ((b[3] & 0x0F) as i32);
        count = 1;
        if fingers == 2 && b[12] == ACK_BYTE && b[7] != 0xFF {
            x[1] = ((b[8] as i32) << 4) | ((b[10] >> 4) as i32);
            y[1] = ((b[9] as i32) << 4) | ((b[10] & 0x0F) as i32);
            count = 2;
        }
    }
    Report {
        idle,
        valid,
        contact,
        fingers,
        count,
        x,
        y,
    }
}
