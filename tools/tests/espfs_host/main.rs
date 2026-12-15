//! Runs the kernel's own `fs/espfs/mod.rs` on the host over simulated NOR flash.
//!
//! The flash behaves like the real part: erasing sets a sector to 0xFF and
//! programming can only clear bits, so a record written over old data comes out
//! as the AND of both. Every program over a non-blank byte is also counted.
//! Built and run by `tools/tests/espfs_flash_tests.py`.

extern crate alloc;

#[macro_export]
macro_rules! println {
    ($($t:tt)*) => { $crate::LOG.lock().unwrap().push(format!($($t)*)) };
}

pub static LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

#[path = "../../../kernel/src/prelude.rs"]
mod prelude;

#[path = "../../../kernel/src/vfs/inode.rs"]
mod vfs_inode;
mod vfs {
    pub(crate) use crate::vfs_inode as inode;
}

mod scheduler {
    pub mod process {
        pub fn caller_creds() -> (u16, u16) {
            (0, 0)
        }
    }
}

mod arch {
    pub mod xtensa {
        pub mod timer {
            pub fn uptime_ms() -> u64 {
                0
            }
        }
        pub mod sync {
            pub struct Mutex<T>(std::sync::Mutex<T>);
            impl<T> Mutex<T> {
                pub const fn new(v: T) -> Self {
                    Mutex(std::sync::Mutex::new(v))
                }
                pub fn lock(&self) -> std::sync::MutexGuard<'_, T> {
                    self.0.lock().unwrap()
                }
            }
        }
    }
}

mod drivers {
    pub mod watchdog {
        pub fn feed() {}
    }
    pub mod flash {
        use crate::prelude::*;
        use std::sync::Mutex;

        pub const SECTOR_SIZE: usize = 4096;
        pub const BLOCK_SIZE: usize = 64 * 1024;

        pub struct Nor {
            pub mem: Vec<u8>,
            /// Bytes programmed while not blank.
            pub overprogrammed: usize,
            pub erases: usize,
            /// Bytes that may still be programmed before the power fails.
            pub budget: Option<usize>,
        }
        pub static NOR: Mutex<Nor> = Mutex::new(Nor {
            mem: Vec::new(),
            overprogrammed: 0,
            erases: 0,
            budget: None,
        });

        pub fn read(off: u32, buf: &mut [u8]) -> KResult<()> {
            let n = NOR.lock().unwrap();
            let o = off as usize;
            buf.copy_from_slice(&n.mem[o..o + buf.len()]);
            Ok(())
        }
        pub fn write(off: u32, buf: &[u8]) -> KResult<()> {
            assert!(off % 4 == 0 && buf.len() % 4 == 0, "unaligned program");
            let mut n = NOR.lock().unwrap();
            let len = n.budget.map_or(buf.len(), |b| b.min(buf.len()));
            for (i, b) in buf[..len].iter().enumerate() {
                let a = off as usize + i;
                if n.mem[a] != 0xFF {
                    n.overprogrammed += 1;
                }
                n.mem[a] &= b;
            }
            if let Some(b) = n.budget.as_mut() {
                *b -= len;
            }
            if len < buf.len() {
                return Err(KError::IoError);
            }
            Ok(())
        }
        fn erase(off: u32, len: usize) -> KResult<()> {
            assert!(off as usize % len == 0, "unaligned erase");
            let mut n = NOR.lock().unwrap();
            if n.budget == Some(0) {
                return Err(KError::IoError);
            }
            n.mem[off as usize..off as usize + len].fill(0xFF);
            n.erases += 1;
            Ok(())
        }
        pub fn erase_sector(off: u32) -> KResult<()> {
            erase(off, SECTOR_SIZE)
        }
        pub fn erase_block(off: u32) -> KResult<()> {
            erase(off, BLOCK_SIZE)
        }
    }
}

#[path = "../../../kernel/src/fs/espfs/mod.rs"]
mod espfs;

use drivers::flash::NOR;
use espfs::EspFs;
use prelude::*;
use std::collections::BTreeMap;
use vfs::inode::{FileSystem, InodeKind};

const FS: usize = layout::FS_OFFSET as usize;
const FS_LEN: usize = layout::FS_SIZE as usize;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

/// A chip whose partition was used before by something else entirely.
fn reset_flash(fill: u8) {
    let mut n = NOR.lock().unwrap();
    n.mem = vec![fill; layout::FLASH_SIZE as usize];
    n.mem[FS..FS + 8192].fill(0xFF);
    n.overprogrammed = 0;
    n.erases = 0;
    n.budget = None;
    LOG.lock().unwrap().clear();
}

fn overprogrammed() -> usize {
    NOR.lock().unwrap().overprogrammed
}

