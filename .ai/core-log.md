## 1 COMMIT Unreleased 2026-12-20T17:32:39-07:00

#### Coming From:

Archived log `archived_logs/core-log-2026-12-20T1732.tar.gz`, holding entries 1 to 100 from `2d41f5d` through `6cf05b6`, archived at the operator's instruction at the hundred-entry ceiling.

#### Purpose:

Hand off the live project state at the third rollover of this log, so a reader starting here knows what the system does, what it is built from, and what is known to be unfinished.

#### Outcome:

EspressoWatch is EspressoOS ported to the LilyGo T-Watch Ultra (ESP32-S3, 8 MB QUAD PSRAM, 16 MB flash, CO5300 AMOLED), with the kernel and userland living in this repository and the board flashed at `0x20000` with `/tmp/eswatch_files8.img` (2,856,992 bytes, sha256 `17cf8f1d8cd0d2b0cd27210f8dae085960c38c0b59bb59c30aea4e9241d2de4f`), the build for the Filesystem-entry change recorded in the next entry. The kernel provides preemptive multitasking, the extended POSIX-like syscall set, VFS with espfs at `/`, ramfs at `/tmp` and `/run`, littlefs at `/mnt/lfs`, procfs, sysfs, devfs and FAT32 at `/mnt/sd`; the FAT32 directory scanner uses the cached `DirScan` chain cursor and sector so the 600-entry media folders list quickly, and the card carries `media/gb`, `media/gbc`, `saves/gb` and `saves/gbc` with 1,143 transferred ROMs. Userland has 226 ELF binaries running from PSRAM, including the Game Boy emulator `gbc`, whose three accuracy batches are complete with the core as accurate as full speed allows without cycle accuracy, and the `files` launcher, which draws the compact 20 px-row Lumen 2x UI with 18 visible rows, marquee scrolling of clipped selected labels (1 s start delay, 40 px/s, 1 s end hold, 1 s post-snap delay), directory-first alphabetical sorting, a location bar with green counter, violet divider, green selection bar and scrollbar, and claims `/dev/touch0` app mode to park the network/console and relabel the margins as PgUp/PgDn on the right column and Up/Enter/Quit on the bottom strip. The main UI margins carry the green Hold key, APPS and ABCD labels and the top status strip; Wi-Fi, SSH, BLE, Reticulum, touch, haptics and the panel console are working. Verification at this point is 717 of 717 host tests passing with one skip from `python3 tools/tests/run_all.py` and a clean release build. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as the archival handoff the syntax defines: it identifies the archive by filename, summarizes the live project state, uses `N/A` for the stages that do not apply to a rollover, and numbers the new log from one.

#### Next Steps:

The next actionable work is to commit the Filesystem storage-root change (a single `Filesystem` entry opening `/`, replacing the redundant `SD Storage` entry and the planned `Internal Storage` entry) and then wire `.gb` and `.gbc` file associations, touch row selection, and launching `files` from the APPS margin button. Remaining open work carried forward includes diagnosing Harry Potter and the Sorcerer's Stone's few slow frames and small audio drops, testing the 120 MHz memory setting hot or on a low battery, a 300-boot soak of the current image, and the README's untested-on-board items. The watch is running the current image with the console up and Wi-Fi associated; the next hardware build follows TOL-001 and TOL-002, flashes only the app at `0x20000` per TOL-006, and should pulse reset through the same serial handle it will read because the USB-Serial-JTAG endpoint re-enumerates on reset.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 2 COMMIT Unreleased 2026-12-20T17:32:54-07:00

#### Coming From:

Unreleased 76f4aad

#### Purpose:

Replace the separate SD Storage and Internal Storage entries with a single Filesystem entry on the virtual storage root.

#### Outcome:

`userland/apps/src/bin/files.rs` simplified the virtual storage root above `/` to one entry labelled `Filesystem`, which opens the watch's filesystem root `/`; the earlier `SD Storage` entry and the intermediate `Internal Storage` label were removed, and `/mnt/sd` is now reached by navigating the filesystem tree under `/`. The location bar shows `/` at the virtual root, `Filesystem` at `/`, and relative paths below `/`; when launched directly at the card root it shows `/mnt/sd`. The host suite passed 717 of 717 tests with one skip, the release build passed, and image `/tmp/eswatch_files8.img` (2,856,992 bytes, sha256 `17cf8f1d8cd0d2b0cd27210f8dae085960c38c0b59bb59c30aea4e9241d2de4f`) was flashed at `0x20000` with the hash verified and booted; the operator tested it and reported `pass`. README and reference record DEV-023 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry two of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Files app storage root is complete; next work is wiring `.gb` and `.gbc` file associations, touch row selection, and launching `files` from the APPS margin button. Further SD-card testing remains deferred to those features, and the open items from the rollover handoff are unchanged.

#### Files Modified:

- README.md
- userland/apps/src/bin/files.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 3 COMMIT Unreleased 2026-12-20T18:09:33-07:00

#### Coming From:

Unreleased 4cb3ec7

#### Purpose:

Add a static Launcher app that displays the approved 4x4 icon grid on the watch glass.

#### Outcome:

`userland/apps/src/bin/launcher.rs` draws the 320x400 icon grid using 64x64 dark-grey tiles with 2-pixel rounded violet borders, native 32x32 FatCow icons centred inside each tile, 1x Lumen labels beneath them, and a green selection outline plus label bar on the FILES tile. The 16 icons are embedded in `userland/apps/src/launcher_icons.rs` as 32-colour RGB565 palettes with 5-bit pixel indices generated by `tools/launcher_icons.py` from `/run/media/vash/GIT/fatcow/32x32`. `tools/launcher_mockup.py` renders the matching 410x502 mockup with the Files chrome, and `kernel/build.rs` adds `launcher` to the userland list, bringing the installed binary count to 227. The app claims launcher app mode through `/dev/touch0` (`TOUCH_IOC_APP_MODE` 0x4905), parking the console, status strip and network and relabelling the margins, and only the Quit button is wired. The release build passed, the host suite passed 717 of 717 tests with one skip, and image `/tmp/eswatch_launcher1.img` (2,872,864 bytes, sha256 `6a76d5468aa4c1a77f079d84c46e4f718f6976ffaa0711d36defd4d873001b55`) was flashed at `0x20000` with the hash verified and booted. The operator launched `/bin/launcher` over the serial console, saw the static icon grid, and reported `looks good. pass`. README command reference, binary counts and tools list, plus reference record DEV-023, were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry three of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Launcher screen is visually approved; next work is adding navigation between tiles, launching the selected app, and inspecting the APPS margin-button integration. The Files app file associations and touch selection remain open, as do the previously carried emulator performance, memory-setting, soak and README items.

#### Files Modified:

- kernel/build.rs
- README.md
- tools/launcher_icons.py
- tools/launcher_mockup.py
- userland/apps/src/bin/launcher.rs
- userland/apps/src/launcher_icons.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 4 COMMIT Unreleased 2026-12-20T18:30:04-07:00

#### Coming From:

Unreleased 5b7446b

#### Purpose:

Design the Launcher app's 3x3 Tabler outline icon-grid screen as a static mockup and record the approved look for the upcoming Launcher update.

#### Outcome:

`tools/launcher_mockup.py` now renders the approved 410x502 glass mockup using nine Tabler outline icons drawn at their native 64x64 size, 1x scale, with no tile background or border, a 3x3 grid across the 320x400 framebuffer, 2x Lumen labels beneath each icon, and the selected icon plus its green `0x07E0` label bar drawn in the selection green. Through operator iterations the 4x4 FatCow tile design became a 3x3 grid with 2x labels, then bare 64x64 icons, then the Tabler outline set, with the selected icon coloured green, and the labels settled as FILES, GBC, CLOCK, MUSIC, NOTES, CONSOLE, CONFIG, CALC and DATE. The renderer rasterises the SVGs through `tools/tabler_raster.py` (librsvg and cairo via ctypes) from the nine outline SVGs vendored under `tools/tabler-icons/`, whose MIT license is recorded in `THIRD_PARTY.md`. The rendered mockups are written under `ci-artifacts/` (gitignored) and the operator approved the design with `looks great. pass`. No firmware was built, flashed or tested in this design-only cycle, so Build and Deployment are N/A and User Test is PASS for the mockup review. README's tools directory line now lists the Tabler rasteriser and vendored icons. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry four of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Implement the approved 3x3 Tabler outline design in the Launcher app, build, flash the app at `0x20000` and leave it running on the watch for the operator's approval before logging that build cycle; after approval, add tile navigation and app launching. The Files app file associations and touch selection remain open, as do the previously carried emulator performance, memory-setting, soak and README items.

#### Files Modified:

- README.md
- THIRD_PARTY.md
- tools/launcher_mockup.py
- tools/tabler_raster.py
- tools/tabler-icons/LICENSE
- tools/tabler-icons/calculator.svg
- tools/tabler-icons/calendar.svg
- tools/tabler-icons/clock.svg
- tools/tabler-icons/device-gamepad-2.svg
- tools/tabler-icons/folder.svg
- tools/tabler-icons/music.svg
- tools/tabler-icons/note.svg
- tools/tabler-icons/settings.svg
- tools/tabler-icons/terminal-2.svg

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 5 COMMIT Unreleased 2026-12-20T18:34:05-07:00

#### Coming From:

