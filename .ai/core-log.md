## 1 COMMIT Unreleased 2026-12-12T17:49:00-07:00

#### Coming From:

Archived log `archived_logs/core-log-2026-12-12T1747.tar.gz`, holding entries 1 to 96 from `a366a75` through `f0ca76e`, archived at the operator's instruction with five entries of headroom remaining rather than at the hundred-entry ceiling.

#### Purpose:

Hand off the live project state at the first rollover of this log, so a reader starting here knows what the system does, what it is built from, and what is known to be unfinished.

#### Outcome:

EspressoNode is a `no_std` unikernel in Rust for a Waveshare ESP32-S3-LCD-1.47B, and the work this log recorded leaves it with a terminal stack that is complete end to end. The kernel now has pseudoterminals: `/dev/ptmx` mints a pair per open, `/dev/pts/N` resolves by name, and a line discipline on the slave does erase, kill, line buffering, echo and `ISIG` itself, so a program under one reads finished lines and never sees a backspace. Sessions report their geometry through `TC_WINSIZE`, which answers from what the client reported first, from the panel's own display second, and with zero last, where zero means unknown rather than an assumed 80x24. `isatty` is a request rather than a `termios` probe, and both session consoles and pty pairs answer it. Job control is complete: `^C`, `^\` and `^Z` raise `SIGINT`, `SIGQUIT` and `SIGTSTP`, `SIGCONT` resumes, `SIGWINCH` follows a resize, a `Stopped` process state exists that cannot be reaped and a `wait` status distinguishes a stop from an exit. The userland shell runs on all of it, taking the terminal into raw mode while it edits a line and giving it back before executing, so the panel, the serial console, an SSH session and an interactive `rnsh` session all run the same shell with one echo and working arrows. `rnsh` serves interactive sessions over Reticulum on an attached pair, and SSH reports the size its client asked for and follows a mid-session resize. What the log also records is how much of this was found by running it rather than by reading it: a lock inversion between two spinlocks that would have hung the board, a `cleanup_process_fds` that never notified inodes and so leaked pty slots and never fired FAT32's clean flag, a signal exit that entered a nested trap and reset the board under repeated interrupts, a fast path in the shell that bypassed its own row accounting, and a display window one row short that only showed when a line wrapped. Verification at this point is 553 host tests, an image of 2572000 bytes at 61.32 percent of the 4 MB slot with sha256 `923415c3167d75fbba9db605fe3e8330b679d840df1ce389a0f82209ad14b39f`, and a board reachable at 10.10.0.32 over SSH and over Reticulum at destination `6cddf55309935ac98d74a69f77d9e702`. Two changes to the board's own state were made while testing and are recorded rather than left implicit: SSH password login is disabled and no account existed, so `/etc/authorized_keys` was written from the serial console with the operator's public key, and the `ptytest` probe was added to exercise all of the above. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as the archival handoff the syntax defines: it identifies the archive by filename, summarises the live project state, uses `N/A` for the stages that do not apply to a rollover, and numbers the new log from one.

#### Next Steps:

The terminal work is done, so the useful next question is what the terminal cannot yet do rather than what is missing from it: a full-screen program is the only thing it has never attempted, and trying one would show whether anything else is absent. Alongside that, `ps` lists tasks and so prints `blocked` for a process that is stopped, when the `T` state exists and is correct in `/proc/<pid>/stat`; `ptytest` carries seven modes and a name one letter from a package tool, which the operator has already mistyped once; the pty pool is a fixed four, returned at session end and verified over six consecutive runs but not bounded by construction; history keeps twelve entries against an uncapped `/root/.sh_history`; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; and the shell startup line duplicates that banner. Two items carried from earlier are unverified and should be looked at before anyone acts on them: a note about an SSH reconnect floor, since no reconnect logic could be found in the SSH driver when the size work was done, and the bounds assertion on `PEER_KEY_LEN`, where the buffer is sized for exactly the sixteen-slot array and the loop cannot exceed it, so the gap is robustness rather than a live overflow. The older and genuinely unexplained items remain the espfs corruption from the original entry 59, the `IllegalInstruction` dump from the original entry 76, and an unreproduced watchdog reset after flashing. Two items sit outside this repository and are reported rather than edited because `.ai/core.md` is operator-only: it still names the Arduino Nano ESP32 and the T Watch Ultra, and the README still describes UART0 and a `uart` feature where the kernel uses `jtag-serial`. Finally, the prior log recorded in its entry 96 a correction worth carrying forward: this log has always documented what it does at a hundred entries, and four cycles asserted otherwise without checking, which is the reason a question with a written answer should be looked up before it is written down as open.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 2 COMMIT Unreleased 2026-12-12T17:51:47-07:00

#### Coming From:

Unreleased bff338b

#### Purpose:

Correct the README where it described hardware and numbers this project no longer has, and document the terminal stack that the last several cycles built.

#### Outcome:

The README described a board the project stopped using. It named the ESP32-S3-WROOM-1-N16R8 in the badge, the introduction, the hardware table and the closing verification line, and it described the console as UART0 through a CH343 USB bridge with a note telling a reader to switch `esp-println` from `uart` to `jtag-serial`. The board is a Waveshare ESP32-S3-LCD-1.47B whose console is the ESP32-S3's native USB Serial/JTAG with no bridge fitted, and `kernel/Cargo.toml` selected `jtag-serial` already, so the note was instructing a reader to make a change that had been made long before. The hardware table gained the fitted 172x320 ST7789 with its SPI3 pins, the BLE keyboard as the seat's input, and the header pins U2 actually breaks out, all taken from `BRD-001`, `BRD-002` and `BRD-004` in the reference library rather than from memory. The note now states what is true, including that `esp-println` admits exactly one of `jtag-serial`, `uart` and `auto` and that asserting DTR resets the chip, which is the reason a raw `termios` open behaves differently. Three numbers were wrong and all three were measured before being changed: the userland suite is 220 ELFs and not 210, the image occupies 61.32 percent of the 4 MB factory partition and not 51.69, and the host suite is 553 tests across 11 harnesses and not 255 across seven. The two subsystems the last cycles produced had no documentation at all beyond a device-table row, so they gained one: a new section 3.9 covers sessions and channel delegation, the pseudoterminal pair and its pool, the line discipline including `ISIG` and `MAX_CANON`, the three sources `TC_WINSIZE` answers from, job control and the `Stopped` state, the panel console as `seat0` with its scroll ring and CSI handling, and what has actually been verified on hardware. The device table gained the nodes that were never listed: `ptmx` and `pts` with their seven terminal ioctls, `lcd0`, `sd0`, `rgb0` and `btn0`. The prompts in section 6 were wrong in a way a reader would notice immediately, since they were documented as `EspressoOS:~$` when the shell builds `hostname:cwd$` and prints `esp32s3:~$` or `root@esp32s3:~$`, so they were corrected and the panel and Reticulum sessions were added beside the serial and SSH ones. Two errors were found while checking the work rather than while writing it. A ToC anchor for section 3.2 had been broken since the heading gained `& Protection` and the link did not; a scan of every internal anchor found it, and the scan's first version reported five false positives because it collapsed the double hyphen GitHub produces where an em-dash was removed, which is worth recording as the reason a tool's output was checked rather than trusted. And the historical changelog was left alone deliberately: Phases 26 and 27 record 255 tests across seven harnesses and 210 ELFs at 51.69 percent, which was true when they were written, so those lines keep their numbers and the current figures live in the status section instead, where one edit had to be undone because it had put a present-day count inside a past record. One claim was narrowed rather than shipped as written: an earlier draft said `SIGWINCH` works on the panel, and the panel has no size to change and never raises it, so the sentence now says what was verified and over which transports. The suite is unchanged at 553 of 553 because no code was touched, and no image was built or flashed. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one path in Files Modified, allowed Status values with `N/A` where no build or deployment happened, and the second entry of the new log.

#### Next Steps:

The README now matches the board and the terminal work, so the documentation drift that remains is in places a cycle cannot reach without approval: `.ai/core.md` still names the Arduino Nano ESP32 and the T Watch Ultra and is operator-only, and a comment in `kernel/src/drivers/uart.rs` still attributes the native-USB case to the Nano and the NORA-W106 rather than to the board in hand. The status section carries several claims older than this cycle that were not audited, including the PSRAM carve-up figures, the 128 KB SRAM heap, the syscall table and the filesystem capacities, and a future doc cycle should measure rather than re-read them. Beyond documentation the open items are unchanged: a full-screen program is the only thing the terminal has never attempted; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; history keeps twelve entries against an uncapped file; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified and should be looked at before anyone acts on them.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 3 COMMIT Unreleased 2026-12-12T17:59:09-07:00

#### Coming From:

Unreleased 9586ba0

#### Purpose:

Make shell history recall reach the commands most recently typed instead of the oldest ones, and stop the history file growing without bound.

#### Outcome:

Both halves of the defect were in the same file and each made the other worse. `load_history` read 768 bytes from offset zero, which is harmless while a file is small and wrong the moment it grows: the board's `/root/.sh_history` held 1299 lines and 15781 bytes, so the loader was filling its twelve slots from roughly the first sixty commands ever typed. Pressing the up arrow reached into the project's early days and never into the command before last, which is worse than having no history at all because it looks like it works. The loader now seeks to the end, steps back by a 4096-byte window, and reads from there; a window that begins mid-file begins mid-line, so it skips to the first newline and the first entry loaded is whole. A failed seek falls back to reading from the start rather than losing history entirely. The second half is that nothing ever trimmed the file, which is what allowed it to reach fifteen kilobytes while twelve entries were shown. `record_history` now calls `trim_history_file`, which reads the size, and once it passes 8192 bytes rewrites the file with its last 4096, starting at a line boundary for the same reason the loader does. Checking against a size rather than trimming on every command keeps the read and write amortised: the file doubles and is then halved, so a rewrite happens once per several thousand commands rather than once per keystroke. Four filesystem behaviour claims were verified rather than assumed before relying on them, and one of them was worth the check: `seek` is generic over inodes and `SeekFrom::End` resolves through `inode.size()`, so a seek works on the espfs root where the history file lives, and `SEEK_SET`, `SEEK_CUR` and `SEEK_END` had to be added to libc because only the raw `seek` wrapper existed. Verified on hardware in three places. Over SSH, typing `echo FIRSTAAA` then `echo SECONDBBB` and pressing up once recalled `echo SECONDBBB`, the most recent command. The evidence that this is the defect and not a coincidence is the file itself: its first bytes are `uptime` and `pwm config 0 4 1000 50`, commands from early in the project, while its tail holds what had just been typed, so the old loader was demonstrably reading from the wrong end. The trim then took the file from 15781 bytes to 4103, and recall across a fresh session on the trimmed file returned `exit` and then `echo SECONDBBB` in that order. The serial console was checked separately because it runs the same shell with its own history, and it recalled `echo SERTEST` correctly. Regressions checked rather than assumed: `ptytest`, one-shot `rnsh` and an interactive `rnsh` session all still pass. The suite is 563 of 563 where it was 553, with ten tests for the two rules: the newest command is the first recalled, a long file does not hand back its earliest entries, a window cut mid-line never yields half a command, a small file is read whole, the file stays bounded after two thousand commands, the trim keeps what is recent and drops what is old, the memory after a trim still holds the newest entries, a trim starts on a whole line, the memory holds twelve, and one test asserts that reading the head would have produced a different answer than reading the tail so the fix cannot silently revert. That last test was also run against a model of the old code outside the suite, which recalled `cmd0095` where the new code recalls `cmd1199`. Build PASS with the esp toolchain and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`) linked against esp-13.2.0_20240530, no new warnings; the image is 2572448 bytes, 61.33 percent of the 4 MB slot, sha256 `1654b4b8016e5dde388bf022268653af4bb503665ff5c37d715009bf03384d2b`, flashed at 0x20000 and confirmed by the checks above. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three paths in Files Modified, allowed Status values, and the third entry of the new log.

#### Next Steps:

The history defect is closed, so what remains in that file is the twelve-entry depth: `HISTORY_MAX` is unchanged, which is fine now that the twelve are the right twelve, but a shell with a bounded file could afford to recall more than a dozen and the number is a round one rather than a useful one. Beyond it the open items are unchanged: a full-screen program is the only thing the terminal has never attempted; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified and should be looked at before anyone acts on them. The oldest unexplained items are still the espfs corruption from the original entry 59, the `IllegalInstruction` dump from the original entry 76, and an unreproduced watchdog reset after flashing. Documentation outside this cycle's reach: `.ai/core.md` still names the Arduino Nano ESP32 and the T Watch Ultra, `kernel/src/drivers/uart.rs` attributes the native-USB case to the same retired board in a comment, and the README's status section carries figures older than any cycle in this log that a future documentation pass should measure rather than re-read.

#### Files Modified:

- tools/tests/logic_tests.py
- userland/apps/src/bin/sh.rs
- userland/libc/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 4 COMMIT Unreleased 2026-12-12T20:09:47-07:00

#### Coming From:

Unreleased 33a2091

#### Purpose:

Fix the espfs corruption recorded as unexplained since the original entry 59, which turns out to be the watchdog resetting the board while compaction erases a half of flash.

#### Outcome:

The mechanism is now established and reproduced, and it was the one entry 59 could not find because it looked for data damage rather than for a reset. `compact()` erases an entire half of the log -- 999 sectors, 3.9 MB -- in a loop with no `watchdog::feed()`, while holding a `Mutex<FsState>` that calls `interrupts::disable()` for as long as the guard lives, so no task runs and no periodic feeder gets a turn either. The RTC watchdog is armed at 10 s, confirmed by asking the board rather than reading the source. `format()` erases the same amount and already carried this feed, and its own comment says why: without it the timer reset the board mid-format, the next boot found no superblock, and the node boot-looped. Compaction never got the same treatment, and there was exactly one `feed()` call in the whole module, inside `format`. Reproduced before fixing. Writing 600 KB of random data over the serial console printed `[espfs] compacting half 1 -> 0` and then the board reset with `reset_reason: RTC Watchdog Reset` and no panic text, which is the signature of a watchdog rather than a fault. The fix is three feeds: one per sector in the erase loop, one per file while writing the plan, and one per chunk while copying extents out of the old half. Verified in three parts. First, the same 600 KB write that had reset the board completed. Second, a bounded test on a clean filesystem wrote 2.4 MB, triggered a compaction, and saw zero resets. Third, and this is the one that matters, four files were digested, a further write forced a compaction, and the same four digests came back byte-identical, so compaction both survives and relocates live data correctly -- a count of files readable after the fact would not have shown that. Two things about this cycle belong in the record because both were mine. My first overloaded the filesystem: 14 files of 300 KB is 4.2 MB into a 3.9 MB half, which compaction cannot relocate, so every write triggered a compaction that could never succeed and the board sat thrashing for minutes. That was a bad test, not a kernel defect, and it obscured the result until the operator suggested restoring the backup instead of waiting it out. The board was restored from `backups/esp32s3-flash-2026-12-12T1802-waveshare-pty.bin`, verified by hash before writing, and the fixed kernel flashed over 0x20000 so the restored espfs was untouched; `/etc/authorized_keys` and `/root/.sh_history` were both confirmed present afterwards and SSH was confirmed working. Second, I compared a flash readback against `target/xtensa-esp32s3-none-elf/release/kernel` and got a mismatch, which is wrong because that file carries debuginfo at 18 MB while the flashed image is 2.5 MB; compared against the saved image instead it matched exactly, and that check is how the board is known to be running this build rather than assumed to be. The same mistake was made once in the backup cycle and once here, so it is worth writing down that the artifact to compare is the output of `espflash save-image`, not the cargo binary. A fresh 16 MiB backup was taken from the repaired state, `backups/esp32s3-flash-2026-12-12T2006-waveshare-espfs-fix.bin`, sha256 `0587bda5714501627185f58a29fccf0a81bb5e99c591b18106be0dd4b61858f1`, whose app region matches the built image and whose five NVS records all read back. Build PASS with the esp toolchain and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`) linked against esp-13.2.0_20240530, no new warnings; the image is 2572720 bytes, 61.34 percent of the 4 MB slot. The suite is unchanged at 563 of 563 because the change is three calls in a driver path no host test exercises, and that gap is recorded rather than glossed: the evidence for this fix is the hardware reproduction and the digest comparison, not a unit test. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one path in Files Modified, allowed Status values, and the fourth entry of the new log.

#### Next Steps:

The espfs item leaves the unexplained list, which now holds the `IllegalInstruction` dump from the original entry 76 and an unreproduced watchdog reset after flashing, and that second one deserves a second look now that a watchdog reset has been shown to be reachable from a long flash operation -- the two may be the same shape. A host test for the compaction path would close the gap this cycle leaves: the fix is verified only on hardware, and a test that drives `compact()` through a small geometry on the host would catch a regression without needing 2.4 MB of writes and a board. Also worth reconsidering is that compaction is invoked from inside a mutex that disables interrupts, since feeding the watchdog works around the timeout but does not shorten the window during which nothing else on the machine can run; a full filesystem currently stalls everything for the better part of a minute. Everything else is unchanged: a full-screen program is the only thing the terminal has never attempted; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

- kernel/src/fs/espfs/mod.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 5 COMMIT Unreleased 2026-12-12T20:27:36-07:00

#### Coming From:

Unreleased a13b454

#### Purpose:

Add the first user-facing application that is not a system utility: a clock drawn as a box from the panel's own glyph set.

#### Outcome:

`/bin/clock` prints the current time inside a 24-cell frame built from U+250C, U+2500 and friends, the same characters the panel's welcome banner uses, so it looks deliberate on the glass rather than like ASCII pretending. The width is not a style choice: 24 cells is `GRID_COLS`, exactly one panel row, and a frame any wider would wrap there and break its own border while a narrower one would sit off to the left of an otherwise full-width display. The program prints text and nothing else, which is the decision this cycle was actually about. There is no "draw this string at this cell" ioctl on `lcd0` -- `LCD_IOC_CHARS` exists but calls `char_test`, a hardcoded ruler for diagnosing glyph placement -- and the panel's terminal redraws its grid whenever the session has output, so anything written straight to the display would be wiped by the next prompt. Writing to the display directly would therefore have needed a new API and a screen-ownership mode, and it would have produced an application that only exists when somebody is standing at the board. Printing instead makes the same program work over the serial console, SSH, the panel and an interactive `rnsh` session, which matters because the last several cycles were spent making those four paths equivalent. The cost is stated in the program's own documentation: on a serial terminal the box glyphs render at whatever the emulator does with them, which may not be the panel's font. A board with no RTC and no NTP has neither the time nor the date, so the program reports `no clock set` and uptime rather than printing 00:00:00, which would look like a working clock that happens to be wrong. Three things went wrong before it printed correctly and all three were mine. The first version used `static mut` scratch buffers and hand-rolled padding, which was needless complexity in a first application. The second used `format!`, which does not exist in `no_std`, and the build failed on three call sites. The third replaced it with `{:^22}` centring through `format_args!` and printed `ESPRESSO NODE` flush against the left bar with no padding at all, because the width does not apply that way -- that one is worth recording because it compiled, ran, and produced a visibly wrong result rather than an error. The final version centres by slicing a run of spaces and formats numbers through a small `put_num` that writes digits into a stack buffer, which is deterministic and needs no allocator. The date conversion is Howard Hinnant's civil-from-days, copied deliberately from `/bin/date` rather than reinvented, and that algorithm is already covered by the host suite. Verified on three consoles: the serial console, SSH and `rnsh -- clock` all print the same box, and the frame was confirmed to be exactly 24 cells in all three variants so it cannot wrap on the panel. Not verified on the panel itself, because the panel's shell cannot be driven remotely and there is no way to type into it from here; the output path is the same plain text the banner already uses and the width is right, but that is an argument rather than a sighting. `ptytest` still passes and the suite is 570 of 570 where it was 563, with seven tests for the two pieces written by hand: zero-padding to width including the year, a number longer than its width not being truncated, every row being exactly 24 cells so the frame cannot wrap, content staying centred to within one cell, long content being truncated rather than breaking the border, and the minute and second bounds. The application compacts to 6840 bytes, well inside the 32 KB PSRAM slot, and appears in the `APPS` list in `kernel/build.rs` -- which is required, since a source file alone is not built, a trap the `button` tool fell into once. Build PASS with the esp toolchain and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`) linked against esp-13.2.0_20240530, no new warnings; the image is 2579856 bytes, 61.51 percent of the 4 MB slot, sha256 `cac0652395c50f10537de93fe991f53a22c4f500425e96905e692c63dfec9cb0`, flashed at 0x20000 and confirmed by the three console runs above. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three paths in Files Modified, allowed Status values, and the fifth entry of the new log.

#### Next Steps:

The clock is deliberately the smallest thing that could work, so the next question is whether an application may own the display at all. `lcd0` has no cell-addressed text API and the panel redraws over anything written directly, so a program that wants a full screen needs both a draw call and a mode in which `panelterm` suspends its redraw while someone else owns the glass. That is a real design decision and should be taken explicitly rather than grown around. Two smaller things this cycle leaves: the clock prints once and exits, so a `clock -w` that repainted on a timer would show what a long-running panel application feels like, and that would immediately run into the redraw problem above. Everything else is unchanged: a full-screen program is still the only thing the terminal has never attempted; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

- kernel/build.rs
- tools/tests/logic_tests.py
- userland/apps/src/bin/clock.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 6 COMMIT Unreleased 2026-12-12T20:41:30-07:00

#### Coming From:

Unreleased e79abdb

#### Purpose:

Let a program repaint rows it has already printed, so the clock can refresh once a second in place instead of being a one-shot timestamp.

#### Outcome:

`/bin/clock --watch` repaints the same five-row box every second until interrupted, and the panel gained the one behaviour that makes repainting possible. The mechanism is `cursor_up` on the panel. Its bound was `SPAN`, the row count of the logical line being edited, which resets to one at every newline -- so after a five-line box the escape that a refreshing program emits could never step back into the rows it had written, and the repaint would have appended and scrolled. The rule now allows a step past the line's own rows when the current line is empty, which is exactly the case at the top of a redraw, and keeps refusing it when the line holds text, which is the case a stray escape would arrive in. Only the first such step is conditional, because once it is taken the cursor really is on a committed row and every further step is the same operation. This is not a full-screen mode: the box is seven rows of ordinary scrollback that happen to be rewritten, and printing past it scrolls it away like anything else. Exiting needed no work at all, which is worth recording because it is the part that looked like it would be hard: `^C` already becomes `SIGINT` to the terminal's foreground group on every console, and the program installs no handler, so the kernel ends it. Verified before writing any of it -- `sleep 30` was interrupted on the serial console and returned a prompt in under a second, and `sleep_ms` busy-yields through `uptime_ms`, a syscall, so a looping process traps often enough for the signal to be delivered. The loop itself is draw, `sleep_ms(1000)`, `ESC[7A` and `\r`, repeat. On hardware the serial console showed four cursor-up escapes and five distinct advancing timestamps, and SSH showed the box repainting from `03:41:21` to `03:41:22`. The model tests caught a defect in my own second attempt that the hardware would have shown only as a slowly growing display: `cursor_up` leaves the column at the end of the row, exactly as a terminal does, so the carriage return is not decoration -- without it the first cell of each repaint wraps and adds a row, and the box grows by one row per second. The escape is sent as `ESC[7A\\r` together and there is now a test asserting that omitting the `\\r` makes the repaint accumulate rows, so the trap cannot be reintroduced silently. One test that encoded the old invariant was rewritten rather than deleted: an escape on a blank line used to be refused and is now permitted, so that test now asserts the permission and a new one asserts the protection that still holds, that an escape cannot leave a line containing text. Not verified: the panel itself, because its shell cannot be driven remotely and there is no way to type into it from here. The kernel side is exercised by the model and the same bytes are proven on three other consoles, but seeing the box repaint on the glass is an argument rather than a sighting and the operator has not reported one. The suite is 578 of 578 where it was 570, with eight new tests: a blank line can step into committed rows, a line holding text cannot, one step past the line is allowed and further steps are unconditional, the ring start is never crossed, three seven-row repaints return to the same head, and the same cycle without the carriage return grows. The application compacts to 8452 bytes, well inside the 32 KB slot. Build PASS with the esp toolchain and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`) linked against esp-13.2.0_20240530, no new warnings; the image is 2581536 bytes, 61.55 percent of the 4 MB slot, sha256 `7a025a98cc05a87f63885545246c0fa62317416e75074b2fd1582d3834e6653e`, flashed at 0x20000 and confirmed by the serial and SSH runs above. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three paths in Files Modified, allowed Status values, and the sixth entry of the new log.

#### Next Steps:

The panel has still not been seen repainting, and that is the one thing this cycle leaves open; the next opportunity to load a program there should run `/bin/clock --watch` and confirm the box updates rather than scrolling. Two things follow from the mechanism once it is confirmed. The relaxation is bounded by `SCROLL_ROWS` and by the ring start, but it is a real weakening of the invariant that a stray escape cannot reach scrollback, and a program that emits `ESC[nA` on an empty line with no intention of repainting will now move the cursor; if that ever bites, the tighter rule is to allow the step only for a counted number of rows matching what the program printed, which would need the panel to remember a second span. And a `clock --watch` that repaints every second is the cheapest possible test bed for anything that redraws on a timer, including whether the panel's redraw rate can keep up with a one-second refresh on a display that shares its task with the BLE stack. Everything else is unchanged: a full-screen program is still the only thing the terminal has never attempted; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

- kernel/src/drivers/panelterm.rs
- tools/tests/logic_tests.py
- userland/apps/src/bin/clock.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 7 COMMIT Unreleased 2026-12-12T21:20:32-07:00

#### Coming From:

Unreleased a9eaacb

#### Purpose:

Make the panel's clock refresh usefully and let it be interrupted, which turned out to need four separate things rather than one.

#### Outcome:

Four faults, none of them where the symptom pointed. Reported first as the panel being slow to refresh and Ctrl+C not working, and the second turned out not to be a signal problem at all: `hid_to_ascii` had no control-modifier handling, only shift, so Ctrl+C from the keyboard arrived as a plain `c` and the kernel never saw `0x03`. The signal path had been correct since the job-control cycles. Letters now map through the modifier to the ASCII control block, Ctrl taking precedence over Shift because a control code has no case, which is the same shape as the arrow keys that were missing from this function once before: the decoder is a table and an unlisted case is silence rather than an error. A counter, `hid_keys_control`, was added so the two failures stay distinguishable -- a keystroke that never arrives and one that arrives and is dropped look identical from the outside, and the number says which. On the board it read 1 after a single Ctrl press, so the decode path is live and confirmed. The slowness was two independent costs. The first was a false premise: the panel ran at 8 MHz because it was believed to share its bus with the SD card, and on the board this project actually uses it does not. The card is SPI2 on GPIO 14, 15, 16 and 21; the panel is SPI3 on GPIO 40, 45 and 42, with separate drivers and separate locks and no shared pin. That was true of the ASX00061 carrier the SD driver was written for, and the module header and a comment in the mount path still said so, which is why the caution outlived the hardware. Measured with `time lcd fill`, which pushes 110,080 bytes: 140 ms at 8 MHz, 50 ms at 40, 39 ms at 80. Past 40 the transfer overhead dominates the wire time and the ST7789 write cycle is specified to about 62.5 MHz, so 40 is the default and 80 would have been both slower to gain and outside the part's rating. The second cost was mine: each `println!` is one `write` syscall and the panel redraws when new output appears, so a seven-line box caused about seven redraws per frame. A redraw measured 144 ms at the old clock, so seven of those is the second the operator saw. The clock now assembles the whole frame in a stack buffer and emits it in one write, and `panel_redraw_ms` reports 35. A third fault was found while looking: `redraw()` held four interrupt-disabling spinlocks across the entire thirty-row draw, and since `Mutex::lock` calls `interrupts::disable` the timer tick was stopped for the length of a full screen push -- nothing was preempted, the shell task never ran, and a keystroke whose delivery needs the shell could not have been processed even after the decode was fixed. It now copies one row out under the locks and releases them before touching the bus. Row skipping was added at the same time, so a frame whose rows have not changed pushes nothing at all: `panel_rows_drawn` and `panel_rows_skipped` are the readout, and at boot 18 of 60 rows were skipped. `lcd spi` was added to report the rate and `lcd spi <hz>` to change it, because the panel has no read line (DEV-001) and a clock too fast for the wiring shows up as garbled pixels rather than as an error, so the rate has to be steppable without a reflash. The operator confirmed the screen looks correct at 40 MHz, which is the only evidence there can be for that. Not verified: none of the panel-side behaviour was observed by the harness, since the panel's shell cannot be driven remotely; the clock on that console, the Ctrl+C interrupt there, and the visual result all rest on the operator's report, which is what the last line of Status records. The suite is 586 of 586 where it was 578, with eight tests for the modifier: Ctrl+C is 0x03, Ctrl+Z is 0x1A, the right-hand Ctrl counts the same, Shift still produces capitals when Ctrl is absent, Ctrl wins over Shift, every letter in the block is reachable, and no control code lands in the printable range. Build PASS with the esp toolchain and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`) linked against esp-13.2.0_20240530, no new warnings; the image is 2584960 bytes, 61.63 percent of the 4 MB slot, sha256 `566935b85dea2c6e85de4cf8ccfaaeb7c554a66cedf967c07ac4bbf1eda4a634`, flashed at 0x20000 and confirmed by the counters above and by the operator on the glass.

#### Next Steps:

The panel is now fast enough to be worth watching, and the next question is whether a repaint can be made cheaper still by having the panel skip the ring scan as well as the row push, since `panel_redraw_ms` at 35 still includes thirty row comparisons and four lock acquisitions per row. The larger item this cycle exposes is the assumption that only one application will ever draw at a time: row skipping uses a shadow of the whole visible grid, so a second writer to the same session would make the shadow describe the wrong thing and rows would stop updating until they changed back. Nothing does that today because there is one shell per console, but it is the kind of invariant worth writing down before something relies on it. Otherwise unchanged: a full-screen program is still the only thing the terminal has never attempted; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/sd.rs
- kernel/src/drivers/st7789.rs
- tools/tests/logic_tests.py
- userland/apps/src/bin/clock.rs
- userland/apps/src/bin/lcd.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 8 COMMIT Unreleased 2026-12-12T21:27:28-07:00

#### Coming From:

Unreleased e6881be

#### Purpose:

Make the panel redraw only the row that changed when the clock refreshes, instead of every row on the screen.

#### Outcome:

Row skipping had already been built in the previous cycle and it worked -- 704 rows drawn against 886 skipped at the time of measurement -- but the clock was defeating it, and the reason is worth recording because it is a shape that will recur. The program moved the cursor with one write and then painted the box with another, and the panel redraws whenever new output arrives. So each second produced two redraws, and the first of them showed the screen shifted by seven rows: moving the cursor up pulls those rows out of the scroll ring and back into the line being written, so the visible window genuinely changes content. Twenty-nine rows looked different and were repainted, then the second redraw repainted them back. The fix is not to make the redraw smarter but to stop asking for two. The escape is now written into the same buffer as the frame, so the reposition and the repaint arrive as one write and produce one redraw, and the row comparison then sees what actually changed. A model of the panel confirms the result: painting the box, then sending `ESC[7A\\r` and the box again as one stream, leaves the head unchanged and leaves exactly one row different -- the clock line -- where the same steps sent separately move the view and differ on many rows. Both cases are pinned as tests, the second so the fix cannot be undone by someone helpfully splitting the writes again. The remaining question was whether to go further and repaint cells rather than rows. Measured rather than guessed: one text row pushes 3,440 bytes, which at 40 MHz is 688 microseconds, and repainting six cells instead of twenty-four inside that row would save 516 microseconds. That is half a millisecond out of a thousand, and it would cost a new ioctl for cell-addressed output plus a second way for text to reach the panel, so rows are the right granularity and the arithmetic is recorded to save anyone re-deriving it. Verified on the serial console that the combined write still repaints in place and that `^C` still ends it; not verified on the panel itself, since its shell cannot be driven from here, so what the operator saw before -- every row updating each second -- is what the board showed and what the model says is now one row. `ptytest` still passes and the suite is 588 of 588 where it was 586, with two tests for the write structure. Build PASS with the esp toolchain and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`) linked against esp-13.2.0_20240530, no new warnings; the image is 2583376 bytes, 61.59 percent of the 4 MB slot, sha256 `f376d324522afcaaf2baebef1cfe24d23dedc5d3e2c1bfc237e631bddccda7bc`, flashed at 0x20000.

#### Next Steps:

The panel should now push one row per second rather than thirty, which `panel_rows_drawn` against `panel_rows_skipped` will show if the operator reads `ble panel` while the clock runs; that readout is the confirmation this cycle could not make itself. The general lesson worth carrying into any application that refreshes: every `write` is a redraw trigger, so output that belongs to one logical update has to arrive in one call, and a program that paints in several pieces will be slow on this console no matter how efficiently the panel draws. Two things remain adjacent: the row comparison still scans all thirty rows and takes four locks per row, so a future refinement could compare fingerprints of whole rows before locking, and the shadow assumes a single writer per console, which is true today because there is one shell per console but is not enforced anywhere. Everything else is unchanged: a full-screen program is still the only thing the terminal has never attempted; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

- tools/tests/logic_tests.py
- userland/apps/src/bin/clock.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 9 COMMIT Unreleased 2026-12-12T22:12:45-07:00

#### Coming From:

Unreleased 884ca61

#### Purpose:

Record the operator's acceptance of the panel behaviour that entry 8 could not confirm, and close the row-skipping question it left open.

#### Outcome:

Entry 8 is superseded in one respect only: it recorded `User Test: NOT RUN` because the panel's shell cannot be driven from this side, and the operator has since reported that the result is accepted. Nothing else in that entry is affected and no code was touched, so this entry carries the acceptance and leaves the rest of the record as written. The substance is that the previous cycle's claim holds on the hardware -- a `clock --watch` frame now updates one row per second rather than all thirty, which is what the combined single-write change was for. The mechanism it depended on is worth restating because it is the reusable part: every `write` to a console is a redraw trigger, so output belonging to one logical update has to arrive in one call, or the panel performs an intermediate redraw that shows the screen shifted and repaints rows that are about to be repainted again. The row counters, `panel_rows_drawn` and `panel_rows_skipped`, remain the way to check this on any future application without watching the glass. Build and Deployment are `N/A` here rather than repeated from the superseded entry, because no build or flash happened in this cycle; restating them would claim an action that did not occur. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since only project-control metadata changed, and allowed Status values with `N/A` where a stage did not apply.

#### Next Steps:

With the clock accepted, the panel is at a state worth consolidating rather than extending: text refreshes one row at a time, the clock runs at 40 MHz, `^C` interrupts, and `lcd spi` can step the rate without a reflash. The next substantial item is unchanged and is the only thing the terminal has never attempted -- a full-screen program, which the row-skipping shadow would support if the single-writer assumption it rests on were made explicit. Alongside that: `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 10 COMMIT Unreleased 2026-12-12T22:20:14-07:00

#### Coming From:

Unreleased cbbe6a9

#### Purpose:

Remove the row-skipping shadow from the panel, because it did not render correctly, and raise the SPI transfer chunk that was costing more than the wire time.

#### Outcome:

The shadow that made partial redraws possible is gone. It was built two cycles ago, it measured correctly -- 704 rows drawn against 886 skipped -- and the operator reported after using it that the clock still did not update correctly, with the fair observation that the panel may simply not tolerate it. Rather than keep a cache whose correctness on this glass is unproven, every redraw now repaints all thirty rows. The justification is arithmetic: one full redraw is 20 ms of wire time at 40 MHz and a refresher that draws once a second spends two percent of its time on it, so the saving was never worth an unverifiable cache. The two counters that existed to prove the skip worked went with it instead of being left reading zero. What was kept is the per-row lock release, which is unrelated and load-bearing: `Mutex::lock` disables interrupts until the guard drops, so holding four of them across a whole-screen push stops the timer tick and starves every other task, which is what made `^C` undeliverable before that was fixed. The redraw timing counter also stays, since it is the only way to say whether a redraw is fast enough. Measuring it turned up something worth fixing: a redraw reported 200 ms where the wire time for 103 KB at 40 MHz is 21 ms. Comparing that against `lcd fill`, which moved 110 KB in 50 ms and so achieved 17.6 Mbps of the 40 the bus is set to, showed the loss was per-transfer overhead rather than clock. `push` chunked at 64 bytes, so a text row -- ten pixel rows of 172 pixels at two bytes each -- cost six transfers per pixel row and sixty per text row. The chunk is now 512 bytes, which fits an entire pixel row in one call, and the measured redraw fell from 200 ms to 129 ms. That is still above the wire time and the remainder is not isolated; it is recorded as an open number rather than explained, because guessing at it would be worth less than measuring it later. No regression was masked: the panel renders its banner and prompt correctly after the change, which was confirmed by reading the screen dump, and the suite is unchanged at 588 of 588 because the change is a driver constant and a removal, neither of which the host tests reach. Build PASS with the esp toolchain and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`) linked against esp-13.2.0_20240530, no new warnings; the image is 2580912 bytes, 61.53 percent of the 4 MB slot, sha256 `66120abdc9d49c3251830cd4619f818821f7abc55bb0c70212f54fdc62f9c025`, flashed at 0x20000. The operator has not yet reported on this build, so `User Test` is `NOT RUN`.

#### Next Steps:

A full-screen application is the next thing and the reason the skip was removed rather than repaired: nothing else in the terminal has ever attempted one, and it is the honest test of whether the display path is finished. It needs two things the kernel does not have. First, a way for a program to address the panel by cell rather than by scrolling text, since `lcd0` can fill and draw a fixed character ruler but nothing else. Second, a decision about ownership, because `panelterm` redraws its grid whenever the session produces output and would paint over a program that drew directly -- the row-skipping shadow assumed one writer and the same question is now unavoidable. Worth measuring first: 129 ms for a full repaint is the floor a full-screen application would start from, and the unexplained gap between that and the 21 ms of wire time is probably the first thing to close, since a screen that repaints in eight frames a second justifies more than one that takes most of a second. Everything else is unchanged: `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/st7789.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 11 COMMIT Unreleased 2026-12-12T22:26:00-07:00

#### Coming From:

Unreleased 6955d3f

#### Purpose:

Hand the project to the next agent at a clean boundary, with the state of the terminal work and the decision that is waiting on the operator written down.

#### Outcome:

The work since the log was rolled over has all been terminal work, and it is finished enough to stop describing and start using. There is now a pseudoterminal stack with a kernel line discipline, geometry from three sources, `isatty`, and job control including `^C`, `^Z`, `SIGCONT` and `SIGWINCH`; the userland shell runs under all of it on the panel, the serial console, SSH and an interactive `rnsh` session over Reticulum; and the panel console has working arrows, history, scrollback, wrapping, cursor-up and a real `Ctrl` modifier that was simply absent from the HID table until the clock would not stop. The first user-facing application, `/bin/clock`, prints a box drawn from the panel's own glyph set and can refresh in place. Two things this log records as found by running rather than by reading are worth an incoming agent knowing: a `cleanup_process_fds` that never called `on_close` was leaking pty slots and had never fired FAT32's clean flag either, and espfs compaction erased a whole half of flash without feeding the watchdog, which was the unexplained corruption carried since the original entry 59. Both are fixed. What is not fixed and is the next substantial piece: no application can own the display. `lcd0` has no cell-addressed draw call, and `panelterm` repaints its grid whenever the session produces output, so anything drawn directly is painted over on the next prompt. The row-skipping shadow that briefly made partial redraws possible was removed in the last cycle because the operator reported the clock still rendering incorrectly; it measured correctly and the removal was the right call anyway, since a full redraw is 20 ms of wire time at the clock the panel now runs and the cache was unverifiable on that glass. A full repaint currently measures 129 ms, which is above the 21 ms of wire time for the same bytes and the remainder is not isolated -- that gap is the first thing to close if a screen is going to repaint more than a few times a second. Board state: the node answers at 10.10.0.32, SSH is key-only with `/etc/authorized_keys` holding this machine's public key, and Reticulum destination `6cddf55309935ac98d74a69f77d9e702` serves both one-shot commands and interactive sessions. A fresh 16 MiB backup of the repaired state is at `backups/esp32s3-flash-2026-12-12T2221-waveshare-noskip.bin`, sha256 `17a09d0d758c8504ebdf6926ef2fdec5f302cf0af3355bd9afe87b929f42523a`, whose app region matches the built image and whose five NVS records all read back. The suite is 588 of 588, the image is 2580912 bytes at 61.53 percent of the 4 MB slot with sha256 `66120abdc9d49c3251830cd4619f818821f7abc55bb0c70212f54fdc62f9c025`, and that build was flashed and running when this entry was written, with no operator report on it yet -- the last acceptance on the glass was for the clock's row behaviour two cycles earlier. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since this cycle changed no engineering file, and allowed Status values with `N/A` where a stage did not apply.

#### Next Steps:

The pending decision is the operator's and it is this: an application that owns the panel needs both a cell-addressed draw call and an answer to what happens when `panelterm` wants to draw too. Three shapes were put to the operator and none has been chosen. A takeover mode, where `lcd takeover` stops the terminal drawing and `lcd release` repaints, is the smallest thing that makes a full-screen application possible and the recommendation. Window regions, where the panel reserves rows for an owner and the terminal keeps the rest, avoid stale-screen risk at the cost of shrinking the terminal. A real framebuffer device would replace the ST7789 primitives rather than extend them and is the largest of the three. The suggested first application is a big-digit clock, because it exercises takeover, drawing and input with a result anyone can judge at a glance, but that is also unconfirmed. Independent of that decision, the 129 ms redraw against 21 ms of wire time is worth closing before anything repaints quickly, and the obvious next measurement is how much of the remainder is the glyph scan -- `glyph_cp` is called 7,200 times per redraw on mostly box-drawing cells, and each of those walks a 43-entry table. Alongside all of it: `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log and a documentation pass should measure rather than re-read them; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified and should be looked at before anyone acts on them.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 12 COMMIT Unreleased 2026-12-13T08:23:24-07:00

#### Coming From:

Unreleased b6d4c74

#### Purpose:

Make the kernel's GPIO character device refuse the commands it cannot understand instead of reporting them as applied, so a userland `gpio` failure names its own cause rather than surfacing as a generic one.

#### Outcome:

`/dev/gpio` answered success to every command it did not understand, because `GpioDevice::write` fell through to `Ok(buf.len())` after its match found nothing, and the userland `gpio` app treated any positive byte count as success. The visible consequence was that `gpio mode xx out` printed "pin xx configured as out" and changed nothing, so a pin left in input mode looked configured and the next `gpio write` was refused with the generic "gpio: write command failed", which named neither the cause nor the remedy. The operator hit exactly that while toggling GPIO 7, 8, 9 and 10, where the first three worked and pin 10 did not; the pin itself was never at fault, and pin 10 was measured working on hardware before any code was changed. The handler in `kernel/src/drivers/gpio.rs` now returns `InvalidArgument` for anything it cannot parse or match, covering an unknown verb, a missing or non-numeric or out-of-range pin, a direction other than in/out, and a level other than 0/1, and `mode` no longer treats an unrecognized word as input. The app in `userland/apps/src/bin/gpio.rs` now ranges-checks the pin and validates the direction and the level itself, and decodes the kernel's errno into the actual reason: -13 becomes "pin N is not an output -- run 'gpio mode N out' first" and -22 becomes a rejected-command message, so the failure that started this cycle now names its own remedy. Fifteen host tests were added in `tools/tests/logic_tests.py` as a faithful Python port of the parser, and the suite is 603 of 603 against 588 before. Build PASS with the esp toolchain's cargo and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`), with no new warnings from either changed file; the two build failures along the way were environment rather than code, first the pruned `rust-src` inside the esp toolchain and then the xtensa gcc linker absent from PATH, which are the conditions TOL-002 and TOL-006 already record. The image is 2582384 bytes at 61.57 percent of the 4 MB slot with sha256 `2085aef37f1e0aa4f643af17a25217e489fb96fc930f3ef8fa3c946eb30154cd`, flashed at 0x20000 with esptool 5.4.0, and a read-back of that region matched the saved image byte for byte, so the board is known to be running this build. A 16 MiB backup of the prior state was taken first, `backups/esp32s3-flash-2026-12-13T0819-gpioparse.bin` at sha256 `630fa8d40dfbbefd091eccd4953b1292d907627f9e766076f35f6a7e657e6a2d`, and writing the app slot left the espfs root at 0x820000 untouched. Verified on hardware over SSH after the fresh boot: the four rejection paths each report their own cause, pin 10 left in input mode prints the not-an-output remedy instead of a generic failure, and all four of GPIO 7, 8, 9 and 10 configure, drive high, read back as 1 and settle at `out_lo=0x00200780`. The operator has not yet tested this build, so User Test is NOT RUN. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twelve of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three eligible paths, and allowed Status values.

#### Next Steps:

The parser defect is closed, so what this cycle leaves is the adjacent finding it did not fix: the userland shell recognizes `for ... done` only when the loop is the whole command line, so `gpio mode 10 in; for p in 7 8 9 10; do ...; done` fails with `Error executing: /bin/for` while the same loop on its own line runs, which is a shell parser limitation rather than a `gpio` one and should be taken as its own cycle; the board shell also rejects a long pasted line outright with `-c command too long`, and that bound is unmeasured. Nothing else in the `gpio` path is known to be wrong, and the standing items are unchanged: no application can own the display, since `lcd0` has no cell-addressed draw call and `panelterm` repaints over anything drawn directly, and the operator's choice among takeover mode, window regions and a real framebuffer remains the gate for that work; a full repaint measures 129 ms against 21 ms of wire time with the remainder unisolated; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified and should be looked at before anyone acts on them.

#### Files Modified:

- kernel/src/drivers/gpio.rs
- tools/tests/logic_tests.py
- userland/apps/src/bin/gpio.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 13 COMMIT Unreleased 2026-12-13T08:25:41-07:00

#### Coming From:

Unreleased 1a8998a

#### Purpose:

Record the operator's acceptance of the GPIO parser behaviour that entry 12 could not confirm for itself.

#### Outcome:

Entry 12 is superseded in one respect only: it recorded `User Test: NOT RUN` because the functional evidence it had was the agent's own SSH session against the flashed build, and by this project's own rule a checksum comparison or a device-side diagnostic is not user acceptance. The operator has since tested the build and reported that it passed. Nothing else in that entry is affected and no code was touched, so this entry carries the acceptance and leaves the rest of the record as written. The substance is that the refusal path introduced in entry 12 behaves correctly on hardware as the operator exercised it, which closes the cycle that began with pin 10 appearing to fail while pins 7, 8 and 9 worked. Build and Deployment are `N/A` here rather than repeated from the superseded entry, because no build or flash happened in this cycle; restating them would claim an action that did not occur. The board is running the entry 12 image, 2582384 bytes at 61.57 percent of the 4 MB slot with sha256 `2085aef37f1e0aa4f643af17a25217e489fb96fc930f3ef8fa3c946eb30154cd`, and that is unchanged by this cycle. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirteen of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values with `N/A` where a stage did not apply.

#### Next Steps:

With the GPIO parser cycle closed, the adjacent finding it recorded is still open and is the natural next piece: the userland shell recognizes `for ... done` only when the loop occupies the whole command line, so a loop chained after other `;`-separated commands fails with `Error executing: /bin/for`, and the board shell also rejects a long pasted line with `-c command too long` at a bound nothing has measured. Independent of that, the display decision remains the operator's and is the gate for the next substantial work, since no application can own the panel while `lcd0` has no cell-addressed draw call and `panelterm` repaints over anything drawn directly; the three shapes put to the operator, takeover mode, window regions and a real framebuffer device, remain unchosen. Everything else is unchanged: a full repaint measures 129 ms against 21 ms of wire time with the remainder unisolated; `ps` lists tasks and so reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified and should be looked at before anyone acts on them.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 14 COMMIT Unreleased 2026-12-13T08:34:46-07:00

#### Coming From:

Unreleased 77092a8

#### Purpose:

Let one command drive several GPIO pins so they switch together, because driving four relays with four `gpio write` invocations made the contacts click in sequence instead of simultaneously.

#### Outcome:

The operator reported that four relay contacts on GPIO 7, 8, 9 and 10 clicked in sequence rather than together, whether the four commands were typed or looped, and the cause was measured rather than assumed: one `gpio` invocation takes 14 ms on this board and most of that is the process itself, so four invocations spread the contacts across roughly 56 ms, which at relay pull-in times of a few milliseconds is plainly audible as four events. The kernel device had no way to move more than one pin per command, and `/dev/gpio` now takes a pin selector wherever it took a single pin: one pin (`7`), an inclusive range (`7-10`), or a comma-separated list of both (`7,9-10`). A selector naming several pins takes a matching run of `0` and `1` characters instead of a single level, so `gpio write 7-10 1001` drives 7 and 10 high while 8 and 9 go low, which is the mixed middle step the two-wire relay sequence needs and the one form a single level word could never express. The switch itself is one masked register write per direction through `GPIO_OUT_W1TS` and `GPIO_OUT_W1TC`, which are write-1-to-set and write-1-to-clear masks and therefore touch only the named bits; that is why a read-modify-write of `GPIO_OUT_REG` was rejected, since the SD select on GPIO 21 and the panel's control pins share that register and other drivers write them concurrently. Pins going the same way change in a single write, and a mixed pattern costs one set write and one clear write issued back to back, which is a few instructions apart and far below a relay's pull-in time. The same selector also applies to `mode`, so `gpio mode 7-10 out` configures all four in one command, and to `toggle`, which reads the latch once and issues the whole flip as one masked write. Every pin in a selector is checked as an output before any register is written, so a range that contains a pin left in input mode is refused wholesale rather than moving the pins it can, and the app names the whole selector in the remedy. The single-pin form is unchanged and still works. Sixteen host tests were added, taking the suite to 619 of 619 from 603, covering selector parsing, range and list forms, overrun past GPIO 48, inverted ranges, empty components, pattern length and character checks, the three relay steps, and the refusal of a range holding an input-mode pin. Build PASS with the esp toolchain's cargo and the `~/esp-rust/esp-os` rustc 1.97.0-nightly (`8ea53bcd7`) and no new warnings; the image is 2585536 bytes at 61.64 percent of the 4 MB slot with sha256 `e4615a4735d7c728d3e4b536b5f2b53043ed476a1eb3d6fc7de838f16a65ae53`, flashed at 0x20000 with esptool 5.4.0, and a read-back of that region matched the saved image byte for byte. Verified on hardware after the fresh boot: `gpio mode 7-10 out` set the output mask to `0x00200780` in one command; `gpio write 7-10 1001` read back as 7 high, 8 low, 9 low and 10 high; `gpio toggle 7-10` flipped all four at once; the sequence 0000 then 1001 then 1111 each held its pattern; a four-pin write timed at 12 ms as one command against four invocations at 14 ms each; `gpio write 10 1` and `gpio write 10 high` still behave as before; a malformed pattern and a malformed selector are both refused with their own message; and with pin 9 left in input mode, `gpio write 7-10 1111` was refused and pins 7, 8 and 10 were confirmed still low, so no partial move occurs. The one thing not verified here is the simultaneity itself, because this bench has no logic analyzer and the evidence available to the agent is register state rather than the ear: the contacts were left configured as outputs and driven low. User Test is NOT RUN for that reason, and the operator has not yet reported the result of this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: fourteen of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three eligible paths, and allowed Status values.

#### Next Steps:

The masked write is the mechanism the operator asked for, so the next step is the operator's own: confirming by ear that the four contacts now move together, since that is the acceptance this cycle could not make itself and the only evidence that distinguishes one register write from four. With the kernel side in place, the replacement for the two-wire relay script is the operator's to write, which is the boundary they set by taking the kernel change only; the sequence it needs is now three commands, `gpio write 7-10 0000`, then after the settle `gpio write 7-10 1001`, then after the boot wait `gpio write 7-10 1111`, each of which carries its whole four-bit state in one write. Two things worth knowing before that script exists are recorded rather than solved: a `gpio` invocation still costs about 12 to 14 ms because process start dominates, so if the script needs sub-millisecond gaps between steps it will need either a verb that takes a delay or a single process issuing all three, and the board's shell rejects a long pasted line with `-c command too long` at a bound nothing has measured, which limits how much of a sequence can be sent as one line. Everything else is unchanged: the userland shell recognizes `for ... done` only when the loop is the whole command line; no application can own the display, since `lcd0` has no cell-addressed draw call and `panelterm` repaints over anything drawn directly, and the operator's choice among takeover mode, window regions and a real framebuffer remains the gate for that work; a full repaint measures 129 ms against 21 ms of wire time; `ps` reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

- kernel/src/drivers/gpio.rs
- tools/tests/logic_tests.py
- userland/apps/src/bin/gpio.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 15 COMMIT Unreleased 2026-12-13T08:47:25-07:00

#### Coming From:

Unreleased d5336c1

#### Purpose:

Record the operator's acceptance of the masked GPIO write that entry 14 could not confirm by ear, and record how a multi-step sequence is chained through `rnsh`, which was established while answering the question that acceptance prompted.

#### Outcome:

Entry 14 is superseded in one respect only: it recorded `User Test: NOT RUN` because the agent had register state and no logic analyzer, and simultaneity is an audible property this bench could not measure. The operator has since driven the four relay contacts with this build and reported that they move together, so the masked write does what it was added for and the cycle that began with four clicks in sequence is closed. Nothing else in that entry is affected and no code was touched. The second result is a documented behaviour rather than a change, and it is recorded here because it is the shape the replacement relay script will take. A chained line reaches the board's shell intact: `rnsh` joins the argv elements of its `ExecuteCommand` with spaces (`parse_exec` in `kernel/src/drivers/rns/rnsh.rs`) and `command_task` hands the result to `run_userland_exec`, which is `sh -c` with that line, so `;`, `&&`, redirection and grouping are the shell's own and behave as they do on any console. What that requires of the caller is the thing worth writing down: the whole sequence must be quoted, because an unquoted `;` is consumed by the local shell before `rnsh` ever sees it, which runs only the first command remotely and then tries to run the rest on the host, failing with a message about the host rather than the board and giving no sign that the chain was truncated. Timing inside the line comes from `usleep`, which takes microseconds and rounds to milliseconds, while `sleep` parses a `usize` and is whole seconds only. Verified on the board: the three-step sequence `gpio write 7-10 0000`, `usleep 1000000`, `gpio write 7-10 1001`, `usleep 2000000` and `gpio write 7-10 1111` sent as one line executed in order with both delays honoured and ended with all four pins reading 1; `&&` chaining was separately confirmed with `echo A && gpio write 7-10 1001 && echo B`; and the unquoted form was shown to split locally and run `usleep` on the host. The chaining path was verified over SSH rather than over radio, because the agent's own `rnsh` client stalled in path discovery for about ninety seconds and was cancelled rather than left blocking; both transports reach the same shell, and the operator's own single-command `rnsh` run is what establishes the radio path itself, but the quoted chain has not been exercised over `rnsh` by this agent. A 16 MiB backup of the accepted state was taken at `backups/esp32s3-flash-2026-12-13T0845-gpiomask.bin`, sha256 `076c9b6f38857514ca0a05ee3510109c88c30689912f7249c43633dd04f57c71`, whose 2585536-byte app region hashes to `e4615a4735d7c728d3e4b536b5f2b53043ed476a1eb3d6fc7de838f16a65ae53` and therefore matches the image flashed in entry 14 exactly, and whose NVS sectors read `EWC1`, `ESHK`, `ERNS`, `ERAL` and `ERPK` with the sixth erased, which agrees with FLS-003. Pins were left configured as outputs and driven low. Build and Deployment are `N/A` because no build or flash occurred in this cycle. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: fifteen of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values with `N/A` where a stage did not apply.

#### Next Steps:

The relay capability is complete and accepted, so what remains is the operator's own script, which is the boundary they set by taking the kernel change only; the sequence it needs is three `gpio write` commands carrying whole four-bit states, spaced with `usleep` and quoted as one argument if it is sent through `rnsh`. Two limits are worth knowing before it is written rather than after: a `gpio` invocation still costs about 12 to 14 ms because process start dominates, so a gap below that between steps cannot be had from separate commands, and the board's shell rejects a long pasted line with `-c command too long` at a bound nothing has measured, which caps how much of a sequence fits in one line. The unexercised combination is the quoted chain delivered over `rnsh`, which the next use of the script will settle on its own. Everything else is unchanged: the userland shell recognizes `for ... done` only when the loop is the whole command line; no application can own the display, since `lcd0` has no cell-addressed draw call and `panelterm` repaints over anything drawn directly, and the operator's choice among takeover mode, window regions and a real framebuffer remains the gate for that work; a full repaint measures 129 ms against 21 ms of wire time with the remainder unisolated; `ps` reports `blocked` for a stopped process whose state is correct in procfs; `ptytest` carries seven modes and a name one letter from a package tool; the pty pool is a fixed four; the panel banner still prints `ready` and `ble  wifi  ssh` as literal text nothing computes; the README's status section carries figures older than any cycle in this log; `rgb.rs:267` waits on RMT without a bound; and the SSH reconnect note and the `PEER_KEY_LEN` assertion remain unverified.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 16 COMMIT Unreleased 2026-12-13T09:28:52-07:00

#### Coming From:

Unreleased 415dbaa

#### Purpose:

Open the EspressoWatch project by seeding its repository from EspressoNode with full history and recording the hardware differences that govern the port, so the watch work starts from a stated position rather than from an assumption that this board behaves like the last one.

#### Outcome:

EspressoNode is closed and offline by the operator's instruction and was not modified; the watch work continues from it at `415dbaa`. The new repository at `/run/media/vash/GIT/EspressoWatch` is a clone of EspressoNode carrying 337 commits and this log's fifteen settled entries as inherited history, with `origin` repointed to `https://github.com/aquasock/EspressoWatch.git`, which exists on GitHub and is currently empty, and with `upstream` still naming the original EspressoOS for attribution. The operator chose to carry the history rather than start fresh and to carry the board-independent reference records across while replacing the board ones, so `core-reference.md` still holds the node's BRD, SOC, FLS and DEV records and those are now wrong for this hardware rather than merely stale. Nothing was built, flashed or pushed in this cycle. The target is a LilyGo T-Watch Ultra, identified on this bench rather than assumed: `/dev/ttyACM1` is the Espressif USB JTAG serial debug unit at `303a:1001` with MAC `80:45:6B:46:DF:54`, and `/dev/ttyACM0` belongs to a separate TinyTang CDC device, so the watch is `ttyACM1` and confusing the two would write a watch image to the wrong board. Four differences from the Waveshare board decide the shape of the port and none has been verified yet. The PSRAM is quad rather than octal, and `kernel/Cargo.toml` selects `octal-psram`, which Escapement's record describes as a setting that either boots or produces a dead board with no explanation; there are no octal assumptions in `kernel/src/mm`, but whether the PSRAM exec region maps as SOC-002 describes under quad is unknown. The display is a four-lane QSPI CO5300 AMOLED rather than a single-lane SPI ST7789, and Escapement's port notes record that ESP-IDF 5.3's `esp_lcd` has no quad mode at all and that its own port drives the SPI master directly, so whether esp-hal 0.23.1 offers a usable four-lane mode is the open question that decides whether the display stage is a driver or a rewrite. The display cannot be brought up by software alone the way the node's backlight could: panel power comes from the AXP2101 PMU at I2C `0x34` raising ALDO2 and from the XL9555 expander at I2C `0x20` driving P07, so the chain to first pixels is I2C, then PMU, then expander, then panel. And the flash layout differs entirely, with the watch's own table using `ota_0` at `0x10000` and littlefs at `0x620000` against the node's factory slot at `0x20000` and espfs at `0x820000`, so this project defines its own table and writing it discards whatever the watch's storage partition holds. Recovery is covered: a full 16 MiB backup exists at `~/twatch-backup/pre-chan-2026-12-06.bin`, 16777216 bytes, sha256 `9a8e5fc659f19785e6bbf6b3f4969f8332d33ccb57d44bdc6187e95de32e5bbe`, and the watch's own `scripts/watch-backup.sh` records why that matters, having once needed the factory image because damage was in a partition rather than in the kernel. One convenience worth recording: `.ai/core.md` line 83 and line 85 already name the T Watch Ultra, so this file was written for the watch and drifted to the Nano rather than the reverse; the operator is making the four identity edits themselves, covering the title, line 7's board sentence, line 35's repository URL and line 89's data-gathering sentence, and the file was not touched by this cycle. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: sixteen of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values with `N/A` where a stage did not apply.

#### Next Steps:

The next work is the two open hardware questions before any port code, because both would change the plan rather than merely slow it: whether esp-hal 0.23.1 can drive the CO5300 over four data lanes, which decides whether the display stage is a driver behind the existing `st7789`-shaped interface or a rewrite of the display path, and whether the PSRAM exec region behaves as SOC-002 describes once `octal-psram` becomes `quad-psram`, which decides whether userland can run from PSRAM at all. Both are read-only investigations answerable without flashing. After them the sequence is a boot to a serial shell with our own partition table at our own offset, then I2C with the PMU and expander verified by chip ID over serial, then the panel, then touch on the CST9217 at `0x1A` with its interrupt on GPIO 12, then the remaining peripherals, the PCF85063A RTC at `0x51`, the MAX98357A on I2S, the ST25R3916 NFC on the second SPI bus and the MIA-M10Q GNSS on UART1; each stage proves one thing over the console before anything depends on it. Blocking items outside this cycle: `core-reference.md` still carries the node's board records and needs the watch's BRD, SOC, FLS and DEV facts entered from Escapement's reference library before any of them is relied on, and the seeded history has not been pushed to GitHub, which is an external publication awaiting the operator's word. The display-ownership decision inherited from the node, takeover mode against window regions against a real framebuffer, is superseded here rather than carried, because a QSPI AMOLED with touch has no panel console to take over and the watch's display question is which driver reaches the controller, not which application owns the glass.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 17 COMMIT Unreleased 2026-12-13T09:51:39-07:00

#### Coming From:

Unreleased f68188a

#### Purpose:

Answer the two questions that entry 16 recorded as deciding the shape of the port, read-only and before any watch code is written, so the plan rests on what the dependency actually provides rather than on what it was assumed to provide.

#### Outcome:

Both questions were answered from the esp-hal 0.23.1 source in the cargo registry at `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/esp-hal-0.23.1`, and nothing was built, flashed or written to the watch. Four-lane QSPI is available for general transfers, so the display stage is a driver rather than a rewrite of the display path: `DataMode::Quad` exists at `src/spi/mod.rs:106`, `half_duplex_write` and `half_duplex_read` take a `DataMode` and are public at `src/spi/master.rs:822` and `788`, the DMA forms `half_duplex_write<TX: DmaTxBuffer>` and `half_duplex_read<RX: DmaRxBuffer>` are public at `1550` and `1484`, and `with_sio2` and `with_sio3` at `748` and `769` assign the WP and HD pins with no chip gating. The former functions carry `#[instability::unstable]`, which this project already enables, and the quad path is reached through the private `setup_half_duplex` at `3108` and `init_spi_data_mode` at `2563` rather than through a public configuration field, since `Config` at `445` carries only frequency, clock mode and bit order. The watch's pins map onto that API without rearrangement, with d0 38 as MOSI and SIO0, d1 39 as MISO and SIO1, d2 42 as SIO2 and WP, d3 45 as SIO3 and HD, cs 41, sck 40, rst 37 and te 6, so the four-lane wiring the board already has is what the driver needs. One constraint shapes the code and was measured from the source rather than guessed: `FIFO_SIZE` is 64 bytes on this part at `master.rs:120`, so a non-DMA quad write is capped at 64 bytes per call and a 410 by 502 frame has to take the DMA path. The caveat worth carrying is that this path is untested against a CO5300 and esp-hal says so itself, marking QSPI unstable, noting at `745` that QSPI operations are unstable and their pin configuration inefficient, and leaving a `TODO: panic if not QSPI?` at `749` in the builder; Escapement's own port did not use esp-hal at all but drove the ESP-IDF SPI master directly with an init sequence taken from the factory firmware, so first pixels remain a real milestone rather than a formality. PSRAM is mode-independent at every level inspected, so the quad swap is one feature flag and one log string: esp-hal defines both `quad-psram` and `octal-psram` at `Cargo.toml:123` and `124`, `psram_raw_parts` in `src/soc/psram_common.rs:29` is gated on `any(quad-psram, octal-psram)` and returns the range at run time, `PsramConfig` in `src/soc/esp32s3/psram.rs:101` carries the same four fields either way, and `psram_range` at `src/soc/mod.rs:30` reads `MAPPED_PSRAM.memory_range` which is filled at init rather than fixed at compile time, so SOC-002's rule that the PSRAM base must be read at boot already protects the data half and `LINK_DATA 0x3c17_0000` in `kernel/build.rs:62` is explicitly a link-time placeholder the loader biases away. What source cannot answer is whether the S3 instruction cache maps quad PSRAM with the same page geometry at `0x42800000`, and whether esp-hal's quad init sequence works on this board, because the quad path calls `esp_rom_spiflash_select_qio_pins` against efuse configuration, which is board-specific and empirical; Escapement's warning that this is a setting which either boots or produces a dead board with no explanation therefore stands until a board runs it. One further finding simplifies the first stage: the workspace builds only `kernel`, the `bootloader` crate is deliberately outside `members` per the root `Cargo.toml`, and boot is the ROM plus the esp-hal runtime packaged by espflash, so the ESP-IDF bootloader already on the watch stays and the first stage is a partition table at `0x8000` with our application at our own `ota_0` offset. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: seventeen of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since this cycle was read-only, and allowed Status values with `N/A` for every stage.

#### Next Steps:

The next cycle is the first stage of the port proper and the operator has approved it: swap `octal-psram` for `quad-psram` in `kernel/Cargo.toml`, correct the `main.rs` log string that still says Octal, define this project's own `partitions.csv`, build, and flash to the watch at `/dev/ttyACM1` to reach a serial shell, which turns the PSRAM question from an inference into a measurement. That port identification matters and is not incidental: `/dev/ttyACM1` is the watch, an Espressif USB JTAG serial debug unit at `303a:1001` with MAC `80:45:6B:46:DF:54`, while `/dev/ttyACM0` is a separate TinyTang CDC device on the same bench. The bootloader stays as it is, so the cycle writes a partition table and an application and nothing else, and a full 16 MiB backup at `~/twatch-backup/pre-chan-2026-12-06.bin` with sha256 `9a8e5fc659f19785e6bbf6b3f4969f8332d33ccb57d44bdc6187e95de32e5bbe` is the way back. The display work that follows has its API settled but not its controller framing, so the CO5300 command set and the DMA transfer shape are the next unknowns after the shell stands, and the panel's power chain through the AXP2101 at `0x34` and the XL9555 at `0x20` has to work before any of it is visible. Unchanged from entry 16 and still blocking before it is relied on: `core-reference.md` carries the node's BRD, SOC, FLS and DEV records and needs the watch's facts entered from Escapement's reference library.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 18 COMMIT Unreleased 2026-12-13T10:20:52-07:00

#### Coming From:

Unreleased fc872de

#### Purpose:

Get EspressoOS booting on the T-Watch Ultra by moving the tree to quad PSRAM and then finding why the kernel stopped before it could report anything.

#### Outcome:

EspressoOS now boots on the watch as far as the scheduler. The tree moved from `octal-psram` to `quad-psram` in `kernel/Cargo.toml` and the log string in `main.rs` was corrected to match, which is the one-line change entry 17 predicted, and the board then reported `PSRAM added to heap: 6291456 bytes @ 0x3c480000` with 2048 KB reserved for userland, so quad PSRAM initialises and serves the heap and the swap is confirmed rather than inferred. The reason nothing appeared before that is the finding worth carrying: the watch's bootloader and the node's are different builds, `ESP-IDF v5.3.1` against `v5.1-beta1`, and the watch's has its console on UART0, which this board does not wire to anything, so neither bootloader messages nor a panic backtrace could reach the USB Serial/JTAG port and a crashing kernel was indistinguishable from a hung one. Writing the node's bootloader at `0x0` made the failure visible on the next reset, and that is how the real fault was found. The real fault was not in `esp_hal::init`, which returns cleanly: the kernel died in the PSRAM instruction-execution selftest with `LoadProhibited` at `PC=0x42800003` and `EXCVADDR=0x00000000`, immediately after the reserved region was mapped through the instruction-bus alias at `0x42800000`. Data PSRAM is healthy at that moment, since the same pages hold the heap and accepted the probe copy, so what is unproven on this board is executing from PSRAM, not using it. That selftest is a diagnostic, so it is now gated behind `RUN_PSRAM_EXEC_SELFTEST = false` in `main.rs` with the fault recorded in the comment: a diagnostic that can take the kernel down before it reports is not a diagnostic. With it gated the kernel runs its init sequence to completion for the first time on this hardware, formatting a 3.9 MB espfs at `0x820000`, installing 220 userland binaries, mounting the VFS, generating and persisting a Reticulum identity, creating init-sup, heartbeat, statusled and net, and printing `starting the scheduler...` as the last line it emits. One earlier claim of mine is withdrawn as wrong: a bisect that removed `.with_psram(...)` and reported `[boot] A` alone was called decisive evidence that PSRAM was not the cause, and it was not, because `Config.psram` is not an `Option` and `esp_hal::init` calls `init_psram` unconditionally whenever either psram feature is compiled in, so that build initialised PSRAM exactly like the others and proved nothing. Nothing after `starting the scheduler...` reaches the port: the board does not reset, re-enumerates as a live USB device, emits no panic text and produces nothing at all on a fresh reset capture, so it is stalled or faulting invisibly at the scheduler handoff and the two candidates are a console channel that does not survive the switch or a fault at the first context switch. The image is 2584624 bytes at 61.62 percent of the 4 MB slot; the watch's own partition table was replaced with this project's, so the inherited `storage` littlefs and the two `modules` partitions are gone and espfs formatted the region at `0x820000`, and the prior state remains recoverable from `~/twatch-backup/espressowatch-pre-2026-12-13T0953.bin`, 16777216 bytes, sha256 `8d665c0bd552451697dd695ca50fa266d3dcc9261d80dc0c97e2de36f7b44f35`, whose restore was exercised once in this cycle and booted the old firmware correctly. Two observations from the boot log belong to later cycles rather than this one and are recorded here so they are not lost: the ST7789 driver brought up at `[lcd] ST7789 172x320 up` is driving the AMOLED's QSPI pins and drawing into them, and the panel console reports `no panel driver on this board`, which means the display stack is doing meaningless work on this hardware and the CO5300 driver replaces it rather than extending it. User Test is NOT RUN because there is no shell to accept, only a boot log. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: eighteen of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, two eligible paths, and allowed Status values.

#### Next Steps:

The next cycle is the scheduler handoff, and it is one small instrumented build: print inside `scheduler::run()` on both sides of the first switch and at the entry of init-sup, so that the choice is settled between a console channel that does not survive the switch and a fault at the first context switch, because the present evidence distinguishes neither and guessing has already cost this project a cycle. Anything else on the watch waits behind a prompt. After the handoff the order is the console channel first, since the kernel shell's session is built with `ChannelKind::Uart` while the boot messages evidently reach the USB-JTAG endpoint, then the display, where `kernel/src/drivers/st7789.rs` must be replaced by a CO5300 driver on four lanes through `half_duplex_write` with `DataMode::Quad` and DMA, and where the panel's power chain through the AXP2101 at `0x34` and the XL9555 at `0x20` has to work before anything appears. Two things are owed from this cycle and are not done: the instruction-execution fault stands as an unexplained fact about quad PSRAM on this board and will block userland entirely, since ELF binaries are executed from the PSRAM exec pool, so it is the more serious of the two open questions even though the boot currently survives it; and the node's bootloader is in place only because it makes the console readable, which is a working arrangement rather than a decided one, and whether the watch's own bootloader can be reconfigured to log to USB should be settled before a release. The reference library still carries the node's BRD, SOC, FLS and DEV records, and entry 16's warning that they are wrong for this hardware now has four concrete corrections to fold in: quad rather than octal PSRAM, the watch's partition table, the bootloader console difference, and the ST7789-into-AMOLED collision.

#### Files Modified:

- kernel/Cargo.toml
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 19 COMMIT Unreleased 2026-12-13T10:33:39-07:00

#### Coming From:

Unreleased fe5b97d

#### Purpose:

Instrument the scheduler handoff to separate a faulting context switch from a console that stops delivering, and in doing so isolate and fix the PSRAM instruction-execution fault recorded in entry 18.

#### Outcome:

The scheduler was never the problem and the PSRAM fault was, and the fix is a single virtual address. Instrumentation at three points settled it in one boot: a print before `context::resume_task` in `scheduler::run` reported `switching to tid frame=0x3c49208c user=false`, a print at the top of `init_supervisor_task` reported `init-sup entered; first context switch succeeded`, and a print inside `place()` in `fs/elf.rs` reported `slot=0 text_exec=0x42800000 text_write=0x3c280000 data_write=0x3c380000 entry=0x42800000`. So the first switch works, `/bin/init` loads correctly into slot 0 and is entered at its linked address, and what failed was executing a single instruction there. The cause was the choice of instruction-bus window rather than anything about the PSRAM itself. On the ESP32-S3 an instruction-cache MMU entry `i` serves both IROM `0x42000000 + i*64K` and DROM `0x3C000000 + i*64K`, and the reserved exec region's window at `0x42800000` therefore occupies entries 128 to 159, which the data cache was already using for the PSRAM pages behind `0x3C800000` -- inside this project's own heap, which is at `0x3c480000`. Remapping those entries to point at the exec region makes the instruction cache fetch from pages it does not own, and the failure surfaces as a bare `LoadProhibited` with `EXCVADDR=0` at `0x42800003`, which is what entry 18 recorded and could not explain. The proof is a comparison rather than an argument: `map_instruction_at` and `selftest_at` were split out of `map_instruction` and `selftest` so the same probe could be mapped and called at a second virtual base, and mapping one page at `0x43800000` -- entries 384 to 415, whose data-side aliases begin at `0x3D800000`, past the end of the 8 MiB part, so nothing else claims them -- returned 42 while `0x42800000` faulted. `USER_IBUS_BASE` in `mm/psram_exec.rs` and `LINK_TEXT` in `kernel/build.rs` were both moved to `0x43800000`, keeping the assertion that userland links where slot 0 is mapped, and the ordinary selftest at the real base now reports `OK: code EXECUTED from PSRAM returned 42`, so execution from PSRAM is confirmed on this board rather than merely unblocked. `RUN_PSRAM_EXEC_SELFTEST` is back to `true` because it now passes, and the alternative-window diagnostic is left in place behind `PSRAM_EXEC_ALT_WINDOW_TEST = false` as the tool that established the cause. What is not yet done is the last step of the same run: with the fix in, `/bin/init` is placed at `0x43800000` and entered, and there is no fault, no reset, no `Exception occurred`, and no further output either, so the process does not reach a prompt. The instrumented prints in `scheduler::run`, `init_supervisor_task` and `place()` are deliberately still in the tree because they are the instrumentation the next cycle needs and removing them would mean rebuilding them. The image is 2585360 bytes at 61.64 percent of the 4 MB slot and was written at `0x20000` with the node's bootloader still at `0x0`, which is what makes the console readable; the watch's own ESP-IDF v5.3.1 bootloader logs to UART0 and would show nothing. User Test is NOT RUN because there is still no shell to accept. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: nineteen of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, five eligible paths, and allowed Status values.

#### Next Steps:

The next cycle starts from a placed and entered `/bin/init` that then goes quiet, so the question is now narrower than entry 18's: whether the child task is never scheduled, whether it runs and blocks on its console channel, or whether it runs and its output goes somewhere unreachable. The cheapest discriminator is a print at the entry trampoline of a user task and a count of timer ticks, because a tick that never fires would explain everything at once -- `init-sup` would block in `try_exec` waiting for a child that is ready but never dispatched, with no fault and no output, which is exactly the observed shape. The kernel console session is built as `ChannelKind::Uart`, and `kernel/src/drivers/uart.rs` reaches the USB Serial/JTAG endpoint through EP1 while the boot messages plainly arrive there, so a channel that is not flushed after the scheduler starts is the second candidate and is testable by writing to the endpoint directly from a task. Beyond that the order is unchanged: the CO5300 display driver replacing `st7789.rs`, which currently brings up an ST7789 on the AMOLED's QSPI pins and draws into nothing while `panelterm` correctly reports no panel driver, and behind it the AXP2101 at `0x34` and XL9555 at `0x20` that gate panel power. Two carried items stay open: the node's bootloader is in place as a working arrangement rather than a decision, and whether the watch's own can be reconfigured to log to USB should be settled before a release; and the reference library still carries the node's BRD, SOC, FLS and DEV records, now with a fifth correction to fold in, that the instruction-bus exec window cannot live at `0x42800000` on a part whose data cache owns those MMU entries.

#### Files Modified:

- kernel/build.rs
- kernel/src/fs/elf.rs
- kernel/src/main.rs
- kernel/src/mm/psram_exec.rs
- kernel/src/scheduler/mod.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 20 COMMIT Unreleased 2026-12-13T10:43:38-07:00

#### Coming From:

Unreleased 66e006b

#### Purpose:

Find why `/bin/init` is placed and entered but never reports, by testing whether the timer tick fires and whether the child process is dispatched.

#### Outcome:

The child is created and the timer stops after one tick, which is a sharper answer than entry 19's and moves the fault out of the loader and the scheduler's first switch and into the tick path. Instrumenting `spawn_child`, `wait_all` and the heartbeat task produced this sequence in one boot: `[elf] placed slot=0 text_exec=0x43800000 entry=0x43800000`, then `[spawn] init tid=6 pid=3 unblocked`, then `[wait] entering wait syscall`, then `[sched] heartbeat beat 0 timer ticks = 1`, and nothing further. Three conclusions follow and each is a measurement rather than an inference. The exec region fix from entry 19 holds, since the ordinary selftest still reports `OK: code EXECUTED from PSRAM returned 42` at the new base and `/bin/init` loads into slot 0 and is entered. The child process is real and runnable, since `spawn_child` reached `unblock_task` and printed its tid and pid, so the loader, the slot allocator and the process table are all working on this board. And the timer fires exactly once -- at 100 Hz a fifteen-second capture should show about 1500 ticks and showed one -- so after the first tick the system stops making progress entirely, with no exception, no reset and no panic text. That single fact explains the silence without any further hypothesis: `init-sup` blocks in the wait syscall for a child that is already unblocked, and if no tick is ever serviced again nothing will ever dispatch that child, so the parent waits forever and the child never runs. The heartbeat task ran once, saw a tick count of 1, and never came back around its loop to report beat 1, which places the stall between its first print and its next pass rather than in the scheduler's selection logic. What is not yet established is which of the two candidates stops the clock, and they are distinguishable: interrupts disabled and never re-enabled would freeze the tick exactly this way and is consistent with a task taking a kernel `Mutex` -- which masks interrupts for the guard's whole lifetime per API-001 -- and then blocking inside the guarded region, while a fault in the tick ISR itself would leave its own trace and none appeared. The instrumentation is `TICKS`, an atomic counter incremented at the top of `invoke_tick_handler` in `arch/xtensa/timer.rs` with a `ticks()` accessor, plus prints in `spawn_child` after `unblock_task`, in `wait_all` before and after the wait syscall, and in the heartbeat loop for its first five passes. All of it is deliberately kept in the tree, since it is the tool the next cycle needs. The image is 2585712 bytes and was written at `0x20000` with the node's bootloader still at `0x0`. User Test is NOT RUN because there is still no shell to accept. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three eligible paths, and allowed Status values.

#### Next Steps:

The next cycle is the tick, and it is now a narrow question with two named candidates rather than an open one: either interrupts are being masked and never restored somewhere in the heartbeat's first pass, or the systimer alarm is serviced once and not re-armed. The cheapest discriminator is to read the interrupt level and the systimer's alarm target from the heartbeat on a later pass, and to test the alarm directly by re-arming it from a task and seeing whether a second tick arrives; if the count rises when the timer is re-armed from software, the ISR is not re-arming it, and if the count stays frozen even then, interrupts are off. That test needs no new hardware and answers in one build. Two smaller things belong with it because they are in the same path: the `println!` inside the heartbeat calls into the USB Serial/JTAG endpoint while the watchdog feed and the FAT32 free-chain service follow it, so print placement should move to the top of the loop where it cannot be blamed for the stall it is measuring, and the `[sched]` prints should be reduced to a single line per stage once the tick is fixed. Everything else on this port waits behind a prompt: the CO5300 display driver that must replace `st7789.rs`, currently bringing up an ST7789 on the AMOLED's QSPI pins and drawing nothing while `panelterm` correctly reports no panel driver, and the AXP2101 at `0x34` and XL9555 at `0x20` that gate panel power before anything is visible. Two carried items remain open and unchanged: the node's bootloader is in place as a working arrangement rather than a decision, and the reference library still carries the node's BRD, SOC, FLS and DEV records with five corrections now owed, the newest being that the instruction-bus exec window cannot live at `0x42800000` on a part whose data cache owns those MMU entries.

#### Files Modified:

- kernel/src/arch/xtensa/timer.rs
- kernel/src/main.rs
- kernel/src/shell/commands/mod.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 21 COMMIT Unreleased 2026-12-13T10:50:48-07:00

#### Coming From:

Unreleased 8c6d837

#### Purpose:

Find what felled the heartbeat task after its first pass, because a task that stops looping explains the child never being dispatched, and doing so reached a working shell on the watch.

#### Outcome:

EspressoOS runs a userland shell on the T-Watch Ultra. Typed at the serial console after a hard reset, `uname -a` answers `EspressoOS esp32s3 0.2.0-dev #1 PREEMPT Xtensa-LX7-240MHz xtensa-esp32s3`, `echo WATCH-OK` answers `WATCH-OK`, and `ls /` lists the twelve root directories including `bin/`, `etc/`, `proc/`, `sys/` and `mnt/`, which means VFS, espfs, the ELF loader, the scheduler, the syscall ABI and Micro-Systemd all work on this hardware; the boot log shows `[init] Micro-Systemd supervisor up`, `/etc/rc` running, `[rc] System started!` and `systemd: boot-journal-online` before the shell banner. The blocker was not the tick and not the scheduler but one call inside the heartbeat, and the bisect was decisive: stripping the loop to nothing but prints and a spin made beats advance and the system reach a shell, and restoring the body with `drivers::gps::submit_time()` commented out left it working. That call reads the receiver over I2C at `0x10`, which is where the Waveshare board's receiver answers; the T-Watch Ultra puts its u-blox module on UART1 at 43/44 and its I2C bus on different pins, so the transaction addresses a bus with nothing on it and wedges the calling task. It is left commented with that reasoning in place rather than deleted, because restoring it needs a UART-backed GNSS driver first. One defect discovered here is NOT fixed and matters: the timer tick still reports 1 for the whole session, so the systimer fires once and never again, `TICKS` never advances, and nothing preempts. The system reaches a shell anyway because these tasks yield and block cooperatively, which means the `PREEMPT` that `uname` prints is not true of this board yet and a userland process that spins without a syscall will hang it. The two candidates remain interrupts masked and never restored, or the alarm serviced once and not re-armed, and the discriminator is unchanged: re-arm the alarm from software and see whether a second tick arrives. All the cycle's instrumentation was removed once it had done its job -- the prints in `spawn_child`, `wait_all`, `place()` and around the first context switch are gone, so the console is usable -- except `TICKS` and `ticks()` in `arch/xtensa/timer.rs`, which stay because they are the accessor the tick work will need. The image is 2561968 bytes with sha256 beginning `1ee14bd9`, written at `0x20000` with the node's bootloader at `0x0`, and one tooling trap was hit and confirmed again: flashing with `--after no_reset` leaves the chip in the ROM bootloader and the console silent, exactly as TOL-006 in the node's library describes, and a hard reset was required before the port answered. User Test is NOT RUN although the result is in hand, because the acceptance standard elsewhere in this project is the operator reading it rather than the agent. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-one of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three eligible paths, and allowed Status values.

#### Next Steps:

The next cycle is the timer tick, and it is the only thing standing between this port and being genuinely usable: no preemption means a userland program that loops without a syscall never yields, and the shell itself is only safe because it blocks on input. The test is one build and needs no hardware beyond the board on the bench -- read the interrupt level and the systimer alarm target from a task on a second pass, then re-arm the alarm from software; a tick that appears when re-armed means the ISR is not re-arming it, and a tick that stays frozen means interrupts are off and the masking has to be found. Worth checking while there is that `PeriodicTimer::start` is given `Duration::from_ticks(1_000_000 / TICK_HZ)` on a 16 MHz systimer, which is 625 microseconds rather than the 10 milliseconds `TICK_HZ 100` implies, so the period is wrong by a factor of 16 even once the stall is fixed. After the tick, the display is the next substantial piece and it is untouched: `kernel/src/drivers/st7789.rs` must become a CO5300 driver on four lanes through `half_duplex_write` with `DataMode::Quad` and DMA, and the panel's power chain through the AXP2101 at `0x34` and the XL9555 at `0x20` has to work before anything shows, while the ST7789 driver currently in place brings up a controller that is not fitted and draws into nothing. Three carried items remain open: `drivers::gps::submit_time` needs a UART-backed driver before the heartbeat can offer the receiver's clock, which is the only route to wall time with no network on a board that has no RTC on the I2C bus the node's driver scans; the node's bootloader is in place as a working arrangement rather than a decision; and the reference library still carries the node's BRD, SOC, FLS and DEV records with five corrections owed.

#### Files Modified:

- kernel/src/fs/elf.rs
- kernel/src/main.rs
- kernel/src/shell/commands/mod.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 22 COMMIT Unreleased 2026-12-13T11:29:47-07:00

#### Coming From:

Unreleased 0ee8444

#### Purpose:

Find why `rnsh` fails against the watch while SSH succeeds, and make the watch's Reticulum reachable from the bench host.

#### Outcome:

The watch was never at fault: the host was delivering every packet meant for it to the other board. `rnsh` reported a timeout or a protocol error, and `rns` on the watch counted no link request at all, while the host reported a path and a recalled identity for the destination. Reading the host's path table settled it in one step -- both the watch and EspressoNode resolved through a single interface, `UDPInterface[TinyNode UDP/0.0.0.0:4242]`, whose `forward_ip` is `10.10.0.32`. The cause is that both boards broadcast Reticulum's UDP traffic to port 4242 and listen on 4242, because `UDP_PORT` is one constant used for both directions, and a host distinguishes peers by the interface an announce arrives on rather than by source address. With two boards on the bench the host binds only one interface to 4242, so the watch's announces were heard by the node's interface and every reply went to the node. The fix separates the two directions in `kernel/src/drivers/rns/transport.rs`: `UDP_PORT` stays 4242 for receiving, which is what the host's per-board `forward_port` targets, and a new `UDP_TX_PORT` of 4243 is used for sending, which is the port the host's existing `T-Watch Ultra UDP` interface listens on. This is a bench accommodation for running two nodes and the constant's comment says so and says to set it equal to `UDP_PORT` on a board that is alone on its network. Verified after the change: `rns announce` from the watch moved the host's path table entry to `UDPInterface[T-Watch Ultra UDP/0.0.0.0:4243]`, and `rnsh f85fc4f3f1e8e6e68aa6b6e732be3aa8 -- "uname -a; echo RNSH-OK"` returned the watch's uname line and `RNSH-OK`; the board's counters show the whole exchange, `link_requests_rx 1`, `link_proofs_tx 1`, `link_bytes_in 85`, `rnsh_versions 1`, `rnsh_commands 1` and `rnsh_exits 1`. The watch's rnsh destination is `f85fc4f3f1e8e6e68aa6b6e732be3aa8`, derived from its identity `5356a8627e869b072dfec25bce74ba5d`; the derivation was checked rather than assumed by reproducing the two destinations the board already reports, `c22838cb502feeb671cb533af88edcac` for `espressonode.node` and `f06dfed180c793c702742c22cb3174fe` for `lxmf.delivery`, from the same formula. Two facts gathered along the way belong in the record. EspressoNode is still alive at `10.10.0.32` and answers ICMP and `rnsh`, despite being treated as offline, so a destination that works may be that board rather than this one -- an `rnsh` aimed at the node's old hash `6cddf55309935ac98d74a69f77d9e702` succeeds and returns a uname line this watch would also produce. And SSH was made usable in the same session by writing this host's public key to `/etc/authorized_keys` over the serial console, which the fresh espfs could not have contained; the image is 2561968 bytes with sha256 beginning `4597bb7c`, written at `0x20000`, with the node's bootloader at `0x0`. User Test is NOT RUN because the operator has not read this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-two of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one eligible path, and allowed Status values.

#### Next Steps:

Wi-Fi, SSH, Reticulum and NTP are all proven on the watch now, so the display is the next substantial piece and the only one the operator can judge by eye: `kernel/src/drivers/st7789.rs` has to become a CO5300 driver on four lanes through `half_duplex_write` with `DataMode::Quad` and DMA, and the panel's power chain through the AXP2101 at `0x34` and the XL9555 at `0x20` gate it, while the ST7789 driver in place today brings up a controller that is not fitted and leaves the glass showing whatever the previous firmware last wrote. Before that, the systimer tick is still owed: it reports 1 for the whole session, nothing preempts, and a userland program that spins without a syscall will wedge the board, which is a poor foundation for a display driver that may itself spin. Two smaller items are now concrete rather than speculative: the bench host's Reticulum configuration decides which board a destination reaches, so any future second board needs its own `UDP_TX_PORT` and its own host interface, and the watch's rnsh hash `f85fc4f3f1e8e6e68aa6b6e732be3aa8` should be recorded wherever the operator keeps the node's old `6cddf55309935ac98d74a69f77d9e702`. Carried and unchanged: `drivers::gps::submit_time` needs a UART-backed driver before the heartbeat can offer the receiver's clock, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's BRD, SOC, FLS and DEV records.

#### Files Modified:

- kernel/src/drivers/rns/transport.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 23 COMMIT Unreleased 2026-12-13T11:38:05-07:00

#### Coming From:

Unreleased 135dffd

#### Purpose:

Record the operator's acceptance of the Reticulum port change and correct one characterisation in entry 22 about EspressoNode's state.

#### Outcome:

Entry 22 is superseded in one respect only: it recorded `User Test: NOT RUN`, and the operator has since run `rnsh` against the watch and reported it working perfectly, so the second UDP port does what it was added for. Separately, entry 22 described EspressoNode as "treated as offline", and that was this agent's reading rather than the operator's meaning: the operator's instruction was that the node is not on USB, not that it is off the network, and the two are consistent with every measurement made here, since `10.10.0.32` answered ICMP and `rnsh` throughout while `/dev/ttyACM0` belonged to an unrelated TinyTang device and `/dev/ttyACM1` to the watch. The correction matters beyond tidiness because it is the reason the early `rnsh` attempt against the node's old hash `6cddf55309935ac98d74a69f77d9e702` succeeded and returned a plausible uname line, which is exactly the confusion entry 22 records; a future agent that assumes the node is off the network will repeat that mistake, and one that assumes it is unreachable over USB will not. Nothing in entry 22's technical content changes: the diagnosis, the cause, the fix in `kernel/src/drivers/rns/transport.rs` and every counter quoted there stand as written. No code was touched in this cycle. Build and Deployment are `N/A` rather than repeated from the superseded entry, because no build or flash happened. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-three of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values with `N/A` where a stage did not apply.

#### Next Steps:

The display is the next substantial piece and now the only large gap the operator can judge by eye: `kernel/src/drivers/st7789.rs` must become a CO5300 driver on four lanes through `half_duplex_write` with `DataMode::Quad` and DMA, behind the panel's power chain through the AXP2101 at `0x34` and the XL9555 at `0x20`, while the ST7789 driver in place today drives a controller that is not fitted and leaves the glass showing whatever the previous firmware last wrote. The systimer tick should come first and is still owed: it reports 1 for the whole session, nothing preempts, and a userland program that spins without a syscall wedges the board, which is a poor foundation for a display driver that may spin in turn. Two concrete items carry forward from this cycle: the watch answers `rnsh` at `f85fc4f3f1e8e6e68aa6b6e732be3aa8` and EspressoNode remains reachable at `10.10.0.32` with its own hash `6cddf55309935ac98d74a69f77d9e702`, so a destination that answers should be identified before its output is trusted; and `UDP_TX_PORT` of 4243 is a bench accommodation for two boards that must return to `UDP_PORT` on a board alone on its network, or be given its own value and its own host interface for a third. Carried and unchanged: `drivers::gps::submit_time` needs a UART-backed driver before the heartbeat can offer the receiver's clock, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's BRD, SOC, FLS and DEV records.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 24 COMMIT Unreleased 2026-12-13T11:45:14-07:00

#### Coming From:

Unreleased e1dd56f

#### Purpose:

Move the I2C bus from the Waveshare board's header pins to the pins the T-Watch Ultra actually uses, which is the single change that makes the watch's own peripherals reachable at all.

#### Outcome:

The bus is on GPIO 3 for SDA and GPIO 2 for SCL, and `i2c scan` now finds five devices where it previously found none: `0x1a`, `0x20`, `0x34`, `0x51` and `0x5a`. Those are the CST9217 touch controller, the XL9555 expander, the AXP2101 PMU, the PCF85063A real-time clock and the DRV2605 haptic driver, which is exactly the set Escapement's reference library lists for this board and the first confirmation on this port that any of them exist. The previous pins were GPIO 4 and GPIO 5, inherited from the Waveshare ESP32-S3-LCD-1.47B's header, and the defect this cycle records is that the node's sensor drivers had been reported as finding nothing on this hardware: `[sensors] no LIS3MDL at 0x1c` and `[sensors] no BMP581 at 0x47` were both true statements about a bus that was never the right bus, and an empty scan is indistinguishable from hardware that is not fitted. The comment at the init site now states what the bus carries and why, and records that the node's sensor set is deliberately not driven here because the BMP581, LIS3MDL and SHT4x are parts on the other board. Nothing was added beyond the pin change; the PMU, expander, RTC, touch and haptic drivers still do not exist, so what this cycle buys is reachability rather than function. Two later steps are now unblocked and were verified as still blocked rather than assumed: the SD card does not mount, `ls /mnt/sd` reporting `cannot read`, which is the expected result until the AXP2101 raises ALDO1, and the display has no driver. The board was confirmed still healthy after the change, answering SSH at `10.10.0.18` with Wi-Fi associated to `yogurt` and `uname` unchanged. The image is 2561984 bytes with sha256 beginning `7e02be90`, written at `0x20000`. One measurement is worth carrying because it was nearly misread: the ADC subcommand prints a smooth even ramp of voltages across GPIO 1 to 7, which looks like clean data and is in fact pins that are floating or serving another function, since connected channels do not climb in uniform steps. User Test is NOT RUN because the operator has not read this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-four of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one eligible path, and allowed Status values.

#### Next Steps:

The AXP2101 at `0x34` is the next driver and the highest-leverage one left: it gates the SD card's ALDO1 and the display's ALDO2, so writing its supply registers is what turns the card from unreachable into mountable and what lets the panel be powered at all, and the expander at `0x20` gates panel power a second time through P07 so both have to be up before the CO5300 is worth writing. The register facts are in Escapement's library rather than in this project's, which still carries the node's records: the rail assignments are ALDO1 SD, ALDO2 display, ALDO3 LoRa, ALDO4 sensor, BLDO1 GNSS, BLDO2 speaker, DLDO1 NFC and LDO1 GNSS backup, and a record there documents that an SD mount failed with `sdmmc_init_sd_if_cond` returning 0x108 until the rail was raised. Until that library is brought over, the AXP2101 work has no authoritative reference in this project and the first step is to enter the watch's BRD, SOC and PMU facts, which is now owed six corrections rather than five. Also unblocked and cheaper: the PCF85063A at `0x51` would give the clock without a network, which retires the NTP dependency the watchdog driver work is currently exposed to. Two standing items are unchanged and both sit under the display: the systimer tick still reports 1 for the whole session so nothing preempts, and `rgb.rs` is still driving RMT pulses down GPIO 38, which on this board is the panel's QSPI data line and must be disabled before the CO5300 driver is written or it will corrupt frames.

#### Files Modified:

- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 25 COMMIT Unreleased 2026-12-13T11:54:12-07:00

#### Coming From:

Unreleased 95f8dbe

#### Purpose:

Add an AXP2101 driver for the watch's power rails and bring up the microSD slot, which entry 24 had described as blocked on that chip.

#### Outcome:

The SD card mounts and works, and the PMU driver that made it possible also corrected a premise entry 24 was carrying. `kernel/src/drivers/axp2101.rs` is new: it verifies the chip ID, dumps the rails read-only, and sets an enable bit or a voltage code by read-modify-write with the result read back and compared, because this part also feeds the SoC and an I2C write that silently fails reports success. Reading it on this board produced facts that differ from the assumption. The chip answers `0x4A` at `0x34`, so it is an AXP2101 and it is reachable now that the bus is on GPIO 3/2. The enable register `0x90` reads `0x17` at boot, which is ALDO1 the SD rail, ALDO2 the display, ALDO3 the LoRa radio and BLDO1 the GNSS receiver all already enabled, with ALDO4, BLDO2 and DLDO1 off -- so the card was never waiting for its rail to be switched on, which is what entry 24 predicted and this measurement refutes. What was wrong is that ALDO1 sat at code `0x0D`, which is 1.8 V: an SD card initialises at 3.3 V and only drops to 1.8 V after both sides agree on high-speed signalling, so a slot held at 1.8 V from reset answers nothing while its enable bit reports it as up. That is the third part on this board whose failure is silent in the same way, after the haptics and the speaker. ALDO2 already reads `0x1C`, 3.3 V, which matters for what comes next: the display is not waiting on this driver for power, only on the XL9555's P07 gate and on a driver of its own. The card rail was moved to 3.3 V and read back at `0x1C`, and a detail worth recording is that the change survived a reflash and reappeared as the boot value on the next build, because the PMU keeps its state across a firmware reset and is only cleared by losing power; a driver cannot assume it starts from the values it wrote in the previous cycle. The second half of the fix was the bus: SPI2 was still initialised on the Waveshare board's TF pins 14/15/16, and on this board GPIO 14 is not a bus line at all but the LoRa radio's IRQ. It now runs on SCK 35, MOSI 34 and MISO 33 with the card selected on GPIO 21, and because those three devices share MISO the LoRa select on GPIO 36 and the NFC select on GPIO 4 are parked high before the card is talked to, since a select left floating keeps its device driving the line and presents as a card that will not answer. With the rail at 3.3 V and the bus moved, the card reports `SDHC/SDXC, 15601664 sectors of 512 B (7618 MiB)`, the volume parses as FAT32 with label `ESPWATCH` at LBA 2048 with 4096-byte clusters and 1946140 clusters, and it mounts read-write on `/mnt/sd` at 7602 MiB. It was exercised rather than merely mounted: `echo WATCHSD > /mnt/sd/probe.txt` then `ls` showed `probe.txt` and `cat` returned `WATCHSD`, and the file was removed afterwards so the operator's card is left blank. Two observations belong to later work: the volume reported `DIRTY (was not unmounted cleanly)` and its FSInfo showed 1946139 free of 1946140 clusters, which is consistent with a freshly formatted blank card holding no files; and both the card's capacity and its cluster size differ from the Waveshare card's, which is expected and is why those values are read from the BPB rather than assumed. The image is 2565904 bytes with sha256 beginning `cc34a264`, written at `0x20000`. User Test is NOT RUN because the operator has not read this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-five of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three eligible paths, and allowed Status values.

#### Next Steps:

The display is now the next piece and it is closer than it looked: ALDO2 already supplies 3.3 V, so what remains is the XL9555 expander at `0x20` driving P07 to gate panel power and then a CO5300 driver on four lanes through `half_duplex_write` with `DataMode::Quad` and DMA, replacing the ST7789 driver that currently drives a controller this board does not have. The RGB driver must be disabled first and this is a correctness point rather than tidiness: `rgb.rs` is pushing RMT pulse trains down GPIO 38, which on this board is the panel's QSPI data line, so any frame written before that stops will be corrupted. The PMU driver is deliberately read-mostly and has no userland command yet; a `power` or `pmu` verb that prints the snapshot and can set a rail would make the two rails the operator may want to control reachable from the shell, and the same module already holds the functions for it. The SD work exposes one more thing worth taking soon: the volume reports DIRTY, and the node's library records that a FAT clean-shutdown bit is only meaningful if the driver clears and restores it around writes, so the write path now exists on hardware and that bookkeeping should be checked against it. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's BRD, SOC, FLS and DEV records -- now with the AXP2101's real boot state to fold in, which contradicts the guess this cycle started from.

#### Files Modified:

- kernel/src/drivers/axp2101.rs
- kernel/src/drivers/mod.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 26 COMMIT Unreleased 2026-12-13T12:03:24-07:00

#### Coming From:

Unreleased 1d5224e

#### Purpose:

Replace the ST7789 driver with a CO5300 driver on four QSPI lanes and paint colour bars, so the watch's own AMOLED is driven for the first time by this port.

#### Outcome:

`kernel/src/drivers/co5300.rs` is new and the kernel reports `[lcd] CO5300 410x502 up at origin 45,45, 6 colour bars drawn`, but that line proves only that no SPI transaction returned an error. The panel is write-only and never acknowledges anything, so whether pixels actually appeared is not something this agent can establish and the record says so plainly rather than implying a verified display. The command set is transcribed from the TinyDesk port on this same board, which in turn took it from the watch's factory firmware, because no datasheet for the controller was consulted and a guessed sequence is known to fail silently here: that port's first two attempts produced no error, no busy bit and a black screen. The two wrong attempts are recorded in the module because they are the obvious ones to repeat. The first sent command and address on four lanes when they had to be single, and the second sent command and address on one lane while only the pixel payload was quad. What works, and what this driver does, is a quad command `0x02` with a quad 24-bit address carrying the register number in bits 15:8 followed by the payload, and for pixels a quad command `0x32` with address `0x002C00`, where that address and not a `0x2C` command is the memory-write marker. Chip select is driven by hand as a plain GPIO rather than by the SPI peripheral, because the controller treats a chip-select edge as end-of-burst and discards what follows. The reset pulse is 200 ms high, 300 ms low, 200 ms high; the source port used 20/120 ms at first and the controller never left reset, discarding every command with no error anywhere. Pixels are pushed low byte first, the opposite of the usual big-endian RGB565 convention, which is a separate way to get a driver that works and shows the wrong colours. Two implementation limits are recorded rather than glossed: `half_duplex_write` refuses a buffer larger than the 64-byte FIFO, so a row is pushed in 64-byte pieces with the RAMWR marker re-issued per piece and the controller continuing at the window's current position, and the DMA path that would move a frame in one transaction is not wired up. `esp-hal` does expose everything the shape needs -- `DataMode::Quad`, `Command::_8Bit(value, mode)`, `Address::_24Bit(value, mode)`, `with_sio2` and `with_sio3` -- so the quad command and address phases are expressible without touching registers directly, which is what entry 17 predicted and this cycle confirms by using it. The RGB driver is now deliberately not initialised, and that is a correctness change rather than a tidy-up: it drives a WS2812B bead on GPIO 38, which is the Waveshare board's wiring, and GPIO 38 on this board is the AMOLED's QSPI data line D0, so claiming it put RMT pulse trains down a display lane. Its RMT peripheral is still taken so nothing else reaches for it. One gate was not set and this is the likeliest reason nothing appears: panel power is also switched by the XL9555 expander at `0x20` through P07, and no expander driver exists, so what the glass does depends on whatever state that expander held from the previous firmware. Escapement's library records that the expander's configuration and output registers survive an ESP32 reset and that on a cold boot every pin is an input, which is why a panel can light after a warm reset with no code raising its rail. The card and the PMU are unaffected by this change and both reported healthy on the same boot: the SD volume mounted and the PMU still shows ALDO1 and ALDO2 at `0x1C`. The image is 2567984 bytes with sha256 beginning `d7a3b870`, written at `0x20000`. User Test is NOT RUN, and for this cycle that is the whole verification: a write-only panel can only be confirmed by the operator looking at it. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-six of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three eligible paths, and allowed Status values.

#### Next Steps:

The operator's eye is the next step and nothing else can substitute for it: if bars appear the window, the reset timing, the quad command and address phases and the byte order are all correct at once, and if the glass stays dark the first thing to suspect is the XL9555's P07 gate rather than the controller, because a panel with no rail answers nothing and the driver's success line means only that the SPI calls returned. An expander driver is therefore the next piece either way, and it is small: address `0x20`, configuration and output registers per port, P07 for panel power and P06 for haptics. If bars appear but are shifted, the two offsets to check are `PANEL_COL_OFFSET` of 22 and the 45-pixel origin, both of which are measured constants from the source port rather than derived; if they appear in the wrong colours the byte order in `push_pixels` is the suspect, since the low-byte-first order is unusual and was taken from that port's notes rather than measured here. Speed is deliberately unaddressed: 64-byte pieces mean a full frame is thousands of transactions, which is acceptable for a static image and will not be acceptable for anything that repaints, so the DMA path is the next improvement after the panel is known to work. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300.rs
- kernel/src/drivers/mod.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 27 COMMIT Unreleased 2026-12-13T12:10:24-07:00

#### Coming From:

Unreleased 77e7008

#### Purpose:

Find why the colour bars of entry 26 never appeared, by adding the XL9555 expander driver that entry 26 named as the likely gate and by giving the write-only panel a way to report.

#### Outcome:

The screen is still dark and the cause is now located, though not fixed: the panel is not scanning at all. Two additions came out of the attempt. `kernel/src/drivers/xl9555.rs` drives the expander at `0x20`, where P07 is the switch between the PMU's display rail and the panel, and it follows the working firmware's order exactly -- clear the CONFIG bit before the OUTPUT bit means anything, because CONFIG is one-for-input and an unset direction leaves the latch high with the wire still not moving, and do it before the controller is initialised rather than after. The reading it produced refuted the hypothesis entry 26 was built on: the expander already had `config0=0b01111111` and `output0=0b11111111`, so P07 was already an output and already high, and the panel was therefore already powered. Entry 26 guessed the gate was closed; it was open, and this is the second cycle in a row where a plausible silent-failure explanation was refuted by measurement -- entry 25's "the rail is off" was refuted the same way. The second addition is a probe on the panel's tearing-effect line at GPIO 6, which is the only signal a write-only controller gives back. TE is armed by `(0x35, 0x00)` in the init sequence and pulses once per frame while the controller is scanning a running display, so it distinguishes "the panel is running and the pixels are wrong" from "the panel never started". Sampled over two million reads it reported **zero edges**, which means the controller is not scanning, which in turn means the init sequence never landed. That narrows the fault to the transfer itself rather than to power, reset timing, the window registers or the byte order, all of which are downstream of a command the panel apparently never received. The most likely remaining cause is that esp-hal's `half_duplex_write` does not reproduce the ESP-IDF transaction the working firmware uses: that firmware asserts the command and address phases on four lanes with a 24-bit address carrying the register in bits 15:8, holds chip select across the burst, and configures its SPI device with `spics_io_num = -1` so the peripheral never drives the select; the port here passes the same three data modes to esp-hal but drives GPIO 41 by hand, and whether esp-hal's driver leaves that pin alone during a transfer has not been verified. The TE probe is kept in the tree because it is the tool that made this conclusion possible and the next attempt will need it again. The card and the PMU are unaffected and both reported healthy on the same boot. The image is 2571184 bytes with sha256 beginning `71bc963d`, written at `0x20000`. User Test is FAIL — the operator reported the glass dark, which is the observation this cycle starts from, and it remains dark. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-seven of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, four eligible paths, and allowed Status values.

#### Next Steps:

The next cycle is the transfer shape, and the TE probe now makes it a closed loop: any change can be judged by whether the edge count moves off zero, without needing to see the glass. Three things are worth checking in order, cheapest first. Whether esp-hal's SPI claims and drives a chip-select of its own when none is configured, which would fight the hand-driven GPIO 41 and would explain a burst being cut short on every transaction. Whether the command and address phases are actually going out on four lanes, which can be read back from the SPI peripheral's own `cmd` and `user` registers the way `rgb.rs` dumps the RMT registers for the same reason -- the two earlier failures on this board were both about phase width, and a register dump distinguishes them from a working setup instead of guessing. And whether writing one short command and then reading the TE line shows an edge, which would prove the smallest possible transfer before any pixel work is attempted. A fallback that needs no esp-hal at all exists and should be kept in mind rather than reached for first: the transaction is short enough to bit-bang, which is how the other project's I2C ended up working on this board. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/xl9555.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: FAIL

---

## 28 COMMIT Unreleased 2026-12-13T12:14:51-07:00

#### Coming From:

Unreleased 4e4b9f8

#### Purpose:

Read Escapement's own CO5300 driver instead of relying on the TinyDesk transcription, and fix the transfer that left the panel dark.

#### Outcome:

The panel is scanning, and the cause was a single field in the transaction shape that had been wrong since the driver was written. Reading Escapement's `patches/kernel/display/final/co5300.c` and its `STATUS.md` turned up the same fault recorded there as that project's most expensive mistake, stated in terms that named this driver exactly: command and address must be sent on **one** lane, and only a pixel payload is ever quad. ESP-IDF's `SPI_TRANS_MULTILINE_CMD` and `MULTILINE_ADDR` flags are ignored unless a `SPI_TRANS_MODE_?IO` flag is also set, and the working firmware sets neither for register writes, which the other project settled by dumping the peripheral: the firmware's `SPI_CTRL_REG` reads `0x00340000` with `fcmd_quad` and `faddr_quad` both clear, while the broken state reads `0x00000240` -- quad command, quad address, nothing else. This driver had been constructing `Command::_8Bit(CMD_WRITE, DataMode::Quad)` and `Address::_24Bit(..., DataMode::Quad)`, which is that broken state, so the panel never received a valid command and every write "succeeded" while nothing happened. The fix sets both to `DataMode::Single` for register writes, keeps the command and RAMWR address single for the pixel stream while leaving the data phase at `DataMode::Quad`, and matches the source's brightness order exactly by writing `0x51` as `0x00` in the table and raising it to `0xFF` afterwards. The init table itself already matched the reference entry for entry. The proof is the tearing-effect probe added in entry 27: `TE edges in the sample window: 32`, up from 0, which means the controller accepted the init table and is running its scan engine. That is the first positive evidence of any kind from this panel on this port, and it is the instrument that made the previous conclusion possible rather than a report of success from a write-only device. What is not yet confirmed is what the glass shows: TE proves the controller is scanning, not that the bars were addressed correctly, and the operator has not yet reported. One design risk is recorded rather than hidden: `half_duplex_write` refuses buffers over the 64-byte FIFO, so a row is pushed as many small transactions with the RAMWR marker re-issued for each, and whether re-issuing RAMWR resumes at the window's current position or restarts it has not been established on this controller -- if the bars come out as a single repeated stub rather than six bands, that is the cause, and the fix is the DMA path the reference firmware uses with 16384-pixel chunks. The card, the PMU and the expander all reported healthy on the same boot. The image is 2571360 bytes with sha256 beginning `2ed5a52c`, written at `0x20000`. User Test is NOT RUN because the operator has not reported on this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-eight of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one eligible path, and allowed Status values.

#### Next Steps:

The operator's report on the glass is the next step and it splits three ways. If six bands appear in order, the display path is proven and the work becomes speed: the 64-byte FIFO loop costs a full frame per repaint, the reference firmware moves 16384-pixel chunks over DMA, and their measurement puts a 320x400 frame at about 101 ms at 40 MHz, which is the number any repainting application has to live with until DMA is wired up. If the bars are absent but TE still counts, the controller is running and the fault is in the window or the pixel stream. If a single stub of colour repeats instead of six bands, re-issuing RAMWR restarts the address counter on this controller rather than resuming it, which is the risk this entry records and would make DMA the mandatory fix rather than an optimisation. Two further details from the reference are worth having before touching pixels again: it sets `spics_io_num = -1` so the peripheral never drives the select, and CS is released only after a whole stream rather than per transaction, so the current driver's per-row CS pulse is a deviation worth revisiting if pixels come out wrong. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 29 COMMIT Unreleased 2026-12-13T12:30:49-07:00

#### Coming From:

Unreleased 93f5979

#### Purpose:

Find why the panel scans but stays black, by numbering the pins and checking the tearing-effect proof itself rather than trusting it.

#### Outcome:

Two defects were found and fixed and the glass has not yet been looked at, so this entry records instruments and routing rather than a result. The first was found by dumping the SPI3 peripheral and every panel pin, which is the technique the source project used for the same class of fault: pins 38, 40, 42 and 45 each carried their SPI3 matrix signal (68, 66, 70 and 69), but **pin 39, which is the panel's D1, read `out_sel=256 enabled=0`** -- routed to the plain-GPIO selector with its driver off. That is the consequence of calling `with_miso`, which enables the pad's input path only, while a quad *write* drives all four data lanes. `with_sio1` does both directions and the bound on that parameter had to change from `PeripheralInput` to `PeripheralOutput` to allow it; after the change the pin reads `out_sel=67 enabled=1` and all five pins now carry SPI3 signals. The second was a test of this entry's own proof rather than a fix. Entry 28 concluded from the tearing-effect line that the panel had accepted the init table, but the source project records that a powered panel can light with no code raising its rail, so TE could in principle report power rather than a running controller. A `SEND_INIT` constant was added and set false, leaving reset and nothing else, and the probe then read **0 edges**, against 32 to 34 with the table sent. TE therefore does report a running controller, and entry 28's conclusion stands. A third change came out of the same reasoning: the previous cycle had sent the pixel payload on one lane as a diagnostic, and that was wrong on its own terms, because `0x32` is the QSPI write opcode and the controller does not accept a single-lane payload for it. The payload is quad again and D1 is now driven, which is the combination neither earlier attempt had -- single-lane payload with D1 enabled, or quad payload with D1 disabled. The card, the PMU, the expander, Wi-Fi and rnsh all remained healthy across these builds and the panel still counts TE edges, so nothing regressed. The image is 2572320 bytes with sha256 beginning `fb2ebc23`, written at `0x20000`. User Test is NOT RUN because the operator has not reported on this build, and this entry deliberately does not claim the display works. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: twenty-nine of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one eligible path, and allowed Status values.

#### Next Steps:

The operator's report on the glass is the next step, and since this build is the first to have both a quad payload and a driven D1 it is the first that can work. If six bands appear, the display path is proven and the remaining work is speed and the rest of the panel API: the 64-byte FIFO tile loop costs a full frame per repaint, the reference firmware streams 16384-pixel chunks over DMA, and the measured figure there is about 101 ms for a 320x400 frame at 40 MHz. If it is still dark, the next instrument is the clock self-test the source project used, which answers whether the peripheral reaches the pad without any device responding: set FUN_IE on the clock pad so its input buffer sees its own output, run a transfer, and count transitions on that pin's own input register, where zero edges means the peripheral is not driving the pad at all. That test has not been run here because a blocking transfer leaves no window to sample in, and running it needs either a DMA transfer that can be sampled while in flight or a bit-banged transaction; a bit-bang is the fallback the source project itself fell back to for I2C on this board. One more difference from the reference is worth closing regardless of the outcome: the reference holds chip select low across a whole pixel stream and releases it once, where this driver pulses it per 32-pixel tile, and although the reference also pulses it around each register write, whether the controller tolerates a release inside a pixel stream is not established. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 30 COMMIT Unreleased 2026-12-13T12:39:41-07:00

#### Coming From:

Unreleased e935753

#### Purpose:

Stream a row the way the reference firmware does, with one window, one RAMWR and continuation transfers that carry no command or address, and record that the glass is still dark.

#### Outcome:

The glass is still dark and this cycle did not fix it, so the entry records a corrected transfer shape and a stopping point rather than a result. The change was the last structural difference between this driver and the one that works on this board: the reference sets the window once for a whole row, enters memory-write mode once, and then holds chip select low while the row streams, with every piece after the first carrying `VARIABLE_CMD | VARIABLE_ADDR` -- no command and no address. This driver had been re-sending `0x32` with the `0x002C00` address for each 64-byte piece, which re-enters memory-write mode and restarts the address counter at the window origin, so each piece overwrote the pixels the previous one had written. That is now the reference shape, using `Command::None` and `Address::None` for the continuations, which is what those flags compile to. The panel still reports 32 tearing-effect edges, which is the same count as before, so the change neither broke the init path nor produced visible pixels. Something worth recording because it was nearly missed as evidence: the glass showed a stale Escapement frame when this port started and is now uniformly dark, and a dark uniform screen is not the same as a screen that was never written -- if the previous frame was erased rather than simply never replaced, then the init table, display-on and brightness are all reaching the controller and only the pixel payload is not, which would put the fault squarely in the data phase rather than anywhere upstream. That observation has not been confirmed with the operator and is recorded as a lead, not a conclusion. Five builds have now gone to the watch on this fault and none produced pixels, and the guesses that felt most likely -- the rail, the expander gate, the lane widths, the missing RAMWR op, the D1 routing -- have all been either refuted by measurement or fixed without effect on the glass, which means the remaining fault is somewhere the record does not yet describe. The image is 2572384 bytes with sha256 beginning `4dccf45f`, written at `0x20000`. User Test is FAIL: the operator reports the glass dark, which is the observation this cycle ends on. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirty of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one eligible path, and allowed Status values.

#### Next Steps:

Guessing has stopped paying and the next step should remove the uncertainty rather than probe it again. Two facts would settle this and neither needs another speculative build. The first is whether the panel's previous image disappeared when this port first initialised it -- if it did, everything up to the pixel payload is proven and the work is confined to the data phase; if the glass has been dark since the very first build regardless, then the init is not landing the way the tearing-effect count suggests and that count needs re-examining. The second is a transaction the port can observe directly: the source project's clock self-test, which sets FUN_IE on the SCLK pad so its input buffer reads its own driven level, runs a transfer, and counts transitions on that pin -- zero edges proves the peripheral never reaches the pad, and that has never been run here. A blocking transfer cannot be sampled while it runs, so this needs either a DMA transfer sampled in flight or a bit-banged transaction, and bit-banging is the fallback that project itself used for I2C on this board. If neither settles it, the honest recommendation is to bit-bang the entire panel bring-up on plain GPIOs at a low clock, which removes esp-hal, the GPIO matrix and the phase-width question in one move at the cost of speed for a static image. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: FAIL

---

## 31 COMMIT Unreleased 2026-12-13T12:55:03-07:00

#### Coming From:

Unreleased edd82f0

#### Purpose:

Move the pixel path off the QSPI opcode onto the standard MIPI DCS memory write, and hold chip select across a command and its payload instead of around them separately.

#### Outcome:

Two changes, one of them a real bug in the change made minutes before it. The operator reported that the glass has been dark since a reboot taken to fit the SD card, which was before any display driver existed in this port, so there is no baseline on which this panel has ever worked under EspressoWatch and nothing about the dark state can be attributed to the driver's correctness either way; that fact is now recorded because two entries had been reading the dark glass as evidence about the init path. The first change abandons `0x32` for the pixel path and uses `0x2C`, the standard MIPI DCS MEMORY_WRITE command, which takes a plain command byte, no address phase and single-lane data. `0x32` is the QSPI write opcode and requires four-lane framing to be exactly right, and across several attempts it has never produced pixels here; `0x2C` removes lane widths and the address phase from the pixel path entirely. The second change is a defect introduced by the first and caught before it was reported as working: `0x2C` is not a mode-setting register write that a later transfer can pick up from, it is the memory-write instruction itself and its data has to follow inside the same chip-select burst, so releasing the select between them discards the payload -- which the earlier version of this same edit did by bracketing the command in its own select pulse and then re-asserting for the data. The row is now written in one select window: command, then every data chunk, then release. The panel still reports 32 tearing-effect edges on this build, the same as before, and a transitional build using `0x2C` with the split select window reported 8, which is at least consistent with the select handling mattering. The glass has not been looked at yet, so no claim is made that pixels appear. The image is 2572064 bytes with sha256 beginning `891addac`, written at `0x20000`. User Test is NOT RUN because the operator has not reported on this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirty-one of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one eligible path, and allowed Status values.

#### Next Steps:

The operator's look settles this build, and the split is clean: pixels mean the QSPI opcode was the problem and the driver should stay on `0x2C`, while a dark glass means the fault is upstream of the opcode and the next instrument is the one this log has twice deferred. That instrument is the clock self-test from the source project: set FUN_IE on the SCLK pad so its input buffer reads the level the peripheral drives, run a transfer, and count transitions on that pin, where zero edges proves the peripheral never reaches the pad. A blocking transfer cannot be sampled while it runs, so either a DMA transfer sampled in flight or a bit-banged transaction is required, and if the self-test also fails then bit-banging the entire bring-up on plain GPIOs is the right fallback rather than another register theory: it removes esp-hal, the GPIO matrix and the phase-width question at once, at a speed cost a static image can afford. One fact would narrow all of this and is worth asking for explicitly: whether the panel ever showed anything under any build of this port, since the operator's report suggests it has not. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 32 COMMIT Unreleased 2026-12-13T13:01:57-07:00

#### Coming From:

Unreleased 6fa65bd

#### Purpose:

Drive the panel by bit-banging plain GPIOs instead of through the SPI peripheral, so that whether the bytes reach it stops depending on any driver configuration.

#### Outcome:

A bit-banged bring-up now runs to completion on the watch: `kernel/src/drivers/co5300_bb.rs` claims GPIO 40 for the clock, 38 for data, 41 for chip select and 37 for reset as plain outputs, sends the reference init table, sets a window at `67..386 x 45..444` and sends a full 320 by 400 RGB565 frame, all reported by the boot log with no fault. The number is the only testable part without eyes on the glass, and it is right: 67 is the 45-pixel drawable origin plus the 22-column offset between the controller's RAM and the visible glass. Nothing about this path touches esp-hal's SPI, the GPIO matrix's SPI signals, DMA, or any command and address phase width -- four pads are driven high and low in the order the protocol requires, in SPI mode 0 with the data line set while the clock is low. That matters because every previous attempt depended on the peripheral emitting phases correctly, which no return code from a write-only panel can confirm, and eight builds on that dependency produced nothing. `main.rs` no longer calls the SPI driver at boot; the driver is left in the tree for a rebuild once the wire is known to work, and the earlier `co5300.rs` is untouched rather than deleted. What this cycle does not establish is whether the glass shows anything: the panel never acknowledges, so completion of the sequence is not evidence of a picture, and the operator has not reported on this build. Two outcomes are possible and they mean opposite things. Bars mean the fault was in the SPI path all along, and the wire is now known good. A dark glass with the pins toggled by hand means the panel is not receiving commands at all, which puts the fault upstream of any transfer code -- the rail, the reset line, the expander gate, or the connection to the glass -- and makes further driver work pointless until that is settled. The image is 2567136 bytes with sha256 beginning `587e3d4d`, written at `0x20000`. User Test is NOT RUN because the operator has not reported on this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirty-two of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, three eligible paths, and allowed Status values.

#### Next Steps:

The operator's look decides between two very different next cycles and both are cheap from here. If bars appear, the display path is proven and the work is to rebuild the driver on the SPI peripheral with a known-good wire as the reference, and then to move the frame by DMA because the bit-banged rate is seconds per frame and only suits a static image. If the glass is dark even though plain GPIOs stepped through the whole sequence, then no amount of driver work will help and the next step is electrical rather than programmatic: confirm the panel's rail is actually present at the module rather than only reported by the AXP2101, confirm the reset line reaches the panel rather than only being driven, and check whether the expander's P07 is gating the panel's supply in series with the PMU rail rather than instead of it. One measurement would settle the last of those and has not been made: read P07's input register on the expander and confirm the pin's own level, not just its latch. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300_bb.rs
- kernel/src/drivers/mod.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 33 COMMIT Unreleased 2026-12-13T13:14:40-07:00

#### Coming From:

Unreleased 5fc8421

#### Purpose:

Establish whether the dark glass is a hardware fault or a firmware one, and act on the answer.

#### Outcome:

The panel is healthy and this port has never driven it. A full restore of `working-2026-12-07-ssh-shell-arena.bin` -- the last TinyDesk image, which uses its own CO5300 driver on the same glass -- brought the desktop up and the operator confirmed it displays correctly, so the panel, its ribbon, its rails and its reset line are all good and every dark result recorded from entry 26 onward is a property of this port's firmware. That test should have run before the second build rather than after the ninth, and the nine builds spent on register theories were spent on a question a single restore answered. The restore also broke this port's boot in a way worth recording: the TinyDesk image carries an ESP-IDF 5.3.1 bootloader at `0x0`, and that bootloader will not start an image without an app descriptor, which this kernel's output does not carry -- the board went silent with no output at all on a hard reset. Writing the node's ESP-IDF v5.1 bootloader back at `0x0`, this project's `partitions.bin` at `0x8000` and the kernel at `0x20000` restored a booting system, and its console works because that bootloader logs to USB Serial/JTAG. Anything that restores a TinyDesk image must therefore restore a bootloader too, or the watch appears dead. With the system booting again the bit-bang driver ran unchanged except for its pixel framing, which now uses the opcode the working firmware uses: `0x32` followed by the 24-bit address `0x002C00` rather than `0x2C` alone. `0x2C` is the MIPI DCS memory-write command and ought to be equivalent, but the firmware that demonstrably drives this panel does not use it, so its framing was adopted. The sequence reported `pins claimed`, `init sequence sent`, `window set 67..386 x 45..444` and `frame sent (400 rows)` with no fault, and the partition table change also cost a full espfs reformat, which is why the first capture after flashing showed the boot stopping at the flash line and a later one showed it complete. The glass has not been looked at on this build. The image is 2567168 bytes with sha256 beginning `3864e429`, written at `0x20000`. User Test is NOT RUN because the operator has not reported on this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirty-three of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one eligible path, and allowed Status values.

#### Next Steps:

The operator's report on this build decides the next cycle. Bars mean the `0x32` framing was the difference and the bit-bang driver becomes the reference the SPI driver is rebuilt against; a dark glass means the fault is narrower than any of the nine attempts have assumed, and the next instrument is a read of the panel's own state rather than another write: the init table's `0x0A` and `0x0B` read-back registers would report whether the controller accepted the sleep-out and display-on commands at all, which nothing so far has asked because the panel's documentation in this project describes it as write-only. That description is the assumption to test next, not another guess about the transfer path, since the hardware has now been shown to work and the firmware's only unexamined premise is that the panel cannot be read. A second, cheaper step is to compare the exact byte sequence the working firmware emits against the one this driver emits by capturing both on a logic analyser, which this bench does not have but which the operator may be able to arrange. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300_bb.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 34 COMMIT Unreleased 2026-12-13T13:27:32-07:00

#### Coming From:

Unreleased 4230bfe

#### Purpose:

Find why bytes that reach the panel do not change the picture, by testing whether the panel's own pins actually drive.

#### Outcome:

The panel's reset line never moved, and that single fact accounts for every dark and every stale result in this log. A self-test that drives each pin high, reads the pad back, drives it low and reads again reports `pin 40: DRIVES`, `pin 38: DRIVES`, `pin 41: DRIVES` and **`pin 37: high->1 low->1 STUCK`**. GPIO 37 is the panel's RST, so the 200/300/200 ms reset pulse in every build since entry 26 has been a no-op: the pad is set low, stays high, and the controller is never reset. It therefore keeps whatever configuration and framebuffer the previous firmware left it in, which is exactly what the operator saw -- the TinyDesk image still on the glass, brightest where that firmware's framebuffer rectangle was, with its margins slightly darker, unchanged across a reboot and unchanged by a build that sent a single solid colour over the whole field. The operator's reading of that was correct and this agent's was not: entry 33 called those pixels progress, and they were the old picture. Two conclusions follow and they are both uncomfortable. Ten builds were spent on transfer protocol -- lane widths, opcodes, address phases, chip-select timing, GPIO-matrix routing, DMA versus FIFO -- when the panel was never put into a known state and none of those experiments could have been interpreted correctly, because every observation was a write to a controller that was still running somebody else's init. And the diagnostic that settled it took four lines and should have been the first thing run once a build reported success against a write-only device. The remedy applied here does not depend on the pin: MIPI DCS `0x01` is SWRESET and resets the controller over the bus, with the 120 ms settle the reference allows, and it is sent before the init table. The bit-bang driver now also prints the pin self-test on every boot so a future cycle cannot repeat the assumption. What is not yet established is why GPIO 37 does not drive; the pad is configured as an output through the same path as the other three, and on this part GPIO 33 to 37 are the octal-PSRAM pins, so one plausible cause is that the flash or PSRAM controller holds the pad at a level the GPIO matrix cannot override, which would make the pin unusable rather than merely misconfigured. That is recorded as a lead, not a conclusion. The image is 2567712 bytes with sha256 beginning `5ff5674e`, written at `0x20000`. User Test is NOT RUN because the operator has not reported on this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirty-four of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one file, and allowed Status values.

#### Next Steps:

The operator's report on the SWRESET build decides the next cycle. Bars in six colours mean the reset was the whole fault, and the display path is then proven and the work moves to rebuilding it on the SPI peripheral and to DMA. The old image persisting unchanged means SWRESET does not reach the controller either, which would contradict the tearing-effect evidence that init lands, and the next step would be to establish what the previous firmware leaves configured and to reproduce that state rather than reset it -- the reference firmware's own documented behaviour is that the panel lights after a warm reboot with no code raising its rail, which suggests it does not reset the controller every boot either. Whatever the outcome, the pin self-test should be the first instrument on any future board bring-up, not the eleventh, and it belongs beside the clock self-test in the port's tools rather than inline in a driver. Separately, GPIO 37 being undrivable is worth one investigation of its own because a reset that cannot be driven is a hazard for any later work that assumes a cold panel: the check is whether forcing its IO_MUX function and enable from a register dump changes the pad's level, the same way the panel's other pins were verified. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300_bb.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 35 COMMIT Unreleased 2026-12-13T13:32:17-07:00

#### Coming From:

Unreleased 5b6904f

#### Purpose:

Settle whether the panel's reset pin is genuinely stuck, and find the colour fault behind a screen that shows bars but never the colours that were sent.

#### Outcome:

Entry 34's conclusion was wrong and the instrument that produced it was at fault, not the pin. Reading GPIO 37 through this kernel's own `gpio::read` reported it stuck high and that reading was taken at face value; reading the same pad through raw registers on the same boot reported `in1=0x00009c96 level=0 oe=1 mux=0x00001a00 mcu_sel=1 fun_drv=2 slp_sel=0`, which is a pad with its output enabled and its level genuinely low. The reset pulse has therefore been reaching the panel all along, and the self-test that said otherwise is itself the defect: `gpio::read` returns a stale or wrong level for pin 37 while the register behind it says the pad is driving. That is recorded as an open defect in the pin reader rather than in the panel, and the self-test's verdict string is not to be trusted until it is fixed. With the reset ruled back in, the operator's description of the glass supplied the actual fault: a build that sent **one solid colour, pure red** produced the same picture as the six-bar build, described as brighter green across the drawable rectangle and slightly darker at its edges. One uniform colour across the framebuffer area is the correct shape for a solid fill, so the geometry, window and reset are all working and only the value is wrong -- red `0xF800` arriving as `0x00F8`, which is dark green. Those are the same two bytes assembled in the opposite order, so this controller takes the byte it receives **first** as the high byte. The source project's note that the panel wants the low byte first describes the ESP-IDF peripheral, which reverses bytes as it shifts them out; it does not describe the order on the wire, and bit-banging sends bytes exactly in the order written. The pixel path now sends the high byte first, and the six-bar pattern is restored so a wrong order stays visible by name rather than as a single ambiguous colour. What is not yet established is whether the glass now shows six correct colours; the operator has not reported on this build. The image is 2568256 bytes with sha256 beginning `44c6ce17`, written at `0x20000`. User Test is NOT RUN because the operator has not reported on this build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirty-five of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, one file, and allowed Status values.

#### Next Steps:

The operator's report on this build tells the next cycle in one line. Six named colours in order means the display works end to end and the remaining work is speed and the rest of the API: the bit-banged rate is seconds per frame and suits a static image only, so the next move is to rebuild on the SPI peripheral with the wire shape now known good, and then to move frames by DMA. Colours present but in the wrong order or shade means the byte swap is right and the RGB565 bit layout differs from the standard, which the six-bar pattern shows directly. And unchanged bars or no change at all would mean the pixel writes still do not land, in which case the next instrument is one the log has never used: read one of the controller's own read-back registers, such as `0x0A` and `0x0B`, which would report whether the panel answers at all. That question was never asked because this project's records describe the panel as write-only, and the working firmware on this same board proves something on that bus responds. Two defects are now owed in their own right and should not be folded into display work: `gpio::read` returns a wrong level for pin 37, which invalidated a whole cycle's conclusion and would do so again; and the pin self-test needs to stop reporting a verdict from a reader that can be wrong, or at least to print the raw register beside it so the two disagree in front of the reader rather than silently. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, `drivers::gps::submit_time` needs a UART-backed driver, the RTC at `0x51` is reachable and undriven, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300_bb.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 36 COMMIT Unreleased 2026-12-13T13:56:26-07:00

#### Coming From:

Unreleased 92f5f01

#### Purpose:

Send the pixel payload on four lanes, which is what the QSPI write opcode requires, and get an image on the watch's glass.

#### Outcome:

The display works. The operator reports six bands in the drawable rectangle in the correct order -- red, green, blue, white, black and grey, top to bottom -- with the light green outside that rectangle unchanged, which is the previous firmware's chrome sitting in the margins this driver never writes to. The fix was the lane count and nothing else: the pixel payload now goes out on four lanes, two bits per lane per clock, high nibble first. Reaching it took a comparison rather than a theory, and the comparison is worth recording because it is what the previous sixteen builds lacked. Sending `0x32` on one lane produced uniform green; sending `0x2C` on one lane produced black; sending nothing but the init sequence also produced black. Those three together say that `0x32` is the correct opcode because it demonstrably wrote something, that its data phase is quad because a single-lane stream was sliced into nibbles and reassembled into nonsense, and that the init path was never at fault because it clears the panel on its own. The two builds that came before this one had been read as failures of the opcode when they were failures of framing. Several things in this cycle were false leads and belong in the record so they are not repeated. The GPIO 37 self-test said the reset pad was stuck; raw registers on the same boot said `in1=0x00009c97 level=0 oe=1`, which is a driven pad, so `gpio::read` returns a wrong level for that pin and the self-test's verdict string is untrustworthy. Tearing-effect edges were taken as proof that our init landed, and they were not: the panel had never been reset at that point, so it was still emitting TE because the previous firmware had enabled it, and a later control with the init table suppressed read zero only because that build happened to leave TE off. The single observation that carried the most information was the operator's description of what a one-colour build looked like, which identified a byte-order error that no return code could have shown. The bit-bang driver remains in the tree as the proven reference; `kernel/src/drivers/co5300.rs`, the SPI version, is still present and still does not work, and is now the obvious thing to rebuild against a known-good wire shape. The image is 2568464 bytes with sha256 beginning `e9c9087c`, written at `0x20000`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirty-six of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, two files, and allowed Status values.

#### Next Steps:

The display path works but it is slow and narrow, and both are the next work. Speed first: bit-banging four lanes takes seconds for one 320x400 frame, which is acceptable for a bring-up pattern and useless for anything that repaints, so the drive is to rebuild `co5300.rs` on the SPI peripheral now that the wire shape is known -- quad command `0x02` with a single-lane 24-bit address for registers, `0x32` with `0x002C00` single-lane then a four-lane payload for pixels, chip select held across a stream, and the byte order high first. Second, the driver only paints whole rows of one colour, so a text or framebuffer interface needs a rectangle blit and a way to hand it pixels from userland, which is a design question the node answered with a panel console and this board will have to answer differently because the glass is a different shape. Two defects found here are owed in their own right and should not be folded into display work: `gpio::read` returns a wrong level for pin 37, which produced a full cycle of false conclusions, and the real-time clock at `0x51` and the GNSS on UART1 remain undriven, so wall time still depends on the network. Carried and unchanged: the systimer tick still reports 1 for the whole session so nothing preempts, the node's bootloader is a working arrangement rather than a decision, and the reference library still carries the node's records rather than this board's.

#### Files Modified:

- kernel/src/drivers/co5300_bb.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 37 COMMIT Unreleased 2026-12-13T14:00:20-07:00

#### Coming From:

Unreleased 77e00ed

#### Purpose:

Bring the README and the reference library up to what this board actually is, because both still described the retired Waveshare board that this project stopped targeting.

#### Outcome:

Both documents now describe the T-Watch Ultra, and every claim in them was either measured this session or marked as not verified here. The reference library had been carrying the node's board records since the project was seeded, flagged as owed across twenty entries; that debt is paid. Sixteen records were rewritten in place and each ends with a revision note saying what it previously said, which is what the file's own rules ask for rather than retiring ids the routing table cites: `BRD-001` to `BRD-006`, `SOC-001` and `SOC-002`, `FLS-001` to `FLS-003`, and `DEV-001` to `DEV-005`. One record was retired, `DEV-006`, which described the BMP581's register order -- that part is fitted to the other board and has no successor here, so its id is in the retired table with a note that its text is in git history. The topic catalog, the active routing table and the fast lookup index were rewritten with them, since all three are keyed by record id and their questions were about pins and parts this board does not have. Four facts the library now carries were established only in this session and could not have been written from the node's records: that the PSRAM is QUAD and the octal feature does not find it, that the instruction-bus window must be `0x43800000` because `0x42800000` belongs to the data cache's own PSRAM entries, that a CO5300 register write is single-lane command and address with only the pixel payload quad, and that the panel's D1 has no IO_MUX function and must be routed as an output or a four-lane payload arrives with one lane dead. The records parse as YAML, 77 of them, no duplicate ids, every required field present, all citing sources. The README was updated in seven places and the changes are of two kinds. Descriptive sections were corrected to this board: the title and badges, the hardware table with the panel, touch, PMU, expander, RTC and bus assignments, the flash layout, the memory map with the new instruction-bus base and QUAD PSRAM, the device table, the build and flash recipe with the `RUSTC` and linker `PATH` requirements, and the userland count from 210 to 220 which the boot log states. Claims that are no longer true were qualified rather than deleted: the panel console is marked as designed on the previous board and unreachable here, `rgb0` is marked as not initialised because GPIO 38 is a display lane on this watch, and the long list of previously fixed issues is retitled as fixed on the previous board with a note that most have not been re-verified here. A new status section replaces the old one and is deliberately plain about limits: it lists what was exercised on the watch with the evidence, names five open defects including the frozen systimer tick and the missing framebuffer interface, and has a section listing subsystems that build but are unproven on this board rather than implying they work. The host suite was run rather than quoted and reports 619 passing across 10 harnesses, replacing the 553 the document claimed. Two README figures were left alone on purpose: the changelog entries for 0.1.0 and the release before it record what was true when they were written, including the 210-binary and 255-test figures, and editing history to match the present would make the changelog worthless. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: thirty-seven of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified because a documentation cycle changes no engineering file, and allowed Status values with `N/A` for every stage.

#### Next Steps:

The documents now match the board, so the next work is the code paths they describe. The systimer tick is first and is a one-build problem: nothing preempts, which is a hazard for anything that spins, and the discriminating test is to re-arm the periodic alarm from software and see whether the second tick arrives. Then the display: `co5300.rs` rebuilt on the SPI peripheral against a wire shape that is now known good, a rectangle blit and a framebuffer interface behind it, and DMA because the bit-banged path is seconds per frame. The reference library still needs the watch's LoRa, NFC, GNSS, speaker and IMU facts entered when those parts are driven; at present they are recorded only as wiring, from the schematic and the TinyDesk port, and this project names no record for them. Two smaller items are owed: the wrong level `gpio::read` returns for GPIO 37, which invalidated a cycle's conclusion and would do so again, and a decision about whether the littlefs region should become a row in `partitions.csv` rather than an unallocated gap.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 38 COMMIT Unreleased 2026-12-13T14:13:17-07:00

#### Coming From:

Unreleased 24b29e7

#### Purpose:

Settle whether the systimer tick is frozen, since that was the first open defect on this board and it could not be confirmed or denied from anything the board reported.

#### Outcome:

The tick was never frozen. It runs at 100 Hz and the scheduler preempts, and the reason nobody could tell was that the two files anyone would read to check -- `/proc/interrupts` and `/proc/stat` -- were fabricated from uptime. The systimer line was `uptime_ms / 10`, the UART and WiFi and PWM lines were `uptime_ms / 5 + 42`, `uptime_ms / 2 + 100` and `uptime_ms / 10`, the cpu split was user `ms / 10` with system `user / 2` and idle `ms * 3 / 10`, `ctxt` was `user * 2`, `intr` was `0`, and `btime` was the literal `1700000000`; `/proc/loadavg` was the string `0.04 0.02 0.01`. Every one of those prints what a healthy machine prints no matter what the machine is doing, so the file asserted a 100 Hz tick during exactly the period the tick was believed dead, and the belief survived because nothing contradicted it. The first measurement taken through the fabricated counter reproduced the fiction precisely -- 364 ticks against 3643 ms, 2249 against 22483 ms -- which is the tell: a ratio that is exact to three digits at every sample is a property of the formula, not of the hardware. The counters were replaced before anything else was concluded. `kernel/src/scheduler/mod.rs` now counts ticks that land on the idle task and increments a switch counter at the single point where the outgoing frame is replaced, and the procfs arms report `timer::ticks()`, that idle count, that switch count, the watchdog's real feed count and a boot time computed as wall clock minus uptime. With real numbers, the tick measures 705 interrupts across 7046 ms of idle console time, which is 100.07 Hz, and a second sample 32 s later gives 3206 across 32099 ms, or 99.88 Hz. Preemption was then tested with something that cannot yield: `factor 30000000000000029` in the background, a 17-digit prime that holds the userland loop in trial division without a single syscall, and the console answered `echo ALIVE`, `cat /proc/tasks` and `sleep 5` while it ran, with the tick holding 101.0 Hz across that window. That disproves the documented claim outright, and both places in the README that carried it now carry the measurement instead. What the counters did find is the opposite defect: 235704 context switches across 7046 ms, 33400 per second, with `/proc/loadavg` reporting 5.00 and `idle_ticks` reporting 0, so five tasks -- `heartbeat`, `net`, `panel`, `init` and the console `sh` -- sit permanently in the ready queue polling with `yield` rather than blocking on an event, the idle task is never scheduled, and the CPU never sleeps. On a watch that is a battery and thermal problem and it is the real one, but it is not the frozen tick and it is not preemption. One artefact was chased and rejected on the way: ratios sampled in the first seconds of boot read 58, 71 and 85 Hz and look like a tick losing interrupts, but interrupts are disabled from before `timer::init()` until the scheduler starts, so the first ~1.7 s services no ticks at all and the deficit is a fixed offset in the sample, not a rate. An earlier reading of 80 Hz was my own fault: pyserial raises DTR and RTS together when it opens the port, which resets the chip, so three measurements were silently taken across reboots; a raw `termios` open that never touches the modem lines does not reset it and uptime continues across the connection. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at thirty-eight of a permitted hundred entries with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values. `API-014` was added to the reference with its topic-catalog and routing entries, and the record set still parses as YAML at 78 records with no duplicate ids.

#### Next Steps:

The measured defect is that nothing ever idles, and it is now a defined piece of work rather than a suspicion. Each of the five polling tasks needs a real wait: the console needs to block on input readiness rather than spin for it, the heartbeat on a timer, `net` on a link event, `panel` on its own source, and `init` on a child or a signal. The acceptance test is `idle_ticks` advancing on an idle console and the switch rate falling from 33,000 per second to something proportional to the event rate, which the counters added this cycle can now show directly. Two smaller items are owed from the same session: `sleep` in userland busy-yields by design and should block once a blocking wait exists, and `/proc/stat` still reports system time as zero because only idle-versus-busy is distinguished, which is honest but coarse.

#### Files Modified:

- kernel/src/fs/procfs.rs
- kernel/src/scheduler/mod.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 39 COMMIT Unreleased 2026-12-13T14:28:41-07:00

#### Coming From:

Unreleased 9ae4991

#### Purpose:

Make the CPU sleep when there is nothing to do, which entry 38 identified as the real defect behind a machine that never idled.

#### Outcome:

The machine idles now, and the change that did it was smaller than the diagnosis suggested: the tasks were not busy, they were merely still runnable. `yield_now` does not wait. Five kernel tasks waited by looping on `uptime_ms()` and yielding — `heartbeat` in `sleep_ms`, the net task's poll loop, the panel task's idle branch, the association retry, and the console shell's empty-read path — and two userland programs did the same: `sh` yielding on a read that returned nothing, and `init` calling a `libc::sleep_ms` built the same way. A yielding task stays in the ready queue, so `policy::next_ready` always has a candidate, the idle task is never selected, and since the idle task is the only path to `waiti 0` the CPU never slept. What replaced it is a deadline queue in `kernel/src/scheduler/mod.rs`: `SLEEPERS` holds `(absolute tick, tid)` pairs, `sleep_until_tick_noswitch` parks the caller and `block_current_noswitch` takes it out of the ready queue, and `tick()` calls `wake_sleepers` to put due tasks back through `unblock_task`. The conversion used 50 ms slices in the heartbeat so a 90 ms button press is still caught, one tick in the net, panel and shell loops, and the scan retry's existing 50 ms interval became a real sleep instead of a yield loop. Three correctness details were not free and are worth naming, because each was a way to hang the machine. A syscall handler cannot use `sleep_ms` as written, because it ends in `yield_now` and that re-enters dispatch, which is the hazard `API-008` records; `sys_sleep` therefore calls the `_noswitch` form and lets NEED_RESCHED carry the switch out at syscall exit, the same shape `sys_wait` uses. `wake_sleepers` must be called outside `with_sched`, because it takes SLEEPERS and then SCHED through `unblock_task` while the sleep path takes them in that same order, so nesting it under SCHED would be the single place taking them backwards. And the push onto SLEEPERS has to happen under the same guard as the block, because `unblock_task` no-ops on a task that is not Blocked, so a wake arriving between them is discarded and the task sleeps until a tick that has already passed. Userland needed a new syscall for this and got one: `Sleep = 50`, appended after `Umask = 49` so no existing number moved and every binary built against the old table still calls the right thing. The ABI has been extended twice before, from 30 to 48 and from 48 to 50, so this is the established way to add a call here rather than a break. `libc::sleep_ms` now issues it, `sh` sleeps ten milliseconds on an empty read instead of yielding, and the `sleep` binary does the same. Measured on the watch before and after, idle console, in 15 to 17 second windows: 33,400 context switches per second became 545, `idle_ticks` went from never advancing to 1704 of 1707 ticks, and the tick itself stayed at 99.99 Hz, so idleness was not bought with timer accuracy. Functionality was checked rather than assumed. `time sleep 2` reports 2.021 s real with 0.000 s user and system, which is the whole point of the change in one line; `uname -a`, `ls /`, `ps` and `cat /proc/tasks` all answer; and `/proc/tasks` shows every periodic task blocked with idle doing the switching, which is what an idle machine should look like. A residual defect was found and is recorded rather than hidden: a `wifi scan` that never completes leaves the scan path polling, and afterwards loadavg climbs to 6 and `idle_ticks` stops advancing until a reset. That path is driven by the shell command's own timeout rather than a deadline and is the one poll loop this cycle did not convert. Two measurement mistakes were made and corrected on the way, both worth recording because both produced confident wrong conclusions: a `wifi scan` that had wedged the console turned out not to have wedged it at all, since the output arrived after my read window closed and a later probe showed the queued commands had all executed; and an earlier reading of the task table read transient states as if they were settled, which per-task switch counters then settled properly by showing three tasks incrementing in lockstep. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at thirty-nine of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values. `API-015` was added to the reference with its index and routing entries, and the set still parses as YAML at 79 records with no duplicate ids.

#### Next Steps:

The idle work is done; what follows from it is mostly about the scan path and about measuring rather than trusting. The `wifi scan` poll is the one loop still yielding, and it should block on the same deadline queue the others now use, with the completion signalled from wherever the scan result lands rather than by the shell spinning on a state variable. The board is also running on placeholder Wi-Fi credentials, so it is associated with nothing and SSH and Reticulum are unreachable: one `wifi connect yogurt <password>` writes the real credentials to NVS, which is where the boot path reads them, and until that happens the network half of the system is untested on this build. Beyond that, the display is still the bit-bang bring-up at seconds per frame and remains the largest piece of work on this board, and the sleep primitive now available makes a proper framebuffer pump easier to write, because a task that waits for a frame boundary can finally afford to.

#### Files Modified:

- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/wifi.rs
- kernel/src/fs/procfs.rs
- kernel/src/main.rs
- kernel/src/scheduler/mod.rs
- kernel/src/scheduler/task.rs
- kernel/src/shell/mod.rs
- kernel/src/syscall/handler.rs
- kernel/src/syscall/table.rs
- userland/apps/src/bin/sh.rs
- userland/apps/src/bin/sleep.rs
- userland/libc/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 40 COMMIT Unreleased 2026-12-13T16:22:43-07:00

#### Coming From:

Unreleased ec0ea30

#### Purpose:

Make `wifi scan` stop being able to keep the machine from idling, which was the one poll loop left after entry 39.

#### Outcome:

Both scan callers now block, and finding out why the first attempt was not enough uncovered a regression that entry 39 had introduced and that the measurements at the time could not see. The scan work itself is the smaller half. A scan is executed by the net task, which is where `controller.scan_n` runs and where the result actually lands, but both callers polled for it instead: the kernel builtin spun on `scan_state()` calling `yield_now()`, and `/bin/wifi` waited by calling `yield_now()` a hardcoded 80,000 times, which is a delay whose duration is a property of the scheduler rather than of the clock. Completion now signals an event. `kernel/src/scheduler/mod.rs` keeps an event table as a waiter list plus a per-event generation under one mutex, `wait_event_timeout` checks the generation and registers the waiter under that same lock so a completion arriving between the request and the wait is reported instead of awaited, and the waiter also registers a deadline in the sleepers so a scan that never answers cannot hang the caller. `wake_event` is called from the net task on both the done and the error path, because a caller that only woke on success would sit out its whole timeout on exactly the failure it most wants to report. The lock order is EVENTS then SLEEPERS then SCHED, and it is written into the source because a timed event wait holds all three at once while it parks. `/bin/wifi` now sleeps 50 ms between polls, which is 20 syscalls a second instead of 80,000 context switches. Then the regression. Verifying the scan on the board kept producing `[sched] current was 31 but the CPU is on 14's stack - correcting`, and `/proc/tasks` showed a `/bin/sh` and a child both permanently `ready` and neither ever finishing, with the child at roughly 1088 bytes of stack used, so it had never really run. Two tasks leaked per affected command. Bisection, not reading, found the cause: entry 38's firmware ran the same sequences and left a clean table with `/bin/sh` correctly `blocked`; entry 39's firmware wedged on the same sequences with `sched_repaired` at 2; and reverting exactly one line -- the `set_need_resched()` that entry 39 added to `unblock_task` -- removed the wedge while keeping all the scan work, with `sched_repaired` back to 0 across repeated commands, two scans and a background job. The line was an optimisation, since a woken task otherwise waits for the running task's slice to expire, and it turns out to have bought nothing measurable: 545 context switches per second and 99.8% of ticks on the idle task with it, 545 and 99.9% without. So it is removed and `unblock_task` only marks the task ready. The mechanism connecting the request to a stale current-task value is not proven and is written down as unproven rather than guessed at, with the reproduction sequence and the `sched_repaired` counter left in the source commentary for whoever revisits it. Measured after the change, with a scan and a background job on an otherwise idle console: 1705 of 1707 ticks on the idle task, 545 context switches per second, 100.0 Hz tick, which is indistinguishable from an idle machine that never scanned. Both scan callers were exercised and both return results, each finding the same access points, and the panel still comes up with its six bands on every flash. Two process mistakes are worth recording because both produced confident wrong conclusions. The first was taking a measurement through a fabricated counter, which is now twice in two entries: `wifi scan` "hanging" was the console's output arriving after my read window had closed, and the machine had executed every queued command. The second was inferring a task leak's shape from `/proc/tasks` snapshots alone, when the per-task switch counter added in entry 39 was what made the wedge legible -- a task switched thousands of times while never running. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values. `API-016` and `API-017` were added to the reference with their index and routing entries, and the set still parses as YAML at 81 records with no duplicate ids.

#### Next Steps:

The board now idles after everything it can currently do, so the remaining work is capability rather than behaviour. The largest is the display: `co5300.rs` rebuilt on the SPI peripheral against a wire shape that is known good, with a rectangle blit and a framebuffer interface behind it and DMA for the pixels, because the bit-banged path is seconds per frame and cannot become a console. Tied to it is the panel seat, which is where a watch actually needs a shell. On the network side the board is still running on the placeholder credentials, so it is associated with nothing; one `wifi connect` writes real credentials to NVS and would let SSH and Reticulum be exercised on this build, and `yogurt` is visible from the scan at around -40 dBm. Two smaller debts remain from the scheduler work: `/proc/stat` still reports system time as zero because only idle-versus-busy is distinguished, and the `vfs` blocking-acquire path in `kernel/src/vfs/mod.rs` still spins with `yield_now()` while waiting for a contended lock, which is the same shape this cycle removed from the scan path and would be worth converting to the event it now has available.

#### Files Modified:

- kernel/src/drivers/wifi.rs
- kernel/src/scheduler/mod.rs
- kernel/src/shell/commands/mod.rs
- userland/apps/src/bin/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 41 COMMIT Unreleased 2026-12-13T16:42:53-07:00

#### Coming From:

Unreleased acc8eff

#### Purpose:

Give the display a framebuffer that programs can draw into, carried over SPI instead of bit-banging, so the screen stops being a boot-time curiosity.

#### Outcome:

The panel now runs off a 320x400 RGB565 framebuffer in PSRAM and a full frame takes 43 to 44 ms instead of seconds. The transport was rewritten against the wire shape the bit-bang driver had already established and recorded in DEV-002 rather than against a datasheet, which is the only reason it worked on the first build: opcode `0x32` and address `0x002C00` on one lane, then the pixel payload on four lanes with the high byte of each pixel first. The payload is handed to the peripheral as plain RGB565 bytes and the peripheral performs the same nibble split that `quad_byte` did by hand. The whole stream stays inside one chip-select window, because a select edge is end-of-burst to this controller and re-issuing the opcode would restart it at the window origin; that costs 4000 transfers of 64 bytes per frame, the ESP32-S3 FIFO width, and still measures 43 ms. `fb.rs` was replaced outright: it had been a 128x64 one-bit stub inherited from the Waveshare board, carrying sixteen times less data in a format this panel does not accept, and it is now the real surface at 250 KiB allocated from the heap so it lands in PSRAM rather than in the 512 KiB of internal DRAM. Presenting is on demand and never on a timer, which was a deliberate choice rather than a stage: a watch whose panel repaints sixty times a second spends more energy on the glass than on the CPU that this project just taught to sleep. Verified that the two do not conflict -- with the panel up and a frame already presented the board still sits at 96.5% of ticks on the idle task with `sched_repaired` at 0. The client path is proven rather than assumed. `fbtest` was rewritten from a 128x64 assumption into the first real client of the primitive: it queries the geometry instead of hardcoding it, draws 400 rows through `/dev/fb0` at byte offsets, and calls `FBIO_PRESENT`, reporting 400 rows drawn in 50 ms and presented in 44 ms. That program knows nothing about SPI, the CO5300 or window registers, which is the property that makes the framebuffer a primitive rather than a driver detail, and it is the shape a watch face and a later emulator will both take. The buffer's contents were checked by reading it back through the device at the centre of each band and finding f800, 07e0, 001f, ffff, 0000 and 8410 in order. Two things were added while in the file because they belong to the same surface: `FBIO_SET_BRIGHTNESS`, since chip command `0x51` had been hardcoded to `0xFF` at boot and brightness is the other half of the power story now that the CPU idles, and `FBIO_GET_DRAWINFO`, because the drawable rectangle and the panel's full extent are no longer the same number and a client should not have to know that. The bit-bang driver is left in place and reachable behind a single constant in the boot path, deliberately: a write-only panel cannot confirm its own correct operation, so if this build is dark on the glass the fault is known to be in the transfer and the path that is known to draw is one line away. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty-one of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values. `DEV-007` was added for the framebuffer and its index and routing entries, and the set still parses as YAML at 82 records with no duplicate ids.

#### Next Steps:

The screen now has one buffer and no drawing primitives above it, and the next client is what will show which of those to build first. For the console, `panelterm` already does everything except put pixels on the glass -- it keeps a scroll ring, decodes ANSI and drives a text grid -- but it draws through `st7789`, which is the other board's panel, so it needs redirecting onto `fb.rs` and a font blit to go with it. For a watch face, the useful draw surface is rectangles and text and nothing else, which is the same small set, so a 2D helper with fill-rect, blit and glyph draw serves both and should come before either. Double buffering stays deferred until something animates; the tear it would fix needs movement to be visible. Two things worth doing at the same time: the present path has no tearing control, and the TE line on GPIO 6 is armed by the init sequence and currently unused, so it is the cheap route to vsync later; and `FBIO_SET_BRIGHTNESS` exists but nothing reduces brightness on idle, which is now the largest remaining power draw on the board.

#### Files Modified:

- kernel/src/drivers/co5300.rs
- kernel/src/drivers/fb.rs
- kernel/src/main.rs
- userland/apps/src/bin/fbtest.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 42 COMMIT Unreleased 2026-12-13T17:05:26-07:00

#### Coming From:

Unreleased 4ff3e2d

#### Purpose:

Give userland a real drawing layer on top of the framebuffer, so a watch face or an emulator can draw shapes and text without implementing 2D graphics, and find out what that layer costs on this board.

#### Outcome:

Drawing works end to end and the measurement that came with it changed the plan. `embedded-graphics` 0.8 with default features off builds and links for this board, is `no_std` and needs no allocator, and adds about 2 KB to a binary that uses it. `userland/libfb` turns `/dev/fb0` into a `DrawTarget` over it, so programs get rectangles, lines, circles, arcs, triangles, polylines, clipping and monospace fonts without writing any of them and without knowing the panel exists; that is roughly 350 lines, against the whole 2D stack the alternative would have cost, and it is the same layer the console and a later emulator both need. `fbdraw` is the reference client: a scene of filled and stroked rectangles, a circle, a triangle, eight lines and three strings, drawn with the standard API and presented in one call. It renders correctly, which was checked by reading pixels back at five chosen points rather than by looking at it: the background band reads 0841, the thin rectangle's stroke ffff, its empty interior 0000, the filled rectangle's body 001f and a cyan line 07ff, and a glyph row showed ffff strokes on the 0841 band so text goes through the same coalescing path. The numbers are the useful part and they are not what the earlier plan assumed. The scene draws in 105 ms and presents in 43 ms, and the breakdown says the clear alone is 49 ms of that: 400 row writes, so about 120 microseconds each. A bench that separates the two halves of a write gives about 22 microseconds per syscall at any size and about 95 microseconds for 640 bytes, which puts the copy into the framebuffer at roughly 8.6 MB/s. The copy dominates, not the bus. Presenting the whole 250 KiB frame costs 43 ms and DMA would take it to about 15, so the DMA work proposed last cycle would improve a full redraw by a fifth; a shared mapping of the frame into a process would remove both the per-call overhead and the copy, which is a much larger win and is what animation actually needs. That revision is recorded rather than quietly dropped, because the recommendation it replaces was made before there were numbers. Three things were fixed on the way that are worth naming. The first version of the seek elision recorded the descriptor offset as unknown after every write, which made the fast path unreachable and left a full-screen fill at two syscalls per row; the offset has to be taken from what `write` returned. `fill_contiguous` was first written with a counting pass that computed nothing and was discarded, which is exactly the kind of code that survives review by looking plausible, so it was rewritten around the distinction that actually matters -- the source rectangle sizes the colour iterator, the visible rectangle sizes the writes, and conflating them shears an image that hangs off the screen edge. And the build needed a record of its own: a userland binary exists only if its name is in the `APPS` array in `kernel/build.rs`, and it links only through the kernel build, because a direct `cargo build` in userland/ inherits the root config's `-Tlinkall.x` and fails on a missing linker script that reads like a broken toolchain. Both modes were hit here and are recorded as `TOL-008`. The `APPS` list gained `fbdraw`, the workspace gained `libfb`, and the host suite stayed at 619 passing. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty-two of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values. `DEV-008` and `TOL-008` were added with their index and routing entries, and the set still parses as YAML at 84 records with no duplicate ids.

#### Next Steps:

The drawing layer is done and the measured bottleneck is the copy, so the next graphics work is a shared mapping of the framebuffer into a process rather than anything in the driver. The shape that fits this kernel is a syscall that returns the frame's physical pages mapped into the caller's address space, after which a program draws by writing memory and one present call replaces a thousand writes; the per-task region check in the address validation is where it has to be told about, and the appending of a syscall needs the same care as `Sleep` took. Until then the cheap wins are behavioural rather than structural: a client should not clear a screen it is about to paint over, and presenting a region rather than a whole frame would cut the 43 ms present to match what changed. The console is now unblocked and is the more valuable client: `panelterm` already keeps a scroll ring, decodes ANSI and drives a text grid, and only draws through `st7789`, which is the other board's panel, so redirecting it onto `libfb` turns seat0 into a working terminal on the glass. On the same path, chip command `0x51` is still set once at boot to full brightness, and nothing dims the panel when the board is idle, which is now the largest remaining power draw.

#### Files Modified:

- kernel/build.rs
- userland/Cargo.lock
- userland/Cargo.toml
- userland/apps/Cargo.toml
- userland/apps/src/bin/fbdraw.rs
- userland/libfb/Cargo.toml
- userland/libfb/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 43 COMMIT Unreleased 2026-12-13T17:13:42-07:00

#### Coming From:

Unreleased 861f9f6

#### Purpose:

Close the user acceptance left open on entry 42 now that the drawn scene has been confirmed on the glass, without adding any new work of its own.

#### Outcome:

The user reports the scene as correct, which is the acceptance the previous entry's `User Test: NOT RUN` was waiting for, so that stage is recorded as PASS and nothing else about the cycle changes. The confirmation covers the whole path at once, and it is worth saying which parts that actually settles rather than treating it as one tick. It accepts the SPI transport at 43 ms per full frame, the framebuffer contents, the `embedded-graphics` draw path including its coalesced run writes, and the text rendering, because all four are visible together in that one picture and any of them failing would have shown as a missing or wrong element. It does not change the measured conclusion that the copy into the framebuffer dominates a redraw, since acceptance is about the picture being right and not about how long it took. No observation beyond the user's report is claimed here: the pixels had already been verified by reading them back in the previous entry, so this entry records agreement rather than a new measurement. The core-syntax audit found nothing to correct, because this entry adds no files and no code, and the record it amends remains a single entry with its original timestamp rather than gaining a second one for a status change.

#### Next Steps:

The console is the next piece of work and is being designed before it is built, starting with character size and grid geometry, because those two numbers decide how much of the glass a shell occupies and how much of a 320x400 surface is left for anything else. The open question is whether 320x400 should stay the drawing rectangle or whether the full 410x502 glass becomes worth revisiting once text is the content, since a console is the client most sensitive to how many rows fit.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 44 COMMIT Unreleased 2026-12-13T17:39:55-07:00

#### Coming From:

Unreleased a98c4f5

#### Purpose:

Put the console on the glass by drawing it into the framebuffer through Lumen instead of pushing text at a panel driver for a board this is not.

#### Outcome:

The panel console now renders into the 320x400 framebuffer in Lumen at one font dot per pixel, 45 columns by 40 rows, and presents once per redraw. That is a backend swap rather than a rewrite, and the size of the seam is the interesting part: panelterm needed exactly three things from a display -- fill, draw_text_row_cp and draw_text_line -- plus a backlight call, so the whole change is three call sites and a palette that stopped borrowing the ST7789 driver's colour constants. The grid constants moved with it: panelterm used to take GRID_COLS from `st7789` (24 columns, a 30-row band between two bezel-clipped rows), and now takes 45 by 40 from `fb`, which is what keeps the console's idea of the grid from drifting away from the surface it draws on. The two reserved bezel rows are gone because they do not exist on this panel; every row is visible, so the status labels moved to the first and last rows of the real grid. A redraw is now one present instead of forty bus transactions, which costs the progressive update it used to have and buys a frame that is either fully drawn or not drawn at all -- the right trade for a terminal, where a half-drawn screen reads as a fault. Measured on the board: redraws take 112 to 127 ms, of which 42 is the present. Two defects were found and fixed while verifying, and both had been hiding behind the same blind spot. The visible window was anchored to the bottom of the scroll ring unconditionally, so the first ten lines of output were drawn at rows 29 to 39 with thirty blank rows above them; a terminal grows downward and only scrolls once full, so the window now anchors at the top while fewer lines have been written than fit. And the verification itself was wrong twice: pixel samples taken at offsets that were multiples of the row stride always landed on scanline zero of a glyph cell, which in Lumen is always blank, so a working console read as a black screen; and one set of offsets was ten times too large through a plain arithmetic slip. The fix was to stop sampling and measure, so `/proc/panel` now reports the count of non-background pixels, the coordinates of the first one, and a bitmask of which text rows contain any -- which is what finally distinguished "drew nothing" from "drew it somewhere else" and immediately showed 1777 lit pixels at x=2,y=1 across rows 0 to 9. The console is display-only for now and that is a hardware limit rather than a missing feature: panel input comes through `att::read_char`, the BLE keyboard, and no keyboard is paired. The boot colour bands and the Lumen test page are both still in the tree behind constants and both default off, because both questions they answered are answered and either would paint over the console at every boot. The host suite stayed at 619 passing and SSH still answers on 10.10.0.18. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty-four of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

Two things are owed before this is a console somebody can use, and neither is large. The first is input: with no BLE keyboard paired there is nothing to type on, so either the CST9217 touch driver at `0x1a` gets written and an on-screen keyboard follows, or a keyboard gets paired, and until one of those happens the seat can only show output. The second is partial redraw: a redraw currently rebuilds all forty rows and presents the whole frame for 112 to 127 ms, when a shell typically changes one line, so tracking dirty rows and presenting only the changed band would cut a keystroke's cost by roughly an order of magnitude -- and the present path already takes a window, so the driver work is small. Beyond that the console wants the character settler from this cycle's design discussion, which settled on Lumen 1x at 45x40 inside the 320x400 window with the four edge strips left alone, and the edge API itself, which is specified and deliberately not built: one `paint_rect` in panel coordinates, an ioctl on `/dev/fb0`, with the top strip for a clock and the other three for slow app slots and buttons. That waits for touch.

#### Files Modified:

- kernel/src/drivers/fb.rs
- kernel/src/drivers/panelterm.rs
- kernel/src/fs/procfs.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 45 COMMIT Unreleased 2026-12-13T17:49:07-07:00

#### Coming From:

Unreleased f5df4b7

#### Purpose:

Fix the block characters in the console banner, which were rendering as question marks, and remove the duplication that allowed it.

#### Outcome:

The banner's frame draws as a frame again. The cause was not the font: `font_box` holds 41 box-drawing glyphs at their real Unicode codepoints because Lumen carries no U+2500-series at all, and the lookup that consults both tables lived inside `st7789`. When the console moved onto the framebuffer in the previous entry it grew its own lookup, which knew about Lumen and not about `font_box`, so every rule, corner and tee fell through to the `?` fallback. The fix is the shared module rather than a second patch: `kernel/src/drivers/font.rs` now owns codepoint-to-glyph over both tables, `st7789::glyph_cp` delegates to it, and both of the framebuffer's draw paths use it, so there is one answer to "which table does this codepoint come from" instead of two that disagreed. A second defect surfaced while fixing the first: `fb::draw_text_line` copied bytes rather than decoding UTF-8, and a box character is three bytes for one cell, so that path would have both split the character and spent three columns on it. It now decodes. Verified on the glass by dumping pixels rather than by looking: the top rule at y=5 and the bottom rule at y=85 are unbroken from column 3 rightward, and the vertical rules are lit at consecutive rows down the cell boundary. That continuity is the proof that cannot be faked by a fallback, because Lumen's glyphs carry a side bearing in columns 0 and 6 by design and a run of `?` could never produce an unbroken line. A regression guard was added for the class rather than the instance: `tools/tests/font_tests.py` asserts that every box codepoint is unique and outside Lumen's ASCII range, that `font.rs` consults both tables, that `fb.rs` and `st7789.rs` resolve through it rather than re-indexing the tables themselves, and that every codepoint the banner draws has a glyph. The guard was checked against the failure it exists for: run against the pre-fix `fb.rs` from f5df4b7 it names both offending symbols and fails, so it is a real test and not a tautology. Two mistakes were made and corrected during verification, both the same kind. A pixel sample at panel row 95 was blank and briefly read as a missing bottom border, when the banner is nine rows and its border is at row 8; the sample was ten rows too low. And the earlier habit of sampling on multiples of the row stride lands on scanline zero of a cell, which in this font is always blank -- which is why this entry verified by dumping whole rules and reading their continuity instead of by probing single pixels. The suite went from 619 to 626 tests and all of them pass, SSH still answers, and the console still draws. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty-five of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

The console is correct as a display and still cannot be typed into, which remains the binding limitation: input arrives through `att::read_char` and no BLE keyboard is paired, so either a keyboard gets paired or the CST9217 touch driver at `0x1a` gets written and an on-screen keyboard follows. The other outstanding item from the console work is partial redraw, since a redraw still rebuilds forty rows and presents the whole frame for 123 ms when a shell typically changes one line; the present path already takes a window, so the work is in tracking which rows changed rather than in the driver. Neither of those is blocked by anything this entry touched.

#### Files Modified:

- kernel/src/drivers/fb.rs
- kernel/src/drivers/font.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/st7789.rs
- tools/tests/font_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 46 COMMIT Unreleased 2026-12-13T17:54:56-07:00

#### Coming From:

Unreleased 24a496b

#### Purpose:

Close the two user acceptances standing open on the console work, now that both the console and its corrected banner have been confirmed on the glass.

#### Outcome:

Entries 44 and 45 both had `User Test: NOT RUN` and both now read PASS, because both were confirmed by looking at the watch rather than inferred: the console for drawing Lumen text into the framebuffer at 45x40, and the banner for drawing its frame with the box glyphs instead of question marks. Nothing else about either cycle changes, and no measurement is restated, because acceptance is about the picture and both pictures were already verified by pixel dumps in their own entries. The one thing worth recording is a mistake made in this entry and caught before it was committed. The first attempt to flip the status replaced every occurrence of `User Test: NOT RUN` in the file, which would have marked twenty-six entries as accepted -- including every entry from the port's earlier work where nothing was ever looked at on this board. The history in this log is the only account of what was and was not verified, so rewriting it to say a human accepted work they never saw would have destroyed the distinction the field exists to make. It was reverted from git and redone by index against the last two occurrences only, and the result is a two-line diff touching lines 1382 and 1416 and nothing else. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty-six of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

The console displays correctly and cannot yet be typed into, which is the binding limitation and is hardware rather than code: panel input arrives through `att::read_char`, the BLE keyboard path, and no keyboard is paired. Either a keyboard gets paired or the CST9217 touch driver at `0x1a` gets written and an on-screen keyboard follows. The other queued item is partial redraw, since a redraw rebuilds forty rows and presents the whole frame for about 123 ms when a shell usually changes one line, and the present path already takes a window. The edge strips stay untouched and unspecified in this project; the design discussion settled on Lumen 1x at 45x40 inside the 320x400 window with those four strips left for a clock and touch buttons much later, and Escapement's measured geometry for them is available in its own records when that work starts.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 47 COMMIT Unreleased 2026-12-13T17:59:44-07:00

#### Coming From:

Unreleased 0b27342

#### Purpose:

Verify that the BLE keyboard reaches the panel console, which was the one thing standing between a display and a usable terminal.

#### Outcome:

The keyboard works and nothing needed changing to make it work. That is worth stating plainly, because the expectation going in -- that it would just work once a keyboard was in pairing mode -- was half right: the stack was already complete and the two earlier failures were both the operator switching the keyboard off, not the software. The first attempt reported no link and two disconnects with reason `0x08`, which is CONNECTION_TIMEOUT and is exactly what a keyboard being powered down mid-session looks like; the second attempt held a link at handle 0x0001 for the rest of the session. The measured chain is complete and lossless end to end: 37 ATT notifications received, 19 keys taken out of the HID report ring with 0 dropped, and 19 arriving at the panel with 0 dropped there, after which they appear in the shell's line buffer as typed characters. The GATT handshake ran unattended -- `att_step: 6` is the final state, the HID service was discovered at `0x0011..0x0034`, three CCCDs were found with the first at `0x0016`, and all three were subscribed rather than just the first, which is what makes a keyboard whose report characteristic is not the first CCCD still work. Encryption counters stayed at zero throughout, so this keyboard sends its HID reports unencrypted and the driver never needed pairing or bonding; that is a property of this device rather than of the driver, and a keyboard that requires encryption would not connect here. Two diagnostic gaps were found while looking for a fault that was not there, and both are worth fixing before the next BLE problem: `ble status` reports only advertising state, so a connected link reads as "inactive"; and the ATT, HID and panel counters are printed to the serial console rather than returned through the ioctl, so they cannot be read back with the shell when the serial console is the thing that is busy. Neither blocked this verification because the counters were reachable on the serial port, but they made it slower than it needed to be. No code was changed by this entry: it records a verified state, and the only file it touches is the log itself. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty-seven of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and `None` for Files Modified, which is what a cycle with no engineering change requires.

#### Next Steps:

The watch is now a self-contained terminal: a shell on its own glass, typed on a wireless keyboard, with no host involved. The next work is the one measured cost still in the way, which is partial redraw: every keystroke currently rebuilds all forty rows and presents the whole 320x400 frame, costing 78 to 123 ms, when a keystroke changes one line. Tracking which rows changed and presenting only that band would cut the cost by roughly an order of magnitude and make typing feel immediate rather than merely correct, and the present path already takes a window, so the work is in the console rather than in the driver. Two BLE diagnostics are owed from what this cycle exposed: `ble status` should report link state and not only advertising state, and the ATT and HID counters should be reachable through the shell rather than only printed to a serial port that may itself be the console in use. And the pairing question is now answered for this keyboard but not in general -- a device requiring encryption would need SMP, which this driver does not implement.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 48 COMMIT Unreleased 2026-12-13T18:03:32-07:00

#### Coming From:

Unreleased 003023d

#### Purpose:

Bring the README and the reference library up to the board's actual state, since the display, the console and the keyboard all landed without either being updated.

#### Outcome:

This was owed: the README had been describing a board that no longer existed. Eight claims were false and one was stale by a factor of two. The false ones all said something was missing that now works. The known-limits section still claimed four-lane bit-banging took seconds per frame, that the panel console had no driver for this glass, that BLE was inactive in the default build, and that the SPI driver was present but did not work; in fact the display has run over SPI3 from a framebuffer since entry 41, seat0 has drawn Lumen into it since entry 44, and a BLE keyboard has typed into that console since entry 47. Section 3.9 still carried a parenthetical saying the port had no CO5300 console and that seat0 did not reach the watch face, which was the same claim in a second place. The stale figure was the test count, still reading 619 across 10 harnesses where the suite is now 626 across 11. The rewrite is not a deletion of the old text but a replacement with what is measured: the known-limits list now leads with the things that are true and actionable -- that a keystroke costs 78 to 123 ms because every redraw rebuilds all forty rows, that `ble status` reports advertising state only so a connected link reads as inactive, that a BLE device requiring encryption could not connect, that the edge strips are unowned and touch is undriven -- and the panel console gained its own subsection carrying the geometry and the keyboard measurements. Two new records went in for facts that existed only in log entries: DEV-009 for the console's geometry and the two rules that follow from it, that a glyph must resolve through drivers::font because the two tables are not interchangeable and that the window anchors at the top until it fills, and DEV-010 for the keyboard, whose load-bearing detail is that every CCCD in the HID service is subscribed rather than the first, because a keyboard's input report is one of several and subscribing by position attaches notifications to the wrong handle while the link still looks healthy. Section 9's drawing item was also brought forward: it described the framebuffer-copy cost, which is still true, but the larger cost now sits above it in the console rebuilding every row, and the entry now says both and names partial redraw as the fix. Deliberately not changed: the changelog entries and the historical log entries, because they record what was true when written, and the "fixed on the previous board" list, which is already scoped by its heading. The full 16 MiB backup taken alongside this cycle is verified separately: 16777216 bytes, sha256 caf0acac, bootloader magic present, partition table magic present, and the app region byte-identical to the last flashed image across all 2599072 bytes. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty-eight of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and `None` for Files Modified, which a documentation cycle requires.

#### Next Steps:

The documents now describe the board as it is, so the next work is the one measured cost this cycle wrote down rather than removed: partial redraw. A keystroke currently rebuilds all forty rows of the console and presents the whole 320x400 frame for 78 to 123 ms when one line changed, and the present path already takes a window, so the work is tracking which rows are dirty in panelterm and presenting only that band. The two BLE diagnostics recorded as known limits are small and would have saved time during entry 47: `ble status` should report link state as well as advertising state, and the ATT, HID and panel counters should be readable through their ioctls rather than only printed to a serial console that may itself be the one in use. Beyond those, the edge strips and touch are the two capabilities the board visibly lacks: a clock on the top strip and buttons on the other three, painted in panel coordinates outside fb0 through one rectangle operation, and the CST9217 at 0x1A driven so that input does not depend on a paired keyboard. Escapement's measured geometry for both is available in its own records when that work starts, and this project deliberately leaves the strips untouched until then.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 49 COMMIT Unreleased 2026-12-13T18:15:24-07:00

#### Coming From:

Unreleased cac4b97

#### Purpose:

Cut the time a BLE keyboard takes to connect at boot, which was inherited from the node and made worse here by the radio being free for exactly as long as nothing was using it.

#### Outcome:

The keyboard now connects in about a second instead of up to sixteen, and the mechanism is not a faster retry but a different budget. The existing pacing exists for a real reason recorded in this driver: scanning and the Wi-Fi station share one antenna, and a board that scanned continuously dropped 50 to 75 percent of the frames addressed to it, so the watch scans for one second and then waits fifteen. That trade only makes sense while Wi-Fi is actually up. At boot it is not: the station has not been started, nothing is associated, and the radio is idle, so a scan costs nothing. The change spends that free airtime instead of rationing it. `ble_hci` gained a boot window: `begin_boot_window(ms)` sets a deadline and zeroes the retry gap, `retry_gap(now)` returns zero while the window is open and fifteen seconds after it, and the three places that schedule the next attempt -- a completed scan that matched nothing, a failed scan start, and a disconnect -- all consult it. `wifi::net_task` opens the window immediately after `watch_start` and pumps `ble_hci::poll` every 10 ms until either the keyboard is subscribed or the window closes, then starts the station exactly as before. Sleeping rather than spinning in that loop is not cosmetic: it runs for up to ten seconds before the heartbeat task exists to feed the watchdog, so a spin would be a reset. Both halves were measured on the board. With the keyboard awake it connects and subscribes in **1025 ms on one scan**, against up to sixteen seconds before, and Wi-Fi then comes up normally at 10.10.0.18 with SSH answering and the console drawing. With the keyboard asleep the window expires after 10005 ms having run **10 scans**, prints that it is falling back to every 15 s, and the station starts on schedule -- so the failure path is bounded and does not delay the network. What this does not fix, and the second boot made visible, is that a keyboard which is off during the window still waits up to fifteen seconds afterwards: the paced interval is unchanged by design, because shortening it is what damaged the radio in the first place, and the window only helps at the moment the radio is free. A disconnect also now restarts scanning immediately during the window rather than after the interval, which covers a keyboard that drops in the first ten seconds. The host suite is unchanged at 626 because none of this is pure logic a host test can reach; the evidence is the two boot logs. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at forty-nine of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

The boot path is now as good as the paced interval allows, so the next thing to settle is whether the paced interval itself is right. Fifteen seconds was chosen from a measurement that a continuous scan dropped most inbound frames, but nobody has measured the loss at, say, one second in four or one in eight, and a keyboard that is asleep at boot currently costs the operator up to fifteen seconds of waiting. That is a measurement rather than a guess: scan continuously while a host pings the board and count the loss, then pick the duty cycle from the numbers. Separately, `ble status` still reports advertising state only, so a connected link reads as `inactive` and a link-state report is owed; it misled the verification in entry 47 and would mislead this one if the counters had not been available. And the console's partial redraw remains queued from entry 44: a keystroke still rebuilds forty rows and presents the whole frame for 78 to 123 ms, and the present path already takes a window.

#### Files Modified:

- kernel/src/drivers/ble_hci.rs
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 50 COMMIT Unreleased 2026-12-13T18:31:51-07:00

#### Coming From:

Unreleased 62175d0

#### Purpose:

Fix the minute between the keyboard connecting and the console accepting typing, which entry 49's boot window did not address because it is a different silence.

#### Outcome:

The minute was not the connect. The keyboard paired in about a second and then the console stayed deaf, and the reason is a loop that never looked at BLE: `wifi::net_task`'s association wait between `controller.connect()` and a successful link drained command queues and retired the attempt every three seconds, but it never called `ble_hci::poll`. Everything above the link therefore stopped for the length of association. The Connection Complete event went unread so the handle was never published, the ATT handshake never began, and inbound ACL packets accumulated with nothing to decode them. Association is what takes tens of seconds on a busy band, so the console came back exactly when the main loop resumed polling -- which is the minute the operator measured, and which no amount of work on the retry interval could have touched. Entry 49 fixed the other half of the same report, the wait before the first scan, and it worked: the keyboard now pairs in about a second. It could not fix this, because these are two different silences. The fix distinguishes two things that had been treated as one. Servicing an existing link -- reading HCI events, running the ATT handshake, draining notifications into the key ring -- costs no airtime, so it is safe during association. Starting a scan puts the radio back on the air, which is what took frames away from the station, so scanning is suppressed for the duration and resumes afterwards, logged as `[ble] scanning resumed (15s cadence) after association`. Reported to the operator on the serial console rather than the glass, which caused a round-trip of its own: the operator was told to watch for messages that only exist on the UART, so the reply was that they could not see them. A timestamp was added at the point typing actually becomes possible, and its first placement was wrong: it sat beside `att::service`, but the transition to Ready happens inside `handle_acl` when the last CCCD write is acknowledged, so it printed nothing at all. Moved to where the transition occurs, it reports `[ble] keyboard READY to type at uptime 4803 ms` against `connected and subscribed in 1075 ms` -- which are consistent, since boot to the net task is about 3.7 s and both describe the keyboard becoming usable roughly a second after the window opened. Measured after the change: link up at handle 0x0001, `att_step: 6` subscribed, 14 keys taken from the HID ring and 14 delivered to the panel with none dropped, the console drawing 1844 lit pixels, Wi-Fi at 10.10.0.18 with SSH answering, and idling unaffected at 6206 idle ticks with `sched_repaired` still 0. The host suite is unchanged at 626; the evidence is the boot log and the counters. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at fifty of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

The keyboard path is now measured end to end from power-on and needs no further work. What the diagnostic still lacks is durability rather than detail: the READY line goes to the serial console, and the operator was looking at the glass, so anything worth knowing about a boot needs to be visible somewhere both of them can see -- `/proc/bootstat` or the panel itself rather than a UART that may not be plugged in. Two items stand from earlier cycles and are unchanged: `ble status` reports advertising state only, so a connected link reads as `inactive`, and the console's partial redraw, where a keystroke rebuilds forty rows and presents the whole frame for 78 to 123 ms when one line changed and `present` already takes a window. The paced scan interval of fifteen seconds is still inherited rather than measured on this board, and now that the boot window covers the case that mattered, measuring the loss at shorter intervals would be the way to decide whether it can come down.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/ble_hci.rs
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 51 COMMIT Unreleased 2026-12-13T18:52:00-07:00

#### Coming From:

Unreleased 1b5dd5d

#### Purpose:

Chase the forty-second delay between the keyboard connecting and typing reaching the glass, and record honestly that it is still not fixed.

#### Outcome:

This cycle found a real defect and did not fix the reported symptom, and both halves belong in the record. The defect: `esp-wifi` calls `coex_initialize()` only under `#[cfg(coex)]`, and this build had `wifi` and `ble` enabled together without the `coex` feature, so nothing ever put the two radios under a shared scheduler. The feature is empty in the crate's own manifest -- it exists only to make `build.rs` emit `cargo:rustc-cfg=coex` -- which is why it was easy to leave out and why enabling it changed no dependency and compiled in seconds. That is a genuine gap: Wi-Fi and BLE on this part share an antenna and, without arbitration, BLE traffic has no guaranteed slot once the station is up, which is a plausible cause of the reported delay. It is enabled now and built clean, but the delay is NOT fixed as far as anyone has measured, and calling it fixed would be the third premature claim in this saga. Separately, a second fault was observed and is independent of the radio: with the console up, `/proc/panel` reported `panel_bytes_fed: 57`, which is exactly the welcome banner and nothing more, so the panel shell never wrote a prompt. The task table agreed -- `panel-sh` at tid 6 was `blocked` with one switch, waiting for a child, and no `/bin/sh` for the panel session appeared in the table at all, while the serial console's own userland shell was present. That is why the glass shows a banner and then no prompt, and it is a console fault rather than a BLE one. Verification of the typing delay was attempted three times and produced no usable result: the keyboard stopped advertising. `ble seen` listed eight to ten advertisers at -73 to -90 dBm and no K06 at all, where the same list had shown `K06 BLE Keyboard` at -42 dBm when it last worked, so there was no radio path to measure and the counters showing `att_notifications: 0` for 97 seconds describe an absent keyboard rather than a stalled one. The 10005 ms boot-window expiry in that run is likewise explained by absence, not by a regression from enabling `coex`, though a single sample cannot rule the latter out. The host suite is unchanged at 626 because nothing here is pure logic. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at fifty-one of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

Two things are open and they are not the same thing, so they should be attacked in the order that removes ambiguity fastest. First, the panel shell child: `panel_bytes_fed` staying at the banner length with no `/bin/sh` in the task table is a concrete, keyboard-independent fault that explains an empty console, and it can be driven entirely from the serial console with no BLE involved -- spawn the seat, read `/proc/tasks`, and find out whether the child never spawned, spawned and exited, or is being reaped before it prints. That is the cheapest decisive experiment available and it needs no hardware from the operator. Second, the typing delay, which cannot be measured until the keyboard is confirmed advertising: `ble seen` must list `K06` before a boot test means anything, and the counters to watch are `att_notifications` and `hid_keys_taken` against `panel_keys_taken`. With `coex` now enabled the arbitration question is at least closed, but whether it helps the delay is unproven and should be stated as such until a run with a visible keyboard shows the numbers.

#### Files Modified:

- kernel/Cargo.toml

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 52 COMMIT Unreleased 2026-12-13T19:31:59-07:00

#### Coming From:

Unreleased eccad8f

#### Purpose:

Get the BLE keyboard typing on the panel console, after a session in which the link was up but the console stayed silent.

#### Outcome:

The keyboard types on the glass. Verified from the counters after the fixes below: 93 keys taken from the HID ring with 0 dropped, 103 delivered to the panel, `panel_bytes_fed` growing 57 -> 160 as the shell echoed, `att_step` 4 on the way to Ready, `hid_cccd_count` 8. The operator confirmed it by typing on the panel directly. Four defects were found and fixed in this cycle, all of the same shape -- a one-shot flag consumed before it could be acted on, with no retry -- and together they explain why a connected keyboard stayed silent. `PENDING_ATT_BEGIN` was cleared and then `handle()` tested, so a begin that ran before the handle was published was dropped and never re-raised. `service()` consumed `ISSUE` and then matched on `STEP`, and with no `MtuSent` arm the request fell into `_ => {}` and vanished. A refused CCCD aborted the whole handshake rather than being skipped, which matters because a HID service holds several report characteristics and only some of their descriptors accept a subscribe. And CCCD discovery stopped at the first descriptor found instead of scanning the whole service, so which one it subscribed to was the peer's choice rather than ours; it now finds 8 where it previously found 1 to 3. Two recovery mechanisms were added on top: `att::service` re-issues a step that has gone unanswered for two seconds, and `ble_hci::poll` restarts a handshake whose link is up but whose state has fallen back to Idle, on a one-second timer. The restart is the one that is directly observable: before it, a live link sat at `att_step` 0 and `att_mtu` 23 at uptime 54.8 s and nothing ever moved it; after it the step advances and keys arrive. What this cycle could not do is attribute the remaining delay, and the record should say so: the trace this session shows `first_key_ms` at 52919 ms with `att_errors` 0, so the first key still arrived late on that boot even though everything above it worked. Several hypotheses were tested and each was contradicted by the counters -- the association wait is 1.4 s, the net task loop runs at 100 Hz from 15.2 s as its heartbeat shows, the radio is not scanning while connected, there are no disconnects, and the notifications that do arrive decode at a clean 2:1 press/release ratio. That work is recorded because the negatives are what narrowed the search, but the honest summary is that the delay was not explained, only made recoverable. A `panel_pty` and `panel_input_pending` pair was added while chasing a theory that turned out to be wrong -- the panel seat deliberately has no pty because the shell echoes itself -- and is kept because it distinguishes a shell that is not reading from one whose output goes elsewhere. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at fifty-two of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

The keyboard is usable, and the next step on this path is to find the start delay rather than to keep patching around it. The instrument that will settle it is a timestamped log of every ACL packet for the first sixty seconds -- length, whether it decoded into a key, and the arrival time -- because that separates two cases that all the counters above cannot: packets that arrive and fail to decode, which is a parser problem, from packets that never arrive until the radio quietens, which is a connection-interval or coexistence-slot problem. Everything below that layer is now measured and healthy, so the answer is in one of those two. Separately, the `coex` feature was enabled this session and has not been shown to help or harm; it should be kept, because without it nothing arbitrates the shared antenna at all, but it is not a demonstrated fix for anything and should not be credited as one. The console's partial redraw remains queued from entry 44 -- a keystroke still rebuilds forty rows and presents the whole frame -- and is now the larger of the two costs a user actually feels.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/ble_hci.rs
- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/wifi.rs
- kernel/src/session.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 53 COMMIT Unreleased 2026-12-13T20:08:43-07:00

#### Coming From:

Unreleased 758b091

#### Purpose:

Establish what does and does not cause the delay between boot and the first keystroke, and fix any handshake defect found on the way.

#### Outcome:

Wi-Fi was ruled out as the cause by removing it rather than arguing about it: the net task was given a compile-time flag that never starts the station at all, so nothing associates and no DHCP, NTP or SSH traffic touches the radio, and the app image fell from 2608 KB to 2040 KB because the whole unreachable stack was eliminated. The symptom was identical with the station never started -- link up, handshake runs, zero notifications -- so coexistence arbitration is not the cause and the `coex` feature enabled in the previous cycle is neither blamed nor credited here. Two genuine defects were found while measuring. `service()` had no `MtuSent` arm at all, so the two-second stall watchdog fired, set the step, and the match dropped into no arm and sent nothing, leaving the handshake parked at `att_step` 1 for twelve consecutive seconds. Separately, `0x0A` Attribute Not Found was treated as fatal, but during a CCCD descriptor scan that status is how the scan ends, so the error reset discovery to Idle and restarted it from the MTU exchange, looping for as long as the link lived and finding then discarding eight CCCDs on every pass. `ble_peer` was added to expose the address from Connection Complete, because `ble_last_addr` reports the last advertiser seen and was mistaken for the connected peer during this session -- a different device entirely -- and that misread was recorded rather than quietly dropped. Neither fix explained the delay: `att_mtu` stayed 23, meaning the MTU exchange never completed, and notifications stayed at zero. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at fifty-three of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

The remaining contradiction was that the state machine advanced through services and characteristics while the MTU exchange appeared never to complete, which should not be possible, so the next step was to instrument the peer side rather than the parser: log the first dozen names seen after boot, count reports that carry a name at all against reports that match, and expose whether a match is sitting in `TARGET` unconsumed. That instrumentation is what the following entry used, and it is the reason the cause was found at all; it should be kept until the fix is confirmed on hardware, then reduced to the counters that answer the delay question directly.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/ble_hci.rs
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: FAIL

---

## 54 COMMIT Unreleased 2026-12-13T20:08:43-07:00

#### Coming From:

Unreleased 6bc34d8

#### Purpose:

Fix the delay between boot and the first keystroke after the instrumentation showed the keyboard was never matched during the boot window.

#### Outcome:

The delay is explained and the fix is in, with one verification gap that is stated below rather than papered over. Two independent defects were responsible and neither was the link. The scan was passive, and a BLE HID keyboard carries its name in the scan response, which only an active scan requests, so `name_matches("K06")` could never succeed during the ten-second boot window no matter how long it ran; the instrumentation made this unambiguous, reporting 274 named reports in the window with zero matches while the keyboard sat in pairing mode nearby. Separately the connect was gated on `STEP == Scanning`, so a match that arrived while the machine was in `ScanParamsPending` or `ScanEnablePending` was stored in `TARGET` and then cleared by the next attempt -- silently discarded. Attempts are one second long and each one begins with SetScanParams, so the machine is outside `Scanning` for a good part of every attempt, and ten attempts discarded the match ten times. A found target now connects regardless of scan phase and is consumed on use, so a failed link does not re-issue the command on every poll. On hardware with a power-cycled keyboard, so that it was actually advertising, the keyboard connected and subscribed in 7384 ms on scan 6, inside the boot window, and 53 subsequent keystrokes were taken with none dropped; the operator's own typing produced `panel_keys_taken` 2 with `panel_bytes_fed` growing 57 to 59. The cadence was left exactly as specified -- ten seconds of continuous scanning at boot, then one scan per fifteen seconds to protect the shared radio -- and only the scan kind changed, which uses the same interval and window and therefore the same duty cycle. Two measurement traps were closed because they had already produced a wrong reading: `FIRST_KEY_MS` and the notification counter are zeroed by `begin()` on every re-handshake, so both read 0 on a keyboard that had delivered 53 keys, and `first_key_ever_ms` is now per boot and never cleared. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, confirmed `.ai/core.md` unchanged, and validated this entry at fifty-four of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose and allowed Status values.

#### Next Steps:

One confirmation run remains and it is blocked by the keyboard rather than by the code. The last attempt at it recorded `names=336, match=0` over forty-five seconds and `ble seen` did not list the K06 at any signal strength, so the keyboard was not advertising and no timing measurement from that run means anything; a BLE keyboard stops advertising entirely while it holds a link to another host, which also explains the operator's observation that it takes more than ten seconds to drop a stale link after the watch reboots. The run must be repeated with the keyboard power-cycled and not connected to any other host, and the acceptance criterion is the `[ble] keyboard connected and subscribed in ...` line landing inside the ten-second boot window followed by keystrokes on the glass. If that line still lands after the boot window, the next instrument is a log of the connect command and the Connection Complete event with timestamps, since the remaining suspect is the controller's own connection establishment rather than discovery.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/ble_hci.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 55 COMMIT Unreleased 2026-12-13T20:51:35-07:00

#### Coming From:

Unreleased 939d521

#### Purpose:

Measure, rather than infer, why the K06 keyboard takes most of a minute after a watch boot before keystrokes reach the screen, after entry 54 reported the delay explained and fixed.

#### Outcome:

The delay is not fixed and entry 54's explanation is wrong; the cause has two parts, both measured, and both point at the same missing piece, which is that this hand-written BLE host never pairs. Every number here comes from a timestamped serial trace added to `ble_hci.rs` and `att.rs` for this cycle, which logs every non-advertising HCI event, every advert that is directed or from the keyboard's address family, and every inbound and outbound ACL packet with its L2CAP channel and leading bytes, captured from a hard reset with the operator typing throughout, and with `START_WIFI` false, which the operator confirmed is deliberate for BLE isolation and not an oversight. The first part is reconnection: after a watch reset the keyboard advertises from 6.5 s at -46 to -52 dBm, connectable, but with a one-byte payload and no name in either the advert or the scan response, so `name_matches` never matched and one boot went 125 s without connecting, which refutes entry 54's premise that the name sits in the scan response and that active scanning fixed matching. The watch now stores the subscribed keyboard's address in a new shared settings sector and treats a connectable advert from that address as a match, and the next boot recognised it at 4.5 s; the keyboard then ignored every connect request, each link dropping after about 350 ms with HCI reason 0x3E for a full minute, while the same request had connected it in pairing mode, which is the behaviour of a peripheral that only accepts its bonded host. The second part is the silence after connecting: in every boot the first input report arrived 45 to 47 s after link-up regardless of typing. The keyboard sends an L2CAP Connection Parameter Update Request about 1 s after connecting and a second about 40 s after, and the six packets entry 53 counted as `ble_acl_other` were these, discarded unanswered; `handle_signalling` now answers them and applies them with LE Connection Update, confirmed by LE Connection Update Complete, and the first key still arrived 45.3 s after link-up, so answering is required protocol behaviour but is not what releases the input. TinyTang drives the same keyboard on a full host that requests encryption immediately after connecting and only then discovers and subscribes, stores the bond and reconnects bonded devices from the controller whitelist, and its BLE-019 records the same address rotation seen here; the inference, not yet proven, is that the K06 waits for SMP pairing and falls back to unencrypted reports when its timer expires. Several earlier claims are corrected by this cycle and stand corrected here rather than in their settled entries: entry 47 and DEV-010 said this keyboard needs no pairing, entry 53 said the MTU exchange never completed when the keyboard answers it with 23, and entry 54 said the delay was fixed. The settings sector was not what FLS-003 recorded: reading the watch showed sector 5 at `0xe000` and sector 3 at `0xc000` both holding ESP-IDF NVS pages left by the previous firmware, so no Reticulum allow list exists; sector 5 was confirmed byte-identical in the backups `~/twatch-backup/pre-chan-2026-12-06.bin` and `espressowatch-pre-2026-12-13T0953.bin`, erased with the operator's approval, and now holds the `ESET` record from `kernel/src/drivers/settings.rs`, whose first write took 48 ms and read back. One boot of five faulted with `IllegalInstruction` 3.8 s after reset inside the esp-wifi BLE blob at `ble_try_turn_on_pll_track`, immediately after a `[sched] foreign stack` repair caught the `panel` task inside esp-wifi's `semphr_take`; that repair also appeared without a crash in two other boots, predates this cycle's code and is recorded here as an open fault. The build passed with no new warnings, the host suite is 626 of 626, and the image last flashed is 2083856 bytes with sha256 `f4acb3b19485d0c78c99e14740ce4b1b39cc0e3e1ab261b1e2288598f1759bcf`, written at `0x20000` with hash verified. Two temporary changes remain in this commit on purpose until pairing is verified: the `[diag]` trace, silent after 180 s of uptime, and a 60 s boot scan window in place of 10 s, which costs no airtime while Wi-Fi is off. User Test is FAIL because the operator's typing still reached the glass only after the 45 s wait. FLS-003 and DEV-010 were revised in place with their index lines, a routing row was added, and the record set parses as YAML at 86 records with no duplicate ids. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry at fifty-five of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, five eligible paths and allowed Status values.

#### Next Steps:

The next cycle is SMP pairing and bonding in the hand-written host, in the order TinyTang uses: connect, pair with LE legacy Just Works and NoInputNoOutput, then discover and subscribe, store the LTK, EDIV and Rand as a settings tag, and on reconnect connect to the stored address and start encryption with the stored key. Legacy pairing needs only AES-128, which the controller provides through HCI LE Encrypt, so no new dependency; if the K06 insists on LE Secure Connections, which needs P-256 ECDH, stop and report before adding a crate. Acceptance is keystrokes on the glass within about a second of link-up and an automatic reconnect after a watch reset with the keyboard untouched, measured with the trace still in place; after that the trace and the 60 s window come out and `START_WIFI` returns to true at the operator's word. Still open and separate: the boot-time foreign-stack repair and the `IllegalInstruction` it preceded once, a duplicate LE Create Connection that the controller refuses with Connection Already Exists while one is pending, the stale ESP-IDF page in sector 3, and `ble status` reporting only advertising state.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/ble_hci.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/settings.rs
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: FAIL

---

## 56 COMMIT Unreleased 2026-12-13T21:05:15-07:00

#### Coming From:

Unreleased 51854f5

#### Purpose:

Pair and bond with the K06 keyboard before GATT discovery, which entry 55 inferred was what the keyboard waited 45 s for and why it refused to reconnect.

#### Outcome:

Pairing was the cause, and with it the keyboard types within a second of link-up and reconnects after a watch reset. The new `kernel/src/drivers/smp.rs` implements the Security Manager's central role for LE legacy pairing with Just Works: on LE Connection Complete `ble_hci` reads the controller's own address with Read BD_ADDR, `smp::begin` sends a Pairing Request (NoInputNoOutput, bonding, 16-octet key, responder distributes its encryption key), computes and checks the confirm values with c1, derives the STK with s1, encrypts with LE Enable Encryption, receives the LTK, EDIV and Rand and stores them as settings tag 2, and on a later link to the same address encrypts with the stored key instead of pairing; ATT discovery waits until security has settled, the order TinyTang and BlueZ use. The AES-128 comes from the `aes` crate already in the tree; c1 and s1 were checked on the host against the sample data of Bluetooth Core Vol 3 Part H 2.2.3 and 2.2.4 with the same byte order as the firmware, and the firmware repeats that check before its first pairing and refuses to pair if it fails. A stored key the keyboard refuses with 0x06 is dropped so the next link pairs, flash writes are deferred to the top of `ble_hci::poll` before the connector is taken, and pairing that fails or stalls for 15 s leaves the link unencrypted as before. On the board with the keyboard in pairing mode the link came up at 3.9 s of uptime, the keyboard answered the Pairing Request with IO 0x03, AuthReq 0x01, key size 16 and responder distribution 0x01, the confirm verified, the link was encrypted at 4.6 s and the key stored at 4.8 s in 47 ms, the second connection-parameter request came as soon as subscription finished at 5.8 s instead of 40 s after link-up, and the operator reported keys appearing as soon as typing began, with 268 notifications over 90 s. With the keyboard left out of pairing mode and the watch reset, the keyboard advertised to the watch with ADV_DIRECT_IND, the link came up at 3.9 s, was encrypted with the stored key at 4.3 s and the first key arrived at 4.6 s, before ATT had re-subscribed, with no disconnects and 332 notifications over 90 s; Run B of entry 55 had failed this case with 0x3E for a minute. The boot-delay trace and the 60 s boot window were then removed, returning `att.rs` and `wifi.rs` to their state before entry 55, and a third run on that build reconnected and encrypted with the stored key at 4.2 s with no trace output and 145 notifications in 45 s. The build passed with no new warnings, the host suite is 626 of 626, and the image flashed last is 2082832 bytes with sha256 `940e72224ed8957fb71955b6632226445e8284a78cfa3789597abd24577562b0`, written at `0x20000` with hash verified. Every boot still logged the `[sched] foreign stack` repair on the `panel` task at about 3.8 s, recorded open in entry 55, and the once-a-second `[hci]` line from earlier work still prints for the first 90 s. DEV-010 was revised from inferred to verified and FLS-003 now lists the bond as tag 2 and sector 5 as holding a secret; the record set parses as YAML at 86 records with no duplicate ids. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry at fifty-six of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, six eligible paths and allowed Status values.

#### Next Steps:

`START_WIFI` is still false by the operator's choice for BLE isolation; turning it back on is the next test, to confirm that Wi-Fi association after the 10 s boot window and the bonded keyboard coexist, and that a keyboard dropped while Wi-Fi is up reconnects. The `[sched] foreign stack` repair at boot, which once preceded an `IllegalInstruction` in the BLE blob, is the next fault to chase. Still open from entry 55: the duplicate LE Create Connection refused with Connection Already Exists, the stale ESP-IDF page in sector 3, `ble status` reporting only advertising state, and the `[hci]` boot line, which can go once nothing depends on it. A keyboard paired elsewhere since its bond here needs its pairing button pressed once; a `ble forget` command to drop the bond from the console does not exist yet.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/ble_hci.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/settings.rs
- kernel/src/drivers/smp.rs
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 57 COMMIT Unreleased 2026-12-13T21:15:13-07:00

#### Coming From:

Unreleased 189bf93

#### Purpose:

Turn Wi-Fi back on now that the K06 pairs and reconnects, and test the keyboard and Wi-Fi together.

#### Outcome:

The keyboard and Wi-Fi work together, and the test turned up a reconnect fault in the ATT handshake, which is fixed. The all-or-nothing `START_WIFI` block added in 6bc34d8 to isolate BLE was removed, returning `kernel/src/drivers/wifi.rs` byte for byte to its state before that commit, and the image grew from 2082832 to 2631136 bytes with the Wi-Fi stack reachable again. On the board the bonded keyboard was encrypted with its stored key at 4.5 s of uptime and sent its first key at 4.8 s, Wi-Fi started at 6.0 s once the keyboard had subscribed, associated with `yogurt` at 7.3 s, took 10.10.0.18 by DHCP and set the clock from NTP, and keys then arrived at a steady rate of about 3.4 notifications a second for the rest of a 120 s capture with no disconnects. With both up, the bench host had 9 of 10 pings answered at 12 to 130 ms and the SSH port answered `SSH-2.0-EspressoOS_0.1`. With the operator switching the keyboard off and on while Wi-Fi was up, the link dropped with reason 0x08, the paced scan of 1 s every 15 s found it again, it was encrypted with the stored key 0.3 s after link-up and keys followed 0.3 s later, about 10 s from switch-on by the operator's count, with no pairing and no SMP failure. That reconnect logged 8 CCCDs for a keyboard that has 6: `att::begin` cleared every discovery counter except the CCCD list, so the second link's handles were appended to the first link's six until `CCCD_MAX` of 8 stopped them, which subscribed the same keyboard at the right handles by coincidence and would have subscribed a different device at the old one's handles. `kernel/src/drivers/att.rs` now clears the list and its count in `begin`, and on the board with that build a boot and an off-and-on reconnect both logged 6 CCCDs, the reconnect encrypting with the stored key and typing again, about 10 s from switch-on by the operator's count. The `[sched] foreign stack` repair on the `panel` task appeared again, at 4.0 s in one boot and at 14.0 s, after Wi-Fi was up, in the other. The build passed with no new warnings, the host suite is 626 of 626, and the image flashed last is 2631200 bytes with sha256 `83b5b4281f15928ce6cddcc0612d08305f82820852b1ec4f0964dc891752b9ea`, written at `0x20000` with hash verified. User Test is PASS on the operator's report of typing through Wi-Fi association and of both reconnects. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, which is this entry only, confirmed `.ai/core.md` is unchanged, and validated this entry at fifty-seven of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, two eligible paths and allowed Status values.

#### Next Steps:

The `[sched] foreign stack` repair on the `panel` task, seen in every boot since entry 55 and once followed by an `IllegalInstruction` in the BLE blob, is the next fault to chase, now that it also appears with Wi-Fi up. A reconnect with Wi-Fi up waits for the paced scan, 1 s in every 15 s, so it takes up to about 16 s; shortening that would cost Wi-Fi airtime and needs a measurement of the frame loss first. Still open from entries 55 and 56: the duplicate LE Create Connection, the stale ESP-IDF page in NVS sector 3, `ble status` reporting only advertising state, the `[hci]` boot line, and a `ble forget` command.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/wifi.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 58 COMMIT Unreleased 2026-12-13T21:20:38-07:00

#### Coming From:

Unreleased e882369

#### Purpose:

Take a full flash backup of the working watch, bring the documents up to the state entries 55 to 57 left it in, and hand the project to the next agent.

#### Outcome:

The watch is backed up and the documents describe it as it is. A full 16 MB read of the flash took 212 s and is stored outside the repository as `~/twatch-backup/espressowatch-2026-12-13T2120-ble-paired-wifi-on.bin`, 16777216 bytes with sha256 `c5ad8cb80c92739f9b71f64009b9b057676f3c1d286ed438789111133de0b91d` in the `.sha256` file beside it; it holds the NVS secrets, now including the K06 bond, so under TOL-005 it must never be committed or published. Its app region at `0x20000` is byte-identical to the image flashed in entry 57, and the first four bytes of the six NVS sectors read `EWC1`, `ESHK`, `ERNS`, the stale ESP-IDF page state `fcffffff`, `ERPK` and `ESET`, which matches FLS-003; only those magics were read. The README now describes the keyboard as paired and bonded with the measured timings, replaces the limit that said no SMP existed with the real ones (one bond, legacy pairing only, no `ble forget`, the 15 s paced scan with Wi-Fi up, the boot-time foreign-stack repair), lists every `ble0` ioctl and `ble` subcommand, says the panel prompt is reachable, corrects the syscall range to 0..50 and the NVS map to the six records as they are on this watch, and SECURITY.md now names the Reticulum identity and the settings sector with the pairing key among the flash regions never to publish. In the reference library the title and project line now name EspressoWatch, DEV-006, retired in entry 37, was removed from the routing table and the index where it was still listed, and RNS-013, RNS-019 and TOL-007, which still described the Waveshare board's I2C GNSS clock and SHT4x, were revised in place: on this watch the PCF85063A at `0x51` is never read, the GNSS is on UART1 and undriven, nothing answers at `0x10` or `0x44`, and SNTP over Wi-Fi is the only time source. The record set parses as YAML with 86 records, no duplicate ids, and an index of exactly those 86. The host suite is 626 of 626, and no code changed. The state handed over: `main` at this commit, the watch running the entry 57 image with Wi-Fi on and the K06 bonded at `D1:13:38:F6:3A:FF`, booting to a typing keyboard in about 5 s and reconnecting a dropped keyboard in about 10 s with Wi-Fi up; build with TOL-001 and TOL-002, flash the app only at `0x20000` per TOL-006, and the watch's port is stable as `/dev/serial/by-id/usb-Espressif_USB_JTAG_serial_debug_unit_80:45:6B:46:DF:54-if00`, where opening it with DTR and RTS asserted resets the chip. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry at fifty-eight of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, two eligible paths and allowed Status values.

#### Next Steps:

The next agent should start with the `[sched] foreign stack: cur 4 (panel)` repair logged in every boot, at about 4 s and once at 14 s with Wi-Fi up: the `panel` task is caught inside esp-wifi (`semphr_take` in one decode), and in one boot of entry 55 it was followed by `IllegalInstruction` at `ble_try_turn_on_pll_track` and a watchdog reboot, so it is a latent crash rather than noise. After that, in no fixed order: the duplicate LE Create Connection that the controller refuses with Connection Already Exists, a `ble forget` command and `ble status` reporting the link rather than advertising, the once-a-second `[hci]` line printed for the first 90 s of every boot, the stale ESP-IDF page in NVS sector 3 where the allow list belongs, and a measurement of Wi-Fi frame loss against the BLE scan pacing before shortening the 15 s reconnect interval. Driving the PCF85063A would give wall time without the network (RNS-013).

#### Files Modified:

- README.md
- SECURITY.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 59 COMMIT Unreleased 2026-12-13T21:53:43-07:00

#### Coming From:

Unreleased 3d76445

#### Purpose:

Characterise the boot-time `[sched] foreign stack` line on the `panel` task, which entry 58 left as the next fault to chase because one boot in five had followed it with an `IllegalInstruction` in the BLE blob, and remove the one mechanism by which the diagnostic itself could still perturb the code it reports on.

#### Outcome:

The line is a deferral, not a repair, and it is not about the panel. `preempt_switch` in `kernel/src/scheduler/mod.rs` refuses to save a frame whose stack pointer lies in no task's stack, because esp-wifi runs parts of itself on `malloc`'d stacks the kernel does not own; it keeps the frame where it is and returns without switching. The name it prints is the scheduler's idea of the running task, not the stack's owner, so the earlier reading that the `panel` task "was inside esp-wifi" was an inference the log line cannot support: `panel` is a 10 ms poll loop and is simply often `current`. The only substantial code that branch ran on someone else's stack was the diagnostic itself -- it cloned the current task's name, a heap allocation, and drove the USB-Serial-JTAG FIFO through a bounded spin, inside a critical interrupt with `SCHED` held, and that was the only plausible causal path from the deferral to the BLE fault. The interrupt now increments `sched_deferred` and records the tid, user flag, SP, PC and uptime in atomics behind a `FOREIGN_PENDING` flag, and the new `scheduler::report_foreign_frame` formats and prints them from the heartbeat task every 500 ms, capped at eight lines a boot, so nothing allocates or writes the FIFO on a foreign stack. The line keeps its old shape and appends the uptime and the running count, and because the record is refreshed after every report a later occurrence now gets its own line instead of being hidden behind the first of the boot. Measured on the watch: thirteen hard-reset boots across two images, all reaching the shell with no panic, Guru Meditation or watchdog reset in any of them, and the `IllegalInstruction` absent, against once in five boots before. Per-boot deferrals ran from zero to five, with zero in three boots, so it is a phase collision at BLE and Wi-Fi bring-up rather than a steady stream; the logged `cur` was `panel` in four boots at 3.9 to 7.7 s, `net` in five, and a userland tid once; and every distinct PC decoded through addr2line into esp-wifi or the ESP-IDF blob -- `esp_wifi::common_adapter::semphr_take`, `esp_wifi::compat::common::receive_queued`, `esp_wifi::ble::btdm::notify_host_recv`, `esf_buf_alloc_dynamic`, `esp_wifi::tasks::timer_task` and `lld_adv_rep_ind_handler_hack` -- or into `esp_hal::time::now` called from that code, none into kernel code. `sched_repaired` stayed 0 in every boot, idling stayed at 96.9% of ticks on the idle task at 44 s and 58 s with Wi-Fi up, the net loop kept its cadence throughout, and `/proc/panel` reported the seat running with 1663 lit pixels and the banner drawn. Two corrections were made while in the files: the doc comment on `NO_PREEMPT` claimed the driver wraps its poll and control calls in enter/exit, which is not true in this tree -- nothing calls `no_preempt_enter`, `no_preempt_exit` or `preemption_masked` anywhere -- and it named the wrong static; both now describe what is there and the guard is stated to be the only protection on this path. The build passed with no new warnings, the host suite is 626 of 626, and the image flashed last is 2631808 bytes with sha256 `233d8b802ac4b35f8fceb66293dd43939cd16197e7c709a8de9f0539f9c6f739`, written at `0x20000` with a read-back that matched byte for byte. The operator then typed on the paired K06 over the flashed image and reported the keyboard working, which is User Test PASS; the keyboard is exercised on every boot by the same BLE bring-up the deferrals land in.

#### Next Steps:

The foreign-stack line is characterised and needs no further chase unless a fault recurs, in which case the SP and PC it now prints together with the uptime are enough to tell a genuine esp-wifi fault from a scheduler one. Separate work remains as entry 58 left it: the duplicate LE Create Connection the controller refuses with Connection Already Exists, a `ble forget` command and `ble status` reporting the link rather than advertising, the once-a-second `[hci]` line printed for the first 90 s of every boot, the stale ESP-IDF page in NVS sector 3 where the allow list belongs, and a measurement of Wi-Fi frame loss against the BLE scan pacing before shortening the 15 s reconnect interval. One item is now explicit rather than assumed: `no_preempt_enter` and `no_preempt_exit` exist with no callers, so wrapping the esp-wifi poll and control calls through them is available work, not a mechanism already in place. Driving the PCF85063A would give wall time without the network (RNS-013).

#### Files Modified:

- kernel/src/main.rs
- kernel/src/scheduler/mod.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 60 COMMIT Unreleased 2026-12-13T22:28:53-07:00

#### Coming From:

Unreleased e454bbb

#### Purpose:

Close the first of the open BLE items from entry 58's handoff -- the duplicate LE Create Connection that the controller refused with 0x0B, Connection Already Exists -- after establishing from the source exactly how the connect state machine could issue one.

#### Outcome:

The duplicate create was real, the state machine had a second and worse fault behind it, and both are fixed. Reading the path showed three ways a create could be issued while another was outstanding: the watch gate acted on a matching advertisement whenever a link was down, without excluding `Step::Connecting`, so a match during an attempt armed a second one; the `ConnectPending` arm fired on any command complete rather than the scan-disable it was waiting for, and called `issue_connect` again; and the explicit `connect` path wrote a create straight out with the same absence of a check. `issue_connect` now refuses while `Step::Connecting` is set, which is the single gate both callers pass through, and `connect` refuses before it overwrites `PEER` so a live attempt keeps the address it was issued with. `start_scan` refuses too, because it used to overwrite the step with a scan phase and lose the attempt entirely. The watcher's gate now excludes `Connecting`, `ConnectPending` and `Connected`. The worse fault was what a refused or failed create did to the state: a failed Connection Complete only incremented a counter and left the step at `Connecting`, and the refusal path left it there too, so the machine believed an attempt was in flight forever -- the next create would be refused by the new gate and by the controller, and the keyboard stayed gone until the watch was reset. A failed completion now returns the step to `WatchWait` with the retry paced by `retry_gap`, and a create whose completion never arrives is dropped after `CONNECT_LOST_MS`, which is 12 s against the 4 s supervision timeout the create asks for. The 0x0B reply is now read as what it is: `note_event` handles Command Status for `LeCreateConn` and, on `Status::CONN_ALREADY_EXISTS`, keeps the state at `Connecting` instead of counting a failure, because the controller is saying an attempt of its own is already running; only a genuinely refused create moves the step back. A successful create whose completion arrives after its own command reply, which is the usual ordering, is repaired from `Connecting` to `Connected` when a handle exists, so the new watchdog cannot mistake a live link for a lost event. Three counters were added -- `ble_create_fails`, `ble_create_lost` and `ble_create_busy` -- and exposed through `ble hci`, which is what will make a recurrence of 0x0B legible rather than a guess. On the way, `ble conn` and `ble step` were found to label the state one number too low, so a connected link printed `idle` and a connecting one printed `connected`: both maps were corrected against `ble_hci::step_number` and step 4, a scan-disable state that no longer exists, is named rather than falling through. Measured on the watch: nine hard-reset boots all reached the shell with the keyboard connected and subscribed in 2032 to 2083 ms, one scan, no panic, and the three create counters at zero; and a deliberate `ble disconnect` was followed by `link: none (watching)`, then `link: none (connecting)`, then `link: handle 0x0001 (connected)` at 42 s, with `ble_disconnects` at 1 and `ble_last_disc_reason` 0x16, the requested local termination, and the counters still zero. The duplicate-create path itself was not reproduced on the bench -- the keyboard is bonded and connects on the first attempt, so no second create was ever armed -- and that is stated rather than glossed: what is proven is that the state machine can no longer issue one, and the counter that would show it is in place. The build passed with no new warnings, the host suite is 626 of 626, and the image flashed last is 2633600 bytes with sha256 `609c1b0d7eb219e3e28e3095ddfe258a3c58121d14cd8ad678c6a39237dc83f8`, written at `0x20000` with a read-back that matched byte for byte. The operator then typed on the paired K06 over this image and reported the keyboard working, which is User Test PASS.

#### Next Steps:

Item 2 of the open list is next: a `ble forget` command, so a keyboard paired to another host can be dropped from the console instead of needing its pairing button. `smp::forget_bond` already exists and only the automatic 0x06 path calls it, so this is an ioctl and a subcommand. After that, items 3 to 7 stand as entry 59 left them: `ble status` reporting the link rather than advertising only, which now has the corrected step labels to build on, the once-a-second `[hci]` line, the stale ESP-IDF page in NVS sector 3, a Wi-Fi frame-loss measurement before shortening the 15 s scan pacing, and wiring `no_preempt_enter`/`no_preempt_exit` through the esp-wifi calls that nothing calls them from yet.

#### Files Modified:

- kernel/src/drivers/ble_hci.rs
- userland/apps/src/bin/ble.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 61 COMMIT Unreleased 2026-12-13T22:38:49-07:00

#### Coming From:

Unreleased a6c52e3

#### Purpose:

Add the `ble forget` command that entry 58 listed as missing, so a bond that has gone stale can be cleared from the console instead of needing the keyboard's pairing button.

#### Outcome:

`ble forget` exists and clears both records, not just the bond. A new ioctl, `BLE_FORGET` (18), only sets a flag; the work is done by `service_forget` at the top of `ble_hci::poll`, in the net task, because erasing and rewriting the settings sector takes 45 to 50 ms and must not run under a kernel Mutex or block a userland syscall. It erases the bond (settings tag 2) through the existing `smp::forget_bond`, erases the remembered keyboard address (tag 1), clears the in-memory `KNOWN_KBD`, `TARGET` and `PEER`, and then disconnects if a link is up, in that order so a disconnect cannot race a re-store. The address had to go with the bond: keeping it would have left the watch matching the keyboard on sight and re-pairing immediately, so the command would have read as "pair again" rather than "stop using this keyboard". The name watch is deliberately left running, which returns the watch to its state before any pairing -- a keyboard put into pairing mode is found by name, and one that advertises nameless in reconnect mode is ignored. Measured on the watch, with the settings sector backed up first because the test destroys a working bond: `ble forget` logged `bond erased, remembered address erased`, `ble conn` went from `handle 0x0001 (connected)` to `none (watching)`, `ble hci` showed `ble_peer: none`, `ble_known_kbd: none` and `smp_state: Idle`, and the keyboard then re-paired by name 18 s later -- pairing request at 34.8 s, encrypted with the STK at 35.8 s, bonded and key stored at 36.2 s in 45 ms, subscribed with 6 CCCDs at 37.3 s, and the address re-stored at 37.3 s in 47 ms. A reset on that build reconnected from the new bond: `known keyboard ... (from settings)`, `encrypting with stored key at 4229 ms`, `subscribed at 5930 ms (6 CCCDs)`, and `link: handle 0x0001 (connected)`. One limit this exposed is worth recording as behaviour rather than as a defect: because the K06 advertises its name in pairing mode, forgetting a keyboard that is awake and nearby results in a fresh bond within about 20 s, so `ble forget` is only a lasting removal while the keyboard is off, away, or paired to another host -- removing a bonded keyboard from the watch for good would need `ble unwatch` as well. The build passed with no new warnings, the host suite is 626 of 626, the reference set still parses as YAML at 86 records with unique ids, and the image flashed last is 2634512 bytes with sha256 `2cd33ac679751984cf03d14fb12023f878dff0e71c04cca3e470f1777fcf9023`, written at `0x20000` with a read-back that matched byte for byte. The settings sector backup taken before the test was not restored, deliberately: the fresh bond written by the re-pair is the one the watch now holds, and it was verified to reconnect after a reset.

#### Next Steps:

Item 3 of the open list is next: make `ble status` report the link rather than advertising state alone, which now has the corrected step labels from entry 60 to build on. Then, in the order the list has them: the once-a-second `[hci]` line printed for the first 90 s of every boot, the stale ESP-IDF page in NVS sector 3, a Wi-Fi frame-loss measurement before shortening the 15 s scan pacing, and wiring `no_preempt_enter`/`no_preempt_exit` through the esp-wifi calls that nothing calls them from yet. If a bonded keyboard ever has to be removed rather than merely reset, `ble unwatch` plus `ble forget` is the combination that would do it, and that is worth a sentence in the README's known limits when item 3 touches the same paragraph.

#### Files Modified:

- kernel/src/drivers/ble.rs
- kernel/src/drivers/ble_hci.rs
- userland/apps/src/bin/ble.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 62 COMMIT Unreleased 2026-12-13T22:46:47-07:00

#### Coming From:

Unreleased 8d39918

#### Purpose:

Make `ble status` report the link rather than advertising state alone, the third open item from entry 58, and settle a scanning-flag contradiction the new output exposed on its first run.

#### Outcome:

`ble status` now answers the question it is asked. `ble_hci::status_summary` builds one summary -- a link line with the handle and the state-machine step, the peer, whether the link is encrypted, whether ATT has subscribed with its CCCD count, the key counters, the remembered keyboard and the watch counters -- and both callers use it: the `/dev/ble0` read path, which used to return exactly one of `state: advertising as 'EspressoOS'` or `state: inactive` and so told a watch with a connected, typing keyboard that it was inactive, and the kernel shell's `ble status` builtin, which printed the same misleading pair. A connected keyboard now reads `state: connected (handle 0x0001, step 7 connected)`. The userland tool's 128-byte buffer was replaced by a loop over a 256-byte one, because the summary outgrew it and a single read would have cut the output off mid-line while still looking complete. Three fields were then corrected because the first run printed them while there was no link at all: the peer address, which lingers from the last connection, the CCCD count, which lingers from the last subscription, and the SMP state, whose `Idle` was being reported as `negotiating`; `peer`, `security` and the CCCD count are now shown only while a link exists, and otherwise read `none (no link)`, `n/a (no link)` and `not ready (step N)`. The first run also showed `scanning: yes` in two reads nine seconds apart while the state machine sat in `WatchWait`, which was a real defect rather than a display problem: a disconnection that arrives while a scan is running moves the state to `WatchWait`, and the end-of-window arm only runs from `Scanning`, so the disable was never written and `SCANNING` stayed true for the rest of the boot, with the controller scanning continuously and taking that airtime from the Wi-Fi station -- precisely what the 15 s pacing exists to prevent. `poll` now reconciles the flag against the state after the event drain and, when it disagrees and no scan is legitimately in progress, writes the disable and clears it, counting the repair in a new `ble_scan_reconciles` field of `ble hci`. Measured on the watch over one boot: `ble status` at 13 s read connected, encrypted, ATT ready with 6 CCCDs; a `ble disconnect` at 20 s logged `[ble] scan was left running in step 8; disabled`; the two reads at 23 s and 32 s both reported `no link`, `peer: none (no link)`, `security: n/a (no link)`, `att: not ready (step 0)` and `scanning: no`; the watch reconnected from the stored key at 35.7 s, subscribed at 37.8 s, and the read at 40 s reported connected again. No panic and no fault in the run. The build passed with no new warnings, the host suite is 626 of 626, the reference set parses as YAML at 86 records with unique ids, and the image flashed last is 2637216 bytes with sha256 `74b7ffb5b51816f577e820433fa52e2019f42184073b9315b31f907139134e7d`, written at `0x20000` with a read-back that matched byte for byte. The operator then ran `ble status` on this image and reported it as correct, which is User Test PASS.

#### Next Steps:

Item 4 of the open list is next: remove the once-a-second `[hci]` line that prints for the first 90 s of every boot, keeping the counters behind it, which `ble hci` and `ble status` now expose. Then the stale ESP-IDF page in NVS sector 3, a Wi-Fi frame-loss measurement before shortening the 15 s scan pacing, and wiring `no_preempt_enter`/`no_preempt_exit` through the esp-wifi calls. One thing the scan-flag repair leaves behind: it stops a scan that outlived its state, but the transitions that produce that state disagreement were not all rewritten, so a recurrence would show up as a non-zero `ble_scan_reconciles` rather than as silent airtime loss, and that number is worth watching on the next soak.

#### Files Modified:

- kernel/src/drivers/att.rs
- kernel/src/drivers/ble.rs
- kernel/src/drivers/ble_hci.rs
- kernel/src/shell/commands/mod.rs
- userland/apps/src/bin/ble.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 63 COMMIT Unreleased 2026-12-13T22:51:33-07:00

#### Coming From:

Unreleased d798e83

#### Purpose:

Remove the once-a-second `[hci]` diagnostic line that printed for the first 90 s of every boot, the fourth open item from entry 58, keeping the counters it existed to show.

#### Outcome:

The line is gone and nothing it measured was lost. It was added to answer one question -- whether the 45 s silence after link-up was packets not arriving or packets arriving and not being read -- and it printed once a second for the first 90 s of every boot long after that was settled, several hundred lines of console noise per boot on the same UART that carries the boot log and the shell. The three counters it separated (`HCI_READS`, `HCI_EMPTY`, `NO_CONNECTOR`) are still incremented where they were; they, and the watch counters that were only ever printed on that line (`WATCH_SCANS`, `NAME_HITS`, `MATCH_HITS`), are now six fields of `ble_hci::render`, so `ble hci` reports them on demand and nothing prints unless asked. That is the shape the other diagnostics already had, and it means the answer to that question is still recoverable from a running board rather than only from an archived log. Measured on the watch: a 40 s boot produced zero `[hci]` lines where the previous image produced roughly thirty, the keyboard still connected and subscribed in 2085 ms on one scan, no panic or fault appeared, and `ble hci` at 12 s reported `ble_hci_reads: 62`, `ble_hci_empty: 739`, `ble_hci_no_connector: 0`, `ble_watch_scans: 1`, `ble_name_hits: 9` and `ble_match_hits: 6` alongside the existing fields, which are the same numbers the line used to carry. The build passed with no new warnings, the host suite is 626 of 626, and the image flashed last is 2637040 bytes with sha256 `0cfd4375a09bc3e29a36418d2d6cbe4494ed77f3aa3f70822a1fb567f803442f`, written at `0x20000` with a read-back that matched byte for byte.

#### Next Steps:

Item 5 of the open list is next: the stale ESP-IDF NVS page in sector 3 at `0xc000`, which FLS-003 records as dead data left by the watch's previous firmware where the Reticulum allow list belongs. It is dead because esp-wifi's NVS hooks are `todo!()` stubs, and every writer erases its sector first, so either writing the allow list or erasing the region closes it; the decision to make first is which. After that: a Wi-Fi frame-loss measurement against the 15 s scan pacing before shortening it, and wiring `no_preempt_enter`/`no_preempt_exit` through the esp-wifi calls that nothing calls them from. If the 45 s question ever reopens, the numbers that answered it are now in `ble hci` rather than in a boot log.

#### Files Modified:

- kernel/src/drivers/ble_hci.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 64 COMMIT Unreleased 2026-12-13T22:54:04-07:00

#### Coming From:

Unreleased 2a0e5cc

#### Purpose:

Close the fifth open item from entry 58 -- the stale ESP-IDF NVS page in sector 3 at `0xc000` -- by erasing it, the option chosen by the operator, after FLS-003 recorded it as dead data where the Reticulum allow list belongs.

#### Outcome:

Sector 3 is blank and nothing else in the NVS partition moved. The header was read before touching anything and matched the recorded state word exactly: `fc ff ff ff 65 00 00 00 fe ff ff ff ff ff ff ff` at `0xc000`, which is FLS-003's 0xFFFFFFFC plus an NVS sequence number, so the page was confirmed to be the artifact the record names rather than assumed from it. Only the 32-byte header was read before the erase; no record body was ever dumped, in keeping with TOL-005, although the page belonged to the previous firmware and not to this one. `espflash erase-region` erased `0xc000` for 4096 bytes and a full-sector read back found 4096 bytes of 0xFF with no non-0xFF byte anywhere. The blast radius was checked rather than trusted: sector 5 at `0xe000`, which holds the settings record with the BLE bond and is a secret, read 4096 bytes with the `ESET` magic and version 1 both before and after and was byte-identical across the erase, and sectors 0, 1, 2 and 4 still began `EWC1`, `ESHK`, `ERNS` and `ERPK`, so the Wi-Fi credentials, the SSH host key seed, the Reticulum identity and the peer keys were all untouched. The board was then booted on the image from entry 63 and behaved as before: the remembered keyboard was found and encrypted with the stored key at 4249 ms, subscribed in 2034 ms on one scan, Wi-Fi associated at 7273 ms after 1366 ms and took 10.10.0.18 by DHCP, the SSH host key loaded with the same fingerprint, and there was no panic, no Guru Meditation and no `[hci]` line -- which is the evidence that nothing in this kernel depended on the stale page, as FLS-003 predicted from esp-wifi's `todo!()` NVS stubs. FLS-003 was revised in place: its statement now says the sector was erased and reads as 0xFF, its consequence says the allow list now has a blank sector instead of one it first has to destroy, and its verification records the header, the erase, the read-back and the neighbour check. The README's partition map now says `(sector blank)` instead of `(a stale ESP-IDF page on this watch)`. No code changed and no image was flashed for this cycle; the erase was a flash operation on the watch and the boot above ran the entry 63 image.

#### Next Steps:

Two items remain from entry 58's list. First, a measurement of Wi-Fi frame loss and latency at the current 1 s in 15 s BLE scan pacing before shortening it, since the 15 s was chosen from entry 79's 50 to 75 percent loss under continuous scanning and shortening it without a number would trade the network for reconnect speed on a guess. Second, wiring `no_preempt_enter`/`no_preempt_exit` through the esp-wifi poll and control calls, which nothing calls them from today, so the guard in `preempt_switch` is still the only protection on that path. The Reticulum allow list now has a blank sector to be written into whenever it is implemented; nothing reads or writes it yet.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: PASS
- User Test: PASS

---

## 65 COMMIT Unreleased 2026-12-13T23:04:39-07:00

#### Coming From:

Unreleased 47aced8

#### Purpose:

Delete the `no_preempt_enter` / `no_preempt_exit` / `preemption_masked` primitive and the comment claiming it protected anything, the last item from entry 58's list, after establishing that nothing in this tree called it and that it could not have covered the frames it was written for.

#### Outcome:

The primitive is gone and the claim with it. `kernel/src/scheduler/mod.rs` loses the `NO_PREEMPT` counter and its three functions, and the block comment that said the driver wrapped its esp-wifi poll and control calls through them -- a mechanism that did not exist, since a grep over `kernel/src` and `userland` found only the definitions. The replacement comment records why the primitive was removed rather than wired up, in three parts. Nothing ever called it, so the guard in `preempt_switch` has been the only protection these frames have ever had, and the measurements from entry 59 say that is enough: zero to five deferrals a boot, none in several, no fault in thirteen boots. It could not have covered most of them even if wired: esp-wifi's own timer ISR in `src/timer/xtensa.rs` calls `do_task_switch` unconditionally at `Priority2` and 100 Hz, so it replaces this scheduler's current task mid-run and the foreign frame appears when our Level-1 tick lands afterwards, at a moment when no mask of ours would be set -- which is why the logged `cur` values were `panel` and `net` rather than anything holding a driver lock. And the counter was global, not per-core, so a working version would have suppressed preemption on the other core under `smp`; making it per-core would be a new mechanism, not a repair of an existing one. What deleting it changes in the image is itself evidence about how dead it was: the new image differs from entry 63's in 34 bytes, of which 32 are the appended SHA-256 and two are rodata. Parsing the image's segment table shows the 1 MB code segment at `0x42000020` is byte-identical, and the two rodata bytes sit in the type-0x1b panic-format metadata table, at an entry whose length field changed because the removed functions' call-site entries no longer count. So LTO had already eliminated the code and the primitive cost nothing at run time, which is the strongest form of the argument for removing it. Verification on the board: three boots with the keyboard asleep produced `no keyboard after 10004 ms (10 scans)` and a scan that returned eight advertisers -- `TY`, `Bespoke Washer`, `ET-2800 Series` and five unnamed, at -68 to -89 dBm -- without `D1:13:38:F6:3A:FF` among them, which is what established the absence as the keyboard's sleep rather than a fault in this build; the operator then woke the keyboard and a fourth boot found it advertising `AdvDirectInd` at -44 dBm at 3996 ms, ran the `c1`/`s1` selftest, encrypted with the stored key at 4670 ms, subscribed in 2081 ms on one scan, and Wi-Fi associated at 7310 ms with 10.10.0.18 by DHCP. One foreign-stack deferral was logged at 7921 ms and none other; the `[hci]` line stayed gone. The build passed with no new warnings, the host suite is 626 of 626, and the image flashed last is 2637040 bytes with sha256 `4e067ca9213662838e31ddb424cd21a7b71eb693a6be70ed1bdc978862b1fa4e`, written at `0x20000` with a read-back that matched byte for byte.

#### Next Steps:

Every item from entry 58's list is now closed except in the one sense that matters: an item intentionally left alone. The Wi-Fi frame-loss measurement against the 15 s BLE scan pacing was decided against by the operator on 2026-12-13, so the pacing stays at 1 s in 15 s with the reasoning entry 79 recorded and no change pending. What remains on the project are the older, larger gaps rather than this list: the undriven PCF85063A at `0x51` for wall time without a network (RNS-013), the CST9217 touch controller, the unused edge strips of the glass, and the Wi-Fi/Ethernet work the README lists as untested here. Nothing in the BLE host is known broken: pairing, bonding, reconnect, forget, status, the connect state machine and the foreign-stack deferral all have measurements behind them as of this entry.

#### Files Modified:

- kernel/src/scheduler/mod.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 66 COMMIT Unreleased 2026-12-13T23:14:17-07:00

#### Coming From:

Unreleased 8530400

#### Purpose:

Drive the PCF85063A real-time clock at I2C `0x51` and give it a rank in the clock ladder, the first step of qualifying this watch's time system, taking the register map and the integration shape from Escapement's measured probe rather than from a datasheet.

#### Outcome:

The watch now knows the date with no network, and the ladder has four ranks. `drivers::pcf85063a` reads the chip at boot and offers the reading to the clock, which steps to it before `rns::init` runs, and writes the clock back to the chip once a minute whenever something above it owns the time. The register map came from Escapement's `probes/rtc-probe/main/probe.c` and its device-tree patch, both measured on this board: `Control_1` at 0x00 with bit 5 the STOP flag, seconds at **0x04** rather than 0x02, BCD fields, and the oscillator-stopped bit in the seconds register. That mattered: the first read here used 0x02 and decoded nonsense, and the corrected read returned `54 06 06 14 01 12 26` at 0x04 with `Control_1 = 0x00`, which is 2026-12-14 06:06:54 UTC against a system clock at 06:08:47. The ladder gained `Source::Rtc` at rank 1 and the three existing ranks moved up by one so `GpsFix` stays on top: GpsFix 4, Ntp 3, GpsRtc 2, Rtc 1, Unset 0. `Rtc` takes the same 1.5 s deadband as the other whole-second source, because the chip is read to one second and its own accuracy is worse than that resolution. Three decisions are recorded in the driver and worth stating: the chip is not written when it reads as 1970, which is Escapement's `S01hwclock` year gate and is there because overwriting good time with a wrong one makes the next boot worse; `render` reports presence from a flag set by the last successful read rather than probing the bus, because a `/proc` read must not put I2C traffic on the bus, the mistake `gps::render` records; and the write-back is rate-limited to one a minute so the shared bus is not chattered on. Measured on the watch over one boot: `[clock] stepped 1797228595339527 us forward from rtc` at 2660 ms, `/proc/net/rns` reading `rtc_present: yes`, `rtc_time: 1797228598`, `rtc_bad: 0`, then SNTP associating at 15229 ms and logging `[clock] stepped 112160252 us forward from ntp`, after which `clock_source` read `ntp` at rank 3 and `[rtc] wrote 1797228723 (unix) back to the PCF85063A from ntp` persisted it; at 97 s `rtc_time: 1797228804`, which is the written value plus the 81 s elapsed, with `rtc_reads: 44`, `rtc_bad: 0` and `rtc_writes: 1`. The chip was 125 s behind SNTP, which is the drift that puts it at the bottom of the ladder. A final raw register read through the debug console returned stale bytes because the kernel's own traffic moves the chip's register pointer between the tool's pointer write and its read; that is an artifact of that tool, not of the driver, and `rtc_time` from the driver's own `write_read` is the evidence that stands. The build passed with no new warnings, the host suite is 626 of 626, the reference set parses as YAML at 86 records with unique ids, and the image flashed last is 2642032 bytes with sha256 `dd71505f0fcf200bfda943669fa28d3e0827fd6b26a41a91f1ab2c94ccb45a49`, written at `0x20000` with a read-back that matched byte for byte. RNS-013 was revised for the driven RTC and the README's three claims that it was unaddressed were corrected. The operator then ran `date -u` on this image and reported it correct, which is User Test PASS.

#### Next Steps:

The GNSS is the remaining tier and the second step of this work: the receiver is a u-blox module on UART1 at TX 43, RX 44, while `drivers::gps` speaks I2C at 0x10 to a part that is not fitted, so both GPS ranks are unreachable. That needs a UART-backed NMEA reader and the NMEA parser already in `gps.rs` reused behind it, and Escapement's bring-up notes are the place to start. Two things to check first on this board: whether the receiver's UART needs an enable or a rail from the AXP2101 or the XL9555, and what baud rate it starts at. Until then the ladder is complete in code and accurate in operation for the two ranks that can speak, and a boot with no network now stamps plausible time instead of 1970.

#### Files Modified:

- kernel/src/drivers/pcf85063a.rs
- kernel/src/drivers/clock.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/rns/mod.rs
- kernel/src/main.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 67 COMMIT Unreleased 2026-12-13T23:59:52-07:00

#### Coming From:

Unreleased 88eb130

#### Purpose:

Drive the u-blox MIA-M10Q GNSS receiver on UART1 and give it the top two rungs of the clock ladder, the second step of qualifying this watch's time system, using the wiring and behaviour Escapement and TinyDesk measured on this board rather than inferring either.

#### Outcome:

The watch sets its clock from satellites, and GPS now outranks SNTP. `drivers::gnss` raises the AXP2101's BLDO1 to 3.3 V, opens UART1 at 38400 8N1 on TX 43 / RX 44, and reads NMEA in its own 5 ms task; RMC status A goes in at `GpsFix` and anything else at `GpsRtc`, so a fix and a time-only reading land on the two rungs the ladder already had above NTP and the RTC. The wiring, the register for the rail and the pin direction all come from TinyDesk's `ports/twatchultra/main/gps.c` and `power.c` and from Escapement's GPS-001, which were measured on this board on 2026-11-12. The rail was the reason this tree had never heard the receiver: the boot PMU dump read `BLDO1=0x0d`, which is 1.8 V by the AXP2101's 500 mV plus 100 mV rule, where TinyDesk writes 3.3 V; at 3.3 V the first probe read 3280 bytes in 65 s with zero checksum failures. Three defects were found by measurement and none by reading, and each would have shipped a driver that looked finished. First, `clock::render` held `SLEW` and then called `slew_now`, which locks it again, so any read of `/proc/net/rns` while a correction was in flight panicked the board with "Kernel Mutex deadlock detected"; that bug predates this work and was invisible because nothing had ever slewed while the file was read, and the GNSS driver submitting a correction is what exposed it. Second, draining the receiver from the heartbeat lost most of the stream, and a 500 ms reader spliced sentence fragments together, which read as "the parser never sees an RMC" when in fact `gnss_rmcs` was zero. Third, moving the drain into the net loop raised the capture but was still short, because that loop does not iterate at its nominal 10 ms idle. A dedicated task sleeping 5 ms fixed both, and this entry's original explanation of why -- that 38400 baud produces 3840 bytes a second into a 128-byte FIFO and so must be drained every 33 ms -- was wrong and is corrected here. Measured on 2026-12-14 (entry 68): the module emits about 650 bytes a second, not 3840, which is 13.6 sentences of 48 bytes and matches Escapement's GPS-002 count of 12.5 a second; the FIFO therefore takes about 197 ms to fill and a 5 ms drain has a twentyfold margin. The loss that remained after the dedicated task was starvation rather than drain rate, and it is what the 3% below turned out to be. Measured on the watch after those fixes: at 20 s `gnss_rmcs: 14`, `gnss_sats: 6`, `gnss_submits: 13`; at 120 s `gnss_bytes: 83123`, `gnss_rmcs: 114`, `gnss_bad: 2`, `gnss_overflow: 0`, and `clock_source: gps_fix` at `clock_rank: 4` with `clock_sntp_last: refused by clock (better source)` and `[clock] slewing 1511058 us over 60000 ms from gps_fix`. The operator then rebooted the watch and left it running, and a read of the live system reported `clock_source: gps_fix`, `clock_rank: 4`, `clock_steps: 1`, `gnss_fix: yes`, `gnss_sats: 6`, `gnss_rmcs: 89`, `gnss_overflow: 0`, `gnss_rx_errors: 0`, and `$GNRMC,065904.00,A,3317.63670,N,11152.85797,W,0.200,,141226,,,A,V*08` against `date -u` reading 06:59:00 UTC on 14 Dec 2026, which is User Test PASS. One measured imperfection is recorded rather than rounded away: `gnss_bad` was 38 of 1179 sentences, about 3%, and a later run showed it arriving in bursts with `overflow` climbing alongside, so it was the splicing fault after all, at a lower rate; the clock was unaffected because one good RMC a second is enough. Entry 68 found the cause -- the reader being descheduled for longer than the ~197 ms the FIFO takes to fill -- and removed it. The build passed with no new warnings, the host suite is 626 of 626, the reference set parses as YAML at 86 records with unique ids, and the image flashed last is 2669072 bytes with sha256 `27301342d01f9e0ee880417c7326e2368d374429b05f0eb524faa7e9f2c70e7b`, written at `0x20000` with a read-back that matched byte for byte.

#### Next Steps:

The 3% of sentences that fail to parse is the next thing to chase: `gnss_bad` climbs with `gnss_overflow` and `gnss_rx_errors` both zero, so the bytes are arriving complete and something rejects them, which points at the line assembler or at a sentence this parser refuses rather than at the FIFO. The second step is the test the operator deferred until all three sources existed: power the Wi-Fi access point down, reboot, and confirm the clock comes up from the PCF85063A and is then displaced by `gps_fix` with `clock_sntp_attempts` climbing and never succeeding. `drivers::gps::render` still prints `gnss_fix: unknown` and `gnss_time: -` from the old I2C path and should be dropped from the `/proc` output now that `drivers::gnss` reports the real receiver. `drivers::gps::render` should be retired from the `/proc` output once nothing needs the old path, since it prints `unknown` beside a working receiver.

#### Files Modified:

- kernel/src/drivers/gnss.rs
- kernel/src/drivers/clock.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/rns/mod.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 68 COMMIT Unreleased 2026-12-14T00:25:30-07:00

#### Coming From:

Unreleased a90fc54

#### Purpose:

Chase the three percent of NMEA sentences that failed to parse, which entry 67 recorded as an unexplained imperfection, and correct the explanation of the stream loss that entry shipped with.

#### Outcome:

The failures are gone, and entry 67's arithmetic was wrong. Measuring rather than reasoning settled both. The module does not saturate its 38400 line: over a four-minute run `gnss_bytes` grew at about 650 bytes a second, which is 13.6 sentences of 48 bytes and matches Escapement's GPS-002 count of 12.5 a second, so the 128-byte FIFO takes about 197 ms to fill and a 5 ms drain has a twentyfold margin -- not the 33 ms that 3840 bytes a second would imply, which is what entry 67 asserted and what the source comment repeated. The failures had also been misclassified once: adding a counter that separates a failed checksum from a well-formed sentence with no time in it showed `gnss_no_time_yet` at 0 or 1 while `gnss_bad` climbed, so every failure was checksum damage and none was the receiver honestly saying it did not know the time yet. Capturing the offending sentences verbatim showed what the damage was: `$GNRMC,071510.00,A,3317.63514,N,11152.85580,W,0.877,,141G26,,,A,V*0B` has one byte wrong, `$GNRMC,071325.00,...,141226,,,GSA,A,3,$GNVTG,169.18,T,,M,...` is two sentences spliced, and several are short by a field -- and `gnss_overflow` climbing alongside meant newlines were being lost, since that counter only moves when a line passes 128 bytes without one. So bytes were disappearing before the parser saw them, in bursts. A `gnss_fifo_full` counter settled the cause directly: it counts drains that returned a full 128-byte buffer, which means the FIFO had already overflowed before that call arrived, and `gnss_peak_drain` read exactly 128 on every sample of a clean run while `fifo_full` stayed at zero -- the buffer was always full when read, so the reader was being descheduled for longer than the ~197 ms it takes to fill. Raising the reader from `PRIO_DEFAULT` to `GNSS_PRIO` 24 fixed it: over four minutes `gnss_bad` went from 108 to 1, `gnss_overflow` from 81 to 0, `gnss_fifo_full` stayed 0, and `gnss_rmcs` advanced at exactly one per second to 233, where the corrupt run had counted 445 RMCs over 240 s because spliced fragments were being counted as attempts. The one remaining failure in 3314 sentences is 0.03%. Entry 67 was corrected in place rather than superseded, following the convention this log uses for records that were wrong when written: its claim that the module produces 3840 bytes a second into a 128-byte FIFO and must be drained every 33 ms is replaced with the measured 650 bytes a second and 197 ms, and its statement that the 3% was not the splicing fault is replaced with the finding that it was, at a lower rate. The `gnss.rs` module comment was corrected the same way, and the three new counters (`gnss_polls`, `gnss_peak_drain`, `gnss_fifo_full`) were left in `ble`-style `/proc` output because they are what made the diagnosis possible. The build passed with no new warnings, the host suite is 626 of 626, and the image flashed last is 2670208 bytes with sha256 `77eb3c608b2d33154feb2de1978119edd6dd15c1eb4b3eba80c39e0dcb7355b2`, written at `0x20000` with a read-back that matched byte for byte.

#### Next Steps:

The test the operator deferred is still the next one: power the Wi-Fi access point down, reboot, and confirm the clock comes up from the PCF85063A and is then displaced by `gps_fix` with `clock_sntp_attempts` climbing and never succeeding, which is the only outstanding question about the three-tier ladder. `drivers::gps::render` still prints `gnss_fix: unknown` and `gnss_time: -` from the retired I2C path and should be dropped from the `/proc` output now that `drivers::gnss` reports the real receiver. The FIFO counters can stay: they cost nothing and they are the difference between diagnosing the next burst of corruption in one run and inferring it across four.

#### Files Modified:

- kernel/src/drivers/gnss.rs
- kernel/src/main.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 69 COMMIT Unreleased 2026-12-14T00:41:35-07:00

#### Coming From:

Unreleased 0d2e32e

#### Purpose:

Run the test the time system had been waiting on since entry 66 -- boot with no network and confirm the clock comes up from the PCF85063A and is then taken over by the GPS receiver -- by removing the watch's Wi-Fi credentials in a way that could be undone exactly.

#### Outcome:

The ladder works in the order intended with no network at all, and the watch was restored to its previous state afterwards. The compile-time credentials in `kernel/src/wifi_credentials.rs` are the template's placeholders, so the real SSID and passphrase exist only in the NVS credential sector at `0x9000`; that made the test reversible without touching any other device. Sector 0 was read first (`EWC1`, sha256 `b0ce81c0949ad6b02e08938be81df0402696d1c4dfbf2381285d094da45bd1c0`, a copy kept alongside), erased with `espflash erase-region`, and confirmed to read as 4096 bytes of 0xFF. The watch was then reset and left to run for three minutes. It booted with `[rtc] seeded the clock from the PCF85063A at uptime 2783 ms` -- 2.8 s, no network, no sky -- and the network attempt read `[net] connecting to SSID 'your-2.4GHz-ssid'`, the placeholder, so association could not succeed. By 12 s the clock already read `clock_source: gps_fix` at `clock_rank: 4` with `gnss_sats: 4` and `gnss_rmcs: 10`, and it held there through samples at 45 s (5 satellites, 43 RMCs), 80 s (6, 78), 122 s (0, 103) and 172 s (6, 152), with `date -u` advancing correctly the whole time from 07:36:19 to 07:38:57 UTC. `clock_sntp_attempts` stayed at 0 throughout and `clock_sntp_last` read `none`: with no link there was never an NTP candidate, so this was not SNTP being refused by rank but SNTP never running, which is a different and stronger statement than the test was written to make. One incidental finding is worth recording: at 122 s the receiver reported `gnss_fix: no` and `gnss_sats: 0`, and the clock stayed on `gps_fix` with `clock_now` still advancing, which is the ladder's no-backwards-step rule holding through a momentary loss of fix rather than demoting the source. The sector was then written back from the backup and read back byte-identical to it, and a further reset confirmed the restore was real rather than assumed: `[net] connecting to SSID 'yogurt'`, `[net] associated at uptime 15647 ms after 1398 ms of waiting`, `[net] DHCP IP acquired: 10.10.0.18`, with the RTC still seeding at 2783 ms and `date -u` correct. Two notes on method, because both cost time. `wifi forget` from the console never took effect -- the sector read back unchanged twice, and the console returned nothing at all on a stale handle -- so erasing the sector directly was used instead; it is deterministic and its result is readable. And the USB-Serial-JTAG endpoint re-enumerates on every reset, which invalidated a held serial handle three times; a reset through the same handle with DTR/RTS survived it and is the technique the later runs used. The build and image are unchanged from entry 68, no code was modified, and the host suite remains 626 of 626.

#### Next Steps:

The time system as specified is complete and measured: RTC at boot with no network, GPS above it, SNTP above that when there is a link, and a manual set on top. What remains is small and named in entry 68: `drivers::gps::render` still prints `gnss_fix: unknown` and `gnss_time: -` from the retired I2C path and should be dropped from `/proc/net/rns` now that `drivers::gnss` reports the real receiver. Beyond that the ordering has one untested edge -- GPS loses its fix for long enough that SNTP should reclaim the clock -- which cannot be produced on the bench without either a sky-view schedule or a way to force a source down, and is recorded here rather than pretended to be verified.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: PASS
- User Test: PASS

---

## 70 COMMIT Unreleased 2026-12-14T00:48:06-07:00

#### Coming From:

Unreleased 335ea5e

#### Purpose:

Take a full flash backup of the watch as it now stands and bring the documents up to what entries 66 to 69 actually established, so the next agent starts from a correct record rather than one describing an undriven receiver.

#### Outcome:

The watch is backed up and the documents describe the time system as it now is. A full 16 MiB read of the flash took 184 s and is stored outside the repository as `~/twatch-backup/espressowatch-2026-12-13T2345-time-system-ladder.bin`, 16777216 bytes with sha256 `d8b0ffd2242158f11d5b743a17bcc176bb214dbcd9fd217dd070dc74dadd2181` in the `.sha256` file beside it; it holds the NVS secrets, so under TOL-005 it must never be committed or published, and `backups/` is already in `.gitignore` with the comment saying why. The dump was checked against the records rather than merely hashed: size exactly `0x1000000`, the bootloader magic `0xE9` at 0, the partition-table magic `0xAA50` at `0x8000`, an app magic at `0x20000`, and the six NVS sector magics `EWC1`, `ESHK`, `ERNS`, `0xFFFFFFFF` at the erased sector 3, `ERPK` and `ESET` -- which matches FLS-003 exactly, including the erase from entry 64. The app region is byte-identical to the image flashed in entry 68, sha256 `77eb3c608b2d33154feb2de1978119edd6dd15c1eb4b3eba80c39e0dcb7355b2`, so the backup is a copy of what is actually running and not of a stale write. The README was corrected in four places that entries 66 to 69 had made false: the hardware table gained the GNSS row it never had (MIA-M10Q, UART1 38400 8N1, TX 43 / RX 44 / PPS 13, BLDO1 at 3.3 V), the status bullet now describes a four-rank clock ladder instead of SNTP alone, the known-limits bullet that said the receiver is not driven now says it is driven and that the antenna is the limit, and the changelog-style item 6 no longer calls either time part undriven. In the reference library RNS-013 was revised in place: its statement now describes all four ranks and both drivers, its index row was rewritten to match, and its verification gained the measured no-network case -- an RTC seed at 2783 ms, `gps_fix` at rank 4 by 12 s, and `clock_sntp_attempts` at 0. The record set still parses as YAML at 86 records with unique ids, and the host suite is 626 of 626. No code changed in this cycle and no image was flashed.

#### Next Steps:

The time system is complete and measured; what remains is small. First, `drivers::gps::render` still prints `gnss_fix: unknown` and `gnss_time: -` from the retired I2C-at-`0x10` path beside the working receiver in `/proc/net/rns`, and should be dropped now that `drivers::gnss` reports the real thing. Second, one ordering edge is untested and cannot be forced on the bench: GPS losing its fix for long enough that SNTP should reclaim the clock. Third, the GNSS counters `gnss_fifo_full` and `gnss_peak_drain` should be kept, because they are what turned a 3% corruption rate into a one-run diagnosis, and the same is true of the `ble_create_*` and `ble_scan_reconciles` counters added earlier. Beyond the time system the open work is what the README lists as untested here and the older gaps: the CST9217 touch controller, the unused edge strips of the glass, and the Wi-Fi frame-loss measurement against the 15 s BLE scan pacing, which the operator decided to leave alone on 2026-12-13. The state handed over: `main` at this commit, the watch running the entry 68 image with Wi-Fi associated to `yogurt` at 10.10.0.18 and the K06 bonded at `D1:13:38:F6:3A:FF`; build with TOL-001 and TOL-002, flash the app only at `0x20000` per TOL-006, and note that the USB-Serial-JTAG endpoint re-enumerates on every reset, so a reset should be pulsed through the same handle that will read the console rather than issued by a separate tool first.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 71 COMMIT Unreleased 2026-12-14T07:42:36-07:00

#### Coming From:

Unreleased eede997

#### Purpose:

Retire the stale `drivers::gps` block from `/proc/net/rns`, which printed `gnss_fix: unknown` and `gnss_time: -` from the abandoned I2C-at-`0x10` path beside the working UART receiver, and verify the result on the watch.

#### Outcome:

`/proc/net/rns` now carries one GNSS state block, the one from `drivers::gnss`, and nothing from the retired I2C reader. `crate::drivers::gps::render()` was removed from the render chain in `kernel/src/drivers/rns/mod.rs` and the function itself was deleted from `kernel/src/drivers/gps.rs`; that module remains in the tree because `drivers::gnss` reuses its `checksum_ok` and `parse_rmc` and telemetry still calls its `last_fix`, though `last_fix` reads a cache only the uncalled `submit_time` populates. The README known-limits bullet was amended so it says the older I2C reader is retired and no longer prints a block rather than claiming it still shows `unknown` beside the real receiver. The build passed with no new warnings, the host suite is 626 of 626, and the image is 2669664 bytes, 63.65 percent of the 4 MB slot, with sha256 `2e35add5f30e99edd28cc7e79646573d93993e7685b84a54c5287016a463764a`, written at `0x20000` with esptool reporting a verified hash. The operator directed the agent to run the test on hardware rather than reporting it personally: the USB port enumerated as `/dev/ttyACM0` again, the board was already running the flashed image, and the console read back `cat /proc/net/rns` showing a single consecutive `gnss_*` block from `drivers::gnss` with `gnss_rail: 3.3V`, `gnss_port: 38400 8N1`, `gnss_bytes: 40871`, `gnss_sentences: 713`, `gnss_bad: 1`, `gnss_rx_errors: 0`, `gnss_time: 1797259343`, `gnss_age: 0s`, `gnss_fix: yes`, `gnss_sats: 12`, `gnss_submits: 38`, `gnss_refused: 0`, `gnss_stale: 0`, `gnss_overflow: 0`, `gnss_rmcs: 39`, `gnss_dropped: 0`, `gnss_no_time_yet: 0`, `gnss_peak_drain: 128` and `gnss_fifo_full: 0`; `gnss_fix` and `gnss_time` appeared once each and no `gnss_position` line appeared at all, which is the change under test. The clock was on `clock_source: gps_fix` at `clock_rank: 4` with `clock_now: 1797259342`, the RTC reported `rtc_present: yes`, `rtc_time: 1797259304`, `rtc_writes: 1`, SNTP reported `refused by clock (better source)`, and `date -u` read `Mon Dec 14 14:42:25 UTC 2026`; one `[sched] foreign stack` deferral line naming task `gnss` was also printed, which is the deferred-tick behavior the README documents rather than a new fault. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry: seventy-one of a permitted hundred entries, a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, only eligible source files under Files Modified, and allowed Status values with `User Test: NOT RUN` because the device check was run by the agent and the syntax reserves `PASS` for an operator's reported acceptance.

#### Next Steps:

The time system and its `/proc/net/rns` presentation are now clean, and the small adjacent gap is named rather than fixed: `drivers::rns::lxmf::telemetry_map` still obtains its position from `drivers::gps::last_fix`, whose cache the retired path never fills, so `SID_LOCATION` stays absent even with a live fix and should either move to the UART receiver's state or be dropped. Still open and untested is the ladder edge where GPS loses its fix long enough for SNTP to reclaim the clock, which cannot be forced on the bench without a sky-view schedule or a way to force a source down. The older gaps remain as README lists them: the CST9217 touch controller, the unused edge strips of the glass, and the Wi-Fi frame-loss measurement against the 15 s BLE scan pacing the operator decided to leave alone on 2026-12-13. The watch is running the image from this cycle with Wi-Fi up and the GNSS receiver at a fix; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it intends to read because the USB-Serial-JTAG endpoint re-enumerates on resets.

#### Files Modified:

- kernel/src/drivers/gps.rs
- kernel/src/drivers/rns/mod.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 72 COMMIT Unreleased 2026-12-14T07:56:29-07:00

#### Coming From:

Unreleased cac4596

#### Purpose:

Finish retiring the old I2C GPS path, feed Sideband's LOCATION telemetry from the live UART1 receiver following Escapement's reference, and verify the payload on the watch.

#### Outcome:

The small code-level GPS items are closed and Sideband now receives real position telemetry. `kernel/src/drivers/gps.rs` lost the remaining dead I2C transport (`poll_time`, `submit_time`, `NmeaBuffer`, its statics and `last_fix`) and is now only the shared NMEA parser: RMC now also yields speed (knots converted to m/s) and course, and the module gained `parse_gga` (fix quality, satellites used, HDOP, altitude, position gated on quality) and `parse_gsv` (talker and in-view count), matching Escapement's TinyDesk `ports/twatchultra/main/nmea.c`. `kernel/src/drivers/gnss.rs` validates the checksum of every sentence before dispatch (so `gnss_bad` now counts damaged GGA, GSV and other sentences, not only RMC; 16 of 828 in the final sample), keeps a `Nav` snapshot filled from GGA and RMC, sums GSV satellites in view across talkers with the 400-sentence staleness rule, exposes `position()` for telemetry, and prints `gnss_sats_view`, `gnss_lat`, `gnss_lon`, `gnss_alt_m` and `gnss_hdop` beside the satellites used. `kernel/src/drivers/rns/lxmf.rs` now takes LOCATION from `gnss::position()` and encodes it in Sideband's seven-element positional layout copied from TinyNode's `telemetry_pack`: latitude and longitude scaled by 1e6, altitude, speed and course scaled by 1e2, all as 4-byte big-endian signed binary, accuracy scaled by 1e2 as a 2-byte big-endian unsigned integer, and the UTC timestamp as a uint; accuracy is HDOP times a 5 m ranging error, missing altitude, speed or course are zero because the array is positional, and LOCATION is omitted when there is no fix. Comments in `kernel/src/main.rs` and `kernel/src/drivers/pcf85063a.rs` that named the removed functions were corrected, the README known-limits bullet now describes the telemetry feed, and the reference library's RNS-014 and RNS-019 records gained the LOCATION layout and the measured watch result. `tools/tests/rns_tests.py` gained eight tests for GGA, RMC motion, GSV summing and the seven-element LOCATION scaling; the host suite is 634 of 634 (one skipped), the build passed with no new warnings, and the image is 2674736 bytes at 63.77 percent of the slot with sha256 `7fa80ad7661842ac5483f906f295dd15d1fcd0ef6f4c43a227871b3f918f5dc1`, written at `0x20000` with esptool reporting a verified hash. On hardware, the second boot reported `gnss_fix: yes`, `gnss_sats: 12`, `gnss_sats_view: 22`, `gnss_lat: 33.293871`, `gnss_lon: -111.880986`, `gnss_alt_m: 371.0`, `gnss_hdop: 0.64`, `gnss_overflow: 0` and `gnss_fifo_full: 0` with `date -u` correct; the first boot after flashing hit the intermittent `IllegalInstruction` at PC `0x7fab0000` during Micro-Systemd start, cleared by an esptool reset, and every later boot and the telemetry run completed cleanly, so it is recorded as observed rather than attributed. End-to-end telemetry was verified with a host LXMF client over the configured T-Watch UDP interface: after temporarily allowing the test identity with `rns allow` on the console, a TELEMETRY_REQUEST returned a 251-byte reply carrying sensor ids 1, 2, 15 and 20, and umsgpack decoded LOCATION as seven big-endian entries -- lat 33.293867, lon -111.880972, alt 371.0 m, speed 0.03 m/s, course 0.00 deg, accuracy 2.80 m and timestamp 1797260153 -- against `gnss_hdop: 0.56` at that moment; the allow list was then restored with `rns disallow` and read back as `allow_mode: closed`, `allow_entries: 0`. The operator's own confirmation in Sideband is still pending, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as seventy-two of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should confirm the LOCATION row in Sideband's telemetry panel; the wire payload is already decoded by an LXMF client, so what remains is the graphical client's rendering. The intermittent `IllegalInstruction` seen once during Micro-Systemd start on the first boot after this flash should be watched on subsequent boots; it cleared on reset and matches the BLE-blob pause already recorded in the README, which now has one recurrence after nine clean boots. Still open from before: the ladder edge where GPS loses its fix long enough for SNTP to reclaim the clock, the CST9217 touch controller, the unused edge strips of the glass, and the Wi-Fi frame-loss measurement against the 15 s BLE scan pacing the operator deferred on 2026-12-13. The watch is running the image from this cycle with Wi-Fi associated, the allow list closed with no entries and a GNSS fix held; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/drivers/gps.rs
- kernel/src/drivers/gnss.rs
- kernel/src/drivers/rns/lxmf.rs
- kernel/src/drivers/pcf85063a.rs
- kernel/src/main.rs
- README.md
- tools/tests/rns_tests.py

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 73 COMMIT Unreleased 2026-12-14T08:06:52-07:00

#### Coming From:

Unreleased 37ca278

#### Purpose:

Record the operator's acceptance of the telemetry work from entry 72 and the bench findings that made Sideband connect, and bring the documents to match.

#### Outcome:

The operator confirmed that Sideband telemetry now works on the watch, including the GPS-derived LOCATION and the other sensors, which supersedes entry 72's `User Test: NOT RUN` and closes the graphical round trip RNS-014 was waiting on. Two bench findings between the entry 72 commit and that acceptance explain why the link had not worked for the operator. First, `rnsh` was verified from this host against the watch at destination `bf600b69e8995e61dc3568bbb4a8f853`, derived from the watch's current Reticulum identity `5f1154867c633f28b1cf4ba7007151aa`; the older hash `f85fc4f3f1e8e6e68aa6b6e732be3aa8` recorded in entry 22 belongs to a previous identity and fails with `Could not establish link`, and the watch's counters showed `rnsh_links_opened`, `rnsh_versions`, `rnsh_commands` and `rnsh_exits` each incremented for the test command. Second, Sideband's own configuration was already correct -- `~/.reticulum/config` carries the `T-Watch Ultra UDP` interface listening on 4243 and forwarding to `10.10.0.18:4242`, and Sideband's database had received the watch's `lxmf.delivery` announce `011df8654e418a85dccfbabd93c25110` -- but the watch's Reticulum allow list was `closed`, and `allow_last_refused` named Sideband's identity `bf47faf8b2b9421f95781c49eda57600` with `allow_refusals: 3`. `rns allow bf47faf8b2b9421f95781c49eda57600` on the serial console switched the watch to `allow_mode: list` with `allow_entries: 1`, after which the operator reported telemetry rendering in Sideband including GPS and everything else configured. That allow-list entry is now persisted on the watch and is operator state rather than a code change; no kernel source or image changed in this cycle, and the README status and untested sections and the RNS-014 verification were updated to reflect the confirmed Sideband round trip and the exercised allow list. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as seventy-three of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `README.md` as the only eligible source path under Files Modified, and allowed Status values.

#### Next Steps:

The watch's Reticulum identity is now `5f1154867c633f28b1cf4ba7007151aa`, with `dest` `9170c5069b2c6dd8e5b084518e01ac65`, `lxmf.delivery` `011df8654e418a85dccfbabd93c25110` and `rnsh` destination `bf600b69e8995e61dc3568bbb4a8f853`; the older hash in entry 22 is stale and should not be used. The allow list holds one entry, the operator's Sideband identity; further peers must be added explicitly and a reset should confirm the record persists in sector 4 (`ERAL`). Remaining open work is unchanged: the ladder edge where GPS loses its fix long enough for SNTP to reclaim the clock, the CST9217 touch controller, the unused edge strips of the glass, the Wi-Fi frame-loss measurement against the 15 s BLE scan pacing the operator deferred on 2026-12-13, the intermittent `IllegalInstruction` seen once at boot during Micro-Systemd start, and the untested-on-this-board items the README lists (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 72 image with Wi-Fi associated, GPS at a fix, Sideband's identity allowed and `allow_mode: list`; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- README.md

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 74 COMMIT Unreleased 2026-12-14T08:14:29-07:00

#### Coming From:

Unreleased 6140610

#### Purpose:

Fix the reported `gpio::read` wrong-level behavior on GPIO 37, which had invalidated a display bring-up cycle's pin self-test.

#### Outcome:

The fault was measured rather than assumed, and it was settling delay rather than a broken reader. A temporary probe drove pins high and low and sampled the GPIO input register immediately: on GPIO 37 the pad took between 88 and 134 consecutive reads to follow the output latch in both directions, so the first sixteen immediate reads still showed the old level, while pins 38 and 40 followed within zero reads. GPIO 37 is the panel's reset line with an RC load; `gpio::read` was reading the pad correctly, just before the line had settled. `kernel/src/drivers/gpio.rs` now reads through a helper and, for a pin configured as an output, waits up to `OUTPUT_SETTLE_READS` (1024) reads for the pad to match the output latch, returning the real pad state if it never does so a genuinely stuck or externally forced pin stays visible. A `probe <pin>` diagnostic was added to the `/dev/gpio` text command beside `dump`, printing the immediate read bitmask and the number of spins until the level matched. Stale comments in `kernel/src/drivers/co5300_bb.rs` that said the pin self-test reported GPIO 37 stuck were corrected, and the README's known-limit and known-issues entries now describe the RC settling and the fix. The build passed with no new warnings, the host suite is 634 of 634 with one skipped, and the image is 2675504 bytes at 63.79 percent of the slot with sha256 `222a6bb099daea3653a11363de2562aac01ffd85c5b7a986401de07fdc0960a2`, written at `0x20000` with esptool reporting a verified hash. On the watch after flashing, `echo "probe 37" > /dev/gpio` printed `high: imm=0xffff spins=0 final=1`, `low: imm=0x0000 spins=0 final=0` for both cycles, the same as pin 38, and `gpio mode 37 out`, `gpio write 37 1`, `gpio read 37` returned 1, then `gpio write 37 0`, `gpio read 37` returned 0. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as seventy-four of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator can re-check any GPIO 37 diagnostic or the panel reset path; the reader now returns the driven level after settling and still reports a stuck pad after the bound. Remaining open work is unchanged from entry 73: the clock ladder edge where GPS loses its fix long enough for SNTP to reclaim it, the display redraw cost (dirty-row tracking and partial present, then DMA and a shared framebuffer mapping), the CST9217 touch controller, the unused edge strips of the glass, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items. The watch is running the image from this cycle with Wi-Fi associated, GPS at a fix, Sideband's identity allowed (`allow_mode: list`), and GPIO 37 left as an output driven low after the probe; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/drivers/gpio.rs
- kernel/src/drivers/co5300_bb.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 75 COMMIT Unreleased 2026-12-14T08:15:37-07:00

#### Coming From:

Unreleased 68b3166

#### Purpose:

Record the operator's hardware acceptance of the GPIO 37 readback fix from entry 74, which entry 74 had left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the fix over rnsh on the watch: `gpio mode 37 out` printed the pin configured, `gpio write 37 1` followed by `gpio read 37` returned `1`, and `gpio write 37 0` followed by `gpio read 37` returned `0`, where before the fix a tight drive-then-read read a stuck high level. The same command line also carried `echo 'probe 37' > /dev/gpio`, whose kernel output goes to the serial console rather than the rnsh session stdout, so the probe lines did not appear in the operator's rnsh capture; the userland `gpio read` results alone are the acceptance evidence. No code changed in this cycle and no image was flashed; the watch is running the entry 74 image. Entry 74 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as seventy-five of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The GPIO 37 readback item is closed; remaining open work is unchanged from entry 74: the clock ladder edge where GPS loses its fix long enough for SNTP to reclaim it, the display redraw cost (dirty-row tracking and partial present, then DMA and a shared framebuffer mapping), the CST9217 touch controller, the unused edge strips of the glass, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items. The watch is running the entry 74 image with Wi-Fi associated, GPS at a fix, Sideband's identity allowed (`allow_mode: list`), and GPIO 37 left as an output driven low after the operator's test; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 76 COMMIT Unreleased 2026-12-14T08:46:47-07:00

#### Coming From:

Unreleased 6cc98d4

#### Purpose:

Cut the panel console's keystroke redraw cost from the full-frame 78 to 123 ms by composing and presenting only the text rows that changed.

#### Outcome:

Keystroke redraws on the watch dropped from 84 to 130 ms to 2 to 3 ms, with a full repaint still available for the cases that need it and guarded against being fooled by another client. The change has three parts. `kernel/src/drivers/fb.rs` gained a framebuffer generation counter bumped by every mutation -- `put_pixel`, `fill`, `fill_row`, `draw_text_page`, `draw_text_row_cp`, `/dev/fb0` write and the clear/fill/invert ioctls -- plus `fb::present_band(y_px, h_px)`. `kernel/src/drivers/co5300.rs` gained `present_band(buf, y, h)`, which sets the controller address window to `(ORIGIN_X, ORIGIN_Y + y, DRAW_W, h)` and sends only those rows, with `present` now a call to it for the whole frame. `kernel/src/drivers/panelterm.rs` regained a shadow of the visible grid (`SHADOW`, `SHADOW_FG`, `SHADOW_VALID`, `SHADOW_GEN`) that `redraw()` compares row by row: unchanged rows are skipped, changed rows are composed, and the span from the first to the last changed row is presented as one band. The shadow is recorded valid with the expected framebuffer generation only after a successful present and only if the generation after composing matched the starting count plus the rows composed, so a concurrent writer forces a full repaint on the next redraw; `/proc/panel` now also reports `panel_rows_drawn`, `panel_rows_skipped` and `panel_present_bands`. Profiling before the change measured 128 keys across 18 redraws in the 84 to 130 ms range with a full-frame present of 43 ms and 400-row composition of 83 ms; after the change, typing 15 keys over the sampled window produced 2 to 3 ms redraws with one row drawn and 39 skipped per key, drawn rising 44 to 59, skipped 156 to 741, and present bands 4 to 19. The guard was then exercised: `fbtest` wrote the framebuffer and presented bands, and the next keystroke detected the generation mismatch, drew all 40 rows (59 to 99, skipped unchanged at 741) in 80 ms and restored the console screen. The build passed with no new warnings, the host suite is 634 of 634 with one skipped, and the image is 2680896 bytes at 63.92 percent of the slot with sha256 `b18c8c1363222f644624a32ff271e8b503aaf8a1f8051714db82552853c8b89c`, written at `0x20000` with esptool reporting a verified hash. The operator pressed keys for both measurement passes, which is the hardware evidence for the timing; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as seventy-six of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Incremental redraw is measured and the stale-row case is guarded; the remaining display work is the longer-term items the README names: DMA on the present path and a shared mapping of the frame for animation and an emulator, both only worth doing once something needs them, plus the pending display items -- the CST9217 touch controller and the unused edge strips of the glass. Remaining open work elsewhere is unchanged from entry 75: the clock ladder edge where GPS loses its fix long enough for SNTP to reclaim it (operator parked it), the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items. The watch is running the image from this cycle with Wi-Fi associated, GPS at a fix, Sideband's identity allowed (`allow_mode: list`) and the panel console rendering incrementally; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/drivers/fb.rs
- kernel/src/drivers/co5300.rs
- kernel/src/drivers/panelterm.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 77 COMMIT Unreleased 2026-12-14T09:04:11-07:00

#### Coming From:

Unreleased cf21499

#### Purpose:

Record the operator's hardware acceptance of the incremental panel redraw from entry 76, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the panel after the incremental redraw build: typing on the keyboard looks good on the glass, with the console rendering correctly and no stale or missing rows observed. That closes the visual acceptance for entry 76, whose timing evidence had been measured by the agent (2 to 3 ms keystroke redraws, 1 row drawn and 39 skipped per key) and whose guard had been exercised with `fbtest`. No code changed in this cycle and no image was flashed; the watch is running the entry 76 image with the incremental redraw active. Entry 76 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as seventy-seven of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The incremental redraw item is closed; remaining display work is the longer-term items the README names: DMA on the present path and a shared mapping of the frame for animation, the CST9217 touch controller, and the unused edge strips of the glass. Remaining open work elsewhere is unchanged from entry 76: the clock ladder edge where GPS loses its fix long enough for SNTP to reclaim it (operator parked it), the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement the operator deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 76 image with Wi-Fi associated, GPS at a fix, Sideband's identity allowed (`allow_mode: list`) and the panel console rendering incrementally; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 78 COMMIT Unreleased 2026-12-14T09:34:44-07:00

#### Coming From:

Unreleased 39ee735

#### Purpose:

Put the panel's pixel present path on DMA, the first step of the display speed-up plan before a shared framebuffer mapping.

#### Outcome:

The CO5300 pixel path now transfers by DMA and a full-frame present dropped from 43 to 44 ms to 32 to 33 ms on the watch. `kernel/src/drivers/co5300.rs` was converted from blocking `Spi<'static, Blocking>` to `SpiDma<'static, Blocking>` on GDMA channel 0 (passed from `kernel/src/main.rs` as `peripherals.DMA_CH0`), with register writes and pixel payloads using `DmaTxBuf` over a static descriptor array and a single `dma_half_duplex` helper that hands the bus back on every path. `kernel/src/drivers/fb.rs` now allocates the framebuffer 64-byte aligned and calls `co5300::present` and `present_band` through `with_pixels` mutable access. Direct DMA from the PSRAM framebuffer was tried first and hung on this board inside the first DMA completion wait, even for a single-descriptor 4000-byte chunk and with 64-byte external burst config and alignment; the diagnostic prints showed `txbuf ok` then no chunk completion, while the same engine driving a DRAM buffer completed every transfer. The implementation therefore copies each 16 KB chunk from PSRAM into a static DRAM staging buffer (`PIXEL_STAGE`) and DMAs from that, 16 chunks for a full 320x400 frame instead of the old 4,000 64-byte FIFO writes. Boot logs over serial after the change showed the panel initialising, the console redrawing through the new path and the shell prompt appearing; rnsh over Wi-Fi answered; fbtest reported 400 rows drawn in 54 to 56 ms and presented in 32 to 33 ms (previously presented in 43 to 44 ms), and `/proc/panel` showed the console rendering with 42 rows drawn and 2 present bands at boot. The build passed with no new warnings, the host suite is 634 of 634 with one skipped, and the image is 2683808 bytes at 63.99 percent of the slot with sha256 `2e198b4c85ccc417dbe6e15c6ed569c52da47bca2caf18f7368e941a79062c6f`, written at `0x20000` with esptool reporting a verified hash. The operator has not yet looked at the glass or typed on the keyboard with this build, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as seventy-eight of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The next display step is the shared framebuffer mapping for userland (Phase 2): expose the framebuffer to a process and add a band-present ioctl so an animator can draw directly and push only dirty regions, with the framebuffer generation guard still protecting the console's shadow. Direct PSRAM DMA is recorded as hanging on this board, so any later attempt to remove the DRAM staging copy should start from that observation rather than repeating it. Remaining open work elsewhere is unchanged from entry 77: the clock ladder edge where GPS loses its fix long enough for SNTP to reclaim it (operator parked it), the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix, Sideband's identity allowed (`allow_mode: list`) and the DMA present path active; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/drivers/co5300.rs
- kernel/src/drivers/fb.rs
- kernel/src/main.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 79 COMMIT Unreleased 2026-12-14T09:36:09-07:00

#### Coming From:

Unreleased a8d3b94

#### Purpose:

Record the operator's hardware acceptance of the DMA panel present path from entry 78, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the DMA present path build on the watch: display and keyboard typing work correctly, which closes the visual acceptance for entry 78. No code changed in this cycle and no image was flashed; the watch is running the entry 78 image with the CO5300 pixel path on DMA through the 16 KB DRAM staging chunks and the full-frame present at 32 to 33 ms. Entry 78 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as seventy-nine of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

Phase 1 of the display speed-up plan (DMA on the present path) is accepted. The next cycle is Phase 2: a shared framebuffer mapping for userland and a band-present ioctl so an animation client can draw directly and push only dirty regions, keeping the framebuffer generation guard so the console's shadow stays valid, with an animation demo/benchmark to measure it. Direct PSRAM DMA remains a recorded hang on this board, so the DRAM staging copy stays unless a later investigation finds the cause. Remaining open work elsewhere is unchanged from entry 78: the clock ladder edge where GPS loses its fix long enough for SNTP to reclaim it (operator parked it), the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 78 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 80 COMMIT Unreleased 2026-12-14T09:41:17-07:00

#### Coming From:

Unreleased 2e38f5a

#### Purpose:

Share the framebuffer with userland so a drawing client writes pixels directly with no syscall or copy, add a band-present ioctl, and benchmark userland animation on the watch.

#### Outcome:

The framebuffer is now shared with userland and an animation client runs at graphical rates on the watch. `kernel/src/drivers/fb.rs` gained `FBIO_MAP` (0x4607), which validates a user pointer and writes an `FbMap` struct holding the frame's PSRAM address, width, height and stride, and `FBIO_PRESENT_BAND` (0x4608), whose argument packs `(y << 16) | h` and pushes one horizontal band after validating the range; both `FBIO_PRESENT` and `FBIO_PRESENT_BAND` bump the framebuffer generation counter so the panel console's shadow is invalidated when another client presents, and the kernel's own `present`/`present_band` calls through the ioctl-free path are unchanged. `userland/libfb/src/lib.rs` now asks `FBIO_MAP` at `Fb::open` and, when mapped, writes pixels straight into the PSRAM frame in `write_run_at`, `write_row_at` and `write_row` with no per-row syscall or copy, keeping the `/dev/fb0` write path as fallback; it exposes `mapped()`, `address()` and `present_band(y, h)`. A new `userland/apps/src/bin/fbanim.rs`, registered in `kernel/build.rs`, draws a 32x32 block moving horizontally in a fixed 32-row band and presents only that band each frame. Measured on the watch over rnsh: fbanim reported `mapped=true addr=0x3c4b0b00 320x400` and 60 frames in 99 ms (~606 fps), then 300 frames in 471 ms (~636 fps); `fbdraw`'s scene draw dropped from 105 ms to 56 ms (clear 34, shapes 18, text 4) with present in 33 ms; `fbtest` still reported 400 rows drawn in 55 ms and presented in 33 ms; and `/proc/panel` after the runs showed the moving block's 1024 lit pixels on the band with no fault. The build passed with no new warnings, the host suite is 634 of 634 with one skipped, and the image is 2689792 bytes at 64.13 percent of the slot with sha256 `43da7ec39480eb68e298fe9a6b2b0b8ab62577c4b4dd6aded08551ce693a326b`, written at `0x20000` with esptool reporting a verified hash. The README's fb0 ioctl row, libfb bullet and display note plus reference records DEV-007, DEV-008 and DEV-009 were updated for the shared map, band present and measured rates. The operator has not yet looked at the glass with this build, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should run `fbanim` and confirm the moving block renders correctly on the glass, and type on the keyboard to confirm the console repaints cleanly after an animation client has owned the framebuffer. Phase 2 of the display plan is then complete; remaining display ideas are double-buffering for tear-free animation if tearing is observed, and the older items the README lists (CST9217 touch controller, unused edge strips of the glass). Remaining open work elsewhere is unchanged from entry 79: the clock ladder edge where GPS loses its fix long enough for SNTP to reclaim it (operator parked it), the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/drivers/fb.rs
- kernel/build.rs
- userland/libfb/src/lib.rs
- userland/apps/src/bin/fbanim.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 81 COMMIT Unreleased 2026-12-14T09:42:25-07:00

#### Coming From:

Unreleased 6b6956d

#### Purpose:

Record the operator's hardware acceptance of the shared framebuffer and band-present animation from entry 80, which that entry left as `User Test: NOT RUN`, and re-run the animation demo on request.

#### Outcome:

The operator confirmed the shared framebuffer build on the watch: the moving block rendered on the glass, and a keyboard key cleared the animation frame back to the console through the framebuffer generation guard, which closes the visual acceptance for entry 80. On request the demo was run again over rnsh with `fbanim 120`, which reported `mapped=true addr=0x3c4b0b00 320x400` and 120 frames in 188 ms (~638 fps), consistent with the 60-frame and 300-frame runs from entry 80. No code changed in this cycle and no image was flashed; the watch is running the entry 80 image with the shared framebuffer map, the band-present ioctl and DMA present path active. Entry 80 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-one of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

Phase 2 of the display plan (shared framebuffer mapping plus band-present animation) is accepted. Remaining display work is double-buffering only if tear-free animation is needed and the older items the README lists: the CST9217 touch controller and the unused edge strips of the glass. Remaining open work elsewhere is unchanged from entry 80: the clock ladder edge where GPS loses its fix long enough for SNTP to reclaim it (operator parked it), the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 80 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`), and the panel currently showing the last `fbanim` frame until the next keystroke repaints the console; the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 82 COMMIT Unreleased 2026-12-14T09:44:05-07:00

#### Coming From:

Unreleased 21488ec

#### Purpose:

Record the operator's confirmation that the animated block is visibly moving on the glass when the demo runs long enough, following the question of whether the 638 fps run was too fast to see.

#### Outcome:

The operator confirmed that `fbanim 5000` showed the block travelling back and forth very fast across the glass, which settles the concern that the earlier 120-frame run at ~638 fps was simply too brief to perceive. The 5000-frame run took 7679 ms at ~651 fps, keeping the same per-frame timing as the shorter runs; the demo is unchanged and no code or image was modified in this cycle. Entry 81's pass stands; this entry adds the visible-motion confirmation of the longer run. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-two of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The shared framebuffer and animation path is accepted and visibly exercised. Remaining display work is unchanged from entry 81: double-buffering only if tear-free animation is needed, the CST9217 touch controller and the unused edge strips of the glass; and the longer open list from entry 81 remains (the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path that failed in entry 69, the `ERAL` allow-list persistence check, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items). The watch is running the entry 80 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 83 COMMIT Unreleased 2026-12-14T10:11:20-07:00

#### Coming From:

Unreleased 8b2611f

#### Purpose:

Keep the panel console top-justified while the screen is short, so the active prompt line sits directly beneath the last committed line instead of being pinned to the bottom row.

#### Outcome:

The panel console now grows downward from the top like a terminal. The fault was in `redraw()` and `ring_lines()` in `kernel/src/drivers/panelterm.rs`: committed lines were anchored at row 0 via `window_index`, but the active line was always taken as the last row of the grid (`i == visible - 1`), so at boot the banner occupied the top rows while the prompt sat at the bottom row, and every committed line appeared under the banner while the next prompt jumped back to the bottom. Both loops now use one `row_kind(h, visible, i)` helper: while the committed lines plus the active line fit (`h + 1 < visible`), rows `0..h-1` are the committed ring rows in order, row `h` is the active line, and rows below are a blank line; once the grid fills, the active line is pinned to the last row and the rows above are the newest ring tail as before. `ring_lines` prints blank rows as empty lines and the kernel comment for `cursor_up` was corrected to describe the active row moving with the shrinking committed tail. Verified on the watch's `/proc/panel` screen dump after boot: the nine banner rows are followed immediately by `--- EspressoOS Shell (Userland) ---` and `esp32s3:~$`, with no gap; the build passed with no new warnings, the host suite is 634 of 634 with one skipped, and the image is 2689968 bytes at 64.13 percent of the slot with sha256 `2a1dd7ba09f65882911d70f58117cd93dd1e9a09c4b47c5292e89acc07bdc2fa`, written at `0x20000` with esptool reporting a verified hash (rebuilt after a comment-only edit and the hash was identical). The README panel-console paragraph and reference records DEV-009 were updated for the top-justified rule. The operator has not yet typed on the keyboard with this build, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-three of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should boot/type on the panel and confirm the console remains top-justified through line wraps and commits; the watch is running this build with the banner and prompt at the top of the glass. Remaining display work is unchanged from entry 82: double-buffering only if tear-free animation is needed, the CST9217 touch controller and the unused edge strips of the glass. Remaining open work elsewhere is unchanged: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path that failed in entry 69, the `ERAL` allow-list persistence check, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/drivers/panelterm.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 84 COMMIT Unreleased 2026-12-14T10:12:33-07:00

#### Coming From:

Unreleased 53e933f

#### Purpose:

Record the operator's hardware acceptance of the top-justified panel console from entry 83, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the top-justified console build on the watch: typing and committing lines keeps each new line directly under the previous one with the prompt remaining at the top of the glass until the screen fills, which closes the visual acceptance for entry 83. No code changed in this cycle and no image was flashed; the watch is running the entry 83 image with the top-justified row mapping active. Entry 83 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-four of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The top-justified console item is closed. Remaining display work is unchanged from entry 83: double-buffering only if tear-free animation is needed, the CST9217 touch controller and the unused edge strips of the glass. Remaining open work elsewhere is unchanged: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 83 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 85 COMMIT Unreleased 2026-12-14T10:22:47-07:00

#### Coming From:

Unreleased a938b94

#### Purpose:

Replace the panel console's hand-written line ring and CSI subset with the vt100 terminal parser and screen model, so full-screen terminal programs render on the panel, and report the panel's real 45x40 geometry through TC_WINSIZE.

#### Outcome:

The panel console is now a real terminal emulator backed by the `vt100` 0.18.1 crate (no_std with alloc, default-features disabled). `kernel/src/drivers/panelterm.rs` was rewritten around `vt100::Parser` sized 45x40 with 64 rows of scrollback: `feed()` passes session output bytes to `Parser::process`, `redraw()` reads the visible screen grid cell by cell (`contents`, `fgcolor`, `bold`), converts codepoints and foreground colours (ANSI 16-colour, 6x6x6 cube, grayscale and RGB mapped to RGB565; bold brightens the base eight; wide continuation cells become spaces) and keeps the existing shadow-row skip and windowed band present with the framebuffer generation guard. The old line ring, SPAN/cursor-up logic, hand-written escape state machine, UTF-8 decoder and palette constants were removed; the welcome banner now ends lines with CRLF so vt100 advances the cursor correctly. `kernel/src/session.rs` was corrected so the Panel arm of `winsize()` reports `fb::TEXT_COLS` x `fb::TEXT_ROWS` (45x40) instead of st7789's stale 24x30. `kernel/Cargo.toml` and `Cargo.lock` gained `vt100` and its dependencies (`vte`, `itoa`, `unicode-width`, `arrayvec`), and `THIRD_PARTY.md` records their MIT/Apache-2.0 notices. `/proc/panel` now reports `panel_cursor_row`, `panel_cursor_col`, `panel_scrollback` and `panel_alt_screen` in place of the obsolete ring counters, alongside the existing frame/input counters and the screen dump. The build passed with no new warnings, the host suite is 634 of 634 with one skipped, and the image is 2723408 bytes at 64.93 percent of the slot with sha256 `1495d333987a96f3e1950623b2920e974a8abb43017b0ff6b52ea36c823be56f`, written at `0x20000` with esptool reporting a verified hash. After flashing, the watch booted to shell with `MemTotal: 6422528`, `MemUsed: 721788` (about 65 KB more than before, as expected for the screen model and scrollback), and its `/proc/panel` screen dump showed the full nine-line banner followed by `--- EspressoOS Shell (Userland) ---` and `esp32s3:~$` with `panel_cursor_row: 10`, `panel_cursor_col: 11`, `panel_scrollback: 0` and `panel_alt_screen: no`; rnsh and `date -u` answered normally. The operator has not yet typed on the keyboard or run a full-screen program on this build, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-five of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should confirm the panel still renders and types correctly on the vt100 build, including colours and line editing, and can try a full-screen/escape-heavy command on the panel (for example `clear` or an alternate-screen program) to exercise cursor addressing and erase-display. The next planned step in the TUI plan is the userland side: a small `GlobalAlloc` for userland, a custom ratatui `Backend` emitting ANSI to stdout, raw mode/winsize/input handling, and a first TUI demo that runs over SSH and rnsh and now also renders on the panel; background colour, inverse video and underline are not rendered by the panel driver yet and are the next gap if a TUI needs them. Remaining open work elsewhere is unchanged from entry 84: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path that failed in entry 69, the `ERAL` allow-list persistence check, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- Cargo.lock
- THIRD_PARTY.md
- kernel/Cargo.toml
- kernel/src/drivers/panelterm.rs
- kernel/src/session.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 86 COMMIT Unreleased 2026-12-14T10:24:02-07:00

#### Coming From:

Unreleased 8b80b2a

#### Purpose:

Record the operator's hardware acceptance of the vt100-based panel console from entry 85, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the vt100 panel console build works perfectly on the glass, closing the visual acceptance for entry 85. No code changed in this cycle and no image was flashed; the watch is running the entry 85 image with the vt100::Parser screen model, incremental shadow-row redraw, windowed band present and corrected 45x40 panel winsize. Entry 85 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-six of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The panel side of the terminal plan is accepted. The next step is the userland TUI half: a small userland `GlobalAlloc` so alloc-using crates build, a `no_std` ratatui (`ratatui-core`/`ratatui-widgets`, default features off) custom `Backend` emitting ANSI to stdout, raw-mode/winsize/input handling with a SIGWINCH redraw, and a first full-screen TUI demo app that runs over SSH, rnsh and now the panel; background colour, inverse video and underline remain unrendered by the panel driver and are the next gap if a TUI needs them. Remaining open work elsewhere is unchanged from entry 85: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 85 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 87 COMMIT Unreleased 2026-12-14T10:35:51-07:00

#### Coming From:

Unreleased ffead93

#### Purpose:

Finish the userland TUI half of the terminal plan: give userland a growable heap, replace libc's fixed bump allocator, add ratatui-core with a custom ANSI backend, and ship a full-screen demo that runs on the panel and the remote terminals.

#### Outcome:

A full-screen TUI demo now runs over the system's own ANSI backend. The build showed ratatui-core plus ratatui-widgets overflowed the 32 KB userland text slot by 75321 bytes and the data slot by 1888 bytes, so the demo depends on ratatui-core 0.1.2 alone (no_std, default features off) and draws directly into ratatui's double-buffered Buffer: its binary has .text 24277 B and .rodata 31953 B, fitting both 32 KB slots. `ratatui-widgets` was removed from the dependency list with that reason recorded in `userland/apps/Cargo.toml` and `THIRD_PARTY.md`. Because a 45x40 ratatui terminal needs about 144 KB and the userland data slot is 32 KB, the kernel gained syscall 51 `Heap`: `sys_heap` allocates zeroed blocks from the kernel PSRAM heap, `kernel/src/mm/user_heap.rs` tracks them per pid so `validate_user` accepts pointers into them, and the blocks are freed on process reap and on the wait and init-supervisor reaping paths. `userland/libc` replaced its 32 KB `.bss` bump allocator with a first-fit heap allocator over syscall `Heap` chunks, with block splitting, reuse and coalescing; `THIRD_PARTY.md` records the MIT/Apache-2.0 notices for ratatui-core and its dependencies, and the README syscall table, libc bullet, panel console description and app list were updated. `userland/apps/src/bin/tui.rs` (registered in `kernel/build.rs`) implements the `Backend` trait with a buffered ANSI writer (cursor addressing, SGR colours including 16/cube/grey/RGB, bold and other modifiers, erase display/line, hide/show cursor, `TC_WINSIZE` size queries), switches to the alternate screen, takes raw input, selects with j/k or arrows, advances an activity bar with block glyphs, and restores the terminal on q, Ctrl-C or error. The build passed with no new warnings, the host suite is 634 of 634, and the image is 2782064 bytes at 66.33 percent of the slot with sha256 `daa5b1e4701e7e4aef3b795456afe0b8ce000c33f83c5913791326e4bf28349f`, written at `0x20000` with esptool reporting a verified hash. Exercised over the serial console: `tui` emitted the alternate-screen entry, clear screen and cursor-addressed styled cells, a `j` key produced a diff redraw, `q` emitted cursor-show/alternate-screen-exit and returned to the shell prompt, and `/proc/meminfo` after exit showed `SlotsUsed: 4` and `MemFree: 5735596` with the heap block released. The operator has not yet looked at the panel or run it over SSH/rnsh, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-seven of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should run `tui` on the panel (from the BLE keyboard) and over SSH and rnsh, confirming the full-screen UI renders, j/k and arrows select, space advances the bar, and q restores the console prompt; if the panel shows any rendering problem, `/proc/panel` now exposes cursor, scrollback and alternate-screen fields to diagnose it. Known scope left out: no widget library (ratatui-core only), panel rendering maps foreground colour only (no background, inverse video or underline yet), and the 32 KB userland text/data slots leave little room for larger TUI programs, so growing the slot geometry would be a separate decision. Remaining open work elsewhere is unchanged from entry 86: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/build.rs
- kernel/src/main.rs
- kernel/src/mm/mod.rs
- kernel/src/mm/user_heap.rs
- kernel/src/scheduler/process.rs
- kernel/src/syscall/handler.rs
- kernel/src/syscall/table.rs
- userland/Cargo.lock
- userland/apps/Cargo.toml
- userland/apps/src/bin/tui.rs
- userland/libc/src/lib.rs
- README.md
- THIRD_PARTY.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 88 COMMIT Unreleased 2026-12-14T10:42:09-07:00

#### Coming From:

Unreleased fd87e47

#### Purpose:

Fix the `tui` demo exiting right after its first draw instead of staying interactive and accepting keys.

#### Outcome:

The demo now stays in the application and responds to keys. The cause was in `userland/apps/src/bin/tui.rs`: the ANSI backend emitted a cursor address, a full SGR reset and SGR codes for every one of the 1920 cells in a 80x24 frame, about 50 KB, and write_all treated any non-positive `write` return as fatal. A pty's output ring is 4096 bytes and a session console's is 16 KB, so partway through the first frame `write` returned `-EAGAIN`, `terminal.draw()` returned `Err`, the loop broke and main returned 0. Two fixes were made: `write_all` now retries on `-EAGAIN` and zero-length writes after a 1 ms sleep (capped at 4000 stalls) instead of failing, and the backend emits compact ANSI -- a combined SGR sequence only when a cell's style actually changes, relative cursor moves for one-cell advances, cursor only when the position jumps, and no base style painted over every cell. The first frame dropped from about 50 KB to 2670 bytes on the serial console. Exercised on the watch over the serial console: `tui` entered the alternate screen, `j` produced a 731-byte diff redraw without leaving the app, space produced a 650-byte diff, `q` emitted cursor-show and alternate-screen-exit and returned to the shell prompt, and `echo ALIVE` then ran; `/proc/meminfo` after exit showed the heap block released. The build passed with no new warnings, the host suite is 634 of 634, and the image is 2781936 bytes at 66.33 percent of the slot with sha256 `99240decf910f6bd78a6add7ffd4f29e128c162cbe22335f48f4b396d4df1bb8`, written at `0x20000` with esptool reporting a verified hash. The operator has not yet re-run `tui` on the panel and over SSH/rnsh with these changes, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-eight of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `userland/apps/src/bin/tui.rs` as the only eligible path under Files Modified, and allowed Status values.

#### Next Steps:

The operator should re-run `tui` on the panel and over SSH/rnsh, confirm it stays interactive (j/k or arrows move the selection, space ticks the bar, q restores the prompt) and that the panel renders the box borders and block-glyph bar correctly. The earlier scope notes still stand: ratatui-core only (no widget crate, which overflowed the userland text slot), foreground colour only on the panel (no background, inverse video or underline yet), and the 32 KB userland slots leave little room for larger TUI programs. Remaining open work elsewhere is unchanged from entry 87: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- userland/apps/src/bin/tui.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 89 COMMIT Unreleased 2026-12-14T10:44:01-07:00

#### Coming From:

Unreleased 4201179

#### Purpose:

Record the operator's hardware acceptance of the interactive `tui` demo from entry 88, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the fixed `tui` build works perfectly: it stays in the full-screen application and is interactive on the watch, which closes the acceptance for entry 88. No code changed in this cycle and no image was flashed; the watch is running the entry 88 image with the compact ANSI backend, EAGAIN-retrying writer, userland Heap syscall and ratatui-core TUI demo. Entry 88 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as eighty-nine of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The userland TUI work is accepted. Known scope left out from entry 87 remains: ratatui-core only (the widgets crate overflowed the 32 KB userland text slot by 75 KB), foreground-colour-only rendering on the panel (no background, inverse video or underline yet), and the tight 32 KB userland slots for larger TUI programs. Remaining open work elsewhere is unchanged from entry 88: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 88 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 90 COMMIT Unreleased 2026-12-14T10:54:30-07:00

#### Coming From:

Unreleased 83a93e6

#### Purpose:

Grow the userland PSRAM execution region from 2 MB to 4 MB so each of the 32 slots is 64 KB per half instead of 32 KB, giving TUI programs room beyond the ratatui-core-only budget.

#### Outcome:

The userland region is now 4 MB: `USER_REGION_SIZE` in `kernel/src/mm/psram_exec.rs` is `0x40_0000`, `SLOT_SIZE` is 64 KB, and the two halves are 2 MB text (instruction bus at `0x43800000`) and 2 MB data. `kernel/build.rs`'s `SLOT_SIZE` moved to 64 KB so the generated linker script gets `LENGTH = 64K` for both `ITEXT` and `UDATA`, and kernel/build.rs's compile-time assertions tie the pool, the linker script and `USERLAND_LINK_TEXT` together. The MMU window at `0x43800000` now maps 64 of 512 entries (384..447), whose data-side aliases reach 0x3DC00000, still past the 8 MB part; the boot mapping and selftest succeeded. The kernel PSRAM heap drops from ~6 MB to ~4 MB: `/proc/meminfo` reads `MemTotal: 4325376`, `MemUsed: 723444`, `MemFree: 3601932`, `SlotsTotal: 32`, `SlotsUsed: 5` at idle, and dmesg reports `Memory: 128 KB SRAM heap + 8 MB Quad PSRAM (32 x 64 KB PSRAM-Exec slots)`. Verified on the watch: userland binaries link and run, `pmap` shows a 64K text range and 64K data range (e.g. `sh` slot 2 at `0x43820000` and `0x3c4d0000`), six background `sleep` jobs pushed `SlotsUsed` to 11 without errors, and `tui` ran interactively over the serial console (alternate screen, key redraws, `q` restored the prompt). The build passed with no new warnings, the host suite is 634 of 634, and the image is 2781776 bytes at 66.32 percent of the slot with sha256 `fe8896e8e688f391a371d07d8a755e2641e7e9898101124b7d73da812d759f2e`, written at `0x20000` with esptool reporting a verified hash. The README and reference record SOC-002 were updated for the 4 MB region, 64 KB slots and ~4 MB heap. The operator has not yet confirmed the build by running the watch themselves, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should confirm the 4 MB-slot build on the watch (for example run a TUI or several concurrent commands and check `/proc/meminfo` shows 32 slots and ~4 MB of PSRAM heap). With 64 KB per half per slot, ratatui-widgets may now fit if wanted, though it adds 75 KB to `.text`, still above the 64 KB text limit, so it would need trimming or a larger slot; panel rendering still draws foreground colour only with no background, inverse video or underline, and remaining open work is unchanged from entry 89: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/build.rs
- kernel/src/main.rs
- kernel/src/mm/psram_exec.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 91 COMMIT Unreleased 2026-12-14T10:55:47-07:00

#### Coming From:

Unreleased 0ab1a03

#### Purpose:

Record the operator's hardware acceptance of the 4 MB userland execution region with 64 KB slots from entry 90, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the 4 MB-slot build works well on the watch, which closes the acceptance for entry 90. No code changed in this cycle and no image was flashed; the watch is running the entry 90 image with `USER_REGION_SIZE` 4 MB, 32 slots of 64 KB (2 MB text + 2 MB data), the ~4 MB PSRAM kernel heap, and all userland binaries linked for the 64 KB slot script. Entry 90 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-one of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The slot-size item is closed: 64 KB per half per slot gives userland more text and data headroom while keeping 32 slots. `ratatui-widgets` still exceeds the 64 KB text slot by about 75 KB if it were ever wanted; panel rendering still draws foreground colour only with no background, inverse video or underline. Remaining open work elsewhere is unchanged from entry 90: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 90 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 92 COMMIT Unreleased 2026-12-14T11:05:19-07:00

#### Coming From:

Unreleased 5691cb9

#### Purpose:

Prove the widget-based TUI can fit the 64 KB userland text slot (option 1): use ratatui widgets where they fit while omitting the measured expensive pieces.

#### Outcome:

The demo now uses `ratatui-widgets` and still fits both 64 KB slots: `tui` measures `.text` 46109 bytes and `.rodata` 32849 bytes, about 18 KB of text headroom and 33 KB of data headroom. Measurement drove the choices. A full widget layout using `Layout`, `Vec<Line>`/multi-line `Text` and UI-side `format!` measured `.text` 99749 bytes and overflowed ITEXT by 34213 bytes at 64 KB. A minimal widget screen fit, but the real demo still overflowed by 5589 bytes, of which the `Gauge` widget accounted for the largest share: removing Gauge dropped it to 47649 bytes, and replacing the placeholder with an activity bar drawn cell by cell into the Buffer using block glyphs gave the final 46109 bytes. The ANSI backend was also changed to format SGR and cursor sequences into fixed stack buffers with a small decimal helper instead of `format!`/`String`, trimming a further few hundred bytes and removing `alloc::format` and `core::fmt::Write` from the file. The UI uses `Block` and `Paragraph` widgets with manually computed `Rect`s and static/table-selected strings; the activity bar uses `set_string` on the Buffer for `█`/`░` cells and a stack-buffered percentage. The build passed with no new warnings, the host suite is 634 of 634, and the image is 2805456 bytes at 66.89 percent of the slot with sha256 `8074803c0116e02a4b01eb960e980f03bcf52515f7e6367c7007013101f3eedb`, written at `0x20000` with esptool reporting a verified hash. Exercised on the watch over the serial console: `tui` drew the alternate-screen first frame (4674 bytes, including the block-glyph bar), `j` produced a 518-byte diff without leaving the app, space produced a 375-byte diff, `q` emitted cursor-show and alternate-screen-exit and restored the shell prompt, and `echo AFTER` then ran. README, `THIRD_PARTY.md`, `userland/apps/Cargo.toml` comments and reference records SOC-002 and DEV-009 were updated; `userland/Cargo.lock` gained ratatui-widgets and its extra dependencies. The operator has not yet re-run the widget-based `tui` on the panel, SSH or rnsh, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-two of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should run `tui` on the panel and over SSH/rnsh and confirm the widget-based layout (Block/Paragraph borders and text, block-glyph activity bar, selection with j/k or arrows, space ticks, q restores the prompt). Option 1 is then complete; if arbitrary third-party ratatui widgets or Layout/Gauge are ever needed, 16 slots of 128 KB or a larger text slot would be a separate geometry decision. Panel rendering still draws foreground colour only (no background, inverse video or underline). Remaining open work elsewhere is unchanged from entry 91: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- userland/Cargo.lock
- userland/apps/Cargo.toml
- userland/apps/src/bin/tui.rs
- README.md
- THIRD_PARTY.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 93 COMMIT Unreleased 2026-12-14T11:07:09-07:00

#### Coming From:

Unreleased e2a8a8f

#### Purpose:

Record the operator's hardware acceptance of the widget-based `tui` that fits the 64 KB userland slots from entry 92, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the widget-based build works perfectly on the watch, which closes the acceptance for entry 92. No code changed in this cycle and no image was flashed; the watch is running the entry 92 image with the ratatui-widgets-based `tui` (Block/Paragraph widgets, manual rectangles, block-glyph activity bar drawn into the Buffer, stack-buffered ANSI backend) fitting the 64 KB userland slots at `.text` 46109 B and `.rodata` 32849 B. Entry 92 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-three of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The 64 KB-slot widget-based TUI item is closed; option 1 worked and no further slot geometry change is needed unless arbitrary third-party ratatui widgets or Layout/Gauge are wanted later. Panel rendering still draws foreground colour only with no background, inverse video or underline. Remaining open work elsewhere is unchanged from entry 92: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 92 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 94 COMMIT Unreleased 2026-12-14T11:11:08-07:00

#### Coming From:

Unreleased bcc3acb

#### Purpose:

Render per-cell background colours, inverse video and underline in the panel console and exercise them in the `tui` demo.

#### Outcome:

The panel console now draws the full per-cell style it receives: foreground, background, inverse and underline. `kernel/src/drivers/fb.rs` gained `draw_text_row_cp_styled`, which takes optional per-cell background and flag arrays (CELL_UNDERLINE, CELL_INVERSE, CELL_HIDDEN), swaps foreground and background for an inverted cell, fills each cell's background, draws the glyph, and paints the cell's bottom pixel row as an underline; `draw_text_row_cp` delegates to it with no background or flags so existing callers are unchanged. `kernel/src/drivers/panelterm.rs` now extracts `cell_bg` (default black), `cell_flags` (inverse and underline) and default-substituting foreground from each vt100 cell, tracks them alongside the codepoints and colours in the row shadow (`SHADOW_BGS`, `SHADOW_FLAGS`) so unchanged-row skipping still works, and calls the styled renderer; the shadow compare now includes codepoints, foreground, background and flags. `userland/apps/src/bin/tui.rs` exercises the attributes: the selected item is black on green bold, the hint line is underlined and the footer is reversed, and its binary still fits (`.text` 46157 B, `.rodata` 32849 B). The build passed with no new warnings, the host suite is 634 of 634, and the image is 2806752 bytes at 66.92 percent of the slot with sha256 `68a62c493b473fc9adf847dfe31fe0a0b14cba97882da517841d72a92de555c3`, written at `0x20000` with esptool reporting a verified hash. On the watch after flashing, `tui` ran over the serial console and emitted the expected sequences (`\x1b[0;30;42;1m`, `\x1b[0;37;4m`, `\x1b[0;37;7m` alongside foreground SGRs), stayed interactive and exited on q; the panel glass itself has not yet been visually checked by the operator on this build, so User Test is NOT RUN. README and reference record DEV-009 were updated for background, inverse and underline. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-four of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should run `tui` on the panel and confirm the selected row shows its green background with black text, the hint line is underlined, and the footer is inverse video (and that over SSH/rnsh the same attributes render); SSH/rnsh already render SGR natively so the panel is the surface under test. Remaining panel niceties left out: italic/dim/blink are parsed by vt100 but not visibly distinguished, and wide-character continuation cells are blanked. Remaining open work elsewhere is unchanged from entry 93: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items. The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- kernel/src/drivers/fb.rs
- kernel/src/drivers/panelterm.rs
- userland/apps/src/bin/tui.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 95 COMMIT Unreleased 2026-12-14T11:14:06-07:00

#### Coming From:

Unreleased 8c726b3

#### Purpose:

Record the operator's hardware acceptance of per-cell background, inverse and underline rendering in the panel console from entry 94, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the styled panel render looks great on the watch, which closes the acceptance for entry 94. No code changed in this cycle and no image was flashed; the watch is running the entry 94 image with `draw_text_row_cp_styled`, per-cell background/inverse/underline flags tracked in the row shadow, and the `tui` demo exercising green selection background, underlined hint and reversed footer. Entry 94 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-five of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The panel style-rendering item is closed; remaining panel niceties are italic/dim/blink (parsed by vt100 but not visibly distinguished) and wide-character continuation cells (blanked). Remaining open work elsewhere is unchanged from entry 94: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 94 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 96 COMMIT Unreleased 2026-12-14T11:28:24-07:00

#### Coming From:

Unreleased f689a09

#### Purpose:

Render italic, dim, blink and wide-character cells on the panel console, and add a showcase demo of the available widgets and attributes.

#### Outcome:

The panel now renders the remaining common SGR attributes and wide cells. Upstream `vt100` 0.18.1 tracks bold, dim, italic, underline and inverse but has no blink attribute at all (SGR 5/6 fall through unhandled), so a locally patched copy was vendored at `vendor/vt100` (MIT licence retained, selected through `[patch.crates-io]` in the root `Cargo.toml`): it adds one `Attrs` mode bit with getter/setter, handles SGR 5/6 and 25 in `screen.rs`, and exposes `Cell::blink()`. `kernel/src/drivers/fb.rs` gained CELL_ITALIC, CELL_DIM, CELL_BLINK, CELL_WIDE and CELL_WIDE_CONT flags: italic shears the upper half of the glyph one pixel right, dim scales the colour channels by 10/16, hidden (including the blink-off phase) suppresses the glyph and underline, and wide cells draw the glyph stretched across two cell widths with the background spanning both cells while the continuation cell is skipped. `kernel/src/drivers/panelterm.rs` maps cell.italic(), cell.dim(), cell.blink() and the wide markers to flags, converts blink to HIDDEN during the off phase based on a 500 ms phase clock, tracks BLINK_ACTIVE, and wakes the panel task to flip the phase while any blinking cell is on screen; the row shadow already covers the flags so unchanged rows still skip. A new showcase app `userland/apps/src/bin/tuidemo.rs` (registered in `kernel/build.rs`; .text 46677 B, .rodata 33141 B, fits the 64 KB slots) displays bordered Block/Paragraph boxes, a line for each text attribute, 16-colour and 256/RGB swatches, box and block glyphs, wide characters, and an animated block-glyph bar; space pulses and q exits. Building it exposed and fixed a real backend bug in both `tui.rs` and `tuidemo.rs`: indexed and RGB colours were emitted with SGR 30/40 prefixes (`30;5;i`, `30;2;r;g;b`) instead of the correct extended forms `38;5;i` and `38;2;r;g;b` (and 48 for background), so colour swatches previously rendered as black plus blink; the backend now uses 38/48 for those forms. The build passed with no new warnings, the host suite is 634 of 634, and the image is 2889072 bytes at 68.88 percent of the slot with sha256 `ab36ee857e68c811d2c1a42c57bcd44004bf7753bb525093ce3deebf0e8b3b9d`, written at `0x20000` with esptool reporting a verified hash. Exercised over the serial console: `tuidemo` drew its alternate-screen first frame (3783 bytes) emitting SGR 2, 3, 4, 5, 7, 38;5;N and 38;2;r;g;b plus wide UTF-8, stayed interactive and restored the prompt on q; `tui` still entered and exited correctly. The panel glass itself has not yet been visually checked by the operator for the new attributes and wide cells, so User Test is NOT RUN. README, `THIRD_PARTY.md` and reference record DEV-009 were updated for the attributes, wide cells, vendored vt100 patch and demo. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-six of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator should run `tuidemo` on the panel (from the BLE keyboard) and confirm the italic/dim/blink lines, 16/256/RGB swatches, wide characters and animated bar render as expected, then run it over SSH and rnsh if desired; `tui` should be unaffected. Remaining open work elsewhere is unchanged from entry 95: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the image from this cycle with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- Cargo.lock
- Cargo.toml
- THIRD_PARTY.md
- kernel/build.rs
- kernel/src/drivers/fb.rs
- kernel/src/drivers/panelterm.rs
- userland/apps/src/bin/tui.rs
- userland/apps/src/bin/tuidemo.rs
- vendor/vt100/Cargo.toml
- vendor/vt100/LICENSE
- vendor/vt100/README.md
- vendor/vt100/src/attrs.rs
- vendor/vt100/src/callbacks.rs
- vendor/vt100/src/capture.rs
- vendor/vt100/src/cell.rs
- vendor/vt100/src/grid.rs
- vendor/vt100/src/lib.rs
- vendor/vt100/src/parser.rs
- vendor/vt100/src/perform.rs
- vendor/vt100/src/row.rs
- vendor/vt100/src/screen.rs
- vendor/vt100/src/term.rs
- README.md

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---

## 97 COMMIT Unreleased 2026-12-14T11:31:21-07:00

#### Coming From:

Unreleased e355a5b

#### Purpose:

Record the operator's hardware acceptance of the italic, dim, blink and wide-cell rendering and the `tuidemo` showcase from entry 96, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the panel rendering and demo look great on the watch, which closes the acceptance for entry 96. No code changed in this cycle and no image was flashed; the watch is running the entry 96 image with the vendored blink-capable vt100, fb per-cell italic/dim/blink/wide flags, panelterm blink-phase scheduling and the `tuidemo` showcase app. Entry 96 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-seven of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values.

#### Next Steps:

The panel attribute work is closed, including wide cells and the showcase demo. Remaining open work is unchanged from entry 96: the clock ladder edge parked by the operator, the LittleFS region missing from `partitions.csv`, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 96 image with the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 98 COMMIT Unreleased 2026-12-14T11:40:45-07:00

#### Coming From:

Unreleased e3363bf

#### Purpose:

Give the 60 KB LittleFS region between `otadata` and `factory` a real `littlefs` partition row in `partitions.csv`, flash the regenerated table to the watch and confirm the filesystem and boot are unaffected.

#### Outcome:

The LittleFS region is now visible to partition tooling. `partitions.csv` gained the row `littlefs, data, littlefs, 0x11000, 0xF000,` (ESP partition type `data` 0x01, subtype `littlefs` 0x83) between `otadata` and `factory`, with the header comment updated, and `tools/partition-gen/partition_gen.py` regenerated `partitions.bin` cleanly as 7 partitions (3072 bytes, no overlap, final MD5 entry present); `partitions.bin` is gitignored and was not tracked before or after. The watch's existing table at 0x8000 was read back first, the regenerated table was written there with esptool (`write_flash 0x8000 partitions.bin`, hash verified), and a read-back matched the generated file byte for byte; the entries read back as nvs, otadata, factory, ota_0, fs, littlefs at 0x11000/0xf000 and coredump. After the write the watch booted normally (`/proc/meminfo` 4325376 total, 32 slots, 5 used), `/mnt/lfs` mounted, a file written at `/mnt/lfs/persist_test` survived a `power reboot` and was then removed, and rnsh and the console answered. No kernel source or app image changed in this cycle; the kernel still mounts LittleFS through `layout::AUX_LFS_OFFSET`/`AUX_LFS_SIZE`, which match the new row. README's flash layout, partition-count sentence and known-issues item 7, and the reference record FLS-003, were updated to say the LittleFS region is a declared partition. The operator has not yet looked at the build or table themselves, so User Test is NOT RUN; the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-eight of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The operator can confirm the watch still boots with `/mnt/lfs` mounted and partition tooling now sees `littlefs` in `partitions.csv`; `partitions.bin` is generated by `tools/partition-gen/partition_gen.py` and is not committed (gitignored). Remaining open work is unchanged from entry 97: the clock ladder edge parked by the operator, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 96 image with the regenerated partition table at 0x8000, the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

- partitions.csv
- README.md

#### Status:

- Build: N/A
- Deployment: PASS
- User Test: NOT RUN

---

## 99 COMMIT Unreleased 2026-12-14T11:42:10-07:00

#### Coming From:

Unreleased 679f62c

#### Purpose:

Record the operator's hardware acceptance of the LittleFS partition declaration from entry 98, which that entry left as `User Test: NOT RUN`.

#### Outcome:

The operator confirmed the watch looks and works the same with the regenerated partition table containing the `littlefs` row, which closes the acceptance for entry 98. No code changed in this cycle and no image was flashed; the watch is running the entry 96 app image with the regenerated partition table at `0x8000` declaring `littlefs` at `0x11000`/`0xf000` between `otadata` and `factory`. Entry 98 is superseded only in its User Test value by this entry, which records the operator's reported pass. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as ninety-nine of a permitted hundred with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, `None` for Files Modified since no engineering file changed, and allowed Status values. The active log is now one entry short of the hundred-entry cap; the next cycle that writes an entry will first archive the log under `archived_logs`, clear the active log and add the handoff entry as number 1 per `.ai/core-syntax.md`.

#### Next Steps:

The LittleFS partition item is closed. The next cycle to write an entry must roll over the active log (archive under `archived_logs`, clear, handoff as entry 1) because entry 99 is the hundredth permitted. Remaining open work is unchanged from entries 97 and 98: the clock ladder edge parked by the operator, the scheduler's deferred ticks on esp-wifi heap stacks, the intermittent `IllegalInstruction` seen once at boot in entry 72, the console-only BLE counters, the 15 s BLE scan pacing whose frame-loss measurement was deferred on 2026-12-13, the `wifi forget` console path that failed in entry 69, an explicit reset check that the `ERAL` allow-list record persists, the stale `rnsh` hash in older log entries, double-buffering if tearing shows up, the CST9217 touch controller, the unused edge strips of the glass, the upstream EspressoOS issue 21 follow-up awaiting the author's reply on the 4 MB pool and PID 1 reaping, and the README's untested-on-this-board items (coredumps, `passwd`/PBKDF2, `chroot`, `flock`, OTA slot switching, interactive `rnsh` on a pseudoterminal and job control over a pty). The watch is running the entry 96 image with the regenerated partition table, the console up, Wi-Fi associated, the GNSS at a fix and Sideband's identity allowed (`allow_mode: list`); the next hardware build follows TOL-001 and TOL-002, flashes the app only at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---
