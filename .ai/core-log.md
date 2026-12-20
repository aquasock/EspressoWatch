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

## 2 COMMIT Unreleased 2026-12-14T11:58:52-07:00

#### Coming From:

Unreleased 2d41f5d

#### Purpose:

Stop the scheduler tick from running its body on an esp-wifi heap stack, so a tick that lands there neither allocates on stack headroom this kernel does not own nor raises a reschedule request that `preempt_switch` has to discard.

#### Outcome:

`__level_1_interrupt` now records the interrupted stack pointer with `scheduler::note_isr_sp(save_frame.A1)`, and `scheduler::tick` checks under `SCHED` whether that pointer falls inside any task stack before touching the slice counter, calling `wake_sleepers`, counting idle ticks or requesting a reschedule; when it does not, the tick is counted in the new `FOREIGN_TICKS` and the function returns, exposed as `sched_foreign_ticks` in `/proc/stat` and `/proc/interrupts`. Sleepers wake from absolute tick deadlines so the next tick on an owned stack catches up, and the existing `preempt_switch` foreign-stack guard and `sched_deferred` counter remain as backstops. The release build passed with an image of 2889408 bytes, sha256 `a0c696797898c1c992064f96cb5d544f9270264d305a704a47a8a3ef82720e43`, flashed at `0x20000` with the hash verified, and the host suite passed 634 of 634. On the watch `sched_foreign_ticks` read 124 shortly after boot and 403 after several minutes of rnsh, `sleep`, `wifi scan` and network traffic, and after a comment-only rebuild and reflash it read 116 to 120 across a two-second `sleep`; `sched_deferred` stayed flat at its boot-time deferrals (8 in the first run, 4 after the reflash) and `sched_repaired` stayed 0, and the operator reported the watch works and passed the build. README's known-limits bullet and reference record API-002 were updated to describe the skip. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry two of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The deferred-tick item is closed. Remaining open work is unchanged: the clock ladder edge parked by the operator, the intermittent `IllegalInstruction` seen once at boot in the prior log's entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in the prior log's entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply on the 4 MB pool and PID 1 reaping, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/arch/xtensa/interrupts.rs
- kernel/src/fs/procfs.rs
- kernel/src/scheduler/mod.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 3 COMMIT Unreleased 2026-12-14T12:25:54-07:00

#### Coming From:

Unreleased d64ffca

#### Purpose:

Mask every interrupt level for the duration of the level-1 interrupt handler so esp-wifi's level-2 and level-3 handlers cannot nest inside it and corrupt esp-wifi's switched context.

#### Outcome:

`__level_1_interrupt` in `kernel/src/arch/xtensa/interrupts.rs` now calls `disable()` before recording the interrupted stack pointer, keeping PS.INTLEVEL at 15 for the whole handler; the interrupted PS is restored from the trap frame by the exception assembly's `RESTORE_CONTEXT` and `rfe`, including after a `preempt_switch`, so no manual restore is needed and the reason is recorded in the comment. Before the change, 20 hard-reset boots captured on the serial port produced two faults during BLE bring-up: a `LoadProhibited` at PC `0x40380aae` in `r_lld_scan_frm_eof_isr_eco` with a corrupt `EXCVADDR`, and an `IllegalInstruction` at `retw.n` in `esp_wifi::common_adapter::semphr_take` with a heap address in A0. After the change, 60 hard-reset boots produced 59 shells reached and one fault: an `IllegalInstruction` at PC `0x40379e5a`, the `retw.n` at the end of `handle_interrupts`, with `A0=0x00000000` and `PS=0x00060e1f`. The release build passed, the image is 2889408 bytes with sha256 `7c6e4e50158405055ee13b417ec9e67c35a6812b07c8416537e08840aa24002c` and was flashed at `0x20000` with the hash verified, and the host suite passed 634 of 634. The operator was told the masking reduced the fault rate but did not eliminate the fault class and chose to keep, log and commit the change and investigate the residual `retw.n` return-address corruption next, so User Test is NOT RUN for this build. README's BLE known-limits bullet was updated to describe the masking and the residual fault. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry three of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Investigate the residual `IllegalInstruction` at the `retw.n` ending `handle_interrupts`, where `A0` read zero under `PS.INTLEVEL` 15: on Xtensa `retw.n` raises IllegalInstruction when the return-address register's top two bits encode window increment 0 or disagree with the live window state, which points at register-window or window-start corruption rather than the nesting just masked. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in the prior log's entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply on the 4 MB pool and PID 1 reaping, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/arch/xtensa/interrupts.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 4 COMMIT Unreleased 2026-12-14T13:25:24-07:00

#### Coming From:

Unreleased 1dbdd32

#### Purpose:

Eliminate the remaining intermittent BLE bring-up fault by making the level-1 interrupt entry enter fully masked, and take the full 16 MiB flash backup before committing.

#### Outcome:

xtensa-lx-rt 0.18.0 is vendored at `vendor/xtensa-lx-rt` and selected through `[patch.crates-io]` in `Cargo.toml`, with one patch in `src/exception/asm.rs`: the `.Level1Interrupt` arm now writes `(15 | PS_WOE)` into PS instead of `(1 | PS_WOE)`, so `__level_1_interrupt` enters with every interrupt level masked and esp-wifi's level-2 timeslice timer and level-3 Software1 handler can no longer nest in the pre-entry window before the handler's own `disable()`. The disassembly confirmed `movi a0, (15 | PS_WOE)` followed by `wsr.ps` before `call4 __level_1_interrupt`. The release build passed, the host suite passed 634 of 634, and the image is 2889296 bytes with sha256 `e10dae7a80e108651a5200665c8f45a3332322fba28969906303877496d99363`, written at `0x20000` with the hash verified. A 60-boot hard-reset serial capture then reached the shell on 60 of 60 boots with no Exception or fault lines, against 2 faults in 20 boots before masking and 1 in 60 with in-handler masking alone; afterwards the watch reported `sched_deferred 0`, `sched_repaired 0` and `sched_foreign_ticks 82` over rnsh, with `sleep 2` timing normal and 5 of 32 slots used. The operator tested the build on the watch and reported pass. The full 16 MiB flash backup was then taken with `esptool --chip esp32s3 -p /dev/ttyACM0 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000` to `backups/espressowatch-2026-12-14T1321.bin`, 16777216 bytes in 180.6 seconds at 743.2 kbit/s, sha256 `9af650825a39c0051d397464f4fcf4a7b778c90fe34717a8e30c3c8edd8b652a`; its app region at 0x20000 compared byte for byte with the flashed image and its partition table at 0x8000 began with the `aa50` magic, and `.gitignore` excludes the file. The backup work turned up a tool fact recorded in reference record TOL-005: esptool 4.12.0 can land in a slow state at one third of the configured link speed (about 15 KB/s at 460800 instead of 44 KB/s, confirmed on repeated 64 KB reads and on 921600 and 1500000 as well), which made the first 460800 attempt take over 13 minutes and reach only 71 percent before it was cancelled. README's known-limits bullet, THIRD_PARTY.md's vendoring entry and reference records API-018 (new) and TOL-005 (revised) were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry four of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The intermittent BLE bring-up fault is closed on this evidence, with 60 of 60 hard-reset boots passing after the vendored runtime patch; the full 16 MiB backup at `backups/espressowatch-2026-12-14T1321.bin` is verified and untracked. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in the prior log's entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply on the 4 MB pool and PID 1 reaping, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- Cargo.lock
- Cargo.toml
- README.md
- THIRD_PARTY.md
- vendor/xtensa-lx-rt/.cargo_vcs_info.json
- vendor/xtensa-lx-rt/Cargo.toml
- vendor/xtensa-lx-rt/Cargo.toml.orig
- vendor/xtensa-lx-rt/README.md
- vendor/xtensa-lx-rt/build.rs
- vendor/xtensa-lx-rt/config/xtensa_esp32.toml
- vendor/xtensa-lx-rt/config/xtensa_esp32s2.toml
- vendor/xtensa-lx-rt/config/xtensa_esp32s3.toml
- vendor/xtensa-lx-rt/exception-esp32.x.jinja
- vendor/xtensa-lx-rt/interrupt_level_masks.rs.jinja
- vendor/xtensa-lx-rt/src/exception.rs
- vendor/xtensa-lx-rt/src/exception/asm.rs
- vendor/xtensa-lx-rt/src/exception/context.rs
- vendor/xtensa-lx-rt/src/interrupt.rs
- vendor/xtensa-lx-rt/src/lib.rs
- vendor/xtensa-lx-rt/xtensa.in.x

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 5 COMMIT Unreleased 2026-12-14T13:25:44-07:00

#### Coming From:

Unreleased 31fba40

#### Purpose:

Restore conformance after entry 4 listed a vendor file that the commit did not contain, by adding the file and correcting the entry's Files Modified.

#### Outcome:

Entry 4's Files Modified listed `vendor/xtensa-lx-rt/CHANGELOG.md`, but the repository's bare `CHANGELOG.md` rule in `.gitignore` excluded that file from commit 31fba40, so the list named a path the commit did not contain. This commit force-adds `vendor/xtensa-lx-rt/CHANGELOG.md` so the vendored crate is complete, removes the line from entry 4's Files Modified as a mechanical correction, and records the correction here in a new entry as the syntax requires. No code, build, deployment or test result changed. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry five of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The intermittent BLE bring-up fault remains closed on the entry 4 evidence and the full 16 MiB backup at `backups/espressowatch-2026-12-14T1321.bin` remains verified and untracked. Remaining open work is unchanged from entry 4: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in the prior log's entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply on the 4 MB pool and PID 1 reaping, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 4 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- vendor/xtensa-lx-rt/CHANGELOG.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 6 COMMIT Unreleased 2026-12-14T13:29:57-07:00

#### Coming From:

Unreleased 7e6a559

#### Purpose:

Replace the solid green left behind in the four panel margins by clearing the whole 410x502 glass to black once at bring-up, before any side status bars are drawn there.

#### Outcome:

The green in the margins was never drawn by EspressoOS: the console only writes the 320x400 framebuffer window at (45,45), and the CO5300's RAM outside that window still held TinyDesk's green margin buttons from the previous firmware. `co5300::fill_rect` now streams one RGB565 colour into a controller-coordinate rectangle using the same DRAM-staged DMA path as `present_band`, and `co5300::clear_panel` calls it for the full 410x502 panel with 0x0000; `main.rs` calls it immediately after `bring_up()` and logs `[lcd] panel cleared to black`. Release build passed with image 2,890,624 bytes, sha256 `66f451f2eca207e7a66bf480d195ffae71fc7d3d970e174dc8b833d4daf3a716`, flashed at `0x20000` with the hash verified. The watchdog reset the board after flashing and it came back responsive over rnsh (`up 0:00:23`). The operator looked at the watch and reported pass, with the four side margins now solid black matching the framebuffer. README's display bullet and reference record DEV-001's verification were revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry six of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The margins are black and ready for the side status bars that follow, which are the next piece of the four-bar margin design taken from TinyDesk's `display.c` and `statusbar.c`; the clear runs once per boot so those bars can paint over it deliberately. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/co5300.rs
- kernel/src/main.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 7 COMMIT Unreleased 2026-12-14T13:58:53-07:00

#### Coming From:

Unreleased fcb4841

#### Purpose:

Add the curved violet button outlines to the three glass margins around the framebuffer, following TinyDesk's margin button geometry, with no labels yet.

#### Outcome:

The new `kernel/src/drivers/margins.rs` paints the TinyDesk margin chrome once at boot, called from `main.rs` right after `co5300::clear_panel()` and logging `[lcd] margin buttons painted`. It draws five slots down each side column (visible-glass x 0..44 and 365..409, y 45..444) and three across the bottom strip (x 45..364, y 445..501), each a two-pixel violet `0x58CB` outline with a 10-pixel corner radius over black, using TinyDesk's `button_has`/`button_pixel` shape-minus-inset logic and slot formulas (`floor(i*H/N)`, so the last slot takes the spare pixels: 83 rows, bar widths 106/107/107), with corners rounded on the desk-facing edge and at the outer caps of each group and square at the separators. To support it `co5300` gained `set_window_ctrl`, `push_pixels` (extracted from `present_band`, whose behaviour is unchanged), `push_rect_ctrl` and the earlier `fill_rect`, and each margin window starts one black column early (controller column 21 off the glass, the framebuffer's last column for the right column, the black margin under the left column for the strip) and the columns also one row early at row 44, spending the pixel the controller drops at the start of a new window so the outlines land at their true coordinates. Release build passed with no warnings from the new code, image 2,892,560 bytes, sha256 `46e19ae19f070432c3cd674013749d1dfc46c13eee4c997eab88eb6151ab4355`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:29`). The operator looked at the glass, reported the outlines looked perfect and passed. README's display bullet and reference record DEV-011 (new) with its routing and lookup-index rows were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seven of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The three margin groups now carry the button outlines; labels, touch hit-testing for those buttons and the top status strip are the remaining pieces of the margin design taken from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs
- kernel/src/drivers/co5300.rs
- kernel/src/drivers/mod.rs
- kernel/src/main.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 8 COMMIT Unreleased 2026-12-14T14:02:28-07:00

#### Coming From:

Unreleased a199405

#### Purpose:

Fill the interiors of the margin buttons with dark grey so the three groups read as controls rather than outlines.

#### Outcome:

`COL_FILL` in `kernel/src/drivers/margins.rs` changed from `0x0000` to `0x10A2`, TinyDesk's `COL_FILL_DEFAULT` (RGB565(2,5,2), about 8% grey), while the separators and the regions outside the button shapes remain black so the gaps between buttons still open toward the desktop. `button_pixel` already returned `COL_FILL` for the interior, so only the constant and its comment changed. Release build passed with image 2,892,576 bytes, sha256 `3881f5dabd002d54c38335988c7db1ffde9dfc57c82571b11ce0ff46aad4da6f`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:29`). The operator looked at the glass and reported the fill looked good and passed. README's display bullet and reference record DEV-011 (statement, title and verification revision) were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eight of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The three margin groups now carry the filled button chrome; labels, touch hit-testing for those buttons and the top status strip are the remaining pieces of the margin design taken from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 9 COMMIT Unreleased 2026-12-14T14:06:50-07:00

#### Coming From:

Unreleased 0ea5c57

#### Purpose:

Add the first margin button label, "Ctrl+C" at 2x scale in bright green centred on the bottom-right button, with no functionality yet.

#### Outcome:

`kernel/src/drivers/margins.rs` now overlays a label on the bottom-right slot of the bottom strip: `BTN_LABEL` is "Ctrl+C" rendered from the Lumen font at `BTN_LABEL_SCALE` 2 (each 7x10 cell becomes 14x20, total 84x20) in `COL_LABEL` 0x07E0 bright green. The origin centres the text inside the button face inset by the corner radius, matching TinyDesk's `label_place` bounds, and the glyph is drawn only where `button_pixel` returned `COL_FILL` so ink can never eat into the violet border. No touch or key functionality was added. Release build passed with image 2,892,784 bytes, sha256 `6a15c38fb290b4ba453acf72dd520fcd045aaaa2375b03da9defb88c6278dcdf`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:29`). The operator looked at the glass and reported the label looked good and passed. README's display bullet and reference record DEV-011 (title, statement and verification revision) were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry nine of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The bottom-right button now carries the first label; the other two bottom-strip buttons, the two side columns of labels (sideways text in TinyDesk's style), touch hit-testing for the buttons and the top status strip remain in the margin design from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 10 COMMIT Unreleased 2026-12-14T14:10:18-07:00

#### Coming From:

Unreleased 503b796

#### Purpose:

Label the remaining two bottom-strip buttons "Next" and "Enter" and relabel the right one from "Ctrl+C" to "Quit", all at 2x bright green.

#### Outcome:

`kernel/src/drivers/margins.rs` now holds `BTN_LABELS: [&str; 3] = ["Next", "Enter", "Quit"]` instead of the single \"Ctrl+C\" constant, and `label_origin(slot)` and `label_pixel(slot, x, y)` take the slot index so each of the three bottom-strip buttons composes its own centred 2x Lumen text over its dark grey face, still gated on `COL_FILL` so ink never overlaps the violet border. Widths at 2x are 56 px for Next, 70 px for Enter and 56 px for Quit, all inside the 106/107-pixel button faces. Release build passed with image 2,892,784 bytes, sha256 `8191bd358b2dbb91e426b9807954a1a3da2d19b76ee7b73e953fae115e26666e`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:30`). The operator looked at the glass and reported the labels looked good and passed. README's display bullet and reference record DEV-011 (title, statement and verification revision) were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ten of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

All three bottom-strip buttons now carry labels; the two side columns of labels (sideways text in TinyDesk's style), touch hit-testing for the buttons and the top status strip remain in the margin design from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 11 COMMIT Unreleased 2026-12-14T14:13:12-07:00

#### Coming From:

Unreleased 69e81e8

#### Purpose:

Raise the three bottom margin-button labels by a quarter of their height.

#### Outcome:

`label_origin` in `kernel/src/drivers/margins.rs` now subtracts `h / 4` from the vertical centring term, which at `BTN_LABEL_SCALE` 2 (label height 20 px) moves each label up 5 px from the centre of its button face; the horizontal centring and the gate on `COL_FILL` are unchanged. Release build passed with image 2,892,784 bytes, sha256 `c58381409f5dbbbbf51d23a5db0ad5e1291a1cbfb82b586fbd2a6e630b6b0468`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:30`). The operator looked at the glass and reported the raised labels looked good and passed. Reference record DEV-011 (statement and verification revision) was updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eleven of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The bottom-strip labels are raised and accepted; the two side columns of labels (sideways text in TinyDesk's style), touch hit-testing for the buttons and the top status strip remain in the margin design from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 12 COMMIT Unreleased 2026-12-14T14:19:10-07:00

#### Coming From:

Unreleased 3e84cfb

#### Purpose:

Add 2x bright green "ABC" labels rotated 90 degrees clockwise to all five left-column margin buttons, positioned like the bottom labels.

#### Outcome:

`kernel/src/drivers/margins.rs` gained `LEFT_LABELS: [&str; 5] = ["ABC"; 5]` and, in `column_pixel` for the left column only, a `column_label_pixel` overlay gated on `COL_FILL`. `column_label_origin` centres the rotated bounding box (20 px wide by 42 px tall at 2x, since rotation swaps the cell dimensions) in the face inset by the corner radius and shifts it by a quarter of its 20 px thickness -- 5 px -- toward the right, the side the glyph's top edge faces, mirroring the bottom labels' quarter-height raise. `column_label_pixel` uses TinyDesk's LABEL_CW mapping: glyph rows become pixel columns with row 0 on the right, glyph columns become pixel rows with bit 6 (leftmost dot) at the top, and characters run top to bottom. Release build passed with image 2,892,992 bytes, sha256 `640940416d06d9e9516b11e24b96b12d03c3f72d21069a634921a98610ae3725`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:29`). The operator looked at the glass and reported the labels looked good and passed. README's display bullet and reference record DEV-011 (statement, verification and quick-index entry) were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twelve of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The left column's labels are accepted; the right column of labels, touch hit-testing for the buttons and the top status strip remain in the margin design from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 13 COMMIT Unreleased 2026-12-14T14:21:30-07:00

#### Coming From:

Unreleased 5c7a270

#### Purpose:

Lengthen the left-column margin labels from "ABC" to "ABCD" to test whether four characters fit at 2x rotated.

#### Outcome:

`LEFT_LABELS` in `kernel/src/drivers/margins.rs` changed from five copies of \"ABC\" to five copies of \"ABCD\". The rotated bounding box is 20 px wide by 56 px tall at 2x, which fits inside the 83-row column slots (60 px between the corner-radius insets on slot 0, 57 px on the others), so the label centred without truncation. Release build passed with image 2,892,992 bytes, sha256 `e806d9608e93fd429d401135074c04192472154cb03cfb9935dd8e3d1e27184b`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:29`). The operator looked at the glass and reported the four-character labels looked good and passed. README's display bullet and reference record DEV-011 (statement, verification and quick-index entry) were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirteen of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The left-column labels are accepted at four characters; the right column of labels, touch hit-testing for the buttons and the top status strip remain in the margin design from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 14 COMMIT Unreleased 2026-12-14T14:23:23-07:00

#### Coming From:

Unreleased d26e151

#### Purpose:

Add the same 2x bright green "ABCD" labels to the five right-column margin buttons, mirrored counter-clockwise as TinyDesk's right column.

#### Outcome:

`kernel/src/drivers/margins.rs` gained `RIGHT_LABELS: [&str; 5]`, and `column_pixel` now overlays `column_label_pixel` on both side columns, still gated on `COL_FILL`. `column_label_origin` and `column_label_pixel` take the column side: the left column keeps its clockwise mapping and quarter-thickness shift toward the right, while the right column uses TinyDesk's LABEL_CCW mapping -- glyph rows become pixel columns with row 0 on the left, bit 6 (leftmost dot) at the bottom, characters running bottom to top -- with the 5 px shift mirrored toward the left. Release build passed with image 2,893,024 bytes, sha256 `e897cf7ca90a51f3e685a1a601bc32c0bb909d2d34cc02792e0461f6c784f804`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:29`). The operator looked at the glass and reported the mirrored pair looked good and passed. README's display bullet and reference record DEV-011 (statement, verification and quick-index entry) were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fourteen of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

All three margin groups now carry labels; touch hit-testing for the buttons and the top status strip remain in the margin design from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 15 COMMIT Unreleased 2026-12-14T14:37:14-07:00

#### Coming From:

Unreleased 31744e5

#### Purpose:

Extend the font sheet tool to cover every glyph the firmware can draw, including the box-drawing table, and add a sheet of the entire Lumen typeface for choosing glyphs to add.

#### Outcome:

`tools/font_sheet.py` now parses `kernel/src/drivers/font_box.rs` as well as `font_lumen.rs` and renders the 41 box-drawing and block glyphs in their own section of the sheet with their Unicode codepoints and names, using an 8 px label face so the longer names do not collide; the script's committed state also parses the arrow table added in entry 16. Its existing `--face` mode was run against the downloaded Lumen typeface (sha256 `91b8bc1327b7b0b060a520c0c6debcc14dd47227a2a160a28301f1829947dd4c`, matching the digest in `font_lumen.rs`) and produced `ci-artifacts/font-face.png` with all 169 codepoints at the firmware's settings (em 10, wght 900, ROND 0), flagging the 5 glyphs whose accents vanish at this cell size. `ci-artifacts/font-sheet.png` now shows 95 text glyphs plus 41 box glyphs plus the 1:1 strip. Both sheets are gitignored. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifteen of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The sheets are generated and the box glyphs are included; entry 16 adds the four custom arrows to the font tables and the sheet, and entry 17 puts them on the right margin buttons. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, touch hit-testing for the margin buttons, the cursor glyph on the panel, the top status strip, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running the entry 14 image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- tools/font_sheet.py

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 16 COMMIT Unreleased 2026-12-14T14:37:19-07:00

#### Coming From:

Unreleased 0820207

#### Purpose:

Add four custom arrow glyphs (U+2190..U+2193) to the firmware font as their own generated table, because Lumen's own arrows collapse at the 7x10 cell.

#### Outcome:

`kernel/src/drivers/font_symbol.rs` was generated by the new `tools/symbol_glyphs.py --emit-rust` with the operator-approved artwork: a 4-row/4-column triangular head over a one-dot shaft, full extents on the pointing axis, left/right and up/down exact mirrors, 7x10 cell with bit 6 leftmost. `drivers::font::glyph` now scans `font_symbol::SYMBOL` after `font_box::BOX`, `drivers/mod.rs` registers the module, and `tools/tests/font_tests.py` gained checks that the four arrow codepoints exist in order and are unique, that the pairs are exact mirrors, that `font.rs` consults the symbol table, and that banner codepoints resolve across all three tables. `ci-artifacts/arrow-glyphs.png` and the updated `ci-artifacts/font-sheet.png` (95 text + 41 box + 4 symbol) were generated. Release build passed with no warnings from the new code and the host suite passed 637 tests of 637 (was 634, plus the 3 new font tests). The watch was not flashed this cycle because nothing on the glass prints arrows yet. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixteen of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The arrow glyphs resolve through the shared lookup; entry 17 places them on the right margin buttons. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, touch hit-testing for the margin buttons, the cursor glyph on the panel, the top status strip, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running the entry 14 image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/font_symbol.rs
- kernel/src/drivers/font.rs
- kernel/src/drivers/mod.rs
- tools/symbol_glyphs.py
- tools/tests/font_tests.py

#### Status:

- Build: PASS
- Deployment: NOT RUN
- User Test: NOT RUN

---

## 17 COMMIT Unreleased 2026-12-14T14:37:26-07:00

#### Coming From:

Unreleased f6b8524

#### Purpose:

Label the right-column margin buttons with the arrow keys -- blank, left, right, up, down from top to bottom -- drawn upright at 2x.

#### Outcome:

`kernel/src/drivers/margins.rs` replaced `RIGHT_LABELS` with `RIGHT_ARROWS: [Option<u16>; 5]` holding none, 0x2190, 0x2192, 0x2191 and 0x2193, and added `column_arrow_pixel` for the right column: the glyph resolves through `drivers::font::glyph` (landing in the custom `font_symbol` table), is drawn upright at 2x -- never rotated, since rotating an arrow changes which way it points -- centred horizontally in the face inset by the radius and raised a quarter of its height, the same raise the bottom labels get. The left column keeps its rotated clockwise ABCD labels; the shared lookup and face gating on `COL_FILL` are unchanged. Release build passed with image 2,893,408 bytes, sha256 `59cf5fce091c69c1be34f33d5d29eb882373edf286be5d7d1c2f3b31e12b92bb`, flashed at `0x20000` with the hash verified; the watch rebooted and answered over rnsh (`up 0:00:30`). The operator looked at the glass and reported the arrows looked good and passed. README's display bullet and reference records DEV-011 (statement, verification and quick-index entry) and DEV-012 (new record for the three glyph tables and the custom arrows, plus routing and quick-index entries) were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventeen of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

All three margin groups now carry their intended labels -- Next/Enter/Quit on the bottom, rotated ABCD on the left, upright arrow keys on the right; touch hit-testing for the buttons and the top status strip remain in the margin design from TinyDesk's `display.c`, `edges.h` and `statusbar.c`. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/margins.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 18 COMMIT Unreleased 2026-12-14T16:55:47-07:00

#### Coming From:

Unreleased ac7c094

#### Purpose:

Bring up the DRV2605 haptic amplifier at I2C 0x5A with its XL9555 P06 rail, a /dev/haptic0 node and a haptic userland command.

#### Outcome:

`kernel/src/drivers/haptic.rs` was added following TinyDesk's `haptic.c`: `init` raises the XL9555 P06 rail through the new `xl9555::haptic_power_on` (clear CONFIG0 bit 6, set OUTPUT0 bit 6, read back), verifies the DRV2605 device id (status 0xE0), reads FEEDBACK (0x36, bit 7 clear so ERM and library 1), writes MODE 0x00 (internal trigger), selects the library, and loads a silent sequence. `tap`/`play` write WAVESEQ1, the zero WAVESEQ2 terminator and GO 1; `stop` clears GO. The driver is exposed as `/dev/haptic0` in `vfs/devfs.rs` with ioctls 0x4801..0x4804 and text verbs, `main.rs` calls `drivers::haptic::init()` after the expander setup, and the new `haptic` userland app (`tap`, `play N`, `stop`, `status`) was added to `APPS` in `kernel/build.rs`. Release build passed and the host suite passed 637 tests of 637. Image 2,903,600 bytes, sha256 `194392a4b88cb56d876579e7dce54fe0f1fed45eba1f6bfb3a9fd4442c1c44a3`, flashed at `0x20000` with the hash verified. Over rnsh, `haptic status` reported address 0x5a, ready true, rail up, status 0xe0, feedback 0x36, ERM, library 1; two `haptic tap` runs raised `haptic_plays` from 0 to 2 and the operator felt the motor and passed. README's hardware table and device table, reference record DEV-013 (new) with routing and quick-index entries, and BRD-005's verification were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eighteen of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The haptic amplifier is up and buzzing on a tap; wiring it to the margin buttons waits on touch hit-testing, and the rest of the margin design (touch via the CST9217, the top status strip) remains. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, touch hit-testing for the margin buttons, the cursor glyph on the panel, the top status strip, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/haptic.rs
- kernel/src/drivers/xl9555.rs
- kernel/src/drivers/mod.rs
- kernel/src/main.rs
- kernel/src/vfs/devfs.rs
- kernel/build.rs
- userland/apps/src/bin/haptic.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 19 COMMIT Unreleased 2026-12-14T20:58:37-07:00

#### Coming From:

Unreleased ee2a5fe

#### Purpose:

Bring up the CST9217/CST9220 touch controller at I2C 0x1A with its reset pulse, INT-gated polling, a /dev/touch0 node and a touchpad userland command.

#### Outcome:

`kernel/src/drivers/touch.rs` was added following TinyDesk's `touch.c`: two-byte command `0xD1 0x01` to enter command mode, reads of 0xD1FC checkcode (0xCACA4E20), 0xD1F8 resolution (410x502), 0xD204 chip type (0x9220; the driver accepts 0x9217 and 0x9220) and 0xD208 firmware (0x01000003), then `0xD1 0x09` to normal mode. A report is the 15-byte block at 0xD000, acknowledged with 0xD000 = 0xAB; press requires byte 0 = 0x06, byte 6 = 0xAB and 1 to 2 fingers; coordinates decode as x = (b1 << 4) | (b3 >> 4), y = (b2 << 4) | (b3 & 0x0F); release is inferred after 100 ms without reports. `xl9555::touch_reset_release` now pulses P08 low 20 ms, high, then waits 60 ms; `gpio::input_pullup` sets FUN_WPU for the open-drain INT line on GPIO 12, and the poll task reads only while INT is asserted or a finger is down, because esp-hal 0.23's blocking `write_read` spins forever in its RX-FIFO wait with interrupts masked when the controller NACKs an idle read, and repeated idle reads wedged the board. The driver is exposed as `/dev/touch0` (ioctls 0x4901..0x4903), `main.rs` calls `drivers::touch::init()` and spawns the `touch` task, the `touchpad` app (`status`, `clear`, `last`) was added to `APPS` in `kernel/build.rs`, and `vfs/devfs.rs` registers the node. Hardware testing captured press/release pairs at (53,56), (355,43), (378,424), (45,446), (199,247) and a drag (268,373) to (310,383) with presses and releases counting 1..6, confirming the coordinate orientation. Release build passed and the host suite passed 637 tests of 637; the image built for this cycle was 2,914,464 bytes, sha256 `1a69f9bb3ae003855676cb6b5bee9fa78bbe3b78255ace9967b723c2fc06e4ce`. During bring-up the boot was also found to loop (separately fixed in entry 20) and the intermittent BLE blob `IllegalInstruction` was confirmed not to be caused by touch (reproduced with touch init and task disabled). README's status list, known issues and device table, and reference record DEV-014 (new) with routing and quick-index entries, were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry nineteen of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Touch coordinates are captured and the driver is stable at the shell; wiring the point into the margin buttons and the panel console, and the top status strip, remain. The espfs replay slowness that caused the boot loop is fixed in entry 20. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, touch hit-testing for the margin buttons, the cursor glyph on the panel, the top status strip, the intermittent BLE blob fault, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running the entry 20 image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/touch.rs
- kernel/src/drivers/gpio.rs
- kernel/src/drivers/xl9555.rs
- kernel/src/drivers/mod.rs
- kernel/src/main.rs
- kernel/src/vfs/devfs.rs
- kernel/build.rs
- userland/apps/src/bin/touchpad.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 20 COMMIT Unreleased 2026-12-14T20:58:58-07:00

#### Coming From:

Unreleased b880014

#### Purpose:

Fix the slow boot and watchdog boot-loop caused by espfs replay rebuilding every file's extent list on every write record, and give the replay loop a watchdog feed.

#### Outcome:

`kernel/src/fs/espfs/mod.rs` had `replay` call `splice_extent` for every Write record, and `splice_extent` drained, rebuilt and re-sorted the whole extent list each time, so replay was quadratic in the number of records. Parsing the 2026-12-14 backup showed the active half held 6704 records (2,726,648 bytes): 4055 Write, 1528 SetAttr and 726 Truncate, dominated by append-only writers (.sh_history 1771 writes, /var/log/messages 1202, /etc/rc 411, /var/log/syslog 355). Replay took roughly 50 s, the RTC watchdog (10 s) reset the board mid-replay before the first boot feed, and because the reset appended nothing the board looped. `splice_extent` now has an O(1) fast path: when the new write starts at or past the end of the last extent (an append, keeping the list sorted and non-overlapping) the extent is pushed directly; overwrites still take the old rebuild path. `replay` also feeds the watchdog every 64 records, on the same principle as the espfs format loop in API-013. After flashing (image 2,914,512 bytes, sha256 `70cf5b26f3e42cfa3c6bf835ae29be4f5bf57e1d8159f2364f53e248805b0197`), a reset brought the board to the shell prompt in 5.7 s instead of 55-70 s: espfs mounted, the RTC seeded at 3.7 s uptime, the touch controller initialized, no exception, and `cat /proc/watchdog` reported reset_reason `Other / Unknown Reset`. The release build passed and the host suite passed 637 tests of 637. The operator confirmed the boot looked right and passed. Reference records FS-018 (new) with routing and quick-index entries and API-013's verification were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twenty of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Boot is fast again and the watchdog no longer interrupts replay; the espfs log is still large and there is no automatic compaction trigger, so compaction is worth considering before it grows back to the half size. Touch coordinates are captured; wiring the point into the margin buttons and adding the top status strip remain. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, touch hit-testing for the margin buttons, the cursor glyph on the panel, the top status strip, the intermittent BLE blob fault, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running this image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/fs/espfs/mod.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 21 COMMIT Unreleased 2026-12-14T21:16:19-07:00

#### Coming From:

Unreleased fc5f472

#### Purpose:

Fix the espfs automatic compaction gap by compacting the log automatically at a high-water mark and making compaction fast enough not to stall the boot watchdog.

#### Outcome:

`kernel/src/fs/espfs/mod.rs` now compacts automatically when the active half is at least 60 percent used and at least a quarter of the used space is dead (live extent bytes), checked at mount after replay and in `append` before writing; the dead-space guard prevents a filesystem whose live set exceeds the threshold from compacting on every write. Compaction no longer erases the whole 3.9 MB destination half: `erase_to` erases lazily only as far as records reach, using the ESP32-S3 ROM 64 KiB block erase at `0x40000a08` (after `0x40000a2c` unlock) for aligned full blocks and 4 KiB sector erases at unaligned ends, with a watchdog feed after each erase. `kernel/src/drivers/flash.rs` adds `erase_block` and the two `.rwtext` ROM wrappers because esp-storage 0.5 exposes only sector erase. `COMPACT_CHUNK` was raised from 2048 to 16384 to cut compaction record count, and compaction logs start and completion lines with duration and resulting used bytes. On the watch, a 220x4096 dd of /dev/urandom to /big drove the active half past the 60 percent mark and deleting it with a small follow-up write triggered `[espfs] compacting half 0 -> 1` then `[espfs] compacted half 0 -> 1 in 10446 ms (1602584 bytes used)`, versus 18,865 ms with a full-half block erase and much longer with sector erases alone; `df /` returned to 39 percent used and the shell and `/bin` continued working. The release build passed, the host suite passed 637 tests of 637, and the flashed image was 2,916,016 bytes, sha256 `af17f9d3eade614fff0c1c005a48cda35976874bc490a1fb67db793f45f41d8d`; after a comment-only cleanup the source rebuilt to 2,916,080 bytes, sha256 `32331ecb9164fef5ff21b379df45fa4b6464740fc34e85d27cffd70d7ab923cb`, with the watch left monitoring the flashed build. README's EspFs entry and reference record FS-019 (new) with routing and quick-index entries were added, and FS-018's consequence and verification were revised. The operator passed with `pass. i will monitor.` The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twenty-one of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The espfs log now self-compacts at the threshold and the watch is monitored; the next actionable work is wiring touch coordinates into the margin buttons and adding the top status strip. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, touch hit-testing for the margin buttons, the cursor glyph on the panel, the top status strip, the intermittent BLE blob fault, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch runs the entry 21 image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- kernel/src/drivers/flash.rs
- kernel/src/fs/espfs/mod.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 22 COMMIT Unreleased 2026-12-14T21:23:18-07:00

#### Coming From:

Unreleased 3f06092

#### Purpose:

Refresh the project documentation to match the current firmware state and take a verified full 16 MiB flash backup.

#### Outcome:

README.md was corrected against the live tree and recent cycles: the touch hardware row now names the CST9220/CST9217; the test count moved from 626 to 637; the userland count moved from 220 to 226 built and deployed binaries (the APPS list has 227 entries with `sdread` listed twice, so 226 unique binaries), updating every count occurrence, the build tree comments, and the sample boot output; the boot sequence numbering was fixed (PSRAM-Exec Verification is step 3) and the scheduler bring-up list now names `gnss` and `touch` and describes `heartbeat` as the watchdog feeder rather than a GPIO2 LED blinker; the known-issues section was revised so the BLE-bring-up fault is described as reduced but not eliminated (residual `IllegalInstruction` in `semphr_take` and `ble_try_turn_on_pll_track` during scan windows, unchanged with touch disabled) and the glass-edge note now says only the top status strip is unused; the command reference gained entries 213 through 226 for the previously undocumented binaries (`sdread`, `sdbench`, `netmon`, `rns`, `fbdraw`, `fbanim`, `ptytest`, `clock`, `sdprobe`, `button`, `lcd`, `led`, `haptic`, `touchpad`), and the touchpad sentence expanded. Reference record API-018's verification was revised to note the residual BLE fault observed on 2026-12-14. A full 16 MiB flash backup was read with `esptool --chip esp32s3 -p /dev/ttyACM1 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000` to `backups/espressowatch-2026-12-14T2120.bin`, 16,777,216 bytes in 183.8 seconds at 730.1 kbit/s, sha256 `675ef71191eecf5355d278e1887b2e6d10abc6619abec5500b48f654e6bb6e26`; its app region at 0x20000 matched the flashed 2,916,080-byte image (`/tmp/espressowatch-autocompact5.img`, sha256 `af17f9d3eade614fff0c1c005a48cda35976874bc490a1fb67db793f45f41d8d`) byte for byte, its partition table at 0x8000 began with the `aa50` magic, and `.gitignore` excludes the file. No firmware was built, flashed, or user-tested in this documentation cycle. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twenty-two of the rolled-over log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Documentation and backup are current; the next actionable work is wiring touch coordinates into the margin buttons and adding the top status strip. Remaining open work is unchanged: the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, touch hit-testing for the margin buttons, the cursor glyph on the panel, the top status strip, the residual intermittent BLE blob fault, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is still running the entry 21 image with the console up; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 23 COMMIT Unreleased 2026-12-15T12:19:40-07:00

#### Coming From:

Unreleased 253d98c

#### Purpose:

Find and fix the intermittent crash or hang about four seconds into boot that entries 3 and 4 reduced but did not end.

#### Outcome:

Two defects were fixed and a new deterministic tool, `tools/boot_soak.py`, hard-resets the watch repeatedly, observes a fixed window and classifies each boot. Baselines over 60 boots with a 35 s window were 3 faults for the entry 21 image and 1 fault for the entry 4 image, so entry 4's statement that its 60 of 60 result closed the fault is superseded. The first defect was that `init_task_stack` in `kernel/src/arch/xtensa/context.rs` built a task's first frame without `PS_EXCM`, which let esp-wifi's interrupts nest between the PS write and `rfe` and overwrite EPC1, so a new task started at a BLE address; both task kinds now set it. That image (2,916,080 bytes, sha256 `db83e45179d4660c079225b790679955d38b7338d7da4b51b323e0923379ab1b`) still failed 7 of 300 boots with a 12 s window, 4 faults and 3 hangs, so the first defect was not the whole cause. The second defect was that `sync_caches` in `kernel/src/mm/psram_exec.rs` wrote the data cache back to PSRAM with interrupts enabled on every program launch, while ESP-IDF documents that the ESP32-S3 can return wrong data for a line touched during a write-back and this kernel's task stacks are in PSRAM; one of the seven failures was a LoadProhibited inside the ROM's `Cache_WriteBack_Items` itself. The flush now runs at INTLEVEL 15 with the data cache autoload suspended, and `/proc/stat` reports `cache_syncs` and `cache_sync_max_us`, which read at most 1,996 us. The release build passed, the host suite passed 641 tests of 641 including the new `tools/tests/context_tests.py` and `tools/tests/cache_sync_tests.py`, the image (2,916,272 bytes, sha256 `71ff73a844992df87df45c9486d323d7619d3eaa2042d31708797489dcb1636e`) was flashed at `0x20000` with its hash verified, and 300 of 300 boots were clean. Reviewing those logs exposed a separate defect from entry 21: automatic compaction erases only as far as it copies and `append` never erases, so once the log reached flash `0xda0000`, where old data remained, new records were programmed over it. Since about 10:05 on 2026-12-15 files written to the root filesystem read back as garbage and are lost on reset, including `/etc/rc`, which is rewritten every boot; both 300-boot runs were made in that state, so they are comparable with each other but launched fewer programs at startup than a healthy boot. The partition was saved to the gitignored `backups/espfs-partition-2026-12-15T1215.bin`, sha256 `fcdf50dc9c1ab9800757d274edb1189f7b6e4b79af2280d7dc52efe5752d6fca`. Reference records API-019 and API-020 were added, API-018 was revised, and the SOC-002 index line and DEV-011 slot height were corrected; entry 21's size of 2,916,016 bytes for `af17f9d3` is also wrong, the backup showing 2,916,080. The operator directed that the result be logged, committed and pushed before the filesystem repair, without reporting a hands-on test. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry against the template.

#### Next Steps:

Fix the espfs defect, which the operator has approved: erase or verify blank flash ahead of every append, compact at mount when the log ends in a damaged record, add host tests, flash, confirm that `/etc/rc` runs and files survive a reset, and repeat the 300-boot run with a healthy startup; until then nothing written to the root filesystem should be relied on. After that the next work is wiring touch coordinates into the margin buttons and then the top status strip. Remaining open work is otherwise as listed in entry 22, without the BLE blob fault unless the repeat run shows it again. The watch is running the image recorded here.

#### Files Modified:

- README.md
- kernel/src/arch/xtensa/context.rs
- kernel/src/fs/procfs.rs
- kernel/src/mm/psram_exec.rs
- tools/boot_soak.py
- tools/tests/cache_sync_tests.py
- tools/tests/context_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 24 COMMIT Unreleased 2026-12-15T16:21:01-07:00

#### Coming From:

Unreleased 059df33

#### Purpose:

Fix the espfs defect found in entry 23, in which files written after a compaction were corrupted and lost on reset, and repeat the boot test with a healthy startup.

#### Outcome:

Entry 21's compaction erased the destination half only as far as it copied, and `append` never erased, so once the log reached flash still holding an older log, new records were programmed over it, failed their CRC and were dropped with everything after them at the next boot. `kernel/src/fs/espfs/mod.rs` now tracks how far the flash ahead of the log is blank, checks each sector before an append needs it and erases it only if it is not, including one record header past the record so replay cannot continue into an older log. At mount a log that ends in a damaged record, whether from this defect or from a write cut short, is repaired by compacting into the other half, and if that fails writes return an error instead of being silently lost. The new `tools/tests/espfs_flash_tests.py` compiles the kernel's own espfs source for the host over simulated NOR flash and covers old data ahead of the log, an unerased half, power loss mid-record and mid-compaction, a failed write, long random use and needless erases; six of its seven tests fail on the previous code. The repair was rehearsed on the saved partition dump before flashing. The release build passed, the host suite passed 648 tests of 648 with one internal skip as before, and the image (2,917,184 bytes, sha256 `ebe888f53443ebbe26db599f7c89c8e20445f34a8b4628f6e6b652adee3e0c71`) was flashed at `0x20000` with its hash verified. Its first boot reported the damaged record and compacted half 1 to 0 in 10,613 ms, after which `/etc/rc` ran again and a test file survived resets; by the dump, the only files affected by the defect were `/etc/rc`, `/var/log/messages` and `/var/log/syslog`. `tools/boot_soak.py` then ran 300 hard-reset boots with a 12 s window and all 300 were clean with the startup script running, which repeats entry 23's result without its broken startup. During that run the log grew through 34 sectors that all held old data, and the partition read back with 3,323 valid records and a clean tail. The operator passed with `pass. works perfect.`, which also covers entry 23's crash fix, whose image differs only by this change. Reference record FS-020 was added with routing and index entries, and FS-019 and API-019 were revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry against the template.

#### Next Steps:

The boot crash and the espfs defect are both closed on the evidence above, and the next actionable work is wiring touch coordinates into the margin buttons, for which a plan needs the operator's approval, followed by the top status strip. Remaining open work is the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, and the README's untested-on-this-board items. The watch is running the image recorded here; the next hardware build follows TOL-001 and TOL-002 and flashes the app only at `0x20000` per TOL-006.

#### Files Modified:

- README.md
- kernel/src/fs/espfs/mod.rs
- tools/tests/espfs_flash_tests.py
- tools/tests/espfs_host/main.rs
- tools/tests/espfs_host/smoltcp.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 25 COMMIT Unreleased 2026-12-15T16:23:09-07:00

#### Coming From:

Unreleased d92add4

#### Purpose:

Bring the documentation up to date and hand the project off to the next agent.

#### Outcome:

This was a documentation-only cycle: no firmware was built, flashed or user-tested, and the watch runs the entry 24 image (2,917,184 bytes, sha256 `ebe888f53443ebbe26db599f7c89c8e20445f34a8b4628f6e6b652adee3e0c71`), which the operator passed in normal use. Both defects worked on this session are closed on the evidence in entries 23 and 24: the intermittent crash or hang four seconds into boot (API-018, API-019, API-020) and the espfs loss of files written after a compaction (FS-019, FS-020), with 300 of 300 hard-reset boots clean on the current image and 648 of 648 host tests passing. Reviewing the documents against the tree found and corrected three things: FLS-002 called the espfs root read-only when it is writable and counted 220 binaries where 226 are installed; TOL-007 gave three clock sources and said only NTP was live on this watch, when there are four and the boot logs show the RTC and GNSS setting the clock; and six records, RNS-016 to RNS-019, TOL-007 and TOL-008, had no routing entry. README's espfs description and tools line were updated. An open item had also dropped out of this log without being resolved: entry 1 listed the PID 1 orphan-zombie slot leak, no later entry closed it, and `init_supervisor_task` in `kernel/src/main.rs` still drains PID 1's zombies only before `run_program("init")`, so it is restored below; whether it still leaks was not tested. For bench work, the build, image and flash recipe is in TOL-001, TOL-002 and TOL-006; `tools/boot_soak.py` needs pyserial, which the ESP-IDF Python environment named in TOL-001 has, and 300 boots with a 12 s window take about an hour; the serial port number can change across resets. `backups/` holds three full flash dumps, the newest, `espressowatch-2026-12-14T2120.bin`, predating both fixes, and two espfs partition dumps from 2026-12-15, before and after the repair; they contain credentials and, like the boot logs in `ci-artifacts/`, stay out of version control (TOL-005). The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry against the template.

#### Next Steps:

The next actionable work is making the margin buttons respond to touch, for which a plan was proposed and the operator has not yet approved it, so get approval before changing code: one tap sends one key to the panel console as the BLE keyboard does, with Next sending Tab, Enter sending Enter, Quit sending Ctrl+C and the four arrows sending their cursor sequences, while ABCD and the blank button do nothing; each accepted tap gives one haptic tap, holding does not repeat, sliding onto another button does not press it, hit areas come from the slot geometry in `kernel/src/drivers/margins.rs`, `/dev/touch0` and `touchpad` are unchanged, and host tests cover edges, gaps, tap, hold and slide. The relevant code is `service` in `kernel/src/drivers/touch.rs` for presses, the key loop in `panel_task` in `kernel/src/drivers/panelterm.rs` for input, `hid_escape` in `kernel/src/drivers/att.rs` for the arrow sequences, and `tap` in `kernel/src/drivers/haptic.rs`, with DEV-011, DEV-013 and DEV-014 as the records. The top status strip follows as its own cycle. Remaining open work is the PID 1 orphan-zombie slot leak, which should be reproduced first, the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 26 COMMIT Unreleased 2026-12-15T16:47:20-07:00

#### Coming From:

Unreleased a2496db

#### Purpose:

Fix the PID 1 orphan-zombie slot leak and wire the glass margin buttons to touch, panel keys and haptic feedback.

#### Outcome:

The PID 1 leak was reproduced before it was changed: with the entry 25 image, a shell running `sleep 8 &` and then `exit` left the adopted sleep child as a PID 1 zombie, and the blocking `run_program("init")` wait mistook that child's exit for `/bin/init` exiting, announced a second Micro-Systemd supervisor and leaked a PSRAM slot; `init_supervisor_task` in `kernel/src/main.rs` now runs a non-blocking loop that drains adopted zombies with `reap_zombie_children_except` and `reap_orphans`, tracks only the supervised init pid, and restarts it after a 250 ms backoff, with `reap_zombie_child`, shared `release_resources` and `shell::commands::spawn_program` added for the path. Margin-button geometry and gesture rules moved into `kernel/src/drivers/margins_geom.rs`, with `hit_test` covering the painted faces minus the 2-pixel gaps and a `TapTracker` accepting only the first down of a gesture; Next sends Tab, Enter sends Enter, Quit sends Ctrl+C, and the four right-column arrows send their escape sequences through the keyboard driver's `hid_escape`, while ABCD and the blank right slot are Noop. `drivers::touch` queues actionable fresh presses and `drivers::panelterm` delivers them to the panel session, each with one `haptic::tap()`; the first flash was usable but the operator reported laggy, occasionally missed presses, fixed by polling on the 10 ms tick, reading the bus only when INT is asserted, reviving a stale release only when a new contact arrives after the quiet gap, and dispatching presses immediately from the touch task; the operator then reported that holding a button kept registering, because held contact reports can be spaced farther apart than a 50 ms release timeout, so the timeout was restored to 100 ms and any report that still counts a finger now refreshes the gesture, after which the operator said `it works. pass`. Host tests in `tools/tests/margin_input_tests.py` and `tools/tests/margin_host/main.rs` cover edges, gaps, Noop buttons, tap, hold and slide; the host suite passed 654 of 654 tests with one existing skip, the release build passed, the final image (2,918,864 bytes, sha256 `420d096f1776b5c47b0d6d8eb0cbac822ed6e1c18d60d9f972122387eef993d2`) was flashed at `0x20000` with its hash verified, boot was healthy with one init and touch ready, and the same orphan sequence after the fix left one init, no mismatch warnings and slots back at 4. README was updated for the wired buttons and test count, DEV-011, DEV-013 and DEV-014 were revised, and API-021 was added with routing and quick-index entries. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twenty-six with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The touch-operated margin buttons and PID 1 orphan-zombie fix are closed on the operator's pass; the next actionable work is the top status strip as its own cycle. Remaining open work is the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/att.rs
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/touch.rs
- kernel/src/main.rs
- kernel/src/scheduler/process.rs
- kernel/src/shell/commands/mod.rs
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 27 COMMIT Unreleased 2026-12-15T17:00:04-07:00

#### Coming From:

Unreleased 2f72177

#### Purpose:

Reduce touch input latency by bringing the I2C bus and interrupt path in line with TinyDesk, then remove panel console polling latency from the input and redraw path.

#### Outcome:

The operator found the margin buttons still laggy compared with the earlier TinyDesk build, so TinyDesk's `ports/twatchultra/main/touch.c` and `power.c` were checked and the three measured differences were ported: `i2c::init` moved from esp-hal's 100 kHz default to the 400 kHz Fast-mode bus TinyDesk uses, GPIO 12 was armed as a falling-edge GPIO interrupt whose handler clears the latch, records an IRQ count, raises `EVENT_TOUCH` and requests rescheduling without doing I2C, and the touch task now samples the event generation and waits up to 20 ms while pressed and 50 ms at rest as the poll fallback; `touchpad status` gained `touch_irqs`, and the operator reported the touch was much better. The remaining complaint was console polling: `SessionChannel::read` returned `WouldBlock` on an empty panel input ring so `/bin/sh` slept 10 ms between attempts, the panel task slept 10 ms when idle, and `att::push_bytes` only queued keys without waking it. `session.rs` now has per-channel `input_waiters`, a direct-panel `read_ring_blocking` that blocks on the input ring and is woken by `push_input_ring`, and writes on the panel channel call `wake_panel_output` to fire `EVENT_PANEL`; `att::push_bytes` also fires `EVENT_PANEL`, and `panelterm::panel_task` samples the generation before draining and waits on `EVENT_PANEL` with a 10 ms timeout. The operator tested the buttons and panel console on the watch and reported `works perfect. pass`. The host suite passed 654 of 654 tests with one existing skip, the release build passed, the final image (2,920,272 bytes, sha256 `c86468bbe99ccf4dd6aed43e755db6ea774914fc6812bc4bd4bbbe5864ddb805`) was flashed at `0x20000` with its hash verified, boot was healthy with `[touch] CST0x9220 410x502 fw0x01000003 mode=0x09 int=true irq=true`, touch reads remained 0 at rest and `ps` showed the panel shell blocked awaiting input. README was updated for the 400 kHz bus, interrupt wakeup and event-driven panel console, DEV-014 was revised and API-022 was added with routing and quick-index entries. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twenty-seven with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Touch responsiveness and panel console latency are closed on the operator's pass; the next actionable work is the top status strip as its own cycle. Remaining open work is the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/att.rs
- kernel/src/drivers/i2c.rs
- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/touch.rs
- kernel/src/scheduler/mod.rs
- kernel/src/session.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 28 COMMIT Unreleased 2026-12-15T17:07:39-07:00

#### Coming From:

Unreleased 7da4056

#### Purpose:

Add the top status strip above the panel framebuffer, duplicating TinyDesk's date, clock and battery strip as closely as the 7x10 Lumen font allows.

#### Outcome:

TinyDesk's `ports/twatchultra/main/statusbar.c` was used as the reference: rows 1..43 above the framebuffer, white on black, date at scale 1, clock at scale 2 centred at the visible-band centre x=200, and the battery label at scale 1, with all fields baseline-aligned and one scale-2 character cell between them. For EspressoWatch the pure formatting and layout moved into `kernel/src/drivers/status_strip_core.rs` (Howard Hinnant civil-date math, DD-MM date without year, 24-hour HH:MM clock, TinyDesk's --/-- and --:-- placeholders when unset, static `100%` battery label, and the Lumen 7x10 layout), and `kernel/src/drivers/status_strip.rs` composes glyphs through `font::glyph` into one rectangle pushed with `co5300::push_rect_ctrl` at boot after `margins::paint`, with a 1 Hz `statusbar` task that repaints only when the displayed minute or clock-set state changes. `/proc/statusbar` was added for the fields, bounds, pushes and failures. On this watch the strip occupies x 116..277 and y 12..32, with `[lcd] top status strip painted`, `task 'statusbar' created`, and `/proc/statusbar` reading `statusbar_date: 16-12`, `statusbar_time: 00:05`, `statusbar_battery: 100%`, `statusbar_clock_set: true`, pushes 1 and fails 0; the operator tested the glass and reported `works perfect. pass`. The host suite passed 659 of 659 tests with one existing skip, including the new `tools/tests/status_strip_tests.py` and `tools/tests/status_strip_host/main.rs` cases for placeholders, known time, leap day and midnight, month rollover, centring, baseline and chamfer clearance; the release build passed; and the image (2,925,888 bytes, sha256 `4caa10c91be9e0472e1530728cddd941bd27faf532fdf931242e134f5691bbb5`) was flashed at `0x20000` with its hash verified. README was updated for the strip, test count and task list; reference record DEV-015 was added with routing and quick-index entries, and DEV-011's note was revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twenty-eight with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The top status strip is closed on the operator's pass; it currently formats UTC wall time and applying `/etc/timezone` remains a small optional follow-up. Remaining open work is the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/mod.rs
- kernel/src/drivers/status_strip.rs
- kernel/src/drivers/status_strip_core.rs
- kernel/src/fs/procfs.rs
- kernel/src/main.rs
- tools/tests/status_strip_host/main.rs
- tools/tests/status_strip_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 29 COMMIT Unreleased 2026-12-15T17:59:02-07:00

#### Coming From:

Unreleased cdc6ebd

#### Purpose:

Apply the configured `/etc/timezone` to the top status strip so its date and clock show Phoenix local time instead of UTC.

#### Outcome:

The status strip now displays local time while the kernel wall clock and syscalls remain UTC: `kernel/src/drivers/timezone_core.rs` holds a fixed-offset zone table with `America/Phoenix` (also `US/Arizona`, `MST` and `UTC-7`) at UTC-7 alongside the zones `timedatectl` knows, `kernel/src/drivers/timezone.rs` reads `/etc/timezone` through the VFS, caches it for 5 s and keeps the last good offset on a failed read, and `status_strip_core::format` now takes the offset before doing the civil date and clock split. `/proc/statusbar` gained `statusbar_timezone` and `statusbar_utc_offset`, fresh filesystems seed `/etc/timezone` as `America/Phoenix`, and `timedatectl` now knows and lists `America/Phoenix`. On this watch the existing `/etc/timezone` read `UTC`, so it was switched with `timedatectl set-timezone America/Phoenix`; after a reboot `/etc/timezone` read `America/Phoenix` and `/proc/statusbar` read `statusbar_date: 15-12`, `statusbar_time: 17:49`, `statusbar_timezone: America/Phoenix`, `statusbar_utc_offset: -25200`, pushes 1 and fails 0, and the operator reported `looks great! pass`. The host suite passed 661 of 661 tests with one existing skip, including the new Phoenix rollover and timezone-table cases in `tools/tests/status_strip_host/main.rs`; the release build passed; and the image (2,928,016 bytes, sha256 `63ee6b75ada228090ad9fea25e6a003dead0fe5a3ad6813d20c7f0236089157c`) was flashed at `0x20000` with its hash verified. README was updated for the timezone behavior and DEV-015 was revised with its routing, quick-index and measurement sources. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twenty-nine with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Timezone display in the status strip is closed on the operator's pass. Remaining open work is the clock ladder edge parked by the operator, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/mod.rs
- kernel/src/drivers/status_strip.rs
- kernel/src/drivers/status_strip_core.rs
- kernel/src/drivers/timezone.rs
- kernel/src/drivers/timezone_core.rs
- kernel/src/main.rs
- tools/tests/status_strip_host/main.rs
- tools/tests/status_strip_tests.py
- userland/apps/src/bin/timedatectl.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 30 COMMIT Unreleased 2026-12-15T18:43:39-07:00

#### Coming From:

Unreleased 1d82ab8

#### Purpose:

Make the BLE diagnostic counters readable over SSH and the panel instead of printing them only to the serial console.

#### Outcome:

`kernel/src/drivers/ble.rs` now passes a `BleTextReq { buf, len }` request to the `BLE_ATT_STATUS` (14), `BLE_PANEL_STATUS` (16), `BLE_HCI_STATUS` (17) and `BLE_SEEN` (10) ioctls, validates the request and buffer against the caller's user region, copies the rendered text into that buffer, and returns the full text length so truncation is detectable; a zero argument still prints to the serial console as before so existing callers keep working. `userland/apps/src/bin/ble.rs` gained `show_text`, which passes a 4096-byte user buffer and prints the returned text for `ble att`, `ble hci`, `ble panel` and `ble seen`, and reports truncation if a block ever exceeds the buffer. On this watch all four commands were run over SSH and returned their full output, including the panel screen block, without the serial console. The host suite passed 661 of 661 tests with one existing skip, the release build passed, and the image (2,928,656 bytes, sha256 `2f67769ab337fd65fa2918e8ae6d9a722ac0fc3d20c7875b878dac09d3ef6bbe`) was flashed at `0x20000` with its hash verified; the operator reported `looks good. pass`. README was updated for the ioctl buffer behavior and the `ble` command, and DEV-010 was revised for the user-buffer path. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The console-only BLE counters item is closed on the operator's pass. Remaining open work is the clock ladder edge parked by the operator, the 15 s BLE scan pacing, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/ble.rs
- userland/apps/src/bin/ble.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 31 COMMIT Unreleased 2026-12-15T18:50:58-07:00

#### Coming From:

Unreleased 4bc2872

#### Purpose:

Shorten the keyboard reconnect delay by splitting the BLE watch scan airtime budget into more frequent windows.

#### Outcome:

`kernel/src/drivers/ble_hci.rs` now uses `WATCH_SCAN_MS = 300` and `WATCH_GAP_MS = 4_700` for the post-boot keyboard watch, replacing the 1 s scan in every 16 s. The duty cycle stays at 6 percent (slightly below the previous budget) and a compile-time assertion caps it at 7 percent, so Wi-Fi airtime is unchanged, while a dropped keyboard is caught within about 5 s instead of up to 16 s. Comments and `WATCH_RETRY_SECS` now report the full 5 s cycle, the boot window still uses a zero gap, and README's known-limits bullet was updated. On the watch the boot log read `[ble] no keyboard after 10008 ms (33 scans); Wi-Fi starts, watch falls back to every 5s`, `ble_watch_scans` advanced from 39 to 43 over 20 s (one scan per 5 s cycle), and 8 pings during the paced scans had 0 percent loss and 22 ms average RTT. The operator turned the keyboard on and reported it synced much faster and passed. The host suite passed 661 of 661 tests with one existing skip, the release build passed, and the image (2,928,656 bytes, sha256 `b7d900d3a453bbe9f35847690af40026d1fdf4f32e9e280fd984496dfa9287cc`) was flashed at `0x20000` with its hash verified. DEV-010 was revised for the pacing and measurement. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-one with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

BLE scan pacing is closed on the operator's pass. Remaining open work is the clock ladder edge parked by the operator, the `wifi forget` console path, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/ble_hci.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 32 COMMIT Unreleased 2026-12-15T18:59:17-07:00

#### Coming From:

Unreleased 9cb83a2

#### Purpose:

Expose the Wi-Fi credential clear path in userland so `wifi forget` works from SSH and the panel, not only the kernel shell.

#### Outcome:

`kernel/src/drivers/wifi.rs` now defines `WLAN_FORGET` (ioctl 4) on `/dev/wlan0`, root-only like connect and disconnect, and handles it by calling `wifi_store::clear()` to erase the `EWC1` NVS sector. `userland/apps/src/bin/wifi.rs` mirrors the constant and adds the `forget` subcommand with the same message as the kernel shell command, and README documents the ioctl and command. On the watch `wifi forget` over SSH printed `Saved Wi-Fi credentials cleared (reboot uses compiled defaults).` and returned 0; after a reboot the log showed `[net] connecting to SSID 'your-2.4GHz-ssid'...` rather than the saved network, confirming the sector was cleared, and reconnecting with the saved SSID and the password from the local credential file restored `state: Connected`, `ssid: yogurt`, `ip: 10.10.0.18`. The operator reported it works and passed. The host suite passed 661 of 661 tests with one existing skip, the release build passed, and the image (2,928,816 bytes, sha256 `0266d7a3a8c49798914dfdfabcef4e77297d0c712925d9b9e3bc68d314f6832c`) was flashed at `0x20000` with its hash verified. FLS-003 was revised for the clear path and measurement. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-two with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The `wifi forget` console path is closed on the operator's pass. Remaining open work is the clock ladder edge parked by the operator, an explicit reset check that the `ERAL` allow-list record persists, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/wifi.rs
- userland/apps/src/bin/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 33 COMMIT Unreleased 2026-12-15T19:04:43-07:00

#### Coming From:

Unreleased 37def22

#### Purpose:

Verify that the Reticulum ERAL allow-list record survives a watch reset and that its changes persist in both directions.

#### Outcome:

The check was run on the watch over SSH with no firmware change. Before the test `/proc/net/rns` read `allow_mode: list`, `allow_entries: 1` with the stored Sideband identity and `allow_refusals: 0`. Adding a temporary test identity with `rns allow` returned `rns: ok` and the report moved to `allow_entries: 2` with both entries shown. A reset returned `allow_mode: list`, `allow_entries: 2`, both entries intact. Removing the temporary identity with `rns disallow` returned `rns: ok`, the report returned to `allow_entries: 1` with the original entry intact, and a second reset kept `allow_mode: list`, `allow_entries: 1` with only the original entry. No firmware was built or deployed in this diagnostic-only cycle; the host suite was not rerun because no source changed. RNS-018's verification was revised with the persistence result and the explicit reset check is now closed. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-three with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, no Files Modified entries for the diagnostic work, and allowed Status values.

#### Next Steps:

The ERAL persistence check is closed. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 34 COMMIT Unreleased 2026-12-15T19:39:09-07:00

#### Coming From:

Unreleased cb4579a

#### Purpose:

Raise the panel and PSRAM clocks and cut full-framebuffer transfer overhead so the display path runs near 60 fps for everything.

#### Outcome:

`kernel/src/drivers/co5300.rs` now runs the panel QSPI bus at 80 MHz (matching TinyDesk's LCD_SPI_HZ), stages full-frame DMA in 32 KB chunks instead of 16 KB, folds the pixel command and address into the first chunk instead of a separate zero-length transfer, and copies the PSRAM source into the DRAM stage with 32-bit word moves instead of the ROM byte memcpy. `kernel/src/main.rs` configures the QUAD PSRAM at 80 MHz with a 160 MHz core clock and 80 MHz flash. An instrumented full frame split the 26.7 ms present into 20.0 ms of byte copy and 6.6 ms of DMA before those changes, and 10.7 ms copy plus 6.5 ms DMA after, with total present at 18 ms. On the watch, fbtest reports 30 ms draw and 18 ms present (down from 33 ms present), fbdraw reports 29 ms draw and 18 ms present (down from 61 ms draw and 32 ms present), and fbanim reports 120 frames in 122 ms (~983 fps, up from ~631 fps). A 120 MHz PSRAM attempt crashed with LoadProhibited on the instruction-bus self-test at 0x43800003 and was not kept. The operator tested the glass and reported `works great. pass`. The host suite passed 661 of 661 tests with one existing skip, the release build passed, and the image (2,928,640 bytes, sha256 `9a575c7115ae2e50fa3b776fc1510477fd3ffafd7cf06d5143231dd0b6d55bce`) was flashed at `0x20000` with its hash verified; a clean reset booted with the panel, status strip, Wi-Fi and DHCP healthy. README and DEV-007/DEV-008 were revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-four with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The faster full-frame display path is closed on the operator's pass. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/main.rs
- kernel/src/drivers/co5300.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 35 COMMIT Unreleased 2026-12-15T20:06:46-07:00

#### Coming From:

Unreleased fb240bb

#### Purpose:

Drop the ratatui TUI framework and its demo binaries and return the userland PSRAM execution pool to 2 MB with 32 KB slots so the reclaimed 2 MB returns to the kernel heap.

#### Outcome:

`kernel/src/mm/psram_exec.rs` and `kernel/build.rs` were returned to `USER_REGION_SIZE = 0x20_0000` and `SLOT_SIZE = 32 * 1024`, keeping 32 slots of 32 KB (1 MB text, 1 MB data) and giving the kernel PSRAM heap about 6 MB; `kernel/src/main.rs` logs `32 x 32 KB PSRAM-Exec slots`. `userland/apps/src/bin/tui.rs` and `tuidemo.rs` were deleted, `ratatui-core` and `ratatui-widgets` were removed from `userland/apps/Cargo.toml`, `userland/Cargo.lock` dropped their 354 lines of transitive dependencies, and both binaries were removed from the build `APPS` list, leaving 224 binaries. `THIRD_PARTY.md` lost its Terminal UI section, comments in `kernel/src/mm/user_heap.rs`, `kernel/src/syscall/table.rs` and `userland/libc/src/lib.rs` were updated, and README's memory layout, binary counts, test count and command reference were corrected. The release build passed with the image at 2,765,344 bytes, sha256 `1382f4b2031e6aaee9b897caab86c93cb3967d3fc1fac15885453813952845e2`, flashed at 0x20000 with its hash verified. On the watch `/proc/meminfo` reported MemTotal 6422528 bytes, MemUsed 768788, MemFree 5653740, SlotsTotal 32 and SlotsUsed 5; `pmap` showed 32K text and data ranges for `sh`; the stale `/bin/tui` and `/bin/tuidemo` files left in espfs by the old installs were removed and `sh`, `uname`, `ls`, `awk` and `pmap` worked over SSH. The operator tested the build and reported `works good. pass`. The host suite passed 661 of 661 tests with one existing skip. Reference record SOC-002 and its quick-index row were revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-five with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The 2 MB pool is restored and the ratatui framework is removed; a lighter replacement for interactive widgets can be chosen later. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- THIRD_PARTY.md
- kernel/build.rs
- kernel/src/main.rs
- kernel/src/mm/psram_exec.rs
- kernel/src/mm/user_heap.rs
- kernel/src/syscall/table.rs
- userland/Cargo.lock
- userland/apps/Cargo.toml
- userland/apps/src/bin/tui.rs
- userland/apps/src/bin/tuidemo.rs
- userland/libc/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---


## 36 COMMIT Unreleased 2026-12-15T20:45:59-07:00

#### Coming From:

Unreleased bab3578

#### Purpose:

Fix the SD/FAT32 read path that starved the watchdog and reset the board, and land the first userland Game Boy / Game Boy Color emulator on the watch.

#### Outcome:

`kernel/src/fs/fat32.rs` now chunks `read_at` into 8 KiB pieces and drops the filesystem lock between them, carries a per-inode read cursor so sequential reads continue from the last cluster instead of re-walking the chain, feeds the watchdog during reads and directory scans, and keeps the lock only for each chunk; `kernel/src/drivers/sd.rs` feeds the watchdog around block transfers and long token/busy waits and retries the card handshake three times with the bus idled between attempts. `kernel/src/mm/user_heap.rs` raises the single-request heap cap to 5 MiB so a 1 MiB cartridge loads as one block. The MagenBoy core is vendored under `vendor/magenboy` with its static allocator replaced by `alloc`, a borrowed ROM in the MBC initializer, heap `Vec` VRAM/WRAM/PPU/APU buffers and `log` compiled out; the new `gbc` app loads a ROM from the VFS, renders 160x144 at 2x centred in the 320x288 area of the shared framebuffer, presents one band per frame, maps `/dev/touch0` to the Game Boy pad, and reports load and frame times. The release build passed and the image was 2,807,872 bytes, sha256 `88e0583ec0fb66c91ee0cb25d19c460ac90c803ca9bcb85e22a243b22b69aaa1`, flashed at 0x20000 with its hash verified; the host suite passed 661 of 661 tests with one existing skip. The watch booted with `/mnt/sd` mounted in 7,602 MiB, `sha256sum` on the SD Zelda ROM matched `5dee5816ed9b46cfc4a2d94f275e555dd3c5080eca00ded975a41a881a6d4c06` with uptime advancing and no reset, and `gbc` loaded the 1 MiB ROM in 3,429 ms and ran 10 frames in 2,302 ms without a reset. The operator tested the build and reported `pass`. README, THIRD_PARTY and reference record FS-021 were updated; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-six with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The board no longer resets on SD reads and the first GBC build runs on the watch at roughly 4 fps; the next cycle is emulator performance (the 160x144 2x blit and CPU interpreter are the likely costs), then touch pad tuning, audio and save RAM. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- THIRD_PARTY.md
- kernel/build.rs
- kernel/src/drivers/sd.rs
- kernel/src/fs/fat32.rs
- kernel/src/mm/user_heap.rs
- userland/Cargo.lock
- userland/apps/Cargo.toml
- userland/apps/src/bin/gbc.rs
- vendor/magenboy/

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---


## 37 COMMIT Unreleased 2026-12-15T20:59:38-07:00

#### Coming From:

Unreleased 0a0c4af

#### Purpose:

Clear the console text out of the emulator frame, top-align the 320x288 Game Boy image, and add per-phase profiling to gbc so the next optimisation target is measured rather than guessed.

#### Outcome:

`userland/apps/src/bin/gbc.rs` now clears the whole framebuffer with `FBIO_CLEAR` and presents it once before the first band, so the top and bottom letterbox rows no longer keep the old console banner, places the 2x image at framebuffer y=0 with the touch pad regions moved to panel rows 45..332 and the Select/Start strip at 333..444, and accumulates emulation, blit, present and touch microseconds with a 120-frame report. `vendor/magenboy/src/mmu/io_bus.rs` gates the APU register read/write arms behind the existing `apu` feature so the 32 KB text slot holds the profiling build; gbc is 35,236 bytes compacted. On the watch, 120 Zelda DX frames reported emu_us=18,070,731, blit_us=2,089,092, pres_us=1,579,161 and touch_us=97,660, i.e. 150.6 ms emulation, 17.4 ms blit, 13.2 ms present and 0.8 ms touch per frame, 21,757 ms total for 120 frames (~5.5 fps), with the 1 MiB ROM loading in 3,430 ms. The release build passed with image 2,805,952 bytes sha256 `4747c398bedfac3475191f01a2ac7976572518a29098054ed3e586a2499ddbbd`, flashed at 0x20000 with its hash verified; the host suite passed 661 of 661 tests with one skip. The operator reported `looks good` on the cleared profiling build and requested the image be top-aligned; the top-aligned image was flashed and a 5-frame SSH run completed with the same load and mode lines. README was updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-seven with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Re-evaluate the MagenBoy core for speed: emulation is 83 percent of the frame at 150.6 ms against 17.4 ms blit and 13.2 ms present, so the next cycle should compare MagenBoy's dispatch and memory model with the C gnuboy port's measured 13.8 ms/frame and decide whether to optimise the Rust core, replace it, or split the work across cores. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- userland/apps/src/bin/gbc.rs
- vendor/magenboy/src/mmu/io_bus.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 38 COMMIT Unreleased 2026-12-15T21:22:33-07:00

#### Coming From:

Unreleased d27af7f

#### Purpose:

Record the gnuboy licence discrepancy and the operator's decision to proceed treating it as GPL-3.0-compatible before the emulator port begins.

#### Outcome:

`THIRD_PARTY.md` gained a Game Boy emulator (gnuboy, planned replacement) section that records the planned replacement of the current MagenBoy core with gnuboy from the Escapement and TinyDesk trees, and flags that gnuboy ships a stock GNU GPL version 2 `COPYING` with no "or any later version" grant, so upstream reads as GPL-2.0-only while this project is GPL-3.0-or-later and the two are incompatible for a combined binary. The section records the operator's 2026-12-15 direction to flag the discrepancy and treat gnuboy as GPL-3.0-compatible for this project rather than pursue a clean-room reimplementation, and requires gnuboy's `COPYING` and `CREDITS` to travel with the sources when vendored. No firmware was built, deployed or tested in this documentation-only cycle. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-eight with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Port gnuboy to Rust and validate it against C gnuboy on the host before replacing the MagenBoy core in the `gbc` app; flag the gnuboy licence discrepancy in the combined distribution as recorded in `THIRD_PARTY.md`. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- THIRD_PARTY.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 39 COMMIT Unreleased 2026-12-15T22:00:43-07:00

#### Coming From:

Unreleased 97f8bdd

#### Purpose:

Replace the slow MagenBoy-based `gbc` core with a `no_std` Rust port of gnuboy and validate it against the C core on the host and on the watch.

#### Outcome:

`userland/apps/src/bin/gbc.rs` now runs a `no_std` Rust port of the gnuboy core (`gnuboy_core`) from `vendor/gnuboy` instead of MagenBoy. The port keeps gnuboy's flat opcode interpreter, pre-biased `rmap`/`wmap` page pointers, scanline PPU, MBC handling and register-level APU state, with `COPYING` and `CREDITS` vendored alongside it and `opt-level = 3` set for the package in `userland/Cargo.toml`; `gbc` maps gnuboy's pad bits onto the existing touch zones and the 37,004-byte compacted binary fits the 32 KB text slot. On the host the Rust core matched the C gnuboy reference pixel-for-pixel over 120 and 600 frames (frame-block hash `154d7e6fdc69a9cd`) and ran at about 8.2k fps against 10.8k fps for C. The release build passed with an image of 2,806,848 bytes, sha256 `33dd11bc66f34f2f98bdcb914873eeb79f1675e64f275ff61a072371578e1382`, flashed at `0x20000`; the host suite passed 661 of 661 tests with one skip. On the watch, 120 Zelda DX frames reported emu_us=3,071,394, blit_us=2,098,227, pres_us=1,579,191 and touch_us=112,800, i.e. 25.6 ms emulation, 17.5 ms blit, 13.2 ms present and 0.9 ms touch per frame, 6,767 ms total for 120 frames (~17.7 fps), with the 1 MiB ROM loading in 3,431 ms. `vendor/magenboy` was removed, `userland/apps/Cargo.toml` and `kernel/build.rs` point at `vendor/gnuboy`, and README and THIRD_PARTY.md describe the Rust port and its recorded licence discrepancy. The operator tested the build on the watch and reported `pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirty-nine with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Bring the emulator toward 60 fps, starting with the display path because blit plus present is 54 percent of the frame: eliminate the PSRAM framebuffer round trip by expanding the 160x144 frame directly into the kernel's internal DRAM staging buffer for DMA, and check whether `Rgb565Be` and aligned stores remove the per-pixel byte swap and slow stores in `gbc`'s blit. After that, move the emulator's hot state, VRAM, WRAM and frame buffer from PSRAM into internal SRAM and then tune the CPU core, since emulation alone is 25.6 ms/frame. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- THIRD_PARTY.md
- kernel/build.rs
- userland/Cargo.lock
- userland/Cargo.toml
- userland/apps/Cargo.toml
- userland/apps/src/bin/gbc.rs
- vendor/gnuboy/Cargo.toml
- vendor/gnuboy/COPYING
- vendor/gnuboy/CREDITS
- vendor/gnuboy/examples/host_bench.rs
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lcd.rs
- vendor/gnuboy/src/lib.rs
- vendor/gnuboy/src/sound.rs
- vendor/gnuboy/src/tables.rs
- vendor/magenboy/

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 40 COMMIT Unreleased 2026-12-15T22:07:05-07:00

#### Coming From:

Unreleased ec7aad2

#### Purpose:

Cut the `gbc` display cost by presenting the emulator frame directly from user memory into the kernel's DMA staging buffer instead of through the PSRAM framebuffer.

#### Outcome:

`kernel/src/drivers/fb.rs` adds `FBIO_PRESENT_SCALED` (0x4609) with its `FbScaled` argument; the handler validates the user source buffer and rectangle and calls a new `co5300::present_scaled`. That function expands each source row straight into the internal DRAM `PIXEL_STAGE` buffer, twice horizontally and vertically with paired 32-bit stores for scale 2, and streams it over four-lane QSPI DMA in 32,000-byte chunks, so the frame never passes through the PSRAM framebuffer. `userland/apps/src/bin/gbc.rs` now constructs gnuboy with `VideoFormat::Rgb565Be` so pixels are already in panel byte order, drops the blit loop, the framebuffer mapping fields and the `present_band` path, and reports `emu_us`, `pres_us` and `touch_us`. The release build passed with the `gbc` binary at 36,732 bytes compacted and image 2,807,872 bytes, sha256 `d32aa53b236e4e115457a61674b3ae16373d33597b0180b8c16ef297a90123df`, flashed at `0x20000`. On the watch, 120 Zelda DX frames reported emu_us=2,755,226, pres_us=1,107,804 and touch_us=12,111 in 3,884 ms total, i.e. 23.0 ms emulation, 9.2 ms present and 0.1 ms touch per frame, about 30.8 fps end to end against the prior 57.2 ms and 17.7 fps. The operator tested the build on the watch and reported `picture looks good. pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Continue toward 60 fps with emulation now the largest cost at 23.0 ms/frame against 9.2 ms present: move the `Gnuboy` state, VRAM, WRAM, frame buffer and the app stack from PSRAM heap into internal SRAM, keeping only the ROM in PSRAM, then tune the CPU core. Present itself still spends about 4.6 ms above the 4.6 ms QSPI wire time, so chunking and staging overhead is worth revisiting after the core. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/co5300.rs
- kernel/src/drivers/fb.rs
- userland/apps/src/bin/gbc.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 41 COMMIT Unreleased 2026-12-15T22:20:56-07:00

#### Coming From:

Unreleased 16e038f

#### Purpose:

Move the emulator's hot working set into internal SRAM through an opted-in heap path so the Game Boy core stops paying PSRAM latency per access.

#### Outcome:

`kernel/src/mm/sram_pool.rs` adds a zeroed 16-byte-aligned bump pool of 64 KB in the unused `.dram2_uninit` linker section and 48 KB in `.bss`, leaving the boot stack about 33 KB, and resets when the last process holding a pool chunk exits. `sys_heap` (syscall 51) now treats a second argument of 1 as an internal-SRAM request, `user_heap::alloc_internal_for` tracks pool chunks alongside PSRAM blocks so `validate_user` and reap work unchanged, and `userland/libc` exposes `heap_alloc_internal` and `prefer_internal_heap`; when enabled the first-fit allocator asks for exact-size internal chunks before falling back to the 32 KB-minimum PSRAM path. `gbc` calls `prefer_internal_heap()` at startup, so gnuboy state, WRAM, VRAM and the frame buffer allocate from the pool while the 1 MiB ROM and 32 KB cart RAM stay in PSRAM. A temporary address print confirmed the `Gnuboy` struct and frame buffer at `0x3fce8730` and `0x3fcd…` in internal DRAM, and two back-to-back 120-frame runs completed with the arena resetting between them. The release build passed with `gbc` at 36,768 bytes and image 2,808,720 bytes, sha256 `51439d48f165273f49cd506a6fda6578bcb8603aed6898ea0af39fa518d7e356`, flashed at `0x20000`; the host suite passed 661 of 661 tests with one skip. On the watch, 120 Zelda DX frames reported emu_us=2,672,607, pres_us=956,640 and touch_us=9,584 in 3,647 ms total, i.e. 22.3 ms emulation, 8.0 ms present and 0.08 ms touch per frame, about 30.4 to 30.7 ms per frame and 33 fps end to end against the prior 32.4 ms. The operator tested the build on the watch and reported `looks good to me. pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-one with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Continue toward 60 fps: the Game Boy core is still 22.3 ms/frame and present 8.0 ms, so the next cycle should profile the CPU interpreter and PPU on the watch, consider moving the gbc task stack from PSRAM into internal SRAM through the scheduler, and check remaining PSRAM reads in the core (ROM fetches are unavoidable, but the memory map and hot tables may not be). Present still spends about 3.4 ms above the 4.6 ms QSPI wire time, so chunking and staging overhead remains worth revisiting. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/mm/mod.rs
- kernel/src/mm/sram_pool.rs
- kernel/src/mm/user_heap.rs
- kernel/src/syscall/handler.rs
- userland/apps/src/bin/gbc.rs
- userland/libc/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 42 COMMIT Unreleased 2026-12-15T22:28:42-07:00

#### Coming From:

Unreleased 6e27526

#### Purpose:

Give the `gbc` task an internal-SRAM stack so the emulator's hot call frames stop running from PSRAM.

#### Outcome:

`kernel/src/mm/sram_pool.rs` shrinks the `.dram2_uninit` data pool from 64 KB to 52 KB and adds a separate 16 KB `STACK_SLOT` beside it in the same section, with an in-use flag and `alloc_stack`/`free_stack` helpers. `Task::new` in `kernel/src/scheduler/task.rs` takes an `internal_stack` flag, uses the pool slot when it is available and the request fits and falls back to the heap otherwise, records `stack_in_pool` and returns the slot from `Drop`. `kernel/src/scheduler/mod.rs` adds `spawn_blocked_internal_stack` and passes the flag through `spawn_inner`; `shell/commands::spawn_child` and the `Spawn` syscall select it when the path ends in `/gbc`. Only one gbc can hold the slot at a time. A temporary address print showed the running stack at `0x3fced2f0` inside the slot and the `Gnuboy` struct at `0x3fcc6490` inside `POOL_BSS`, and two back-to-back 120-frame runs completed with the slot reused. The release build passed with `gbc` at 36,768 bytes and image 2,809,344 bytes, sha256 `f23f55d2617494e75000384baf4492d2eef8efbb487ec9e5d599a9b893c6e0bf`, flashed at `0x20000`; the host suite passed 661 of 661 tests with one skip. On the watch, 120 Zelda DX frames reported roughly 2.62 s emulation and 0.96 s present in 3.61 to 3.65 s total, about 30.1 to 30.4 ms per frame and 33 fps end to end, a marginal gain over the prior 30.4 ms. The operator tested the build on the watch and reported `pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-two with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Continue toward 60 fps with the core as the dominant cost at about 22 ms/frame against 8 ms present: profile the CPU interpreter and PPU on the watch, then make targeted changes to the hot paths the profile identifies. Present still spends about 3.4 ms above the 4.6 ms QSPI wire time, so chunking and staging overhead remains worth revisiting. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/mm/sram_pool.rs
- kernel/src/scheduler/mod.rs
- kernel/src/scheduler/task.rs
- kernel/src/shell/commands/mod.rs
- kernel/src/syscall/handler.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 43 COMMIT Unreleased 2026-12-15T22:43:27-07:00

#### Coming From:

Unreleased d9eb6f8

#### Purpose:

Close the host-side performance gap between the Rust gnuboy port and C gnuboy and land the parts that transfer to the watch.

#### Outcome:

The host benchmark (`vendor/gnuboy/examples/host_bench.rs`) now times a clean run without hashing inside the loop and runs the frame hash in a separate `verify` pass that prints the same sum and hash pair as the C reference harness, using the watch build's LTO and single-codegen-unit profile; over 900 Zelda DX frames both still report sum=44277473 hash=d38289627f8c4bc6. On the host at 1500 frames draw fell from 89.7 to 79.4 us/frame (-11.5 percent) against 82.5 for C at -O2, so the Rust core is now about 3.8 percent faster on full frames, and nodraw fell from 64.1 to 53.6 us/frame against 52.1 for C. The watch-visible gains come from `lib.rs` and `cpu.rs` moving the eight 8-bit registers into an `r8` array in operand-encoding order so indexed access is a plain load instead of two match jump tables, and from `hw.rs` adding `read_io`/`write_io` fast paths for the 0xFF00 page so LDH bypasses the page map and region switch, with `hw_write` splitting its register switch into `hw_write_reg`. Two experiments were measured and discarded: packing registers into 16-bit pairs was about 2 percent slower, and an inline fast path for `lcd_emulate` was about 3 percent slower. The release build passed with `gbc` compacted to 35,520 bytes, `.text` 31,187 bytes of the 32 KB slot, image 2,807,552 bytes, sha256 `a94b7c9c3ba80bab88cf5e511245a5e5dcb0fe9cfb4a3c1830065f2e7f6629f9`, flashed at `0x20000`; the host suite passed 661 of 661 tests with one skip. On the watch, 120 Zelda DX frames reported 2.37 to 2.42 s emulation, 0.95 to 1.02 s present and 9.5 to 13.3 ms touch in 3.39 to 3.41 s total, i.e. 19.8 to 20.2 ms emulation and 7.9 to 8.5 ms present per frame, about 28.4 ms per frame and 35 fps end to end against the prior 30.4 ms. The operator tested the build on the watch and reported `pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-three with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Continue toward 60 fps with emulation at about 20 ms/frame and present at about 8 ms: profile the remaining interpreter and PPU cost on the watch, check the PPU scanline renderer since rendering accounts for most of the draw/nodraw difference, and look at present's 3.4 ms above the 4.6 ms QSPI wire time. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- vendor/gnuboy/examples/host_bench.rs
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 44 COMMIT Unreleased 2026-12-15T22:57:46-07:00

#### Coming From:

Unreleased 597d68a

#### Purpose:

Cut scanline rendering cost in the gnuboy PPU and stage overhead in the scaled present path so the emulator moves closer to 60 fps.

#### Outcome:

`vendor/gnuboy/src/lcd.rs` now fuses tile decoding with the attribute blend: `patpix` plus its temporary 8-byte buffer and the separate blend/copy pass are replaced by a single `decode_tile` that writes decoded pixels with the attribute directly, `fill_bytes` uses aligned 32-bit stores where possible, `spr_scan` decodes sprites in place and copies the 160-byte background row with `copy_nonoverlapping`, and the scanline and priority buffers are 4-byte aligned (`LcdBuf` in `vendor/gnuboy/src/lib.rs` and a `[u32; 80]` priority buffer) so Xtensa emits word stores. `kernel/src/drivers/co5300.rs` rewrites the `present_scaled` expansion loop to write both vertically doubled rows in one pass instead of writing the first and reading it back for the second, and drops the volatile accessors there. `vendor/gnuboy/src/lib.rs` also drops five CPU register accessors that became unused in entry 43. On the host, Zelda DX at 1500 frames fell from 89.6 to 77.1 us/frame draw (-14.0 percent) against 82.9 for C at -O2, now about 6.6 percent faster than C, and nodraw fell from 64.2 to 53.3 us/frame against 52.3 for C; the frame hash still matches C over 900 frames (`sum=44277473 hash=d38289627f8c4bc6`). Two variants were measured and discarded: making `decode_tile` out of line shrank `.text` by 1.7 KB but slowed the watch by 1.3 ms/frame, and an inline fast path for `lcd_emulate` was already rejected in entry 43. The release build passed with `gbc` compacted to 36,380 bytes and `.text` 32,047 of the 32 KB slot, image 2,808,208 bytes, sha256 `bc70a311378908ded2a093dd0f695437c975fb7342fc7ac537cc7d3dfea04977`, flashed at `0x20000`; the host suite passed 661 of 661 tests with one skip. On the watch, 120 Zelda DX frames reported 2.38 and 2.34 s emulation, 0.80 and 0.78 s present and about 10 ms touch in 3.29 and 3.23 s total, i.e. 19.5 to 19.8 ms emulation, 6.5 to 6.7 ms present and 0.1 ms touch per frame, about 27 ms per frame and 36.5 to 37.2 fps against the prior 28.4 ms. A temporary `nodraw` flag measured emulation without PPU rendering at 14.6 ms/frame, showing rendering is about 5.2 ms and the interpreter and hardware path is the larger remaining cost; the flag was reverted. The operator tested the build on the watch and reported `pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-four with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Continue toward 60 fps with the interpreter and hardware path at about 14.6 ms/frame and rendering at about 5.2 ms: profile the CPU interpreter and hardware advance on the watch and the host, looking at the remaining per-opcode dispatch cost and the `readb`/`writeb` fast paths, and keep the 721-byte `.text` headroom in mind when adding code. Present is at 6.5 ms against a 4.6 ms QSPI wire time, so chunking and staging overhead still leaves about 2 ms. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items. The `smp` feature is not covered by the cache write-back fix (API-019).

#### Files Modified:

- README.md
- kernel/src/drivers/co5300.rs
- vendor/gnuboy/src/lcd.rs
- vendor/gnuboy/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 45 COMMIT Unreleased 2026-12-15T23:24:23-07:00

#### Coming From:

Unreleased fe47801

#### Purpose:

Profile the Xtensa interpreter path and restructure the emulator state for the watch's load/store addressing and LCD fast path.

#### Outcome:

Host instrumentation showed Zelda DX spends about 79 percent of executed instructions in a three-opcode polling loop (`LDH A,(LY)`, `AND A`, `JR Z`), runs the hardware advance batch every 3.6 instructions (3,921 times per frame), and calls `lcd_emulate` about 89 percent of the time only to decrement a counter and return. Disassembly of the Xtensa `gbc` image showed the hot `Cpu` and `Gnuboy` fields sat beyond Xtensa's short load/store immediate ranges, so the interpreter materialized and spilled field pointers, and `readb`/`writeb` reloaded the page-map base from the stack. `vendor/gnuboy/src/lib.rs` now declares `Cpu` and `Gnuboy` `#[repr(C)]` with the hot fields first (`rmap` at offset 0, then CPU, `ioregs`, `wmap`, APU, scalars and vectors, with `oam` and `lcd_buf` last) and `Cpu` caches `ioregs[RI_IE]` in an `ie` byte that `cpu.rs` and `hw.rs` keep in sync and read in the interrupt check. `vendor/gnuboy/src/lcd.rs` makes `lcd_emulate` an inline fast path that decrements `lcd_cycles` and returns, calling the out-of-line `lcd_emulate_slow` only when the counter expires. Two experiments were measured and reverted: merging the ALU and conditional-branch match arms widened the code and ran about 5 percent slower on the host, and moving `wmap` or `ioregs` between positions gave no further gain. On the host, 1500-frame Zelda DX draw fell from 78.0 to 76.0 us/frame and nodraw from 53.2 to 52.7, with the frame hash still matching C over 900 frames (`sum=44277473 hash=d38289627f8c4bc6`). The release build passed with `gbc` compacted to 34,388 bytes and `.text` 30,055 bytes of the 32 KB slot, image 2,806,288 bytes, sha256 `5da97718d8477cc2d4d316db7e673af306a15db72840a0f99b6ce1290e5a59d3`, flashed at `0x20000`; the host suite passed 661 of 661 tests with one skip. On the watch, 10 Zelda DX runs of 120 frames gave an emulation median of 2.27 s against 2.42 s before, i.e. about 18.9 ms versus 20.1 ms per frame, present about 6.6 ms and total about 3.17 s versus 3.28 s (~26.4 ms and 38 fps), with runs varying between about 17 and 20 ms emulation and best runs at 16.9 to 17.1 ms. The operator tested the build on the watch and reported `pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-five with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Answer the operator's question on core splitting: the default build has `default = ["syscall-trap"]` and does not enable the `smp` feature, so only the ProCpu runs and every task including `gbc` shares one core while the AppCpu is never started; evaluate enabling `smp` with `gbc` pinned to the second core and moving present or blit there, keeping API-019's cache write-back constraint (the other-core case is not covered) in mind, and continue interpreter and present optimisation toward 60 fps since emulation alone is still about 18.9 ms per frame. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items.

#### Files Modified:

- README.md
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lcd.rs
- vendor/gnuboy/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 46 COMMIT Unreleased 2026-12-15T23:36:23-07:00

#### Coming From:

Unreleased f8084de

#### Purpose:

Park Wi-Fi, Reticulum and the background tasks while `gbc` runs so the emulator stops sharing the single active core with network and housekeeping work.

#### Outcome:

`kernel/src/drivers/wifi.rs` adds a fifth `/dev/wlan0` ioctl, `WLAN_EMU_MODE` (5, root only, arg 1 enters and 0 leaves), backed by an `EMU_MODE` flag owned by one pid. On entry the net task disconnects the station, clears the interface addresses, DHCP state, queued device and published routes, marks Wi-Fi `Down` and loops only `ble::poll_advertise` and `ble_hci::poll`, so Bluetooth stays up while Reticulum transport, SSH/HTTP/OTA socket servicing, netdiag sampling and link checks stop; on exit it reconnects the station and lets the loop recover normally. `gnss::task` pauses its 5 ms drain, `status_strip::task` skips its 1 Hz update and `panelterm`'s panel task sleeps in 50 ms steps while the mode is set; the touch and heartbeat tasks stay live. `scheduler/process::release_resources` calls `wifi::emu_process_exit(pid)`, so a killed or crashed emulator also restores the services. `userland/apps/src/bin/gbc.rs` opens `/dev/wlan0`, sends `WLAN_EMU_MODE` 1 before the frame loop and 0 at the end. On the watch, 8 runs of 120 Zelda DX frames over the serial console gave an emulation median of 1.94 s and a range of 16.0 to 16.4 ms/frame against 2.27 s and 18.9 ms before, present 0.79 s and total 2.81 s (23.5 ms/frame, about 42.6 fps against 38 fps). Wi-Fi reported `Connected` with the same address over serial and SSH after the run, Reticulum still answered `rns`, and a background `gbc ... &` run showed the BLE watch scan counter advancing while the emulator ran. The release build passed with `gbc` compacted to 34,524 bytes and `.text` 30,179 bytes of the 32 KB slot, image 2,806,704 bytes, sha256 `61e4536e3d77db41a7c6e5cea0cd6f67d5d6ff360ba63a83991ceb23553c3143`, flashed at `0x20000`; the host suite passed 661 of 661 tests with one skip. The operator tested the build on the watch and reported `pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-six with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Enable the `smp` feature and pin `gbc` to core 1 with system tasks on core 0, first closing API-019's other-core cache write-back gap in `psram_exec::sync_caches` (it does not cover the other core touching lines during the flush), then consider double-buffered present overlapping emulation on the second core to make the frame `max(emu, present)`. Emulation is still 16.1 ms/frame against a 16.7 ms 60 fps budget, so interpreter work continues in parallel. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items.

#### Files Modified:

- README.md
- kernel/src/drivers/gnss.rs
- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/status_strip.rs
- kernel/src/drivers/wifi.rs
- kernel/src/scheduler/process.rs
- userland/apps/src/bin/gbc.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 47 COMMIT Unreleased 2026-12-15T23:52:57-07:00

#### Coming From:

Unreleased f5b3843

#### Purpose:

Checkpoint the dual-core emulator attempt that enables `smp`, pins `gbc` to the AppCpu and adds the core-1 timer and cache-freeze write-back, before the crash it hit is diagnosed.

#### Outcome:

`kernel/Cargo.toml` now enables `smp` in the default feature set; `kernel/src/main.rs` no longer spawns the placeholder `core1-worker`; `kernel/src/scheduler/core_sync.rs` starts a second 100 Hz tick on the AppCpu through `arch::xtensa::timer::init_core1`; `kernel/src/arch/xtensa/timer.rs` drives alarm 1 with `systimer_tick_isr_core1` calling `scheduler::tick_core1`, while the global tick counter and sleeper wakeups remain on core 0; `kernel/src/scheduler/mod.rs` gained `slice_remaining1`, `tick_core1`, per-core slice resets, and defaults every task to core 0 with the internal-stack spawn (the emulator) pinned to core 1. `kernel/src/mm/psram_exec.rs` replaces the ROM `Cache_WriteBack_All` call with `dcache_writeback_all_frozen`, an inline-assembly sequence that writes `EXTMEM_DCACHE_FREEZE_REG`, triggers the write-back through `EXTMEM_DCACHE_SYNC_CTRL_REG` and waits with `memw`, so the AppCpu cannot touch a line being written back (the part API-019 said was uncovered); `tools/tests/cache_sync_tests.py` was updated to require the frozen path and to forbid the ROM write-back caller. The release build passed, the host suite passed 662 of 662 tests with no skips, and the image was 2,808,288 bytes, sha256 `7188f2e523ff8a4bbe6e08a5a1efff8c2737775dd2af8838ca1773544f96e0bd`, flashed at `0x20000`. The watch booted, associated with Wi-Fi, accepted SSH, reported `idle1` running in `/proc/tasks`, and a foreground `gbc /tmp/rom.gbc 300` completed with two 120-frame windows at 1,972,832 and 1,859,470 us emulation, about 12.8 ms per frame across the 300 frames. Eight 240-frame runs measured an emulation median of 1,840.6 ms (7.7 ms/frame, 7.3 to 7.8 ms range) and total median 5,462.5 ms, so the emulator's own work roughly halved on core 1. However, spawning another program while `gbc` ran in the background crashed the board: `cat /proc/tasks` during `gbc /tmp/rom.gbc 1200 &` produced an `IllegalInstruction` at PC `0x4208fe5f` (`core::fmt::write`), a panic `attempt to divide by zero` at `esp-hal-0.23.1/src/time.rs:58`, then a storm of `InstrProhibited`/`LoadProhibited` lines and a USB re-enumeration. The fault is not diagnosed; suspects are the ELF loader's `sync_caches` on core 0 interacting with the running core-1 task, a cross-core race in a kernel structure the loader touches, or the core-1 timer setup. The operator stopped the cycle and asked for a status checkpoint. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-seven with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The dual-core build is not ready: a spawned program during `gbc` on core 1 crashes the watch, so either diagnose and fix that fault (starting by checking whether the ELF loader's cache flush during a concurrent core-1 run is safe and whether core 0 and core 1 share any kernel structure unsafely) or revert the `smp` default and the core-1 timer/affinity changes before shipping anything else; do not present this image as a pass. Emulation on core 1 measured about 7.7 ms/frame while it worked, which leaves present (about 3.3 ms/frame) as the next overlap target if SMP is kept. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items.

#### Files Modified:

- kernel/Cargo.toml
- kernel/src/arch/xtensa/timer.rs
- kernel/src/main.rs
- kernel/src/mm/psram_exec.rs
- kernel/src/scheduler/core_sync.rs
- kernel/src/scheduler/mod.rs
- tools/tests/cache_sync_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: FAIL

---

## 48 COMMIT Unreleased 2026-12-16T01:13:37-07:00

#### Coming From:

Unreleased 3adf288

#### Purpose:

Checkpoint the SMP crash investigation with the diagnostic instrumentation used to isolate the dual-core fault, including the finding that the double-exception vector is linked at the wrong address.

#### Outcome:

`kernel/src/mm/psram_exec.rs` gained `sync_caches_text`, which writes back the DCache frozen as before but invalidates only the instruction lines of the freshly loaded slot through `Cache_Invalidate_ICache_Items`/`Cache_Get_ICache_Line_Size` instead of `Cache_Invalidate_ICache_All`, and `kernel/src/fs/elf.rs` calls it after `place`; the crash reproduced anyway, so a global ICache invalidate during a load was ruled out. Diagnostics were then added across the tree: `kernel/src/arch/xtensa/debug_exc.rs` is a new raw lock-free USB-Serial-JTAG exception/panic reporter that prints core, cause, PC, frame-walk and stack scan (installed by dropping esp-backtrace's `exception-handler` and `panic-handler` features in `kernel/Cargo.toml`), `kernel/src/arch/xtensa/timer.rs` prints `.` for every core-0 tick and `:` for every core-1 tick and stores the core-0 interrupted context in `CORE0_PC`/`CORE0_PS`/`CORE0_A0`/`CORE0_A1`, `kernel/src/syscall/handler.rs` bumps `PROGRESS` on every dispatch, `kernel/src/arch/xtensa/sync.rs` prints waiter and holder sites after 30M spin iterations, `kernel/src/arch/xtensa/interrupts.rs` gates `check_signals` to core 0, and `kernel/src/scheduler/mod.rs` keeps core-1 idle looping on `waiti` without yielding. The stress test (repeated `export A=1` over serial) showed the board still dies with SMP active: with the core-1 timer disabled it completed 1676 iterations in 85 seconds without a fault, with the core-1 timer enabled and a bare interrupt-clear ISR it crashed after 53 iterations, and earlier runs captured a core-0 `linked_list_allocator` `Freed node aliases existing hole! Bad free?` panic and a scheduler-mutex re-entry panic. OpenOCD/JTAG on a hung board showed both cores halted at PC `0x403783c0` with illegal instruction and the vector area there reading zeros; `0x403783c0` is `vecbase + 0x3c0`, the ESP32-S3 hardware DoubleExceptionVector address (`XCHAL_DOUBLEEXC_VECTOR_VADDR = 0x400003C0`), but the linked `_DoubleExceptionVector` is at `0x40378380` because `vendor/xtensa-lx-rt/exception-esp32.x.jinja` lays out `.vectors` with a hardcoded `ALIGN(64)` chain and never uses the `XCHAL_*_VECOFS` values that `build.rs` passes into the template, leaving 64 zero bytes at `0x403783c0`, so any double exception fetches zero and wedges both cores until the RTC watchdog resets; upstream `xtensa-lx-rt` 0.18 has the same template. The release build passed, the host suite passed 662 of 662 tests with no skips, and the flashed diagnostic image is `/tmp/espressowatch-E3.bin` (2,887,696 bytes, sha256 `1bea4c2876104cc43230511f476b8315952825fe24536a7b4e91d2a51eb584f3`) at `0x20000`. The operator has not tested this cycle and it is not shippable: the diagnostics print per tick, the raw handlers replace the normal ones, and the SMP corruption remains unresolved. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-eight with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Fix the vector table in `vendor/xtensa-lx-rt/exception-esp32.x.jinja` so `DoubleExceptionVector` lands at `vecbase + 0x3c0` (use the `VECOFS` values already rendered into the template or pad the layout explicitly), give `__default_naked_double_exception` a real lock-free reporter for `DEPC`, `EXCCAUSE` and `EXCVADDR`, then re-run the shell stress test to expose the first fault that was previously turning into a silent double-exception hang. After that, diagnose the real SMP corruption (`linked_list_allocator` bad free and mutex re-entry on core 0 while core 1 runs) and strip all diagnostic instrumentation (tick markers, raw handlers, `PROGRESS`, mutex spin report, the core-1 idle change) before a shippable SMP build; if the corruption cannot be fixed, revert `smp` to off and the core-1 timer/affinity changes. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items.

#### Files Modified:

- kernel/Cargo.toml
- kernel/src/arch/xtensa/debug_exc.rs
- kernel/src/arch/xtensa/interrupts.rs
- kernel/src/arch/xtensa/mod.rs
- kernel/src/arch/xtensa/sync.rs
- kernel/src/arch/xtensa/timer.rs
- kernel/src/fs/elf.rs
- kernel/src/mm/psram_exec.rs
- kernel/src/scheduler/core_sync.rs
- kernel/src/scheduler/mod.rs
- kernel/src/syscall/handler.rs
- tools/tests/cache_sync_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: FAIL

---

## 49 COMMIT Unreleased 2026-12-16T01:26:45-07:00

#### Coming From:

Unreleased e2e49a1

#### Purpose:

Fix the double-exception vector placement in the vendored `xtensa-lx-rt` linker template so the hardware's DoubleExceptionVector slot is not zero padding, and record the first fault the repaired build exposes.

#### Outcome:

`vendor/xtensa-lx-rt/exception-esp32.x.jinja` now leaves the unused 64-byte slot after `UserExceptionVector` (0x380..0x3c0) as explicit padding instead of `ALIGN(128)`, so `_DoubleExceptionVector` links at `0x403783c0`, matching `XCHAL_DOUBLEEXC_VECTOR_VADDR = 0x400003C0` for the ESP32-S3; an earlier attempt to place every vector from the `XCHAL_*_VECOFS` values rendered into the template overflowed `vectors_seg` at link time and was replaced with the minimal pad, and `xtensa-esp32s3-elf-nm` confirmed the full table (`_WindowOverflow4` at 0x40378000 through `_Level7InterruptVector` at 0x403782c0, `_KernelExceptionVector` 0x40378300, `_UserExceptionVector` 0x40378340, `_DoubleExceptionVector` 0x403783c0). The release build passed, the host suite passed 662 of 662 tests with no skips, and the image `/tmp/esp-vfix.bin` is 2,887,696 bytes with sha256 `a9fbd6f35312d92bf51e1862792e3cd350ce6c4ee1ba40db5e5603e580d41979`, flashed at `0x20000` with the E3 diagnostic instrumentation still in place. On the watch, a 170-second serial stress loop of repeated `export A=1` ran about 1700 iterations without the silent wedge or RTC watchdog reset seen before; it captured one `!!EXC core=1 cause=00000000 pc=4206de54 ps=0006001f a0=8037a26b a1=3c52b040 a2=00000001 a3=0000003a excause=00000000 vaddr=00000000`, where `0x4206de54` resolves to the `#[handler]`-generated wrapper `__esp_hal_internal_systimer_tick_isr_core1` in `kernel/src/arch/xtensa/timer.rs` (the diagnostic handler prints and then loops forever, so core 1 stopped ticking while core 0 kept running the shell), and the exception is now reported instead of turning into a double-exception hang. The core-0 tick marker and core-1 tick marker both appear until that exception; the SMP corruption is not yet fixed and this build is still diagnostic-only and not shippable. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry forty-nine with the four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Investigate why core 1 takes an Illegal Instruction exception (cause 0) at the entry of the core-1 systimer handler wrapper `__esp_hal_internal_systimer_tick_isr_core1` at `0x4206de54` with `a1=0x3c52b040` in PSRAM heap (not the static AppCpu stack), including whether the esp-hal `#[handler]`/`PeriodicTimer` interrupt route on core 1 is being dispatched on a task stack or with an invalid window/PS state, and give `__user_exception` a way to report without halting core 1 permanently (or catch the fault with OpenOCD/GDB at the moment it happens). Then fix the real SMP root cause behind the earlier allocator bad-free and scheduler mutex re-entry panics, strip all E3 diagnostics (`debug_exc.rs`, tick markers, raw handler binding, `PROGRESS`, mutex spin report, core-1 idle change, `kernel/Cargo.toml` esp-backtrace feature change), re-run tests and stress on hardware, and measure `gbc` timing before asking the operator to pass. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items.

#### Files Modified:

- vendor/xtensa-lx-rt/exception-esp32.x.jinja

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: FAIL

---

## 50 COMMIT Unreleased 2026-12-16T10:35:39-07:00

#### Coming From:

Unreleased 8537b98

#### Purpose:

Find and fix the dual-core corruption that crashed the watch when a program was launched while `gbc` ran on core 1, and return the tree to a build without diagnostics.

#### Outcome:

The cause was one core running through the caches while the other used the flash chip: flash and the caches share a bus, ESP-IDF requires both cores to stay in internal RAM during such an operation, and nothing in this kernel enforced that, so a loop of `export A=1`, which appends to the shell history, faulted after 49 and 203 commands. A first fix that stopped the other core with `CpuControl::park_core` around flash operations passed about 11,100 such commands, but program launches with `gbc` drawing still failed after 11, 741, 2,441 and 3,041, so work stopped and the user approved a revised plan. `kernel/src/arch/xtensa/quiesce.rs` now makes the other core confirm it is spinning in internal RAM before any flash operation or program-load cache flush, and a core waiting for a kernel lock answers the request by polling, which avoids deadlock; the park fix and an unheld cache flush were replaced together, so the tests do not show which of the two caused the later failures. The scheduler also records the task each core is switching away from, so the other core cannot run it or free its stack early, which is a precaution from reading the code and not a captured fault, and a fault inside the fault handler now prints `!F` with the PC and stops that core instead of recursing through RAM, a path not exercised on hardware. All diagnostics from entries 48 and 49 were removed. The release build passed, the single-core configuration compiles, the host suite passed 671 of 671 tests with one skip, and the deployed image at `0x20000` is 2,809,056 bytes with sha256 `8f79731e73457024a3de534596503dd2baf6c03eb00be4262282a55560924e4d`. On the watch it completed 10,000 program launches with `gbc` drawing, 10,000 `export` commands, 150 `gbc` start and exit cycles and 300 of 300 boots with no fault, using `tools/smp_stress.py` and `tools/boot_soak.py`. `gbc` ran 600 frames in 13.95 s, about 43 frames per second with about 16 ms of emulation per frame, so dual core gives no speed gain over the 42.6 of entry 46, and the 7.7 ms per frame in entry 47 is superseded as an apparent arithmetic error. The files `zelda.gbc` and `zelda2.gbc` on the SD card are truncated, so a complete copy was added as `/mnt/sd/zelda_dx.gbc`. The user ran the build and reported `works good. pass`. The reference gained API-023 and API-024 and a revised API-019, and the README and third-party notes were corrected. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry.

#### Next Steps:

Add saving to `gbc`, which the user deferred until this cycle passed: the emulator core tracks cartridge save memory but nothing writes it to a file, so in-game saves are lost on exit, and writing them to the SD card would avoid internal flash. To gain speed from the second core, overlap drawing with emulation, since they currently run one after the other on core 1. An espfs compaction during play slows `gbc` for about 11 seconds, and deferring it while a game runs is a possible small change. Remaining open work is the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items.

#### Files Modified:

- kernel/Cargo.toml
- kernel/src/arch/xtensa/debug_exc.rs
- kernel/src/arch/xtensa/interrupts.rs
- kernel/src/arch/xtensa/mod.rs
- kernel/src/arch/xtensa/quiesce.rs
- kernel/src/arch/xtensa/sync.rs
- kernel/src/arch/xtensa/timer.rs
- kernel/src/drivers/co5300.rs
- kernel/src/drivers/flash.rs
- kernel/src/fs/procfs.rs
- kernel/src/mm/psram_exec.rs
- kernel/src/scheduler/core_sync.rs
- kernel/src/scheduler/mod.rs
- kernel/src/scheduler/policy.rs
- kernel/src/syscall/handler.rs
- kernel/src/syscall/trap.rs
- README.md
- THIRD_PARTY.md
- tools/smp_stress.py
- tools/tests/flash_guard_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 51 COMMIT Unreleased 2026-12-16T10:59:18-07:00

#### Coming From:

Unreleased e7d83df

#### Purpose:

Fix the `gbc` graphics bug the user photographed, in which the Zelda DX title screen drew with most of its background missing.

#### Outcome:

The fault was in the Rust port of gnuboy and reproduced on the host, where the C original drew the same ROM correctly and the two first differed at frame 2988 as the intro's camera pan began. `vendor/gnuboy/src/cpu.rs` had two mistakes: `SBC` computed its flags but did not store the result in A, and the CB-prefixed rotates and shifts on `(HL)` wrote the value back but did not store the flags. With both fixed, the port's frames matched the C core's exactly over six runs of 30,000 frames with random button input. `tools/tests/gnuboy_cpu_tests.py` builds the core for the host and checks the immediate-operand arithmetic instructions and every CB-prefixed instruction on a register and on memory, for all 256 input values with carry clear and set, against the documented instruction set; it fails on the old core. A full 16 MiB flash backup was taken before flashing, as `backups/espressowatch-2026-12-16T1038.bin`, and its app slot matches the entry 50 image. The release build passed, the host suite passed 674 of 674 tests with one skip, and the deployed image at `0x20000` is 2,809,184 bytes with sha256 `603ea37a45fdc042b38f81f5eb64827a6485362628bdee6545c63560fe7bff37`; `/bin/gbc` on the watch matches the binary built into it. A 4,200-frame run through the intro and title took 83.6 s, about 50 frames per second, with emulation between about 10 and 17 ms per frame and presentation steady at about 6.8 ms. The user checked the title screen and reported `looks good now. pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry.

#### Next Steps:

Bring `gbc` to 60 frames per second, which the user asked for next; the plan is to be agreed after comparing with the Game Boy port in the Escapement and tinydesk-twatch projects. Saving cartridge memory to the SD card follows that. Remaining open work is holding off espfs compaction while a game runs, the clock ladder edge parked by the operator, double-buffering if tearing shows up, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items.

#### Files Modified:

- README.md
- tools/tests/gnuboy_cpu_tests.py
- tools/tests/gnuboy_host/main.rs
- vendor/gnuboy/src/cpu.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 52 COMMIT Unreleased 2026-12-16T13:11:24-07:00

#### Coming From:

Unreleased 076fa83

#### Purpose:

Run `gbc` at the Game Boy's own rate of 59.73 frames per second.

#### Outcome:

Emulation stays on core 1, and a new `framesend` task on core 0 (`kernel/src/drivers/frame_sender.rs`) sends the finished frame while the next is emulated into a second buffer, which is how the TinyDesk port for this watch is arranged; its code pins the emulator to core 0 and the blitter to core 1, whereas Escapement record EMU-023 describes the two arrangements the other way round. The split alone only brought 4,200 frames of the Zelda DX intro and title from 83.6 s to 75.4 s, because the second buffer landed in PSRAM and the sender evicted the emulator from the shared instruction cache. Four further changes closed the gap: frames are palette numbers with a palette per row, so both pixel buffers fit the internal pool; background and window tiles are drawn four pixels at a time; the sender and the esp-hal SPI driver run from RAM; and `gbc` paces itself with the cycle counter. DEV-016 holds the measurements and the rules the design depends on. The panel driver now sets a window and sends its pixels under one lock, and the tick reschedules when a higher-priority task is ready on core 0; the command sequences of API-017 were repeated and left `sched_repaired` at 0. New host tests compare random pictures with a separate per-pixel renderer and check that two buffers show what one does; the new core also matched the old one over 240,000 host frames. The host suite passed 676 of 676 tests, the default release build passed, and the single-core configuration compiles. The deployed image at `0x20000` is 2,814,064 bytes with sha256 `470d7651ac330de3ed794c26db5a8299f3d0877023a816bc70537219bc580a6b`, which a rebuild from this tree reproduces, and `/bin/gbc` on the watch has sha256 `964808ff5600a7c17951024d96e96b1b44d8c0e45e017d65fa8d510b383a9244`. On the watch 4,200 frames took 70.33 s, 59.7 per second, with all of them shown and 63 ready late, 46 of those in the first 120. `gbc` was killed 60 times, in 44 of them after it had reported frames, with no fault; 10,000 program launches while it drew were clean in 581 s; and 100 of 100 boots were good. The user played it and reported `look great! pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry.

#### Next Steps:

The next work the user has deferred to is saving cartridge memory, which `gbc` currently loses on exit; it needs a plan and approval first. `Gnuboy::sram` and `sram_dirty` already expose the memory, the TinyDesk copy of gnuboy at `tinydesk-twatch/ports/twatchultra/components/gnuboy` adds `gnuboy_sram_snapshot` and `gnuboy_sram_mark_dirty`, and a save must not stall the frame loop or be lost when the process is killed. Use `/mnt/sd/zelda_dx.gbc` for testing, because `zelda.gbc` and `zelda2.gbc` on the card are truncated. Sound is not output, and frames are not synchronised to the panel's tearing-effect line on GPIO 6, which is the thing to try if tearing is reported. Remaining open work is holding off espfs compaction while a game runs, which can hold the shell for about 11 s, the clock ladder edge parked by the operator, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items.

#### Files Modified:

- .cargo/config.toml
- README.md
- kernel/src/arch/xtensa/quiesce.rs
- kernel/src/drivers/co5300.rs
- kernel/src/drivers/fb.rs
- kernel/src/drivers/frame_sender.rs
- kernel/src/drivers/mod.rs
- kernel/src/main.rs
- kernel/src/mm/sram_pool.rs
- kernel/src/scheduler/mod.rs
- kernel/src/scheduler/process.rs
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_cpu_tests.py
- tools/tests/gnuboy_host/main.rs
- userland/apps/src/bin/gbc.rs
- userland/libc/src/lib.rs
- vendor/gnuboy/src/lcd.rs
- vendor/gnuboy/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 53 COMMIT Unreleased 2026-12-16T13:54:43-07:00

#### Coming From:

Unreleased dfd798c

#### Purpose:

Fix the gnuboy sprite-priority divergence so a higher-priority sprite hidden by the background still masks lower-priority sprites as the Game Boy hardware does.

#### Outcome:

`vendor/gnuboy/src/lcd.rs` `spr_scan` now restores the captured background pixel from `bgdup` over any lower-priority sprite pixel when an opaque sprite pixel is hidden by BG priority, in both the DMG/CGB OAM-priority branch and the CGB BG-priority branch, whereas the previous code did nothing there and let the next lower-priority sprite show through as C gnuboy does in `Escapement/third_party/gnuboy/lcd.c` and the TinyDesk copy; `tools/tests/gnuboy_host/main.rs` was corrected so its independent hardware-rule renderer breaks after the first opaque sprite and gained a targeted `sprite_priority` case covering two overlapping opaque sprites with the OAM-priority and BG-priority bits varied, and `tools/tests/gnuboy_core_tests.py` gained `test_sprite_priority`; the corrected tests failed on the old core with the targeted case reporting 64 wrong pixels and the random picture cases failing on scenes 3, 6 and 7. A full 16 MiB flash backup was taken before flashing as `backups/espressowatch-2026-12-16T1345.bin`, 16,777,216 bytes with sha256 `bb8f400b49c32137eb7e495e211896a0284c09bba547ddf91b50ce87933a5f70`, and its app slot at `0x20000` matches the entry 52 image and its partition table at `0x8000` begins with the `aa50` magic. The host suite passed 677 of 677 tests with one skip, the release build passed with `gbc` compacted to 34,956 bytes, and the deployed image at `0x20000` is 2,814,064 bytes with sha256 `c3a53f77b7cc80da9f2abe5f6806c8e9d5760f58e9e8d87764cba5b7ac613d9f`; esptool verified the write and the serial console booted through to the userland shell. The operator tested the build on the watch and reported `works great. pass.` README's test counts and the C gnuboy parity statement were revised, and reference record DEV-017 was added with routing and quick-index entries. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifty-three of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The sprite-priority divergence is closed on the operator's pass, and the next deferred work remains saving cartridge memory to the SD card, which needs a plan and approval first; `Gnuboy::sram` and `sram_dirty` expose the memory, the TinyDesk copy of gnuboy adds `gnuboy_sram_snapshot` and `gnuboy_sram_mark_dirty`, a save must not stall the frame loop or be lost when the process is killed, and testing should use `/mnt/sd/zelda_dx.gbc` because `zelda.gbc` and `zelda2.gbc` on the card are truncated. Remaining open work is holding off espfs compaction while a game runs, which can hold the shell for about 11 s, the clock ladder edge parked by the operator, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items; sound is not output, and frames are not synchronised to the panel's tearing-effect line on GPIO 6.

#### Files Modified:

- README.md
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- vendor/gnuboy/src/lcd.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 54 COMMIT Unreleased 2026-12-16T14:10:03-07:00

#### Coming From:

Unreleased bf87d36

#### Purpose:

Hide the lower two margin slots on each side and all three bottom-strip buttons while `gbc` runs, making those hidden buttons inert and restoring the full margin chrome when the emulator exits or is reaped.

#### Outcome:

`kernel/src/drivers/margins_geom.rs` gained the pure hidden-region geometry `EMU_HIDDEN_SLOTS_FROM = 3`, `emu_hidden_rects()` (the lower two slots of the left and right columns from `col_slot_y(3)` through `COL_Y1`, plus the whole bottom strip) and `hidden_in_emu()`, which marks `Up`, `Down`, `Next`, `Enter` and `Quit` as hidden while leaving the top three side slots, `Left`, `Right` and `Noop` unchanged. `kernel/src/drivers/margins.rs` added `hide_for_emu()`, which fills those three rectangles black through the new controller-coordinate `co5300::fill_rect_ctrl` with one sacrificial row and column so the CO5300's dropped top-left pixels do not leave stale chrome, and `paint()` now returns early when the panel is not ready. `kernel/src/drivers/wifi.rs` calls `hide_for_emu()` on the transition into emulator mode and repaints the full margins in `leave_emu_mode()` and `emu_process_exit()`, so a normal exit, kill or crash restores the chrome. `kernel/src/drivers/touch.rs` drops actionable presses that fall on `hidden_in_emu()` buttons while emulator mode is active, preventing a hidden button from sending a key or haptic tap while `gbc` reads `/dev/touch0` directly. `tools/tests/margin_host/main.rs` and `tools/tests/margin_input_tests.py` added the `emu_hidden` case covering the exact rectangles, hidden buttons and visible buttons. A full 16 MiB flash backup was taken before flashing as `backups/espressowatch-2026-12-16T1403.bin`, 16,777,216 bytes with sha256 `408e2c0acc65ee01a381ede7c9ead2c16b96538d5f24c48b6e9d3c9f120ee3fb`, whose app slot at `0x20000` matched the entry 53 image and whose partition table at `0x8000` began with `aa50`; the host suite passed 678 of 678 tests with one skip, the release build passed, and the released image at `0x20000` is 2,814,080 bytes with sha256 `dadd11c37f9e8a98ea0115b1eb614c55bf8f6136e39ece72a0f59158620f3076`. The serial console booted through to the userland shell and a 60-frame `gbc /mnt/sd/zelda_dx.gbc 60` run loaded 1 MiB in 3,509 ms, completed 60 frames in 1,174 ms with 60 submitted, 60 shown, 0 failed and 0 dropped, and returned to the prompt without a fault; the operator tested the build on the watch and reported `works great. pass`. README was updated for the emulator-time hiding and the 678 test count, and reference record DEV-011 was revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifty-four of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The emulator-time margin hiding is closed on the operator's pass; the next deferred work remains saving cartridge memory to the SD card, which needs a plan and approval first. Remaining open work is holding off espfs compaction while a game runs, the clock ladder edge parked by the operator, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items; sound is not output, and frames are not synchronised to the panel's tearing-effect line on GPIO 6.

#### Files Modified:

- README.md
- kernel/src/drivers/co5300.rs
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 55 COMMIT Unreleased 2026-12-16T14:23:54-07:00

#### Coming From:

Unreleased aef50e5

#### Purpose:

Draw TinyDesk's Game Boy d-pad and A/B control graphics on the lower glass in the same position and size, using Lumen glyphs, while `gbc` runs, and match its touch geometry.

#### Outcome:

`kernel/src/drivers/gamepad_geom.rs` holds the pure geometry and pixel colours translated from TinyDesk's `ports/twatchultra/main/gb.c` and `gamepad.c` into visible-glass panel coordinates: an upright 148-pixel cross at x 44..191, y 343..490 with 5-pixel rounded tips and sharp inner corners, a 2-pixel violet `0x58CB` outline over a dark grey `0x10A2` face, arrow ink and the A/B letters from the Lumen font tables at 3x in bright green `0x07E0`, and two 74-pixel circles with A centred at (350, 378) and B at (290, 460). Its `hit_test` reproduces TinyDesk's touch geometry: 111-pixel A/B discs with the nearest centre winning where they overlap, and a 94-pixel d-pad disc around (118, 417) split into quadrants with an 8-pixel dead centre. `kernel/src/drivers/gamepad.rs` paints the cluster with one black sacrificial row and column through `margins::paint_rect`; `wifi::enter_emu_mode` calls it after `margins::hide_for_emu`, and `leave_emu_mode` and `emu_process_exit` repaint the margins and now call the new `panelterm::request_redraw` so the console repaints. `userland/apps/src/bin/gbc.rs` replaces the old image-overlay pad mapping with the drawing's hit geometry, keeping Select/Start on the part of the old strip the drawn cluster does not cover. `tools/tests/gbc_pad_host/` and `tools/tests/gbc_pad_tests.py` check the painted bounds, colours, rounded tips and hit regions. The host suite passed 680 of 680 tests with one skip, the release build passed, and the deployed image at `0x20000` is 2,815,504 bytes with sha256 `208e9f40886bcf271eca73376bedae79321d2bf6cce840c461bcb6252b4c6100`; esptool verified the hash, the serial console booted to the userland shell, and a 60-frame `gbc /mnt/sd/zelda_dx.gbc 60` run reported 60 submitted, 60 shown, 0 failed and 0 dropped. No new full flash backup was taken this cycle, by the operator's direction not to take one before every build; the latest remains `backups/espressowatch-2026-12-16T1403.bin` from entry 54. The operator tested the build on the watch and reported `work good. pass`. README's test count and `gbc` description were updated, and reference record DEV-018 plus revisions to DEV-011 were added. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifty-five of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Game Boy control graphics are closed on the operator's pass; the next deferred work remains saving cartridge memory to the SD card, which needs a plan and approval first. Remaining open work is holding off espfs compaction while a game runs, the clock ladder edge parked by the operator, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items; sound is not output, and frames are not synchronised to the panel's tearing-effect line on GPIO 6.

#### Files Modified:

- README.md
- kernel/src/drivers/gamepad.rs
- kernel/src/drivers/gamepad_geom.rs
- kernel/src/drivers/margins.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/wifi.rs
- tools/tests/gbc_pad_host/drivers.rs
- tools/tests/gbc_pad_host/main.rs
- tools/tests/gbc_pad_tests.py
- userland/apps/src/bin/gbc.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 56 COMMIT Unreleased 2026-12-16T14:33:50-07:00

#### Coming From:

Unreleased d6f395a

#### Purpose:

Make a fresh touch-down on the drawn Game Boy d-pad, A or B give one haptic tap while `gbc` runs.

#### Outcome:

`kernel/src/drivers/touch.rs` now records a `haptic_press` flag in `service()` when a new touch gesture begins during emulator mode and `gamepad_geom::hit_test(x, y)` matches the drawn d-pad, A or B geometry; after releasing the touch state lock it calls `haptic::tap()` once, so held reports and slides still do not repeat the buzz. Hidden margin buttons remain inert and visible margin buttons keep their existing haptic path through `panelterm::margin_button_pressed`. The host suite passed 680 of 680 tests with one skip, the release build passed, and the deployed image at `0x20000` is 2,815,808 bytes with sha256 `f09630c691209683b1f18eaffa283c8c58959754cf733f52fb1786242eedc35c`; esptool reported `Hash of data verified.` and the serial console booted to the userland shell. No full flash backup was taken this cycle, following the operator's direction not to take one before every build; the latest remains `backups/espressowatch-2026-12-16T1403.bin`. The operator tested the build on the watch and reported `works good, pass`. README's `gbc` description and reference records DEV-013 and DEV-018 were revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifty-six of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Game Boy control haptics are closed on the operator's pass; the next deferred work remains saving cartridge memory to the SD card, which needs a plan and approval first. Remaining open work is holding off espfs compaction while a game runs, the clock ladder edge parked by the operator, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items; sound is not output, and frames are not synchronised to the panel's tearing-effect line on GPIO 6.

#### Files Modified:

- README.md
- kernel/src/drivers/touch.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 57 COMMIT Unreleased 2026-12-16T14:47:58-07:00

#### Coming From:

Unreleased d232adc

#### Purpose:

Move the Game Boy Select and Start controls off the framebuffer onto the right margin as the second button down labelled SEL and the third button down labelled STRT.

#### Outcome:

`kernel/src/drivers/margins_geom.rs` now defines `EMU_SELECT_SLOT` (1) and `EMU_START_SLOT` (2) plus `emu_right_button`, which maps the right column's second and third face rectangles (x 365..409, y 127..204 and y 207..284) to Select and Start. `kernel/src/drivers/margins.rs` adds `emu_right_label` and `emu_right_label_pixel` to draw SEL and STRT in 2x Lumen green counter-clockwise, TinyDesk's LABEL_CCW mirror of the left column, and `paint_emu_right` repaints the right column's top three slots without touching the drawn Game Boy cluster below; `wifi::enter_emu_mode` calls it after `hide_for_emu`, and `leave_emu_mode` and `emu_process_exit` restore the full chrome. `kernel/src/drivers/touch.rs` skips the ordinary Left/Right key dispatch for those faces in emulator mode and counts them with the d-pad, A and B for the haptic tap. `userland/apps/src/bin/gbc.rs` maps the same two face rectangles to PAD_SELECT and PAD_START and deletes the old framebuffer-strip fallback. The host suite passed 681 of 681 tests with one skip, the release build passed, and the deployed image at `0x20000` is 2,816,400 bytes with sha256 `a22cf80916900dc029f6bbd818c3d4e7c8c83e9e0939367a9e7973a423454314`; esptool reported `Hash of data verified.`, the serial console booted to the userland shell, and a 10-frame `gbc /mnt/sd/zelda_dx.gbc 10` run reported 10 submitted, 10 shown, 0 failed and 0 dropped. No full flash backup was taken this cycle, following the operator's direction not to take one before every build; the latest remains `backups/espressowatch-2026-12-16T1403.bin`. The operator tested the build on the watch and reported `pass`. README's `gbc` description and test count were updated, and reference records DEV-011, DEV-013 and DEV-018 were revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifty-seven of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Game Boy Select and Start placement is closed on the operator's pass; the next deferred work remains saving cartridge memory to the SD card, which needs a plan and approval first. Remaining open work is holding off espfs compaction while a game runs, the clock ladder edge parked by the operator, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items; sound is not output, and frames are not synchronised to the panel's tearing-effect line on GPIO 6.

#### Files Modified:

- README.md
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py
- userland/apps/src/bin/gbc.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 58 COMMIT Unreleased 2026-12-16T15:35:27-07:00

#### Coming From:

Unreleased c321961

#### Purpose:

Remove the Game Boy control release lag and fix the watchdog reset that fast tapping then exposed.

#### Outcome:

`kernel/src/drivers/touch.rs` now polls the controller on its 20 ms timeout while a finger is down, because the CST9217 has no release event and reports a lift only as an all-0xFF idle block on the next read; INT alone plus the 100 ms stale timeout held a tap 100 to 160 ms too long and made Link overshoot. The release also rejects 0x00 and 0xAB no-data blocks as contact, restoring the check the earlier rework dropped. After that change tested faster but a fast sequence of A taps froze the board, and the next boot reported `Boot reset reason: RTC Watchdog Reset`; the cause was esp-hal 0.23.1's blocking I2C `read_all_from_fifo_blocking` and `write_remaining_tx_fifo_blocking`, which spin forever when a slave acknowledges its address and supplies no data while the kernel's I2C mutex masks interrupts. esp-hal 0.23.1 is now vendored at `vendor/esp-hal` and selected through `[patch.crates-io]` in `Cargo.toml`, with both FIFO waits bounded at 10 ms and the peripheral reset on expiry; `kernel/src/drivers/touch.rs` keeps the 20 ms active polling and no-data rejection. `Cargo.lock` records the path patch, README's touch description and THIRD_PARTY.md document the vendored crate. The host suite passed 681 of 681 tests with one skip, the release build passed, and the deployed image at `0x20000` is 2,815,232 bytes with sha256 `d0919ea4f4b2e40931cc9569ad450a6ffdb30fdf308d066091ae39a6a0394b1c`; esptool reported `Hash of data verified.` and the serial console booted to the userland shell. An earlier touch-polling image from this cycle (2,816,288 bytes, sha256 `3848f57fadb62c38a3194a218a1df5e94e87daa469677044e1c2d62280f2c387`) was tested by the operator first, who found movement faster and less laggy before the rapid-A crash. No full flash backup was taken this cycle, following the operator's direction not to take one before every build; the latest remains `backups/espressowatch-2026-12-16T1403.bin`. The operator tested the final build on the watch and reported `pass. works good`. Reference records DEV-014 and API-025 were added or revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifty-eight of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Touch release latency and the I2C watchdog reset are closed on the operator's pass; the next deferred work remains saving cartridge memory to the SD card, which needs a plan and approval first. Remaining open work is holding off espfs compaction while a game runs, the clock ladder edge parked by the operator, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items; sound is not output, and frames are not synchronised to the panel's tearing-effect line on GPIO 6.

#### Files Modified:

- Cargo.lock
- Cargo.toml
- README.md
- THIRD_PARTY.md
- kernel/src/drivers/touch.rs
- vendor/esp-hal/

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 59 COMMIT Unreleased 2026-12-16T15:50:58-07:00

#### Coming From:

Unreleased d684cf2

#### Purpose:

Handle the CST9217's two touch points properly so a held d-pad direction can be combined with A or B without sticking.

#### Outcome:

`kernel/src/drivers/touch_report.rs` now holds the pure 15-byte report decoder: point 0 from bytes 1..3 with validity marker byte 6, a second point from bytes 8..10 when the finger count is two and byte 7 is not 0xFF and byte 12 is 0xAB, idle blocks as fifteen 0xFF bytes, no-data 0x00/0xAB blocks rejected, and the 0x16 survivor-promotion block treated as contact at the promoted point's coordinates. `kernel/src/drivers/touch.rs` tracks up to two active points in `TouchState`, updates them on every contact report, releases to zero on the idle block or the 100 ms timeout, exposes the count and both points through the new `TOUCH_IOC_POINTS` ioctl (0x4904), and fires a haptic tap when a second finger lands on a drawn Game Boy control while another is held. `userland/apps/src/bin/gbc.rs` reads `TOUCH_IOC_POINTS` once per frame and ORs `pad_hit` across both active points, so d-pad plus A or B, A plus B and Select/Start chords combine instead of leaving the old primary point stuck after a lift. `tools/tests/touch_report_host/main.rs` and `tools/tests/touch_report_tests.py` add idle, single-point, two-finger, promotion and rejection cases, and `tools/tests/gbc_pad_host/main.rs` adds a multitouch case combining d-pad up with A and checking the 0x16 promotion. The host suite passed 687 of 687 tests with one skip across 20 harnesses, the release build passed, and the deployed image at `0x20000` is 2,816,064 bytes with sha256 `cc980c40e4b3ed103052ddd1fa77b980c92c90c518770e41f2e397ab5d3c0208`; esptool reported `Hash of data verified.` and the serial console booted to the userland shell. No full flash backup was taken this cycle, following the operator's direction not to take one before every build; the latest remains `backups/espressowatch-2026-12-16T1403.bin`. The operator tested the combined d-pad and A/B chord on the watch and reported `works great. pass`. README's touch and `gbc` descriptions and test count were updated, and reference record DEV-014 was revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifty-nine of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The multi-touch touch handling is closed on the operator's pass; the next deferred work remains saving cartridge memory to the SD card, which needs a plan and approval first. Remaining open work is holding off espfs compaction while a game runs, the clock ladder edge parked by the operator, the cursor glyph on the panel, the upstream EspressoOS issue 21 follow-up awaiting the author's reply, where any PR needs operator authorization, and the README's untested-on-this-board items; sound is not output, and frames are not synchronised to the panel's tearing-effect line on GPIO 6.

#### Files Modified:

- README.md
- kernel/src/drivers/mod.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/touch_report.rs
- tools/tests/gbc_pad_host/drivers.rs
- tools/tests/gbc_pad_host/main.rs
- tools/tests/gbc_pad_tests.py
- tools/tests/touch_report_host/main.rs
- tools/tests/touch_report_tests.py
- userland/apps/src/bin/gbc.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 60 COMMIT Unreleased 2026-12-16T18:01:29-07:00

#### Coming From:

Unreleased 2b792d9

#### Purpose:

Add Game Boy audio output from the gnuboy APU through the built-in MAX98357A speaker on I2S0.

#### Outcome:

`kernel/src/drivers/axp2101.rs` adds `bring_up_speaker_rail`, which sets AXP2101 BLDO2 to 3.3 V, enables it, and verifies the readback; boot logs show the rail moving from enabled=0 to enabled=1 at 3300 mV. `kernel/src/drivers/audio.rs` is the new `/dev/snd0` driver: I2S0 master TX in Philips 16-bit stereo at 16250 Hz on BCLK GPIO 9, WS GPIO 10 and DOUT GPIO 11 with `DMA_CH1`, an internal-DRAM circular buffer of 2040 bytes fed by a `PRIO 25` task, an 8192-byte kernel ring that drops newest bytes when full, start/stop/status ioctls, and a process-reap hook in `kernel/src/scheduler/process.rs` so a killed emulator stops playback. `kernel/src/drivers/mod.rs`, `kernel/src/vfs/devfs.rs` and `kernel/src/main.rs` wire the driver into boot and `/dev`. `vendor/gnuboy/src/sound.rs` now mixes stereo `i16` PCM from the four APU channels with NR50 master volume and NR51 panning, using duty masks and runtime 7/15-bit LFSR noise so `gbc` stays inside its 32 KB text slot, and exposes `set_audio_output`, `audio_samples` and `clear_audio`; `vendor/gnuboy/src/lib.rs` keeps the audio fields at the end of `Gnuboy` so the hot-field offsets the interpreter relies on stay intact. `userland/apps/src/bin/gbc.rs` opens `/dev/snd0`, runs the core at 16150 Hz, starts playback, writes each frame's samples, and stops and closes on exit. `tools/tests/gnuboy_host/main.rs` and `tools/tests/gnuboy_core_tests.py` add an audio case covering frame sample count, square tone and duty, panning and master volume, noise and long-run rate. The host suite passed 688 of 688 tests with one skip, the release build passed, and image `/tmp/eswatch-audio29.bin` (sha256 `48e906b32d84919cc62e461ec49cc473c7929f301a88dc54fa24db7fe05bed2b`) flashed at `0x20000`, booted, and ran 1200 frames with 1200 submitted, 1200 shown, 0 failed and 0 dropped; audio counters after the run read `snd_written_bytes: 1305404`, `snd_dropped_bytes: 9516`, `snd_underruns: 5`, `snd_errors: 0`. The audio path is not accepted yet: steady-state emulation rose from about 13.8 to about 14.8 ms per frame, the 1200-frame run recorded 344 late frames against 59 late frames in 600 before this cycle, and no user listening test has been run, so `User Test` is `NOT RUN` and this commit records work deferred by the operator. No full flash backup was taken this cycle. README and `.ai/core-reference.md` were not updated for this in-progress work. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Reduce the per-frame audio cost so `gbc` meets the 16.74 ms frame deadline with a late-frame count near the pre-audio baseline, make the ring and DMA sizing stop dropping or underrunning samples, then flash a build for the operator's listening test and update README and the reference records before declaring the audio cycle complete.

#### Files Modified:

- kernel/src/drivers/audio.rs
- kernel/src/drivers/axp2101.rs
- kernel/src/drivers/mod.rs
- kernel/src/main.rs
- kernel/src/scheduler/process.rs
- kernel/src/vfs/devfs.rs
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- userland/apps/src/bin/gbc.rs
- vendor/gnuboy/src/lib.rs
- vendor/gnuboy/src/sound.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 61 COMMIT Unreleased 2026-12-16T20:20:41-07:00

#### Coming From:

Unreleased f6cfd06

#### Purpose:

Rework Game Boy audio output for playable 48 kHz sound on the MAX98357A speaker after the first 16 kHz path sounded harsh and clicked.

#### Outcome:

`kernel/src/drivers/audio.rs` now runs `/dev/snd0` at 48000 Hz, a rate esp-hal 0.23.1's I2S clock calculator divides exactly (mclk divider 13 + 1/48) unlike 44100 or 16009, with a 6144-byte circular DMA buffer on `DMA_CH1`, a 24 KB ring allocated from the internal-SRAM kernel heap once in `init`, a full-buffer-plus-cushion prefill of 18432 bytes, and session ownership checks so a killed owner is dropped by the audio task and writes from a non-owner are refused with `Busy`. The descriptor refill no longer pads silence into a partial descriptor; the ring is refilled from what the writer has produced. `vendor/gnuboy/src/sound.rs` mixes the four APU channels in per-channel passes with a fixed-point sample period, updating length, envelope and sweep counters only on calls where a threshold is crossed; `vendor/gnuboy/src/lib.rs` caps `run_frame` at 154 line times when the game turns the LCD off mid-frame so one call no longer emulates several frames and emits a burst of audio. `userland/apps/src/bin/gbc.rs` uses samplerate parameter 47853 so the emulator's production matches the 48 kHz playback rate, and only enables audio and writes samples when `SND_IOC_START` succeeds; `tools/tests/gnuboy_host/main.rs` updates the 60-frame sample-count bound to the corrected frame clock. The host suite passed 688 of 688 tests with one skip, the release build passed, and image `/tmp/eswatch-audio48.bin` (sha256 `264b024296bcafb9caf2e3e369e723a8dab151d9010748b4b6c953ffec88b0a6`) flashed at `0x20000`, booted and ran 1200 frames with 1192 submitted and shown, 0 dropped frames, and 271 late frames; audio counters after that run read `snd_written_bytes: 3829932`, `snd_dropped_bytes: 0`, `snd_underruns: 13`, `snd_avail_bytes: 3829760`, `snd_restarts: 0`, `snd_errors: 0`. A diagnostic run logged the underruns as 800 to 2008 bytes of zero padding in 2048-byte descriptor refills between ticks 3970 and 4391 during the intro. The operator tested the build on the watch and reported that the audio quality is good while pops and crackles remain, and passed the cycle; the remaining crackle is recorded as open work in README's known issues. No full flash backup was taken this cycle. README's test count and `gbc` description and reference record DEV-019 were revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-one of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Find and remove the remaining pops and crackles: the diagnostic run shows the DMA descriptor refill running short and padding silence during the intro, so keep the ring and DMA buffer fed continuously across those windows, then retest on the watch and update README's known-issues entry when the crackle is gone.

#### Files Modified:

- README.md
- kernel/src/drivers/audio.rs
- tools/tests/gnuboy_host/main.rs
- userland/apps/src/bin/gbc.rs
- vendor/gnuboy/src/lib.rs
- vendor/gnuboy/src/sound.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 62 COMMIT Unreleased 2026-12-16T21:29:14-07:00

#### Coming From:

Unreleased 39d02ec

#### Purpose:

Remove the pops and crackles heard in Game Boy audio by keeping the I2S circular DMA buffer fed across the audio task's tick wakeups.

#### Outcome:

`kernel/src/drivers/audio.rs` now allocates a 32 KB ring and a 16368-byte circular DMA buffer from the internal-SRAM kernel heap and feeds the DMA buffer through a linear resampler whose 16.16 step is steered by the smoothed ring fill level toward a 12288-byte target with a 2048-byte deadband and up to 1966/65536 rate adjustment, so a producer slightly off the I2S clock is stretched or compressed instead of draining the ring, and a starved refill holds the last sample rather than jumping to zero; `gbc` runs the core at its natural 48000 Hz and the audio task priority is 42. The diagnosis was that the audio task wakes only on the 100 Hz scheduler tick, so with three 10.7 ms descriptors any late wake left the DMA without a descriptor and made an audible pop even when the ring was full; a pure 440 Hz sine test through `/dev/snd0` and a captured 180-frame PCM dump showed no zero-padding gaps, and a larger static `.bss` DMA buffer made the board crash about fifteen seconds into boot with `InstrProhibited` or `IllegalInstruction`, which the heap-allocated buffer avoids. The host suite passed 688 of 688 tests with one skip, the release build passed, and image `/tmp/eswatch-audiofix2.bin` with sha256 `d6b0d692fb0ee15a17d290f75181232dc6eb5c941b0e0156acce1243cf1ebbe1` flashed at `0x20000`, booted, and ran 1200 frames with 1192 submitted and shown, 0 dropped frames, `snd_dropped_bytes: 0`, `snd_underruns: 1`, `snd_errors: 0`, and `snd_step_q16: 65536`; the operator did not test this build before the session ended and will test it the next day. README's `gbc` description and known-issue entry and reference record DEV-019 were revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-two of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator will listen to the flashed build `/tmp/eswatch-audiofix2.bin` on the watch; if pops or crackles remain, narrow down whether they come from the speaker path, resampler, or emulator waveform, and if the audio passes, clear README's known-issue entry and mark the cycle accepted.

#### Files Modified:

- README.md
- kernel/src/drivers/audio.rs
- userland/apps/src/bin/gbc.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 63 COMMIT Unreleased 2026-12-17T08:50:31-07:00

#### Coming From:

Unreleased d6c6da0

#### Purpose:

Restore the BLE keyboard on a boot where Wi-Fi initialization fails and `net_task`, the only task polling the BLE host stack, returned and left the link unserviced.

#### Outcome:

`kernel/src/drivers/wifi.rs` now routes every Wi-Fi initialization failure in `net_task` through `service_ble_without_wifi()`, a loop that keeps calling `ble::poll_advertise()` and `ble_hci::poll()` while leaving `WifiStatus::Failed` visible, instead of returning and starving the BLE host; the failures each log their cause, including the `WifiError` from `wifi::new_with_mode`. On 2026-12-17 the watch showed `wifi status: Failed` with a connected encrypted `K06` link at `D1:13:38:F6:3A:FF` but zero HID notifications and frozen BLE counters because `controller.start()` failed; a reboot found the keyboard advertising in pairing mode, paired and bonded it at `D1:14:38:F6:3A:FF` (`subscribed at uptime 6441 ms`, 6 CCCDs), and a host `bluetoothctl` scan confirmed the keyboard was advertising normally. The host suite passed 688 of 688 tests with one skip, the release build passed, and image `/tmp/eswatch_blefix.bin` (sha256 `1465d53ffe11cdea1fc71a73592ae859497d2488c55f9c1a69f37f9bbe265c80`) flashed at `0x20000` reported `[net] wifi start failed; keeping BLE serviced`, `[ble] keyboard connected and subscribed in 1937 ms`, and continuous BLE polling with `ble_hci_empty` advancing from 3093 to 3625 in three seconds; the operator tested the build and reported it works. Wi-Fi remains `Failed` because `controller.start()` returns an error, which is a separate open issue. README gained a BLE bullet describing the fallback. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-three of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Investigate why `controller.start()` returns an error during Wi-Fi initialization now that the error is logged, and restore Wi-Fi association without regressing the BLE fallback.

#### Files Modified:

- README.md
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 64 COMMIT Unreleased 2026-12-17T09:05:07-07:00

#### Coming From:

Unreleased 77a63e3

#### Purpose:

Find why `controller.start()` returned an error and left Wi-Fi Failed after the Game Boy audio work, and restore Wi-Fi association without regressing the BLE keyboard or the audio playback.

#### Outcome:

Logging the error showed `controller.start()` returning `WifiError::InternalError(EspErrNoMem)`. `kernel/src/drivers/audio.rs` had been allocating both the 32 KB ring and the 16 KB circular DMA buffer from the 128 KB internal-SRAM kernel heap, leaving too little internal RAM for `esp_wifi_start`; the ring is only touched by CPU copies and never by the I2S DMA, so it now allocates from the PSRAM heap through `alloc_psram` while the circular DMA buffer stays in internal SRAM, and `kernel/src/drivers/wifi.rs` now logs the `WifiError` on a start failure. The host suite passed 688 of 688 tests with one skip, the release build passed, and image `/tmp/eswatch_wifipsram.bin` flashed at `0x20000` associated to `yogurt`, acquired `10.10.0.18` with `assoc=1 rssi=-52`, kept the K06 BLE keyboard connected and encrypted, and ran a 600-frame `gbc /mnt/sd/zelda_dx.gbc` run that completed in 10374 ms with 592 submitted and shown, 0 failed, and 0 dropped while Wi-Fi parked and reconnected around the run; the operator tested the audio on the watch and reported it sounded perfect and passed the cycle. README gained a bullet describing the internal-SRAM exhaustion fix and updated the Wi-Fi failure bullet. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-four of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle; future audio or heap changes should keep the internal-SRAM budget for `esp_wifi_start` in mind.

#### Files Modified:

- README.md
- kernel/src/drivers/audio.rs
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 65 COMMIT Unreleased 2026-12-17T10:28:30-07:00

#### Coming From:

Unreleased 8031c3b

#### Purpose:

Add the emulator volume button UI on the third left-column margin button, showing `MUTE` at emulator start and cycling `MUTE -> 25% -> 50% -> 75% -> 100% -> MUTE` on each tap, without wiring actual volume control yet.

#### Outcome:

`kernel/src/drivers/margins_geom.rs` adds `EMU_VOLUME_SLOT` (2, the third left-column slot), `EMU_VOLUME_LABELS` (`MUTE`, `25%`, `50%`, `75%`, `100%`), `emu_volume_next`, and `emu_volume_hit`. `kernel/src/drivers/margins.rs` refactors the clockwise label renderer to take a label string, paints the left column in emulator mode with `emu_left_label` controlling the volume slot, and adds `paint_emu_left`, `reset_emu_left` (resets the label to `MUTE`), and `cycle_emu_volume`. `kernel/src/drivers/wifi.rs` calls `reset_emu_left` when emulator mode begins, and `kernel/src/drivers/touch.rs` treats a fresh touch-down on the volume face in emulator mode as a tap that cycles the label and fires a haptic click. `tools/tests/margin_host/main.rs` and `tools/tests/margin_input_tests.py` add the `emu_volume` case covering the face bounds and the full label cycle. The full host suite passed 689 of 689 tests with one skip, the release build passed, and image `/tmp/eswatch_volbtn.bin` (sha256 `6ba07610bbe40b89bf2b5470cc86b12e2aaa50c763edf4d703e3325dc75986c1`) flashed at `0x20000` booted the Game Boy emulator and the operator tested the button on the watch and passed the cycle. The K06 keyboard was not connected during the 10 s boot window on that boot and the watch fell back to the paced scan. README's margin description was updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-five of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Wire the volume button's MUTE/25%/50%/75%/100% state to actual audio volume control in `drivers::audio` and `gbc` in the next cycle.

#### Files Modified:

- README.md
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 66 COMMIT Unreleased 2026-12-17T10:48:06-07:00

#### Coming From:

Unreleased 5c4be80

#### Purpose:

Wire the emulator volume button's MUTE/25%/50%/75%/100% state to actual audio playback gain.

#### Outcome:

`kernel/src/drivers/margins_geom.rs` adds `emu_volume_gain_q8` mapping the five volume states to 0, 64, 128, 192, and 256 in 8.8 fixed point (0 to 100 percent, clamping out-of-range to unity). `kernel/src/drivers/audio.rs` adds a `VOLUME_STEP` atomic, `set_volume_step`/`volume_step`, and a per-output-frame 8.8 gain ramped at `GAIN_SLEW_Q8` 2 (about 2.7 ms full-scale) so a tap changes level without a click, applied in `fill_resampled` to interpolated and held samples, and reports `snd_volume_step` and `snd_gain_q8` in `/dev/snd0`; `kernel/src/drivers/margins.rs` calls `set_volume_step(0)` in `reset_emu_left` and `set_volume_step(next)` in `cycle_emu_volume`. `tools/tests/margin_host/main.rs` extends `emu_volume` for the gain table. The full host suite passed 689 of 689 tests with one skip, the release build passed, image `/tmp/eswatch_volctl.bin` (sha256 `a949762e868f7f1457b1961234cc3939a9f24fe475b31144a47aa96ff0e35e66`) flashed at `0x20000` booted the emulator with `/dev/snd0` reporting `snd_ready: true` and `snd_volume_step: 4`, and the operator tested volume changes on the watch and reported it works perfect and passed the cycle. README's margin description was updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-six of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle.

#### Files Modified:

- README.md
- kernel/src/drivers/audio.rs
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- tools/tests/margin_host/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 67 COMMIT Unreleased 2026-12-17T11:14:53-07:00

#### Coming From:

Unreleased 3d9f9b6

#### Purpose:

Make a short press of Pusher A (the top-left AXP2101 power key) terminate the running emulator cleanly while leaving the console unaffected.

#### Outcome:

`kernel/src/drivers/axp2101.rs` adds power-key PEK edge support (`REG_IRQ1_EN` 0x41, `REG_IRQ1_STATE` 0x49, rising bit 0, falling bit 1), `enable_power_key()` enables both edges, pulls up GPIO7 and clears stale latches, and `poll_power_key()` returns true on a falling edge and clears the latch; `kernel/src/main.rs` calls `enable_power_key()` after the AXP2101 rail checks and logs `[axp2101] power key (Pusher A) IRQ enabled`; `kernel/src/drivers/button.rs` polls the power key at the top of `poll()` before the GPIO0 early returns and sends `SIGINT` to `wifi::emu_owner()` only while emulator mode is active, leaving the GPIO0 button (Pusher B) as a plain `/dev/btn0` input. An earlier attempt failed because the I2C poll sat after `poll()`'s early returns; this placement fixes it. `kernel/src/scheduler/process.rs` makes `release_resources` pub(crate) and `kernel/src/syscall/handler.rs` uses it in `sys_wait` so a signal-killed foreground child releases its frame-sender slot, emulator mode, audio ownership, heap and fds, fixing `gbc` left stuck in emulator mode with Wi-Fi parked after a signal exit. The host suite passed 689 of 689 tests with one skip, the release build passed, image `/tmp/eswatch_pushera_pek.bin` (sha256 `9bbd0783fff16b789fbf3809b71be11f1807f1560137d4582b5f6542847e788b`) flashed at `0x20000` logged the power-key IRQ enabled, booted the emulator, and the operator short-pressed Pusher A and confirmed it exited cleanly with Pusher B doing nothing, passing the cycle. README gained a Pusher A bullet and relabelled the `btn0` row. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-seven of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle.

#### Files Modified:

- README.md
- kernel/src/drivers/axp2101.rs
- kernel/src/drivers/button.rs
- kernel/src/drivers/wifi.rs
- kernel/src/main.rs
- kernel/src/scheduler/process.rs
- kernel/src/syscall/handler.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 68 COMMIT Unreleased 2026-12-17T12:32:18-07:00

#### Coming From:

Unreleased 5f004d2

#### Purpose:

Add the emulator Hold key on the topmost right-margin button as an unlabelled lighter-grey face that clears the other five button labels while held and fires a haptic tap.

#### Outcome:

`kernel/src/drivers/margins_geom.rs` adds `EMU_HOLD_SLOT` (0) and `emu_hold_hit`. `kernel/src/drivers/margins.rs` adds `COL_FILL_HOLD` (`0x2985`, a lighter shade of the same grey tint as `COL_FILL` `0x10A2`), an `EMU_HOLD_DOWN` atomic, a per-slot fill parameter to `button_pixel`, and `set_emu_hold(held)` which repaints the visible emulator left and right columns when the state changes; while held, `emu_left_label` and `emu_right_label` return blank for the other five labelled slots (left ABCD/ABCD/volume and right SEL/STRT), and the Hold slot has no label at all. `kernel/src/drivers/touch.rs` tracks any active touch point on the Hold face across every contact report, calls `set_emu_hold`, and includes `emu_hold_hit` in the emulator haptic check so a fresh press buzzes. `tools/tests/margin_host/main.rs` and `tools/tests/margin_input_tests.py` add the `emu_hold` case for the face bounds and remaining Select/Start slots. The full host suite passed 690 of 690 tests with one skip, the release build passed, and image `/tmp/eswatch_holdbtn2.bin` (sha256 `6f802ee1a21a37a4e9d12576d0277343360a28164123cd30bde08e4f90ae2439`) flashed at `0x20000` ran the emulator and the operator tested the lighter unlabelled button, the five-label blanking while held and restoration on release, and the haptic tap, passing the cycle. README's margin description was updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-eight of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Wire the Hold key's blanked-slot inertness and any shifted duties (TinyDesk-style Save/Load during a hold) in a later cycle if the operator asks.

#### Files Modified:

- README.md
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/touch.rs
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 69 COMMIT Unreleased 2026-12-17T15:00:39-07:00

#### Coming From:

Unreleased c125313

#### Purpose:

Change the emulator Hold button face from the barely visible light grey to a dark teal that distinguishes it by hue.

#### Outcome:

`kernel/src/drivers/margins.rs` changes `COL_FILL_HOLD` from `0x2985` to `0x0904` (RGB565(1,8,4), about RGB888(8,32,32)), the midpoint of the operator-chosen teal iterations `0x1208` (RGB888 16/65/66) and `0x0945` (RGB888 8/40/41) down to `0x08C3` (RGB888 8/24/24), which the operator judged too dark. It keeps the unlabelled Hold face, the haptic tap, and the five-label blanking while held from entry 68. The host suite passed 690 of 690 tests with one skip, the release build passed, and image `/tmp/eswatch_holdteal4.bin` (sha256 `32ff2ffef58fd713641e359b81fa6b42de8895b2962d82fa2f3a105ea7fcefd3`) flashed at `0x20000` ran the emulator and the operator reported the shade looks good and passed the cycle. README's margin description was updated to the new value. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixty-nine of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle.

#### Files Modified:

- README.md
- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 70 COMMIT Unreleased 2026-12-17T20:16:15-07:00

#### Coming From:

Unreleased 937aa64

#### Purpose:

Try the exact label-green colour on the emulator Hold button face at the operator's direction.

#### Outcome:

`kernel/src/drivers/margins.rs` changes `COL_FILL_HOLD` from dark teal `0x0904` to `COL_LABEL` (`0x07E0`), the exact brightness-63 green used for the button label ink, keeping the unlabelled Hold face, the haptic tap and the five-label blanking while held unchanged. The host suite passed 690 of 690 tests with one skip, the release build passed, and image `/tmp/eswatch_holdgreen.bin` (sha256 `f8c8b78a22b8e97e39509d1a9c25a9e4aeed1c9582e9855360b3bdbd66d5d0e2`) flashed at `0x20000` ran the emulator and the operator reported the green Hold face looks good and passed the cycle. README's margin description was updated to the green face. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle.

#### Files Modified:

- README.md
- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 71 COMMIT Unreleased 2026-12-17T20:27:03-07:00

#### Coming From:

Unreleased f7a4b6c

#### Purpose:

Stop `gbc` from dumping diagnostic timing and frame statistics to the console on exit.

#### Outcome:

`userland/apps/src/bin/gbc.rs` removes the every-120-frame progress block (`gbc: f=`, `emu_us`, `emu_max`, `wait_us`, `sent=`, `send_us=`, `late=`, `unchanged=`), the per-frame `late` counter, and the detailed post-run summary lines (submitted, shown, failed, unchanged, late, longest send, longest wake, dropped); it now prints only the startup lines and a single `gbc: done N frames in T ms` line, and keeps `unchanged`/`late`/`emu_us` accounting out of the hot loop. The host suite passed 690 of 690 tests with one skip, the release build passed, and image `/tmp/eswatch_gbclog.bin` (sha256 `6a34c6129c837923e556b40bca6f9d71e25c2b62395c352c327b6e555612c151`) flashed at `0x20000` ran the emulator with no periodic console output and the operator started and exited it with Pusher A and passed the cycle. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-one of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle.

#### Files Modified:

- userland/apps/src/bin/gbc.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 72 COMMIT Unreleased 2026-12-17T20:48:22-07:00

#### Coming From:

Unreleased 3671fd7

#### Purpose:

Label the second button down in the left margin during the emulator `LOAD` normally and `SAVE` while the Hold button is held.

#### Outcome:

`kernel/src/drivers/margins_geom.rs` adds `EMU_LOAD_SLOT` (1), `EMU_LOAD_LABEL` (`LOAD`) and `EMU_SAVE_LABEL` (`SAVE`). `kernel/src/drivers/margins.rs` changes `emu_left_label` so the second left-column slot returns `LOAD` when Hold is up and `SAVE` when Hold is down, while the other left/right labels continue to clear during a hold and restore on release. `tools/tests/margin_host/main.rs` extends the `emu_hold` case with the Load/Save slot and face bounds. The host suite passed 690 of 690 tests with one skip, the release build passed, and image `/tmp/eswatch_loadsave.bin` (sha256 `47fd79524f67a1f8f51eee8dbbc5fec678d5b2e7cc958d7189f953adba1d31e4`) flashed at `0x20000` ran the emulator and the operator verified the Load-to-Save switch and passed the cycle. README's margin description was updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-two of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle.

#### Files Modified:

- README.md
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- tools/tests/margin_host/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 73 COMMIT Unreleased 2026-12-17T22:14:53-07:00

#### Coming From:

Unreleased 278b85e

#### Purpose:

Persist battery-backed Game Boy cartridge save RAM across runs and exit the emulator cleanly from Pusher A, which also required splitting the userland slot geometry because `gbc` had five bytes of text headroom left.

#### Outcome:

`vendor/gnuboy/src/lib.rs` exposes `has_battery()`, `load_sram()`, `sram_mut()` and `clear_sram_dirty()`. `userland/apps/src/bin/gbc.rs` loads `/mnt/sd/saves/gbc/<rom stem>.sav` into SRAM after `reset(true)` when the header has a battery, writes the SRAM back through a `.tmp` file and a rename on clean exit only when SRAM was written, and fixes the FAT32 `rename_child` refusal to overwrite an existing target by unlinking the old `.sav` and retrying (previously only the first save succeeded and later saves silently left the stale file). Pusher A (`kernel/src/drivers/button.rs`) no longer queues `SIGINT`; it calls `wifi::request_emu_stop()`, and `gbc` polls `WLAN_EMU_STOP` (6) on `/dev/wlan0` once per frame to leave the loop, save, stop audio and call `WLAN_EMU_MODE 0` (the flag resets on emulator entry and exit). The slot pool (`kernel/src/mm/psram_exec.rs`, `kernel/build.rs`, `kernel/src/fs/elf.rs`, `kernel/src/fs/procfs.rs`, `kernel/src/syscall/handler.rs`, `kernel/src/main.rs`) now uses independent 44 KB text and 20 KB data slots (32 each, 45056 and 20480 bytes, both 4096 multiples, same 2 MB region and same 6 MB PSRAM heap), with the linker script emitting separate ITEXT and UDATA lengths and the assertions checking both strides. `tools/tests/gnuboy_host/main.rs` and `tools/tests/gnuboy_core_tests.py` add the `battery_sram` case. The host suite passed 691 of 691 tests with one skip, the release build passed, image `/tmp/eswatch_savefix.bin` (sha256 `752cc48fb896633fa17b092a93e7a1349eb4c60733df964c7c46d84950bb95bc`) flashed at `0x20000` showed `/proc/self/maps` with 44 KB text and 20 KB data ranges, `free` at 6422528 bytes and 32 slots, `gbc` running normally, and a 7-byte marker save replaced with the full 32768-byte SRAM on exit; the operator tested the save across a relaunch and passed the cycle. README and SOC-002 in `.ai/core-reference.md` were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-three of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The `SAVE`/`LOAD` emulator margin labels and the emulator's own savestate feature remain unimplemented; RTC registers for MBC3 time carts and a savestate file remain later work.

#### Files Modified:

- README.md
- kernel/build.rs
- kernel/src/drivers/button.rs
- kernel/src/drivers/wifi.rs
- kernel/src/fs/elf.rs
- kernel/src/fs/procfs.rs
- kernel/src/main.rs
- kernel/src/mm/psram_exec.rs
- kernel/src/syscall/handler.rs
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- userland/apps/src/bin/gbc.rs
- vendor/gnuboy/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 74 COMMIT Unreleased 2026-12-17T22:47:14-07:00

#### Coming From:

Unreleased 942f0c0

#### Purpose:

Persist the MBC3 cartridge real-time clock across sessions and keep it synced to the watch's wall clock.

#### Outcome:

`vendor/gnuboy/src/hw.rs` and `vendor/gnuboy/src/lib.rs` now model the MBC3 RTC as the cartridge hardware defines it: the day counter is the full 9 bits and wraps at 512 days setting the sticky carry bit rather than wrapping at 365, the halt flag stops the tick, register 0x0C carries day bit 8 with halt and carry, only selects 0x08..=0x0C reach the RTC registers, and the core exposes `RtcState` with `advance(secs)`, `has_rtc()`, `rtc_state()`, `set_rtc_state()`, `rtc_dirty()` and `clear_rtc_dirty()`. `userland/apps/src/bin/gbc.rs` seeds a new RTC cartridge from the watch's local time (`gettimeofday` plus `/proc/statusbar`'s `statusbar_utc_offset`), re-anchors on a game write to the RTC registers, advances the live state from elapsed wall seconds each frame while running, and on clean exit writes a 16-byte `ERTC` sidecar at `/mnt/sd/saves/gbc/<rom stem>.rtc` through the same `.tmp` rename path as the SRAM save, which the next run uses to advance the clock for the time the watch spent off. The SRAM save path was factored into `write_save_atomic` with no behaviour change. `tools/tests/gnuboy_host/main.rs` and `tools/tests/gnuboy_core_tests.py` add the `rtc` case covering elapsed-time arithmetic, halt, 512-day carry, MBC3 register writes, latch readback, tick wrap and non-RTC cartridges; the host suite passed 692 of 692 tests with one skip and the release build passed, with `gbc` at 40679 B text inside the 44 KB slot. Image `/tmp/eswatch_rtc.bin` (sha256 `53d8967fadf2c20344ed10f0a6253c341065c5df5a685de93ce932d50571a2d4`) was flashed at `0x20000`; the Crystal ROM was copied to `/mnt/sd/crystal.gbc` (sha256 `fdcc3c8c43813cf8731fc037d2a6d191bac75439c34b24ba1c27526e6acdc8a2`), a 120-frame run produced `crystal.sav` and a 16-byte `crystal.rtc` starting `ERTC` with a valid wall timestamp, and the operator made an in-game save, exited with Pusher A and reloaded with the clock at the saved time and reported pass. A blank-save Crystal resets the cartridge RTC to 00:00 during its own startup, so the watch-time seed only holds once a real in-game save exists. README was updated; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-four of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The emulator's own savestate feature remains unimplemented; the remaining MBC3 games with RTC and any future RTC sidecar migration can be exercised on the watch.

#### Files Modified:

- README.md
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- userland/apps/src/bin/gbc.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 75 COMMIT Unreleased 2026-12-17T22:57:30-07:00

#### Coming From:

Unreleased ad19e03

#### Purpose:

Label the top button on the left margin OPT while leaving it inactive.

#### Outcome:

`kernel/src/drivers/margins.rs` changed `LEFT_LABELS[0]` from `ABCD` to `OPT`, keeping the 2x clockwise-rotated green label and the inert `Noop` mapping in `margins_geom`, and the emulator-mode left column still shows OPT in the top slot and clears all left labels while Hold is down. README was updated to describe the OPT label and that it does nothing, along with the four ABCD buttons and the blank right slot. The host suite passed 692 of 692 tests, the release build passed, and image `/tmp/eswatch_opt.bin` (sha256 `7cff693049d2f406108b9f8b5920dd84e00de561844ff81f4ac5d1b0d69f443d`) was flashed at `0x20000`; the watch rebooted and associated to Wi-Fi, and the operator checked the glass and reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-five of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the OPT button has no action yet.

#### Files Modified:

- README.md
- kernel/src/drivers/margins.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 76 COMMIT Unreleased 2026-12-17T23:09:46-07:00

#### Coming From:

Unreleased 96ec156

#### Purpose:

Make the emulator's LOAD/SAVE margin button save and load a single savestate slot.

#### Outcome:

`vendor/gnuboy/src/state.rs` now serializes the live cartridge mapper state, CPU registers, IO registers, WRAM, VRAM and cartridge SRAM, OAM/palettes/LCD state, APU channels and the MBC3 RTC into a versioned `EGBS` snapshot with `save_state()` and `load_state()`, leaving the ROM and frame buffers out and rejecting malformed, truncated or foreign-cartridge snapshots (checked by ROM length and header name); the load rebuilds the memory map and clears the cached palette, and `vendor/gnuboy/src/lib.rs` declares the module. `kernel/src/drivers/wifi.rs` adds a pending save-state command (1 load, 2 save) cleared on emulator enter/leave and read once through a new `WLAN_EMU_STATE` (7) ioctl on `/dev/wlan0`, root only; `kernel/src/drivers/margins_geom.rs` adds `emu_state_hit` for the left column's second button, and `kernel/src/drivers/touch.rs` queues SAVE when that button is tapped while Hold is down and LOAD otherwise, with a haptic tap. `userland/apps/src/bin/gbc.rs` polls `WLAN_EMU_STATE` between frames, writes `/mnt/sd/saves/gbc/<rom stem>.state` through the shared `.tmp` + rename path, loads it back and re-anchors the cartridge RTC to the loaded time. The serialization helpers were outlined to shrink `gbc` text after the savestate code initially overflowed the 44 KB ITEXT slot by 1807 bytes; the final binary is 49115 B text and 4200 B data. `tools/tests/gnuboy_host/main.rs` and `tools/tests/gnuboy_core_tests.py` add the `savestate` case (snapshot/run/restore equality, game continuation after load, rejection of truncated, mis-magiced and foreign-cartridge snapshots), and `tools/tests/margin_host/main.rs` checks `emu_state_hit` on the LOAD/SAVE face only; the full host suite passed 693 of 693 tests with one skip and the release build passed. Image `/tmp/eswatch_state.bin` (sha256 `a26e1dba8b4e5e9fc98801c73e695e717c639141f5db78bf06ded3b287ece58c`) was flashed at `0x20000`, the watch rebooted and ran `gbc /mnt/sd/zelda_dx.gbc 60` cleanly, and the operator tested save and load on the glass and reported pass. README was updated; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-six of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the one dedicated savestate slot is the whole state feature.

#### Files Modified:

- README.md
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- tools/tests/margin_host/main.rs
- userland/apps/src/bin/gbc.rs
- vendor/gnuboy/src/lib.rs
- vendor/gnuboy/src/state.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 77 COMMIT Unreleased 2026-12-17T23:29:39-07:00

#### Coming From:

Unreleased ec9f747

#### Purpose:

Take a verified full 16 MiB flash backup of the watch after the savestate cycle.

#### Outcome:

The full 16 MiB flash was read with `esptool --chip esp32s3 -p /dev/ttyACM0 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000` into `backups/espressowatch-2026-12-17T2322.bin`, 16777216 bytes in 362.3 seconds at 370.4 kbit/s, sha256 `a05cfaf4b4ab0f363defffcb905586d62ae4135769ec582e91f8034841ed82ec`; the rate was the slow stub state seen before, roughly half the 743.2 kbit/s measured on another run. The app region at 0x20000 compared byte for byte with the last flashed image `/tmp/eswatch_state.bin` (2843520 bytes, sha256 `a26e1dba8b4e5e9fc98801c73e695e717c639141f5db78bf06ded3b287ece58c`), the partition table at 0x8000 began with the `aa50` magic, and `git check-ignore` confirmed the dump is excluded by the `backups/` rule. The board was hard-reset out of the bootloader afterwards and the serial console answered `echo ALIVE`. No firmware was built, deployed or tested in this diagnostic-only cycle, so Files Modified is None and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-seven of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, no Files Modified entries, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the verified backup is kept locally and untracked, and the watch is running the savestate image with the console up.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 78 COMMIT Unreleased 2026-12-18T00:20:39-07:00

#### Coming From:

Unreleased 7729890

#### Purpose:

Reduce the emulator's per-frame cost so the Game Boy keeps its frame rate with less audio pitch wobble, and document the work for the next session.

#### Outcome:

`vendor/gnuboy/src/cpu.rs` now runs the interpreter's inner loop on a local `Cpu` copy written back once per batch instead of reading and writing `self.cpu` fields through `&mut self` on every instruction, with the CPU helpers (`fetch`, `push`, `pop`, `get_r8`, `set_r8`, `alu`, `exec_cb`, `timer_advance`, `serial_advance`) turned into free functions taking `gb` and `cpu` and `hw.rs`/`lcd.rs` threading the local `Cpu` through `writeb`, `writew`, `hw_write`, `hw_write_reg`, `write_io`, `hw_hdma`, `hw_hdma_cont`, `lcd_emulate`, `lcd_emulate_slow`, `lcd_stat_trigger`, `stat_change`, `lcd_lcdc_change`, `pad_refresh` and a new `hw_interrupt_fields`; `timer_advance` also skips the `DIV` register read-modify-write when its increment is zero. `kernel/src/drivers/audio.rs` lowers the audio task from priority 42 to 40 so it can no longer preempt the priority-41 frame sender mid-panel-transfer, replaces the per-sample slice writes in `fill_resampled` with one packed 32-bit store per stereo frame and skips the gain ramp once it reaches target, marks `pop_frame` inline, and adds a word-wide `copy_fast` for `push_bytes`; `kernel/src/mm/psram_exec.rs` and `kernel/build.rs` rebalance the pool to 48 KB text and 16 KB data per slot (32 slots, both 4096 multiples, same 2 MB region) because `gbc` had only reached the edge of its old 44 KB text slot, and `kernel/build.rs` drops `-C force-frame-pointers` from the userland link flags. `userland/apps/src/bin/gbc.rs` keeps an opt-in third argument `stats` that reports per-frame emulation, submit, sound-write and over-budget timings, and otherwise prints nothing new. On the watch with `gbc /mnt/sd/zelda_dx.gbc 1200 stats` before the interpreter change the run averaged 14950 us per frame with 711 over the 16.74 ms budget, and after the changes and cleanup the same ROM ran 600 frames at 14550 us average, 17414 us max, 142 over budget, with `snd_avg_us` around 650 and a kernel diagnostic that showed the `/dev/snd0` write's ~400 us body was dominated by the PSRAM ring copy that `copy_fast` now addresses; emulation itself (CPU plus PPU) is about 13.9 ms per frame and the PPU is about 2.8 ms of that, with sprite scan ~0.54 ms, tile drawing ~1.95 ms and sprite enumeration ~0.63 ms, while the full 16 MiB backup of the preceding savestate image remains `backups/espressowatch-2026-12-17T2322.bin`. The host suite passed 693 of 693 tests with one skip and the release build passed; image `/tmp/eswatch_perf_final.bin` (sha256 `0144acf493acf8a55b87481073fc49056a1b8783db6300004e8e52c422843a63`) was flashed at `0x20000` with hash verification and booted, and the operator ended the session before listening to it, so the listening test is pending. README and SOC-002 and DEV-019 in `.ai/core-reference.md` were updated; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-eight of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should run a game with audio on the flashed image and judge frame pacing and pitch; the next optimization targets, in order of measured size, are the CPU interpreter's per-opcode dispatch cost (opcode histogram for Zelda DX is dominated by LDH/LD (`0xF0`), AND A (`0xA7`) and JR Z (`0x28`), and an instruction cache or decoded dispatch table was not tried), the PPU `spr_scan`/`draw_tiles` bitmap loops, the APU mixing loop (`~0.85 ms/frame`), and the remaining per-frame syscalls (`WLAN_EMU_STOP` and `WLAN_EMU_STATE` could merge into one ioctl). The `/dev/snd0` write is ~650 us per frame, of which about 400 us was the ring copy; measure after `copy_fast` on the next session before changing it. The watch is running the final image with the shell up.

#### Files Modified:

- README.md
- kernel/build.rs
- kernel/src/drivers/audio.rs
- kernel/src/mm/psram_exec.rs
- userland/apps/src/bin/gbc.rs
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lcd.rs
- vendor/gnuboy/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 79 COMMIT Unreleased 2026-12-18T14:43:23-07:00

#### Coming From:

Unreleased 91ffa2e

#### Purpose:

Restore the missing DEV-019 speaker-amplifier record and correct the stale audio buffer description in the reference and README.

#### Outcome:

`.ai/core-reference.md` had no `- record_id: DEV-019` record in section 5 even though the fast lookup index, README and core-log entries 61 onward cited it, so the full record was restored after DEV-018 with kind DEVICE, topic DEV, status VERIFIED, verified_date 2026-12-16, a statement covering the MAX98357A on I2S0 BCLK GPIO 9, WS GPIO 10 and DOUT GPIO 11, its AXP2101 BLDO2 3.3 V supply, the exact 48000 Hz clock divider and DMA_CH1, and consequence, sources and verification covering `/dev/snd0` ioctls, the PSRAM ring, internal-SRAM circular DMA buffer, resampler, priority 40 and volume gain; a routing row was added for the speaker and audio path, the fast lookup line was corrected from an internal-SRAM ring to the PSRAM ring that entry 64 moved, and a missing closing quote in DEV-014's verification was repaired so the section parses as YAML. README's `gbc` command description was corrected to match the same PSRAM ring and internal-SRAM circular DMA buffer. The section 5 YAML parsed, the fast lookup and section 5 record-id sets matched, and the routing references resolved; no firmware, build or deployment was involved, so all Status values are N/A. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventy-nine of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this documentation-only cycle; the operator's listening test of the performance image from entry 78 is still pending.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 80 COMMIT Unreleased 2026-12-18T17:43:34-07:00

#### Coming From:

Unreleased 4c8240c

#### Purpose:

Record the operator's acceptance of the optimized Game Boy emulator build and update the performance documentation to match.

#### Outcome:

The operator tested the performance image flashed in core-log entry 78 on the watch and reported no frame dips anymore, judging the emulation optimized enough; this records the operator test result that entry 78 left as NOT RUN. README's `gbc` command description now states that the operator tested the final performance build on 2026-12-18 and reported no frame dips, and the known-issues audio entry now records that same result while noting that no separate verdict on remaining audio crackle was reported. `.ai/core-reference.md` DEV-016 gained a revision note recording the operator's acceptance of the frame pacing after the entry 78 interpreter and audio hot-path work. No firmware was built, deployed or changed in this cycle, so Build and Deployment are N/A and User Test is PASS. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eighty of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the one-slot savestate, battery save, RTC and emulator control cycles are complete, and the audio crackle observation remains documented without a new verdict.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 81 COMMIT Unreleased 2026-12-18T21:53:34-07:00

#### Coming From:

Unreleased 02d48cb

#### Purpose:

Align the emulator's panel writes to the CO5300 tearing-effect output to remove screen tearing, and speed up the double-speed Game Boy path that left Harry Potter and the Sorcerer's Stone short of the frame rate.

#### Outcome:

The frame sender now waits for the panel's TE signal on GPIO 6 before each emulator frame write: `kernel/src/drivers/co5300.rs` measures the TE waveform at boot (measured on the watch as a 16638 us period, 60 Hz, with a 451 us high pulse) by polling the pin through a GPIO edge latch rather than an interrupt, `kernel/src/drivers/panel_sync_core.rs` holds the pure window arithmetic with host tests in `tools/tests/panel_sync_host` and `tools/tests/panel_sync_tests.py`, and `kernel/src/drivers/frame_sender.rs` starts each scaled write only in the window after the rising edge or just after the beam has passed the image's bottom row, reporting `te_timeouts`, `te_start_max_us` and `wake_sum_us` through `FBIO_SEND_STATS`; `gbc`'s `stats` mode prints those with `wake_avg_us` and `double_speed`. On the watch the operator reported screen tearing on Zelda DX's map scroll fixed, a small flicker still visible while the menu fades away on close, that audio sounded good, and that Harry Potter and the Sorcerer's Stone was not keeping frame rate. Both that ROM and Zelda DX run in CGB double speed, about 14,400 guest instructions a frame, so the core was reworked: one cached `irq_take` flag replaces the per-instruction interrupt test, HALT jumps whole hardware batches, the hardware batch is 16 cycles in single-speed and 64 in double-speed mode, the ALU opcode arms fold into one indexed dispatch, the sound mixers step length, envelope and sweep counters inline when a step lands inside the mix, tile rows expand through 256-entry spread tables, and the PPU sprite and priority scans moved out of line so `lcd_renderline` shrank from 6.0 to 1.7 KB; a per-page fetch-pointer cache was tried and reverted because it did not help on the watch. At the old batch size the new core produced byte-identical frames and audio over 400 host frames of both games with scripted pad input, the full host suite passed 698 of 698 tests with one skip, the release image (2,827,040 bytes, sha256 `974f3f236125efc7a5e520caa17e06ae601f8eb97d3346de9535a67098bb1237`) was flashed at 0x20000 and booted, and on it a 600-frame `gbc /mnt/sd/hp_stone.gbc 600 stats` run averaged `emu_avg_us` 11988 (from 13444) with `over` 3 (from 31) and `te_timeouts` 0 while a 600-frame Zelda DX run averaged 13157 us with `over` 3.

#### Next Steps:

The operator still needs to test the final image on the watch for the residual flicker while the emulator menu fades away and for Harry Potter and the Sorcerer's Stone's frame rate in play; the flicker has not been diagnosed, and the `over` count on heavy Harry Potter frames (3 of 600 in a title-screen run, and more in a 2000-frame run) leaves the double-speed path near the frame budget if gameplay turns out heavier still.

#### Files Modified:

- README.md
- kernel/src/drivers/co5300.rs
- kernel/src/drivers/frame_sender.rs
- kernel/src/drivers/gpio.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/panel_sync_core.rs
- kernel/src/drivers/pwm.rs
- kernel/src/main.rs
- tools/tests/panel_sync_host/main.rs
- tools/tests/panel_sync_tests.py
- userland/apps/src/bin/gbc.rs
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lcd.rs
- vendor/gnuboy/src/lib.rs
- vendor/gnuboy/src/sound.rs
- vendor/gnuboy/src/state.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 82 COMMIT Unreleased 2026-12-18T22:14:17-07:00

#### Coming From:

Unreleased 67c9e14

#### Purpose:

Record the operator's report that the batch-16/64 emulator image glitched at the bottom of the Sorcerer's Stone screen and popped audio, and restore exact hardware timing in the emulator core for the handoff.

#### Outcome:

The operator tested the image from core-log entry 81 (sha256 `974f3f236125efc7a5e520caa17e06ae601f8eb97d3346de9535a67098bb1237`) on the watch and reported the bottom of the Harry Potter and the Sorcerer's Stone screen glitchy, audio still popping as if underrunning, and asked whether it was running full speed; a `/dev/snd0` status read after a 2000-frame `hp_stone` run on the batch-8 image showed `snd_dropped_bytes` 170536, `snd_underruns` 330 across 1618 fills and `snd_errors` 0, and 2000-frame emulation averaged `emu_avg_us` 15102 with `over` 919 of 2000, so it was not holding full speed and the audio pops track the overrunning frames. A host comparison of the enlarged batch against the original 8-cycle batch over 1200 frames of scripted input showed 243 frames differing, falling to 40 when only the LCD update kept 8-cycle granularity, which identified the timing change as the cause of the glitch; the core now uses the original 8-cycle hardware update batch in both CPU modes (giving up the batch-64 speedup), restores the one-instruction EI delay that had been made immediate, and caches the TAC timer shift in `Cpu`, rebuilding it on TAC writes, reset and state load. With those changes the core reproduced the pre-optimization core's frame hashes and audio hash exactly over 400 host frames each of Harry Potter and the Sorcerer's Stone and Zelda DX with scripted pad input, the full host suite passed 698 of 698 tests with one skip, the release image (2,827,040 bytes, sha256 `bec8f31d3ccf27243df5e2e681ea0734a11c0d71144ace49265795f87ce4d162`) was flashed at 0x20000 and booted, and a 600-frame `gbc /mnt/sd/hp_stone.gbc 600 stats` run on it averaged `emu_avg_us` 13563, `emu_max_us` 35831, `over` 36 of 600 and `te_timeouts` 0, so it is within a couple of milliseconds of the frame budget but still overruns heavy frames and has not been user-tested. Session ended here at the operator's request for a handoff.

#### Next Steps:

The operator needs to test the flashed image (`bec8f31d...`) to confirm the bottom-of-screen glitch is gone and judge the remaining audio pops and Sorcerer's Stone frame rate in play. To regain the lost speed without breaking emulated timing, reduce interpreter and memory-access cost instead of enlarging the hardware batch (for example targeting the hot `LD (nn),A`, `LD HL,nn`, `LD A,(nn)` and `LD (HL+),A`/`LD A,(HL+)` opcodes and the unrolled `readb`/`writeb` map checks); the residual menu-close flicker in Zelda DX also remains undiagnosed, and audio underruns should fall once frames fit the 16.74 ms budget.

#### Files Modified:

- README.md
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lib.rs
- vendor/gnuboy/src/state.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 83 COMMIT Unreleased 2026-12-19T21:49:14-07:00

#### Coming From:

Unreleased 1dd68ea

#### Purpose:

Restore the 32 KB instruction cache that esp-hal's PSRAM setup halves, so the Game Boy emulator can hold full speed in double-speed games.

#### Outcome:

The operator first tested the image from core-log entry 82 and reported the bottom-of-screen glitch in Harry Potter and the Sorcerer's Stone gone but the audio still lagging with the frame rate; the audio counters from that session put it at about 90 percent of full speed with 1,091 of 2,469 buffer refills running short. Comparing the memory setup with TinyDesk showed that esp-hal 0.23.1 sets a 32 KB instruction cache at reset and then cuts it to 16 KB in `init_psram`, although its linker script reserves the full 32 KB, so `vendor/esp-hal/src/soc/esp32s3/psram.rs` now keeps 32 KB at no RAM cost and the new `tools/tests/icache_size_tests.py` guards the setting. A full 16 MiB flash backup was taken first as `backups/espressowatch-2026-12-19T2118.bin` (sha256 `e3ed0faac2aa09e70e200e65a45afcd617ee6d6c03c6333d0575a8121b76c698`), whose app region matches the entry 82 image. The release build passed, the host suite ran 700 tests with none failing and one skipped, and the image (2,827,040 bytes, sha256 `54cedf76c3e0a2ed2af91f2abd8c43f6fe73ca96ce3f7b21f7a84267eb873cc0`) was flashed at `0x20000`; a JTAG read of the cache control register went from 0xB to 0xF, confirming 16 KB before and 32 KB after. With the same emulator core, 2,000 Harry Potter frames went from `emu_avg_us` 15379 with `over` 988 to 11943 with `over` 5, and 2,000 Zelda DX frames from 12796 with `over` 198 to 10395 with `over` 0. 25 of 25 hard-reset boots and 1,000 of 1,000 program launches with Zelda DX drawing were clean, which is a shorter run than the 300 boots used for earlier boot faults. The operator reported Harry Potter much faster but still not perfect, with counters at about 99 percent speed and 165 of 6,393 refills short, and Zelda DX's speed good, with 6,268 frames at 59.5 fps, one over budget and 24 of 4,922 refills short. The flicker when the Zelda DX menu closes remained, about three or four flickers, in a session with a longest emulation time of 13.9 ms and `te_timeouts` 0, so slow frames and missed panel syncs are ruled out as its cause. README and THIRD_PARTY.md were updated, reference record SOC-003 was added with routing and index entries, and DEV-016 was revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry against the template.

#### Next Steps:

The operator has an idea for fixing the Zelda DX menu-close flicker, which should be heard before a plan is proposed. The operator also wants 120 MHz PSRAM explored as its own cycle, which needs ESP-IDF's read-timing tuning ported into the vendored esp-hal, flash moved to a compatible clock and a fallback to 80 MHz, since the attempt in core-log entry 34 crashed without tuning. Harry Potter and the Sorcerer's Stone still has a few slow frames, the longest about 37 ms, and drops 0.5 to 0.9 s of audio per scripted run, neither diagnosed, and a 300-boot soak of this image remains to be run.

#### Files Modified:

- README.md
- THIRD_PARTY.md
- tools/tests/icache_size_tests.py
- vendor/esp-hal/src/soc/esp32s3/psram.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 84 COMMIT Unreleased 2026-12-19T23:05:53-07:00

#### Coming From:

Unreleased 9fdf680

#### Purpose:

Run flash and PSRAM at 120 MHz with a read delay measured at boot, so that cache misses cost the emulator less.

#### Outcome:

ESP-IDF v5.3.1's read-timing sweep was ported into the vendored esp-hal (`mspi_tuning.rs`, with the choice of sampling point in `mspi_select.rs`), and the kernel now asks for 120 MHz flash and PSRAM and keeps the previous 80 MHz setting if the sweep has no clear answer. Because flash commands share the delay registers with the caches, `drivers::flash` now freezes the caches and returns the bus to 80 MHz around each command; a boot check reads both chips through the caches and can also fall back, and the new `/proc/mspi` reports the result and checks both chips on every read. The release build passed, the host suite ran 709 tests with none failing and one skipped, and the image (2,831,664 bytes, sha256 `8ee7a81631440bf37aff0451dadf6de35397cf49756a2cc81cb185adffb03f67`) was flashed at `0x20000`; the backup from core-log entry 83 was the fallback. The first boot ran at 120 MHz with flash passing at sampling points 2 to 4, PSRAM at 2 to 5, and 3 used for both. Forty of 40 hard-reset boots and 1,000 of 1,000 program launches with Zelda DX drawing were clean, 3,094 memory checks over seven minutes with Zelda DX drawing found no error, and eight files written to flash hashed correctly before and after a software reboot. The speed gain is small: 2,000 scripted frames of Harry Potter and the Sorcerer's Stone went from `emu_avg_us` 11943 to 11559 and `emu_max_us` 37333 to 31569 with `over` 5 both times, and Zelda DX from 10395 to 10111 with `over` 0. The operator reported Harry Potter smoother, with 4,029 frames at 99.5 percent speed and 63 of 3,152 audio refills short, and Zelda DX good, with 4,974 frames, two over budget, 17 of 3,136 refills short and `te_timeouts` 0. That Zelda DX session also dropped 1,796,740 bytes of audio, roughly ten seconds, with `snd_avail_errors` 37 where the two other recorded play sessions had 0, meaning the audio task reached its buffer too late 37 times; the operator attributes this to loading a savestate, which was done twice, and a longer run to confirm that was declined, so the cause is not established by measurement. Refused back-to-back SSH connections were seen during testing and occur equally on the previous image. README and THIRD_PARTY.md were updated, reference record SOC-004 was added with routing and index entries, and SOC-003 and DEV-016 were revised. The core-syntax audit re-read `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry against the template.

#### Next Steps:

The operator has an idea for fixing the Zelda DX menu-close flicker, which should be heard before a plan is proposed. If sound drops out in play without a savestate load, read `snd_avail_errors` in `/dev/snd0` first and compare with 80 MHz. Harry Potter and the Sorcerer's Stone still has a few slow frames, the longest about 32 ms, and drops under a second of audio per run, neither diagnosed. The 120 MHz setting has not been tested with the watch hot or on a low battery, and the read delay is measured only at boot.

#### Files Modified:

- README.md
- THIRD_PARTY.md
- kernel/src/drivers/flash.rs
- kernel/src/fs/procfs.rs
- kernel/src/main.rs
- kernel/src/mm/mod.rs
- kernel/src/mm/mspi.rs
- tools/tests/flash_guard_tests.py
- tools/tests/mspi_select_host/main.rs
- tools/tests/mspi_select_tests.py
- vendor/esp-hal/src/soc/esp32s3/mspi_select.rs
- vendor/esp-hal/src/soc/esp32s3/mspi_tuning.rs
- vendor/esp-hal/src/soc/esp32s3/psram.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 85 COMMIT Unreleased 2026-12-19T23:18:32-07:00

#### Coming From:

Unreleased 43ac48c

#### Purpose:

Stop the picture flickering while the Zelda DX menu closes by keeping each frame's row palette table with the frame while it is being sent.

#### Outcome:

The operator proposed validating the emulator against Game Boy test ROMs, suspecting that the flicker and other small glitches were emulation errors, and approved starting on that plan. The flicker was examined first: the operator's Zelda DX savestate was copied from the watch and the menu closed under scripted input in the host build of the core, and the emulated frames showed a clean fade that agreed with binjgb, another emulator, run from the same battery save. The fault was in the hand-off to the panel. `gbc` gives the frame sender the addresses of a frame's pixels, palettes and row palette table and then calls `swap_frame`, but the row table was an array inside the `Frame` struct, so the swap exchanged its contents in place and the sender read the next frame's table; this has been so since commit dfd798c. Replaying the menu close as the sender reads it gave three fully white frames in the fade-in, which matches the two to four full-screen refreshes the operator described. `Frame::row_palette` in `vendor/gnuboy/src/lib.rs` is now a separate heap allocation, after which the same replay gave no wrong frame and all 300 emulated pictures were unchanged. A new `sent_frame` host test reads a frame through the submitted addresses while the next is drawn; it failed on the old code and passes now. The release build passed, the host suite ran 710 tests with none failing and one skipped, and the image (2,831,536 bytes, sha256 `fda93bbbbdfe0a1d6d89cc6dcb6c4733ad9302b3bbf2fc0902e086fc767d17e8`) was flashed at `0x20000` with the hash verified. The operator tested Zelda DX on the watch and reported the flicker fixed. The speed benchmark was not repeated, and the session was still running when this was written, so its counters were not collected. README was updated and reference records DEV-016 and DEV-020 were revised; the missing blank line before entry 84 was added as a mechanical correction. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry against the template.

#### Next Steps:

Continue the approved accuracy work on the host: run the test ROM collections on the Rust core and on the original C gnuboy to separate port errors from inherited ones, then bring the operator a list of fixes ranked by visible effect and speed cost, skipping tests that need pixel-by-pixel drawing. A first run of the Blargg ROMs passed all 11 CPU instruction tests and failed the instruction timing, interrupt timing and HALT bug tests, all 12 Game Boy Color sound tests, and at least the first two memory timing tests. The window layer is also suspected of counting its lines wrongly when a game moves or hides it partway down the screen. Check with the operator which small glitches remain, since this fix may have removed some. Harry Potter and the Sorcerer's Stone still has a few slow frames and drops under a second of audio per run, neither diagnosed.

#### Files Modified:

- README.md
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- vendor/gnuboy/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 86 COMMIT Unreleased 2026-12-19T23:56:15-07:00

#### Coming From:

Unreleased 76b7985

#### Purpose:

Correct the Game Boy core's visible and crash-prone accuracy faults found by public test ROMs without slowing the heaviest Game Boy Color games.

#### Outcome:

The operator set the goal as the most accuracy possible without the heaviest Game Boy Color games dropping below full speed, not cycle accuracy, and approved three batches of fixes; this entry is batch 1. Comparing the Rust core with the original C gnuboy showed that nearly all the failures are inherited, not port errors. The core now has correct MBC1 and MBC2 banking including MBC1 multicarts (one MBC1 ROM used to panic it), a window line counter that replaces a per-game correction, sprite priority with LCDC bit 0 clear, a white picture while the LCD is off with the first frame after it returns not shown, HALT that does not sleep when an interrupt is already waiting, unused register bits that read as 1, and an MBC3 clock that counts emulated cycles. The new `tools/gameboy_accuracy.py` downloads the ROM collection by hash, keeps it out of the repository and scores the core in about 11 seconds: 1,247 of 4,210 tests passed before and 1,639 now, with 410 gained and 18 lost. The lost ones are mostly timer and interrupt timing and were judged, not proven, to have passed only through the 8-cycle rounding. The first build was about 13% slower on the watch (Harry Potter and the Sorcerer's Stone 13,066 us, Zelda DX 11,130 us) because wrapping the opcode match in a loop for the HALT bug made the compiler spill more of `cpu_emulate` to the stack; that bug's repeated opcode was therefore left out, which gave up 10 tests, and the sprite case was moved out of `spr_scan`. The final build averages 11,531 us with 5 of 2,000 frames over budget and 10,019 us with none over, against 11,559 us and 10,111 us before. On the host, savestates made by the old core load, and of 12,000 scripted frames from a savestate 100 differ in Zelda DX and 464 in Harry Potter; those inspected were LCD-off frames, where the old core left a half-erased menu on screen. Four new host cases cover the mappers, window, LCD-off and HALT changes and fail on the old core, and the suite ran 714 tests with none failing. The image (2,832,048 bytes, sha256 `3e0c8e207aa9c1de93e93d6fee8d8bd08649cf35580162d34d333bf3564b6ed8`) was flashed at `0x20000` with the hash verified. The operator tested Harry Potter only and passed it; Zelda DX and original Game Boy games have not been tested by the operator on this build, and the session was still running when this was written, so its counters were not collected. README and reference record DEV-017 were updated and TOL-009 was added. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry against the template.

#### Next Steps:

First have the operator finish checking this build, which is on the watch: Zelda DX's menu and an existing savestate, and an original non-Color Game Boy game, as only test ROMs have exercised that path. Then do approved batch 2, sound: register read masks, length counters and their extra clocking on trigger, sweep calculation on trigger with period 0 counted as 8, channels silenced when their DAC is off, and registers cleared at power-off; start from the Blargg `cgb_sound` messages. Batch 3 follows on its own because it is the riskiest: replace the fixed 8-cycle hardware batch with updates on I/O access or at the next event, which should recover the lost timing tests and the rtc3test clock test that still reads wrong. Effects within a scanline and cycle-exact sound or memory timing are agreed to be skipped. For each batch save a score with `tools/gameboy_accuracy.py --save` first, compare with `--against`, then run `gbc <rom> 2000 stats` on the watch for both games against the averages above; anything that takes Harry Potter below full speed comes back out, and the size and stack frame of `cpu_emulate` in the disassembly show a bad compile before flashing. Harry Potter still has a few frames of about 31 ms and small audio drops, neither diagnosed, and the 120 MHz memory setting has not been tested hot or on a low battery.

#### Files Modified:

- README.md
- tools/gameboy_accuracy.py
- tools/gameboy_accuracy/runner.rs
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lcd.rs
- vendor/gnuboy/src/lib.rs
- vendor/gnuboy/src/state.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 87 COMMIT Unreleased 2026-12-20T08:24:06-07:00

#### Coming From:

Unreleased f617ff8

#### Purpose:

Record the operator's acceptance of the entry 86 Game Boy accuracy build on the watch with Zelda DX.

#### Outcome:

The operator tested the entry 86 image (2,832,048 bytes, sha256 `3e0c8e207aa9c1de93e93d6fee8d8bd08649cf35580162d34d333bf3564b6ed8`) with Zelda DX on the watch on 2026-12-20 and reported `works perfect`, closing the Zelda DX half of the check entry 86 left open; the emulator was run on the watch and exited back to Wi-Fi and SSH with no fault. No firmware was built, flashed or changed in this documentation-only cycle, so Build and Deployment are N/A and User Test is PASS. README's accuracy known-issue item now records the operator's Zelda DX pass, and reference record DEV-017's verification gained the same revision note. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eighty-seven of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator's Zelda DX check is closed; the remaining check entry 86 named is an original non-Color Game Boy game on this build, if the operator wishes to try one, and the next engineering work is the approved batch 2 accuracy pass on Game Boy sound (register read masks, length counters and their extra clocking on trigger, sweep calculation on trigger with period 0 counted as 8, channels silenced when their DAC is off, and registers cleared at power-off), scored before and after with `tools/gameboy_accuracy.py --save` and `--against`, then timed on the watch with `gbc <rom> 2000 stats` against the entry 86 averages so Harry Potter and the Sorcerer's Stone stays at full speed; batch 3 timing work follows separately.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 88 COMMIT Unreleased 2026-12-20T08:30:46-07:00

#### Coming From:

Unreleased 763f698

#### Purpose:

Record the operator's acceptance of the entry 86 Game Boy accuracy build on the watch with Super Mario Land.

#### Outcome:

The operator tested the entry 86 image (2,832,048 bytes, sha256 `3e0c8e207aa9c1de93e93d6fee8d8bd08649cf35580162d34d333bf3564b6ed8`) with Super Mario Land, an original non-Color Game Boy game, on the watch on 2026-12-20 and reported `works perfect, pass`, closing the second check entry 86 and entry 87 left open alongside Zelda DX. The ROM was extracted from the operator's zip, copied to `/mnt/sd/super_mario_land.gb` over SFTP, and its SHA-256 on the watch matched the host (`49fbd2f61f953d5ef28cab73e357e524c3009ad19fcf30f6a9ee0ae273be41dc`) before `gbc /mnt/sd/super_mario_land.gb` was started; the emulator ran on the watch and exited back to Wi-Fi and SSH with no fault. No firmware was built, flashed or changed in this documentation-only cycle, so Build and Deployment are N/A and User Test is PASS. README's accuracy known-issue item now also records the Super Mario Land pass, and reference record DEV-017's verification gained the same revision note. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eighty-eight of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Both operator checks named in entries 86 and 87 are closed on the entry 86 build, and the next engineering work is the approved batch 2 accuracy pass on Game Boy sound (register read masks, length counters and their extra clocking on trigger, sweep calculation on trigger with period 0 counted as 8, channels silenced when their DAC is off, and registers cleared at power-off), scored before and after with `tools/gameboy_accuracy.py --save` and `--against`, then timed on the watch with `gbc <rom> 2000 stats` against the entry 86 averages so Harry Potter and the Sorcerer's Stone stays at full speed; batch 3 timing work follows separately.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 89 COMMIT Unreleased 2026-12-20T09:19:21-07:00

#### Coming From:

Unreleased a67c4b2

#### Purpose:

Implement the approved batch 2 Game Boy sound-accuracy pass on the APU.

#### Outcome:

The register-level Game Boy APU was rewritten in `vendor/gnuboy/src/sound.rs` around the DIV-APU frame sequencer, closing the batch 2 sound-accuracy work: APU register read-back masks, power-off clearing with writes ignored while off, length counters and their trigger and extra-clocking rules, sweep calculation and overflow on trigger with period 0 treated as 8, DAC-off channel disabling, wave RAM access while playing, and channel status in NR52; register reads and writes synchronise sound at instruction boundaries through `sound_read` in `vendor/gnuboy/src/hw.rs` and the pending cycle counter in `vendor/gnuboy/src/cpu.rs`, and the sample mixer runs on the fixed output grid. Savestates moved to version 2 in `vendor/gnuboy/src/state.rs`, with a version 1 snapshot loading by rebuilding APU timing from the I/O registers; the watch's existing `zelda_dx.state` copy loaded and resaved cleanly on the host. The host suite passed 715 of 715 tests with one skip, the new `sound_regs` host case failing on the old core; all twelve Blargg `cgb_sound` single ROMs and the combined ROM passed; `tools/gameboy_accuracy.py` rose from 1,639 to 1,701 of 4,210 (65 gained, 3 Gambatte sound-timing tests lost); the release build passed with `gbc` at 45,657 bytes of text in the 48 KB slot, `cpu_emulate` 7,424 bytes with a 128-byte stack frame (old 7,280 bytes and 112), and the image (2,833,328 bytes, sha256 `eff4f6206c2e946e1fff73ee132f14ae622191ccec814c0360b922195032f807`) was flashed at `0x20000` with the hash verified and booted. On the watch, 2,000-frame `gbc <rom> 2000 stats` runs averaged `emu_avg_us` 10,586 with `over` 0 for Zelda DX and 11,541 with `over` 2 for Harry Potter and the Sorcerer's Stone, against 10,019 and 11,531 us before, and the operator tested the build and reported `sounds good. pass`. README and reference record DEV-021 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eighty-nine of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Batch 2 sound accuracy is closed on the operator's pass; batch 3 timing work (replacing the fixed 8-cycle hardware batch with updates on I/O access or at the next event, starting from Blargg's instruction timing, interrupt timing and HALT bug tests and the rtc3test clock test) follows as its own cycle with the same accuracy scoring and watch speed check, and Harry Potter and the Sorcerer's Stone still has a few slow frames of about 32 ms and small audio drops, neither diagnosed, while the 120 MHz memory setting has not been tested hot or on a low battery.

#### Files Modified:

- README.md
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/sound.rs
- vendor/gnuboy/src/state.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 90 COMMIT Unreleased 2026-12-20T10:25:16-07:00

#### Coming From:

Unreleased cf41e19

#### Purpose:

Implement the approved batch 3 Game Boy timing pass by replacing the fixed 8-cycle hardware batch with lazy event-driven timing.

#### Outcome:

The fixed 8-cycle hardware batch in `vendor/gnuboy/src/cpu.rs` was replaced by lazy event-driven timing, closing the batch 3 timing work: hardware time is kept in half-dot units (2.097 MHz), `hw_sync` and `hw_schedule` in `vendor/gnuboy/src/hw.rs` advance the divider, timer, serial port, LCD, APU and RTC on demand at each I/O access in the instruction's last machine cycle and whenever the next CPU-visible event (LCD state change, timer overflow, serial completion) falls due at an instruction boundary, and the timer, divider and serial port are clocked from the CPU clock while the LCD, APU and RTC keep wall time, with the cartridge RTC also syncing on latch and register accesses; the new host `timing` case in `tools/tests/gnuboy_host/main.rs` covers TIMA increments, overflow reload and IF, and the double-speed rate and fails on the previous core. The host suite passed 716 of 716 tests with one skip, the release build passed with `gbc` at 55,516 bytes compacted and 46,573 bytes of text in the 48 KB slot, `cpu_emulate` 7,526 bytes with a 128-byte stack frame (was 7,424), and the image (2,834,224 bytes, sha256 `c2e8c5d4b0fc9b531ca80429e8b47b23023dc65b331e5fabd24636d1f12759a8`) was flashed at `0x20000` with the hash verified and booted. `tools/gameboy_accuracy.py` rose from 1,701 to 1,924 of 4,210 (500 gained, 277 lost); Blargg `instr_timing` and `interrupt_time` and all three `rtc3test` parts now pass, 7 of the 18 tests lost in batch 1 pass again, and the 277 lost are almost all Gambatte cycle-exact PPU/STAT, window, sprite and halt tests that the old 8-cycle stale read had let through; Blargg `halt_bug` still fails as agreed. On the watch, 2,000-frame `gbc <rom> 2000 stats` runs averaged `emu_avg_us` 10,957 with `over` 0 for Zelda DX and 12,093 with `over` 2 for Harry Potter and the Sorcerer's Stone, against 10,586 and 11,541 us in entry 89, and the operator tested the build and reported `plays great! pass`. README and reference record DEV-022 were updated and DEV-021 was revised. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

All three approved accuracy batches are closed on the operator's pass; the Game Boy core is as accurate as full speed allows without being cycle accurate, with in-scanline PPU/STAT effects and the HALT bug's repeated opcode deliberately left out. Harry Potter and the Sorcerer's Stone still has a few slow frames of about 22 ms and small audio drops, neither diagnosed, the 120 MHz memory setting has not been tested hot or on a low battery, and a 300-boot soak of the current image has not been run.

#### Files Modified:

- README.md
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- vendor/gnuboy/src/cpu.rs
- vendor/gnuboy/src/hw.rs
- vendor/gnuboy/src/lib.rs
- vendor/gnuboy/src/sound.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 91 COMMIT Unreleased 2026-12-20T10:34:07-07:00

#### Coming From:

Unreleased 928ce60

#### Purpose:

Take a verified full 16 MiB flash backup of the watch after the Game Boy timing cycle.

#### Outcome:

The full 16 MiB flash was read with `esptool --chip esp32s3 -p /dev/ttyACM0 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000` into `backups/espressowatch-2026-12-20T1027.bin`, 16777216 bytes in 361.8 seconds at 370.9 kbit/s, sha256 `38b8d5a80370c64875b2b4bd77a812b25afbc45805af2a1bfb732bc71986e865`; the rate was the slow stub state seen before, about half the 743.2 kbit/s measured on another run. The app region at 0x20000 compared byte for byte with the last flashed image `/tmp/eswatch_b3.img` (2834224 bytes, sha256 `c2e8c5d4b0fc9b531ca80429e8b47b23023dc65b331e5fabd24636d1f12759a8`), the partition table at 0x8000 began with the `aa50` magic, and `git check-ignore` confirmed the dump is excluded by the `backups/` rule. The board was hard-reset out of the bootloader afterwards and answered over SSH (`up 0:00:28`). No firmware was built, deployed or tested in this diagnostic-only cycle, so Files Modified is None and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-one of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, no Files Modified entries, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the verified backup is kept locally and untracked, and the watch is running the entry 90 image with the console up. The open items from entry 90 are unchanged: Harry Potter and the Sorcerer's Stone's few slow frames and small audio drops are undiagnosed, the 120 MHz memory setting has not been tested hot or on a low battery, and a 300-boot soak of the current image has not been run.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 92 COMMIT Unreleased 2026-12-20T10:54:54-07:00

#### Coming From:

Unreleased 9d6b503

#### Purpose:

Add the green Hold key and an APPS label to the main UI margins.

#### Outcome:

`kernel/src/drivers/margins.rs` now gives the topmost right-column button the unlabelled green (`0x07E0`, `COL_FILL_HOLD`) Hold face in the main UI as well as the emulator, renames the left column's second button from `ABCD` to `APPS` in the main UI (the emulator keeps `LOAD`/`SAVE` there), renames the hold state to `HOLD_DOWN`, and clears the other left-column labels and right-column arrows while the Hold button is down in main mode, repainting the full columns through a factored `paint_columns` helper and asking the panel console for a redraw because the right column's sacrificial pixel overruns the framebuffer; `kernel/src/drivers/touch.rs` tracks any finger on the Hold face in both modes, fires a haptic tap on a fresh main-mode press, and calls `margins::set_hold(held, emu)`; `kernel/src/drivers/wifi.rs` calls `reset_emu_left` before `paint_emu_right` when entering emulator mode so the Held state and volume label are reset before the right column is painted. The host suite passed 716 of 716 tests with one skip, the release build passed, and image `/tmp/eswatch_ui_hold.img` (2,833,984 bytes, sha256 `f5ad8568137ed91cabb3461e7fc6b4970eb9a6d1bd3ca11a6427006bed5a71b9`) was flashed at `0x20000` with the hash verified and booted; the operator tested the glass and reported `pass. looks great`. README and reference record DEV-011 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-two of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the APPS button and the main-UI Hold button have no further action wired yet, and the open items from entry 90 remain unchanged.

#### Files Modified:

- README.md
- kernel/src/drivers/margins.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 93 COMMIT Unreleased 2026-12-20T13:31:19-07:00

#### Coming From:

Unreleased 82be51f

#### Purpose:

Adapt `gbc` to the reorganized SD-card media and saves tree and move the Game Boy and Game Boy Color ROM collections into it.

#### Outcome:

The SD card layout moved to `/mnt/sd/media/gb/{retail,homebrew,diagnostic}` and `/mnt/sd/media/gbc/{retail,homebrew,diagnostic}` with matching `/mnt/sd/saves/gb` and `/mnt/sd/saves/gbc`. All 1,143 ROMs from `/run/media/vash/MiSTer_Data/games/GBC` and `/run/media/vash/MiSTer_Data/games/Gameboy` were extracted from their zips into that tree and each SHA-256 was rechecked against the source zip: 542 GBC retail, 1 GBC homebrew (`(Hack) Link's Awakening Redux.gbc`), and 600 GB retail, plus the existing `zelda_dx.gbc`, `zelda.gbc`, `zelda2.gbc`, `crystal.gbc`, `hp_stone.gbc`, `hp_chamber.gbc`, `Legend of Zelda, The - Link's Awakening DX.gbc` and `super_mario_land.gb`, leaving the diagnostic folders empty and skipping MiSTer's `mister-boot.gb`, `boot1.rom` and `Palettes` folders. `userland/apps/src/bin/gbc.rs` now chooses the save directory from the ROM path (`media/gb/` to `saves/gb`, `media/gbc/` to `saves/gbc`, and a ROM outside those trees by the cartridge header's DMG/CGB mode) for `.sav`, `.rtc` and `.state` files, raises `SAVE_PATH_MAX` from 128 to 320 so full No-Intro names fit, and creates `saves` and the matching per-system directory before writing. `kernel/src/fs/fat32.rs` adds `DirScan`, which keeps the directory chain cursor and the current 512-byte sector across entries and is used by `readdir`, `find_entry`, `find_free_run` and `short_names`; the old per-entry path re-walked the chain from cluster 0 and re-read each sector sixteen times under the interrupt-masking filesystem lock, so listing the 601-file `media/gb/retail` over SSH stalled the board until this fix. The host suite passed 716 of 716 with one skip, the release build passed, and image `/tmp/eswatch_sdlayout3.img` (2,835,344 bytes, sha256 `42566105247ba7292b98970e029d120409ff2f8cb1c690637ea3bb7ff04d3d2d`) was flashed at `0x20000` with the hash verified and booted. On the watch, SSH listing of `media/gb/retail` and `saves/gb` completed in 0.79 s, `gbc /mnt/sd/media/gbc/retail/zelda_dx.gbc 120 stats` averaged 11,872 us per frame with over 0, Super Mario Land from `media/gb/retail` ran 60 frames, Zool from the end of the 601-file folder loaded and ran 30 frames, and Crystal and Link's Awakening wrote saves under `saves/gbc` and `saves/gb`; the operator tested the build and reported `pass` while noting further testing comes with a later feature. README and reference record FS-022 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-three of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the new media and saves layout is in place and `gbc` uses it, with further SD-card testing deferred to the next feature cycle. The open items from entry 90 are unchanged.

#### Files Modified:

- README.md
- kernel/src/fs/fat32.rs
- userland/apps/src/bin/gbc.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 94 COMMIT Unreleased 2026-12-20T13:36:41-07:00

#### Coming From:

Unreleased 11c7015

#### Purpose:

Take a verified full 16 MiB flash backup of the watch after the SD layout and FAT32 scan cycle.

#### Outcome:

The full 16 MiB flash was read with `esptool --chip esp32s3 -p /dev/ttyACM0 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000` into `backups/espressowatch-2026-12-20T1333.bin`, 16777216 bytes in 184.0 seconds at 729.3 kbit/s (the normal stub rate, unlike the 370.9 kbit/s of entry 91), sha256 `e09e5a004fe634dc6fef4139b02f46fbf653b34167bd27b3fa91af4e4dbdd522`; the app region at 0x20000 compared byte for byte with the last flashed image `/tmp/eswatch_sdlayout3.img` (2835344 bytes, sha256 `42566105247ba7292b98970e029d120409ff2f8cb1c690637ea3bb7ff04d3d2d`), the partition table at 0x8000 began with the `aa50` magic, and `git check-ignore` confirmed the dump is excluded by the `backups/` rule. The board was hard-reset out of the bootloader afterwards. No firmware was built, deployed or tested in this diagnostic-only cycle, so Files Modified is None and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-four of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, no Files Modified entries, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the verified backup is kept locally and untracked, and the watch is back out of the bootloader. The open items from entry 90 are unchanged, and further SD-card testing is deferred to the next feature cycle.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 95 COMMIT Unreleased 2026-12-20T14:13:17-07:00

#### Coming From:

Unreleased bc8abfd

#### Purpose:

Design the Files app's file-launcher screen as a static mockup and record the approved UI for the upcoming `files` app.

#### Outcome:

`tools/file_launcher_mockup.py` renders the 410x502 glass mockup with the firmware's real Lumen 2x glyphs, the current margin geometry and status strip, and the launcher chrome: a `media/gbc/retail` location bar with a green `1/542` counter, a violet `0x58CB` divider, single-line file entries (dummy labels taken from the GBC retail folder) clipped on the right for later horizontal scrolling, a full-width green `0x07E0` selection bar with black text, and a right-hand scrollbar. Through operator iterations the parent `..` entry, the bottom `A OPEN`/`B BACK` footer and its divider were removed, and the margin buttons were relabelled for app mode: the right column's left and right arrows became counter-clockwise 2x `PgUp` and `PgDn` and the bottom strip's `Next` became `Up`, with the remaining arrows, `Enter` and `Quit` unchanged. The rendered mockups are written under `ci-artifacts/` (gitignored) and the operator approved the design with `looks great` and directed that it become the `files` app. No firmware was built, flashed or tested in this design-only cycle, so Build and Deployment are N/A and User Test is PASS for the mockup review. README's tools directory line now lists the mockup script. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-five of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Implement the approved launcher design as a new userland app named `files` on the watch, wired to the panel, touch and margin buttons so the operator can navigate the SD card; `.gb` and `.gbc` file associations will follow once the launcher works.

#### Files Modified:

- README.md
- tools/file_launcher_mockup.py

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 96 COMMIT Unreleased 2026-12-20T14:26:10-07:00

#### Coming From:

Unreleased 18fe525

#### Purpose:

Implement the approved launcher design as the new `files` app with app-mode margin labels and button navigation.

#### Outcome:

`userland/apps/src/bin/files.rs` was added and listed in `APPS` in `kernel/build.rs`; it renders the approved 320x400 launcher with Lumen 2x glyphs from `kernel/src/drivers/font_lumen.rs` (location bar, green `selected/total` counter, violet `0x58CB` divider, single-row entries with directories first and case-insensitive alphabetical order, green `0x07E0` selection bar, right-hand scrollbar) and starts at `/mnt/sd`. Navigation is driven by margin buttons: up/down move one row, PgUp/PgDn page eight rows, Up goes to the parent folder, Enter opens a directory, and Quit exits. A generic app mode was added so a launcher can take the glass and margins instead of the emulator: `kernel/src/drivers/wifi.rs` carries `APP_MODE` beside `EMU_MODE` with `enter_app_mode`, `leave_app_mode` and `app_owned_by_current` sharing the same parking as `gbc`; `kernel/src/drivers/touch.rs` adds `TOUCH_IOC_APP_MODE` (0x4905, root only) and `TOUCH_IOC_APP_BUTTON` (0x4906, codes 1..7 for Next/Enter/Quit/Left/Right/Up/Down), skips panel-console dispatch and Hold tracking in app mode, haptically taps accepted presses and drops queued presses on enter, leave and owner reap; `kernel/src/drivers/margins.rs` uses a `MarginMode` enum and `paint_app` to show the right column as counter-clockwise `PgUp`/`PgDn` and the bottom strip's `Next` as `Up`, keeping the remaining arrows, `Enter`, `Quit` and the left column; `margins_geom.rs` carries the app-mode slot and label constants. `tools/tests/margin_host/main.rs` and `margin_input_tests.py` add `app_controls`, and the host suite passed 717 of 717 tests with one skip. The release build passed with `files` at 18,476 bytes, and image `/tmp/eswatch_files1.img` (2,854,944 bytes, sha256 `fca0205faed6eba3ad978fecd63f9c9c54cd91887056c1ec3ac5d96166001306`) was flashed at `0x20000` with the hash verified and booted. On the watch `/bin/files` launched from the serial console, parked the console and Wi-Fi, drew the launcher with the app-margin labels, navigated the SD tree, restored the main chrome and Wi-Fi on exit, and a kill of the process restored mode through the reap path; the operator tested it on the glass and reported `looks great. pass`. README and reference record DEV-023 were updated, DEV-011 gained a revision note, and README's binary and host-test counts moved to 226 and 717. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-six of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Files app launches and navigates; next work is wiring `.gb` and `.gbc` file associations to it, scrolling long filenames, touch row selection, and launching `files` from the APPS margin button. Further SD-card testing remains deferred to those features.

#### Files Modified:

- README.md
- kernel/build.rs
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py
- userland/apps/src/bin/files.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 97 COMMIT Unreleased 2026-12-20T14:34:26-07:00

#### Coming From:

Unreleased fabc031

#### Purpose:

Compact the Files app's file list to one 20 px row per entry and port the approved mockup layout to the watch.

#### Outcome:

`tools/file_launcher_mockup.py` was updated to the dense layout and the operator approved it with `much better`, so `userland/apps/src/bin/files.rs` now uses a row height of one 2x Lumen cell (`FONT_CELL_H * 2`, 20 px), 18 visible entries from y 32 to y 392 with text drawn at the row top and a 20 px green selection bar, and PgUp/PgDn page by 18 rows; the 42 px layout had left too much space per item and showed only 8 entries. The scrollbar track spans the taller list and its thumb scales with the 18-row window. The host suite passed 717 of 717 tests with one skip, the release build passed, and image `/tmp/eswatch_files2.img` (2,854,944 bytes, sha256 `3b7c64e416e42ebab6499513204ebf817b2fe4ce39a7a18f144c8c996709e330`) was flashed at `0x20000` with the hash verified and booted. The operator tested the compact launcher on the watch and reported `looks great. pass`. README and reference record DEV-023 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-seven of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The compact launcher is in place; next work remains wiring `.gb` and `.gbc` file associations, scrolling long filenames, touch row selection, and launching `files` from the APPS margin button.

#### Files Modified:

- README.md
- tools/file_launcher_mockup.py
- userland/apps/src/bin/files.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 98 COMMIT Unreleased 2026-12-20T15:19:23-07:00

#### Coming From:

Unreleased bc906cf

#### Purpose:

Add marquee scrolling to the Files app's selected label so long filenames can be read in full.

#### Outcome:

`userland/apps/src/bin/files.rs` now keeps per-selection marquee state (`ScrollState` with `StartDelay`, `Scrolling` and `EndHold` phases, keyed by the current path and selected index) and draws the selected row clipped to the list area with a horizontal offset. A label that does not fit waits 1 s at the start, scrolls left at `SCROLL_SPEED_PX_S` until its last character is fully visible, holds 1 s at the end, snaps back to the start and waits 1 s before the next pass; selecting another entry resets the cycle, and labels that fit do not move. The first build used 20 px/s and the operator asked for faster, so the speed was doubled to 40 px/s, and after a pass the operator asked for the 1 s wait to apply after the snap-back as well, which now returns to `StartDelay`. The host suite passed 717 of 717 tests with one skip, the release build passed, and images `/tmp/eswatch_files3.img` (sha256 `6f933f6f2443f6087f9f095e8b0bd7428c9f4f2f1b54c53f1648737ac0f3221e`), `/tmp/eswatch_files4.img` (sha256 `f64e864786a0d489f91d597d76137ec1708273bcd415662de10767a82a298653`) and the final `/tmp/eswatch_files5.img` (2,855,968 bytes, sha256 `50560169f256d053e7c782f5d03e247d977498c961b256bc2774226e62e5d99e`) were flashed at `0x20000` with the hash verified and booted; the operator reported `works great!` for the first scroll, `the speed is good now` for 40 px/s, and `works perfect now. pass` for the snap-back delay. README and reference record DEV-023 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-eight of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The marquee is closed on the operator's pass; next work remains wiring `.gb` and `.gbc` file associations, touch row selection, and launching `files` from the APPS margin button.

#### Files Modified:

- README.md
- userland/apps/src/bin/files.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 99 COMMIT Unreleased 2026-12-20T15:23:25-07:00

#### Coming From:

Unreleased ad00a2f

#### Purpose:

Take a verified full 16 MiB flash backup of the watch after the Files app marquee cycle.

#### Outcome:

The full 16 MiB flash was read with `esptool --chip esp32s3 -p /dev/ttyACM0 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000` into `backups/espressowatch-2026-12-20T1520.bin`, 16777216 bytes in 183.8 seconds at 730.1 kbit/s, sha256 `73ae899a5b4fb0042e023faa83aed062ffe0153ab75010f53d83544e79b9239b`; the app region at 0x20000 compared byte for byte with the last flashed image `/tmp/eswatch_files5.img` (2855968 bytes, sha256 `50560169f256d053e7c782f5d03e247d977498c961b256bc2774226e62e5d99e`), the partition table at 0x8000 began with the `aa50` magic, and `git check-ignore` confirmed the dump is excluded by the `backups/` rule. The board was hard-reset out of the bootloader afterwards. No firmware was built, deployed or tested in this diagnostic-only cycle, so Files Modified is None and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ninety-nine of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, no Files Modified entries, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the verified backup is kept locally and untracked, and the watch is back out of the bootloader. The active log is now at its 100-entry limit, so the next log cycle must archive the current log as a dated tar.gz in `archived_logs/`, clear `core-log.md` and start it with a handoff entry.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 100 COMMIT Unreleased 2026-12-20T15:42:50-07:00

#### Coming From:

Unreleased cf7dbb2

#### Purpose:

Add a virtual storage root above the SD card root in the Files app with an SD Storage entry.

#### Outcome:

`userland/apps/src/bin/files.rs` gained a virtual storage root (`STORAGE_ROOT`) above `/mnt/sd`: pressing Up from the SD card root opens it, its list carries one entry labelled `SD Storage`, and Enter on that entry opens `/mnt/sd`. The location bar reads `/` at the virtual root, `SD Storage` at the SD card root, and the relative path below it as before; Up at the virtual root does nothing. The host suite passed 717 of 717 tests with one skip, the release build passed, and image `/tmp/eswatch_files6.img` (2,856,096 bytes, sha256 `9187d98e32fe88778aa8d72fba743023ab2cfa2f3ca4ee5d5532deda9d646c0d`) was flashed at `0x20000` with the hash verified and booted; the operator tested the new storage root and reported `Looks good. pass`. README and reference record DEV-023 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry one hundred of the active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Add the `Internal Storage` entry beside `SD Storage` on the virtual root so the user can navigate the watch's internal filesystem; the active log is now at its 100-entry ceiling and must be archived to `archived_logs/` with a handoff entry before the next log entry is written.

#### Files Modified:

- README.md
- userland/apps/src/bin/files.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---