Unreleased 9c4c35d

#### Purpose:

Implement the approved 3x3 Tabler outline icon-grid design in the Launcher app and run it on the watch.

#### Outcome:

`userland/apps/src/bin/launcher.rs` now draws the approved 3x3 grid of nine 64x64 Tabler outline icons at 1x with no tile background or border on the 320x400 framebuffer, each with a 2x Lumen label beneath it: FILES, GBC, CLOCK, MUSIC, NOTES, CONSOLE, CONFIG, CALC and DATE. `tools/launcher_icons.py` was rewritten to rasterise the nine vendored Tabler SVGs at 64x64 through `tools/tabler_raster.py` and pack each icon's alpha into a 2-bit coverage mask (1,024 bytes per icon, four pixels per byte), regenerating `userland/apps/src/launcher_icons.rs`; the app tints each mask white, or selection green (`0x07E0`) for the selected tile, through four-step alpha shades, and draws the selected label on a green rounded bar with black text. App mode and the Quit-only exit are unchanged. The release build passed, the host suite passed 717 of 717 tests with one skip, and image `/tmp/eswatch_launcher2.img` (2,870,560 bytes, sha256 `5f87d392ca6e4cc2b6f2614a024a9b3d684dcc71b0f94c2373db3b0b9d303beb`) was flashed at `0x20000` with the hash verified and booted. `/bin/launcher` was launched over the serial console, app mode engaged, and the operator checked the screen, unplugged the watch, and reported `looks good`. README's launcher entry and tools line were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry five of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Launcher look is approved and the operator will continue tweaking the UI; next work is further presentation changes followed by tile navigation and app launching once the visuals settle. The Files app file associations and touch selection remain open, as do the previously carried emulator performance, memory-setting, soak and README items.

#### Files Modified:

- README.md
- tools/launcher_icons.py
- userland/apps/src/bin/launcher.rs
- userland/apps/src/launcher_icons.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 6 COMMIT Unreleased 2026-12-20T18:56:40-07:00

#### Coming From:

Unreleased 93d2701

#### Purpose:

Design and record the Launcher app's purple-and-green color scheme as a static mockup for the next Launcher update.

#### Outcome:

`tools/launcher_mockup.py` now renders the approved color scheme for the 3x3 Tabler outline grid: inactive icons use the exact margin-border purple (`0x58CB`), the selected icon uses selection green (`0x07E0`), the selected label sits on a green rounded bar with black inverted text, and all other labels are white on the black framebuffer. Through operator iterations the mockup also rendered an inverted white-and-green variant, a `0x10A2` dark-grey framebuffer variant, an all-green-icons variant, and an initial purple-and-green variant with a lighter purple and no label bar; the operator settled on the border purple with the green inverted label bar restored and approved it with `looks great!`. The rendered mockups are written under `ci-artifacts/` (gitignored). No firmware was built, flashed or tested in this design-only cycle, so Build and Deployment are N/A and User Test is PASS for the mockup review. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry six of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Apply the approved purple-and-green color scheme to the Launcher app, update its README entry, build, flash at `0x20000` and leave `/bin/launcher` running on the watch for the operator's approval before logging that build cycle; after approval, add tile navigation and app launching. The Files app file associations and touch selection remain open, as do the previously carried emulator performance, memory-setting, soak and README items.

#### Files Modified:

- tools/launcher_mockup.py

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: PASS

---

## 7 COMMIT Unreleased 2026-12-20T19:05:49-07:00

#### Coming From:

Unreleased 515f53d

#### Purpose:

Apply the approved purple-and-green color scheme to the Launcher app and run it on the watch.

#### Outcome:

`userland/apps/src/bin/launcher.rs` now tints the nine 64x64 Tabler outline icons with the margin-border purple (`0x58CB`) for inactive tiles and selection green (`0x07E0`) for the selected tile through new four-step `PURPLE_LEVELS` and existing `GREEN_LEVELS` alpha shades; the selected label keeps its green rounded bar with black inverted text, and all other labels remain white on the black framebuffer. App mode, geometry and the Quit-only exit are unchanged, and README's launcher entry now describes the purple inactive tint and white labels. The release build passed, the host suite passed 717 of 717 tests with one skip, and image `/tmp/eswatch_launcher3.img` (2,870,560 bytes, sha256 `819c3ba8894023d917a790ab561a571f7ce536ecf66d4a3af36c0a0527ba1f6a`) was flashed at `0x20000` with the hash verified and booted. `/bin/launcher` was launched over the serial console, app mode engaged, and the operator checked the purple-and-green screen and reported `looks great. pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seven of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Launcher color scheme is approved; next work is adding tile navigation and app launching. The Files app file associations and touch selection remain open, as do the previously carried emulator performance, memory-setting, soak and README items.

#### Files Modified:

- README.md
- userland/apps/src/bin/launcher.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 8 COMMIT Unreleased 2026-12-20T19:29:35-07:00

#### Coming From:

Unreleased d44150c

#### Purpose:

Turn the Launcher into a 4-page, 36-app grid navigated by the right-margin arrows and PgUp/PgDn buttons.

#### Outcome:

`userland/apps/src/bin/launcher.rs` now draws the current 3x3 page of a 4-page, 36-app grid on the 320x400 framebuffer with no selector: all nine visible 64x64 Tabler outline icons are tinted selection green (`0x07E0`) and all 2x Lumen labels are white. The right margin's up and down arrows scroll the visible apps by one row across the 12-row grid, its PgUp/PgDn buttons jump between the four 9-app page starts, and the bottom-strip Quit exits. Pages 2-4 are filled with placeholder apps: WEATHER, CAMERA, RADIO, TIMER, PHOTOS, MAIL, MAPS, WEB, VIDEO; VOICE, ALARM, LIGHT, BATTERY, WIFI, BLE, GPS, HEALTH, STEPS; and GAMES, NEWS, README, SYSTEM, STORAGE, NETWORK, RADAR, LOCK, ABOUT. `tools/launcher_icons.py` now rasterises all 36 icons from the 27 newly vendored Tabler SVGs and compresses the 36,864-byte 2-bit coverage table into an 8,854-byte LZSS stream that `launcher.rs` unpacks into a heap buffer at launch; the first build placed the uncompressed table in `.text.icons`, overflowed the 48 KB text slot and faulted with SIGBUS at load, which the compressed layout resolved. `tools/launcher_mockup.py` was updated to the all-green no-selector design, README's launcher entry and THIRD_PARTY.md's Tabler notice were updated, and the new SVG files were added under `tools/tabler-icons/`. The release build passed, the host suite passed 717 of 717 tests with one skip, and image `/tmp/eswatch_launcher4b.img` (2,871,328 bytes, sha256 `9c223caec4789520d9e62d9a4211a5a7a82e81c3fd35d6ae02e496bab9645b19`) was flashed at `0x20000` with the hash verified and booted. `/bin/launcher` was launched over the serial console, app mode engaged, and the operator tested the four pages and reported `looks great! pass`. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eight of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The Launcher's four-page scroll and paging work is approved; next work is wiring touch activation of icons to launch apps. The Files app file associations and touch selection remain open, as do the previously carried emulator performance, memory-setting, soak and README items.

#### Files Modified:

- README.md
- THIRD_PARTY.md
- tools/launcher_icons.py
- tools/launcher_mockup.py
- tools/tabler-icons/alarm.svg
- tools/tabler-icons/battery-charging.svg
- tools/tabler-icons/bluetooth.svg
- tools/tabler-icons/book.svg
- tools/tabler-icons/bulb.svg
- tools/tabler-icons/camera.svg
- tools/tabler-icons/cpu.svg
- tools/tabler-icons/database.svg
- tools/tabler-icons/dice.svg
- tools/tabler-icons/heartbeat.svg
- tools/tabler-icons/info-circle.svg
- tools/tabler-icons/mail.svg
- tools/tabler-icons/map-pin.svg
- tools/tabler-icons/map.svg
- tools/tabler-icons/microphone.svg
- tools/tabler-icons/network.svg
- tools/tabler-icons/news.svg
- tools/tabler-icons/photo.svg
- tools/tabler-icons/radar.svg
- tools/tabler-icons/radio.svg
- tools/tabler-icons/shield.svg
- tools/tabler-icons/stopwatch.svg
- tools/tabler-icons/sun.svg
- tools/tabler-icons/video.svg
- tools/tabler-icons/walk.svg
- tools/tabler-icons/wifi.svg
- tools/tabler-icons/world.svg
- userland/apps/src/bin/launcher.rs
- userland/apps/src/launcher_icons.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 9 COMMIT Unreleased 2026-12-20T19:38:59-07:00

#### Coming From:

Unreleased 7760f2b

#### Purpose:

Take a verified full 16 MiB flash backup of the watch after the four-page Launcher cycle.

#### Outcome:

