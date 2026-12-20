//! Runs one Game Boy ROM on the emulator core for `tools/gameboy_accuracy.py`.
//!
//! `runner ROM FRAMES PADS`: PADS is `frame:hex,...`. Prints the mode, the CPU
//! registers, the result bytes at 0xFF80 and the tile map as text, then the last
//! picture as hexadecimal 15-bit colours.

use gnuboy_core::{new_palettes, Gnuboy, VideoFormat, GB_HEIGHT, GB_WIDTH};

/// The core's grey-green Game Boy palette, which has four distinct shades.
const PALETTE_DMG: i32 = 32;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut gb = Gnuboy::new(VideoFormat::Rgb565Le, 48000, new_palettes());
    if let Err(code) = gb.load_rom(std::fs::read(&args[1]).expect("ROM")) {
        println!("rejected {code}");
        return;
    }
    gb.set_palette(PALETTE_DMG);
    gb.reset(true);
    let frames: usize = args[2].parse().expect("frames");
    let pads: Vec<(usize, u8)> = args[3]
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (frame, pad) = s.split_once(':').expect("frame:pad");
            (frame.parse().expect("frame"), u8::from_str_radix(pad, 16).expect("pad"))
        })
        .collect();
    for frame in 0..frames {
        for &(_, pad) in pads.iter().filter(|p| p.0 == frame) {
            gb.set_pad(pad);
        }
        gb.run_frame(true);
        gb.clear_audio();
        // The long tests end with either of these in the registers.
        let r = &gb.cpu.r8[..6];
        if frames > 200 && frame > 4 && (r == [3, 5, 8, 13, 21, 34] || r == [0x42; 6]) {
            break;
        }
    }
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let text: String = gb.vram[0x1800..0x2000]
        .iter()
        .map(|&c| if (33..127).contains(&c) { c as char } else { '.' })
        .collect();
    println!("{} {} {text}", hex(&gb.cpu.r8[..6]), hex(&gb.ioregs[0x80..0x83]));
    let picture: String = (0..GB_WIDTH * GB_HEIGHT)
        .map(|i| gb.frame().colour(i % GB_WIDTH, i / GB_WIDTH))
        .map(|c| format!("{:04x}", (c >> 11) << 10 | (c >> 6 & 31) << 5 | c & 31))
        .collect();
    println!("{picture}");
}
