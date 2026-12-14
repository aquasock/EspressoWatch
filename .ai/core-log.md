## 1 COMMIT Unreleased 2026-12-14T11:49:02-07:00

#### Coming From:

Archived log `archived_logs/core-log-2026-12-14T1149.tar.gz`, holding entries 1 to 99 from `bff338b` through `8b6e5d8`, archived at the operator's instruction with one entry of headroom remaining rather than at the hundred-entry ceiling.

#### Purpose:

Hand off the live project state at the second rollover of this log, so a reader starting here knows what the system does, what it is built from, and what is known to be unfinished.

#### Outcome:

EspressoWatch is EspressoOS ported to the LilyGo T-Watch Ultra (ESP32-S3, 8 MB QUAD PSRAM, 16 MB flash, CO5300 AMOLED), with the kernel and userland living in this repository and the board flashed with the entry 96 app image at `0x20000` and the regenerated partition table at `0x8000`. The console is top-justified and rendered through a vt100 parser with per-cell background, inverse, underline, italic, dim, blink and wide-cell attributes now carried through a vendored patched vt100 0.18.1 selected by `[patch.crates-io]`; panel redraw is incremental and DMA-driven, with a shared framebuffer mapping (`FBIO_MAP` 0x4607, `FBIO_PRESENT_BAND` 0x4608) reaching roughly 606 to 651 fps on the `fbanim` demo and no visible tearing. Userland process images live in a 4 MB PSRAM executable region of 32 slots at 64 KB per half (`kernel/src/mm/psram_exec.rs`, `kernel/build.rs`), `MemTotal` is 4325376 bytes with about 3.6 MB free idle and 5 of 32 slots used, and the `tui` and `tuidemo` apps built on ratatui-core fit the 64 KB text slot while full ratatui-widgets with `Layout` and `Gauge` still overflows it; a userland heap syscall 51 and libc allocator support them. A GNSS-sideband telemetry path publishes LOCATION over LXMF, Reticulum uses `reticulum-rs-core` 0.17.0 with the hand-written transport/link/lxmf/rnsh layers in `kernel/src/drivers/rns/`, and rnsh, SSH and Sideband work, with the Sideband identity in the watch allow list (`allow_mode: list`). `gpio::read` now waits for the driven pad to settle, and the 60 KB LittleFS region at `0x11000` is a declared `littlefs` data partition in `partitions.csv` alongside the six other partitions, with `layout::AUX_LFS_OFFSET` and `layout::AUX_LFS_SIZE` matching it. Verification at this point is 634 host tests passing from `python3 tools/tests/run_all.py`, an image of 2889072 bytes with sha256 `ab36ee857e68c811d2c1a42c57bcd44004bf7753bb525093ce3deebf0e8b3b9d`, and an upstream EspressoOS issue 21 discussion awaiting the author's reply on whether the memory PR should carry the 2 MB geometry he approved or the 4 MB geometry this fork now uses, plus a separate PID 1 orphan-zombie slot-leak investigation he asked for help with. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as the archival handoff the syntax defines: it identifies the archive by filename, summarizes the live project state, uses `N/A` for the stages that do not apply to a rollover, and numbers the new log from one.

#### Next Steps:

The next actionable work is the EspressoOS issue 21 follow-up once the author replies, where submitting a PR is an external publication requiring operator authorization, and the PID 1 orphan-zombie slot leak in `kernel/src/main.rs` and `kernel/src/scheduler/process.rs`, where `init_supervisor_task` drains `take_zombie_child(1)` only before `run_program("init")` returns and `reap_orphans` only reaps `parent_pid == None` so reparented background children hold PSRAM slots. Remaining open work carried forward: the clock ladder edge parked by the operator, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` at PC `0x7fab0000` seen once at boot in the prior log's entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in the prior log's entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused glass edge strips, the cursor glyph on the panel, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 96 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband allowed; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---