The full 16 MiB flash was read with `esptool --chip esp32s3 -p /dev/ttyACM0 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000` into `backups/espressowatch-2026-12-20T1932.bin`, 16777216 bytes in 362.2 seconds at 370.6 kbit/s, sha256 `a6f1450f49a6e4c9a4816ca1aaf0790f5281417d5acbe66c5f250c8063e70186`; the app region at 0x20000 compared byte for byte with the last flashed image `/tmp/eswatch_launcher4b.img` (2871328 bytes, sha256 `9c223caec4789520d9e62d9a4211a5a7a82e81c3fd35d6ae02e496bab9645b19`), the partition table at 0x8000 began with the `aa50` magic and parsed six entries, and `git check-ignore` confirmed the dump is excluded by the `backups/` rule. The board was hard-reset out of the bootloader afterwards with `flash_id`. No firmware was built, deployed or tested in this diagnostic-only cycle, so Files Modified is None and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry nine of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, no Files Modified entries, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the verified backup is kept locally and untracked, and the watch is back out of the bootloader. The active log is at entry nine of the rolled-over log, so the next work is the previously carried Launcher touch activation, Files app file associations and touch selection, and the emulator performance, memory-setting, soak and README items.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 10 COMMIT Unreleased 2026-12-20T19:52:43-07:00

#### Coming From:

Unreleased 7dad716

#### Purpose:

Start the Launcher at boot as the watch's home screen without parking the status strip, GNSS or network.

#### Outcome:

`kernel/src/drivers/wifi.rs` gained a `HOME_MODE` state with `enter_home_mode`, `leave_home_mode` and `launcher_owns_glass`, which claims the framebuffer and margin buttons for the boot launcher while leaving the status strip, GNSS and Wi-Fi running and parking only the panel console's drawing; `enter_emu_mode`, `enter_app_mode`, the leave paths and `emu_process_exit` respect and clear it. `kernel/src/drivers/touch.rs` added root-only `TOUCH_IOC_HOME_MODE` (0x4907) and routes margin buttons to the home owner through the existing `TOUCH_IOC_APP_BUTTON`; `kernel/src/drivers/panelterm.rs` stops drawing while home mode owns the glass and redraws when released. `kernel/src/main.rs` seeds `/etc/services.d/launcher.service` and enables it in `/etc/services.conf` on first install, leaving later `systemctl disable launcher` alone, so PID 1 starts `/bin/launcher` at boot; `userland/apps/src/bin/launcher.rs` now uses home mode, and the panel shell stays alive as fallback with Quit returning to the console. On the watch, `launcher|simple|enabled|active|running|12|0` was running from boot while Wi-Fi stayed associated at 10.10.0.18 and `coredumpctl` showed no new launcher fault. The release build passed, the host suite passed 717 of 717 tests with one skip, and image `/tmp/eswatch_home1.img` (2,872,672 bytes, sha256 `542750dd73e1b6462aec75ab5f283004e763b4b304de5aa973598eccff1b143e`) was flashed at `0x20000` with the hash verified and booted; the operator tested it and reported `works good. pass`. README's launcher and touch entries and reference record DEV-023 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry ten of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

The boot home launcher is approved; next work is wiring touch activation of icons to launch apps. The Files app file associations and touch selection remain open, as do the previously carried emulator performance, memory-setting, soak and README items, plus the observed `/run/systemd/units.state.tmp` rename not landing.

#### Files Modified:

- README.md
- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- kernel/src/main.rs
- userland/apps/src/bin/launcher.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 11 COMMIT Unreleased 2026-12-22T10:00:27-07:00

#### Coming From:

Unreleased faf894b

#### Purpose:

Let the user tap the Launcher's FILES icon to start the Files app and return to the Launcher when Files exits.

#### Outcome:

`kernel/src/drivers/touch.rs` now queues the first touch-down of each gesture that lands inside the 320x400 framebuffer while app or home mode is active and hands it to the owner through the new root-only `TOUCH_IOC_APP_TAP` (0x4908) as `1<<20 | x<<10 | y` in framebuffer coordinates, using `fb_point`, `tap_code` and `TAP_PRESENT` added to `kernel/src/drivers/margins_geom.rs`, with the tap queue cleared alongside queued margin buttons. `kernel/src/drivers/wifi.rs` previously refused app or emulator mode with Busy while another process held home mode; at the operator's choice of the kernel handoff over a Launcher-only release, `enter_app_mode` and `enter_emu_mode` now suspend the home claim in `HOME_SUSPENDED`, and `release_glass`, shared by `leave_app_mode`, `leave_emu_mode` and `emu_process_exit`, returns home mode to the suspended launcher with the launcher margins and no console redraw when it is still alive, or restores the main chrome and console otherwise, which also lets `files` or `gbc` started over SSH take the glass while the Launcher runs. `userland/apps/src/bin/launcher.rs` maps each tap to the icon under it, using hit boxes that cover the icon, label and half of each neighbouring gap, and for FILES fires a haptic tap, spawns `/bin/files`, waits with `waitpid`, reclaims home mode, drains stale input and redraws its current page; the other icons stay unwired. A new `fb_tap` host case was added to `tools/tests/margin_host/main.rs` and `tools/tests/margin_input_tests.py`. The release build passed, the host suite passed 718 of 718 tests with one skip, and image `/tmp/eswatch_tap1.img` (2,873,632 bytes, sha256 `8f578abda08b3691d2cedea06e6226ee4bf9cff7414cfb79b184ad1e98e0a39f`) was flashed at `0x20000` with the hash verified and booted with `/bin/launcher` running from boot; the Launcher binary is 3,691 bytes of text and 10,526 bytes of rodata, inside its slot. The operator tapped FILES, used and quit Files, and reported `works good. pass`; afterwards `coredumpctl` listed only three older dumps whose pids do not match this boot's processes. README's touch, launcher and test-count entries and reference record DEV-023 were updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eleven of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Tap-to-launch works for FILES; next work is wiring the remaining real apps on the Launcher, such as GBC and CONSOLE, through the same tap path. The Files app file associations and touch row selection, which can now use `TOUCH_IOC_APP_TAP`, remain open, as do the previously carried emulator performance, memory-setting, soak and README items and the `/run/systemd/units.state.tmp` rename not landing, which also leaves `systemctl status launcher` reporting the running Launcher as inactive.

#### Files Modified:

- README.md
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py
- userland/apps/src/bin/launcher.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 12 COMMIT Unreleased 2026-12-22T10:58:44-07:00

#### Coming From:

Unreleased 8953efc

#### Purpose:

Take a verified full 16 MiB flash backup of the watch before the architecture rework begins.

#### Outcome:

The full 16 MiB flash was read with `esptool --chip esp32s3 -p /dev/ttyACM0 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000` into `backups/espressowatch-2026-12-22T1030.bin`, 16777216 bytes in 183.9 seconds at 730.0 kbit/s, sha256 `9cae15dd6fdec62ba4694c35d78e2a8539cf69af48e437d94b80a90e3d7a2971`. The app region at 0x20000 compared byte for byte with the last flashed image `/tmp/eswatch_tap1.img` (2873632 bytes, sha256 `8f578abda08b3691d2cedea06e6226ee4bf9cff7414cfb79b184ad1e98e0a39f`), and the partition table at 0x8000 parsed seven entries plus its MD5 entry, nvs, otadata, factory, ota_0, fs, littlefs and coredump, matching `partitions.csv` exactly; entry 9 in this log recorded six entries for the same table, which was a miscount rather than a change. `git check-ignore` confirmed the dump is excluded by the `backups/` rule, and the board was hard-reset out of the bootloader afterwards with `flash_id`. No firmware was built, deployed or tested in this diagnostic-only cycle, so Files Modified is None. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry twelve of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, no Files Modified entries, and allowed Status values.

#### Next Steps:

No work remains for this cycle; the verified backup is kept locally and untracked. The next work is step one of the approved architecture plan, POSIX command substitution in `/bin/sh`, followed by `files --pick`, the `gbc-menu` script and the GBC icon.

#### Files Modified:

None.

#### Status:

- Build: N/A
- Deployment: N/A
- User Test: N/A

---

## 13 COMMIT Unreleased 2026-12-22T10:58:59-07:00

#### Coming From:

Unreleased 3f990a9

#### Purpose:

Add POSIX command substitution to `/bin/sh` as step one of the approved Linux-style architecture plan.

#### Outcome:

