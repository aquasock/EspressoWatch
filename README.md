# EspressoOS — A `no_std` Unix-like Operating System in Rust for ESP32-S3

[![Rust Version](https://img.shields.io/badge/Rust-Xtensa%20(esp)-orange?logo=rust)](https://github.com/esp-rs/rust)
[![Target Platform](https://img.shields.io/badge/Platform-LilyGo%20T--Watch%20Ultra-blue?logo=espressif)](https://www.espressif.com/en/products/socs/esp32-s3)
[![License](https://img.shields.io/badge/License-GPLv3-blue)](LICENSE)
[![Status](https://img.shields.io/badge/Status-Interactive%20shell%20%2B%20WiFi%20%2B%20SSH%20on%20hardware-brightgreen)](#2-status--running-on-hardware)
[![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/JorgeGBeltre/EspressoOS)


---

**EspressoOS** is a Unix-like operating system written from scratch in `no_std` Rust for the **LilyGo T-Watch Ultra** (Xtensa LX7 dual-core, 16 MB flash, 8 MB QUAD PSRAM, and a fitted 410x502 CO5300 AMOLED on a four-lane QSPI bus).

It operates under the Unix philosophy ("everything is a file"): preemptive multitasking with a handwritten Xtensa context switch, a Virtual File System (VFS) with `/dev`, `/proc`, `/sys`, `/run`, `/tmp`, and `/mnt/lfs` mount points, kernel device drivers reached through a unified `ioctl` pattern, an extended 52-call syscall ABI (`0..=51`), **ELF userland binaries executing from PSRAM** (relocated at load time to bypass LLVM's lack of PIC support for Xtensa and compacted at build time), a Wi-Fi and TCP/IP stack (`esp-wifi` + `smoltcp`), an **SSH-2.0 server**, a BLE advertiser, declarative Micro-Systemd service supervision (`/bin/init` + `/bin/systemctl` + `journalctl`/`coredumpctl`), interactive shells over the serial console, SSH, the on-board panel and Reticulum, and **pseudoterminals** with a kernel line discipline and full job control (`^C`, `^Z`, `SIGCONT`, `SIGWINCH`).

All runtime output and shells are in **English**, identifying the system as **EspressoOS** (SSH ident `SSH-2.0-EspressoOS_0.1`, BLE advertising name `EspressoOS`).

---

## Table of Contents

- [1. Hardware Target](#1-hardware-target)
- [2. Status — Running on Hardware](#2-status--running-on-hardware)
- [3. Architecture by Subsystem](#3-architecture-by-subsystem)
  - [3.1 Boot Sequence](#31-boot-sequence)
  - [3.2 Memory Architecture (Heap, PSRAM Exec Pool, Stacks & Protection)](#32-memory-architecture-heap-psram-exec-pool-stacks--protection)
  - [3.3 Scheduler, Processes & Signals](#33-scheduler-processes--signals)
  - [3.4 Syscall ABI (Full Table)](#34-syscall-abi-full-table)
  - [3.5 Virtual File System (VFS), /dev, /proc, /sys, Pipes & Sockets](#35-virtual-file-system-vfs-dev-proc-sys-pipes--sockets)
  - [3.6 Device Drivers & ioctl Bus Pattern](#36-device-drivers--ioctl-bus-pattern)
  - [3.7 Authentication System & passwd Command](#37-authentication-system--passwd-command)
  - [3.8 Userland, ELF Loader & /bin/sh Shell](#38-userland-elf-loader--binsh-shell)
  - [3.9 Terminal Stack: Pseudoterminals, Panel Console & Job Control](#39-terminal-stack-pseudoterminals-panel-console--job-control)
- [4. Build & Flash Guide](#4-build--flash-guide)
- [5. Complete Command Reference](#5-complete-command-reference)
- [6. The Shells — Prompts, Redirection, Pipes & Sessions](#6-the-shells--prompts-redirection-pipes--sessions)
- [7. Repository Structure](#7-repository-structure)
- [8. Memory Map & Partition Table](#8-memory-map--partition-table)
- [9. Known Issues & Technical Debt](#9-known-issues--technical-debt)
- [10. Changelog & Implementation History](#10-changelog--implementation-history)
- [License](#license)
- [Contact](#contact)
- [Support](#support)
---

## 1. Hardware Target

| Item | Value |
| :--- | :--- |
| Board | LilyGo T-Watch Ultra (ESP32-S3, 16 MB flash, 8 MB QUAD PSRAM) |
| CPU | Xtensa LX7 dual-core (ProCpu + AppCpu), max frequency `CpuClock::max()` |
| Flash | 16 MB external SPI NOR, DIO at 120 MHz for code and data, 80 MHz for commands |
| PSRAM | 8 MB **QUAD** (`quad-psram`) at 120 MHz — requires a release build (`--release`) |
| Console | Native USB Serial/JTAG (`303a:1001`), no UART bridge fitted |
| Display | CO5300 AMOLED 410x502, four-lane QSPI (SCLK 40, D0-D3 38/39/42/45, CS 41, RST 37, TE 6) |
| Display window | 320x400 at origin 45,45; controller RAM is 22 columns left of the glass |
| Touch | CST9220/CST9217 at I2C `0x1A`, interrupt GPIO 12, reset via XL9555 P08 |
| Power | AXP2101 at I2C `0x34` — ALDO1 SD, ALDO2 display, ALDO3 LoRa, BLDO1 GNSS, BLDO2 speaker, DLDO1 NFC |
| Expander | XL9555 at I2C `0x20` — P07 panel power, P06 haptics, P05 LoRa switch |
| Haptics | DRV2605 at I2C `0x5A` — ERM vibration motor, rail on XL9555 P06 |
| RTC | PCF85063A at I2C `0x51` — driven, lowest tier of the clock ladder |
| GNSS | u-blox MIA-M10Q on UART1, 38400 8N1, TX 43 / RX 44 / PPS 13, powered from BLDO1 at 3.3 V — driven |
| Bus | One I2C bus, SDA GPIO 3 / SCL GPIO 2, carrying all five of the above |
| Storage | microSD on a second SPI bus (SCK 35, MOSI 34, MISO 33, CS 21), shared with LoRa (CS 36) and NFC (CS 4) |
| Radio | 2.4 GHz Wi-Fi (STA mode) + Bluetooth Low Energy via `esp-wifi` |
| Toolchain | Espressif `esp` Rust toolchain (`xtensa-esp32s3-none-elf`), `esp-hal 0.23.1`, `espflash 3.3.0` |

Two board facts decide whether a build works at all, and both fail silently:

- **The PSRAM is QUAD, not octal.** `kernel/Cargo.toml` must select `quad-psram`; with `octal-psram` the initialisation does not find the part and the board fails before it can print anything.
- **The bootloader at `0x0` is not built by this tree.** A normal `cargo build` leaves it alone, which is what makes routine flashing safe. Restoring a full 16 MiB image from another project replaces it, and an ESP-IDF v5.3.1 bootloader will refuse an image with no app descriptor — the board then produces nothing at all. The combination that boots here is a v5.1 ESP-IDF bootloader at `0x0`, this project's `partitions.bin` at `0x8000`, and the kernel at `0x20000`.

> Note on serial port: the console is the ESP32-S3's native USB Serial/JTAG, and `kernel/Cargo.toml` selects `jtag-serial` in `esp-println`. There is no UART bridge on this board, so `uart` is not the path here — `esp-println` admits exactly one of `jtag-serial`, `uart` or `auto`, and this tree takes the first. Asserting DTR on the port resets the chip, which is why a raw `termios` open that leaves DTR alone does not.

---

## 2. Status — Running on Hardware

EspressoOS boots on a physical T-Watch Ultra, acquires an IP address over Wi-Fi, accepts SSH connections, runs an interactive shell on the serial console, over SSH and over Reticulum, mounts a FAT32 card, and **runs a terminal on its own glass, typed on a wireless keyboard**. It draws from a framebuffer through `embedded-graphics`, and the CPU sleeps when there is nothing to do.

### Verified on this board

Everything below was exercised on the watch itself, not carried over from the board this port came from.

- **Compilation & Linking**: clean `--release` build for `xtensa-esp32s3-none-elf`, and **738 host unit tests passing** across 29 harnesses (`python3 tools/tests/run_all.py`).
- **Boot**: kernel initialisation, 128 KB SRAM heap plus 6291456 bytes (6 MB) of QUAD PSRAM added, and the full VFS mounted — espfs on `/`, ramfs on `/tmp`, `/run` and `/mnt`, procfs, sysfs, devfs and littlefs on `/mnt/lfs`.
- **PSRAM Execution**: the instruction-bus window at `0x43800000` maps the reserved region and the boot selftest reports `code EXECUTED from PSRAM returned 42`; userland ELFs then load and run from that pool.
- **Userland**: **228 ELF binaries** installed into espfs on first boot and executed from PSRAM, with `argv` support and load-time relocation.
- **Shells**: an interactive userland shell on the serial console and over SSH. Verified: `uname -a` reports `EspressoOS esp32s3 0.2.0-dev`, `ls /` lists the twelve root directories, and command output round-trips.
- **Wi-Fi + TCP/IP**: `wifi scan` returns visible access points, `wifi connect` associates and DHCP assigns an address, and `netstat -l` then shows listeners.
- **SSH-2.0 Server**: `SSH-2.0-EspressoOS_0.1` with curve25519-sha256, ssh-ed25519 and chacha20-poly1305@openssh.com. The Ed25519 host key is generated from the hardware TRNG on first boot and persisted to NVS. Public-key login from a host is verified against `/etc/authorized_keys`.
- **Clock, four ranked sources**: GPS fix, SNTP, the receiver's clock without a fix, and the PCF85063A. `date` is correct and `/proc/net/rns` reports `clock_source` and `clock_rank`. Measured with the Wi-Fi credentials removed: the RTC seeded the clock at 2.8 s with no network and no sky view, GPS took it at rank 4 by 12 s and held it, and SNTP never ran because there was no link.
- **Reticulum**: this node announces (167-byte announce), receives announces from other nodes, learns live paths, and fails closed by design (`allow_mode: closed`, no entries) until a peer is explicitly added. The operator's Sideband identity is on the watch's allow list (`allow_mode: list`, one entry) and telemetry renders in Sideband, including the GPS-derived LOCATION.
- **`rnsh`**: a full remote session over Reticulum, including command execution and exit status, verified end to end with the board's own counters (`link_requests_rx`, `rnsh_versions`, `rnsh_commands`, `rnsh_exits`).
- **microSD**: the card mounts read-write at `/mnt/sd` and a file written to it reads back byte-identical. The card's supply comes from the PMU and its bus is shared with two other parts, both of which must be deselected first. Its layout separates media from saves: `media/gb/{retail,homebrew,diagnostic}` holds Game Boy ROMs, `media/gbc/{retail,homebrew,diagnostic}` holds Game Boy Color ROMs, and `saves/gb` and `saves/gbc` hold the matching battery saves, RTC sidecars and savestates. The card now carries 601 GB ROMs and 550 GBC ROMs (549 retail and 1 homebrew) in that tree.
- **Power management**: `/dev`-reachable driver for the AXP2101, which reads the chip id, dumps every rail's enable bit and voltage code, and moves a rail by read-modify-write with the result read back.
- **Expander**: driver for the XL9555, which reads and writes the direction and latch registers for the port that switches panel power.
- **Panel console**: seat0 draws Lumen text into the 320x400 framebuffer at one dot per pixel, 45x40, and presents once per redraw. Typed on a BLE keyboard (Rii K06) end to end. The watch pairs with it as soon as the link is up (LE legacy pairing, Just Works), bonds, and only then discovers the HID service and subscribes to every CCCD; after a reset it recognises the keyboard by its stored address and encrypts with the stored key. Measured 2026-12-13 with Wi-Fi up: first key 4.8 s after boot, Wi-Fi associated at 7.3 s, typing uninterrupted through association, and a keyboard switched off and on is back in about 10 s without re-pairing.
- **Display**: the CO5300 AMOLED is driven over **SPI3** — opcode `0x32` and address `0x002C00` single-lane, then a four-lane pixel payload — from a 320x400 RGB565 framebuffer that lives in PSRAM. The payload now goes out at 80 MHz by **DMA** in 32 KB chunks staged through internal DRAM with 32-bit word copies (a direct DMA from PSRAM hangs on this board), so a full 250 KiB frame presents in **18 ms** (~55 fps), down from 32–33 ms at 40 MHz with byte-copied 16 KB chunks, 43–44 ms through the old 64-byte FIFO loop, and seconds for the bit-banged bring-up that came before it; PSRAM runs at 80 MHz. The same six bands, drawn from the framebuffer, appear in the correct order and position. The panel is written on demand and never on a timer, except that the emulator's frame sender holds each submitted frame until the panel's tearing-effect (TE) output on GPIO 6 reaches a safe start phase for that frame: `drivers::co5300::init_te_sync` measures the TE period and pulse on that line (on this board 16638 us, 60 Hz, with a 451 us high pulse), and `frame_sender` polls the pin directly and starts the write either in the window after the rising edge or just after the beam has passed the image's last row, so the whole new frame lands ahead of the beam instead of tearing old rows above new ones; a wait that times out is counted in `te_timeouts` and the write proceeds. At bring-up the whole 410x502 glass is cleared to black once (`co5300::clear_panel`), and then `drivers::margins::paint` draws the three groups of rounded button outlines into the margins the framebuffer never writes, following TinyDesk's geometry: five violet (`0x58CB`) 2-pixel outlines with a 10-pixel corner radius down each side column and three across the bottom strip, filled with dark grey (`0x10A2`), rounded where a button faces the console and capped at the ends of each group. The three bottom-strip buttons are labelled "Next", "Enter" and "Quit" in Lumen at 2x scale, bright green (`0x07E0`), centred in their faces (raised a quarter of the label height), the left column's five buttons are labelled "OPT" on the top button, "APPS" on the second in the main UI (the emulator uses the second for `LOAD`/`SAVE`), and "ABCD" on the three below it, at 2x in the same green, rotated 90 degrees clockwise to read top to bottom, and the right column carries the arrow keys upright at 2x in the same green from top to bottom — the topmost button is an unlabelled green (`0x07E0`) Hold key, then left, right, up and down — drawn from a custom arrow table (`font_symbol`) because Lumen's own arrows collapse at this cell size. Touch hit-testing uses the same slot geometry: Next sends Tab, Enter sends Enter, Quit sends Ctrl+C, and the four right-column arrows send their cursor escape sequences to the panel console, with one haptic tap per accepted press; OPT and the ABCD buttons do nothing. A program that owns the glass with graphics can set its own margin layout through `GLASS_SET_LAYOUT` on `/dev/glass`: for each of the thirteen slots (left column 0-4, right column 5-9, bottom strip 10-12, top to bottom and left to right) a Linux key code, a shown flag, an arrow or accent flag and a label of up to eight characters, which the kernel draws in the same style (left-column labels clockwise, right-column labels counter-clockwise, bottom labels upright) and repaints whenever the glass changes hands; a press on a shown slot sends its key code on `/dev/input/event0` with one haptic tap, and hidden slots are black and inert. The Launcher and `files` set the same layout: the left column unchanged, the right column's left and right arrows becoming counter-clockwise `PgUp` and `PgDn` (up/down arrows unchanged) and the bottom strip's `Next` becoming `Up`, with `Enter` and `Quit` unchanged; the Hold button is a plain key in an owner's layout rather than the kernel's label-clearing hold. The topmost right-column button is a Hold key in both the main UI and the emulator: its unlabelled face uses the label green (`0x07E0`), a fresh press fires a haptic tap, and while it is held down the labels on the other buttons in both side columns clear and return on release; it sends no console key. While `gbc` owns the glass its own layout hides the lower two slots of both side columns and the whole bottom strip under its drawn control cluster, labels the visible right slots as the green Hold key, `SEL` and `STRT` and the left as `OPT`, `LOAD` and the volume button; holding Hold clears the other labels and shows `SAVE`, and the volume label starts at `MUTE` each run and cycles `MUTE -> 25% -> 50% -> 75% -> 100% -> MUTE` on each tap, with the audio driver applying a click-free ramped linear gain from that state (0, 25, 50, 75, or 100 percent) set through `SND_IOC_SET_VOLUME` and `snd_volume_step`/`snd_gain_q8` in `/dev/snd0` reporting it. gbc reads these buttons from the raw touch points and gives their haptic taps itself, so Hold and LOAD can be pressed together; a layout change from the same owner repaints only the slots that changed, so the cluster is left alone, and gbc exiting repaints the next owner's margins. The top status strip above the framebuffer is white on black in Lumen: `DD-MM` at 1x left of the `HH:MM` clock at 2x, which is centred at x=200, and `100%` at 1x to its right, all on the same baseline; the clock and date are displayed in the zone named by `/etc/timezone` (`America/Phoenix` by default on this board), and `/proc/statusbar` reports the fields, timezone, UTC offset, bounds, pushes and failures.
- **Touch**: the CST9220/CST9217 controller at I2C `0x1A` is brought up as `/dev/touch0` on the shared 400 kHz I2C bus. Its reset line (XL9555 P08) is pulsed at boot; the driver identifies the part (`CST0x9220`, 410x502, fw `0x01000003`), reads the 15-byte report block at `0xD000` (acknowledging each with `0xD000 = 0xAB`), decodes point 0 from bytes 1..3 (`x = (b1 << 4) | (b3 >> 4)`, `y = (b2 << 4) | (b3 & 0x0F)`) and a second point from bytes 8..10 gated on two fingers, byte 7 not 0xFF and byte 12 = 0xAB, and infers a release when contact reports stop for 100 ms. GPIO 12 (the controller's INT line, open-drain with the pad's pull-up) is armed as a falling-edge interrupt that wakes the touch task through `EVENT_TOUCH`; while a finger is down the task also polls the controller every 20 ms so the all-0xFF idle block on lift is read immediately, at rest it reads the bus only when INT is asserted, and a 100 ms timeout remains the release fallback. esp-hal 0.23.1 is vendored at `vendor/esp-hal` (selected through `[patch.crates-io]`) with the blocking I2C RX/TX FIFO waits bounded at 10 ms, because an unanswered read otherwise spins forever with interrupts masked and the RTC watchdog resets the board. The current points are exposed through `TOUCH_IOC_POINTS` (0x4904), which returns a count and both coordinates; accepted margin-button presses are dispatched immediately to the panel console and haptic driver, `touchpad status` reports `touch_irqs` beside `touch_reads`, and a tap tracker accepts only the initial down of a gesture, so holding does not repeat and sliding onto another button does not press it. A run over the serial console captured press/release pairs at (53,56), (355,43), (378,424), (45,446), (199,247) and a drag (268,373) to (310,383) with presses and releases counting 1..6. The `touchpad` command (`touchpad status|clear|last`) reads the driver state, clears counters, or decodes the last point. The glass owner's input now comes from `/dev/input/event0`, in Linux's 16-byte `struct input_event` format with Linux key codes (API-028): a press on a shown margin slot arrives as `EV_KEY` value 1 then 0 with the slot's code, a touch inside the framebuffer as single-touch `ABS_X`/`ABS_Y` and `BTN_TOUCH` 1, moves as further `ABS_X`/`ABS_Y`, and the lift as `BTN_TOUCH` 0, each group ending in `SYN_REPORT`, in framebuffer coordinates. There is one 64-event queue, readable only by the process that owns the glass with graphics, emptied whenever the glass changes hands; an overflow empties it and queues `SYN_DROPPED`. `read` never blocks (it returns no data when the queue is empty or the caller is not the owner), and `INPUT_IOC_WAIT` (0x4501, argument a timeout in milliseconds) sleeps until an event is queued or the timeout passes and returns the queued count, standing in for `poll`.

> **Verified on hardware (serial console):**
> ```text
> esp32s3:~$ uname -a
> EspressoOS esp32s3 0.2.0-dev #1 PREEMPT Xtensa-LX7-240MHz xtensa-esp32s3
> esp32s3:~$ echo WATCH-OK
> WATCH-OK
> esp32s3:~$ ls /
> bin/  etc/  home/  root/  sbin/  var/  dev/  tmp/  run/  proc/  sys/  mnt/
> ```

### Known limits on this board

These are honest gaps, not feature gates. Each was observed here.

- **The machine sleeps now, and the scheduler preempts.** Measured on 2026-12-13: the systimer services 1707 interrupts in 17071 ms (100.0 Hz), a non-yielding userland loop runs while the console still answers, and an idle console sits in the idle task for **99.9% of ticks** at about **545 context switches per second**, down from 33,400. That last figure holds after `wifi scan` and after backgrounded jobs, which used to prevent idling entirely.
- **A keystroke redraws in 2–3 ms.** Only the text rows that changed are composed into the framebuffer and pushed as one windowed band; a full repaint happens on first paint or when another client writes `/dev/fb0` (framebuffer generation guard). Measured between the old full-frame path (78–123 ms) and the incremental path (2–3 ms per keystroke; the full-frame path is still ~80 ms when the shadow is invalid).
- **The GNSS receiver is driven; its antenna is the limit.** `drivers::gnss` reads the MIA-M10Q on UART1 and needs BLDO1 raised to 3.3 V, which is what makes it speak at all; indoors it tracks satellites with no fix and still reports UTC, which is enough to set the clock. An indoor bench reads `gnss_sats: 0` and `gnss_fix: no` for minutes at a time, and the ladder holds the clock through that. `drivers::gps`, the older I2C-at-`0x10` reader, is retired and keeps only the shared NMEA parser; it no longer prints a block in `/proc/net/rns`. The receiver's GGA, RMC and GSV state feeds Sideband's `LOCATION` telemetry sensor (latitude, longitude, altitude, speed, course true, and an accuracy derived from HDOP times 5 m), written only while a fix is held; `/proc/net/rns` reports `gnss_sats_view`, `gnss_lat`, `gnss_lon`, `gnss_alt_m` and `gnss_hdop` beside the satellites used.
- **The RTC at `0x51` is driven, and is the least accurate source on purpose.** `drivers::pcf85063a` reads the PCF85063A at boot and seeds the clock from it, so a watch on a table has the right date with no Wi-Fi and no sky view. It is the bottom tier of the ladder and every other source displaces it. The chip held 2026-12-14 06:09:58 UTC against an SNTP value of 06:12:03, 125 s behind, which is what a watch crystal looks like after weeks unset; the driver writes the clock back once a minute so the error does not return on the next boot.
- **The panel's reset line settles slowly.** GPIO 37 is the CO5300's RST and has an RC load: measured on this board, its pad takes about 90 to 130 consecutive reads to follow a change in the output latch, while the panel's other driven pins follow immediately. `gpio::read` waits a bounded time for a driven pad to match its latch before reporting, and still returns the real pad state if it never does, so a genuinely stuck pad remains visible. A tight drive-then-read self-test must allow for that settling rather than conclude the pin is stuck.
- **`ble status` reports the link.** It prints the link state and handle, the peer, whether the link is encrypted, whether ATT has subscribed and how many CCCDs, the key counters, the remembered keyboard and the watch counters; `peer`, `security` and the CCCD count are shown only while a link exists, because each of them lingers from the previous one. A connected keyboard now reads as `state: connected`, where this line used to say `state: inactive`. The rest of the BLE counters, including the ATT, HID and panel ones, are returned to the caller through `ble att`, `ble hci`, `ble panel` and `ble seen`: those ioctls copy their text into a caller-supplied `BleTextReq { buf, len }` user buffer and return the full text length, so the counters are readable over SSH and the panel as well as the serial console; a zero argument keeps the older console-print behavior.
- **One bonded keyboard, LE legacy pairing only.** `drivers::smp` pairs with Just Works and stores one bond (settings tag 2). A device that insists on LE Secure Connections is refused and carries on unencrypted; pairing the keyboard with another host invalidates the stored key, which is then dropped, and the keyboard needs its pairing button pressed once. `ble forget` drops the bond and the remembered keyboard address from the console and disconnects, so the watch returns to the state it was in before it ever paired; the name watch is left running, and a keyboard put back into pairing mode is found by name.
- **Battery-backed cartridge saves.** `gbc` reads a cartridge's battery save from `/mnt/sd/saves/gb/<rom stem>.sav` for a ROM under `/mnt/sd/media/gb/` and `/mnt/sd/saves/gbc/<rom stem>.sav` for a ROM under `/mnt/sd/media/gbc/` (a ROM outside those trees follows the cartridge header's DMG or CGB mode) after `reset(true)` (which fills SRAM with 0xFF) when the ROM header declares a battery, and writes it back on clean exit only if the game wrote SRAM during the session, through a `.tmp` file renamed over the save. FAT32 `rename` refuses an existing target, so the save path drops the old `.sav` and retries the rename when needed; without that the first save succeeded and every later one silently left the stale file. The `vendor/gnuboy` core exposes `has_battery()`, `sram_mut()` (direct load target, dirty flag cleared) and `clear_sram_dirty()`, and `tools/tests/gnuboy_host` has a `battery_sram` case.
- **MBC3 real-time clock saves.** For cartridges whose header declares an MBC3 RTC (`0x0F`/`0x10`), `gbc` keeps the same 9-bit day counter, hours, minutes, seconds, halt flag and carry bit the Game Boy hardware uses, with the MBC3 latch and register-0x08..0x0C semantics corrected in `vendor/gnuboy/src/hw.rs` (the day counter wraps at 512 days, not 365). The cartridge clock is steered from the watch's wall clock: a new cartridge is seeded with the watch's local date and time (`gettimeofday` plus `/proc/statusbar`'s UTC offset), a game write to the RTC registers becomes the new anchor, and otherwise the live state follows elapsed wall seconds so it runs at the real rate. On a clean exit `gbc` writes a 16-byte `ERTC` sidecar next to the SRAM save (`saves/gb` or `saves/gbc` matching the ROM's media tree, `<rom stem>.rtc`: magic, version, registers and the UTC timestamp of the save); the next run advances the clock by the watch seconds elapsed while it was off, so the cartridge keeps ticking across sessions. The core exposes `has_rtc()`, `rtc_state()`, `set_rtc_state()`, `rtc_dirty()` and `clear_rtc_dirty()`, `RtcState::advance()` handles halt and 512-day carry, and `tools/tests/gnuboy_host` has an `rtc` case. The core itself counts the clock from emulated cycles, not frames.
- **One-slot emulator savestates.** The emulator's left-margin second button is the state control: labelled `LOAD` normally and `SAVE` while the Hold button is down, a tap loads the savestate, or saves it while Hold is down; `gbc` reads the button from the touch points itself and acts between frames. Save serializes the live cartridge mapper banking, CPU registers, HRAM/IO registers, WRAM, VRAM and cartridge SRAM, PPU/OAM/palette state, APU channels and the MBC3 RTC into `<rom stem>.state` in the same `saves/gb` or `saves/gbc` directory through the same `.tmp` + rename path; the ROM itself is not stored and load rejects a snapshot whose ROM length or header name differs. `vendor/gnuboy/src/state.rs` exposes `save_state()` and `load_state()`, rebuilds the memory map and resets the cached palette on load, and the host `savestate` case checks snapshot/run/restore equality, game continuation after load and rejection of truncated, mis-magiced and foreign-cartridge states. The APU rewrite bumped the snapshot format to version 2, and a version-1 snapshot still loads by rebuilding the channel timing state from the I/O registers while keeping its phases and LFSR state. Loading re-anchors the cartridge RTC to the loaded time; the kernel keeps the action queued until the emulator polls it.
- **Pusher A closes the emulator.** The top-left physical button is the AXP2101 power key, not a GPIO: its falling-edge PEK interrupt is enabled at boot (`REG_IRQ1_EN` 0x41, latch `REG_IRQ1_STATE` 0x49) and polled from the heartbeat's 50 ms loop before the GPIO0 handler's early returns. When a program owns the glass with a margin layout, a short press sends it `KEY_POWER` on `/dev/input/event0`; `gbc` reads it once per frame and saves, stops audio and exits cleanly, and Files and the picker quit. Otherwise it sends nothing. A long press is hardware power-off in the PMU and cannot be intercepted. The bottom-left button on GPIO0 (Pusher B) only reports through `/dev/btn0`. A signal-terminated program is now reaped through the same `release_resources` path as any other exit, so the glass, the `WLAN_PARK` request, audio ownership and the margins are given back even when `gbc` never runs its own cleanup.
- **A dropped keyboard waits for the paced scan.** With Wi-Fi up the watch scans 300 ms in every 5 s (about 6% radio duty, slightly under the previous 1 s in every 16 s), because scanning costs Wi-Fi airtime; a keyboard advertising every 100 ms is caught inside one window, so a reconnect takes up to about 5 s instead of 16 s.
- **Fixed: a Wi-Fi init failure no longer kills the keyboard.** `net_task` is also the only task that polls the BLE host stack, and it used to return after setting `WifiStatus::Failed`, so a failed `controller.start()` left the boot-window link connected but unserviced and stopped the paced scan. Each Wi-Fi init failure in `drivers::wifi` now logs the cause (including the `WifiError`) and enters a BLE-only service loop (`poll_advertise()` plus `ble_hci::poll()`), keeping `wifi status` at `Failed` while the keyboard keeps working; verified on 2026-12-17 with the K06 bonded and subscribed in 1937 ms and the `net` task still polling BLE.
- **Fixed: audio no longer exhausts internal SRAM for Wi-Fi.** `controller.start()` was failing with `WifiError::InternalError(EspErrNoMem)` because `drivers::audio` allocated both the 32 KB ring and the 16 KB circular DMA buffer from the 128 KB internal-SRAM kernel heap, leaving too little for `esp_wifi_start`. The ring is only touched by CPU copies and never by the I2S DMA, so it now comes from the PSRAM heap (`alloc_psram`) while the circular DMA buffer stays in internal SRAM; on 2026-12-17 the watch associated to `yogurt`, acquired `10.10.0.18`, kept the BLE keyboard connected, and a 600-frame `gbc /mnt/sd/zelda_dx.gbc` run reported 592 submitted and shown, 0 failed, 0 dropped, with the operator reporting the audio sounded perfect.
- **The scheduler skips a tick that lands on an esp-wifi heap stack.** Esp-wifi runs parts of its own code on stacks this scheduler does not own. `__level_1_interrupt` now records the interrupted stack pointer before dispatching, and `tick` checks whether it lies inside any task stack; if it does not, the tick is counted in `sched_foreign_ticks` (in `/proc/stat` and `/proc/interrupts`) and the whole scheduler body is skipped, so nothing allocates on that stack and no reschedule is requested that `preempt_switch` would have to refuse. Sleepers use absolute tick deadlines, so the next tick on an owned stack catches up. On the watch after the change `sched_foreign_ticks` climbed from 124 to 403 over several minutes including a `wifi scan`, while `sched_deferred` stayed flat at its 8 boot-time deferrals and `sched_repaired` stayed 0. Before the change, measured over nine boots on 2026-12-13, `sched_deferred` ran zero to five per boot with every logged PC decoding into esp-wifi or the ESP-IDF blob; the `preempt_switch` foreign-stack guard remains as a backstop.
- **Fixed: the intermittent crash or hang about four seconds into boot.** It had three causes. First, the exception entry left PS.INTLEVEL at 1 for `__level_1_interrupt`, which let esp-wifi's level-2 timeslice timer and level-3 Software1 yield handler nest inside a kernel level-1 handler and switch esp-wifi's context while the kernel handler's windows were live on the interrupted stack. That produced intermittent faults in the BLE blob during bring-up: two in 20 hard-reset boots before masking (`LoadProhibited` in `r_lld_scan_frm_eof_isr_eco`, `IllegalInstruction` at `retw.n` in `semphr_take`). Masking inside the handler closed the body but not the assembly's pre-entry window, leaving one fault in 60 boots. The kernel now vendors `xtensa-lx-rt` 0.18.0 at `vendor/xtensa-lx-rt` (selected through `[patch.crates-io]`) with `.Level1Interrupt` entering at `PS.INTLEVEL` 15. Second, a new task's first frame lacked `PS.EXCM`, so esp-wifi's interrupts could nest inside the restore path and start the task at a BLE address; `init_task_stack` now sets it. Third, the ELF loader wrote the data cache back to PSRAM with interrupts enabled on every program launch, and the ESP32-S3 can return wrong data for a line touched during a write-back, so an interrupt could reload a corrupted frame from a PSRAM stack; `sync_caches` now masks interrupts for the flush, about 2 ms per launch, counted in `/proc/stat` as `cache_syncs` and `cache_sync_max_us`. With only the first two fixed, 7 of 300 hard-reset boots failed; with all three, none of 300 did. A further 300 boots after the espfs fix below, with startup launching everything, were also clean. `tools/boot_soak.py` repeats the measurement.
- **Fixed: listing a large FAT32 directory no longer stalls the board.** Directory reads in `kernel/src/fs/fat32.rs` walked the directory's cluster chain from its first cluster for every 32-byte entry and re-read the containing 512-byte sector for each of the sixteen entries it holds, so a 600-entry directory cost quadratic chain reads and sixteen times too many card reads while holding the interrupt-masking filesystem lock; `ls /mnt/sd/media/gb/retail` over SSH failed and wedged the board. A `DirScan` now keeps the chain cursor and the last sector across entries, used by `readdir`, name lookup, free-slot scanning and short-name collision checks; on the watch, listing the 601-file `media/gb/retail` plus `saves/gb` over SSH completed in 0.79 s and a game at the end of the folder (Zool) loaded normally.
- **Fixed: files written after an espfs compaction could be lost.** Compaction erased only as much flash as it copied, and nothing erased the rest before later writes reached the old data there, so new records were corrupted and dropped at the next boot. Espfs now checks and erases ahead of every write, and repairs a log that ends in a damaged record, including one cut short by a reset, by compacting it at mount (about 10 s, once).
- **The top status strip shows date, time and battery.** Panel rows 1..43 above the framebuffer carry a white-on-black strip in Lumen: `DD-MM` at 1x left, `HH:MM` at 2x centred, and `100%` at 1x right, baseline-aligned. It is painted at boot by `drivers::status_strip::paint`, updated by a 1 Hz `statusbar` task only when the displayed minute, timezone or clock-set state changes, and exposed at `/proc/statusbar` for its text, timezone, UTC offset, bounds, pushes and failures; the wall clock stays UTC and the strip applies the configured `/etc/timezone` offset (`America/Phoenix` seeded by default, changeable with `timedatectl set-timezone`).

### The panel console

Seat0 renders into the 320x400 framebuffer in Lumen at one font dot per pixel — **45 columns by 40 rows** — and presents once per redraw. It was redirected there from `st7789`, the other board's panel, in a change that needed three call sites. The screen model is the `vt100` crate (a locally patched copy in `vendor/vt100` that also tracks SGR blink): a real terminal parser with cursor addressing, erase display/line, scroll regions, alternate screen, SGR foreground and background colours (mapped to RGB565), bold, dim, italic, underline, inverse and blink, plus wide-character cells, rather than the previous fixed line ring, so full-screen terminal programs render on the glass as they do on any other terminal. The console is top-justified: the active prompt line sits directly beneath the last committed line while the screen is short, and once the grid fills it scrolls with the active line pinned to the bottom. The panel session reports its real geometry through `TC_WINSIZE` (45x40). Typing works over a paired BLE keyboard, with keys arriving within a second of the link coming up; the first measurement, before pairing existed, carried 37 ATT notifications to 19 keys on the panel with none dropped, but only after the keyboard's own 45 s fallback timer had expired.

### Untested here

The host test suite is green and the kernel builds clean, but several subsystems verified on the previous board have not been re-verified on this one: coredumps, `passwd` and the PBKDF2 path, `chroot`, `flock`, OTA slot switching, a full interactive `rnsh` session on a pseudoterminal, and job control over a pty. They build and are not knowingly broken; they are simply unproven on this glass and this chip. `rnsh` itself is verified for single commands — `rnsh <dest> -- uname -a` returns the board's own banner and exits zero. The Reticulum allow list is exercised on this board: an unknown peer is refused with its hash in `allow_last_refused`, and `rns allow` / `rns disallow` switch between `closed` and `list` with the permitted identity receiving telemetry in Sideband.

## 3. Architecture by Subsystem

Module tree declared in `kernel/src/main.rs`: `arch`, `coredump`, `drivers`, `fs`, `klog`, `mm`, `ota`, `prelude`, `scheduler`, `session`, `shell`, `syscall`, `vfs`, `wifi_credentials`.

### 3.1 Boot Sequence

Entry point located in `kernel/src/main.rs` (`#[esp_hal::main] fn main() -> !`):

1. **HAL Init**: `esp_hal::init` at max clock frequency (`CpuClock::max()`) with `quad-psram` selected, which is the mode this board's PSRAM is wired for; the octal feature does not find the part here. Flash and PSRAM then run at 120 MHz with a read delay measured on every boot, or at 80 MHz if the measurement has no clear answer; `mm::mspi::check_at_boot` reads both back through the caches before the heap is given any PSRAM.
2. **PSRAM Carve-up**: 2 MB reserved at the PSRAM base for the userland executable slot pool (`psram_exec::set_data_base`). Remaining ~6 MB added to kernel heap (`mm::heap::add_psram`).
3. **PSRAM-Exec Verification**: Instruction mapping (`map_instruction`) and `selftest()` execution, copying a `movi a2, 42 / ret` template into a slot, syncing caches, and asserting return value 42.
4. **Core Driver Init**: Power management (`power`), UART (`uart`), interrupts (`arch::xtensa::interrupts::init`).
5. **VFS Mounts**:
   - Mount `/dev` (devfs).
   - Mount root `/` from NOR flash (`EspFs::mount()`). Falls back to `ramfs` if EspFs is unformatted or corrupt.
   - Mount `/tmp` (ramfs, `0o1777`), `/run` (ramfs), `/proc` (procfs), `/sys` (sysfs), `/mnt` (ramfs), and `/mnt/lfs` (`LittleFs` on NOR flash).
6. **PID 0 File Descriptor Table**: Seed `/dev/console` for standard streams (fd 0, 1, 2).
7. **Userland Deployment**: `install_userland()` inspects all 228 compacted embedded binaries, deploys or updates `/bin/*` on EspFs, and creates canonical `/bin` symlinks (`[`, `gunzip`, `zcat`, `lastb`, `egrep`, `fgrep`).
8. **System Files & CoreDump Setup**: `coredump::init()` scans `0x00FF_0000` for persisted `ECDP` fault records, and `init_etc_files()` seeds `/etc/rc`, canonical LFS 13.1 configuration files (`/etc/nsswitch.conf`, `/etc/locale.conf`, `/etc/inputrc`, `/etc/services.conf`, `/etc/adjtime`, `/etc/timezone`, `/etc/protocols`, `/etc/services`, `/etc/tmpfiles.d/tmp.conf`), declarative `.service` units under `/etc/services.d/`, and FHS symlinks (`/var/run -> /run`, `/var/lock -> /run/lock`, `/etc/mtab -> /proc/self/mounts`). If `/etc/passwd` exists, the kernel logs a warning noting custom SSH credentials are active.
9. **I2C and SPI Init**: Initialize `I2C0` and `SPI2`.
10. **Scheduler & Supervisor Bring-up**: Task creation:
    - `idle` (TID 0): System idle task.
    - `init-sup`: Supervisor task spawning `/bin/init` (which runs `/bin/sh`).
    - `heartbeat`: Feeds the RTC watchdog and runs housekeeping every 500 ms; the RGB status LED is not fitted on this board.
    - `gnss`: Drains the MIA-M10Q receiver on UART1 every 33 ms.
    - `touch`: Wakes on the GPIO 12 falling-edge interrupt (with 20/50 ms poll fallback), reads the CST9220 on the 400 kHz I2C bus when INT is asserted, dispatches accepted margin-button presses to the panel console and haptic driver, and times releases.
    - `statusbar`: Repaints the top status strip once a minute (or on clock-set change) at 1 Hz checks.
    - `net`: Network management task (`smoltcp` & Wi-Fi) with 24 KB stack.
11. **SYSTIMER & Scheduler Launch**: SYSTIMER started at 100 Hz, transferring execution to `scheduler::run()`.

---

### 3.2 Memory Architecture (Heap, PSRAM Exec Pool, Stacks & Protection)

Memory layout defined in `kernel/src/prelude.rs` (`layout`).

- **Kernel Heap** (`kernel/src/mm/heap.rs`): Uses `esp_alloc::HEAP` combining 128 KB internal SRAM and ~6 MB external PSRAM. Heap stats are exposed via `/bin/free` and `/proc/meminfo`. Opted-in userland processes can also allocate from a separate 100 KB internal-SRAM pool (`kernel/src/mm/sram_pool.rs`, 52 KB in `.dram2_uninit` and 48 KB in `.bss`) through the internal-placement form of the `Heap` syscall, falling back to PSRAM when it does not fit; the pool resets when its last process exits. The same `.dram2_uninit` section holds one 16 KB internal-SRAM task-stack slot.
- **PSRAM Executable Slot Pool** (`kernel/src/mm/psram_exec.rs`): Reserved 2 MB region split into two independently sized regions:
  - 1.5 MB text region (32 x 48 KB, mapped on the instruction bus at `0x43800000`; `0x42800000` collides with the data cache's own PSRAM entries).
  - 512 KB data region (32 x 16 KB), directly above the text region in physical PSRAM.
  - Assigned as 32 independent slots of 48 KB ITEXT + 16 KB UDATA each, sized by what the binaries need (`gbc` is text-heavy, `sh`/`gzip` are data-heavy). Managed via lock-free atomic bitmasks (`AtomicU32`).
  - Code is written through data alias and executed through instruction bus alias, maintaining cache coherence via `Cache_WriteBack_All` and `Cache_Invalidate_ICache_All`.
- **Memory Model & Architecture (NOMMU)**:
  - Operates on a single flat physical address space without MMU virtual paging.
  - Task stacks are dynamically allocated from the kernel heap and monitored for stack overflow via the hardware `ASSIST_DEBUG` peripheral (`core_0_sp_min` and `core_0_sp_max` registers); the `gbc` task may take a 16 KB internal-SRAM stack slot (`mm::sram_pool`) instead of the heap, falling back to PSRAM if the slot is busy.
  - Task stacks are painted with `0xDEADBEEF` at creation; `stack_high_water()` monitors peak stack usage, requiring at least a 25% free margin.
  - **PSRAM-Exec Slot Isolation**: 32 independent slots of 48 KB text + 16 KB data in PSRAM enforce execution boundaries for userland ELF binaries.
  - **Syscall Pointer Validation**: The `validate_user(ptr, len)` routine validates every pointer crossing the syscall boundary, guaranteeing user processes can only read and write within their designated stack range or their process PSRAM data slot.
- **Hardware PMS (Experimental)** (`kernel/src/mm/mpu.rs`):
  - Optional feature gated under `--features pms` for experimenting with Permission Management System / World Controller privilege separation.
- **Stack Configurations**:
  - General task stack size: 16 KB.
  - Network task (`net`) stack size: 24 KB.

---

### 3.3 Scheduler, Processes & Signals

- **Multitasking Scheduler** (`kernel/src/scheduler/mod.rs`):
  - Strategy: Priority-aware selection where the ready task with the highest priority is dispatched first, with Round-Robin fairness among tasks of identical priority.
  - Core Execution Model:
    - **Default (Single-Core ProCpu)**: The scheduler binds tasks to `Core 0` (ProCpu), ensuring deterministic, jitter-free timing for `esp-wifi` MAC/PHY interrupts and avoiding spinlock contention on memory-mapped peripheral registers.
    - **Dual-Core SMP (`smp`, on by default)**: Boots both ProCpu and AppCpu with per-core idle loops. Every task runs on ProCpu except one that asks for an internal-RAM stack, currently `gbc`, which is pinned to AppCpu. Each core holds the other in internal RAM while it uses flash or flushes the caches.
  - Preemption: SYSTIMER generates 100 Hz ticks (10 ms). Quantum is set to 5 ticks (50 ms).
  - Context Switch (Model B): ISR frame dispatcher modifies the saved register frame (`save_frame`) in-place, swapping current and next task frame pointers.
- **Process Management** (`kernel/src/scheduler/process.rs`):
  - `Process` structure holds `pid`, `parent_pid`, `pgid`, `session_id`, `uid`, `gid`, `umask` (default `0o022`), `nice` (`-20..=19`, default `0` mapped to scheduler priority `20`), `main_task`, state, working directory `cwd`, chroot root `root_dir`, file descriptor table (`FdTable`), signal handlers, and assigned PSRAM slot.
  - Reaping releases file descriptors, advisory `flock` entries, and returns the PSRAM slot to the pool. Orphaned processes are swept by `reap_orphans()`, and PID 1's supervisor loop drains zombies adopted by PID 1 without blocking in `wait`, so an adopted child exiting cannot be mistaken for `/bin/init` exiting.
- **Signal Handling & TTY Job Control**:
  - Internal signal support for `SIGINT` (2), `SIGKILL` (9), `SIGTERM` (15), `SIGCONT` (18), and `SIGTSTP` (20), including negative-PID process group delivery (`kill(-pgid, sig)`) and foreground TTY group routing via `tcsetpgrp`.
  - User/kernel guard: Pending signals are dispatched in `check_signals` before returning to user mode, protecting kernel routines from corruption.

---

### 3.4 Syscall ABI (Full Table)

The system call ABI spans 52 syscalls (`0..=51` in `kernel/src/syscall/table.rs`, preserving backward compatibility across `0..=47`: `Sleep (50)` and `Heap (51)` were appended rather than inserted, so every binary built against an earlier table still calls the right number). Userland invokes the trap through a 6-register `#[unsafe(naked)] extern "C"` Windowed-ABI trampoline (`sys5`: `entry a1, 32; syscall; retw.n`), passing the syscall number in `a2`, up to five register arguments in `a3..a7` (with zero stack-passed arguments to prevent `a7` frame-pointer clobbers under `-C force-frame-pointers`), and returning the result in `a2`.

| Number | Syscall | Description |
| :--- | :--- | :--- |
| 0 | `Read` | Read from file descriptor |
| 1 | `Write` | Write to file descriptor |
| 2 | `Open` | Open or create file |
| 3 | `Close` | Close file descriptor |
| 4 | `Ioctl` | Device input/output control (`/dev/*`) |
| 5 | `Exit` | Terminate current process |
| 6 | `Spawn` | Start a program in a slot with argv and envp, `execve`-style; a `#!` file runs by its interpreter |
| 7 | `Wait` | Wait for child process termination |
| 8 | `Seek` | Reposition file offset |
| 9 | `Mkdir` | Create directory |
| 10 | `Unlink` | Remove file |
| 11 | `Readdir` | Read directory entry |
| 12 | `UptimeMs` | System uptime in milliseconds |
| 13 | `Sbrk` | Query available free memory |
| 14 | `Yield` | Yield CPU execution |
| 15 | `Signal` | Register signal handler (sigaction) |
| 16 | `Kill` | Send signal to process |
| 17 | `Sigreturn` | Return from signal handler |
| 18 | `Socket` | Create network socket |
| 19 | `Bind` | Bind socket to address/port |
| 20 | `Listen` | Listen for socket connections |
| 21 | `Accept` | Accept incoming socket connection |
| 22 | `Connect` | Connect socket to remote address |
| 23 | `GetTimeOfDay` | Read system clock |
| 24 | `SetTimeOfDay` | Set system clock |
| 25 | `OtaState` | Query and manage OTA partitions |
| 26 | `Pipe` | Create unidirectional IPC pipe |
| 27 | `Dup2` | Duplicate file descriptor |
| 28 | `Chdir` | Change working directory |
| 29 | `Getcwd` | Get current working directory |
| 30 | `Getpgid` | Query process group ID |
| 31 | `Setpgid` | Set process group ID |
| 32 | `Getpid` | Get calling process ID |
| 33 | `Getppid` | Get parent process ID |
| 34 | `Stat` | Query 32-byte POSIX inode metadata (follows symlinks) |
| 35 | `Lstat` | Query 32-byte POSIX inode metadata without following final symlink |
| 36 | `Symlink` | Create symbolic link |
| 37 | `Readlink` | Read symbolic link target string |
| 38 | `Rename` | Atomically rename or move directory entry within a mount |
| 39 | `Chmod` | Update POSIX file mode bits (including sticky bit `0o1000`) |
| 40 | `Chown` | Update file owner `uid` and `gid` (`uid == 0`) |
| 41 | `Chroot` | Confine process root directory (`uid == 0`) |
| 42 | `Flock` | Acquire or release advisory file lock (`LOCK_SH`, `LOCK_EX`, `LOCK_NB`, `LOCK_UN`) |
| 43 | `Mount` | Dynamically mount `ramfs`/`tmpfs`, `procfs`, `sysfs`, or `littlefs` via `MountReq*` (`uid == 0`) |
| 44 | `Umount` | Unmount secondary mount point (`uid == 0`) |
| 45 | `Tcsetpgrp` | Set foreground process group ID on the active TTY session |
| 46 | `Getuid` | Query packed `(gid << 16) \| uid` credentials |
| 47 | `Setuid` | Set process `uid` and `gid` credentials |
| 48 | `Priority` | Query (`op=0`) or set (`op=1`) process `nice` priority (`-20..=19` ↔ scheduler `1..=40`; non-root restricted to own UID and non-decreasing nice) |
| 49 | `Umask` | Atomically set and return per-process file creation mode mask (`0o777`) |
| 50 | `Sleep` | Block the caller for `ms` milliseconds; the task leaves the ready queue and the tick wakes it |
| 51 | `Heap` | Allocate zeroed heap bytes for the calling process; second argument 1 requests internal SRAM (falling back to PSRAM on the caller side when NoMem), otherwise the kernel PSRAM heap; returns the address or a negative errno, validates as user memory and is freed on reap |

---

### 3.5 Virtual File System (VFS), /dev, /proc, /sys, Pipes & Sockets

- **Core VFS Architecture** (`kernel/src/vfs/`): Represented by the `Inode` trait with 32-byte POSIX `StatMeta` (`mode`, `uid`, `gid`, `size`, `ino`, `nlink`, `kind`, `mtime`), cross-mount symlink resolution (`MAX_SYMLINKS = 8` loop detection), `chroot`-confined path normalization (`normalize_rooted`), parent-directory `w+x` (`0o3`) write authorization for non-root callers (`create`, `symlink`, `unlink`, `rename`), caller `umask` and `(uid, gid)` ownership assignment on new entries, sticky-bit (`0o1000`) unlink protection on shared directories, and advisory file locking (`flock`). Open flags include `RDONLY` (0x1), `WRONLY` (0x2), `RDWR` (0x3), `CREATE` (0x100), `APPEND` (0x200), `TRUNC` (0x400), and `EXCL` (0x800). Per-process file descriptor table supports up to 64 open files per process.
- **DevFs Nodes (`/dev`)**:
  - `/dev/null`, `/dev/zero`: Null and zero generators.
  - `/dev/console`, `/dev/tty`, `/dev/ttyS0`: Interactive console (UART or SSH session).
  - `/dev/log`: Kernel syslog sink forwarding entries to the 4 KB `klog` circular buffer and `/var/log/messages`.
  - `/dev/i2c0`: Master I2C bus node.
  - `/dev/spi0`: Master SPI bus node.
  - `/dev/wlan0`: Wi-Fi adapter control interface.
  - `/dev/sha0`: Hardware SHA-256 accelerator.
  - `/dev/power`: System power and reset controller.
  - `/dev/ble0`: Bluetooth Low Energy controller.
  - `/dev/gpio`: GPIO controller for pins 0..48.
  - `/dev/watchdog`: Hardware Watchdog Timer interface (`RWDT` stage 0, reset on timeout); feeding and configuration are root-only.
  - `/dev/pwm0`: LEDC hardware PWM controller (8 channels).
  - `/dev/adc0`: SAR ADC analog reader (10 channels, GPIO 1..10).
- **ProcFs Synthesized Files (`/proc`)**:
  - `/proc/uptime`: Uptime in milliseconds.
  - `/proc/meminfo`: Memory usage breakdown (SRAM heap, PSRAM heap, PSRAM exec slots).
  - `/proc/mspi`: Flash and PSRAM clock, the read delays that passed and the one in use. Each read also checks 256 KB of PSRAM and 64 KB of flash and counts the errors.
  - `/proc/swaps`: System swap partition configuration, allocation metrics, and zero-swap usage reporting.
  - `/proc/misc`: Miscellaneous system drivers, watchdog hooks, and hardware auxiliary interfaces.
  - `/proc/stacks`, `/proc/tasks`: Complete kernel task listing, states, and stack watermarks.
  - `/proc/net/sockets`: Active network socket table.
  - `/proc/watchdog`: Watchdog enabled status, hardware mode, timeout, feed count, and boot reset reason.
  - `/proc/devices`: Registered character and block device driver table.
  - `/proc/interrupts`: CPU interrupt lines, vectors, and scheduler tick counters.
  - `/proc/partitions`: Flash partition table matching hardware memory layout.
  - `/proc/crypto`: Hardware accelerators and cryptographic cipher engines.
  - `/proc/dmesg`, `/proc/diskstats`, `/proc/fsstat`, `/proc/locks`, `/proc/coredump`, `/proc/bootstat`: Live kernel circular log (`klog`), NOR flash read/write/erase counters, live per-mount `FileSystem::stat()` capacity/usage telemetry consumed by `/bin/df`, active advisory `flock` table, persistent `ECDP` userland fault coredump table (root `write "clear"` erases `0x00FF_0000`), and kernel boot milestone timestamps (`vfs_ms`, `userland_ms`, `ready_ms`).
  - `/proc/mounts`, `/proc/self`, `/proc/<pid>/{status,stat,cmdline,cwd,mounts,fd,maps}`: Active mount table (mapping `/dev/flash0` on `/` and `/dev/flash1` on `/mnt/lfs`), dynamic caller symlink, per-process hierarchy/credential/`Nice`/`Umask` metrics, open FD symlinks (`/proc/<pid>/fd/<n>`), and live PSRAM-Exec `ITEXT`/`UDATA`/`[stack]` memory mappings.
- **SysFs Synthesized Files (`/sys`)**:
  - `/sys/kernel`: Kernel identification and version string.
  - `/sys/smp`: Multiprocessing status.
  - `/sys/pms`: Hardware memory protection status.
  - `/sys/power`: CPU, APB, and XTAL clock frequencies and supported sleep modes.
- **Pipes** (`kernel/src/vfs/pipe.rs`): In-memory IPC pipes supporting blocking reads/writes and task notification.
- **Sockets** (`kernel/src/vfs/socket.rs`): Userland socket interface over `smoltcp` for TCP and UDP.
- **Flash & Memory Filesystems**:
  - **EspFs** (`kernel/src/fs/espfs/`): Log-structured filesystem on NOR flash with atomic superblocks, compaction ping-pong (automatic at 60% active-half use when a quarter of live bytes are dead, erasing only the destination range via 64 KiB ROM block erases), blank-checked erase ahead of every append, repair of a damaged log tail at mount, symlinks (`MkSymlink`), DAC attributes (`SetAttr`), and atomic `Rename`.
  - **ramfs** (`kernel/src/fs/ramfs.rs`): In-memory volatile filesystem backing `/tmp`, `/run`, and `/mnt` with symlinks, DAC attributes, and atomic rename.
  - **LittleFs** (`kernel/src/fs/littlefs/`): Persistent NOR flash hierarchical filesystem (`0x0001_1000..0x0002_0000`, `ELFS` header + CRC32) mounted at `/mnt/lfs` supporting files, directories, symlinks, DAC metadata, and atomic rename.

---

### 3.6 Device Drivers & ioctl Bus Pattern

Data-carrying drivers follow a unified architecture pattern: `open("/dev/<node>")` followed by `ioctl(cmd, arg)` where `arg` points to a `#[repr(C)]` request struct. The kernel validates the struct and internal pointers using `validate_user(ptr, len)`.

| Node `/dev` | Init Hardware | ioctl Commands & Bounds | Status |
| :--- | :--- | :--- | :--- |
| `i2c0` | GPIO8 (SDA), GPIO9 (SCL) | `I2C_PROBE` (0), `I2C_READ` (1), `I2C_WRITE` (2). `I2cReq` struct (max 64 bytes buffer). | Functional |
| `spi0` | GPIO12 (MOSI), GPIO11 (MISO), GPIO13 (CLK) | `SPI_TRANSFER` (0). `SpiReq` struct (max 64 bytes buffer). | Functional |
| `sha0` | Hardware SHA engine | `SHA256_CMD` (0). `ShaReq` struct (max 512 bytes input, 32 bytes output). | Hardware-Verified |
| `power` | LPWR Controller | `POWER_DEEP_SLEEP` (1), `POWER_REBOOT` (2). ioctl 0 (former `POWER_SLEEP`) now returns `NotSupported` -- see Known Issues. | Reboot Functional |
| `passwd` | — (crypto only) | `SET_PASSWORD_CMD` (0, `uid == 0`) & `VERIFY_PASSWORD_CMD` (1). `PasswdReq` struct (max 64 bytes user, 128 bytes password); derives or verifies key in constant time via PBKDF2-HMAC-SHA256 (RFC 8018, 1000 iterations, 16-byte TRNG salt) against `/etc/passwd`. | Functional |
| `wlan0` | `esp-wifi` STA | `WLAN_NOP` (0), `WLAN_CONNECT` (1), `WLAN_DISCONNECT` (2), `WLAN_SCAN` (3), `WLAN_FORGET` (4), `WLAN_PARK` (8, root: 1 parks Wi-Fi, Reticulum, GNSS and the status strip for the caller until 0 or exit; BLE stays up). | Hardware-Verified |
| `ble0` | `esp-wifi` BLE controller, host in `ble_hci` / `att` / `smp` | `BLE_ADVERTISE` (0), scan `BLE_SCAN_START`..`BLE_SCAN_STEP` (1-6), `BLE_CONNECT` (7), `BLE_CONN_STATUS` (8), `BLE_DISCONNECT` (9), `BLE_SEEN` (10), `BLE_CONNECT_INDEX` (11), `BLE_WATCH` / `BLE_WATCH_STOP` (12, 13), `BLE_ATT_STATUS` (14), `BLE_KEY_READ` (15), `BLE_PANEL_STATUS` (16), `BLE_HCI_STATUS` (17), `BLE_FORGET` (18), `BLE_INFO` (19), `BLE_SEEN_LIST` (20). `BLE_INFO` and `BLE_SEEN_LIST` copy fixed binary records of the controller state and the seen devices, laid out in `kernel/src/drivers/ble_abi.rs`, into a `BleTextReq` buffer for graphical programs. `BLE_SCAN_START` empties the seen list first, and when its 8 slots are full a device that advertises a name replaces the weakest one without. The text status ioctls (10, 14, 16, 17) copy their rendered text into a user `BleTextReq { buf, len }` buffer and return the full length; a zero argument prints to the serial console as before. | Hardware-Verified |
| `gpio` | GPIO Matrix (pins 0..48) | `GPIO_IOC_CONFIGURE` (0x4701), `GPIO_IOC_WRITE` (0x4702), `GPIO_IOC_READ` (0x4703), `GPIO_IOC_TOGGLE` (0x4704). Also accepts text commands on write. | Hardware-Verified |
| `watchdog` | RTC Watchdog (`RWDT`) stage 0, reset system | `WDT_IOC_FEED` (0x5701), `WDT_IOC_GET_STATUS` (0x5702), `WDT_IOC_SET_TIMEOUT` (0x5703), `WDT_IOC_ENABLE` (0x5704), `WDT_IOC_SELFTEST` (0x5705). Writing feeds watchdog. Feed, retime, arm/disarm and the self-test are root-only. | Hardware-Verified |
| `pwm0` | LEDC Peripheral (8 channels) | `PWM_IOC_CONFIG` (0x5001), `PWM_IOC_SET_DUTY` (0x5002), `PWM_IOC_ENABLE` (0x5003), `PWM_IOC_DISABLE` (0x5004), `PWM_IOC_GET_STATUS` (0x5005). | Hardware-Verified |
| `adc0` | SAR ADC1 (GPIO 1..10) | `ADC_IOC_READ` (0x4101), `ADC_IOC_GET_MV` (0x4102), `ADC_IOC_SAMPLE_AVG` (0x4103). Emits channel voltages and gauges on read. | Hardware-Verified |
| `fb0` | RGB565 framebuffer (320x400, 250 KiB) | The display primitive every drawing client writes into. Byte read/write at an offset; `FBIO_GET_VSCREENINFO` (0x4600) and `FBIO_GET_DRAWINFO` (0x4606) return `(w << 16) \| h`, `FBIO_CLEAR` (0x4601), `FBIO_FILL` (0x4602), `FBIO_INVERT` (0x4603), `FBIO_PRESENT` (0x4604) pushes the frame to the panel, `FBIO_SET_BRIGHTNESS` (0x4605), `FBIO_MAP` (0x4607) returns the frame's PSRAM address and geometry for direct mapped drawing, `FBIO_PRESENT_BAND` (0x4608) pushes one horizontal band `(y << 16) \| h`, `FBIO_PRESENT_SCALED` (0x4609) draws an integer-scaled RGB565 image from a user buffer, `FBIO_SUBMIT_INDEXED` (0x460A) hands a palette image to the frame sender and returns at once, `FBIO_SEND_STATS` (0x460B) reports what the sender has shown. | Hardware-Verified |
| `ptmx` / `pts` | Pseudoterminal pairs (4 slots) | `TC_RAW` (0x7001), `TC_WINSIZE` (0x7002), `TC_SETWINSIZE` (0x7003), `TC_ISATTY` (0x7004), `TC_PTSNAME` (0x7005), `TC_SETPGRP` (0x7006), `TC_GETPGRP` (0x7007). Each open of `/dev/ptmx` mints a pair; `/dev/pts/N` resolves by name. | Hardware-Verified |
| `lcd0` | CO5300 AMOLED 410x502 (four-lane QSPI) | Panel bring-up; the drawable window is 320x400 at origin 45,45. | Bring-up only |
| `sd0` | SD slot (1-bit SPI) | Block read/write; FAT32 volume mounted at `/mnt/sd`. | Hardware-Verified |
| `rgb0` | WS2812B on GPIO 38 (RMT) | Single-pixel colour frames. **Not initialised on this board** — GPIO 38 is the panel's first QSPI data lane here. | Not applicable |
| `btn0` | BOOT button on GPIO 0 (Pusher B, bottom-left) | Press/hold reporting. | Hardware-Verified |
| `haptic0` | DRV2605 haptic amplifier on I2C 0x5A | `HAPTIC_IOC_TAP` (0x4801), `HAPTIC_IOC_PLAY` (0x4802), `HAPTIC_IOC_STOP` (0x4803), `HAPTIC_IOC_STATUS` (0x4804); `read` returns status/register readback, `write` accepts `tap`, `play N`, `stop`. Boot raises the XL9555 P06 rail, configures ERM library 1 + internal trigger. | Hardware-Verified |
| `touch0` | CST9220/CST9217 touch controller on I2C 0x1A | `TOUCH_IOC_STATUS` (0x4901), `TOUCH_IOC_CLEAR` (0x4902), `TOUCH_IOC_LAST` (0x4903, packed `down<<20 \| x<<10 \| y`); `read` returns status/chip info/last coordinates and block, `write` accepts `clear`. INT on GPIO 12 with pull-up. | Hardware-Verified |
| `glass` | Glass ownership (seat0 foreground) | `read` returns mode, owner, seat0 foreground group and holders; `GLASS_SETCTTY` (0x4B01, root: join seat0 as its foreground group), `GLASS_GRAPHICS` (0x4B02: 1 holds graphics, 0 releases; a take from another session is root only), `GLASS_SET_LAYOUT` (0x4B03: the caller's 13-slot margin layout; a change from the owner repaints only the slots that differ), `GLASS_BLIT` (0x4B04, owner only: RGB565 image anywhere on the 410x502 glass). | Hardware-Verified |
| `input/event0` | Glass owner's input events | Linux `struct input_event` records (16 bytes): `EV_KEY` margin keys and `KEY_POWER`, single-touch `ABS_X`/`ABS_Y`/`BTN_TOUCH`, `SYN_REPORT`, `SYN_DROPPED`; non-blocking `read`, `INPUT_IOC_WAIT` (0x4501, timeout ms). | Hardware-Verified |
| `random` / `urandom` | Hardware TRNG | Read streams cryptographically secure entropy from on-chip TRNG. | Hardware-Verified |

---

### 3.7 Authentication System & passwd Command

The system integrates identity management and user authentication for the SSH server and user shell control:

#### `passwd` Command Implementation
- **Source Location**: `userland/apps/src/bin/passwd.rs` (client) + `kernel/src/drivers/passwd.rs` (`/dev/passwd`, executes kernel-side key derivation).
- **Usage Syntax**:
  - `passwd NEW_PASSWORD`: Sets the password for the default user (`youareme`).
  - `passwd USER NEW_PASSWORD`: Sets the password for the specified user name.
- **Input Validation**: enforced on both sides of the ioctl boundary (userland client and kernel driver) —
  - User and password strings must be non-empty.
  - User and password strings cannot contain `:` or newline `\n` characters.
- **Storage format & Dedicated KDF**: `passwd(1)` sends `{user, password}` to `/dev/passwd` via `ioctl(SET_PASSWORD_CMD)`; the kernel generates a 16-byte cryptographic salt from the hardware TRNG, derives the key using **PBKDF2-HMAC-SHA256** (RFC 8018) with 1,000 iterations, and non-destructively upserts the user's 7-field POSIX entry (`user:$pbkdf2-sha256$i=1000$<salt-hex>$<hash-hex>:uid:gid:gecos:home:shell`) in `/etc/passwd` while preserving all other accounts. The plaintext password is never written to flash, and key derivation occurs entirely in the kernel. Stored on EspFs flash storage, making the credential change **persistent across reboots and re-flashes**.

#### Kernel SSH Authentication & Host Key Management
- **Persistent Host Key**:
  - Generated on first boot via the hardware TRNG (`esp_hal::rng::Rng`).
  - Stored in dedicated NVS flash sector 1 (`0x0000_A000`, record magic `ESHK` + CRC checksum) so the host fingerprint is stable across reboots without throwing host key mismatch warnings on SSH clients.
  - Automatically announced on the serial console at boot: `[ssh] host key ssh-ed25519 fingerprint: SHA256:...`.
- **Public-Key Authentication (`/etc/authorized_keys`)**:
  - The SSH server parses `/etc/authorized_keys` via VFS.
  - Supports standard OpenSSH format (`ssh-ed25519 <base64-blob> [comment]`).
  - Decoded using the kernel's RFC 4648 Base64 engine (`drivers::ssh::base64`) and verified against the incoming client signature in constant time (`ct_eq`).
- **Password Authentication (`/etc/passwd`)**:
  - On SSH password login request, the server attempts to resolve `/etc/passwd` via VFS (`vfs::mount::resolve("/etc/passwd")`).
  - Matches the user in constant time (`ct_eq`). Empty password fields, shadow placeholders (`x`), disabled markers (`*`), and locked account prefixes (`!`) are unconditionally rejected before any comparison. If the stored field starts with `$pbkdf2-sha256$i=`, it parses iterations and salt, recomputes the PBKDF2-HMAC-SHA256 digest, and verifies in constant time. If it starts with legacy `$s5$`, it falls back to verify `SHA-256(salt || password)`. If un-prefixed, it compares against plaintext in constant time.
  - `/etc/passwd` is the only source of password authentication; there are no compiled-in credentials. A board with no `/etc/passwd` rejects every password login, so provision an account once from the serial console with `useradd` or `passwd` before relying on SSH. Key authentication via `/etc/authorized_keys` works independently of this. The console itself is never gated by `check_password`, so physical access is always enough to provision.
- **Cryptographic Key Hygiene & Zeroize**:
  - Symmetric session ciphers (`Aead` in `drivers/ssh/crypt.rs`) implement `zeroize::Zeroize` and wipe key material (`k1`, `k2`) upon drop. Intermediate key derivation arrays (`c_key`, `d_key`) are wiped immediately after handshake completion.
- **Connection Security & Resource Bounds**:
  - **Bounded RX Buffer**: Socket ingress is strictly bounded (`MAX_RX_BUFFER_SIZE = 8192`), preventing memory exhaustion and denial-of-service (OOM) attacks against the kernel heap.
  - **Auth Timeout**: Non-authenticated sessions terminate after 60 seconds of inactivity.
  - **Idle Timeout**: Interactive sessions terminate after 300 seconds (5 minutes) of silence.
  - **TCP FIN/RST Teardown**: Sockets in `CloseWait` or abruptly closed by the client are immediately torn down, freeing the session shell and channel.

#### Boot Warnings & Credentials Reset
- **Kernel Boot Behavior** (`kernel/src/main.rs`):
  - The system never seeds a default `/etc/passwd` or `/etc/authorized_keys` on boot.
  - If `/etc/passwd` is detected at boot, the kernel issues a serial console warning:
    `[kernel] WARNING: /etc/passwd exists and overrides the compiled SSH credential; 'rm /etc/passwd' to fall back to it`.
  - If `/etc/authorized_keys` is detected:
    `[kernel] NOTICE: /etc/authorized_keys exists and enables SSH public-key authentication`.
  - Executing `rm /etc/passwd` from the shell removes custom password credentials; `rm /etc/authorized_keys` disables public-key authentication.

---

### 3.8 Userland, ELF Loader & /bin/sh Shell

- **Userland Compilation**: Located in `userland/`. Compiled as an independent workspace with linker scripts generated by `kernel/build.rs`.
- **Load-Time Relocation & Build-Time ELF Compaction**: Xtensa LLVM backend lacks PIC/PIE support. EspressoOS compiles binaries as static executables and extracts `R_XTENSA_32` data relocations via `ld --emit-relocs`. After extracting relocations, `kernel/build.rs::compact_elf()` repacks each image into `Elf32Header` + tightly packed `PT_LOAD` segments + compact `SHF_ALLOC` section headers (`.text`, `.rodata`, `.data`, `.bss`, `.shstrtab`) before appending the `ESPF` fixup trailer — eliminating ~69% of non-loadable `.symtab`/`.strtab`/`.rela.*`/4 KB alignment bytes while preserving full `readelf -a` and `size` compatibility. On `spawn`, the loader (`kernel/src/fs/elf.rs`) copies the binary into a free PSRAM slot and patches data literal pointers without altering CPU instruction bytes.
- **Program Start: argv, envp & `#!` Scripts** (`kernel/src/fs/exec.rs`, `exec_args.rs`): `spawn(path, argv, envp)` takes the program's arguments and its environment the way `execve` does, and writes both into the top of the child's data slot in the System V order `[argc][argv...][NULL][envp...][NULL][strings]`; libc's `_start` keeps that blob for `environ()`/`getenv()`, and `libc::spawn` passes the caller's own environment while `spawn_env` passes an explicit one. A file whose first line is `#!interpreter [arg]` is started as Linux `binfmt_script` does: the interpreter (which must be an ELF) runs with `[interpreter, arg, script path, original arguments]`. The kernel fallback shell starts programs through the same path, so a script runs by name from every shell.
- **Process Lifecycle & Reaping**:
  - When an exited process has live child processes, they are automatically reparented to `PID 1` (`init-sup`).
  - The kernel supervisor at PID 1 runs `/bin/init` without a blocking `wait`, drains adopted zombies on every pass, and reaps only the supervised init child when it actually exits.
  - `sys_wait` (`syscall 7`) implements `WNOHANG`, exposed via `libc::waitpid(pid, status, options)`.
  - `/bin/sh` non-blockingly reaps background jobs (`&`) before displaying each interactive prompt, eliminating zombie accumulation and PSRAM slot leaks.
- **`libc` Library** (`userland/libc/`): Provides entry `_start`, panic handler, a heap-backed first-fit global allocator (32 KB grow-minimum chunks from the `Heap` syscall, with block reuse and coalescing, and an opt-in `prefer_internal_heap()` that tries exact-size internal-SRAM chunks first), 6-register `#[unsafe(naked)]` Xtensa Windowed-ABI `syscall` trampoline (`sys5`), and typed wrappers for all 52 syscalls (`0..=51`, including `getpriority`, `setpriority`, `umask`, `sleep_ms`, `heap_alloc`, `set_user_password`, and `verify_user_password`).
- **`libfb` Drawing Layer** (`userland/libfb/`): The graphics primitive every drawing client shares. It turns `/dev/fb0` into an [`embedded-graphics`](https://docs.rs/embedded-graphics) `DrawTarget`, so a program gets rectangles, lines, circles, ellipses, arcs, triangles, polyline strokes, clipping and monospace text without implementing any of them and without knowing the panel exists. The crate is `no_std` and allocation-free: the bulk paths (`fill_solid`, `fill_contiguous`) write whole rows, and `draw_iter` coalesces pixels into horizontal runs so scanline-ordered primitives cost one write per run rather than one per pixel. `Fb::open` asks `FBIO_MAP` for the frame's direct PSRAM address and writes pixels there with no syscall or copy when the map succeeds, falling back to `/dev/fb0` writes otherwise; `present()` shows the whole frame and `present_band(y, h)` shows one band. Nothing is shown until a present is called. `fbanim` is the animation benchmark built on it.
- **Userland Shell (`/bin/sh`)**:
  - Interactive POSIX-oriented shell located at `/bin/sh` (`-c` batch command mode supported) with `O(1)` single-byte end-of-line echo (`pos == len`) coupled with full-duplex `UART0` RX FIFO draining and `rxfifo_ovf` hardware recovery so multi-command bursts pasted at 115200 baud never overflow or drop characters.
  - Supports multi-stage pipelines (`|`), input/output/stderr redirection (`<`, `>`, `>>`, `2>`, `2>&1`), conditional command chaining (`;`, `&&`, `||`), structured POSIX control-flow blocks (`if/then/[else/]fi`, `while/do/done`, `for VAR in ...; do ...; done` in both interactive one-liners and multi-line sourced/script files), variable expansion (`$VAR`, `${VAR}`, `$?`, `$$`), positional parameters for scripts and `sh -c cmd name args` (`$0`-`$9`, `$#`, `$*`, `$@` joined like `$*`, and `shift`), a per-process environment (variables are local until `export` marks them, children receive only exported ones, and a shell started with an empty environment reads `/etc/profile`, so the serial, SSH and rnsh shells no longer share variables), POSIX command substitution (`$(cmd)`, run as `sh -c cmd` with its output captured through a pipe and given every variable, exported or not, as POSIX's subshell would see them: nested substitutions work, quotes inside are tracked separately from the surrounding ones, trailing newlines are dropped and remaining newlines become spaces, an assignment's value is never word-split and its status is that of its last substitution so `while x=$(cmd); do` stops when `cmd` fails, and arithmetic `$((...))` is left literal), POSIX quote removal in assignment values (`x=a"b c"d` sets `ab cd`), variables holding up to 128 bytes so a full path fits, persistent history (`/root/.sh_history`), foreground TTY process-group job control (`setpgid` + `tcsetpgrp` for `Ctrl+C`/`Ctrl+Z`), background execution (`&`), and quote parsing.
  - Built-in commands: `cd`, `pwd`, `export`, `unset`, `shift`, `umask`, `source` (`.`), `history`, `jobs`, `fg`, `bg`, `clear`, `sudo` (no-op prefix), `exit`, `help`.
- **Micro-Systemd Service Supervisor (`/bin/init`, `/bin/systemctl`, `/bin/service`)**:
  - PID 1 (`/bin/init`) runs `/bin/systemd-tmpfiles --create` and `/etc/rc`, parses declarative INI unit files under `/etc/services.d/*.service`, computes Kahn DAG topological startup order (`After=`, `Requires=`) with deterministic cycle breaking, records per-unit startup latencies to `/run/systemd/boot.blame`, supervises `Type=simple|oneshot` daemons with `Restart=no|always|on-failure` exponential backoff and `/var/log/<unit>.log` output capture, publishes live unit states to `/run/systemd/units.state`, and handles runtime lifecycle requests (`start`, `stop`, `restart`, `reload`, `enable`, `disable`) over `/run/init.ctl`.

---

### 3.9 Terminal Stack: Pseudoterminals, Panel Console & Job Control

The kernel implements terminals in the Unix sense rather than as pipes with a UI attached, and every interactive surface in the system — the on-board panel, the serial console, SSH and `rnsh` — runs the same userland shell on top of it.

**Sessions.** A `SessionChannel` is the stdio of a task: a pair of byte rings plus an optional attached pseudoterminal. The serial console is session 0 and the panel is session 1, both fixed ids; SSH channels and `rnsh` links get fresh ones. A channel whose stdio is an attached pty delegates `read`, `write`, `push_input` and `take_output` to the pair, so the fd table, the ELF loader and the shell never learn that a pty exists. On the panel console a read blocks on the input ring until `push_input` wakes it, and every session write or decoded key wakes the panel task through `EVENT_PANEL` for immediate redraw instead of a 10 ms poll.

**Pseudoterminals.** `/dev/ptmx` mints a pair per open and `/dev/pts/N` resolves by name, drawn from a pool of four. The master is held by whoever owns the terminal (a shell, or the Reticulum link) and the slave is the program's stdin, stdout and stderr. Reads block until there is something to read, because an ordinary program treats `EAGAIN` as fatal, and report end of file once the other end is closed. The pool is released when the session ends, not when a program exits, so a session that runs a shell and then a command keeps its terminal.

**Line discipline.** In canonical mode the kernel owns input: erase (`0x7f`/`0x08`), kill-line (`0x15`), a line buffer that commits on newline, and echo back to whoever is typing. `ISIG` turns `^C` into `SIGINT`, `^\` into `SIGQUIT` and `^Z` into `SIGTSTP` instead of passing them through as data, and the line in progress is discarded because the interrupted command is not going to run. A disconnected master wakes the surviving end so its next read sees end of file rather than waiting forever. `MAX_CANON` (256 bytes) forces a line ending rather than growing without bound. Raw mode disables canonical processing and echo together, which is what a program that interprets its own keystrokes wants.

**Geometry.** `TC_WINSIZE` answers from three sources in order: what the far end reported, the panel's own display for the one console the kernel owns outright, and zero. Zero means *unknown*, not 80x24 — a program that is told nothing should decide for itself rather than wrap against a guess, and a pty with no size set reports zero on Linux too. SSH clients report their size in the `pty-req` of the channel request and a `window-change` updates a live session; `rnsh` clients report theirs inside the `ExecuteCommand` array.

**Job control.** `tcsetpgrp` names a process group as the terminal's owner, and the discipline delivers interrupt characters to that group and to nothing else. A `Stopped` process state exists that cannot be reaped, so `wait` can *report* a suspension without consuming it, using the POSIX encoding `signal << 8 | 0x7f`; `wifstopped` and `wstopsig` decode it. `SIGCONT` is acted on by the sender rather than the receiver, because a suspended process is never scheduled and so can never reach the code that drains its pending signals. `^C`, `^\`, `^Z`, `SIGCONT` and `SIGWINCH` all work on the panel, over SSH and over Reticulum. A process's file descriptors are closed when it exits rather than when its parent reaps it, as POSIX `_exit` requires (API-026), so a parent can read a child's pipe to end of file before calling `waitpid`, which is what `$(...)` does. `sh` does job control only when interactive, as POSIX `set -m` defaults: a script or `sh -c` command keeps its children in its own process group, so they stay in the foreground group that ran it and a `^C` aimed at the script reaches them too; an interactive shell runs `$(...)` as a foreground job.

**Glass ownership (`/dev/glass`).** The glass is owned the way a terminal is: by the foreground process group of the seat0 session. A shell's `tcsetpgrp` hands it to a job, and the Launcher joins seat0 as its foreground group with the `GLASS_SETCTTY` ioctl (`setsid` plus `TIOCSCTTY` on the seat, root only), the way a display server acquires its virtual terminal, so the programs it starts inherit the seat and the group. Drawing is a separate claim, like Linux `KDSETMODE`: a process asks for graphics and holds it until it releases it or exits, and the glass shows the most recent holder in the foreground group. When the foreground group is alive but holds no graphics while another process does, the last frame stays and input is dropped, so the console does not flash between two programs; when nobody holds graphics or the foreground group is gone, the panel console draws. A root process in another session (serial, SSH, rnsh) asking for graphics takes the glass until it releases it or exits, then seat0's foreground gets it back; only one such take is held at a time, and a non-root login is refused. A program asks for graphics with `GLASS_GRAPHICS` (0x4B02, 1 to hold, 0 to release) after setting its margin layout with `GLASS_SET_LAYOUT` (0x4B03, a 156-byte array of thirteen 12-byte slots), reads its input from `/dev/input/event0`, and leaves Wi-Fi, the network and the status strip running; the kernel redraws the current owner's layout on every handoff. `cat /dev/glass` prints the mode, owner, seat0's foreground group and the graphics holders. `GLASS_BLIT` (0x4B04) lets the owner write an RGB565 image anywhere on the 410x502 glass, margins included, which is how `gbc` draws its control cluster. Parking the network is a separate request, `WLAN_PARK` on `/dev/wlan0`, held by a process until it releases it or exits. The old emulator, app and home mode ioctls (`WLAN_EMU_MODE`, `WLAN_EMU_STOP`, `WLAN_EMU_STATE`, `TOUCH_IOC_APP_MODE`, `TOUCH_IOC_APP_BUTTON`, `TOUCH_IOC_HOME_MODE`, `TOUCH_IOC_APP_TAP`) and the kernel's own gamepad painting and volume cycling were removed; the design is written up in `docs/ARCHITECTURE.md`.

**Panel console (`seat0`).** The watch's own glass is `seat0` by definition — the machine's own display and keyboard — so the serial console and SSH cannot be. It draws into the 320x400 framebuffer through `fb`, in Lumen at one font dot per pixel, which is 45 columns by 40 rows, and the panel session reports that geometry through `TC_WINSIZE`. The screen model is the `vt100` crate (45x40 with 64 scrollback rows): cursor addressing, erase display/line, scroll regions, alternate screen, SGR foreground and background colours, bold, dim, italic, underline, inverse and blink, plus wide-character cells are the parser's, and `panelterm` only renders the screen grid (per-cell foreground, background and attribute flags, with italic shear, dimmed colour, blinking visibility, underline along the cell's bottom pixel row, and wide cells stretched across two cells) into the framebuffer, incrementally from a row shadow with windowed DMA band presents. The BLE HID keyboard is the seat's keyboard; decoded keystrokes, including the arrow keys as ANSI sequences, are pushed into the session's input queue as whole sequences so a consumer cannot take the `ESC` without the bytes behind it. The panel task and shell wait on events rather than polling: session output and decoded keys wake `EVENT_PANEL`, and a panel `read` blocks on the input ring until `push_input` signals it. It was previously written against `st7789`, the other board's panel, and drew nothing here; the redirect onto the framebuffer needed three call sites.

**Verified behaviour.** A program under a pty receives lines the kernel edited and never sees a backspace, which a pipe cannot do; `isatty` is true on both ends of a pair and false for `/dev/null`; a background job started from an interactive session can be interrupted with `^C` and resumed with `SIGCONT`; and an interactive `rnsh` session carries all of it over Reticulum.

---

## 4. Build & Flash Guide

### 4.1 Prerequisites

Install required Espressif Rust tools:

```bash
cargo install espup --locked
cargo install espflash@3.3.0 --locked
espup install
```

On Windows (PowerShell):
```powershell
. $HOME/export-esp.ps1
```

On Linux / macOS:
```bash
source $HOME/export-esp.sh
```

> IMPORTANT: `espflash` version 3.3.0 is required. Version 4.x requires ESP-IDF App Descriptors incompatible with the `esp-hal` version (0.23.1) used in this repository.

### 4.2 Fallback Wi-Fi Configuration (Optional)

To configure secondary compiled fallback Wi-Fi credentials:

```bash
cp kernel/src/wifi_credentials.rs.example kernel/src/wifi_credentials.rs
```

Edit `WIFI_SSID` and `WIFI_PASSWORD` in `kernel/src/wifi_credentials.rs`. Saved NVS credentials configured via `/bin/wifi connect` will always take precedence over compiled defaults.

### 4.3 Build and Flash

Build first. The `esp` toolchain's own `rust-src` is pruned and cannot build this crate, so the build needs the full one via `RUSTC`, and the xtensa linker must be on `PATH`:

```bash
export PATH="$HOME/.rustup/toolchains/esp/bin:$HOME/.cargo/bin:$PATH"
export PATH="$HOME/.rustup/toolchains/esp/xtensa-esp-elf/*/xtensa-esp-elf/bin:$PATH"
export RUSTC="$HOME/esp-rust/esp-os/bin/rustc"
cargo build --release
```

`kernel/build.rs` compiles all 228 userland binaries, extracts relocation fixup tables, compacts non-loadable ELF metadata (`compact_elf`), and embeds them into the kernel image. It shells out to `cargo` for each binary, which is why the `esp` toolchain's cargo must come first on `PATH` — the rustup shim resolves instead and the nested build fails with a missing `rust-src` manifest that reads as a dependency problem.

Then save an image and write it. The board's console is USB Serial/JTAG and esptool reaches it directly:

```bash
espflash save-image --chip esp32s3 --flash-size 16mb -T partitions.csv \
    target/xtensa-esp32s3-none-elf/release/kernel /tmp/eswatch.bin

# App only: leaves the bootloader and the partition table alone.
esptool --chip esp32s3 --port /dev/ttyACM1 --baud 460800 \
    write-flash 0x20000 /tmp/eswatch.bin
```

Three things about this that cost time if unknown:

- **The artifact to compare against a flash read-back is the saved image, not the cargo binary.** The cargo output carries debuginfo and is far larger; comparing it to what was written always mismatches.
- **`--after no_reset` leaves the chip in its ROM bootloader**, so the console emits nothing and the board looks dead until a hard reset. Use `--after hard_reset`, or reset afterwards.
- **The app slot is written, never the bootloader**, unless a full image is being restored deliberately. See section 1 for why restoring one from another project can leave the board silent.

### 4.4 Feature Gates & Build Configurations

The following feature flags are available in `kernel/Cargo.toml`:

| Feature Flag | Default State | Rationale & Architectural Description |
| :--- | :--- | :--- |
| `syscall-trap` | **Enabled** | Enables CPU trap handling for system calls via `syscall` instruction (EXCCAUSE=1). |
| `smp` | **Enabled** | Enables dual-core execution on ProCpu and AppCpu. `gbc` runs on AppCpu and everything else on ProCpu, including the task that sends its frames to the panel. That is what lets it run at full speed, 59.7 frames per second. Build with `--no-default-features --features syscall-trap` for a single-core kernel. |
| `pms` | *Disabled* | Enables hardware Peripheral & Memory Protection Unit (PMS) monitor and World-1 sandboxing. *Disabled by default* because baseline software memory protection (32 PSRAM-Exec execution slots and stack canary guards) is always active, while strict hardware World-1 traps would restrict unbuffered zero-copy DMA access used by peripheral drivers. |
| `diag-ble-sync` | *Disabled* | Diagnostic feature for synchronous BLE execution. |
| `diag-32k-stack` | *Disabled* | Increases default task stack size to 32 KB for diagnostic testing. |

#### Compiling with Custom Profiles:

```bash
# Standard Production Build (dual-core, baseline memory protection, 228 ELFs):
cargo run --release

# Single-core build:
cargo run --release --no-default-features --features syscall-trap

# Hardware Memory Protection & World-1 Sandbox Enforcement:
cargo run --release --features pms
```

### 4.5 Expected serial output

```text
[kernel] PSRAM added to heap: 7340032 bytes @ 0x3c1f0000 (1MB reserved for Userland @ 0x3c0f0000)
[psram-exec] reserved PSRAM mapped to the instruction bus @ 0x43800000 (32 pages)
[psram-exec] OK: code EXECUTED from PSRAM returned 42 (expected 42)

========================================
   EspressoOS   ·   kernel
   Live console. Starting subsystems.
========================================
[kernel] flash: 16 MB usable
[kernel] / mounted on flash (espfs)
[kernel] userland: 228 binaries installed/updated in EspFs
[net] connecting to SSID '...'
[net] associated with AP; negotiating DHCP...
[net] IP = 192.168.2.146
[ssh] host key ssh-ed25519 fingerprint: SHA256:d8Q+...
[net] SSH listening on port 22, ECHO on 2323, OTA on 3300

esp32s3:~$
```

---

## 5. Complete Command Reference

The system includes **228 userland binaries** in `/bin` (plus 6 canonical symlinks: `[`, `gunzip`, `zcat`, `lastb`, `egrep`, `fgrep`) alongside shell built-in commands.

### Userland Binaries (`/bin/*`)

1. **`init`**: PID 1 Micro-Systemd supervisor running `/bin/systemd-tmpfiles --create` and `/etc/rc`, supervising `/etc/services.d/*.service` units in DAG order with boot latency recording, and launching interactive `/bin/sh`.
2. **`sh`**: Primary interactive POSIX-oriented shell with pipes, `<`/`>`/`>>`/`2>`/`2>&1` redirection, `;`/`&&`/`||` chaining, `if/then/else/fi` + `while/do/done` + `for/in/do/done` control flow, `$VAR`/`$?`/`$$` expansion, `$(cmd)` command substitution, `umask`, foreground TTY job control, and background jobs (`&`).
3. **`cat`**: Display file contents or stream standard input.
4. **`echo`**: Print text arguments (`echo [-n] TEXT`).
5. **`ls`**: List directory contents.
6. **`mkdir`**: Create new directories with optional recursive parent creation and mode mask (`mkdir [-p] [-m MODE] DIR...`).
7. **`touch`**: Create empty files or update file presence.
8. **`rm`**: Remove files or directory hierarchies (`rm [-f] [-r | -R] [-d] PATH...`).
9. **`write`**: Write text to file, overwriting existing contents.
10. **`passwd`**: Create or update `/etc/passwd` to modify SSH credentials (`passwd [USER] PASSWORD`).
11. **`wifi`**: Wi-Fi management utility (`wifi status`, `wifi scan`, `wifi connect "SSID" "PASS"`, `wifi disconnect`, `wifi forget`).
12. **`ip`**: Display `wlan0` IP address, SSID, and link status.
13. **`nmcli`**: Network control CLI compatible with nmcli syntax.
14. **`ping`**: Send ICMP Echo Requests to remote IPv4 target (`ping IP`).
15. **`tcping`**: Probe TCP connectivity and measure round-trip time (`tcping IP [PORT]`).
16. **`sntp`**: Synchronize system clock via SNTP protocol (`sntp [SERVER_IP]`).
17. **`httpd`**: HTTP/1.1 web server exposing `/proc/uptime` and `/proc/meminfo` metrics (`httpd [PORT]`).
18. **`netstat`**: Print active socket table from `/proc/net/sockets`.
19. **`uptime`**: Show system uptime in seconds.
20. **`free`**: Report heap memory usage and PSRAM execution slot metrics.
21. **`ps`**: List active tasks and processes with PID, state, and name.
22. **`kill`**: Send signals to running processes (`kill -SIGKILL PID`).
23. **`sha256`**: Calculate SHA-256 digest using hardware acceleration engine.
24. **`power`**: Manage system power modes (`power deep-sleep`, `power reboot`).
25. **`reboot`**: Trigger software reset.
26. **`ble`**: Bluetooth LE control and diagnostics (`ble status`, `info`, `list`, `advertise`, `scan`, `scanstop`, `scanstat`, `seen`, `connect AA:BB:..`, `connidx N`, `conn`, `disconnect`, `forget`, `watch`, `unwatch`, `att`, `hci`, `panel`, `keys`). `ble hci` includes the pairing state and counters, and `att`, `hci`, `panel` and `seen` print their counters on any session including SSH and the panel. `ble info` and `ble list` print the binary `BLE_INFO` and `BLE_SEEN_LIST` records, the list with the slot `connidx` takes. `ble advertise` sends the advertising commands, but the watch does not appear to a host scan, and nothing on the watch serves a connection to it.
27. **`i2c`**: I2C bus diagnostic tool (`i2c scan`, `i2c read`, `i2c write`).
28. **`spi`**: Full-duplex SPI transfer tool (`spi transfer`).
29. **`ota`**: OTA A/B firmware update utility (`ota status`, `ota mark-valid`, `ota rollback`).
30. **`smp`**: Display multiprocessor status.
31. **`pms`**: Display memory protection status.
32. **`sleep`**: Pause execution for specified duration (`sleep SECONDS`).
33. **`badptr`**: Test utility triggering invalid memory accesses to verify kernel fault handling.
34. **`cwdtest`**: Test utility verifying directory change and getcwd behavior.
35. **`ioctltest`**: Stress test and bounds check utility for `ioctl` interface.
36. **`cp`**: Copy files or recursive directory trees with optional attribute preservation (`cp [-r | -R] [-p] [-a] SRC DST`).
37. **`head`**: Print first N lines of standard input or files (`head [-n N] [FILE...]`).
38. **`tail`**: Print last N lines using a circular ring buffer (`tail [-n N] [FILE...]`).
39. **`wc`**: Print newline, word, and byte counts for files or stdin (`wc [FILE...]`).
40. **`grep`**: Print lines matching a specified pattern in files or stdin (`grep PATTERN [FILE...]`).
41. **`df`**: Report live filesystem disk space usage (`1K-blocks`, `Used`, `Available`, `Use%`), mount points via `/proc/fsstat`, and memory subsystem status (`df`).
42. **`dmesg`**: Dump kernel circular diagnostic ring buffer with microsecond timestamps (`dmesg`).
43. **`date`**: Format and display current system uptime clock (`date`).
44. **`sync`**: Explicitly flush in-memory buffers to persistent flash storage (`sync`).
45. **`nslookup`**: Query Internet domain name servers via UDP RFC 1035 (`nslookup HOSTNAME [DNS_SERVER]`).
46. **`curl`**: HTTP/1.1 client for fetching web endpoints over TCP (`curl [-i] IP [PORT] [PATH]`).
47. **`mv`**: Move or rename files across filesystem locations (`mv SOURCE DESTINATION`).
48. **`stat`**: Display file and directory metadata, byte size, and inode type (`stat PATH`).
49. **`tee`**: Duplicate standard input to standard output and files (`tee [-a] FILE`).
50. **`env`**: Print this process's environment, or run a command with it plus assignments (`env [-i] [NAME=value...] [COMMAND [ARG...]]`).
51. **`clear`**: Clear terminal screen and position cursor to origin using ANSI escape sequence (`clear`).
52. **`pwd`**: Print current working directory path from process context (`pwd`).
53. **`poweroff`**: Perform clean hardware shutdown by placing the board into deep sleep (`poweroff`).
54. **`mount`**: Display active VFS mount table or dynamically mount filesystems (`mount [-t TYPE] [SRC TARGET]`).
55. **`umount`**: Unmount filesystem or report busy/system-managed status (`umount PATH`).
56. **`less`**: Screen-by-screen file and stream pager with interactive navigation controls (`less [FILE]`).
57. **`find`**: Recursively search directory hierarchy with BFS queue and pattern matching (`find [PATH] [-name PATTERN]`).
58. **`du`**: Report recursive disk usage in blocks or human-readable format (`du [-h] [-s] [PATH]`).
59. **`service`**: System service and daemon manager with lifecycle commands (`service [list | status | start | stop | restart]`).
60. **`pkg`**: System package manager inspecting binaries, versions, and integrity (`pkg [list | info | check]`).
61. **`which`**: Locate executable binary in `/bin` command path (`which PROGRAM`).
62. **`true`**: Standard Unix utility returning exit code 0 (`true`).
63. **`false`**: Standard Unix utility returning exit code 1 (`false`).
64. **`wdt`**: Watchdog timer control and diagnostics (`wdt [status | ping | feed [N]]`).
65. **`gpio`**: GPIO pin mode configuration, digital read, write, and toggle (`gpio [mode | write | read | toggle | status] [PIN] [VAL]`).
66. **`ifconfig`**: Unix standard network interface status and configuration (`ifconfig [interface] [-a]`).
67. **`uname`**: Print system information, kernel release, and hardware architecture (`uname [-a | -s | -n | -r | -v | -m]`).
68. **`hostname`**: Print or set system network host name (`hostname [NAME]`).
69. **`top`**: Real-time system monitor reporting CPU clock, memory statistics, and task table (`top [-n ITERATIONS]`).
70. **`whoami`**: Print effective user identity name (`whoami`).
71. **`cut`**: Extract delimiter-separated fields from lines in files or stdin (`cut -d DELIM -f FIELD [FILE]`).
72. **`tr`**: Translate or delete characters from standard input stream (`tr [-d] SET1 [SET2]`).
73. **`base64`**: Encode or decode data using RFC 4648 standard (`base64 [-d] [FILE]`).
74. **`hexdump`**: Display file or stdin stream in canonical hexadecimal and ASCII representation (`hexdump [-C] [-n LENGTH] [FILE]`).
75. **`adc`**: ESP32-S3 SAR ADC reader for channels 0..9 (GPIO 1..10) with raw 12-bit readout, voltage conversion (mV), and ASCII level gauge (`adc [channel | -a]`).
76. **`pwm`**: LEDC hardware PWM controller for 8 channels (0..7) with frequency and duty cycle configuration (`pwm [status | config <ch> <pin> <hz> <duty> | duty <ch> <val> | off <ch>]`).
77. **`cal`**: Standard Unix calendar utility printing formatted month grids and calculating day-of-week alignment (`cal [month] [year]`).
78. **`basename`**: Strip directory and suffix from filenames (`basename <path> [suffix]`).
79. **`dirname`**: Strip last component from file name (`dirname <path>`).
80. **`lsof`**: List live open file descriptors across running processes from `/proc/<pid>/fd` (`lsof [-p PID]`).
81. **`mkfifo`**: Create named pipes (FIFOs) in the virtual filesystem (`mkfifo <path>`).
82. **`cmp`**: Byte-by-byte file comparison with divergence byte and line reporting (`cmp <file1> <file2>`).
83. **`sort`**: Sort lines of text files with reverse and numeric options (`sort [-r] [-n] [file]`).
84. **`uniq`**: Report or filter out repeated lines with count and duplicate flags (`uniq [-c] [-d] [file]`).
85. **`logger`**: Add structured entries to system log with facility and priority tags (`logger [-p pri] [-t tag] message...`).
86. **`xargs`**: Build and execute command lines from standard input streams (`xargs [-n max-args] [command [initial-args]]`).
87. **`cron`**: Periodic task scheduler and crontab manager (`cron [list | add <sec> <cmd> | run | help]`).
88. **`watch`**: Repeatedly execute a command at periodic intervals with ANSI screen refresh (`watch [-n interval] [-c count] <command>`).
89. **`strings`**: Extract printable ASCII character sequences from files and streams (`strings [-n min-len] [file]`).
90. **`mktemp`**: Generate unique temporary files and directories in `/tmp` (`mktemp [-d] [template]`).
91. **`ipcs`**: Report active Inter-Process Communication facilities, named pipes, and socket endpoints (`ipcs`).
92. **`timeout`**: Run a command with an execution time limit and SIGKILL termination (`timeout <duration_sec> <command> [args...]`).
93. **`ed`**: Interactive Unix line-oriented text editor (`ed [file]`).
94. **`id`**: Print real and effective user and group identification numbers (`id [-u | -g | -un | -gn]`).
95. **`su`**: Switch session user identity (verifying PBKDF2 password via `/dev/passwd` for non-root callers) and spawn user shell environment (`su [-] [username]`).
96. **`tar`**: Tape archive manipulation tool supporting creation, listing, and extraction (`tar [-c | -t | -x] <archive> [files...]`).
97. **`vmstat`**: Virtual memory, process scheduling, and system activity reporter (`vmstat [-d delay] [count]`).
98. **`diff`**: Compare files line-by-line with unified difference indicators (`diff <file1> <file2>`).
99. **`test`**: Evaluate POSIX conditional expressions, negation (`!`), and `stat`/`lstat` file attributes; enforces closing `]` when invoked via `/bin/[` (`test <expr>` or `[ <expr> ]`).
100. **`expr`**: Evaluate mathematical and logical expressions (`expr <num1> <op> <num2>`).
101. **`patch`**: Apply unified diff files directly to source files (`patch <file> <diff_file>`).
102. **`arp`**: Display or manipulate the system ARP neighbor table (`arp [-a] [-n] [-d <host>] [-s <host> <hw_addr>]`).
103. **`logrotate`**: Rotate and archive system log files based on file size thresholds (`logrotate [-f] [-v] [logfile]`).
104. **`fbtest`**: Framebuffer graphics diagnostic and rendering test utility (`fbtest`).
105. **`nc`**: Arbitrary TCP connection and listener utility (`nc [-l] [-p port] [host] [port]`).
106. **`printenv`**: Print this process's environment, or the values of the named variables (`printenv [VAR...]`).
107. **`comm`**: Compare two sorted files line by line with three-column output (`comm [-123] <file1> <file2>`).
108. **`nl`**: Number lines of files with right-aligned formatting (`nl [-ba] [-bt] [-w width] [file]`).
109. **`fold`**: Wrap input lines to fit in a specified column width (`fold [-w width] [-s] [file]`).
110. **`split`**: Split a file into fixed-size byte or line pieces (`split [-b bytes] [-l lines] [file [prefix]]`).
111. **`yes`**: Repeatedly output a line with all specified strings, or 'y' (`yes [-n count] [string]`).
112. **`rev`**: Reverse lines character-wise (`rev [file]`).
113. **`paste`**: Merge lines of files side-by-side (`paste [-d delim] <file1> <file2>`).
114. **`expand`**: Convert tabs to spaces (`expand [-t tabstop] [file]`).
115. **`unexpand`**: Convert spaces to tabs (`unexpand [-t tabstop] [file]`).
116. **`factor`**: Print prime factors of numbers (`factor [number...]`).
117. **`seq`**: Print sequences of numbers with configurable increments, custom separators, and zero-padding (`seq [-s sep] [-w] [first [incr]] last`).
118. **`nohup`**: Run commands immune to hangups with output redirection to `nohup.out` (`nohup COMMAND [ARG...]`).
119. **`shuf`**: Generate random permutations of lines, arguments, or number ranges using Fisher-Yates shuffling (`shuf [-e] [-i lo-hi] [-n count] [file]`).
120. **`od`**: Dump files in octal, character, hex, or decimal representations (`od [-b | -c | -x | -d | -o] [file...]`).
121. **`realpath`**: Resolve and canonicalize relative file and directory paths against current working directory (`realpath [-q] [-s] file...`).
122. **`cksum`**: Compute POSIX standard 32-bit CRC checksum and byte counts for files or standard input (`cksum [file...]`).
123. **`time`**: Run programs and summarize real execution time in seconds (`time COMMAND [ARG...]`).
124. **`readlink`**: Print value of a symbolic link or canonical file name (`readlink [-f] [-n] [-q] FILE...`).
125. **`tty`**: Print the file name of the terminal connected to standard input (`tty [-s]`).
126. **`groups`**: Print group memberships for a user or current login session (`groups [USERNAME...]`).
127. **`hostid`**: Print the 32-bit numeric identifier in hexadecimal for the current host (`hostid`).
128. **`dc`**: Classic Unix Desk Calculator for reverse-Polish arithmetic evaluation (`dc [-e expr] [expr]`).
129. **`sysctl`**: Configure or view kernel parameters at runtime (`sysctl [-a] [-w name=value] [name...]`).
130. **`nproc`**: Print the number of processing units available to the current process (`nproc [--all]`).
131. **`logname`**: Print the user's login name (`logname`).
132. **`chroot`**: Run commands or shell with root directory set to a new path (`chroot NEWROOT [COMMAND [ARG...]]`).
133. **`pr`**: Paginate and format text files or streams for printing (`pr [-h header] [-l lines] [-t] [file...]`).
134. **`bc`**: Classic Unix infix arithmetic calculator supporting operator precedence, parentheses, and powers (`bc [-e expr] [expr...]`).
135. **`fmt`**: Reformat text paragraphs to specified column width (`fmt [-w width] [-s] [file...]`).
136. **`tsort`**: Topological sort utility for directed acyclic graphs and dependency pipelines (`tsort [file]`).
137. **`csplit`**: Context-based file splitter by line numbers or delimiter patterns (`csplit [-f prefix] [-n digits] file split_spec...`).
138. **`nice`**: Run commands with modified scheduling priority or query current niceness (`nice [-n increment] [command [args...]]`).
139. **`dos2unix`**: Convert DOS/Windows CRLF line breaks to Unix LF line breaks (`dos2unix [-q] [file...]`).
140. **`unix2dos`**: Convert Unix LF line breaks to DOS/Windows CRLF line breaks (`unix2dos [-q] [file...]`).
141. **`export`**: Retired as a program: a child cannot change its parent's environment, so `export` is the shell builtin only, and the kernel removes a leftover `/bin/export` at boot.
142. **`who`**: Show active user login sessions from the virtual process filesystem (`who [-H]`).
143. **`w`**: Show who is logged on, system uptime, load averages, and active session processes (`w [-h]`).
144. **`base32`**: Encode or decode files or standard input using standard RFC 4648 Base32 (`base32 [-d] [FILE]`).
145. **`chown`**: Change file owner and group associations (`chown [-R] [-v] USER[:GROUP] FILE...`).
146. **`chmod`**: Change file mode permissions bits and access rights (`chmod [-R] [-v] MODE FILE...`).
147. **`host`**: Look up IP addresses and domain names using local host definitions and DNS queries (`host [-t TYPE] NAME [SERVER]`).
148. **`unlink`**: Call the unlink system call directly to remove a single specified file (`unlink FILE`).
149. **`truncate`**: Shrink or extend the size of a file to a specified byte length (`truncate [-s SIZE] [-c] FILE...`).
150. **`usleep`**: Pause program execution for a specified duration in microseconds (`usleep MICROSECONDS`).
151. **`pathchk`**: Validate whether file pathnames are portable and conform to POSIX path and component limits (`pathchk [-p] [-P] PATH...`).
152. **`reset`**: Reinitialize terminal modes, restore text attributes, and clear the terminal screen (`reset`).
153. **`column`**: Columnate lists and format text streams or files into aligned tables (`column [-t] [-s DELIM] [FILE...]`).
154. **`users`**: Print the login names of currently logged-in users space-separated (`users`).
155. **`chgrp`**: Change group ownership of files and directories (`chgrp [-R] [-v] GROUP FILE...`).
156. **`ln`**: Create hard or symbolic links to target files (`ln [-s] [-f] [-v] TARGET LINK_NAME`).
157. **`sum`**: Compute 16-bit checksum and block count of files using BSD or System V algorithms (`sum [-r | -s] [FILE...]`).
158. **`dd`**: Copy and convert raw data blocks between files or streams with block counts and offsets (`dd [if=FILE] [of=FILE] [bs=BYTES] [count=N] [skip=N] [seek=N]`).
159. **`size`**: Inspect and display ELF binary section and segment sizes (`size [-d | -x] [FILE...]`).
160. **`lsmod`**: Show status and list of loaded kernel subsystems, filesystems, and device drivers (`lsmod`).
161. **`modinfo`**: Display metadata, descriptions, authorship, and licensing for kernel modules (`modinfo [-F field] MODULE...`).
162. **`getent`**: Query administrative databases including user accounts, groups, hosts, and network services (`getent DATABASE [KEY...]`).
163. **`join`**: Relational join on common key fields of two sorted files or streams (`join [-1 FIELD] [-2 FIELD] [-t CHAR] FILE1 FILE2`).
164. **`look`**: Search and display lines beginning with a given prefix in sorted files or system databases (`look [-f] PREFIX [FILE]`).
165. **`renice`**: Alter scheduling priority and niceness of running processes (`renice [-n] PRIORITY [[-p] PID...]`).
166. **`file`**: Determine file type and format via magic bytes and header inspection (`file [-b] [FILE...]`).
167. **`readelf`**: Display detailed internal structure and headers of ELF binaries (`readelf [-h] [-l] [-S] [-a] FILE`).
168. **`tac`**: Concatenate and output lines of files or standard input in reverse order (`tac [FILE...]`).
169. **`pgrep`**: Search for active processes matching name patterns or exact command strings (`pgrep [-l] [-x] PATTERN`).
170. **`pkill`**: Signal processes matching specified process names or patterns (`pkill [-SIGNAL] [-e] PATTERN`).
171. **`shred`**: Securely overwrite and destroy files to prevent recovery (`shred [-u] [-z] [-n N] FILE...`).
172. **`sed`**: Stream editor supporting `-n`, `-e`, atomic in-place `-i` editing, line deletion/printing (`d`, `p`), and regex/literal substitutions (`s/PAT/REPL/[gp]`).
173. **`lscpu`**: Display live Xtensa LX7 CPU architecture, clock speed, SMP/PMS status, and memory hierarchy from `/proc` and `/sys`.
174. **`useradd`**: Create new POSIX user accounts in `/etc/passwd` and `/etc/group` with locked initial credentials (`:!:`), automatic UID/GID allocation (`>= 1000`), and home directory provisioning (`useradd [-m] [-u UID] [-s SHELL] USER`).
175. **`flock`**: Acquire shared or exclusive kernel advisory file locks around command execution (`flock [-s | -x] [-n] LOCKFILE COMMAND [ARGS...]`).
176. **`userdel`**: Remove user accounts from `/etc/passwd` and `/etc/group`, optionally purging home directories (`userdel [-r] USER`).
177. **`groupadd`**: Register new POSIX groups in `/etc/group` with explicit or automatic GID assignment (`groupadd [-g GID] GROUP`).
178. **`systemctl`**: Micro-Systemd control client inspecting and managing declarative `.service` units (`systemctl [list-units | status | start | stop | restart | reload | enable | disable | is-active | daemon-reload] [UNIT]`).
179. **`journalctl`**: Query and filter kernel (`klog`), system (`/var/log/messages`), and per-unit service logs (`journalctl [-b] [-k] [-u UNIT] [-n LINES] [--no-pager]`).
180. **`hostnamectl`**: Inspect or update system hostname, chassis, kernel, and OS release metadata (`hostnamectl [status | set-hostname NAME]`).
181. **`timedatectl`**: Inspect or configure system UTC clock, RTC synchronization status, and `/etc/timezone` (`timedatectl [status | set-time EPOCH | set-timezone TZ]`).
182. **`localectl`**: Inspect or configure system locale variables in `/etc/locale.conf` (`localectl [status | set-locale LANG=VAL]`).
183. **`systemd-tmpfiles`**: Create, clean, and set permissions on volatile directories and files declared in `/etc/tmpfiles.d/*.conf` (`systemd-tmpfiles [--create] [--clean]`).
184. **`systemd-analyze`**: Report kernel/userspace boot milestone durations and per-service startup latencies (`systemd-analyze [time | blame]`).
185. **`coredumpctl`**: List, inspect register frames (`PC`, `EXCVADDR`, `SP`, `CAUSE`, `SIG`), or clear persisted NOR flash `ECDP` userland crash records (`coredumpctl [list | info [SEQ|PID] | clear]`).
186. **`printf`**: Format and print arguments according to POSIX `%s`, `%d`/`%i`, `%u`, `%x`/`%X`, `%o`, `%c` specifiers and backslash escapes (`printf FORMAT [ARG...]`).
187. **`rmdir`**: Remove empty directories with optional parent chain pruning (`rmdir [-p] DIR...`).
188. **`install`**: Copy files or create directories while setting permission modes and ownership (`install [-d] [-m MODE] [-o UID] [-g GID] SRC... DST`).
189. **`stty`**: Report terminal line discipline settings and dimensions (`stty [-a | size]`).
190. **`sha256sum`**: Compute or verify SHA-256 cryptographic file digests (`sha256sum [-c] [FILE...]`).
191. **`md5sum`**: Compute or verify RFC 1321 MD5 128-bit file digests (`md5sum [-c] [FILE...]`).
192. **`login`**: Authenticate user credentials against `/etc/passwd`, record login session in `/var/log/wtmp`, and launch user shell (`login [USERNAME]`).
193. **`usermod`**: Modify existing POSIX account shell, home directory, UID/GID, GECOS, or lock/unlock status (`usermod [-s SHELL] [-d HOME] [-u UID] [-g GID] [-c COMMENT] [-L | -U] USER`).
194. **`groupdel`**: Remove a POSIX group entry from `/etc/group` (`groupdel GROUP`).
195. **`chpasswd`**: Batch-update user passwords from `user:password` standard input lines via kernel PBKDF2-HMAC-SHA256 (`chpasswd`).
196. **`nologin`**: Politely refuse interactive login for disabled system accounts, printing `/etc/nologin.txt` if present (`nologin`).
197. **`last`**: Display user login and failed login (`lastb`) audit history from `/var/log/wtmp` and `/var/log/btmp` (`last [-n N]`).
198. **`pstree`**: Display running processes as a parent-child hierarchy tree (`pstree [-p]`).
199. **`pidof`**: Find the process IDs of running programs by name (`pidof [-s] NAME...`).
200. **`killall`**: Send signals to all running processes matching an executable name (`killall [-s SIG | -SIG] [-v] NAME...`).
201. **`pmap`**: Report PSRAM-Exec `ITEXT`, `UDATA`, and `[stack]` memory map of a process from `/proc/<pid>/maps` (`pmap PID...`).
202. **`pwdx`**: Report current working directory of running processes via `/proc/<pid>/cwd` (`pwdx PID...`).
203. **`findmnt`**: Display mounted filesystems in tabular tree view with target/fstype filters (`findmnt [-t FSTYPE] [TARGET]`).
204. **`mountpoint`**: Test whether a directory is an active VFS mount point (`mountpoint [-q] PATH`).
205. **`lsblk`**: List NOR flash partitions and mounted storage devices from `/proc/partitions` and `/proc/mounts` (`lsblk`).
206. **`lslocks`**: List active kernel advisory `flock` file locks from `/proc/locks` (`lslocks`).
207. **`uuidgen`**: Generate RFC 4122 version-4 random UUIDs using hardware TRNG entropy from `/dev/urandom` (`uuidgen`).
208. **`ss`**: Dump active TCP and UDP socket endpoints and states (`ss [-t] [-u] [-l] [-a] [-n]`).
209. **`gzip`**: RFC 1952 GZIP + RFC 1951 DEFLATE LZ77 compressor and decompressor (`gunzip`, `zcat` symlinks supported) (`gzip [-d] [-c] [-k] [-f] [FILE...]`).
210. **`awk`**: Pattern scanning and field processing language supporting `-F`, `-v`, `BEGIN`/`END`, regex/relational guards, `$0..$NF`/`NR`/`NF`, arithmetic accumulators, and `print` (`awk [-F SEP] [-v VAR=VAL] 'PROGRAM' [FILE...]`).
211. **`sdread`**: Diagnostic file reader that prints each read byte count and stops at the first error with its offset (`sdread FILE`).
212. **`sdbench`**: Hashed microSD/FAT32 read-throughput benchmark (`sdbench PATH [CHUNK]`), reporting elapsed time and a data hash so early or repeated reads cannot inflate the number.
213. **`netmon`**: Diagnostic sampler that prints `/proc/net/diag` at a fixed interval (`netmon`), used to see whether the net task is still advancing during a stall.
214. **`rns`**: Reticulum node status and manual announce tool (`rns status|announce|allow ...`), printing identity and destination hashes separately.
215. **`fbdraw`**: Reference client for the shared framebuffer using `embedded-graphics` primitives and text, then presenting the frame (`fbdraw`).
216. **`fbanim`**: Framebuffer animation benchmark drawing a moving 32x32 block into the mapped PSRAM frame and presenting only its 32-row band (`fbanim [FRAMES]`, default 120).
217. **`ptytest`**: End-to-end pseudoterminal probe covering line editing, `isatty`, and raw-mode behaviour through `/dev/ptmx` (`ptytest`).
218. **`clock`**: Prints the current clock time in a box drawn with the panel font's block and box glyphs (`clock`).
219. **`sdprobe`**: Userland microSD SPI bring-up probe speaking CMD0/CMD8/ACMD41 over `/dev/spi0` and `/dev/gpio` without the kernel driver or filesystem (`sdprobe`).
220. **`button`**: Reads the onboard BOOT button through `/dev/btn0`, reporting the driver's press count and state (`button`).
221. **`lcd`**: Panel bring-up utility for the `/dev/lcd0` node (`lcd info|...`); on this board the CO5300 drive lives behind the framebuffer path.
222. **`led`**: Sets the WS2812B bead through `/dev/rgb0` (`led <RRGGBB>|status`); not initialised on this board because GPIO 38 is the panel's QSPI data lane.
223. **`haptic`**: Drives the DRV2605 haptic amplifier through `/dev/haptic0` (`haptic tap|play N|stop|status`).
224. **`touchpad`**: Queries the CST9220 touch controller through `/dev/touch0` (`touchpad status|clear|last`), reporting chip info, counters and the last decoded point.
225. **`gbc`**: Game Boy / Game Boy Color emulator running a vendored Rust port of gnuboy in userland (`gbc <rom.gbc> [frames]`); loads the ROM from any VFS path into the PSRAM heap, renders 160x144 at 2x top-aligned as a 320x288 image, and maps both `/dev/touch0` points to the Game Boy pad simultaneously, so a direction and A or B can be held together. Emulation runs on the second core; each finished frame goes through `FBIO_SUBMIT_INDEXED` to a kernel task on the first core, which looks up the colours and streams it to the panel while the next frame is emulated into a second buffer. The Rust core matched C gnuboy pixel-for-pixel over 180,000 host frames of random input before the sprite-priority correction; it now follows the hardware rule that a higher-priority sprite hidden by the background still masks lower-priority sprites, where C gnuboy lets the lower sprite show through, and host picture tests compare it against a separate per-pixel hardware-rule renderer. While it runs, `gbc` owns the glass through `/dev/glass` (`GLASS_GRAPHICS` with its own margin layout, so it is refused from a non-root login in another session) and holds a `WLAN_PARK` request on `/dev/wlan0` that parks Wi-Fi, Reticulum, the network stack, GNSS and the status strip, leaving BLE up, until it exits or is reaped. Its layout hides the lower two buttons of each side margin and the bottom strip and labels the right margin's second and third buttons SEL (Select) and STRT (Start); it draws TinyDesk's Game Boy control cluster on the lower glass itself with `GLASS_BLIT` (an upright 148-pixel violet-outlined d-pad and two 74-pixel A/B circles with Lumen arrows and letters, with the matching 94-pixel d-pad and 111-pixel A/B touch discs), decoding a 1,916-byte run-length image that `tools/gbc_pad_image.py` generates from `userland/apps/src/gamepad_geom.rs` into `userland/apps/src/gbc_pad_image.rs`; and it gives one haptic tap through `/dev/haptic0` per newly pressed d-pad, A, B, Select, Start, Hold, LOAD or volume button, including a second finger arriving while another control is held. The power key arrives as `KEY_POWER` on `/dev/input/event0`. It also mixes the four APU channels to stereo 48 kHz PCM in `vendor/gnuboy/src/sound.rs` and writes each frame's samples to `/dev/snd0`, the kernel's MAX98357A I2S speaker driver, which plays through the AXP2101 BLDO2 speaker rail from a 32 KB PSRAM ring into a heap-allocated 16368-byte internal-SRAM circular DMA buffer of four 4092-byte descriptors, with a linear resampler steered by the smoothed ring fill level absorbing producer drift; an earlier build was audible with good tone quality but popped and crackled; the operator tested the final performance build on 2026-12-18 and reported no frame dips, judging the optimization sufficient. On the watch, 4,200 frames of the Zelda DX intro and title ran in 70.3 s, 59.7 fps, which is the Game Boy's own rate, and all were shown; after the first two seconds, emulation averaged 7.4 to 14.2 ms per frame over each 120 frames, and sending 5.1 ms. gnuboy state, WRAM, VRAM and both frame buffers are allocated from the internal-SRAM pool while the ROM, cart RAM and palette lists stay in PSRAM. The `stats` mode also prints `double_speed` and the sender's TE figures (`wake_avg_us`, `wake_max_us`, `te_timeouts`, `te_start_max_us`). On 2026-12-18 the operator reported that the TE-gated build fixed Zelda DX's map-scroll tearing and that audio sounded good, with a small flicker still visible while the menu fades away on close (since fixed, see section 9), and that Harry Potter and the Sorcerer's Stone was not keeping frame rate; that ROM, like Zelda DX, switches the CPU into CGB double speed, so it executes about 14,400 guest instructions a frame instead of about half that. The core was reworked to cut interpreter, sound and renderer cost: one cached `irq_take` flag replaces the per-instruction interrupt test, HALT skips whole hardware batches, the ALU opcode arms fold to one indexed dispatch, the sound mixers step length, envelope and sweep counters inline instead of calling a helper per sample, tile rows expand through 256-entry spread tables, and the PPU's sprite and priority scans are out of line so `lcd_renderline` shrank from 6.0 to 1.7 KB. A first round also raised the hardware update batch from the original 8 cycles to 16 in single-speed and 64 in double-speed mode; that image (sha256 `974f3f236125efc7a5e520caa17e06ae601f8eb97d3346de9535a67098bb1237`) measured `emu_avg_us` 11988 over 600 `hp_stone` frames with `over` 3, and 13157 us for Zelda DX with `over` 3, but the operator then reported the bottom of the Sorcerer's Stone screen glitchy on it and audio still popping as if underrunning. A 1200-frame host comparison showed the enlarged batch changes emulated timing: 243 of 1200 frames differed from the 8-cycle batch, falling to 40 when only the LCD update kept 8-cycle granularity, so the timer and LCD updates are back on the original 8-cycle batch in both CPU modes (the batch-64 speedup is gone), the one-instruction EI delay is restored, and the timer rate shift is cached on the CPU and rebuilt on TAC writes and state loads. With that, the core produces byte-identical audio and identical frame hashes to the pre-optimization core over 400 host frames of both games and the host suite is 698/698 (1 skip); the image (2,827,040 bytes, sha256 `bec8f31d3ccf27243df5e2e681ea0734a11c0d71144ace49265795f87ce4d162`) measured 600 `hp_stone` frames at `emu_avg_us` 13563, `over` 36 of 600, `te_timeouts` 0. The largest single cost turned out to be outside the core: esp-hal's PSRAM setup halved the instruction cache to 16 KB, and the vendored copy now keeps it at 32 KB. On the same core and ROMs, 2,000 `hp_stone` frames went from `emu_avg_us` 15379 with `over` 988 to 11943 with `over` 5, and 2,000 Zelda DX frames from 12796 with `over` 198 to 10395 with `over` 0. On 2026-12-19 the operator found Zelda DX's speed good and Harry Potter and the Sorcerer's Stone much faster though not perfect. Since 2026-12-22, register reads other than DIV, TIMA and the sound registers, and CGB palette writes, skip the hardware catch-up when no event is due. Aladdin's intro polls STAT and rewrites the palette on about 110 lines a frame, and this took it from 85% speed to full speed (18.5 to 15.2 ms of emulation per frame over 1,800 frames), with output byte-identical on the host. Reading the CGB palette data registers BCPD and OCPD returns palette memory at the selected index, so after an auto-incrementing write it gives the next byte; Alice in Wonderland fades by reading its colours back, and before this its intro fades flashed through unrelated colours and its title screen kept wrong ones.
226. **`files`**: File launcher app (`files [--pick] [path]`), drawing a 320x400 launcher on the framebuffer with Lumen 2x: a location bar with a green `selected/total` counter, a violet divider, single-line directory entries at one 20 px 2x Lumen cell each, 18 visible (directories first, alphabetical), a 20 px green selection bar and a right-hand scrollbar. A selected label that does not fit waits 1 s at the start, scrolls left at 40 px/s until its end is visible, holds 1 s, snaps back to the start and waits 1 s again before the next pass. It sets its margin layout (PgUp/PgDn on the right column and Up/Enter/Quit on the bottom strip) and holds graphics through `/dev/glass`, and reads its keys from `/dev/input/event0`, sleeping in `INPUT_IOC_WAIT` between marquee steps; the status strip, Wi-Fi and SSH keep running while it is open. Up/down move one row, PgUp/PgDn page by eighteen rows, Up returns to the parent folder, Enter opens the selected directory, Enter on a file opens it with its default application through `xdg-open` (Files waits underneath, gets the glass back when the application exits, and rereads the folder keeping the selection), and Quit or the power key exits and gives the glass back. Going up from the SD card root opens a virtual storage root whose list carries one entry, `Filesystem`, which opens the filesystem root `/`; the SD card is reached under `/mnt/sd` through the filesystem tree. The location bar shows `/` at the virtual root, `Filesystem` at `/`, and relative paths below `/`. A path naming a file opens its folder with that file selected. With `--pick` it is a file chooser in the manner of `zenity --file-selection`: Enter on a file prints its full path on stdout and exits 0, while Quit or the power key exits 1, so a script can write `rom=$(files --pick /mnt/sd/media)`; its diagnostics go to stderr so they never land in a captured path.
227. **`launcher`**: App-grid launcher (`launcher`), building its grid the way a freedesktop desktop does and drawing it as 3x3 pages on the 320x400 framebuffer: nine 64x64 Tabler outline icons at 1x with no tile background or border, tinted selection green (`0x07E0`), each with a white 2x Lumen label beneath it, and no selector. Every desktop entry in `/usr/share/applications` with `Type=Application` and without `NoDisplay=true` or `Hidden=true` becomes an icon, labelled with its `Name` in capitals and drawn from `/usr/share/icons/hicolor/64x64/apps/<Icon>.pgm`, an 8-bit binary PGM coverage map that the launcher rounds to four levels of green (PGM rather than freedesktop's PNG, so the watch needs no decoder). The order is one desktop-file id per line in `/etc/xdg/launcher.order` if it exists, else the image's `/usr/share/applications/launcher.order`; ids that are listed but not installed are skipped, and installed apps the file does not list follow, sorted by name. The image's order gives the same 36 icons on four pages as before: FILES/GBC/CLOCK/MUSIC/NOTES/CONSOLE/CONFIG/CALC/DATE, WEATHER/CAMERA/RADIO/TIMER/PHOTOS/MAIL/MAPS/WEB/VIDEO, VOICE/ALARM/LIGHT/BATTERY/WIFI/BLE/GPS/HEALTH/STEPS, and GAMES/NEWS/README/SYSTEM/STORAGE/NETWORK/RADAR/LOCK/ABOUT. Thirty-three of them are placeholder desktop entries without an `Exec` line (`X-Espresso-Placeholder=true`), and tapping one does nothing. The right margin's up and down arrows scroll by one row and its PgUp/PgDn buttons jump a page, with the row and page counts following the number of apps, while the bottom strip's Quit exits. It runs as the boot home screen from `/etc/services.d/launcher.service` (seeded and enabled in `/etc/services.conf` on first boot), joins seat0 with `GLASS_SETCTTY`, sets its margin layout (PgUp/PgDn on the right column and Up/Enter/Quit on the bottom strip) and holds graphics through `/dev/glass`, leaving the status strip, GNSS and Wi-Fi running, and reads margin keys and icon taps from `/dev/input/event0`; the bottom strip's Quit exits to the panel console, and the panel shell stays alive as a fallback. Tapping an icon with an `Exec` line fires a haptic tap from the launcher's own `HAPTIC_IOC_TAP`, removes the line's field codes as there is no file, starts the program from `/bin` and waits for it; the program inherits the launcher's seat0 foreground group, so its graphics claim owns the glass, and when it exits the glass returns to the launcher, which redraws its current page. FILES runs `files` (`files.desktop`), BLE runs `bluetooth` (`ble.desktop`) and GBC runs the `#!/bin/sh` script `gbc-menu` (`gbc-menu.desktop`). It can still be started manually from any console, and `systemctl restart launcher` from a root console rereads the desktop entries and the order.
228. **`gbc-menu`**: Shell script (`userland/scripts/gbc-menu`, a `#!/bin/sh` script run by name) that chooses a Game Boy ROM with `files --pick`, starting at `/mnt/sd/media`, plays it with `gbc`, and reopens the picker on that ROM when the game exits; Quit in the picker ends the menu. The Launcher's GBC icon runs it. Scripts in `userland/scripts/` are embedded by `kernel/build.rs` and installed into `/bin` through the same verified path as the binaries, so an edited script replaces the copy on the watch at the next flash.
229. **`bluetooth`**: Bluetooth settings on the glass (`bluetooth`), opened by the Launcher's BLE icon. It shows the link state, peer, encryption and pairing, scans for up to 20 s, lists the devices seen with name, address and signal strength, and connects, disconnects or, after a confirmation, forgets the paired keyboard. It reads `BLE_INFO` and `BLE_SEEN_LIST` from `/dev/ble0` four times a second and redraws only the rows that changed. The Auto-connect switch is the kernel's keyboard watch (`ble watch`): the app pauses it while you scan or connect, and Disconnect turns it off so the keyboard is not reconnected within five seconds; the next Connect turns it back on, as does a reboot. The right margin moves the selection, Enter connects or disconnects and Quit leaves. The widgets come from `userland/apps/src/ui.rs`.
229. **`xdg-open`**: Opens a file with its default application (`xdg-open FILE`), as xdg-utils does: the type is `inode/directory` for a folder or what `/etc/mime.types` gives the extension, the application is the first installed desktop file in `/usr/share/applications` that `~/.config/mimeapps.list`, `/etc/xdg/mimeapps.list` or `/usr/share/applications/mimeapps.list` names for that type, and its `Exec` line, with `%f`/`%F`/`%u`/`%U` replaced by the path, is started and waited for. Exit status is the application's, or 1 for bad usage, 2 for a missing file, 3 when no application handles the type and 4 when it cannot be started. The image installs `gbc.desktop` (Game Boy ROMs) and `files.desktop` (folders); with no file, as when the Launcher starts an app, `%f`/`%F`/`%u`/`%U` are removed.

---

## 6. The Shells — Prompts, Redirection, Pipes & Sessions

### System Prompts
- Serial Console (`/bin/sh`): `esp32s3:~$` — `hostname:cwd$`, with `~` standing for `/`.
- SSH Session (`/bin/sh` over SSH): `root@esp32s3:~$` — `user@hostname:cwd$` once an account has authenticated.
- Panel (`seat0`, `/bin/sh`): the same prompt as the serial console, on the watch's own glass, typed on the paired BLE keyboard.
- Reticulum (`rnsh`, interactive): the same prompt over the link, on an attached pseudoterminal.
- The prompt is green and the typed text is not: `\x1b[32m` opens it and `\x1b[0m` closes it, which is nine bytes and zero screen cells.

### Redirection
Input, output, and error redirection uses `<` (stdin), `>` (truncate stdout), `>>` (append stdout), `2>` (stderr to file), and `2>&1` (merge stderr into stdout), modifying child file descriptor mappings on `spawn`.

Example:
```bash
echo "Server active" > /tmp/log.txt
cat /tmp/log.txt
```

### Pipes
Pipes connect standard output of one process to standard input of the next using `|`.

Example:
```bash
/bin/ps | /bin/cat
/bin/echo "Test string" | /bin/sha256
```

### Session Management
Each serial or SSH connection runs an isolated session (`SessionChannel`) with dedicated file descriptors and working directory. Disconnecting frees file descriptors and sweeps associated child processes.

### Userland programs (`/bin`)

See the full 210-binary list in §5. Selected usage:

```text
esp32s3:~$ /bin/echo hola mundo | /bin/cat
hola mundo
esp32s3:~$ /bin/ls /bin | /bin/cat
esp32s3:~$ sha256 hello           # 2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824
esp32s3:~$ wifi connect "My Home Net" "password"
esp32s3:~$ free
            total         used         free
heap      7471104       171312      7299792
slots          32            0           32
```

---

## 7. Repository Structure

```text
EspressoOS/
├── .cargo/
│   └── config.toml          # Xtensa target config and espflash runner setup
├── bootloader/              # Second-stage bootloader skeleton (future phase)
├── docs/
│   └── ARCHITECTURE.md      # How the glass, apps, input and shell scripts fit together
├── kernel/                  # EspressoOS Kernel crate
│   ├── build.rs             # Build script: compiles & compacts 228 userland ELFs + ESPF fixup tables
│   ├── src/
│   │   ├── arch/xtensa/     # Context switch, ISR vectors, and SYSTIMER driver
│   │   ├── drivers/         # Drivers: gpio, uart, i2c, spi, crypto, flash, settings, power, ble (ble_hci, att, smp), wifi, ssh
│   │   ├── fs/              # Filesystems: espfs, ramfs, procfs, sysfs, littlefs, elf.rs
│   │   ├── mm/              # Memory management: heap, psram_exec (slots), mpu (pms)
│   │   ├── ota/             # OTA A/B partition management
│   │   ├── scheduler/       # Multitasking scheduler, tasks, Round-Robin policy, processes
│   │   ├── shell/           # Kernel fallback shell module
│   │   ├── syscall/         # Syscall table (0..50), handlers, and trap dispatch
│   │   ├── vfs/             # Virtual File System: inodes, devfs, pipes, sockets, mounts
│   │   ├── coredump.rs      # Persistent 64-byte ECDP + CRC32 userland fault coredump recorder
│   │   ├── klog.rs          # 4 KB circular kernel diagnostic ring buffer
│   │   ├── main.rs          # Kernel entry point and boot sequencer
│   │   ├── prelude.rs       # Memory layout, system constants, and prelude imports
│   │   └── session.rs       # Session channels (UART / SSH)
│   └── Cargo.toml
├── tools/                   # Partition and font tools, boot_soak.py (repeated hard-reset boot test), smp_stress.py (repeated shell-command stress test), gameboy_accuracy.py (scores the Game Boy core against public test ROMs), file_launcher_mockup.py (renders the Files app mockup), launcher_mockup.py (renders the Launcher app icon-grid mockup), launcher_icons.py (renders the Tabler outline icons named by the desktop entries' `Icon=` keys into the 64x64 PGM icon files under `userland/share/`; `--check` validates them), tabler_raster.py (rasterises Tabler SVG icons), tabler-icons/ (vendored Tabler outline SVGs), gbc_pad_image.py (generates gbc's run-length Game Boy control cluster from the kernel's gamepad geometry), and tests/ (738 host unit tests)
├── userland/                # no_std userland workspace (executes from PSRAM)
│   ├── apps/src/bin/        # Source code for 228 userland binaries (/bin/*)
│   ├── apps/src/            # Shared modules: glass_input.rs (glass client), gamepad_geom.rs and the generated gbc_pad_image.rs
│   ├── libc/                # Userland base library: _start, syscall wrappers, allocator
│   ├── scripts/             # Shell scripts installed into /bin beside the binaries (gbc-menu)
│   ├── share/               # Data files installed at the paths they mirror: /etc/mime.types, /usr/share/applications (desktop entries, the default mimeapps.list and launcher.order) and /usr/share/icons/hicolor/64x64/apps (the Launcher's PGM icons)
│   └── Cargo.toml
├── Cargo.lock               # Cargo workspace lockfile
├── Cargo.toml               # Main Cargo workspace manifest
├── espflash.toml            # Flash size (16MB) and partition table configuration
├── LICENSE                  # GNU GPL v3 (see THIRD_PARTY.md for notices)
├── partitions.csv           # 16 MB flash partition layout table
└── rust-toolchain.toml      # Toolchain configuration (esp channel)
```

---

## 8. Memory Map & Partition Table

### 16 MB Flash Memory Layout
Flash layout defined in `kernel/src/prelude.rs` and `partitions.csv`:

```text
0x00000000 - 0x00007FFF : Bootloader (32 KB, NOT written by this tree's build)
0x00008000 - 0x00008FFF : Partition table (4 KB, this project's partitions.bin)
0x00009000 - 0x0000EFFF : nvs          (24 KB)  one record per sector: EWC1 Wi-Fi, ESHK host key
                                                 seed, ERNS Reticulum identity, ERAL allow list
                                                 (sector blank), ERPK peer
                                                 keys, ESET settings incl. the BLE bond
0x0000F000 - 0x00010FFF : otadata      ( 8 KB)
0x00011000 - 0x0001FFFF : littlefs     (60 KB)  mounted at /mnt/lfs
0x00020000 - 0x0041FFFF : factory      (4 MB)   the kernel image
0x00420000 - 0x0081FFFF : ota_0        (4 MB)   second slot
0x00820000 - 0x00FEFFFF : fs           (~7.8 MB) espfs, mounted at /
0x00FF0000 - 0x00FFFFFF : coredump     (64 KB)
```

`partitions.csv` declares seven partitions, including the 60 KB `littlefs` partition at `0x11000` between `otadata` and `factory` (type `data`, subtype `littlefs` 0x83), matching `layout::AUX_LFS_OFFSET`/`AUX_LFS_SIZE`.

### SRAM and PSRAM Memory Layout
- **Internal SRAM (512 KB)**: 128 KB allocated to internal kernel heap; remainder used for system stack and vendor Wi-Fi/Bluetooth buffers.
- **External QUAD PSRAM (8 MB)**:
  - ~6 MB dedicated to dynamic kernel heap.
  - 2 MB reserved for userland execution pool (`psram_exec`):
    - Executable text mapping on instruction bus: `0x43800000` (1.375 MB).
    - Data mapping directly above the text region (625 KB).
    - 32 slots of 48 KB text + 16 KB data.

---

## 9. Known Issues & Technical Debt

### Current state on this board

These describe the board as it is today, not as it once was, and each was established by running it. One is a record of a defect that is now fixed, kept because the wrong version of it stood here for a day and the correction is the useful part.

1. **Fixed: nothing ever idled.** This entry used to say the systimer tick was serviced once and stopped. That was wrong twice over: the tick has always run at 100 Hz, and the files that would have disproved the claim — `/proc/interrupts` and `/proc/stat` — were fabricated from uptime, so they printed a healthy scheduler regardless of the truth. Both now report measured counters, and with them the real defect was visible: five kernel tasks (`heartbeat`, `net`, `panel`, `init`, console `sh`) waited by looping on `uptime_ms()` and `yield_now()`, which keeps a task runnable, so the ready queue never emptied and the idle task never ran. All five now block on a real deadline (`scheduler::sleep_ms`, woken by the tick), the shell sleeps instead of spinning on an empty read, and userland gained `Sleep (50)`, because `libc::sleep_ms` had the same defect and no way to fix it from outside the kernel. Measured before and after on the same board: 33,400 → 545 context switches per second, `idle_ticks` 0 → 99.8% of ticks, with the tick itself unchanged at 100 Hz and preemption still verified by the spinning-task test.
2. **Fixed: a scan no longer blocks the machine from idling.** Both scan callers used to poll. The kernel builtin spun on `scan_state()` with `yield_now()`, and `/bin/wifi` waited by calling `yield_now()` a hardcoded 80,000 times, which is a delay written by guesswork whose length depended on the scheduler rather than the clock. A scan could therefore leave `/proc/loadavg` at 6 and `idle_ticks` frozen until reset. Completion now signals an event: the net task, which is where the result actually lands, calls `scheduler::wake_event`, and the caller blocks on `scheduler::wait_event_timeout`, armed with a generation counter read before the request so a scan that finishes early is reported instead of awaited. `/bin/wifi` sleeps 50 ms between polls. Measured after a scan and a background job on an otherwise idle console: 99.9% of ticks on the idle task and 545 context switches per second, which is the same as with no scan at all.
3. **Fixed: waking a task no longer requests a reschedule.** The idle work added `set_need_resched()` to `unblock_task`, reasoning that a woken task otherwise waits for the current slice to expire. It wedged the machine: `/bin/sh` and the child it had just run both ended up permanently `ready`, neither able to finish, with the child showing ~1000 bytes of stack used so it had never really run, and the scheduler printing `current was N but the CPU is on M's stack - correcting` while `sched_repaired` climbed. Removing that one line removed the wedge across repeated commands, `wifi scan` and backgrounded jobs, with `sched_repaired` back to 0 and idleness unchanged. The mechanism joining the two is not proven; what is established is that the line is the difference, and both the sequence and the counter to watch are recorded in `kernel/src/scheduler/mod.rs`.

4. **Drawing works, the redraw is incremental, and userland draws into the shared frame.** `embedded-graphics` primitives render correctly and the console uses them: a scene draws in 29 ms with direct mapped writes (17 ms clear, 9 ms shapes, 3 ms text) and presents in 18 ms, and a full-frame present over DMA is **18 ms** at 80 MHz (down from 32–33 ms at 40 MHz and 43–44 ms through the old FIFO loop). DMA goes through a 25 KB internal-DRAM staging buffer per chunk with 32-bit staging copies because a direct DMA from the PSRAM framebuffer hangs on this board. The frame is shared with userland: `FBIO_MAP` returns its PSRAM address and `libfb` writes pixels straight into it with no per-row syscall or copy, and `FBIO_PRESENT_BAND` pushes one horizontal band. The console keeps a shadow of the visible grid and a framebuffer generation counter: a redraw composes only rows whose text or colour changed and presents just those rows as a windowed band (`co5300::present_band`), which took keystrokes from 78–123 ms to **2–3 ms**; a full repaint happens on first paint or when another client has presented to the framebuffer. `fbanim`, a moving 32x32 block pushed as a 32-row band, measured **120 frames in 122 ms (~983 fps)** on the watch.
5. **Fixed: a driven pin's readback now waits for the pad to settle.** GPIO 37 is the panel's reset line and has an RC load: measured on this board, its pad takes about 90 to 130 consecutive reads to follow the output latch, while pins 38 and 40 follow immediately. A tight drive-then-read self-test therefore read GPIO 37 as stuck high even though the pad was driving low; the reader was reading the pad correctly, just before it had settled. `gpio::read` now waits a bounded number of reads for a driven pad to match its latch and still returns the real pad state if it never does, so a genuinely stuck pad stays visible. The self-test in `co5300_bb::pin_selftest` now gets the correct answer without a separate delay.
6. **Both on-board time parts are now driven.** The MIA-M10Q on UART1 is read by `drivers::gnss` once BLDO1 is raised to 3.3 V, and the PCF85063A at `0x51` is read at boot and written back once a minute by `drivers::pcf85063a`. Wall time survives a boot with no network, and GPS outranks SNTP when it has a fix. The clock ladder that ranks them (`drivers::clock`) gained `Source::Rtc` at the bottom and moved the three existing ranks up by one.
7. **Fixed: the littlefs region is in the partition table.** The 60 KB region at `0x11000` between `otadata` and `factory` was previously only claimed by the kernel's layout constants; it is now a `littlefs` data partition row in `partitions.csv` (type `data`, subtype `littlefs` 0x83), visible to partition tooling and still matching `layout::AUX_LFS_OFFSET`/`AUX_LFS_SIZE`.
8. **Game Boy audio can still pop on the occasional slow frame.** The driver plays a 32 KB PSRAM ring through a 16368-byte internal-SRAM circular DMA buffer of four 4092-byte descriptors at priority 40, resampling by ring fill level, so a frame that overruns its budget delays the next write and can drain the ring. With the instruction cache at 32 KB the operator's Harry Potter and the Sorcerer's Stone session ran short on 165 of 6,393 refills (2.6%), against 1,091 of 2,469 (44%) the same day before the change, and a Zelda DX session on 24 of 4,922 (0.5%). In scripted runs `hp_stone` still has a few slow frames, the longest about 37 ms, and drops some audio (0.5 s in a 600-frame run, 0.9 s in a 2,000-frame run); neither has been diagnosed.
9. **Fixed: the picture no longer flickers while the Zelda DX menu closes.** `gbc` hands the sender three addresses for each frame: pixels, palettes and the palette choice of each row. The last was an array inside the `Frame` struct, so `swap_frame` exchanged its contents in place and the sender read the next frame's choices instead. That is harmless while every row uses the first palette, but a fade rewrites the palettes constantly, and a host replay of the menu closing gave three fully white frames among the correct ones. The row table now has its own heap allocation, so its address stays with its picture, and the `sent_frame` host test fails without that. The operator confirmed the fix on the watch on 2026-12-19.
10. **The Game Boy core is as accurate as full speed allows, not cycle accurate.** `python3 tools/gameboy_accuracy.py` scores it on the host against a public collection of hardware test ROMs, which it downloads on first use; `--save` and `--against` list what an edit changed. On 2026-12-19 the score went from 1,247 to 1,639 of 4,210 tests by correcting MBC1 and MBC2 banking, the window's line counter, sprite priority with LCDC bit 0 clear, the LCD-off picture, HALT with an interrupt already waiting, unused register bits and the MBC3 clock rate. On 2026-12-20 a register-level rewrite of the APU on the DIV-APU frame sequencer took it to 1,701 of 4,210: all twelve Blargg `cgb_sound` single tests and the combined ROM pass, covering register read-back masks, power-off clearing and ignored writes, length counters with their trigger and extra-clocking rules, sweep calculation and overflow on trigger with period 0 treated as 8, DAC-off channel disabling, wave RAM access while playing, and channel status in NR52. The watch speed held: 2,000-frame runs on the final image averaged 10,586 us for Zelda DX with 0 frames over budget and 11,541 us for Harry Potter and the Sorcerer's Stone with 2 over budget, against 10,019 and 11,531 us before the rewrite. Later on 2026-12-20 the fixed 8-cycle hardware batch was replaced by lazy event-driven timing: the divider, timer, serial port, LCD, APU and RTC advance in half-dot units on demand at each I/O access (in the instruction's last machine cycle) and whenever the next CPU-visible event falls due at an instruction boundary, with the timer, divider and serial port clocked from the CPU clock and the LCD, APU and RTC from wall time. That took the score to 1,924 of 4,210: Blargg `instr_timing` and `interrupt_time` and all three `rtc3test` parts now pass, and against the entry 89 build 500 tests now pass that did not while 277 that passed no longer do, almost all Gambatte cycle-exact PPU/STAT, window, sprite and halt tests the old 8-cycle stale read had let through, leaving a net gain of 677 over the pre-accuracy 1,247 baseline. The watch speed held again: 2,000-frame runs on that image averaged 10,957 us for Zelda DX with 0 over budget and 12,093 us for Harry Potter and the Sorcerer's Stone with 2 over. Effects that change the picture within a line are left out on purpose, as the core draws whole lines. So is the HALT bug's repeated opcode: a build that handled it inside the CPU loop, and had a slightly larger sprite routine, was about 13% slower per frame on the watch. Check both averages after any change to `cpu_emulate`, because a small edit there can change how the whole loop is compiled. The operator tested the 2026-12-19 build with Zelda DX and with Super Mario Land on the watch on 2026-12-20 and reported both work perfect. The operator tested the APU rewrite build on the watch on 2026-12-20 and reported it sounds good. The operator tested the event-driven timing build on the watch on 2026-12-20 and reported it plays great.

### Fixed on the previous board

The items below were resolved on the Waveshare ESP32-S3-LCD-1.47B. They remain accurate descriptions of the code, and the code was carried across, but most have not been re-verified on the watch — see section 2.

1. **Light Sleep & Low-Power CPU WFI Idle — IMPLEMENTED**: While platform-level RTC light sleep (`rtc.sleep_light()`) remains restricted due to octal PSRAM clock domain suspension risks on this HAL generation, safe low-power CPU sleep is now fully implemented via hardware Wait-For-Interrupt (`waiti 0`). The scheduler's idle task puts the Xtensa LX7 CPU into clock-gated low-power mode while awaiting timer ticks or hardware interrupts instead of executing a hot spin loop. Additionally, `/dev/power` exposes `POWER_SLEEP` and `POWER_IDLE` ioctls, and the userland utility `/bin/power sleep [SECONDS]` cleanly sleeps the CPU for the requested duration without resetting the board or hanging the bus.
2. **EspFs Compaction Sparse Hole Preservation — FIXED**: Log-structured filesystem compaction previously materialized sparse holes as explicit zero-filled flash records and assigned distinct extent headers for every chunk, risking size expansion on heavily fragmented or sparse files. Compaction now actively inspects extent data buffers: all-zero chunk extents are omitted from flash writes, preserving sparse holes. If the file contains trailing zero regions or is completely sparse, a lightweight 8-byte `Truncate` log record is appended to preserve the logical file size upon reboot/replay without consuming data payload flash sectors.
3. **Plaintext Password Storage & Dedicated Key Derivation Function — FIXED**: `/etc/passwd` stores credentials derived with **PBKDF2-HMAC-SHA256 (RFC 8018)** (`user:$pbkdf2-sha256$i=1000$<salt-hex>$<hash-hex>`) utilizing 1,000 iterations and a 16-byte hardware TRNG salt, computed kernel-side via `/dev/passwd`. `ssh::auth::check_password` recomputes the PBKDF2 digest and compares in constant time (`ct_eq`), while retaining backward compatibility for legacy hashes.
4. **Shared SSH Host Key — FIXED**: The SSH daemon no longer relies on a shared hardcoded development seed. On initial boot, the kernel generates a cryptographically secure 32-byte Ed25519 seed from the hardware TRNG (`esp_hal::rng::Rng`) and stores it in dedicated NVS flash sector 1 (`0x0000_A000`, `ESHK` format + CRC). Subsequent boots read the stored seed, ensuring consistent host fingerprints without client host key rotation warnings.
5. **Passwordless Public-Key Authentication — IMPLEMENTED**: OpenSSH `ssh-ed25519` keys configured in `/etc/authorized_keys` are dynamically resolved via VFS, base64-decoded, and verified in constant time (`ct_eq`), enabling passwordless SSH access.
6. **Process Slot Leaks & Reparenting — FIXED**: Orphaned child processes are automatically reparented to `PID 1` (`init-sup`). `sys_wait` implements `WNOHANG` (exposed via `libc::waitpid`), and `/bin/sh` non-blockingly reaps background jobs (`&`), preventing PSRAM-Exec slot exhaustion.
7. **Non-Reentrant Kernel Mutex Deadlock Diagnostics — FIXED**: Kernel `Mutex` disables CPU interrupts while held to protect shared resources across task contexts and interrupt handlers. To eliminate silent deadlocks when a mutex was inadvertently acquired twice on the same CPU core, atomic owner tracking was implemented. Re-entering an already held mutex on the same core is detected immediately in `lock()` and aborts with a descriptive panic indicating the core ID before spinning, preventing un-diagnosable hardware watchdog hangs. In `try_lock()`, same-core re-entrancy returns `None` safely.
8. **Xtensa Windowed-ABI Frame-Pointer (`a7`) Syscall Clobber — FIXED**: With `-C force-frame-pointers`, LLVM Xtensa reserves `a7` as the frame pointer and passes any 7th C parameter (`arg5`) on the stack at `[a7 + 32]`; binding `in("a7") arg4` alongside `in("a8") arg5` in inline `asm!` caused LLVM to overwrite `a7` before loading `arg5`, triggering a `LoadProhibited` (`EXCVADDR=0x20`) fault when `arg5` was non-constant. `userland/libc` now routes all syscalls through a 6-register `#[unsafe(naked)] extern "C" fn sys5` trampoline (`entry a1, 32; syscall; retw.n`) and passes `MountReq*` for `Syscall::Mount (43)`, eliminating stack-passed syscall arguments altogether.
9. **UART0 128-Byte RX FIFO Burst-Paste Overflow — FIXED**: Redrawing the full prompt and line buffer on every keystroke (`O(N^2)` TX bytes) starved RX draining when pasting >100-byte command lines at 115200 baud, latching ESP32-S3 `UART0` `rxfifo_ovf`. `/bin/sh` now emits a single `O(1)` character write when appending at end-of-line (`pos == len`), `SessionChannel::write` drains pending `UART0` RX bytes into the 16 KB session ring during console output, and `drivers/uart.rs` resets and clock-syncs `rxfifo_rst` (`reg_update`) if `rxfifo_ovf` ever asserts.
10. **Non-`PT_LOAD` ELF Flash Bloat & Multi-User Authorization Gaps — FIXED**: Linking userland binaries with `ld --emit-relocs` previously left ~69% (`~1.95 MB`) of non-alloc `.symtab`, `.strtab`, `.rela.*`, and 4 KB padding inside every embedded binary. `kernel/build.rs::compact_elf()` now repacks each ELF after extracting `R_XTENSA_32` fixups while preserving `PT_LOAD` segments and `SHF_ALLOC` section headers, cutting the 210-binary firmware image from `3,802,816 B` (`90.67%`) down to `2,167,888 B` (`51.69%` of the 4 MB `factory` partition). Concurrently, multi-user boundaries were tightened across VFS parent-directory `w+x` (`0o3`) mutation checks, caller `umask` and `(uid, gid)` creation inheritance, UID ownership guards on `sys_kill`/`sys_setpgid`, and `uid == 0` enforcement on `/dev/passwd` (`SET_PASSWORD_CMD`), `/dev/power`, `/dev/watchdog`, `/dev/wlan0`, `sys_settimeofday`, and `sys_ota_state(op=1)`.
11. **Scheduler Lock Re-Entry on the Foreign-Stack Path — FIXED**: `preempt_switch` restored `PS.INTLEVEL` with `interrupts::restore(prev)` *before* returning from its foreign-stack branch, while the `SCHED` guard was still live. Inside a level-1 handler `prev` carries `INTLEVEL 1`, so that call re-enabled the level-2 and level-3 interrupts esp-wifi runs on with the scheduler locked; a console `sdbench` run then panicked at random after 5 to 170 passes with `Kernel Mutex deadlock detected`, because the abandoned frame never ran the guard's `Drop`. The branch now sets a flag and the restore and the return both happen after the guard is dropped. The kernel `Mutex` also gained `#[track_caller]` plus owner-site tracking, so the panic names the lock and both call sites instead of only the core.

---

## 10. Changelog & Implementation History


### [0.2.0-dev] - 2026-10-14

#### Added
- **Master Plan Specification Compliance**:
  - Authored 13 comprehensive architectural specifications covering subsystem maturity audit (Levels 1–5), modular architecture boundaries, layered contracts, memory layout, preemptive scheduling, 30-syscall frozen ABI, VFS interfaces, Wi-Fi/TCP networking, SSH-2.0 cryptosystem, A/B OTA partition scheme, automated testing methodology, hardware pinout mapping, and POSIX/Linux NOMMU compatibility matrix.
- **Phase 1: Process Control & Orphan Reaping (P0)**:
  - Automatic reparenting of orphaned child processes to PID 1 (`init-sup`) upon parent exit.
  - Non-blocking `WNOHANG` flag support in `wait` system call.
  - Standard `waitpid(pid, status, options)` library function in userland libc.
  - Non-blocking background job reaping (`&`) in shell before printing interactive prompts.
  - Periodic supervisor reaping loop draining adopted zombie processes, preventing PSRAM-Exec slot exhaustion.
- **Phase 2: Core POSIX Userland & Observability Expansion (P0/P1)**:
  - Expanded userland application suite to **63 dynamic ELF binaries**, all operating within 16 KB PSRAM execution slot budgets:
    - `cp`: File copy with chunked streaming buffer transfer.
    - `head`: Print first N lines from files or standard input (`-n N`).
    - `tail`: Print last N lines using a circular ring buffer (`-n N`).
    - `wc`: Multi-file line, word, and byte counter.
    - `grep`: Substring pattern filtering over files or standard input.
    - `df`: VFS disk usage, block sizes, and mount point statistics.
    - `dmesg`: Userland viewer for kernel circular diagnostic buffer.
    - `date`: Human-readable system uptime clock formatter.
    - `sync`: Explicit VFS buffer flush utility to persistent flash storage.
    - `nslookup`: RFC 1035 UDP DNS client resolving IPv4 A-records from nameservers.
    - `curl`: HTTP/1.1 client for streaming web endpoints over TCP sockets.
    - `mv`: File move and rename utility with chunked streaming and source unlinking.
    - `stat`: File and directory metadata inspector computing exact byte sizes.
    - `tee`: Stream splitter duplicating standard input to standard output and files.
    - `env`: Environment variable, working directory, and operating system release viewer.
    - `clear`: Terminal screen reset and cursor repositioning via ANSI escape sequence.
    - `pwd`: Current working directory query from process execution context.
    - `poweroff`: Clean hardware shutdown placing development board into deep sleep.
    - `mount`: Active VFS mount table and filesystem type inspector.
    - `umount`: Filesystem unmount and busy/system-managed status reporter.
    - `less`: Interactive screen-by-screen file and stream pager with navigation controls.
    - `find`: Non-recursive BFS directory hierarchy search with name pattern matching.
    - `du`: Recursive disk space measurement for directory trees and individual files.
    - `service`: System daemon and service manager coordinating system and userland unit lifecycles.
    - `pkg`: System package manager inspecting binary metadata, execution architectures, and repository integrity.
    - `which`: Locates executable binary paths in the system binary path.
    - `true`: Standard POSIX utility returning success exit code 0.
    - `false`: Standard POSIX utility returning failure exit code 1.
- **Phase 3: Security Hardening & SSH Engine (P1)**:
  - Hardware TRNG generation of Ed25519 host key on initial boot.
  - Persistence of host key seed in dedicated NVS flash storage (`ESHK` format with CRC checksum), guaranteeing stable host identity across reboots.
  - Standalone RFC 4648 Base64 encoding and decoding engine.
  - Passwordless public-key SSH login support for `ssh-ed25519` keys via authorized keys file with constant-time verification.
  - SSH connection timeouts: 60-second authentication deadline and 300-second session idle timeout.
  - Clean TCP socket teardown on remote FIN/RST (`CloseWait`), immediately releasing shell sessions and channels.
  - Implemented `/dev/random` and `/dev/urandom` character devices streaming cryptographically secure random entropy directly from the on-chip True Random Number Generator.
- **Phase 4 & 5: Bus Drivers, BLE & OTA Resilience (P2)**:
  - Verified I2C and full-duplex SPI master drivers with userland ioctl memory protection.
  - Non-blocking BLE advertising integrated directly into the network task service loop.
  - Fixed OTA state machine image validation logic (correctly transitioning candidate images to `VALID` state).
  - Enhanced firmware image header verification with minimum size and segment bounds checks.
  - Bootloader slot and candidate verification state detection and notice printed during startup.
- **Phase 6: VFS Hierarchy, Dynamic Mounts & Kernel Observability (P2/P3)**:
  - Dynamic active mount table tracking in VFS (`/proc/mounts`) mapping devices, mount points, and filesystem types.
  - Mounted secondary in-memory scratch volume on `/mnt` alongside root and temporary mounts.
  - Added CPU architecture and dual-core topology metrics export (`/proc/cpuinfo`).
  - Added diagnostic circular ring buffer with microsecond timestamps and system version identifiers in ProcFs.
  - Boot-time creation of full standard Unix directory tree (`/sbin`, `/var`, `/var/log`, `/var/lib`, `/home`, `/mnt`) alongside root and temporary mounts.
- **Phase 7: Advanced Capabilities, Feature Gates & Test Suite Expansion (P3)**:
  - Verified clean release compilation with dual-core symmetric multiprocessing (SMP) and memory protection unit (PMS) feature gates.
  - Extended automated test suite to 135 tests passing with 100% success rate across DNS, crypto, VFS logic, and file search algorithms.
- **Phase 8: Hardware Watchdog, GPIO Subsystem, LittleFS Engine & Core Unix Expansion (P1/P2)**:
  - Implemented hardware Watchdog Timer driver with automatic boot reset reason decoding from on-chip ROM, distinguishing cold power-on, software reboot, deep sleep wakeup, RTC watchdog, timer group watchdogs, and brownout detector events.
  - Added dedicated character device for the watchdog supporting single-byte ping writes, structured status inspection on read, and control ioctls for feeding, status checking, and timeout configuration.
  - Integrated periodic background watchdog feeding into the kernel heartbeat task to continuously monitor scheduler liveness and guard against system hangs.
  - Exposed live watchdog metrics and boot reset reason diagnostics in the virtual process filesystem.
  - Implemented dedicated GPIO character device providing userland control over pin direction configuration, digital level writes, pin reads, and output toggling for pins 0 through 48.
  - Implemented a resilient LittleFS hierarchical filesystem engine featuring inode abstractions, subdirectories, byte-level file reads and writes, directory traversal, file truncation, and unlinking.
  - Expanded userland application suite to **68 dynamic ELF binaries**, linking watchdog administration (`wdt`), direct GPIO manipulation (`gpio`), Unix network interface reporter (`ifconfig`), standard system information tool (`uname`), and host name manager (`hostname`).
  - Initialized system host name configuration and startup profile in the persistent configuration hierarchy.
  - Extended the automated test suite to 142 tests passing with 100% success rate across watchdog logic, GPIO pin bounds, filesystem geometry, and system utilities.
- **Phase 9: Real-time Performance Monitoring, Stream Processing & Extended POSIX Suite (P1/P2)**:
  - Expanded userland application suite to **74 dynamic ELF binaries**, all operating within their 16 KB PSRAM execution slot budgets.
  - Implemented real-time system performance and task observer (`top`) rendering CPU clock frequencies, memory allocations, and task execution stack metrics with ANSI screen refresh.
  - Implemented user identity inspector (`whoami`) reporting current session username.
  - Implemented stream field extractor (`cut`) supporting custom delimiters and field column selection across files and pipelines.
  - Implemented stream character translator and deleter (`tr`) for translating byte ranges and stripping unwanted carriage returns from terminal streams.
  - Implemented standard Base64 encoding and decoding utility (`base64`) compliant with RFC 4648 for stream and file processing.
  - Implemented canonical hexadecimal and ASCII byte dumper (`hexdump`) for binary inspection of filesystem data and hardware character devices.
  - Integrated system startup script execution with environment profile sourcing.
  - Expanded the automated test suite to 146 tests passing with 100% success rate.
- **Phase 10: Hardware PWM & SAR ADC Drivers, Kernel ProcFs Introspection & Core System Expansion (P1/P2/P3)**:
  - Implemented LEDC hardware Pulse Width Modulation (PWM) driver with 8 independent channels (0 through 7), configurable timer frequencies (1 Hz to 40 MHz) with fractional 10.8 fixed-point divider calculation, 10-bit duty cycle resolution, and dynamic GPIO matrix pin routing for pins 0 through 48.
  - Added dedicated PWM character device supporting tabular channel status dumps on read, text commands (`config`, `duty`, `disable`) on write, and binary ioctl interfaces for channel configuration and duty cycle modulation.
  - Implemented SAR Analog-to-Digital Converter (ADC) driver for 10 analog channels (channels 0 through 9 corresponding to physical pins 1 through 10) with 12-bit hardware resolution, calibrated millivolt conversion (0 to 3300 mV), sample averaging, and fallback entropy smoothing.
  - Added dedicated ADC character device supporting formatted multichannel voltage readouts with ASCII visual bar gauges, text reading commands on write, and binary ioctls for raw conversion and millivolt queries.
  - Expanded virtual process filesystem introspection with registered character and block device driver table (`/proc/devices`), CPU interrupt lines, vectors, and scheduler tick counters (`/proc/interrupts`), flash partition layout and sector counts (`/proc/partitions`), and hardware cryptography engine status (`/proc/crypto`).
  - Added system power configuration node in the system filesystem (`/sys/power`) exposing CPU clock speed, APB clock speed, crystal frequency, and sleep mode capabilities.
  - Expanded userland application suite to **80 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets:
    - `adc`: Real-time ADC reader reporting channel voltages, raw 12-bit values, and graphical level gauges.
    - `pwm`: Multi-channel PWM configuration and duty cycle modulation utility.
    - `cal`: Standard Unix calendar utility printing formatted month grids and calculating day-of-week alignment.
    - `basename`: Strips directory paths and optional file suffixes.
    - `dirname`: Extracts parent directory paths from file path strings.
    - `lsof`: Lists open files, active file descriptors, network sockets, and mounted filesystems across the system.
  - Expanded the automated test suite to **157 tests passing with 100% success rate** across PWM clock calculations, ADC millivolt conversions, process filesystem structures, and Unix utility algorithms.
- **Phase 11: Inter-Process Communication Named Pipes (FIFOs), Stream Manipulation & Full System Utilities (P1/P2/P3)**:
  - Implemented named pipe (FIFO) inter-process communication within the virtual filesystem, supporting bounded in-memory byte queues with blocking and non-blocking read/write semantics across process boundaries.
  - Integrated named pipe creation into the filesystem syscall interface, preserving binary ABI backward compatibility via special mode bit flag detection.
  - Added userland C library binding and system utility for creating named pipes in file hierarchies.
  - Implemented byte-by-byte file comparison utility (`cmp`) identifying divergence offsets and line numbers.
  - Implemented in-place stream sorting utility (`sort`) supporting alphabetic order, reverse sorting, and numerical comparison.
  - Implemented duplicate line filter and reporter (`uniq`) supporting count prefixing and duplicate-only extraction.
  - Implemented system log generator (`logger`) appending structured syslog entries with facility and severity levels to persistent logs.
  - Implemented command construction utility (`xargs`) converting standard input streams into argument vectors for command batching.
  - Expanded userland application suite to **86 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **165 tests passing with 100% success rate** covering FIFO ring buffers, syscall mode detection, stream sorting, duplicate filtering, byte-by-byte comparison, and command batching.
- **Phase 12: Scheduled Daemon Services, System Resource Introspection & POSIX Tooling (P1/P2/P3)**:
  - Implemented scheduled cron daemon service managing periodic system tasks and background maintenance routines.
  - Added system load average, supported filesystem registry, and active IPC subsystem nodes to the virtual process filesystem.
  - Upgraded system calendar and date calculation to convert Unix epoch timestamps into UTC Gregorian calendar dates via Howard Hinnant's algorithm.
  - Implemented periodic command execution observer (`watch`) with ANSI screen clear and configurable cycle intervals.
  - Implemented printable character sequence scanner (`strings`) for binary files and memory streams.
  - Implemented temporary file and directory creator (`mktemp`) with pseudo-random entropy generation.
  - Implemented Inter-Process Communication facility reporter (`ipcs`) inspecting active named pipes, queues, and network endpoints.
  - Implemented command execution timeout supervisor (`timeout`) enforcing time limits and process termination.
  - Expanded userland application suite to **92 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **171 tests passing with 100% success rate** covering Gregorian date math, crontab parsing, mktemp entropy suffixes, strings extraction, and timeout status codes.
- **Phase 13: Interactive Text Editor, Archival Tooling & POSIX User Administration (P1/P2/P3)**:
  - Implemented interactive Unix line editor (`ed`) supporting line-by-line file inspection, text buffer appending, deletion, and persistent storage saving.
  - Implemented user and group identity reporter (`id`) resolving real and effective numerical and symbolic user and group identifiers.
  - Implemented session user switching utility (`su`) allowing seamless invocation of interactive shells with specified user credentials.
  - Implemented standard USTAR tape archiver (`tar`) supporting multi-file archive creation, table of contents inspection, and byte-precise file extraction.
  - Implemented virtual memory and system activity observer (`vmstat`) reporting thread scheduling frequencies, memory allocations, and tick rates.
  - Implemented line-by-line file difference comparator (`diff`) detecting divergences with unified difference indicators.
  - Expanded userland application suite to **98 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **177 tests passing with 100% success rate** covering USTAR block layouts, diff comparisons, line editor buffers, and user identity mappings.
- **Phase 14: Virtual Framebuffer Graphics, POSIX Scripting Expressions & System Administration (P1/P2/P3)**:
  - Implemented virtual monochrome framebuffer display driver supporting screen geometry inspection, clearing, filling, inverting, and direct byte rendering via standard device ioctls.
  - Added network neighbor ARP cache introspection to the virtual process filesystem.
  - Implemented standard POSIX conditional evaluator supporting file existence tests, string length checks, and relational comparisons for shell scripting.
  - Implemented mathematical and string expression evaluator computing arithmetic operations, modular arithmetic, and comparisons.
  - Implemented unified diff patch utility reading unified diff files and applying hunk modifications directly to target files.
  - Implemented network neighbor cache inspection utility displaying IP-to-MAC associations and interface bindings.
  - Implemented system log rotation utility monitoring log file sizes and archiving logs upon exceeding predefined thresholds.
  - Implemented framebuffer graphics diagnostic utility validating screen dimensions, drawing test patterns, inverting pixels, and verifying display buffers.
  - Expanded userland application suite to **104 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **183 tests passing with 100% success rate** covering framebuffer geometry calculations, arithmetic expression evaluation, POSIX conditional operators, diff patching, log rotation thresholds, and ARP table parsing.
- **Phase 15: Network Socket Plumbing, Terminal Introspection & Core Data Processing Tools (P1/P2/P3)**:
  - Added network device traffic statistics and routing table entries to the virtual process filesystem.
  - Implemented arbitrary TCP network connection and listener tool (`nc`) supporting client socket connections, server port listening, and bidirectional data streaming.
  - Implemented environment variable introspection utility (`printenv`) querying active session variables or displaying specific values.
  - Implemented sorted file comparison utility (`comm`) outputting unique and shared lines across three text columns with line suppression options.
  - Implemented line numbering utility (`nl`) formatting input streams with right-aligned line numbers and customizable padding.
  - Implemented text folding utility (`fold`) wrapping long lines to fixed column widths with whitespace-aware word boundaries.
  - Implemented file splitting utility (`split`) dividing large files into byte-size or line-count segments with alphabetic suffixes.
  - Expanded userland application suite to **110 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **189 tests passing with 100% success rate** covering sorted file column generation, line numbering padding, text folding, chunk suffix calculation, environment lookups, and network device metrics.
- **Phase 16: Kernel Boot Argument Introspection & Classic Unix Processing Tools (P1/P2/P3)**:
  - Added kernel command-line and boot argument introspection (`/proc/cmdline`) to the virtual process filesystem.
  - Implemented continuous string generation utility (`yes`) supporting bounded repetitions and default affirmation streaming.
  - Implemented character-wise line reversal utility (`rev`) processing file inputs and standard streams.
  - Implemented multi-file line merging tool (`paste`) supporting custom column delimiters and parallel line interleaving.
  - Implemented tab-to-space expansion utility (`expand`) replacing horizontal tab characters with column-aligned spaces.
  - Implemented space-to-tab compression utility (`unexpand`) reducing consecutive column spaces into tab stops.
  - Implemented prime factorization utility (`factor`) decomposing large integer inputs into prime factors using trial division and 6k±1 optimization.
  - Expanded userland application suite to **116 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **194 tests passing with 100% success rate** covering prime factor decomposition, string reversal, multi-file line merging, tab expansion, and boot command-line introspection.
- **Phase 17: System Statistics Introspection, POSIX Integrity & Extended Command Toolchain (P1/P2/P3)**:
  - Added system-wide CPU tick counters, context switch tallies, process counters, and boot timestamps (`/proc/stat`) to the virtual process filesystem.
  - Implemented sequence generator utility (`seq`) supporting positive/negative increments, customizable separators, and equalized zero-padding.
  - Implemented hangup-immune process execution utility (`nohup`) with automatic output redirection to non-volatile terminal logs.
  - Implemented random permutation and shuffling tool (`shuf`) with Fisher-Yates entropy scrambling over input files, command arguments, and numeric ranges.
  - Implemented classic octal/hex/decimal dump utility (`od`) formatting byte sequences with octal offsets and character escape visualization.
  - Implemented absolute path canonicalization tool (`realpath`) resolving relative directory segments, parent traversal, and current working directory prefixes.
  - Implemented POSIX standard 32-bit CRC checksum and byte count utility (`cksum`) compliant with IEEE Std 1003.1.
  - Expanded userland application suite to **122 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Resolved EspFs compaction log size expansion by skipping all-zero chunks to preserve sparse holes and recording logical file sizes with lightweight truncation markers.
  - Resolved non-reentrant kernel mutex hangs by implementing core-aware owner tracking and immediate panic diagnostics on same-core re-entry.
  - Resolved CPU light sleep and idle power consumption by implementing hardware wait-for-interrupt low-power sleep in the scheduler idle task and power control ioctl, replacing hot spin loops without bus hangs.
  - Expanded automated test suite to **198 tests passing with 100% success rate** covering sequence generation, path canonicalization, POSIX checksum vectors, and CPU statistics introspection.
- **Phase 18: System Configuration Plumbing, Desk Calculator & Core POSIX Expansion (P1/P2/P3)**:
  - Initialized standard Unix configuration hierarchy on initial boot with persistent host lookup tables, domain name resolution records, operating system release metadata, issue banners, and user group definitions.
  - Implemented static hostname resolution in network diagnostic utilities, resolving local loopback and device hostnames directly from system host configuration without requiring external domain name queries.
  - Added dynamic nameserver extraction from system resolver configuration for domain name lookups.
  - Implemented execution duration profiler and timer tool (`time`) measuring real wall-clock elapsed execution time and tracking child process exit status codes.
  - Implemented symbolic target and path canonicalization utility (`readlink`) resolving parent directory traversal and suppressing trailing delimiters.
  - Implemented standard terminal identification tool (`tty`) detecting character device streams versus redirected regular file descriptors on standard input.
  - Implemented user group membership query tool (`groups`) resolving primary and supplementary group affiliations from the system group configuration.
  - Implemented numeric host identifier utility (`hostid`) computing a stable 32-bit hexadecimal identifier from system hostname parameters.
  - Implemented classic Unix Desk Calculator (`dc`) supporting reverse-Polish notation stack arithmetic, stack duplication, reversal, and stack dump inspection.
  - Expanded userland application suite to **128 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **204 tests passing with 100% success rate** covering static host resolution, resolver parsing, reverse-Polish stack evaluation, host identification hashing, group membership matching, and execution duration formatting.
- **Phase 19: Kernel Sysctl Introspection, Infix Arithmetic & Standard Process Execution (P1/P2/P3)**:
  - Implemented virtual system control introspection nodes in the virtual process filesystem exposing kernel hostnames, OS release identifiers, OS types, build versions, and memory statistics with dynamic write support for live hostname updates.
  - Implemented standard Unix system control administration utility (`sysctl`) supporting bulk variable enumeration, specific variable querying, and dynamic runtime parameter configuration.
  - Implemented available processor count reporting utility (`nproc`) distinguishing active symmetric multiprocessing cores from uniprocessor execution and supporting hardware processor query flags.
  - Implemented user login identity inspection utility (`logname`) querying authenticated session usernames from system configuration.
  - Implemented root directory jail execution utility (`chroot`) changing process execution roots and launching subshells or batch commands within specified directory environments.
  - Implemented standard pagination and print formatting utility (`pr`) formatting text streams with title banners, page counts, customizable page lengths, and trailer margins.
  - Implemented classic Unix infix arithmetic calculator (`bc`) supporting standard mathematical expressions with parentheses, operator precedence, modulo, and exponentiation using Dijkstra's Shunting-Yard evaluation algorithm.
  - Expanded userland application suite to **134 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **209 tests passing with 100% success rate** covering system parameter paths, infix arithmetic precedence, pagination page geometries, processor core parsing, and command path resolution.
- **Phase 20: System Logging Infrastructure, Topological Sorting, Stream Formatting & Text Processing (P1/P2/P3)**:
  - Initialized persistent system logging hierarchy with automatic creation of persistent system log journals and kernel ring buffer message persistence on boot.
  - Enhanced kernel ring buffer viewer (`dmesg`) supporting kernel memory ring introspection, persistent system log interrogation, custom log file reading, and command-line usage guidance.
  - Implemented classic Unix paragraph reflow and text formatting utility (`fmt`) supporting customizable line widths, word wrapping, paragraph preservation, and split-only formatting mode.
  - Implemented POSIX topological sorting utility (`tsort`) resolving directed acyclic graph partial orderings, dependency pipelines, and detecting dependency cycles.
  - Implemented context-based file splitting utility (`csplit`) dividing input streams by line number offsets or regular pattern context boundaries with configurable chunk prefix naming and byte-count telemetry.
  - Implemented process execution priority utility (`nice`) querying default scheduling niceness and executing child processes with priority adjustments.
  - Implemented DOS-to-Unix line termination conversion utility (`dos2unix`) stripping carriage return characters from CRLF streams and files with in-place atomic replacement.
  - Implemented Unix-to-DOS line termination conversion utility (`unix2dos`) converting LF stream delimiters to CRLF sequences with in-place atomic file modification.
  - Implemented shell environment variable export utility (`export`) for runtime environment configuration and cleanly integrated system initialization hooks.
- **Phase 21: Active Session Introspection, Base32 RFC Encoding, File Permissions & Host Resolution (P1/P2/P3)**:
  - Implemented kernel active session tracking and exposed `/proc/sessions` in the virtual process filesystem reporting active session IDs, usernames, terminal lines, and connection status.
  - Implemented standard Unix logged-in user inspection utility (`who`) displaying logged-on users, terminal assignments, and connection identifiers with optional table headers.
  - Implemented comprehensive system uptime and session observer utility (`w`) reporting real system uptime, system load averages, and active session processes.
  - Implemented RFC 4648 standard Base32 encoder and decoder utility (`base32`) supporting both stream encoding and decoding with standard 5-byte block padding.
  - Implemented POSIX file ownership administration utility (`chown`) parsing user and group specifiers and applying ownership attributes to files.
  - Implemented standard POSIX file permissions mode utility (`chmod`) parsing octal mode masks and updating file access bits.
  - Implemented host domain name resolution utility (`host`) performing static lookup from system host tables with fallback to recursive domain name resolution.
- **Phase 22: Dual-Zone Memory Introspection, Path Portability, Sizing & Table Columnation (P1/P2/P3)**:
  - Implemented dual-zone memory architecture reporting (`/proc/zoneinfo`) in the virtual process filesystem distinguishing fast internal SRAM from external QUAD PSRAM heaps and slot pools.
  - Implemented standard POSIX single-file removal utility (`unlink`) invoking the file unlinking kernel syscall directly with path verification.
  - Implemented file sizing and truncation utility (`truncate`) adjusting file sizes, padding with sparse zeros or truncating content with suffix support.
  - Implemented sub-millisecond microsecond delay utility (`usleep`) facilitating fine-grained timing intervals for scripts and diagnostic tools.
  - Implemented POSIX pathname portability validation utility (`pathchk`) validating path lengths, filename component limits, and portable character sets.
  - Implemented terminal state and attribute reset utility (`reset`) sending standard ANSI initialization sequences and clearing display attributes.
  - Implemented tabular stream and file columnation utility (`column`) aligning variable-width fields into formatted tables with custom delimiter support.
  - Expanded userland application suite to **153 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **224 tests passing with 100% success rate** covering memory zone parsing, path portability rules, truncation sizing suffixes, microsecond time conversions, and table columnation.
- **Phase 23: Disk I/O Introspection, Block Duplication, ELF Sizing & User/Link Management (P1/P2/P3)**:
  - Implemented kernel storage I/O statistics introspection (`/proc/diskstats`) in the virtual process filesystem providing standard Linux-compliant sector counts, read/write I/O operations, and device metrics.
  - Implemented active user reporting utility (`users`) enumerating active login sessions and printing logged-in user names.
  - Implemented POSIX file group ownership administration utility (`chgrp`) supporting recursive directory traversals, numeric GIDs, and group names.
  - Implemented standard link creation utility (`ln`) creating symbolic and hard links with force overwriting and verbosity options.
  - Implemented classic 16-bit checksum and block count utility (`sum`) implementing both BSD right-rotation and System V accumulation checksum algorithms.
  - Implemented low-level data duplicator and block transfer utility (`dd`) supporting custom block sizes (`bs`, `ibs`, `obs`), block skips, seek offsets, block counts, and transfer telemetry reporting.
  - Implemented ELF binary inspector utility (`size`) parsing ELF headers, section headers, and program load segments to report text, data, and bss allocations in decimal and hexadecimal.
  - Expanded userland application suite to **159 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **228 tests passing with 100% success rate** covering diskstats parsing, block multiplier parsing, BSD/SysV checksum math, and ELF segment sizing.
- **Phase 24: Kernel Modules Introspection, Relational Joins, Database Lookups & Process Niceness (P1/P2/P3)**:
  - Implemented kernel module and subsystem introspection (`/proc/modules`) in the virtual process filesystem tracking active drivers, memory footprints, references, and operational states.
  - Implemented kernel module listing utility (`lsmod`) parsing active kernel subsystems and drivers into formatted tabular views.
  - Implemented kernel module metadata inspector (`modinfo`) providing structured queries for module descriptions, authorship, licensing, and versioning.
  - Implemented administrative database query utility (`getent`) resolving entries from user accounts, groups, host mappings, protocols, and network services.
  - Implemented POSIX relational stream join utility (`join`) performing streaming relational joins on sorted keys with custom field selectors and delimiter control.
  - Implemented fast prefix lookup utility (`look`) searching sorted files and administrative dictionaries with case-insensitive matching support.
  - Implemented running process priority alteration utility (`renice`) dynamically adjusting scheduling niceness within valid priority bounds with verification.
  - Expanded userland application suite to **165 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **232 tests passing with 100% success rate** covering modules parsing, streaming join algorithms, case folding prefix matching, and database record lookups.
- **Cryptographic Security & Architectural Consistency Alignment**:
  - Upgraded credential key derivation to formal PBKDF2-HMAC-SHA256 (RFC 8018) with 1,000 iterations and a 16-byte hardware TRNG salt, replacing basic salted SHA-256.
  - Implemented constant-time verification for PBKDF2-derived passwords, legacy salted hashes, and plaintext in the SSH daemon.
  - Aligned userland application metrics consistently across all documentation sections to reflect all 165 dynamic ELF binaries.
  - Clarified runtime architecture distinguishing default uniprocessor execution for real-time Wi-Fi responsiveness from opt-in dual-core multiprocessing, and baseline slot memory safety from opt-in hardware memory protection.
- **Phase 25 — Advanced Inspection, Process Signaling & Secure Destruction**:
  - Implemented file format inspector (`file`) recognizing Xtensa ELF executables, shebang scripts, TAR archives, JSON, markup, and ASCII text with CRLF detection.
  - Implemented ELF structural inspector (`readelf`) decoding 32-bit ELF headers, segment program tables, and section headers.
  - Implemented reverse stream concatenator (`tac`) streaming file lines in reverse order for tail-first log analysis.
  - Implemented process lookup utility (`pgrep`) scanning process commandlines with name filtering and exact matching.
  - Implemented process signaling utility (`pkill`) dispatching signals to active processes matched by executable name.
  - Implemented multi-pass secure file destruction utility (`shred`) overwriting files with cryptographic pseudo-random data, optional zero-pass wiping, and file truncation/removal.
  - Added synthetic swap and miscellaneous device nodes to the virtual process filesystem (`/proc/swaps` and `/proc/misc`).
  - Expanded userland application suite to **171 dynamic ELF binaries**, all linking within their 16 KB PSRAM execution slot budgets.
  - Expanded automated test suite to **238 tests passing with 100% success rate** covering file classification, readelf parsing, tac line reversal, pgrep/pkill matching, shred entropy overwrite, and procfs nodes.
- **Phase 26 — Linux From Scratch (LFS 13.1-systemd) & POSIX Subsystem Completion**:
  - Extended syscall ABI from 30 to **48 syscalls (`0..=47`)**, adding `Getpgid`, `Setpgid`, `Getpid`, `Getppid`, `Stat`, `Lstat`, `Symlink`, `Readlink`, `Rename`, `Chmod`, `Chown`, `Chroot`, `Flock`, `Mount`, `Umount`, `Tcsetpgrp`, `Getuid`, and `Setuid`.
  - Upgraded VFS, `RamFs`, `EspFs` (new log records `MkSymlink`, `SetAttr`, `Rename`), and `LittleFs` (genuine 60 KB NOR flash persistence at `0x0001_1000` with `ELFS` + IEEE CRC32 mounted at `/mnt/lfs`) with cross-mount symlinks, `chroot` confinement (`normalize_rooted`), sticky-bit (`0o1000`) unlink protection, `O_EXCL` atomic creation, and kernel advisory file locking (`flock`).
  - Added 4 KB circular kernel diagnostic ring buffer (`klog.rs`) wired to `/dev/log` and `/proc/dmesg`, live flash sector I/O counters in `/proc/diskstats`, dynamic `/proc/self` symlink, and `/proc/<pid>/{stat,cmdline,mounts,status}`.
  - Hardened multi-user authentication: `drivers/ssh/auth.rs` unconditionally rejects empty, `x`, `*`, and `!`-locked password fields; `/dev/passwd` performs non-destructive 7-field POSIX upserts in `/etc/passwd`.
  - Upgraded `/bin/sh` with `<`, `>`, `>>`, `2>`, `2>&1` redirections, `;`/`&&`/`||` conditional chains, `$VAR`/`${VAR}`/`$?`/`$$` expansion, `export`/`unset`/`.` (`source`)/`history` builtins, `/root/.sh_history`, and `setpgid` + `tcsetpgrp` foreground TTY job control.
  - Implemented Micro-Systemd (`init`, `systemctl`, `service`) parsing declarative `/etc/services.d/*.service` units with Kahn DAG topological ordering (`After=`, `Requires=`), `Restart=no|always|on-failure` backoff supervision, `/var/log/<unit>.log` capture, and `/run/init.ctl` runtime control.
  - Expanded userland application suite to **178 dynamic ELF binaries** (adding `sed`, `lscpu`, `useradd`, `flock`, `userdel`, `groupadd`, `systemctl`, and upgrading `stat`, `ls`, `ln`, `readlink`, `chmod`, `chown`, `chgrp`, `chroot`, `mv`, `mount`, `umount`, `df`, `pkg`, `id`, `whoami`, `su`, `httpd`, `netstat`, `tee`, `logger`), all linking within their 16 KB PSRAM execution slot budgets.
  - Hardened Xtensa Windowed-ABI syscall dispatch (`#[unsafe(naked)] extern "C" fn sys5` + `MountReq*`), added live `/proc/fsstat` filesystem capacity reporting for `/bin/df`, auto-mounted `/mnt/lfs` (`LittleFs`) at boot, and implemented full-duplex `UART0` RX draining + `rxfifo_ovf` recovery with `O(1)` shell echo.
  - Verified end-to-end on physical **ESP32-S3-WROOM-1-N16R8** hardware (`COM4`, 16 MB Flash, 8 MB Octal PSRAM) including NOR flash persistence across `reboot` (`RTC_SW_SYS_RST`) in both `EspFs` and `LittleFs`, alongside **255 host unit tests passing with 100% success rate** across 7 harnesses.
- **Phase 27 — ELF Compaction, Multi-User Security Hardening, Persistent CoreDumps & Full LFS 13.1-systemd Expansion**:
  - Added build-time `compact_elf()` repacker in `kernel/build.rs`, stripping non-loadable `.symtab`/`.strtab`/`.rela.*`/4 KB alignment padding after `extract_fixups` while preserving `PT_LOAD` segments and `SHF_ALLOC` section headers — expanding the userland suite from 178 to **210 dynamic ELF binaries** while reducing the firmware flash image from `3,802,816 B` (`90.67%`) to **`2,167,888 B` (`51.69%` of `factory`)**.
  - Extended syscall ABI from 48 to **50 syscalls (`0..=49`)**, adding `Priority (48)` (`nice` `-20..=19` ↔ scheduler priority `1..=40`, baseline `PRIO_DEFAULT = 20`) and `Umask (49)` (per-process creation mask, default `0o022`, inherited on `spawn`).
  - Hardened multi-user security across VFS and drivers: parent-directory `w+x` (`0o3`) write checks on `create`/`symlink`/`unlink`/`rename`, caller `(uid, gid)` & `umask` application on created files/directories, UID ownership enforcement in `sys_kill` and `sys_setpgid`, `uid == 0` privilege guards on `/dev/passwd` (`SET_PASSWORD_CMD`), `/dev/power`, `/dev/watchdog` configuration, `/dev/wlan0` connect/disconnect, `sys_settimeofday`, and `sys_ota_state(op=1)`, plus `VERIFY_PASSWORD_CMD` for constant-time `su`/`login` authentication.
  - Implemented persistent userland fault coredump capture (`kernel/src/coredump.rs` + `syscall/trap.rs`), recording 64-byte CRC32-protected `ECDP` frames into `0x00FF_0000` (`coredump` partition) and terminating only the faulting userland process (`128 + sig`) without panicking the kernel.
  - Expanded `ProcFs` with `/proc/<pid>/fd` (per-FD symlinks), `/proc/<pid>/maps` (live `ITEXT`, `UDATA`, and `[stack]` ranges), `/proc/<pid>/cwd`, `/proc/locks`, `/proc/coredump`, `/proc/bootstat`, and `Nice`/`Umask` fields in `/proc/<pid>/{status,stat}`.
  - Upgraded `/bin/sh` (`umask` builtin and single-line/multi-line `if/then/else/fi`, `while/do/done`, `for/in/do/done` control flow within `16,179 / 16,384 B` `ITEXT`), `nice`, `renice`, `lsof`, `init`, `rm` (`-rf`), `mkdir` (`-p -m`), `cp` (`-r -p -a`), `su`, and `test`/`[` (plus `/bin/{[,gunzip,zcat,lastb,egrep,fgrep}` symlinks).
  - Added 32 new LFS 13.1-systemd userland utilities (`journalctl`, `hostnamectl`, `timedatectl`, `localectl`, `systemd-tmpfiles`, `systemd-analyze`, `coredumpctl`, `printf`, `rmdir`, `install`, `stty`, `sha256sum`, `md5sum`, `login`, `usermod`, `groupdel`, `chpasswd`, `nologin`, `last`, `pstree`, `pidof`, `killall`, `pmap`, `pwdx`, `findmnt`, `mountpoint`, `lsblk`, `lslocks`, `uuidgen`, `ss`, RFC 1952/1951 DEFLATE `gzip`, and `awk`), verified via `cargo build --release`, `cargo check --release --features "smp pms"`, and **261 host unit tests passing with 100% success rate**.
- **Phase 29 — Scheduler Lock Re-Entry on the Foreign-Stack Path**:
  - `preempt_switch` no longer restores interrupt state inside its `SCHED` guard. The foreign-stack branch (a tick landing on an esp-wifi heap stack, API-002) used to `interrupts::restore(prev); return;` with the lock still held, which re-armed the level-2 and level-3 esp-wifi interrupts under the lock; the frame could then be abandoned with the owner set, and the next `SCHED.lock()` anywhere panicked with `Kernel Mutex deadlock detected`. Diagnosed from a gdb backtrace over the built-in USB-JTAG, to `preempt_switch` on the foreign-stack path.
  - Kernel `Mutex` now reports which lock and both call sites on a re-entry: `#[track_caller]` on `lock()` and an owner-site field cleared on release. Without it the panic named only the core, which is not actionable.
  - Added `tools/sd_console_soak.py`, the regression harness for this defect: repeated console `sdbench` runs, reported pass by pass, against a board that had panicked after 5 to 170 passes.
- **Phase 28 — A Real Hardware Watchdog**:
  - `kernel/src/drivers/watchdog.rs` now arms the RTC watchdog (`RWDT` stage 0, `ResetSystem`, 10 s) instead of only counting feeds, so a board frozen with interrupts masked is reset by hardware and recovers on its own; a reset from it is reported as `RTC Watchdog Reset` on the next boot.
  - The boot sequence feeds at each step whose duration is bounded (mounts, LittleFS, each userland rewrite, SD/FAT32), and the heartbeat task feeds every 500 ms as the steady-state authority.
  - Retiming applies to the hardware and feeds immediately; `/dev/watchdog` write and `WDT_IOC_FEED`/`WDT_IOC_SET_TIMEOUT`/`WDT_IOC_ENABLE` are now root-only, matching what this document already claimed.
  - Added `wdt timeout <N>`, `wdt off|on` and `wdt hang` (root-only self-test: mask interrupts and spin so the timer's recovery can be observed), plus a `hardware:` field in `/dev/watchdog` and `/proc/watchdog`.

### [0.1.0] - 2026-08-06

#### Added
- Initial release of EspressoOS monolithic `no_std` kernel in Rust for ESP32-S3.
- Preemptive multitasking driven by SYSTIMER at 100 Hz.
- 8 MB Octal PSRAM support with 1 MB reserved for PSRAM execution pool (32 slots of 16 KB).
- Dynamic ELF binary loader with literal fixup table relocations.
- Persistent EspFs log-structured filesystem on NOR flash.
- Wi-Fi Station (STA) driver with `smoltcp` IPv4 TCP/UDP stack and DHCP client.
- SSH-2.0 daemon supporting curve25519-sha256, ssh-ed25519, and chacha20-poly1305@openssh.com.
- Interactive `/bin/sh` shell with multi-stage pipelines and redirection.
- Initial suite of 35 userland binaries in `/bin/*`.

---

## License

Licensed under the **GNU General Public License, version 3 or later**. See
[LICENSE](LICENSE). Third-party notices, including the MIT licence of the
upstream EspressoOS project this tree is forked from, are in
[THIRD_PARTY.md](THIRD_PARTY.md).

## Contact

Author: **Jorge Gaspar Beltre Rivera**  
Project: **EspressoOS — A `no_std` Unix-like Operating System in Rust for ESP32-S3**


<p align="center">
  <a href="https://www.linkedin.com/in/jorge-gaspar-beltre-rivera/" target="_blank"><img src="https://user-images.githubusercontent.com/74038190/235294012-0a55e343-37ad-4b0f-924f-c8431d9d2483.gif" alt="LinkedIn" width="100"></a>
  <a href="https://github.com/JorgeGBeltre" target="_blank"><img src="https://user-images.githubusercontent.com/74038190/212257468-1e9a91f1-b626-4baa-b15d-5c385dfa7ed2.gif" alt="GitHub" width="100"></a>
  <a href="mailto:Jorgegaspar3021@gmail.com"><img src="https://user-images.githubusercontent.com/74038190/216122065-2f028bae-25d6-4a3c-bc9f-175394ed5011.png" alt="E-Mail" width="100"></a>

</p>

## Support

This project is developed independently. Even a small contribution helps me dedicate more time to development, testing, and releasing new features.


 <p align="center">
  <a href="https://www.paypal.com/donate/?hosted_button_id=2VLA8BWT967LU">
    <img src="https://www.paypalobjects.com/webstatic/icon/pp258.png"
         alt="Donate with PayPal"
         height="60">
  </a>
</p>