fn power(budget: Option<usize>) {
    NOR.lock().unwrap().budget = budget;
}

fn logged(s: &str) -> usize {
    LOG.lock().unwrap().iter().filter(|l| l.contains(s)).count()
}

fn mount() -> Arc<EspFs> {
    EspFs::mount().expect("mount")
}

fn put(fs: &Arc<EspFs>, name: &str, data: &[u8]) -> KResult<()> {
    let root = fs.root();
    let f = match root.lookup(name) {
        Ok(f) => f,
        Err(_) => root.create(name, InodeKind::File)?,
    };
    f.truncate(0)?;
    if !data.is_empty() {
        f.write_at(0, data)?;
    }
    Ok(())
}

fn get(fs: &Arc<EspFs>, name: &str) -> Option<Vec<u8>> {
    let f = fs.root().lookup(name).ok()?;
    let mut b = vec![0u8; f.size() as usize];
    let n = f.read_at(0, &mut b).unwrap();
    b.truncate(n);
    Some(b)
}

type Model = BTreeMap<String, Vec<u8>>;

fn check(fs: &Arc<EspFs>, m: &Model, when: &str) {
    for (k, v) in m {
        assert!(get(fs, k).as_ref() == Some(v), "{when}: {k} does not read back");
    }
}

/// Overwrites a few files until the log has compacted `n` times.
fn churn(fs: &Arc<EspFs>, m: &mut Model, rng: &mut Rng, n: usize) {
    let goal = logged("compacted half") + n;
    while logged("compacted half") < goal {
        let k = format!("churn{}", rng.below(4));
        let len = 1 + rng.below(30_000);
        let v = rng.bytes(len);
        put(fs, &k, &v).unwrap();
        m.insert(k, v);
    }
}

/// The 2026-12-15 failure: writes after a compaction into a used half.
fn old_data_ahead_of_the_log() {
    reset_flash(0xFF);
    let mut rng = Rng(1);
    let mut m = Model::new();
    let mut fs = mount();
    // Twice, so that the half now in use still holds an older log further on.
    churn(&fs, &mut m, &mut rng, 2);
    for boot in 0..60 {
        for i in 0..20 {
            let len = 1 + rng.below(900);
            let v = rng.bytes(len);
            put(&fs, &format!("s{i}"), &v).unwrap();
            m.insert(format!("s{i}"), v);
        }
        check(&fs, &m, "before reboot");
        fs = mount();
        check(&fs, &m, &format!("after reboot {boot}"));
    }
    assert_eq!(overprogrammed(), 0);
    assert_eq!(logged("damaged record"), 0, "a clean log was called damaged");
}

/// A half that has never been erased, holding nothing that looks like a log.
fn garbage_in_the_other_half() {
    reset_flash(0x00);
    let mut rng = Rng(2);
    let mut m = Model::new();
    let fs = mount();
    churn(&fs, &mut m, &mut rng, 3);
    check(&fs, &m, "live");
    check(&mount(), &m, "after reboot");
    assert_eq!(overprogrammed(), 0);
}

/// Power fails part-way through a record, at every kind of place.
fn torn_last_record() {
    let mut rng = Rng(3);
    for cut in [1usize, 2, 15, 16, 17, 40, 255, 4095, 4096, 4097, 9000, 12_000] {
        reset_flash(0xFF);
        let mut m = Model::new();
        let fs = mount();
        let keep = rng.bytes(5000);
        put(&fs, "keep", &keep).unwrap();
        put(&fs, "victim", b"old").unwrap();
        m.insert("keep".into(), keep);
        let victim = fs.root().lookup("victim").unwrap();
        power(Some(cut));
        assert!(victim.write_at(0, &rng.bytes(20_000)).is_err());
        power(None);

        let fs = mount();
        m.insert("victim".into(), b"old".to_vec());
        check(&fs, &m, &format!("cut {cut}, first boot"));
        for i in 0..40 {
            let v = rng.bytes(700);
            put(&fs, &format!("n{i}"), &v).unwrap();
            m.insert(format!("n{i}"), v);
        }
        check(&mount(), &m, &format!("cut {cut}, second boot"));
        assert_eq!(overprogrammed(), 0, "cut {cut}");
    }
}

/// A failed write must not poison the ones after it in the same session.
fn write_error_without_a_reboot() {
    reset_flash(0xFF);
    let mut rng = Rng(4);
    let mut m = Model::new();
    let fs = mount();
    put(&fs, "a", b"first").unwrap();
    m.insert("a".into(), b"first".to_vec());
    let f = fs.root().lookup("a").unwrap();
    power(Some(600));
    assert!(f.write_at(0, &rng.bytes(3000)).is_err());
    assert!(f.write_at(0, b"still dead").is_err());
    power(None);
    put(&fs, "b", b"second").unwrap();
    m.insert("b".into(), b"second".to_vec());
    check(&fs, &m, "live");
    check(&mount(), &m, "after reboot");
    assert_eq!(overprogrammed(), 0);
}