`userland/apps/src/bin/sh.rs` now expands `$(cmd)` by running `sh -c cmd` with its stdout on a pipe, reading the output to end of file and then reaping the child; nested substitutions work, quotes inside a substitution are tracked separately from the surrounding ones, trailing newlines are dropped and remaining newlines become spaces, arithmetic `$((...))` is left literal, and `;`, `&&` and `||` inside a substitution are no longer split by the command chainer. An assignment's value is never word-split and its exit status is that of its last substitution, so `while x=$(cmd); do` stops when the command fails, and assignment values now get POSIX quote removal so `x=a"b c"d` sets `ab cd`; variables hold up to `PATH_MAX` (128) bytes instead of 48 and child shells read the whole `/run/sh.env` table instead of its first 512 bytes. The pure parsing lives in the new `userland/apps/src/sh_subst.rs`, compiled on the host by `tools/tests/sh_subst_host/main.rs` and `tools/tests/sh_subst_tests.py` with five cases. The first build hung on `echo $(echo hello)`: the parent shell (pid 13) sat blocked on the pipe while its `sh -c` child (pid 14) was a Zombie still holding the write end, because the kernel released fd tables only at reap; at the operator's choice of the kernel fix over a temp-file workaround, `kernel/src/scheduler/process.rs` gained `close_files_at_exit`, called from `sys_exit` in `kernel/src/syscall/handler.rs` and from `terminate_current_on_fault` after the process is marked Zombie and before the parent is woken, as POSIX `_exit` and Linux's `exit_files` do, recorded as reference API-026. The second build then showed `p=/dir/$(cmd)` with a spaced result running as a command because only a substitution directly after `NAME=` was treated as an assignment; `is_assign_word` and `unquote_value` fixed that. The final release build passed with `sh` at 18,757 bytes of text and 12,256 bytes of bss, the host suite passed 723 of 723 tests, and image `/tmp/eswatch_subst3.img` (2,875,392 bytes, sha256 `89fd17f8422e380bbd34393fa570e98dfc3de2086434f9de10ba1df6aff84541`) was flashed at `0x20000` with the hash verified. On the serial console nesting, a quoted `)`, variables reaching the child, a pipe inside a substitution, `for f in $(ls ...)`, a script loop on `while r=$(test ...)`, `echo hi | cat` and a 122-character ROM path through `p=/mnt/sd/media/gbc/retail/$(ls ... | grep Beauty)` all behaved correctly, and six SSH pty sessions in a row ran against the pool of four ptys; an SSH reconnect made immediately after a session closes is refused because the single SSH listening socket is re-armed only once the old connection has fully closed, which predates this change, and `rnsh`, still unverified on this board, was not tested. The operator ran the test commands over SSH and reported `looks good`. README's shell, job-control and test-count text was updated and reference record API-026 added. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry thirteen of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Step two of the architecture plan is next: add `files --pick DIR`, which prints the chosen path on stdout and exits 1 on Quit, a `/bin/gbc-menu` script that loops `rom=$(files --pick "$start")` and `gbc "$rom"` starting at `/mnt/sd/media`, and wire the Launcher's GBC icon to run it; the ROMs sit in `retail`, `homebrew` and `diagnostic` subfolders, and the shell's `while` loop is capped at 256 iterations. The previously carried emulator performance, memory-setting, soak, README and `/run/systemd/units.state.tmp` items remain open.

#### Files Modified:

- README.md
- kernel/src/scheduler/process.rs
- kernel/src/syscall/handler.rs
- tools/tests/sh_subst_host/main.rs
- tools/tests/sh_subst_tests.py
- userland/apps/src/bin/sh.rs
- userland/apps/src/sh_subst.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 14 COMMIT Unreleased 2026-12-22T11:10:06-07:00

#### Coming From:

Unreleased b5694d9

#### Purpose:

Launch Game Boy games from the Launcher's GBC icon through a Files picker and a shell script, as step two of the approved Linux-style architecture plan.

#### Outcome:

`userland/apps/src/bin/files.rs` now takes `files [--pick] [path]`: a path naming a file opens its folder with that file selected, and with `--pick` Enter on a file prints its full path on stdout and exits 0 while Quit or the power key exits 1, in the manner of `zenity --file-selection`; its diagnostics moved to stderr so they never land in a captured path, and without `--pick` Enter on a file still does nothing. The new `userland/scripts/gbc-menu` loops `while rom=$(files --pick "$start"); do gbc "$rom"; start="$rom"; done` from `/mnt/sd/media`, so a game's exit reopens the picker on that ROM and Quit ends the menu. `kernel/build.rs` now embeds every file in `userland/scripts/` into `USERLAND_BINARIES` so `install_userland` deploys and verifies scripts into `/bin` exactly like binaries, refusing a script that shares a binary's name, and `userland/apps/src/bin/launcher.rs` passes an argv list and runs `/bin/sh /bin/gbc-menu` for the GBC icon because the kernel does not yet start a `#!` script by name; no kernel runtime code changed, because the picker and `gbc` take turns and the existing home-mode suspend covers each in turn. The release build passed with `files` at 19,285 bytes and `launcher` at 3,867 bytes of text, the host suite passed 723 of 723 tests, and image `/tmp/eswatch_pick1.img` (2,877,184 bytes, sha256 `8d55407ee8940841ae20066743f45a359a8bc8e04d0bf96c5083a34a390f5182`) was flashed at `0x20000` with the hash verified; `/bin/gbc-menu` was installed at 307 bytes and the Launcher ran from boot. Starting `files` over SSH was refused app mode because the SSH login `vash` is uid 1000 and the glass is root-only, which is the existing and intended rule, so the flow was tested on the glass. The operator tapped GBC, picked and played two different games, returned to the picker on each ROM, and reported `pass. i ran 2 differnt games. worked perfect.` Two limits found on the way were recorded in the architecture plan rather than fixed here: shell variables live in one shared `/run/sh.env` table of 16 slots that silently drops new names when full, and scripts take no positional arguments. README's `files`, `launcher`, new `gbc-menu` and `userland/scripts/` text was updated. The core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fourteen of the rolled-over active log with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Step three of the architecture plan is next: kernel glass ownership modelled on terminal job control, with a read()-able event device, margin labels set by the owner, network parking as a separate request, the gamepad cluster drawn by `gbc`, and a root-only explicit take for other sessions, then porting the Launcher, Files and `gbc` and removing the old modes. Kernel `#!` script support and per-process environment inheritance at spawn are to be folded into the build order before step four, and the previously carried emulator performance, memory-setting, soak, README and `/run/systemd/units.state.tmp` items remain open.

#### Files Modified:

- README.md
- kernel/build.rs
- userland/apps/src/bin/files.rs
- userland/apps/src/bin/launcher.rs
- userland/scripts/gbc-menu

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 15 COMMIT Unreleased 2026-12-22T11:40:59-07:00

#### Coming From:

Unreleased 00abf70

#### Purpose:

Make seat0's foreground process group the owner of the glass, as cycle 3a of the approved architecture plan, while the old mode ioctls keep working as shims.

#### Outcome:

The new `kernel/src/drivers/glass.rs` replaces the `EMU_MODE`, `APP_MODE`, `HOME_MODE`, `EMU_OWNER` and `HOME_SUSPENDED` flags in `kernel/src/drivers/wifi.rs` with a table of graphics holders resolved against the foreground group of the seat0 session, modelled on `tcsetpgrp`, `TIOCSCTTY` and `KDSETMODE` (API-027): the most recent holder in the foreground group owns the glass, a root process from another session takes it explicitly until it exits, a live foreground group without graphics keeps the last frame with input dropped, and a dead foreground group or no holder returns the console. The home, app and emulator mode ioctls now request graphics with a kind that still chooses the margin layout and network parking, ownership is recomputed on every request, release, reap, seat0 foreground change and `setpgid`, and `/dev/glass` prints the mode, owner, foreground group and holders and answers `GLASS_SETCTTY` (0x4B01, root only), which `userland/apps/src/bin/launcher.rs` calls at startup to join seat0 as its foreground group so the programs it starts inherit it. `userland/apps/src/bin/sh.rs` now does job control only in its interactive loop, as POSIX `set -m` defaults, so `gbc-menu`'s picker and game stay in the Launcher's group; the approved plan said the shell would restore the foreground to its own group after a job, but on the serial console a nonzero foreground marks a running job, so that would have made `^C` at the prompt kill the shell. The first flash showed no seat0 in `/proc/sessions` and exposed a pre-existing defect: remote session ids started at 1, the panel's fixed id, so the first SSH or rnsh login after boot replaced seat0 in the session table, and `kernel/src/session.rs` now numbers them from 2. The release build was clean, the host suite passed 723 of 723 tests, and image `/tmp/eswatch_glass2.img` (2,879,840 bytes of application, sha256 `da482acddc727f7e11e61f2d9c7cee01b13344edfba4e33569302a2f8dbda993`) was flashed at `0x20000` with the hash verified. On the watch `/dev/glass` showed the Launcher as seat0's foreground group and home owner with seat0 listed as session 1, a root `files` started in the background from the serial console took the glass and parked Wi-Fi and, when killed, returned the glass to the Launcher and Wi-Fi reconnected, and `files` from the non-root SSH login was still refused. The operator accidentally quit the Launcher, which correctly returned the console with no holder, the Launcher was restarted with `systemctl start launcher` and rejoined seat0, and the operator then tested Files and gbc-menu from the Launcher and reported `pass. files and gbc both worked`. README gained the glass ownership and shell job control text, `.ai/core-reference.md` gained API-027 and a DEV-023 revision, and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry fifteen with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Cycle 3b is next: a read()-able input event device for the glass foreground with Linux key codes and touch events, owner-set margin layouts, and porting the Launcher and Files to them so Files stops parking the network. Cycles 3c and 3d, kernel `#!` scripts, per-process environment inheritance and the previously carried emulator performance, memory-setting, soak, README and `/run/systemd/units.state.tmp` items remain open.

#### Files Modified:

- README.md
- kernel/src/drivers/glass.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/panelterm.rs
- kernel/src/drivers/wifi.rs
- kernel/src/scheduler/process.rs
- kernel/src/session.rs
- kernel/src/syscall/handler.rs
- kernel/src/vfs/devfs.rs
- userland/apps/src/bin/launcher.rs
- userland/apps/src/bin/sh.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 16 COMMIT Unreleased 2026-12-22T14:48:25-07:00

#### Coming From:

Unreleased 7a6409d

#### Purpose:

Give the glass owner a read()-able Linux input event device and owner-set margin layouts, as cycle 3b of the approved architecture plan, and move the Launcher and Files onto them so Files stops parking the network.

#### Outcome:

The new `kernel/src/drivers/input.rs` serves `/dev/input/event0` (registered through a new devfs directory node) in the Linux 16-byte `struct input_event` format with Linux key codes (API-028): margin presses arrive as `EV_KEY` press and release with the code the owner assigned, framebuffer touches as single-touch `ABS_X`/`ABS_Y` and `BTN_TOUCH` with moves, every group ends in `SYN_REPORT`, an overflow of the 64-event queue is replaced by `SYN_DROPPED`, the queue is readable only by the graphics owner and is emptied whenever the glass changes hands, `read` never blocks, and `INPUT_IOC_WAIT` (0x4501) sleeps on the new `EVENT_INPUT` with a millisecond timeout in place of `poll`. `kernel/src/drivers/glass.rs` gained `GLASS_GRAPHICS` (0x4B02) for a new `gfx` holder kind that parks only the console's drawing, and `GLASS_SET_LAYOUT` (0x4B03), a 156-byte array of thirteen slots each holding a key code, shown, arrow and accent flags and an 8-byte label, kept per holder and drawn by the new `margins::paint_layout` on every handoff in the existing margin style; a take from another session now requires root for every kind. `kernel/src/drivers/touch.rs` maps a fresh press through `margins_geom::slot_at` to the owner's slot code and sends a release only if the owner has not changed, and Hold is a plain slot in a layout. As agreed when the plan was approved, one item was pulled forward from 3c: `kernel/src/drivers/button.rs` sends the power key as `KEY_POWER` to a layout owner, so Files keeps its power-key quit in the picker. The shared client `userland/apps/src/glass_input.rs` is used by `userland/apps/src/bin/launcher.rs` and `userland/apps/src/bin/files.rs`, which dropped the `/dev/touch0` app and home mode ioctls; gbc still uses emulator mode until 3c. The release build was clean, the host suite passed 724 of 724 tests with the new `case_layout_slots` checking slot numbering against `hit_test` over every panel pixel, and image `/tmp/eswatch_input1.img` (2,888,960 bytes of application, sha256 `1c08f28ed85e72e3a116d1ce0b157158605f53b7e2e1fd2be221c4aba7b2b3e3`) was flashed at `0x20000` with the hash verified. On the watch `/dev/glass` showed the Launcher as the `gfx` owner and `/dev/input/event0` was listed, `files` from the non-root SSH login was refused, and a root `files` started in the background from the serial console took the glass while the SSH session stayed connected, then returned the glass to the Launcher when killed. The operator tested Launcher paging and taps, Files navigation and power-key quit, and the gbc-menu flow on the glass and reported `works great. pass`. README gained the event device, layout and driver table text, `.ai/core-reference.md` gained API-028 and a DEV-023 revision, and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry sixteen with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Cycle 3c is next: parking as an explicit request rather than a mode, `KEY_POWER` and owner layouts for gbc, gbc drawing its own gamepad cluster through a panel blit ioctl, and a volume ioctl on `/dev/snd0`, stopping to decide slot geometry if gbc outgrows its 48 KB text slot. Cycle 3d then removes the old mode ioctls and adds `docs/ARCHITECTURE.md`; kernel `#!` scripts, per-process environment inheritance, Files touch row selection and the previously carried emulator performance, memory-setting, soak, README and `/run/systemd/units.state.tmp` items remain open.

#### Files Modified:

- README.md
- kernel/src/drivers/button.rs
- kernel/src/drivers/glass.rs
- kernel/src/drivers/input.rs
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- kernel/src/scheduler/mod.rs
- kernel/src/vfs/devfs.rs
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py
- userland/apps/src/bin/files.rs
- userland/apps/src/bin/launcher.rs
- userland/apps/src/glass_input.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 17 COMMIT Unreleased 2026-12-22T15:05:37-07:00

#### Coming From:

Unreleased 586c9b5

#### Purpose:

Move gbc off emulator mode onto the glass interface, as cycle 3c of the approved architecture plan, with network parking as a request of its own, the power key as `KEY_POWER`, gbc drawing its own control cluster and margins, and a volume ioctl on `/dev/snd0`.

#### Outcome:

`kernel/src/drivers/wifi.rs` gained `WLAN_PARK` (8, root only), a request a process holds to park Wi-Fi, the network stack, Reticulum, GNSS and the status strip until it releases it or is reaped, and the net loop, `kernel/src/drivers/gnss.rs` and `kernel/src/drivers/status_strip.rs` now test `parked()`, which also still covers the old app and emulator kinds. `kernel/src/drivers/glass.rs` gained `GLASS_BLIT` (0x4B04), which writes an owner's RGB565 image anywhere on the 410x502 glass, and now remembers the layout it last painted so that a layout change from the same owner repaints only the slots that differ through the new `margins::paint_layout_changed`, leaving an owner's drawing next to unchanged slots alone. `kernel/src/drivers/audio.rs` gained `SND_IOC_SET_VOLUME` (0x5004) for the stream owner. `userland/apps/src/bin/gbc.rs` now opens the glass with its own layout (OPT, LOAD and the volume step on the left, the green Hold key, SEL and STRT on the right, the rest hidden, and a held variant showing SAVE), draws the control cluster with `GLASS_BLIT` from a 1,916-byte run-length image decoded into a PSRAM block taken directly from the kernel heap (the process allocator prefers internal SRAM for gbc), holds `WLAN_PARK`, quits on `KEY_POWER` from `/dev/input/event0`, and reads Hold, LOAD/SAVE, volume, Select and Start from the raw touch points with its own haptic taps, because the event device reports a margin key only for the first finger and Hold+LOAD is a two-finger press. A haptic tap now fires for any newly pressed control, so sliding onto a control taps where the kernel tapped only when a finger landed, and the volume button is ignored while Hold is down. The image `userland/apps/src/gbc_pad_image.rs` is generated by the new `tools/gbc_pad_image.py` through a new `emit` case in `tools/tests/gbc_pad_host/main.rs`, and `tools/tests/gbc_pad_tests.py` checks that it decodes to `gamepad_geom::pixel` and matches a fresh generation. gbc fits without the slot change the plan held in reserve, at 47,877 of 49,152 bytes of text and 11,060 of 16,384 bytes of data. The release build was clean, the host suite passed 726 of 726 tests, and image `/tmp/eswatch_gbc3c1.img` (2,894,752 bytes of application, sha256 `df0a03df656a592412855629ced0ef86ddb338407167b5aa254abda82949d122`) was flashed at `0x20000` with the hash verified. From the serial console a root `gbc zelda_dx.gbc 300` took the glass as kind `gfx`, parked Wi-Fi, started at volume step 0, ran 300 frames in 5,166 ms, and on exit Wi-Fi reconnected and the glass returned to the Launcher. The operator played two games from the GBC icon, checked the margins, cluster, controls and haptics, Hold, LOAD/SAVE, volume and the power-key exits, and reported `works great. pass`. A known limit is that gbc does not redraw its cluster if a root take from another session borrows the glass during a game. README was updated for gbc, `WLAN_PARK`, `GLASS_BLIT` and the volume ioctl, `.ai/core-reference.md` revised DEV-011, DEV-018, DEV-019 and DEV-023, and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry seventeen with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Cycle 3d is next: remove the unused emulator, app and home mode ioctls and their kernel paths (`WLAN_EMU_MODE`, `WLAN_EMU_STOP`, `WLAN_EMU_STATE`, `TOUCH_IOC_APP_MODE`, `TOUCH_IOC_HOME_MODE`, `TOUCH_IOC_APP_BUTTON`, `TOUCH_IOC_APP_TAP`, the kernel gamepad painting and volume cycling), write `docs/ARCHITECTURE.md`, and run a regression of the Launcher, Files, the picker, gbc, a serial root take and SSH. Kernel `#!` scripts, per-process environment inheritance, Files touch row selection and the previously carried emulator performance, memory-setting, soak, README and `/run/systemd/units.state.tmp` items remain open.

#### Files Modified:

- README.md
- kernel/src/drivers/audio.rs
- kernel/src/drivers/glass.rs
- kernel/src/drivers/gnss.rs
- kernel/src/drivers/margins.rs
- kernel/src/drivers/status_strip.rs
- kernel/src/drivers/wifi.rs
- kernel/src/scheduler/process.rs
- tools/gbc_pad_image.py
- tools/tests/gbc_pad_host/main.rs
- tools/tests/gbc_pad_tests.py
- userland/apps/src/bin/gbc.rs
- userland/apps/src/gbc_pad_image.rs
- userland/apps/src/glass_input.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 18 COMMIT Unreleased 2026-12-22T15:20:31-07:00

#### Coming From:

Unreleased 4dc7f3a

#### Purpose:

Remove the unused emulator, app and home screen modes and their kernel paths and document the glass architecture, as cycle 3d and the end of step 3 of the approved architecture plan.

#### Outcome:

