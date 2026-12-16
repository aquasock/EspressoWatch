use gnuboy_core::{Gnuboy, HwType, VideoFormat};
use std::env;
use std::fs;
use std::time::Instant;

const ROM_PATH: &str = "";
const _: () = ();

fn new_gb(rom: &[u8], fmt: VideoFormat) -> Gnuboy {
    let mut gb = Gnuboy::new(fmt, 44100);
    gb.set_hwtype(HwType::Cgb);
    gb.set_palette(35);
    gb.load_rom(rom.to_vec()).expect("load rom");
    gb.reset(true);
    for _ in 0..30 {
        gb.run_frame(true);
    }
    gb
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: host_bench <rom.gbc> [frames] [flags]");
        eprintln!("  flags: draw|nodraw le|be|pal verify");
        std::process::exit(2);
    }
    let rom = fs::read(&args[1]).expect("read rom");
    let frames: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(600);
    let mut fmt = VideoFormat::Rgb565Be;
    let mut draw = true;
    let mut verify = false;
    for a in args.iter().skip(3) {
        match a.as_str() {
            "nodraw" => draw = false,
            "draw" => draw = true,
            "le" => fmt = VideoFormat::Rgb565Le,
            "be" | "pal" => fmt = VideoFormat::Rgb565Be,
            "verify" => verify = true,
            _ => {
                eprintln!("unknown flag: {}", a);
                std::process::exit(2);
            }
        }
    }

    // Timing pass: no frame hashing inside the loop, so the measurement is
    // comparable to the C timing harness (`gnuboy_ref_t.c`).
    let mut gb = new_gb(&rom, fmt);
    let _ = ROM_PATH;
    let t0 = Instant::now();
    for _ in 0..frames {
        gb.run_frame(draw);
    }
    let dt = t0.elapsed().as_secs_f64();
    let fps = frames as f64 / dt;
    println!(
        "rust draw={} fps {:.1} ({:.1} us/frame)",
        draw,
        fps,
        dt * 1e6 / frames as f64
    );

    // Correctness pass: fresh emulator, hash every drawn frame like the C
    // reference harness (`gnuboy_ref.c`) and print the same sum/hash pair.
    if verify {
        let mut gb = new_gb(&rom, fmt);
        let mut hash: u64 = 0xcbf29ce484222325;
        let mut sum: u64 = 0;
        for f in 0..frames {
            gb.run_frame(true);
            let frame = gb.frame();
            sum += frame[(f as usize) % (160 * 144)] as u64;
            for &px in frame {
                hash ^= px as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        println!("rust sum={} hash={:016x}", sum, hash);
    }
}