/// Power fails during a compaction, then the board boots again.
fn power_loss_while_compacting() {
    let mut rng = Rng(5);
    for cut in [3usize, 5_000, 70_000, 119_000] {
        reset_flash(0xFF);
        let mut m = Model::new();
        let fs = mount();
        churn(&fs, &mut m, &mut rng, 1);
        let big = rng.bytes(120_000);
        put(&fs, "big", &big).unwrap();
        m.insert("big".into(), big);
        let f = fs.root().lookup("big").unwrap();
        power(Some(2));
        assert!(f.write_at(0, b"torn").is_err());
        // This mount must compact, and the power fails while it does.
        power(Some(cut));
        let half_done = mount();
        check(&half_done, &m, "compaction failed, old half still readable");
        assert!(put(&half_done, "x", b"no").is_err(), "accepted a write it would lose");
        power(None);
        let fs = mount();
        check(&fs, &m, &format!("cut {cut}, recovered"));
        put(&fs, "x", b"yes").unwrap();
        m.insert("x".into(), b"yes".to_vec());
        check(&mount(), &m, "after reboot");
        assert_eq!(overprogrammed(), 0, "cut {cut}");
    }
}

/// Long random use with reboots, checked against a plain map.
fn long_random_use() {
    reset_flash(0xFF);
    let mut rng = Rng(6);
    let mut m = Model::new();
    let mut fs = mount();
    for step in 0..6000 {
        let k = format!("f{}", rng.below(60));
        match rng.below(10) {
            0 => {
                if m.remove(&k).is_some() {
                    fs.root().unlink(&k).unwrap();
                }
            }
            1..=3 if m.contains_key(&k) => {
                let len = 1 + rng.below(300);
                let add = rng.bytes(len);
                let old = m.get_mut(&k).unwrap();
                let f = fs.root().lookup(&k).unwrap();
                f.write_at(old.len() as u64, &add).unwrap();
                old.extend_from_slice(&add);
            }
            _ => {
                let len = rng.below(9000);
                let v = rng.bytes(len);
                put(&fs, &k, &v).unwrap();
                m.insert(k, v);
            }
        }
        if step % 97 == 0 {
            check(&fs, &m, "live");
            fs = mount();
            check(&fs, &m, "after reboot");
        }
    }
    assert!(logged("compacted half") >= 4, "the test never wrapped the log");
    assert_eq!(overprogrammed(), 0);
}

/// Blank flash is not erased again, and one record costs at most its sectors.
fn no_needless_erases() {
    reset_flash(0xFF);
    let fs = mount();
    let before = NOR.lock().unwrap().erases;
    for i in 0..200 {
        put(&fs, &format!("f{i}"), &[7u8; 500]).unwrap();
    }
    drop(fs);
    mount();
    assert_eq!(NOR.lock().unwrap().erases, before);
}

/// Mounts a partition dump, writes to it and remounts. Not part of the suite.
fn dump(path: &str) {
    reset_flash(0xFF);
    let d = std::fs::read(path).unwrap();
    let d = if d.len() > FS_LEN { &d[FS..FS + FS_LEN] } else { &d[..] };
    NOR.lock().unwrap().mem[FS..FS + d.len()].copy_from_slice(d);
    let fs = mount();
    for boot in 0..3 {
        for i in 0..400 {
            put(&fs, "__probe", format!("{boot}/{i}").as_bytes()).unwrap();
        }
    }
    let fs = mount();
    assert_eq!(get(&fs, "__probe").unwrap(), b"2/399");
    let etc = fs.root().lookup("etc").unwrap();
    let mut n = 0;
    while let Ok(Some(_)) = etc.readdir(n) {
        n += 1;
    }
    std::println!("etc entries {n}, overprogrammed {}", overprogrammed());
    for l in LOG.lock().unwrap().iter() {
        std::println!("{l}");
    }
}

fn main() {
    let tests: &[(&str, fn())] = &[
        ("old_data_ahead_of_the_log", old_data_ahead_of_the_log),
        ("garbage_in_the_other_half", garbage_in_the_other_half),
        ("torn_last_record", torn_last_record),
        ("write_error_without_a_reboot", write_error_without_a_reboot),
        ("power_loss_while_compacting", power_loss_while_compacting),
        ("long_random_use", long_random_use),
        ("no_needless_erases", no_needless_erases),
    ];
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "--dump" {
        return dump(&std::env::args().nth(2).unwrap());
    }
    let (_, f) = tests.iter().find(|(n, _)| *n == arg).expect("no such test");
    f();
}