The `/dev/wlan0` emulator requests (`WLAN_EMU_MODE`, `WLAN_EMU_STOP`, `WLAN_EMU_STATE`) and their state, the `/dev/touch0` app and home modes with their button and tap queues (`TOUCH_IOC_APP_MODE`, `TOUCH_IOC_APP_BUTTON`, `TOUCH_IOC_HOME_MODE`, `TOUCH_IOC_APP_TAP`), the home, app and emulator holder kinds in `kernel/src/drivers/glass.rs`, the emulator and app margin modes with `hide_for_emu` and the kernel's Select/Start, LOAD/SAVE and volume handling in `kernel/src/drivers/margins.rs`, `kernel/src/drivers/margins_geom.rs` and `kernel/src/drivers/touch.rs`, and the kernel gamepad painter `kernel/src/drivers/gamepad.rs` were removed. Glass ownership now has one kind, a layout-and-events owner. `parked()` in `kernel/src/drivers/wifi.rs` means only a live `WLAN_PARK` request. The power key in `kernel/src/drivers/button.rs` only sends `KEY_POWER` to the glass owner. `kernel/src/drivers/audio.rs` keeps its own volume gain table. The touch service queues the console's own margin buttons and tracks Hold only while the glass shows text. The gamepad geometry moved from the kernel to `userland/apps/src/gamepad_geom.rs` as the host-only source of gbc's generated image, with `tools/tests/gbc_pad_host/drivers.rs`, `tools/gbc_pad_image.py` and `tools/tests/gbc_pad_tests.py` repointed and `userland/apps/src/gbc_pad_image.rs` regenerated with an updated header. `tools/tests/margin_host/main.rs` and `tools/tests/margin_input_tests.py` dropped the five emulator and app cases and gained `hold_slot` and `gbc_faces`, the latter pinning the face bounds gbc's touch code repeats. The new `docs/ARCHITECTURE.md` describes the glass as a terminal, the calls a graphics program makes, how the Launcher, Files, gbc and `gbc-menu` connect, and the remaining steps. The release build was clean with no kernel or app warnings, the application image shrank by 5,088 bytes, the host suite passed 723 of 723 tests, and image `/tmp/eswatch_3d1.img` (2,889,664 bytes of application, sha256 `59bc1d6030a6c01d0311bbd6c94dfaf664d170db673d6d907380182926a75c13`) was flashed at `0x20000` with the hash verified. On the watch the Launcher owned the glass at boot, `files` from the non-root SSH login was refused, a root `files` from the serial console took the glass and returned it when killed, and a root `gbc zelda_dx.gbc 300` took the glass, parked Wi-Fi, returned the glass to the Launcher on exit and let SSH answer again. During that gbc run the serial console printed five `[sched] foreign stack: cur 5 (audio)` deferrals; this cycle did not touch the audio task beyond moving its gain table, earlier runs' output was not captured for comparison, and per API-002 a deferral alone is not a failure, so it is recorded here for follow-up. The operator ran the regression of the Launcher, Files, gbc from the GBC icon and the console margins and reported `works great. pass`. README dropped the removed interfaces and gained the `docs/` and shared-module entries, `.ai/core-reference.md` rewrote DEV-023 and DEV-018 for the current design and revised DEV-011, DEV-019 and API-027, and the core-syntax audit re-read `.ai/core.md` and `.ai/core-syntax.md`, inspected the complete `.ai/` diff, confirmed `.ai/core.md` is unchanged, and validated this entry as entry eighteen with a four-field header, six sections in canonical order, single-paragraph prose, a one-sentence Purpose, eligible source paths only under Files Modified, and allowed Status values.

#### Next Steps:

Step 3 of the architecture plan is complete. Next come the items found during steps 1 and 2: kernel `#!` scripts, per-process environment inheritance in place of `/run/sh.env`, and script positional arguments. After those, step 4 (`xdg-open`, `mime.types`, `mimeapps.list` and `.desktop` files, with Enter in Files going through `xdg-open`) and step 5 (the Launcher building its grid from `.desktop` files and icon files). Files touch row selection, a look at the audio task's foreign-stack deferrals during gbc, and the previously carried emulator performance, memory-setting, soak, README and `/run/systemd/units.state.tmp` items remain open.

#### Files Modified:

- README.md
- docs/ARCHITECTURE.md
- kernel/src/drivers/audio.rs
- kernel/src/drivers/button.rs
- kernel/src/drivers/gamepad.rs
- kernel/src/drivers/gamepad_geom.rs
- kernel/src/drivers/glass.rs
- kernel/src/drivers/margins.rs
- kernel/src/drivers/margins_geom.rs
- kernel/src/drivers/mod.rs
- kernel/src/drivers/touch.rs
- kernel/src/drivers/wifi.rs
- tools/gbc_pad_image.py
- tools/tests/gbc_pad_host/drivers.rs
- tools/tests/gbc_pad_host/main.rs
- tools/tests/gbc_pad_tests.py
- tools/tests/margin_host/main.rs
- tools/tests/margin_input_tests.py
- userland/apps/src/gamepad_geom.rs
- userland/apps/src/gbc_pad_image.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 19 COMMIT Unreleased 2026-12-22T15:47:03-07:00

#### Coming From:

Unreleased 2085389

#### Purpose:

Give every program an environment at spawn, start `#!` scripts by name and give scripts positional parameters, in place of the shared `/run/sh.env` and the Launcher's `sh /bin/gbc-menu`.

#### Outcome:

Syscall 6 (spawn) now takes an `envp` array as its fourth argument, and `kernel/src/fs/elf.rs` `write_args` lays out `[argc][argv][NULL][envp][NULL][strings]` at the top of the child's data slot. The new `kernel/src/fs/exec.rs` `prepare` starts a file whose first line is `#!interpreter [arg]` by its interpreter, as Linux `binfmt_script` does, using the pure parser and blob layout in the new `kernel/src/fs/exec_args.rs`; `sys_spawn` in `kernel/src/syscall/handler.rs` and the fallback shell's `spawn_child` in `kernel/src/shell/commands/mod.rs` both go through it. `userland/libc/src/lib.rs` keeps the blob from `_start` for `environ`, `env_entry` and `getenv`, `spawn` passes the caller's own environment and the new `spawn_env` an explicit one. `/bin/sh` stores variables with an exported flag, passes only exported ones to children, imports its environment at start or reads `/etc/profile` when it is empty, and gives scripts and `sh -c cmd name args` `$0` to `$9`, `$#`, `$*`, `$@` and `shift`; `$(...)` is handed every variable and the positional parameters because the shell cannot fork, and `"$@"` is joined like `"$*"`. `env` and `printenv` read their own environment and `env [-i] NAME=v cmd` runs a command with assignments; `/bin/export` was removed from the build, and because `/bin` persists across flashes `kernel/src/main.rs` now deletes the names in `RETIRED_BINARIES` at boot. The Launcher starts `/bin/gbc-menu` by name, and the boot `/etc/rc` no longer runs `sh /etc/profile`, which had only fed the shared file. The audio-task foreign-stack deferrals noted in entry 18 resolved through addr2line into `esp_wifi::compat::common::receive_queued`, the known esp-wifi case of API-002, and were dropped from open items at the operator's request. New host harness `tools/tests/exec_args_tests.py` covers `#!` parsing and the blob layout; README, `docs/ARCHITECTURE.md` and the new API-029 record describe the model. The release build was clean, the host suite passed 725 of 725 tests, and image `/tmp/eswatch_env2.img` (2,888,512 bytes of application, sha256 `1bb4b0dfd25d322ad13e144806cb501e959f58292d8d6927a537092452764585`) was flashed with the hash verified. On the watch `sh -c 'echo [$1] [$#] [$0]' x a b` printed `[a] [2] [x]`, an exported variable reached `printenv` and an unexported one did not, `env BAZ=3 printenv BAZ` printed 3, a `#!` script started by name printed its parameters before and after `shift`, `/bin/export` was gone, and over SSH the serial shell's variables were absent and `USER` and `HOME` were the account's. The operator tapped GBC in the Launcher, played a game through the picker and returned, and reported `works great. pass`. The core-syntax audit of the changed `.ai/` files passed.

#### Next Steps:

Step 4 of the architecture plan comes next: `xdg-open`, `mime.types`, `mimeapps.list` and `.desktop` files, with Enter on a file in Files opening it through `xdg-open`, then step 5, the Launcher building its grid from the `.desktop` files. Carried items remain Files touch row selection, hp_stone slow frames and audio drops, the 120 MHz memory test, the 300-boot soak, the README's untested rnsh items and the `units.state.tmp` rename.

#### Files Modified:

- README.md
- docs/ARCHITECTURE.md
- kernel/build.rs
- kernel/src/fs/elf.rs
- kernel/src/fs/exec.rs
- kernel/src/fs/exec_args.rs
- kernel/src/fs/mod.rs
- kernel/src/main.rs
- kernel/src/prelude.rs
- kernel/src/shell/commands/mod.rs
- kernel/src/syscall/handler.rs
- tools/tests/exec_args_host/main.rs
- tools/tests/exec_args_tests.py
- userland/apps/src/bin/env.rs
- userland/apps/src/bin/export.rs
- userland/apps/src/bin/launcher.rs
- userland/apps/src/bin/printenv.rs
- userland/apps/src/bin/sh.rs
- userland/libc/src/lib.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 20 COMMIT Unreleased 2026-12-22T16:00:56-07:00

#### Coming From:

Unreleased 74c0a30

#### Purpose:

Let Files open a file with its default application through a freedesktop-style `xdg-open`, desktop entries, `mime.types` and `mimeapps.list`, as step 4 of the approved architecture plan.

#### Outcome:

The new `xdg-open FILE` (`userland/apps/src/bin/xdg-open.rs`) types a folder as `inode/directory` and a file by its extension in `/etc/mime.types`, takes the first installed desktop file in `/usr/share/applications` that `~/.config/mimeapps.list`, `/etc/xdg/mimeapps.list` or `/usr/share/applications/mimeapps.list` names for the type, expands its `Exec` field codes for the file, starts it through `$PATH` and waits, exiting with xdg-utils' codes 1, 2, 3 and 4 on failure; the parsing lives in the new `userland/apps/src/xdg.rs`, covered by the new host harness `tools/tests/xdg_tests.py`. Files runs `xdg-open` on Enter outside `--pick` and rereads the folder keeping the selection when it returns, through a new `Glass::run` in `userland/apps/src/glass_input.rs` that the Launcher now also uses. The image's data files live in the new `userland/share/` tree at the paths they mirror (`/etc/mime.types` with `gb` and `gbc`, `gbc.desktop`, `files.desktop` and the default `mimeapps.list`), embedded by `kernel/build.rs` and installed at boot by `install_share` in `kernel/src/main.rs` through `install_file`, the verified write factored out of `install_userland`; installed copies are replaced when they differ, so local choices belong in the two override lists, which the image never writes, correcting the plan's statement that hand-edited files would never be overwritten. README, `docs/ARCHITECTURE.md` and the new API-030 record describe the model. The release build was clean, the host suite passed 729 of 729 tests, and image `/tmp/eswatch_xdg1.img` (2,902,144 bytes of application, sha256 `62001f3346e67abd113a319cb2c67ea01358db8b5967cfe7b1396f2947d5c05c`) was flashed with the hash verified. On the watch the data files were installed, `xdg-open` exited 2 for a missing file, 3 for a `.zip` and 1 without an argument, a temporary `/etc/xdg/mimeapps.list` entry for `inode/directory` printed `opened /tmp` and was removed, and `xdg-open` on `zelda_dx.gbc` from the root serial shell started gbc, which took the glass and returned it to the Launcher when stopped. The operator opened a ROM from Files started by the Launcher, came back to Files on quitting the game and reported `works great. pass`. The core-syntax audit of the changed `.ai/` files passed.

#### Next Steps:

Step 5 of the architecture plan comes next: the Launcher builds its grid from `.desktop` files with icon files and an order file, including a `gbc-menu.desktop` for the GBC icon. Carried items remain Files touch row selection, hp_stone slow frames and audio drops, the 120 MHz memory test, the 300-boot soak, the README's untested rnsh items and the `units.state.tmp` rename.

#### Files Modified:

- README.md
- docs/ARCHITECTURE.md
- kernel/build.rs
- kernel/src/main.rs
- tools/tests/xdg_host/main.rs
- tools/tests/xdg_tests.py
- userland/apps/src/bin/files.rs
- userland/apps/src/bin/launcher.rs
- userland/apps/src/bin/xdg-open.rs
- userland/apps/src/glass_input.rs
- userland/apps/src/xdg.rs
- userland/share/etc/mime.types
- userland/share/usr/share/applications/files.desktop
- userland/share/usr/share/applications/gbc.desktop
- userland/share/usr/share/applications/mimeapps.list

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 21 COMMIT Unreleased 2026-12-22T19:42:38-07:00

#### Coming From:

Unreleased 8237847

#### Purpose:

Make the Launcher build its icon grid from freedesktop desktop entries, icon theme files and an overridable order file, as step 5 of the approved architecture plan.

#### Outcome:

`userland/apps/src/bin/launcher.rs` now reads every desktop entry in `/usr/share/applications` with `Type=Application` and a `Name`, skipping `NoDisplay=true` and `Hidden=true`, labels each icon with its `Name` in capitals, draws it from `/usr/share/icons/hicolor/64x64/apps/<Icon>.pgm`, an 8-bit binary PGM coverage map rounded to four tint levels in place of freedesktop's PNG so the watch needs no decoder, and orders the grid by `/etc/xdg/launcher.order` if present, else the image's `/usr/share/applications/launcher.order`, with unlisted apps following by name; rows and pages follow the app count, a tap runs the entry's `Exec` line with field codes removed through `Glass::run`, and an entry without `Exec` does nothing. The PGM parser, tint rounding and ordering are in the new `userland/apps/src/launcher_apps.rs` with the new host harness `tools/tests/launcher_apps_tests.py`, and `userland/apps/src/xdg.rs` now removes `%f`, `%F`, `%u` and `%U` when there is no file. The image carries `gbc-menu.desktop`, an `Icon` key in `files.desktop` and 34 placeholder entries without `Exec` marked `X-Espresso-Placeholder=true`, ordered by `launcher.order` into the same 36 icons on the same four pages as before; `tools/launcher_icons.py` now renders the Tabler SVGs named by the `Icon` keys into the PGM files under `userland/share/` and validates them with `--check` (run by the new `tools/tests/launcher_icons_tests.py`), the embedded `userland/apps/src/launcher_icons.rs` table was removed, and the rendered icons round to the old masks with all 147,456 pixels identical. The Launcher's slot use moved from 4,455 bytes of text and 10,780 of data to 25,471 and 2,164. README, `docs/ARCHITECTURE.md`, `THIRD_PARTY.md` and API-030 were updated. The release build was clean, the host suite passed 733 of 733 tests across 28 harnesses, and image `/tmp/eswatch_grid1.img` (3,071,616 bytes, sha256 `f1b1c5189b95efd7337bd9d38e785509aa7f3de1a4ea59b3b0eebcd070be9fa0`) was flashed with the hash verified. On the watch the 36 icons and 39 application-directory files were installed and the Launcher owned the glass at boot; with a temporary `/etc/xdg/launcher.order` listing `about.desktop` and `gbc-menu.desktop`, the operator saw ABOUT and GBC first with the rest by name, ran GBC and opened a ROM from FILES on that grid, confirmed a placeholder tap did nothing and reported `works perfect. pass`, after which the override and `/etc/xdg` were removed and the Launcher restarted on the image's order. During the test a `systemctl restart launcher` over SSH as a non-root user fell back to systemctl's direct path, because init's `units.state` is missing, failed to join seat0 and left a stale `/run/launcher.pid`, so a later root restart left two Launchers running until the older was killed; a clean root restart afterwards replaced the Launcher correctly. The core-syntax audit of the changed `.ai/` files passed.

#### Next Steps:

Steps 1 to 5 of the architecture plan are complete, and the next work is the operator's choice among wiring further apps as desktop entries, Files touch row selection and the carried items: the `units.state.tmp` rename, now also known to leave `systemctl` managing services through its direct path where a non-root restart can leave a stale pid file, hp_stone slow frames and audio drops, the 120 MHz memory test, the 300-boot soak and the README's untested rnsh items.

#### Files Modified:

- docs/ARCHITECTURE.md
- README.md
- THIRD_PARTY.md
- tools/launcher_icons.py
- tools/tests/launcher_apps_host/main.rs
- tools/tests/launcher_apps_tests.py
- tools/tests/launcher_icons_tests.py
- tools/tests/xdg_host/main.rs
- userland/apps/src/bin/launcher.rs
- userland/apps/src/launcher_apps.rs
- userland/apps/src/launcher_icons.rs
- userland/apps/src/xdg.rs
- userland/share/usr/share/applications/about.desktop
- userland/share/usr/share/applications/alarm.desktop
- userland/share/usr/share/applications/battery.desktop
- userland/share/usr/share/applications/ble.desktop
- userland/share/usr/share/applications/calc.desktop
- userland/share/usr/share/applications/camera.desktop
- userland/share/usr/share/applications/clock.desktop
- userland/share/usr/share/applications/config.desktop
- userland/share/usr/share/applications/console.desktop
- userland/share/usr/share/applications/date.desktop
- userland/share/usr/share/applications/files.desktop
- userland/share/usr/share/applications/games.desktop
- userland/share/usr/share/applications/gbc-menu.desktop
- userland/share/usr/share/applications/gps.desktop
- userland/share/usr/share/applications/health.desktop
- userland/share/usr/share/applications/launcher.order
- userland/share/usr/share/applications/light.desktop
- userland/share/usr/share/applications/lock.desktop
- userland/share/usr/share/applications/mail.desktop
- userland/share/usr/share/applications/maps.desktop
- userland/share/usr/share/applications/music.desktop
- userland/share/usr/share/applications/network.desktop
- userland/share/usr/share/applications/news.desktop
- userland/share/usr/share/applications/notes.desktop
- userland/share/usr/share/applications/photos.desktop
- userland/share/usr/share/applications/radar.desktop
- userland/share/usr/share/applications/radio.desktop
- userland/share/usr/share/applications/readme.desktop
- userland/share/usr/share/applications/steps.desktop
- userland/share/usr/share/applications/storage.desktop
- userland/share/usr/share/applications/system.desktop
- userland/share/usr/share/applications/timer.desktop
- userland/share/usr/share/applications/video.desktop
- userland/share/usr/share/applications/voice.desktop
- userland/share/usr/share/applications/weather.desktop
- userland/share/usr/share/applications/web.desktop
- userland/share/usr/share/applications/wifi.desktop

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 22 COMMIT Unreleased 2026-12-22T22:47:11-07:00

#### Coming From:

Unreleased 2893c1d

#### Purpose:

Bring Aladdin's Game Boy Color intro to full speed by skipping hardware syncs that cannot change the result.

#### Outcome:

Profiling the 1,800-frame Aladdin intro on the watch gave `emu_avg_us` 18,512 with 1,626 frames over budget, 35.5 s against 30.1 s at full speed. Host counters traced this to a raster loop that, on about 110 lines a frame, waits on STAT and writes 32 bytes to BCPD, for about 1,900 STAT reads, 3,571 palette writes and 6,845 hardware syncs a frame, against about 900 syncs for Zelda DX and Harry Potter and the Sorcerer's Stone. `vendor/gnuboy/src/hw.rs` now syncs on a register read only when an event is due or the register is DIV or TIMA (`io_needs_sync`); sound register reads and other writes still sync. CGB palette index and data writes apply directly through `pal_write` when no event is due, since no line is rendered before the next event. An incremental palette conversion was also tried on the host and dropped, because it was slower than this change alone. The new `raster_palette` case in `tools/tests/gnuboy_host/main.rs`, run by `tools/tests/gnuboy_core_tests.py`, checks a per-line palette effect, and pins to the earlier core's hashes a loop that reads STAT and LY and writes the palette at every point of a line in both CPU speeds; two deliberately broken versions of the change failed it. On the host, frame and audio hashes matched the previous core over 3,000 scripted frames each of Aladdin, Zelda DX and Harry Potter and the Sorcerer's Stone, and 1,500 frames each of 14 other games. Aladdin ran 22 to 24% faster on the host and the others were unchanged. The release build was clean, with gbc text at 48,029 of 49,152 bytes, and the host suite passed 734 of 734 across 28 harnesses. Image `/tmp/eswatch_raster1.img` (3,071,744 bytes, sha256 `6b441e1cb08b82c2785c45706dc9c37892577268087b2ac211656c8e8a142d3a`) was flashed with the hash verified. On the watch, 1,800 Aladdin frames then measured `emu_avg_us` 15,231 with 417 over budget in 30.27 s, which is full speed. In an A/B against the previous image, Zelda DX measured 10,896 against 10,932 us and Harry Potter and the Sorcerer's Stone 11,807 against 11,857 us. The operator played Aladdin's intro and another game and reported `works perfect. pass`. DEV-022 and README were updated, and the core-syntax audit of the changed `.ai/` files passed.

#### Next Steps:

The next work is the operator's choice among profiling further games that show emulation issues or slowdowns, wiring further apps as desktop entries, Files touch row selection and the carried items: the `units.state.tmp` rename and `systemctl`'s direct-path stale pid file, hp_stone slow frames and audio drops, the 120 MHz memory test, the 300-boot soak and the README's untested rnsh items.

#### Files Modified:

- README.md
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- vendor/gnuboy/src/hw.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 23 COMMIT Unreleased 2026-12-22T23:07:08-07:00

#### Coming From:

Unreleased d3d26af

#### Purpose:

Fix the flickering fades and wrong colours in Alice in Wonderland's Game Boy Color intro.

#### Outcome:

Dumping the intro on the host and comparing it frame by frame with gambatte-libretro, built from source as a reference, showed our core's fades flashing through unrelated colours and the title screen left with wrong colours, while gambatte darkened smoothly. The game fades by reading its colours back through BCPD, and `vendor/gnuboy/src/hw.rs` `pal_write` left the byte just written as the BCPD and OCPD read value even after an auto-increment moved the index, where hardware returns palette memory at the new index (DEV-024). The read value now follows the selected index, and the new `palette_readback` case in `tools/tests/gnuboy_host/main.rs`, run by `tools/tests/gnuboy_core_tests.py`, checks reads after an auto-incrementing write, a plain write and a reselect for both palettes; it fails on the previous core. Over 1,800 intro frames against gambatte, the average pixel mismatch fell from 19.4% to 1.8% and the frames more than 5% off from 1,132 to 100, the remainder being animation steps a frame apart. Across the 543 GBC images on the card over 900 frames, only Alice in Wonderland, Little Nicky, and Pooh and Tigger's Hunny Safari changed, and both of the others moved closer to gambatte, Pooh from 16.2% to 5.5% and Little Nicky from 4.5% to 4.2%. The core does not model the mode-3 palette lockout, and nothing found so far depends on it. The release build was clean with gbc text at 48,041 of 49,152 bytes, the host suite passed 735 of 735 across 28 harnesses, and image `/tmp/eswatch_palrb1.img` (3,071,744 bytes, sha256 `ed39dfee89006a7022ad52d145e34fe7200bde687f12e96d8084df60443bb8e2`) was flashed with the hash verified. On the watch 600 Alice frames ran in 10.18 s at `emu_avg_us` 10,989 with one frame over budget, and 600 Zelda DX frames in 10.19 s at 12,361 with none. The operator played the Alice intro and another game and reported `works perfect. pass`. DEV-024 and README were added or updated, and the core-syntax audit of the changed `.ai/` files passed.

#### Next Steps:

The next work is the operator's choice among checking whether the differences left from gambatte in Pooh and Tigger's Hunny Safari and Little Nicky are visible, profiling further games that show emulation issues, wiring further apps as desktop entries, Files touch row selection and the carried items: the `units.state.tmp` rename and `systemctl`'s direct-path stale pid file, hp_stone slow frames and audio drops, the 120 MHz memory test, the 300-boot soak and the README's untested rnsh items.

#### Files Modified:

- README.md
- tools/tests/gnuboy_core_tests.py
- tools/tests/gnuboy_host/main.rs
- vendor/gnuboy/src/hw.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: PASS

---

## 24 COMMIT Unreleased 2026-12-22T23:38:25-07:00

#### Coming From:

Unreleased 263ca55

#### Purpose:

Give programs the Bluetooth controller state and the seen-device list as binary records, as cycle 1 of the approved plan for a Bluetooth settings app on a home-made widget module.

#### Outcome:

The operator chose to draw a small immediate-mode widget module of our own rather than port a toolkit, since ratatui had needed 64 KB slots, and approved a two-cycle plan: structured `/dev/ble0` ioctls first, then `userland/apps/src/ui.rs` and a `bluetooth` app opened from the Launcher's BLE icon. This cycle adds `kernel/src/drivers/ble_abi.rs`, shared by the kernel and by userland through a path include, with `BLE_INFO` (19), a 24-byte record of the step, flag bits, seen count, last disconnect reason, link handle, peer address and remembered address, and `BLE_SEEN_LIST` (20), up to eight 32-byte records of slot, RSSI, address and name, filled by `ble_hci::info` and `ble_hci::seen_records` and copied by `emit_bytes` in `kernel/src/drivers/ble.rs` (API-031). The record reports the remembered address from RAM rather than the stored bond, because reading the bond goes to flash on every poll. The `ble` command gains `info` and `list`, and the new `tools/tests/ble_abi_tests.py` harness pins both layouts byte for byte. While testing a planned stop-advertising ioctl, a host `bluetoothctl` scan never saw the watch, by name or by its address 80:45:6B:46:DF:56, after `ble advertise`, even with the watch's own scanning stopped; the advertising data also declares 14 significant bytes where the name needs 15. The watch is central-only with no GATT server, so the operator chose to leave advertising out: the stop ioctl, the advertising flag and `ble advertise off` were removed again and the plan file updated. The release build was clean, the host suite passed 738 of 738 across 29 harnesses, and image `/tmp/eswatch_bleabi2.img` (3,076,768 bytes, sha256 `62e28bdba882c6289d1ef71683d33d830f08f524259da59b1c8d9ee8e20fb338`) was flashed with the hash verified. After boot, `ble info` over SSH reported the controller enabled and watching for the K06 with remembered address D1:14:38:F6:3A:FF and 8 devices seen, and `ble list` printed the 8 records. The operator deferred testing to the next session and asked for this handoff commit. README and API-031 were updated, and the core-syntax audit of the changed `.ai/` files passed.

#### Next Steps:

The operator's test of this build is pending: `ble info`, then `ble scan` and `ble list`, optionally with the K06 connected to see `encrypted: yes` and `att ready: yes`. After that pass, cycle 2 of the plan in the session's plan file builds `userland/apps/src/ui.rs`, an immediate-mode widget module drawing through a small fill-rectangle and glyph trait in the Files look with Lumen text, the green selection bar and violet dividers, with header, label, button, toggle, scrolling list and confirm dialog widgets, no `core::fmt` and no layout engine, tested by a new `ui_host` harness. Cycle 2 also builds the `bluetooth` binary, polling `BLE_INFO` and `BLE_SEEN_LIST` about four times a second, with a status header, a Scan/Stop button, the device list, and Connect, Disconnect and Forget behind a confirm dialog, and it turns `ble.desktop` into a real entry with `Exec=bluetooth`, with size targets of about 8 KB for `ui.rs` and under 30 KB for the app. Advertising, text entry, multiple bonds and moving Files onto `ui.rs` are out of scope. The carried items remain: the `units.state.tmp` rename and `systemctl`'s direct-path stale pid file, hp_stone slow frames and audio drops, the 120 MHz memory test, the 300-boot soak and the README's untested rnsh items.

#### Files Modified:

- README.md
- kernel/src/drivers/ble.rs
- kernel/src/drivers/ble_abi.rs
- kernel/src/drivers/ble_hci.rs
- kernel/src/drivers/mod.rs
- tools/tests/ble_abi_host/main.rs
- tools/tests/ble_abi_tests.py
- userland/apps/src/bin/ble.rs

#### Status:

- Build: PASS
- Deployment: PASS
- User Test: NOT RUN

---
