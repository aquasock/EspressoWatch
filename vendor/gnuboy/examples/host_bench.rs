use gnuboy_core::{Gnuboy, HwType, VideoFormat};
use std::env;
use std::fs;
use std::time::Instant;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: host_bench <rom.gbc> [frames] [le|be|pal]");
        std::process::exit(2);
    }
    let rom = fs::read(&args[1]).expect("read rom");
    let frames: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(600);
    let fmt = match args.get(3).map(|s| s.as_str()) {
        Some("le") => VideoFormat::Rgb565Le,
        Some("pal") => VideoFormat::Rgb565Le,
        _ => VideoFormat::Rgb565Be,
    };
    let mut gb = Gnuboy::new(fmt, 44100);
    gb.set_hwtype(HwType::Cgb);
    gb.set_palette(35);
    gb.load_rom(rom).expect("load rom");
    gb.reset(true);

    for _ in 0..30 {
        gb.run_frame(true);
    }

    let draw = args.get(4).map(|s| s != "nodraw").unwrap_or(true);
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut sum: u64 = 0;
    let t0 = Instant::now();
    for f in 0..frames {
        gb.run_frame(draw);
        let frame = gb.frame();
        sum += frame[(f as usize) % (160 * 144)] as u64;
        for &px in frame {
            hash ^= px as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    let dt = t0.elapsed().as_secs_f64();
    let fps = frames as f64 / dt;
    println!(
        "rust fps {:.1} ({:.1} us/frame)  sum={} hash={:016x}",
        fps,
        dt * 1e6 / frames as f64,
        sum,
        hash
    );
}
