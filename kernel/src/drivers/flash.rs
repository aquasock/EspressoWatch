#![allow(dead_code)]

use crate::arch::xtensa::sync::Mutex;
use crate::prelude::*;
use core::sync::atomic::{AtomicU32, Ordering};

use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};
use esp_storage::FlashStorage;

pub const SECTOR_SIZE: usize = 4096;
pub const BLOCK_SIZE: usize = 64 * 1024;

const WRITE_ALIGN: u32 = 4;

static FLASH: Mutex<Option<FlashStorage>> = Mutex::new(None);
static READ_OPS: AtomicU32 = AtomicU32::new(0);
static READ_SECTORS: AtomicU32 = AtomicU32::new(0);
static WRITE_OPS: AtomicU32 = AtomicU32::new(0);
static WRITE_SECTORS: AtomicU32 = AtomicU32::new(0);
static ERASE_OPS: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug)]
pub struct FlashIoStats {
    pub read_ops: u32,
    pub read_sectors: u32,
    pub write_ops: u32,
    pub write_sectors: u32,
    pub erase_ops: u32,
}

pub fn io_stats() -> FlashIoStats {
    FlashIoStats {
        read_ops: READ_OPS.load(Ordering::Relaxed),
        read_sectors: READ_SECTORS.load(Ordering::Relaxed),
        write_ops: WRITE_OPS.load(Ordering::Relaxed),
        write_sectors: WRITE_SECTORS.load(Ordering::Relaxed),
        erase_ops: ERASE_OPS.load(Ordering::Relaxed),
    }
}

fn with_flash<R>(f: impl FnOnce(&mut FlashStorage) -> R) -> R {
    let mut guard = FLASH.lock();
    let fs = guard.get_or_insert_with(FlashStorage::new);
    f(fs)
}

/// Capacidad que esp-storage deriva del byte 3 del header en 0x0000, no del chip.
/// Si el header se escribió con el default de espflash (4MB), todo acceso por
/// encima de esa marca falla con OutOfBounds. Ver espflash.toml.
pub fn capacity() -> usize {
    with_flash(|fs| fs.capacity())
}

fn check_range(offset: u32, len: usize) -> KResult<()> {
    let end = (offset as u64)
        .checked_add(len as u64)
        .ok_or(KError::InvalidArgument)?;
    if end > layout::FLASH_SIZE as u64 {
        return Err(KError::InvalidArgument);
    }
    Ok(())
}

const fn sector_base(offset: u32) -> u32 {
    offset & !((SECTOR_SIZE as u32) - 1)
}

pub fn read(offset: u32, buf: &mut [u8]) -> KResult<()> {
    check_range(offset, buf.len())?;

    let res = with_flash(|fs| fs.read(offset, buf).map_err(|_| KError::IoError));
    if res.is_ok() {
        READ_OPS.fetch_add(1, Ordering::Relaxed);
        let sectors = ((buf.len() + 511) / 512) as u32;
        READ_SECTORS.fetch_add(sectors.max(1), Ordering::Relaxed);
    }
    res
}

pub fn write(offset: u32, buf: &[u8]) -> KResult<()> {
    check_range(offset, buf.len())?;

    if offset % WRITE_ALIGN != 0 || (buf.len() as u32) % WRITE_ALIGN != 0 {
        return Err(KError::InvalidArgument);
    }
    if buf.is_empty() {
        return Ok(());
    }

    let res = with_flash(|fs| fs.write(offset, buf).map_err(|_| KError::IoError));
    if res.is_ok() {
        WRITE_OPS.fetch_add(1, Ordering::Relaxed);
        let sectors = ((buf.len() + 511) / 512) as u32;
        WRITE_SECTORS.fetch_add(sectors.max(1), Ordering::Relaxed);
    }
    res
}

pub fn erase_sector(offset: u32) -> KResult<()> {
    let base = sector_base(offset);

    check_range(base, SECTOR_SIZE)?;
    let end = base + SECTOR_SIZE as u32;

    let res = with_flash(|fs| fs.erase(base, end).map_err(|_| KError::IoError));
    if res.is_ok() {
        ERASE_OPS.fetch_add(1, Ordering::Relaxed);
        WRITE_OPS.fetch_add(1, Ordering::Relaxed);
        WRITE_SECTORS.fetch_add((SECTOR_SIZE / 512) as u32, Ordering::Relaxed);
    }
    res
}

const ROM_SPIFLASH_ERASE_BLOCK: usize = 0x4000_0a08;
const ROM_SPIFLASH_UNLOCK: usize = 0x4000_0a2c;

// The ESP32-S3 ROM block erase is the one flash operation that turns a full
// filesystem rewrite from a minute into a few seconds: a 64 KiB block erase
// replaces sixteen 4 KiB sector erases. It is called directly from the ROM
// because esp-storage 0.5 exposes only the sector erase. Both wrappers live in
// .rwtext, like esp-storage's own ROM wrappers, because the ROM disables the
// flash cache while the command runs.
#[inline(never)]
#[link_section = ".rwtext"]
fn rom_spiflash_unlock() -> i32 {
    unsafe {
        let f: unsafe extern "C" fn() -> i32 =
            core::mem::transmute(ROM_SPIFLASH_UNLOCK);
        f()
    }
}

#[inline(never)]
#[link_section = ".rwtext"]
fn rom_spiflash_erase_block(block: u32) -> i32 {
    unsafe {
        let f: unsafe extern "C" fn(u32) -> i32 =
            core::mem::transmute(ROM_SPIFLASH_ERASE_BLOCK);
        f(block)
    }
}

pub fn erase_block(offset: u32) -> KResult<()> {
    if offset as usize % BLOCK_SIZE != 0 {
        return Err(KError::InvalidArgument);
    }
    check_range(offset, BLOCK_SIZE)?;
    let block = offset / BLOCK_SIZE as u32;
    let res = with_flash(|_fs| {
        if rom_spiflash_unlock() != 0 {
            return Err(KError::IoError);
        }
        if rom_spiflash_erase_block(block) != 0 {
            return Err(KError::IoError);
        }
        Ok(())
    });
    if res.is_ok() {
        ERASE_OPS.fetch_add(1, Ordering::Relaxed);
        WRITE_OPS.fetch_add(1, Ordering::Relaxed);
        WRITE_SECTORS.fetch_add((BLOCK_SIZE / 512) as u32, Ordering::Relaxed);
    }
    res
}
