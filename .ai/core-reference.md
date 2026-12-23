# ESPRESSOWATCH TECHNICAL REFERENCE

> **Project:** EspressoWatch (EspressoOS on the LilyGo T-Watch Ultra)
> **Purpose:** The authoritative lookup for externally defined facts this project depends on: the board's wiring and fitted parts, the ESP32-S3's memory and flash as fitted, the ESP-IDF and esp-hal contracts the kernel leans on, the FAT32 and SSH standards it implements, and the behaviour of the toolchain that builds it.
> **Authority:** Per `.ai/core.md`, consult this file before looking anything up online, and open the record behind any hardware fact before acting on it. A record is authoritative to the extent of its `status` and cited `sources`. When a better or newer source is found online, add or revise a record and notify the user.

This file records what an outside source (a datasheet, vendor manual, external repository, or measurement on this bench) says, plus observations that confirm or refute it. It does not record project history, build results, or discussion; those belong in `core-log.md`. It does not record project design choices unless an external fact forces them.

The schema is inherited from the Tang family's reference format. This project has no FPGA and no companion MCU: the ESP32-S3 is both, and the upstream kernel is a Rust `no_std` unikernel rather than the C firmware the schema was written around. `DEVICE` therefore names a fitted peripheral rather than silicon.

---

## 1. AI operating rules

```yaml
schema_version: 1

record_kinds:
  - BOARD      # the LilyGo T-Watch Ultra as wired: pins, buses, onboard parts, console
  - SOC        # ESP32-S3 memory, flash and the userland exec region as fitted
  - FLASH      # partition layout, where each filesystem lives, and its limits
  - DEVICE     # a fitted part: the CO5300 panel, the AXP2101 PMU, the XL9555 expander, the microSD card
  - PROTOCOL   # a wire or on-disk contract: FAT32, SSH transport
  - EXTERNAL   # behaviour owned by a dependency: esp-hal, esp-wifi, esp-println
  - TOOLCHAIN  # cargo, the esp Rust toolchain, espflash, esptool

statuses:
  VERIFIED:   "Primary source cited AND confirmed on this project's hardware or tools."
  SOURCED:    "Primary source cited; not yet confirmed on this project's hardware or tools."
  INFERRED:   "Derived from secondary sources, reverse inspection, or consistent observation; no primary source. Flag before relying on it."

rules:
  - "One fact or one tightly coupled fact group per record."
  - "Every record cites at least one source with enough detail to re-check it: repository path plus symbol, file and line, register name, datasheet revision, or tool version."
  - "Separate what the source says (statement) from what it means for this project (consequence)."
  - "Diagnostic or implementation limits chosen by this project are never recorded as standard or device limits. A transfer ceiling this firmware chose is not a FAT32 or SD limit."
  - "A record holds what is true now. When a fact changes or proves wrong, edit the record in place: revise statement and consequence, update verified_date and sources, and end verification with 'Revised <date> (core-log entry N): <what changed>'. Git and core-log.md keep the history; this file does not."
  - "Before acting on a record, check that the code paths and symbols it cites still exist; fix the record in the same cycle if they do not."
  - "Never reuse a record_id. When a record is folded into another, or split, move its id to the retired-id table in section 8 with the record that now holds its facts, after checking that every fact still true has been carried across."
  - "An INFERRED record must say how it was inferred, in verification."
  - "A fact that came from measurement on this bench is a source: cite the log entry and the tool that produced it."
  - "Verify on-disk state from a tool that reads the disk, never through a host driver that caches: `statvfs` and `df` on a mounted card report the kernel's own accounting, so a filesystem that never writes a field looks correct while the field is stale. This cost two cycles on the FSInfo count (FS-007, FS-008)."
  - "This bench has two host interfaces on the same /24 -- wired `enp4s0` at 10.10.0.42 and wireless `wlp5s0` at 10.10.0.30 -- and the board reaches the network over the wireless one. A limited broadcast to 255.255.255.255 leaves by the wired interface and never reaches the board, so a Reticulum test that relies on broadcast silently delivers nothing; send unicast to the board's address, or to its subnet broadcast on the right interface. ICMP sometimes works across the pair by accident, so ping succeeding is not evidence that a broadcast arrived."
  - "A host mount also REPAIRS on-disk state behind your back: Linux's vfat driver rewrites the FSInfo free count and restores the clean-shutdown flag on unmount, so a mount/unmount cycle can silently fix a defect and leave the next measurement looking like a success. Treat a correction seen only after the volume was mounted on a host as unattributed -- it may be the host's, not the firmware's -- and test write paths with the card in the device under test and the host's hands off it."
```

---

## 2. Topic catalog

```yaml
- topic_id: BRD
  name: "LilyGo T-Watch Ultra as wired"
  description: "The board's GPIO allocation, the AMOLED and its QSPI bus, the I2C bus and every device on it, the microSD slot and the chips that share its SPI bus, and the native USB console."

- topic_id: SOC
  name: "ESP32-S3"
  description: "Flash and PSRAM as fitted, the SRAM heap, and the PSRAM exec region userland runs from."

- topic_id: FLS
  name: "Partitions and where each filesystem lives"
  description: "The partition table, the writable espfs root, littlefs, the size limit of the tmpfs, and the hand-divided sectors of the NVS partition."

- topic_id: DEV
  name: "Fitted peripherals"
  description: "The CO5300 AMOLED controller, the AXP2101 power management IC, the XL9555 expander and the microSD slot: their register maps, their limits, and the protocol details that bite."

- topic_id: FS
  name: "FAT32"
  description: "The on-disk structures the kernel parses: BPB, FAT chain, directory entries and long names."

- topic_id: SSH
  name: "SSH transport"
  description: "The connection-protocol contract the server implements, and the terminal disciplines that must not be applied to binary channel data."

- topic_id: RNS
  name: "Reticulum"
  description: "The node's wire format and the Rust crate it is built on: hash derivations, announce layout, and what that crate does and does not provide."

- topic_id: TOL
  name: "Toolchain"
  description: "cargo and the esp Rust toolchain, espflash, esptool, and the build and flash recipe."

- topic_id: API
  name: "Kernel-facing contracts"
  description: "Behaviour of esp-hal and esp-wifi, and of this kernel's own primitives, that the scheduler has to respect."
```

---

## 3. Active routing

| Question | Read |
|---|---|
| Which pins does the board allocate, and which bus carries what | `BRD-001` |
| Which pins drive the panel, and where is its drawable rectangle | `BRD-001`, `DEV-001` |
| Why can nothing be read back from the panel | `DEV-001` |
| How are the panel's pins routed, and why is one lane dead | `DEV-003` |
| What is the transaction shape for one register write | `DEV-002` |
| Why does a correct-looking driver show nothing, or a uniform colour | `DEV-002` |
| Which pins does the SD slot use, and which chip selects share the bus | `BRD-003` |
| Why does the card report no card when its rail says it is enabled | `BRD-003`, `DEV-004` |
| What cluster size, partition type and label does this card have | `DEV-005` |
| Which rail supplies which part, and are they on at boot | `BRD-004` |
| Which expander pin switches panel power, and is it already closed | `BRD-005` |
| Which bootloader runs, and why is the console silent | `BRD-002`, `FLS-001` |
| How does the console reach the host | `BRD-002` |
| What real-time clock does the board have | `BRD-006` |
| How much PSRAM and flash is there, and how is it carved up | `SOC-001`, `SOC-002`, `FLS-001` |
| Why does userland fault on its first instruction from PSRAM | `SOC-002` |
| How large is the instruction cache, and what does esp-hal do to it | `SOC-003` |
| How fast do flash and PSRAM run, and what does 120 MHz need | `SOC-004` |
| How long does a first boot after a partition change take | `FLS-002` |
| Which NVS sectors are in use, and which is free | `FLS-003` |
| How is a cluster chain walked | `FS-001`, `FS-003` |
| How is a long filename stored | `FS-002` |
| Why does bulk output stall at a channel boundary | `SSH-001` |
| Why does a binary stream arrive with extra bytes | `SSH-002` |
| How is aes128-gcm@openssh.com framed, and what advances its nonce | `SSH-003` |
| How does an SFTP client decide a path is a directory | `SSH-004` |
| Why did a large SSH packet hang the connection | `API-010` |
| In what order may a FAT file be written safely | `FS-004` |
| What does the FAT32 dirty bit mean, and who maintains it | `FS-005` |
| Why do two different filenames collide on disk | `FS-006` |
| Must the FSInfo free-cluster count be maintained | `FS-007` |
| Is BPB_FSInfo relative to the volume or the FAT | `FS-008` |
| In what order may a FAT file be deleted safely | `FS-009` |
| What must a new FAT directory start with | `FS-010` |
| Why can a FAT rename not be atomic | `FS-011` |
| When may a failed operation clear the clean-shutdown bit | `FS-012` |
| Why is a FAT write path quadratic without a chain cache | `FS-013` |
| Why does listing a large FAT directory stall the board | `FS-022` |
| What does fsck.fat -a do with orphaned chains | `FS-014` |
| How must a truncate order its entry write and chain free | `FS-015` |
| Where may a slow chain free be deferred to | `FS-016` |
| Where must free space be read from | `FS-017` |
| Which cipher is chosen when both sides offer several | `SSH-005` |
| Why does a client reject a server whose MAC list is empty | `SSH-005` |
| How is the image built and flashed | `TOL-001`, `TOL-002` |
| Why is a newly written userland binary not present on the board | `TOL-003` |
| Why does holding a lock disable interrupts | `API-001` |
| Why does the scheduler see a frame on no task's stack | `API-002` |
| Why did the BLE bring-up fault intermittently with IllegalInstruction or LoadProhibited | `API-019`, `API-020`, `API-018`, `API-002`, `API-003` |
| Why must a cache write-back run with interrupts masked | `API-019` |
| What must a hand-built initial task frame set in PS | `API-020` |
| Why must the PID 1 supervisor not block in wait for /bin/init | `API-021` |
| How does the panel console avoid polling for input and output | `API-022` |
| What may the other core do while this one uses flash or flushes the caches | `API-023`, `API-019` |
| Why not stop the other core with park_core | `API-023` |
| When may an exited task's stack be freed on two cores | `API-024` |
| Why did reading a child's output to EOF before waitpid hang | `API-026` |
| Who owns the glass, and why do scripts not do job control | `API-027` |
| What does a glass owner read its input from, and how does it set its margin buttons | `API-028`, `DEV-023` |
| How does gbc draw its controls and park the network | `DEV-018`, `DEV-023` |
| Why does the whole board freeze during a bulk SSH transfer | `API-003`, `API-001` |
| How does a frozen board recover without a human pressing reset | `API-004`, `API-001` |
| Why does a lock report itself re-entered after an interrupt | `API-005`, `API-001`, `API-003` |
| Why does a closed socket panic the net task | `API-006` |
| How do I read the real ARP and route tables | `API-007` |
| Where must a socket wait for data | `API-008` |
| How does a program draw on the display | `DEV-007` |
| Why is drawing a full screen slow when the bus is fast | `DEV-008` |
| How does the emulator reach full speed, and which core sends its frames | `DEV-016` |
| What keeps the emulator's frame writes from tearing on the panel | `DEV-020` |
| How accurate is the Game Boy APU's register behaviour | `DEV-021` |
| When does the Game Boy core apply hardware timing between I/O accesses | `DEV-022` |
| Why does a game that polls STAT or rewrites palettes every line not slow the Game Boy core | `DEV-022` |
| How are overlapping sprites resolved against the background | `DEV-017` |
| What does reading a CGB palette data register return, and why did Alice in Wonderland fade in wrong colours | `DEV-024` |
| What Game Boy d-pad and A/B controls are drawn on the glass and where | `DEV-018` |
| What speaker amplifier is fitted, and how is Game Boy audio played | `DEV-019` |
| How does the panel console draw text | `DEV-009` |
| What is drawn in the glass margins around the framebuffer | `DEV-011` |
| How does a launcher app like Files claim the margins and receive button presses | `DEV-023`, `API-028` |
| How does the home launcher receive icon taps and get the glass back from an app it started | `DEV-023`, `API-027` |
| How does a program get its arguments and environment, and how does a `#!` script start | `API-029` |
| Why does a variable set in one shell not appear in another, or in a child | `API-029` |
| How does Files or xdg-open decide which app opens a file, and how is the choice overridden | `API-030` |
| Where do the image's data files (desktop entries, mime.types) come from, and when are they replaced | `API-030` |
| How does the Launcher build its icon grid and order, and how is an app added to it | `API-030` |
| Which glyph tables does the firmware font resolve, and where do the arrow glyphs come from | `DEV-012` |
| How is the DRV2605 haptic motor driven, and why must its rail be raised first | `DEV-013`, `BRD-005` |
| How is the CST9217/CST9220 touch controller brought up and polled | `DEV-014` |
| How do the glass margin buttons act on touch | `DEV-011`, `DEV-013`, `DEV-014` |
| What is drawn in the top status strip above the framebuffer | `DEV-015` |
| Which timezone does the status strip show, and how is it changed | `DEV-015` |
| Why does the BLE keyboard take 45 s to type, or refuse to reconnect; how does it pair | `DEV-010` |
| How does a program read Bluetooth state and the devices seen, and does the watch advertise | `API-031` |
| Where does a small persistent setting go | `FLS-003` |
| Is the systimer tick frozen, and why does the CPU never idle | `API-014` |
| Why does a program that sleeps still burn CPU | `API-015` |
| How does one task wait for another to finish | `API-016` |
| Why do two tasks wedge in `ready` and never exit | `API-017` |
| Why does a UDP send fail when nothing was bound | `API-009` |
| How is a frozen board inspected without a debug probe | `TOL-004` |
| Why must a full flash dump never be committed | `TOL-005` |
| What must IO_MUX and the GPIO matrix hold for a pad to drive | `API-011` |
| How is a Reticulum identity and destination hash derived | `RNS-002` |
| Why is the node's announce 167 bytes, and what is in it | `RNS-003` |
| Can a Rust Reticulum crate be linked into this `no_std` kernel | `RNS-001` |
| Why does the build fail inside the userland step with a rust-src error | `TOL-006` |
| How is a Reticulum path request addressed | `RNS-004` |
| Why did a double lock reboot the board | `API-012` |
| How does a Reticulum link handshake and proof work | `RNS-005` |
| How are link packets encrypted | `RNS-006` |
| What is the LXMF message format, and what does its signature cover | `RNS-007` |
| Why is an announce payload sometimes 148 and sometimes 189 octets | `RNS-008` |
| Can a msgpack crate be linked into this kernel | `RNS-009` |
| What app data does an LXMF delivery announce carry | `RNS-010` |
| Why does a sent message sit at 50 percent and never arrive | `RNS-011` |
| Can the node reply to a peer that never announced | `RNS-012` |
| Why is a Reticulum node silent after a power cycle | `RNS-013` |
| How does a client ask an LXMF node for telemetry | `RNS-014` |
| How does a node answer a peer that never announced | `RNS-015` |
| Why does a client drop a reply that was sent before its delivery proof | `RNS-016` |
| Which hash names the sender of an LXMF message | `RNS-017` |
| Does a valid Reticulum signature authorise the sender | `RNS-018` |
| How is an NMEA position field split into degrees and minutes | `RNS-019` |
| What may set the clock, and which source wins | `TOL-007` |
| Why does building a userland binary directly fail at link | `TOL-008`, `TOL-003` |
| Where do the Game Boy test ROMs come from, and how is the emulator core scored | `TOL-009` |
| Why does a board boot-loop when espfs needs formatting | `API-013` |
| Why did the board take a minute to boot, or boot-loop, with a large espfs log | `FS-018`, `API-013` |
| When does espfs compact automatically, and how long does compaction take | `FS-019` |
| Why did files read back as garbage and vanish on reset after a compaction | `FS-020`, `FS-019` |

---

## 4. Fast lookup index

One line per live record, in the order of section 5. Retired ids are in section 8.

```yaml
BRD-001: "The LilyGo T-Watch Ultra is an ESP32-S3 with 16 MB flash and QUAD 8 MB PSRAM; the AMOLED is a CO5300 on four QSPI lanes (SCLK 40, D0-D3 38/39/42/45, CS 41, RST 37, TE 6), and every other peripheral shares one I2C bus (SDA 3, SCL 2): AXP2101 0x34, XL9555 0x20, PCF85063A 0x51, DRV2605 0x5A, CST9217 0x1A; a second SPI bus (SCK 35, MOSI 34, MISO 33) is shared by the SD slot (CS 21), LoRa (CS 36) and NFC (CS 4); GNSS is UART1 38400 on TX 43 / RX 44 / PPS 13 and the speaker is I2S on BCLK 9 / WS 10 / DOUT 11"
BRD-002: "The console is the ESP32-S3 native USB Serial/JTAG at 303a:1001 with no bridge; an ESP-IDF bootloader built for UART0 prints nothing here, so a silent port means either that bootloader or a fault before the first write, and a v5.3.1 bootloader additionally refuses an image with no app descriptor"
BRD-003: "The microSD slot shares the second SPI bus at SCK 35 / MOSI 34 / MISO 33 with select on GPIO 21, and its supply is the PMU ALDO1; the same bus carries LoRa at CS 36 and NFC at CS 4, so every other select must be parked high or the card answers nothing"
BRD-004: "The AXP2101 LDO enable register 0x90 reads 0x17 at boot on this board, so ALDO1 (SD), ALDO2 (display), ALDO3 (LoRa) and BLDO1 (GNSS) are already enabled while ALDO4, BLDO2 and DLDO1 are off; ALDO1 sits at code 0x0D which is 1.8 V while ALDO2 is 0x1C which is 3.3 V, and the PMU keeps this state across an ESP32 reset"
BRD-005: "The XL9555 at 0x20 switches panel power on P07, haptics on P06 and LoRa on P05, with CONFIG0 0x06 and OUTPUT0 0x02 where a CONFIG bit set means input; on this board CONFIG0 reads 0b01111111 and OUTPUT0 0b11111111, so P07 is already an output and already high"
BRD-006: "A PCF85063A real-time clock answers at I2C 0x51 on this board and is undriven, so wall time starts at 1970 until the GNSS or SNTP sets it, and Reticulum refuses to announce on a wrong timestamp"
SOC-001: "The board has 16 MB of flash and 8 MB of PSRAM fitted in QUAD mode; building esp-hal with octal-psram instead means the initialisation does not find the part and the board fails before printing anything, and with quad-psram 6291456 bytes reach the heap at 0x3c480000"
SOC-002: "Userland executes from a 2 MB PSRAM region carved into 32 slots of 48 KB text and 16 KB data, with the text half mapped on the instruction bus at 0x43800000 and the data half directly above it; 0x42800000 does not work because an icache MMU entry serves both IROM and DROM and those entries already carry the data cache pages behind the kernel heap, so the first fetch faults with LoadProhibited at 0x42800003"
SOC-003: "The ESP32-S3 instruction cache is 16 or 32 KB, set by bit 2 of EXTMEM_ICACHE_CTRL_REG 0x600C4060; esp-hal 0.23.1 sets 32 KB at reset and its PSRAM setup then cuts it to 16 KB although the linker script reserves 32 KB, so the vendored copy keeps 32 KB, which took a 2,000-frame double-speed Game Boy run from 988 frames over budget to 5"
SOC-004: "Flash and quad PSRAM run at 120 MHz only with a read delay measured on the board; the vendored esp-hal sweeps ESP-IDF's 12 sampling points at boot, falls back to 80 MHz without a clear answer, and SPI1 flash commands must drop the bus to 80 MHz because they share the delay registers with the caches"
FLS-001: "The app image is written at 0x20000 into a 4 MB factory slot; the bootloader at 0x0 is not built by this tree, and a v5.3.1 ESP-IDF bootloader will not start an image with no app descriptor, so the combination that boots is a v5.1 bootloader, this project partitions.bin at 0x8000 and the kernel at 0x20000"
FLS-002: "Root is a writable espfs partition 0x7D0000 bytes at 0x820000, with ramfs at /tmp /run /mnt, procfs, sysfs and devfs; a first boot after a partition-table change finds no superblock and formats the partition, which stalls the boot for about ninety seconds and installs 220 binaries"
FLS-003: "The 24 KB nvs partition is six 4096-byte sectors, one record per sector behind a four-byte magic: EWC1 Wi-Fi, ESHK SSH host key seed, ERNS Reticulum identity, ERPK peer keys; on this watch sector 3 holds a stale ESP-IDF NVS page instead of ERAL, and sector 5 at 0xe000 is the shared settings record ESET, where small values go as tags"
DEV-001: "The CO5300 AMOLED is 410x502 with 45-degree chamfers, so the largest whole rectangle is 320x400 inset 45 pixels on every side, and the controller RAM begins 22 columns left of the glass so every x needs that offset; the module has no read line, so nothing on the glass can be read back"
DEV-002: "A CO5300 register write is command 0x02, a 24-bit address holding the register in bits 15:8, then the payload, all on ONE lane; a pixel write is 0x32 with address 0x002C00 single-lane then a FOUR-lane payload with two bits per lane per clock and the high nibble first, and a chip-select edge ends the burst so command and payload share one select window; quad command and address are ignored, 0x32 with a single-lane payload gives a uniform colour, 0x2C gives nothing, and low byte first inverts the colours"
DEV-003: "The panel pads on GPIO 38, 39, 40, 42, 45, 41 and 37 have no IO_MUX SPI function, so they go through the GPIO matrix and each needs its output driver on; in a four-lane write D1 at GPIO 39 is driven too, and routing it as a plain MISO leaves it at out_sel 256 with the enable bit clear so the payload arrives with one lane dead"
DEV-004: "An SD card initialises at 3.3 V and only drops to 1.8 V after both sides agree, so a card whose supply is held at 1.8 V from reset never answers; this board comes up with ALDO1 enabled at code 0x0D, which is 1.8 V, and the enable bit reading set makes the rail look healthy while the card stays dark"
DEV-005: "The card fitted on this bench is SDHC with 15601664 sectors of 512 bytes, 7618 MiB, holding one FAT32 partition of type 0x0c at LBA 2048 with 512-byte sectors, 8 sectors per cluster so 4096 bytes per cluster, 1946140 clusters and the label ESPWATCH"
DEV-007: "The display primitive is a 320x400 RGB565 framebuffer in PSRAM exposed as /dev/fb0: a client writes pixels at a byte offset or maps the frame with FBIO_MAP for direct writes, then calls FBIO_PRESENT or FBIO_PRESENT_BAND, which pushes the frame or one horizontal band over SPI3 in 18 ms for the full frame using DMA in 25 KB chunks staged through DRAM. One buffer and never refreshed on a timer, so an idle board stays idle with a frame already on the glass"
DEV-008: "The drawing layer is embedded-graphics 0.8 over /dev/fb0, no_std and allocator-free, with bulk fills written as rows and draw_iter coalescing pixels into runs. Fb::open asks FBIO_MAP for the frame's direct PSRAM address and then writes pixels there with no syscall or copy when mapped, falling back to /dev/fb0 writes otherwise; presenting the whole frame over SPI with DMA takes 32 to 33 ms, FBIO_PRESENT_BAND pushes one band, and fbanim (a moving 32x32 block in a 32-row band) measured about 600 to 636 fps"
DEV-009: "The panel console draws Lumen into the framebuffer at one dot per pixel, 45 columns by 40 rows in the 320x400 window, with the screen model provided by the vt100 crate (cursor addressing, erase display/line, alternate screen, scroll regions, SGR foreground and background colours mapped to RGB565, bold, dim, italic, underline, inverse and blink, plus wide-character cells) rendered incrementally from a row shadow; glyphs must resolve through drivers::font because Lumen has side bearings and font_box is full bleed, so a Lumen-only lookup renders every frame character as '?', and the panel session reports 45x40 through TC_WINSIZE"
DEV-010: "The K06 keyboard needs pairing: unpaired it withholds input for 45 to 47 s after link-up and refuses an unbonded host on reconnect (0x3E); with LE legacy Just Works pairing before discovery and the bond stored, it types within a second of link-up and reconnects after a watch reset with the stored key"
DEV-011: "The 45-pixel margins around the 320x400 framebuffer carry the TinyDesk button chrome: five slots down each side column (y 45..444) and three across the bottom strip (y 445..501), each a two-pixel violet 0x58CB outline with a 10-pixel corner radius over a dark grey 0x10A2 fill, rounded where a button faces the framebuffer and at the ends of a group and square where it meets its neighbour along the glass, with the gaps and surroundings black, the three bottom buttons labelled Next, Enter and Quit at 2x in bright green 0x07E0, the left column labelled OPT, APPS, ABCD, ABCD, ABCD rotated clockwise at 2x (the emulator uses the second for LOAD/SAVE), and the right column showing an unlabelled green 0x07E0 Hold button at the top followed by the upright arrows left, right, up, down; slot bounds are floor(i*H/N) so the right and bottom slots take the spare pixels, and each window starts one black pixel left (and one row up for columns) because the controller drops the first row and column of a window; holding the top-right button clears the other side-column labels in either mode, and while gbc owns the glass the lower two slots of each side and the whole bottom strip are blacked out and inert"
DEV-012: "The firmware font resolves through drivers::font::glyph over three tables with one cell format (7x10, bit 6 leftmost): font_lumen ASCII 32..126, font_box 41 box-drawing and block glyphs U+2500..U+2593 full bleed, and font_symbol the four arrows U+2190..U+2193 redrawn because Lumen's own arrows collapse into blobs at 7x10; the box and arrow tables are generated by tools/box_glyphs.py and tools/symbol_glyphs.py"
DEV-013: "The DRV2605 haptic amplifier at I2C 0x5A drives an ERM motor and needs XL9555 P06 raised first; STATUS 0xE0 identifies it, FEEDBACK bit 7 (read 0x36) says ERM so effect library 1 is selected, MODE 0x01 is written 0x00 (internal trigger), and a tap writes WAVESEQ1=effect, WAVESEQ2=0 and GO 0x0C=1; exposed as /dev/haptic0 with ioctls 0x4801..0x4804 and a haptic userland command"
DEV-014: "The CST9220/CST9217 touch controller at I2C 0x1A is brought up with the 0xD1 0x01 command-mode entry, reads 0xD1FC checkcode 0xCACA4E20, 0xD1F8 resolution 410x502, 0xD204 chip type 0x9220 and 0xD208 fw 0x01000003, then 0xD1 0x09 normal mode; a report is the 15-byte block at 0xD000 acknowledged with 0xD000=0xAB, a fresh press requires byte0=0x06, byte6=0xAB and 1-2 fingers, held contact reports continue and must refresh the gesture, coordinates are x=(b1<<4)|(b3>>4) and y=(b2<<4)|(b3&0xF) in panel coordinates, and release is inferred after 100 ms without contact; INT is GPIO 12 with internal pull-up and gates polling (repeated idle reads wedge esp-hal's blocking I2C on NACK), exposed as /dev/touch0 with ioctls 0x4901..0x4903"
DEV-015: "The top status strip occupies panel rows 1..43 above the 320x400 framebuffer in white on black using Lumen 7x10 cells: DD-MM date at 1x left, HH:MM clock at 2x centred at x=200, and 100% battery label at 1x right, all baseline-aligned with one scale-2 cell between fields; date and clock use the fixed offset from /etc/timezone (America/Phoenix seeded by default, wall clock stays UTC), it is painted at boot and repainted by a 1 Hz task when the minute, timezone or clock-set state changes, and /proc/statusbar reports its fields, timezone, UTC offset, bounds, pushes and failures"
DEV-016: "gbc runs at the Game Boy rate because the next frame is emulated on core 1 while a priority-41 task on core 0 sends the last one; both pixel buffers hold one-byte palette numbers so they fit internal RAM, and the sender and SPI driver run from RAM because from flash they evict the emulator from the instruction cache both cores share"
DEV-017: "Game Boy sprite priority is resolved before background priority: an opaque higher-priority sprite hidden by BG still masks lower-priority sprites, so the background shows instead; the Rust gnuboy port in vendor/gnuboy/src/lcd.rs restores the captured background pixel there, while C gnuboy lets the lower sprite show through"
DEV-018: "While gbc runs, it draws TinyDesk's Game Boy control cluster on the lower glass through GLASS_BLIT, in visible-glass panel pixels: an upright 148 px violet-outlined d-pad at x 44..191, y 343..490 with 5 px rounded tips, and 74 px A and B circles centred at (350,378) and (290,460), with Lumen glyphs at 3x in green 0x07E0 on the grey 0x10A2 faces; touch uses 111 px A/B discs (nearest centre wins) and a 94 px d-pad disc around (118,417) with an 8 px dead centre"
DEV-019: "The MAX98357A speaker amplifier is on I2S0 master TX (Philips, 16-bit stereo, BCLK GPIO 9 / WS GPIO 10 / DOUT GPIO 11) with its supply on AXP2101 BLDO2 raised to 3.3 V, exposed as /dev/snd0 with ioctls 0x5001 start, 0x5002 stop, 0x5003 status and 0x5004 set volume; 48000 Hz is a rate esp-hal 0.23.1's I2S clock calculator divides exactly (mclk divider 13 + 1/48) while 44100 and 16009 make it program a malformed fractional divider, and the driver plays from a 32 KB PSRAM ring into a heap-allocated 16368-byte internal-SRAM circular DMA buffer of four 4092-byte descriptors on DMA_CH1 at task priority 40, resampling by smoothed ring fill level and stopping a session when its owner exits or is reaped; a larger static .bss DMA buffer made the board crash around fifteen seconds into boot with InstrProhibited or IllegalInstruction, while the heap-allocated buffer boots"
DEV-020: "The CO5300's tearing-effect output is on GPIO 6; with TEON M=0 the line is high through the vertical porch and low while rows scan, so its rising edge ends the last active line and its falling edge starts the next frame's first active row, measured on this board as a 16638 us period (60 Hz) with a 451 us high pulse. The frame sender polls GPIO 6 directly and starts each scaled frame write only in one of two safe windows: after the rising edge before the beam reaches the image's top row, or after the beam passes the image's bottom row and before it returns to the top for the next frame; starting elsewhere shows old rows above new ones"
DEV-021: "The Game Boy APU runs on a 512 Hz DIV-APU frame sequencer whose 8 steps clock length at 0 and 4, sweep and length at 2 and 6, and envelopes at 7; length timers count 64 (256 on wave) and disable the channel at zero; sweep checks overflow on trigger when shift is nonzero, treats period 0 as 8, and disables the channel on overflow or on a direction change after subtraction; channel DACs disable the channel and block triggers; APU registers read back fixed 1 bits, power-off clears them while leaving wave RAM, and writes are ignored while off"
DEV-022: "The Game Boy core keeps hardware time in half-dot units (2.097 MHz) and advances the divider, timer, serial port, LCD, APU and RTC lazily: a register write, a sound register read and a DIV or TIMA read sync to the instruction's last machine cycle, other register reads and CGB palette writes sync only when an event is already due, and at each instruction boundary any due LCD, timer or serial event is applied first. The divider, timer and serial port run from the CPU clock (twice as fast per wall second in CGB double speed) while the LCD, APU and RTC keep wall time, and the cartridge RTC also syncs on RTC latch and register accesses"
DEV-023: "A graphics program sets a 13-slot margin layout with GLASS_SET_LAYOUT (0x4B03), holds graphics with GLASS_GRAPHICS (0x4B02) and may draw anywhere on the glass with GLASS_BLIT (0x4B04) on /dev/glass, reads Linux input events from /dev/input/event0 (API-028), and parks the network only through a separate WLAN_PARK (8) request on /dev/wlan0; the /dev/touch0 app and home modes and the /dev/wlan0 emulator requests were removed"
DEV-024: "Reading BCPD or OCPD returns palette memory at the index BCPS or OCPS selects, so after an auto-incrementing write it is the next byte; games that fade by reading colours back, such as Alice in Wonderland, depend on it, and the core does not model the mode-3 palette lockout"
FS-001: "A FAT32 BPB carries the sector size, sectors per cluster, reserved sector count, FAT count, root cluster and FAT size, and every cluster number is read against those rather than assumed"
FS-002: "Each long-filename entry holds 13 UCS-2 code units, is sequence-numbered, and the entries are stored in reverse order immediately before the 8.3 entry they belong to"
FS-003: "A FAT entry's next cluster is the low 28 bits of the 32-bit word, with the top four bits reserved, and the end of a chain is any value at or above 0x0FFFFFF8"
SSH-001: "SSH channels are window-controlled: the peer advertises a window and the sender must stop when it reaches zero until a WINDOW_ADJUST arrives, so a server that ignores the adjust while producing bulk output stalls permanently"
SSH-002: "ONLCR is a terminal output discipline, not part of the SSH channel protocol, and applying it to channel data rewrites every 0x0a as CRLF and corrupts any binary stream"
SSH-003: "aes128-gcm@openssh.com and aes256-gcm@openssh.com (RFC 5647) send the 4-byte packet length in the clear as AAD, encrypt the rest with a 16-byte tag, and use a 12-byte nonce made of a 4-byte fixed field plus an 8-byte invocation counter that advances once per encrypted packet -- not the SSH sequence number, so the plaintext key-exchange packets do not count"
SSH-004: "SFTP version 3 frames every packet as a uint32 length followed by a type byte and request id, and a client reads ATTR_PERMISSIONS as a whole POSIX st_mode -- S_IFDIR versus S_IFREG decides whether a path is a directory -- so permission bits alone make a directory look like a file; a client also ends a session by sending CHANNEL_EOF and waiting for the server to close"
SSH-005: "RFC 4253 section 7.1 selects the first algorithm on the CLIENT's name-list that the server also supports, not the server's preference, and a strict client rejects a peer whose MAC name-list is empty -- AEAD ciphers never use a MAC, but the field must still be present and non-empty"
API-010: "An SSH reassembly buffer must hold at least one whole packet, because a receiver cannot consume a partial packet and will stop reading once its buffer is full, so a limit smaller than the largest packet a peer may send deadlocks that connection with the TCP receive buffer full"
FS-004: "FAT has no journal, so write order is the only crash safety: a chain and its data must be on the card before the directory entry that publishes the file, which makes an interruption cost orphaned clusters -- reclaimed by fsck -- instead of a directory entry pointing into free space, which a PC would cross-link with later allocations"
FS-005: "In FAT32 the clean-shutdown flag is bit 31 of the FAT entry for cluster 1, alongside a hard-error bit at bit 30: cleared means the volume was not unmounted cleanly and a checker should verify it, and Linux's vfat driver clears it on an rw mount and restores it on unmount, so a mounted card reads as dirty"
FS-008: "BPB_FSInfo is a sector number relative to the START OF THE VOLUME, not to the first FAT, so it is added to the partition LBA; adding it to the FAT LBA instead reads a sector inside FAT1, whose contents will not carry the FSInfo signatures, and a signature-guarded update then silently does nothing"
FS-009: "Deletion in FAT is the mirror of creation: the directory entry must be unpublished before its chain is freed, because the reverse order leaves an entry naming clusters the FAT calls free, which a later allocation hands to another file, whereas the safe order costs only orphaned clusters that a checker reclaims"
FS-010: "A FAT directory owns a cluster like a file does, and its entry must name that cluster; it begins with two 11-byte entries, dot pointing at itself and dot-dot at its parent, where a child of the root stores zero rather than the root's cluster number because the root has no parent entry"
FS-011: "FAT has no rename operation, so a rename writes a new directory entry describing the same clusters and then deletes the old one; the order is chosen so an interruption leaves two names sharing one chain, which a checker repairs, rather than an orphaned chain, which loses the file"
FS-012: "The FAT clean-shutdown bit must be cleared only after an operation is certain to mutate the volume and set again only when it has finished, so a request that is refused for a reason it could have discovered first -- a name that does not exist, a directory that is not empty -- leaves the volume exactly as clean as it found it"
FS-013: "A FAT chain is a linked list with no index, so reaching cluster n from the first costs n reads; a write path that re-walks the chain on every call therefore costs O(clusters) per call and O(clusters squared) for a sequential transfer, which is fast on small files and pathological on large ones"
FS-014: "fsck.fat -a does not free an orphaned cluster chain, it salvages it into a file named FSCKnnnn.REC, so the cluster count does not fall and the file count rises by one per chain; the space is only recovered by deleting those files deliberately"
FS-015: "Truncating a file must write the empty state into the directory entry before freeing the old chain, because the entry write is what makes the file a valid empty file, and an interruption between the two steps must leave a complete empty file plus an unreferenced chain rather than an entry naming clusters the FAT already calls free"
FS-016: "A deletion may answer the client after unpublishing the name and release the chain afterwards, because the name is what makes the data reachable and its removal is the whole of what the client asked for; freeing the clusters is bookkeeping that can be done in slices between other work, and a slice interrupted at any point leaves clusters marked used but unreferenced, which a checker reclaims"
FS-017: "Free space must be read from the volume's own summary sector rather than from anything cached in memory, so that what the filesystem reports to a client agrees with what a peer checker reports for the same card; and a summary that cannot be read must be reported as a full volume rather than an empty one, because under-reporting free space only refuses work that might have succeeded while over-reporting starts work that will fail"
FS-006: "Uniqueness in a FAT directory is a property of the 11-byte 8.3 name, not the long name: two long names that differ only past the point where the short name is truncated reduce to the same 8.3 name, and a directory then holds two entries with identical short names, which fsck reports as a duplicate directory entry and resolves by renaming one to FSCK0000.000"
FS-007: "FSInfo records a free-cluster count at offset 488 of the sector named in BPB_FSInfo, behind the lead signature 0x41615252 and the structure signature 0x61417272 at offset 484; 0xFFFFFFFF means unknown, and a writer that allocates without decrementing it leaves a summary that every checker reports as wrong"
FS-018: "Espfs is an append-only log whose replay calls splice_extent per Write record; splice_extent drained, rebuilt and re-sorted the whole extent list every time, making replay quadratic in the number of records -- at ~13k records (mostly /var/log/messages, /var/log/syslog and .sh_history appends) replay alone took ~50 s and outran the 10 s RTC watchdog because replay had no feed. An O(1) append fast path when a write starts at or past the last extent, plus a watchdog feed every 64 records in replay, brought boot to the shell down from 55-70 s to 5.7 s on a reset"
FS-019: "Espfs compacts automatically when the active half is at least 60% used and at least a quarter of the live bytes are dead, both at mount after replay and in append before writing; compaction erases only the destination range as records reach it (64 KiB ROM block erase at 0x40000a08, unlock 0x40000a2c, sector fallback at unaligned ends) and rewrites files in 16 KiB chunks, bringing a 1.6 MB compaction from ~19 s with a full-half erase to ~10.4 s"
FS-020: "Espfs must verify or erase the flash ahead of every append, because compaction erases only as far as it copies and the rest of the half still holds an older log; a record programmed over it fails its CRC and hides itself and every later record from replay, so espfs blanks ahead sector by sector and compacts at mount when the log ends in a damaged record"
FS-021: "FAT32 held the filesystem Mutex across a whole file read and the Mutex masks interrupts, so a large SD read starved the heartbeat past the 10 s RTC watchdog and reset the board; reads are now chunked with the lock dropped between chunks, a per-inode chain cursor avoids re-walking from cluster 0, and SD block waits and directory scans feed the watchdog"
FS-022: "A FAT32 directory scan that re-walks the cluster chain and re-reads the containing sector for every 32-byte entry is quadratic on large directories and can wedge the board while holding the filesystem lock; DirScan keeps the chain cursor and last sector across entries, and readdir, name lookup, free-slot scans and short-name checks all use it"
TOL-001: "The image is built with cargo against the esp Rust toolchain and flashed by saving a full image with espflash and writing it at 0x20000 with esptool, because espflash 3.3.0 connects over the native USB port for board-info but has not been confirmed to flash, so esptool remains the writer"
TOL-002: "The esp toolchain's rust-src is pruned and cannot build a std-using component, which is worked around with a full nightly rust-src at ~/esp-rust/esp-os, and the build must be pointed at that rustc"
TOL-003: "A userland binary must be named in the APPS list in kernel/build.rs, which rebuilds and embeds it into the espfs image at kernel build time, so a new binary that is not listed never reaches the board"
TOL-004: "The ESP32-S3's built-in USB-JTAG lets openocd-esp32 and xtensa-esp32s3-elf-gdb halt a running or frozen board and backtrace it against the kernel ELF, with no external probe"
TOL-005: "A full 16 MiB flash dump must stay out of version control because the image contains the NVS partition, which holds the Wi-Fi credentials, the persisted SSH host key seed and now the Reticulum private key, so committing one publishes material SECURITY.md exists to keep private; .gitignore excludes backups/ for exactly that reason, and the dump is made and verified locally instead"
API-001: "This kernel's Mutex disables interrupts for the whole lifetime of the guard, so any code path that blocks, sleeps or waits on another task while holding one deadlocks with interrupts off"
API-002: "esp-wifi executes parts of itself on heap-allocated stacks that this scheduler does not own, so a timer tick landing there produces a hardware frame whose stack pointer belongs to no task"
API-003: "esp-wifi waits for a contended blob mutex or semaphore by spinning on yield_task, which raises a level-3 software interrupt; with interrupts masked the owning Wi-Fi task can never run, so the caller spins forever and the whole board freezes"
API-004: "esp-hal leaves SWD, RWDT and both TIMG watchdogs disabled at init, and its Rwdt handle needs no LPWR peripheral, so this kernel arms the RTC watchdog itself at stage 0 with a reset-system action and the ROM reports that reset as 0x10"
API-005: "A Mutex guard masks interrupts at PS.INTLEVEL 15 for its whole lifetime, so restoring a previously captured PS while the guard is live re-enables the level-2 and level-3 interrupts it was masking; on this board those are esp-wifi's, and its switcher can then abandon the frame with the lock held"
API-006: "A smoltcp SocketHandle is an index into the socket set, not an identity: SocketSet::add reuses the first free slot, and get, get_mut and remove all panic when the slot is empty, so a handle kept past its socket's removal is either a dangling index or -- after reuse -- a different socket entirely"
API-007: "smoltcp publishes its address list and route table through ip_addrs, routes and routes_mut with a public Route, but its neighbour cache is private with no accessor, so a real ARP table has to be learned from the ARP frames passing through QueuedDevice rather than mirrored from the stack"
API-008: "A syscall handler cannot wait: sys_yield only sets need_resched and the actual switch happens at syscall exit in __exception, while calling yield_now from inside a handler would re-enter dispatch, so blocking belongs in libc where each retry is a separate syscall that returns normally"
API-009: "smoltcp refuses to send on a UDP socket whose own endpoint port is still zero, returning SendError::Unaddressable from send() regardless of buffer space, so an unbound UDP socket cannot transmit and can_send() being true means nothing for it"
API-011: "A GPIO pad drives only with IO_MUX MCU_SEL=1, the GPIO function, and GPIO_FUNCn_OUT_SEL=256, the simple GPIO output in a nine-bit field; OUT_SEL 128 and MCU_SEL 0 are legal values that select something else, so writes appear to succeed while the pad does not move"
RNS-001: "reticulum-rs-core 0.17.0 is the only Rust Reticulum crate that links into this kernel: its lib is named rns_core and it is no_std with default-features = false and alloc, where the std feature pulls getrandom and rand_core/std; it carries packet, identity, destination and the cryptographic primitives only, and Transport, Link, Resource and interfaces live in reticulum-rs-transport, which is std + tokio + rusqlite"
RNS-002: "A Reticulum identity hash is SHA-256 of the 64-byte public key truncated to 16 bytes; a name hash is SHA-256 of the dotted app name and aspects truncated to 10; and the destination hash is SHA-256 of name hash followed by identity hash truncated to 16, so the destination is not the identity and the two must never be reported under one label"
RNS-003: "A Reticulum single-destination announce is 167 bytes: a 2-byte header of flags and hops, the 16-byte destination hash, a 1-byte context, and a 148-byte payload of the 64-byte public key, 10-byte name hash, 10-byte random blob and 64-byte signature; the signature covers destination followed by public key, name hash and random blob, and the random blob's last five bytes are a big-endian unix timestamp that orders announce freshness"
TOL-006: "kernel/build.rs shells out to `cargo` for each userland binary, so the esp toolchain's own cargo must come first on PATH; if the rustup shim resolves instead the nested build fails to load the pruned rust-src and reports a missing rust-src manifest for std, which reads as a dependency problem rather than a PATH one"
TOL-008: "A userland binary exists only if its name is in the APPS array in kernel/build.rs, and it links only through the kernel build, which supplies -T.slots/espresso.x: a bare cargo build in userland/ fails with a missing linkall.x because the root .cargo/config.toml carries the kernel's flags"
TOL-009: "The Game Boy core is scored on the host by tools/gameboy_accuracy.py against the c-sp game-boy-test-roms v7.0 collection, downloaded by URL and SHA-256 and never committed; most suites report through CPU registers, HRAM, the tile map or a reference picture"
RNS-004: "A path request is addressed to the PLAIN destination rnstransport.path.request, whose address is the full hash of the name hash with no identity hash appended, so it differs from every single destination in this project; a client payload is the wanted hash then a 16-octet tag, and a transport node inserts its own identity hash between them"
API-012: "This kernel's Mutex is not reentrant: locking it while a guard is alive panics with 'Kernel Mutex deadlock detected', and with the RTC watchdog armed that panic reboots the board, so an expression that names the same lock twice -- `L.lock().f = L.lock().f + 1` -- is a reset rather than a compile error"
RNS-005: "A Reticulum link begins with a LINKREQUEST carrying the initiator's ephemeral X25519 and Ed25519 public keys and three signalling octets encoding MTU and mode; the link id is the truncated hash of the packet's hashable part with those signalling octets stripped, both sides derive a 64-octet key by HKDF-SHA256 salted with the link id, and the responder proves the destination identity with an Ed25519 signature over the link id, its own ephemeral public key, its signing public key and the signalling octets, returned in a PROOF packet whose LRPROOF context addresses the link id rather than the destination hash"
RNS-006: "A Reticulum link packet is a Token: AES-256-CBC with PKCS7 padding, then an HMAC-SHA256 over the 16-octet IV and the ciphertext, with the 64-octet derived key split so the first 32 octets sign and the second 32 encrypt; there is no version or timestamp field, unlike the Fernet variant it derives from, and keepalive, LRPROOF, resource-proof and cache-request packets are the exceptions that travel unencrypted"
RNS-007: "An LXMF message is destination hash, source hash, a 64-octet Ed25519 signature and a msgpack payload that is the four-element array timestamp, title, content, fields; title and content are byte strings, the hashes are destination addresses rather than identity hashes, and the signature covers destination, source, payload and then the sha256 of those three appended, so signing the payload alone fails"
RNS-008: "An announce payload is 148 octets in its simplest form, 180 with a ratchet, and 189 with a ratchet plus nine octets of app data; a ratchet inserts 32 octets before the signature and app data appends after it, and the signature covers both, so a validator that assumes 148 and signs only the first four fields rejects every announce from an LXMF router"
RNS-009: "No msgpack crate links into this kernel: rmp pulls num-traits with a default std feature that Cargo feature unification will not let a dependent disable, rmp-serde and lxmf-wire pull serde_json, and the failure is a literal `extern crate std` in num-traits, so the codec is written here in drivers/rns/msgpack.rs"
RNS-010: "An LXMF delivery announce carries a three-element msgpack array of display name, stamp cost and a supported-functionality list, where the name is a bin rather than a str, a nil stamp cost means none is required, and SF_COMPRESSION is 0x00; a client renders element 0 as the contact name and reads element 1 through stamp_cost_from_app_data, which tolerates an absent or empty blob"
RNS-011: "Any packet addressed to a link id carries destination type LINK (0x03) in the flags byte, never SINGLE: RNS writes LINK for every link-addressed packet and its inbound proof path attaches a proof to the link only when the destination type says LINK, so a proof sent as SINGLE is well formed, verifies, and is dropped, leaving the sender stuck at sent-but-not-delivered"
RNS-012: "A reply to an LXMF message needs the sender's identity public key, and the only place a peer publishes one is its announce, so a peer that opens a link and sends without announcing is readable and unanswerable from a stored key; the link it opened is the alternative return path"
RNS-013: "Wall time reads 1970 until a source sets it, then ranks four of them: GPS fix, SNTP, the receiver's clock without a fix, and the PCF85063A. drivers::pcf85063a seeds from 0x51 at boot and writes back once a minute; drivers::gnss reads the MIA-M10Q on UART1 once BLDO1 is raised to 3.3 V. Measured with no network: RTC at 2783 ms, gps_fix at rank 4 by 12 s, clock_sntp_attempts 0"
RNS-014: "A client asks for telemetry through FIELD_COMMANDS (0x09), a list of single-key dicts whose keys are Sideband command ids PING 0x02, ECHO 0x03, TELEMETRY_REQUEST 0x01, and the answer goes in FIELD_TELEMETRY (0x02) as a bin wrapping a msgpack map of sensor ids TIME 0x01, PRESSURE 0x03, TEMPERATURE 0x07, MAGNETIC_FIELD 0x09, INFORMATION 0x0F, RAM 0x14, with the message content left empty because body text makes a client show it as chat"
RNS-015: "A reply needs the sender's identity public key only if it goes out as an opportunistic packet; answering over the link the peer opened needs no key at all, because the link already carries a derived key, so a client that connects and sends without announcing is answerable on that link"
RNS-016: "A client wires its reply callback only after it receives the delivery proof, in a backchannel step that sends LINKIDENTIFY (context 0xFB) before registering the callback, so a reply sent earlier is decrypted correctly and then dropped because nothing is listening"
RNS-017: "An LXMF message names its source by the sender's delivery address, not its identity hash: both are 16 octets from the same key pair and differ in value, and a client resolves the sender by what it finds in that field, so an identity hash there gives a reply that arrives, parses and cannot be attributed"
RNS-018: "A Reticulum signature proves an identity, never a permission: anyone can mint a keypair and announce, so authorisation is a separate decision the node must make, and this project fails closed with no list meaning nobody where the T-Watch list fails open when absent for backward compatibility"
RNS-019: "An NMEA RMC sentence carries position as ddmm.mmmm with a separate hemisphere, latitude using two degree digits and longitude three, so the split depends on the field; the SHT4x 8.3 ms settling delay was measured on the previous board, and this watch has no SHT4x"
TOL-007: "Wall time is uptime plus an anchor plus a slew in progress, and only drivers/clock.rs may move it: sources rank GpsFix over Ntp over GpsRtc over Rtc over Unset, a lower rank never overwrites a higher one, corrections never jump backwards, small ones are slewed and large forward ones stepped; on this watch the RTC seeds the clock at boot and NTP and GNSS correct it"
API-013: "A boot step that runs longer than the watchdog timeout must feed it, because the RTC watchdog fires at 10 s and reboots the board; the espfs format loop erases roughly a thousand sectors and sits ahead of the first feed in the boot sequence, so without a feed inside the loop a board that needs to format boot-loops forever"
API-014: "The systimer tick runs at 100 Hz and preempts correctly: a non-yielding userland loop keeps running while the console answers. What looked like a frozen tick was a fabricated /proc/interrupts, which derived the systimer count as uptime_ms / 10 and so printed a healthy rate regardless. The real defect is that five kernel tasks poll with yield instead of blocking, so the idle task is never scheduled, idle_ticks stays 0 and the CPU performs about 33,000 context switches per second"
API-015: "Yield is not waiting: a loop on the clock that yields keeps the task in the ready queue, so the idle task never runs and the CPU never sleeps. Waiting is a deadline queue -- park the task out of the ready queue and let the tick put it back -- which took this board from 33,400 context switches per second and 0% idle to 545 and 99.8%, and userland reaches it as Sleep (50)"
API-016: "Waiting for another task to finish is a generation-armed event, not a poll of a state word: the waiter reads the event generation before asking for the work and blocks, and the producer bumps it from where the result lands. A polling waiter stays in the ready queue, so the idle task never runs -- one `wifi scan` at 80,000 yields was enough to pin loadavg at 6 and freeze idle_ticks"
API-017: "Requesting a reschedule from unblock_task wedges the scheduler: two tasks sit permanently ready, neither finishes, the child never really runs, and preempt_switch starts printing `current was N but the CPU is on M's stack` while sched_repaired climbs. It bought nothing measurable -- 545 switches per second and 99.9% idle either way -- so unblock_task only marks the task Ready"
API-018: "xtensa-lx-rt 0.18.0's level-1 interrupt entry sets PS.INTLEVEL to 1 before calling __level_1_interrupt, letting esp-wifi's level-2 timeslice timer and level-3 Software1 handler nest inside a kernel level-1 handler; the kernel vendors xtensa-lx-rt at vendor/xtensa-lx-rt and patches .Level1Interrupt to enter at INTLEVEL 15, which reduced the boot faults without ending them; the rest came from API-019 and API-020"
API-019: "The ESP32-S3 can return wrong data for a cache line the CPU touches while a software-triggered write-back is in flight, so psram_exec::sync_caches masks every interrupt around Cache_WriteBack_All; without the mask an interrupt during a program launch could corrupt a frame on a PSRAM stack, seen as 7 bad boots in 300 against 0 in 300 with it"
API-020: "A hand-built initial task frame must set PS.EXCM, because the level-1 restore path writes PS before EPC1 and rfe; without it esp-wifi's interrupts can nest in that gap and overwrite EPC1, starting the new task at a BLE address"
API-021: "PID 1's supervisor must not block in sys_wait for /bin/init, because PID 1 also adopts children whose parent exited and sys_wait(0) returns whichever child becomes a zombie; a blocking wait mistakes an adopted child's exit for init exiting, leaks that zombie's PSRAM slot and starts a second /bin/init alongside the live one"
API-022: "The panel console is event-driven rather than tick-polled: SessionChannel::read blocks on the input ring for direct panel fds and push_input wakes the waiter, while session writes and decoded BLE keys wake the panel task through EVENT_PANEL so echo and redraw do not wait for a 10 ms poll"
API-023: "No core may fetch or load through the caches during an SPI1 flash operation or a cache flush; on two cores the other one must first confirm it is spinning in internal RAM, because stopping it with the RTC stall bits (park_core) still ended in an IllegalInstruction at a correct instruction; quiesce::with_other_core_held does this, and a core waiting for a kernel lock answers it by polling"
API-024: "preempt_switch runs on the outgoing task's stack until rfe, after the scheduler lock is released, so on two cores a task being switched away from must not be dispatched or have its stack freed by the other core until its own core has next entered the scheduler; Scheduler::leaving records it"
API-025: "esp-hal 0.23.1's blocking I2C read and write wait forever for FIFO flags or bytes, so a slave that acknowledges its address and then supplies nothing hangs the caller with interrupts masked; the kernel vendors esp-hal at vendor/esp-hal with those waits bounded at 10 ms and peripheral reset on expiry"
API-026: "POSIX _exit closes every file descriptor of the exiting process before the parent can collect its status, and Linux does it in do_exit through exit_files before exit_notify, so a parent may read a child's pipe to EOF and only then wait; this kernel closed fds only at reap, which deadlocked that pattern until fds moved to exit"
API-028: "Linux evdev delivers input as 16-byte struct input_event records (timeval, u16 type, u16 code, s32 value on 32-bit) grouped by SYN_REPORT, with keys as EV_KEY value 1 press and 0 release under input-event-codes.h codes, single-touch as ABS_X/ABS_Y plus BTN_TOUCH, and an overflowed client buffer reported as SYN_DROPPED; this kernel's /dev/input/event0 uses that format for the glass owner"
API-027: "A terminal belongs to its foreground process group, set by tcsetpgrp within the session and by TIOCSCTTY to the caller's group; KDSETMODE KD_GRAPHICS stops the console drawing on a virtual terminal; POSIX shells enable job control (-m) only when interactive, so a script's children stay in its group; this kernel models glass ownership on these"
API-029: "POSIX execve hands a program argv and an envp of NAME=value strings (environ, getenv), the shell passes only exported variables to children, and Linux binfmt_script runs a #! file by its interpreter with [interpreter, optional argument, script path, argv[1..]]; spawn, libc and /bin/sh follow that model"
API-030: "freedesktop desktop entries give an app's Exec line with %f/%F/%u/%U field codes, mimeapps.list [Default Applications] names the default desktop file per MIME type read from ~/.config, then /etc/xdg, then the distribution's list, and /etc/mime.types maps extensions to types; xdg-open and Files follow that model, and the Launcher builds its grid from the same entries with hicolor 64x64 PGM icons and a launcher.order overridable in /etc/xdg"
API-031: "BLE_INFO (19) and BLE_SEEN_LIST (20) copy fixed 24-byte and 32-byte binary records of the controller state and the seen devices into a BleTextReq buffer, with layouts shared through kernel/src/drivers/ble_abi.rs; advertising is not reported, because the watch's advertising never reaches the air and nothing serves a connection to it"
```

---

## 5. Records

Records are grouped in the order of the topic catalog, and numbered within each topic.

```yaml
- record_id: BRD-001
  kind: BOARD
  topic_id: BRD
  title: "The LilyGo T-Watch Ultra is an ESP32-S3 with a four-lane QSPI AMOLED, one shared I2C bus, and a second SPI bus shared by three parts"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The board is a LilyGo T-Watch Ultra carrying an ESP32-S3 with 16 MB of flash and 8 MB of PSRAM fitted in QUAD mode. Its AMOLED is driven by a CO5300 over a four-lane QSPI bus: SCLK on GPIO 40, data lanes D0 to D3 on 38, 39, 42 and 45, chip select on 41, reset on 37, and a tearing-effect output on 6. Every other peripheral except the panel shares a single I2C bus, SDA on GPIO 3 and SCL on GPIO 2: the AXP2101 PMU at 0x34, the XL9555 expander at 0x20, the PCF85063A real-time clock at 0x51, the DRV2605 haptic driver at 0x5A and the CST9217 touch controller at 0x1A, the last with its interrupt on GPIO 12. A second SPI bus runs SCK on 35, MOSI on 34 and MISO on 33, shared by the microSD slot (select 21), the LoRa radio (select 36, reset 47, busy 48, interrupt 14) and the NFC reader (select 4, interrupt 5). The GNSS receiver is on UART1 at 38400 8N1 with TX 43, RX 44 and PPS 13, and the speaker amplifier is on I2S with BCLK 9, WS 10 and DOUT 11. The USB connector wires straight to the chip's native USB Serial/JTAG peripheral, which enumerates as 303a:1001, with no UART bridge fitted."
  consequence: "Three consequences govern this port. The panel's pins have no IO_MUX alternate function on this part, so they must be reached through the GPIO matrix; this was measured on the pin's own routing registers, which is how a misrouted lane was finally found (DEV-003). Three devices share the second SPI bus and therefore share MISO, so every chip select but the card's has to be parked high before the card is addressed, or that device drives the shared line and the card answers nothing. And the I2C bus is the only route to the PMU and the expander, which between them switch the supplies for the card, the panel, the LoRa radio, the GNSS receiver, the speaker and the NFC reader, so an address that does not answer looks exactly like a board that does not have the part. There is no RGB bead on this board despite the driver and the reference for it: GPIO 38 is the panel's first data lane, and claiming it for RMT corrupts every frame."
  sources:
    - "TinyDesk port for this board, ports/twatchultra/board.conf: the lcd, i2c, touch and sd pin assignments, taken from the hardware"
    - "Escapement .ai/core-reference.md BRD-001 through BRD-005: the I2C bus, the rail map, the GNSS and NFC wiring"
    - "kernel/src/main.rs: drivers::i2c::init(I2C0, GPIO3, GPIO2), the SPI2 pins 35/34/33, and the LoRa and NFC selects parked on 36 and 4"
    - "kernel/src/drivers/co5300_bb.rs: PIN_SCK 40, PIN_D0 38, PIN_D1 39, PIN_D2 42, PIN_D3 45, PIN_CS 41, PIN_RST 37"
    - "Measurement on this bench 2026-12-13 (core-log entry 24): i2c scan reported 0x1a, 0x20, 0x34, 0x51 and 0x5a"
  verification: "Every I2C device was enumerated on this board 2026-12-13, which is the first confirmation on this port that any of them exist: five addresses answered, exactly the set the schematic lists. The panel was driven on the glass the same day (DEV-003). The card mounted and accepted a file (DEV-004). The GNSS, speaker and NFC reader are recorded from the schematic and the TinyDesk port and have not been driven here. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the Waveshare ESP32-S3-LCD-1.47B GPIO table and header, which this project no longer targets."

- record_id: BRD-002
  kind: BOARD
  topic_id: BRD
  title: "The console is native USB Serial/JTAG, and which bootloader runs decides whether anything can be seen on it"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The board has no USB-to-UART bridge: the Type-C connector reaches the ESP32-S3's own USB Serial/JTAG peripheral, which the host sees as 303a:1001 and as a CDC device that disappears and reappears when the chip resets. Firmware logging therefore has two possible destinations and they are not equivalent. An ESP-IDF bootloader built with its console on UART0 writes its banner, its partition dump and its load trace there, and this board wires UART0 to nothing reachable, so a board running such a bootloader reports nothing at all over USB. An ESP-IDF bootloader built with its console on USB Serial/JTAG reports all of it over the port the application also uses."
  consequence: "A silent USB port on this board does not mean the application did not run. It means either the bootloader has no console here, or the application faulted before its own first write -- and the two are indistinguishable without changing the bootloader. This cost a full cycle: an application that faulted was read as one that hung, because the bootloader that could have printed the fault was logging to an unwired UART. Flashing the Waveshare board's bootloader, an ESP-IDF v5.1 build configured for USB, made the fault visible immediately. The watch's own v5.3.1 bootloader will also refuse to start an image that carries no ESP-IDF app descriptor, which this kernel's output does not have, so a v5.3.1 bootloader plus this application is a board that produces nothing even before the console question arises."
  sources:
    - "Escapement .ai/core-reference.md SOC-003 and TOL-006: the console is USB-Serial-JTAG, and --after no_reset leaves the ROM loader silent"
    - "kernel/src/drivers/uart.rs: the USB Serial/JTAG EP1 read at 0x6003_8000"
    - "Measurement on this bench 2026-12-13 (core-log entries 18 and 33): the watch's bootloader printed nothing while the node's v5.1 bootloader printed the full boot trace"
  verification: "Compared directly on this board 2026-12-13 by swapping the bootloader at 0x0 and changing nothing else: the watch's ESP-IDF v5.3.1 build produced no output at all and no boot, the Waveshare board's v5.1 build produced the ROM banner, the partition table dump, the segment load trace and the application's own prints. The v5.3.1 refusal was then reproduced deliberately by restoring a TinyDesk image over this port's app (core-log entry 33). Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the same native-USB console on the Waveshare board, which this project no longer targets."

- record_id: BRD-003
  kind: BOARD
  topic_id: BRD
  title: "The microSD slot is on the second SPI bus with select 21, and its supply is the PMU's ALDO1"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The microSD slot shares the second SPI bus: SCK on GPIO 35, MOSI on 34, MISO on 33 and card select on GPIO 21. Its supply is the AXP2101's ALDO1, which is a switched regulator and not a tie to the battery. The same bus carries the LoRa radio at select 36 and the NFC reader at select 4, so MISO is shared three ways. The card fitted on this bench is a 15601664-sector SDHC card, 7618 MiB, carrying one FAT32 partition of type 0x0c with 4096-byte clusters, 1946140 clusters and the volume label ESPWATCH."
  consequence: "Two conditions have to hold before the card answers, and each one alone produces silence. Every other chip select on the bus must be parked high, because a select left floating keeps its device driving the shared MISO line and the card then answers nothing. And ALDO1 must be at 3.3 V: an SD card initialises at 3.3 V and only drops to 1.8 V after both sides agree on high-speed signalling, so a slot held at 1.8 V from reset reports its enable bit as set while the card stays dark. That second one is a silent failure this board repeats on three parts -- the haptics and the speaker fail the same way with their expander bits or rails off."
  sources:
    - "TinyDesk port ports/twatchultra/board.conf: sd.sclk 35, sd.mosi 34, sd.miso 33, sd.cs 21, plus lora CS 36 and NFC CS 4"
    - "Escapement .ai/core-reference.md BRD-003: ALDO1 supplies the SD card"
    - "kernel/src/main.rs: the SPI2 pins and the two selects parked high before drivers::sd::init"
    - "kernel/src/drivers/axp2101.rs: bring_up_card_rail"
    - "Measurement on this bench 2026-12-13 (core-log entry 25): boot log '[sd] card ready: SDHC/SDXC, 15601664 sectors of 512 B (7618 MiB)'"
  verification: "Confirmed on this board 2026-12-13 by mounting and using the card, not by reading the driver: the volume parsed as FAT32 with label ESPWATCH, mounted read-write on /mnt/sd at 7602 MiB, and `echo WATCHSD > /mnt/sd/probe.txt` then `cat` returned the same text. The rail was measured before the fix at code 0x0D, which is 1.8 V with the enable bit set, and after at 0x1C, which is 3.3 V. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the Waveshare TF slot on GPIO 14/15/16 with select 21, which this project no longer targets."

- record_id: BRD-004
  kind: BOARD
  topic_id: BRD
  title: "The PMU's rails are already enabled at boot, and ALDO1 comes up at 1.8 V on a cold start"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The AXP2101's LDO enable register 0x90 reads 0x17 on this board at boot: ALDO1 (microSD), ALDO2 (display), ALDO3 (LoRa radio) and BLDO1 (GNSS receiver) enabled, with ALDO4 (sensor), BLDO2 (speaker) and DLDO1 (NFC reader) off. The rails' voltage codes read ALDO1 0x0D, ALDO2 0x1C, ALDO3 0x1C, ALDO4 0x1C, BLDO1 0x0D, BLDO2 0x1C and DLDO1 0x1C, where a code of 0x1C is 3.3 V and 0x0D is 1.8 V. The PMU keeps this state across an ESP32 reset and is only cleared by losing power, so a value written in one boot is the value the next boot reads."
  consequence: "The display's rail is already correct at 3.3 V, so a dark panel is not waiting on this driver for power; it is waiting on the expander's P07 and on a working controller. The card's rail is enabled but wrong, which is worse than absent because the enable bit reads as healthy -- the fix is a voltage change, not an enable. And because the PMU survives a firmware reset, a driver cannot assume it starts from the values it wrote in the previous cycle: a rail moved in one build reappears as the boot value in the next, which was observed directly when a 3.3 V change persisted across a reflash."
  sources:
    - "kernel/src/drivers/axp2101.rs: dump and bring_up_card_rail"
    - "Measurement on this bench 2026-12-13 (core-log entries 25 and 26): boot log '[axp2101] id=0x4a (want 0x4a) ldo_en0=0b00010111' and the per-rail codes"
    - "Escapement .ai/core-reference.md BRD-003: the rail assignment map"
  verification: "Read from the part itself on this board 2026-12-13, chip id 0x4A at 0x34, and the values are the measured boot state rather than a default assumed from a datasheet. The persistence across reset was observed when the 3.3 V change to ALDO1 was still the boot value on the following build. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously was the Waveshare I2C device list at 0x10/0x1c/0x44/0x47, which this project no longer targets."

- record_id: BRD-005
  kind: BOARD
  topic_id: BRD
  title: "The XL9555 expander switches panel power on P07, and an unset direction bit makes its latch a no-op"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The XL9555 at I2C 0x20 carries the switches several supplies hang off. On port 0, P07 gates the display's power between the PMU's ALDO2 and the panel, P06 is the haptic motor's rail and P05 switches the LoRa module. Port 1 bit 0 (P08) is the touch controller's reset. The direction and latch registers for port 0 are CONFIG0 at 0x06 and OUTPUT0 at 0x02, and CONFIG is one-for-input, so a bit set there makes the pin an input and leaves its OUTPUT bit meaningless. On this board at boot CONFIG0 reads 0b01111111 and OUTPUT0 reads 0b11111111, so P07 is already an output and already driven high."
  consequence: "A panel that is dark is not necessarily unpowered: this board comes up with the switch already closed, so the display's supply is present before any code runs and a driver that spends its first cycle raising P07 is solving a problem that does not exist. The order still matters for any rail whose pin is not already an output -- clear CONFIG before writing OUTPUT, because the reverse leaves the latch high and the wire still. The expander's registers survive an ESP32 reset, which is why the previous firmware's switch state is what this port inherits, and why a cold boot differs from a warm one: on a cold boot every expander pin is an input and nothing is switched until something drives it."
  sources:
    - "kernel/src/drivers/xl9555.rs: CONFIG0 0x06, OUTPUT0 0x02, DISP_EN_BIT 7, HAPTIC_BIT 6, LORA_SWITCH_BIT 5"
    - "TinyDesk port main/power.c board_display_power_on: clear the CONFIG bit, then set the OUTPUT bit"
    - "Escapement .ai/core-reference.md BRD-006: the expander's registers survive an ESP32-S3 reset"
    - "Measurement on this bench 2026-12-13 (core-log entry 27): '[xl9555] config0=0b01111111 (1=input) output0=0b11111111'"
  verification: "Read from the part on this board 2026-12-13 and confirmed the hypothesis it was meant to test was wrong: the switch was already closed, so panel power was never the fault behind the dark glass. That conclusion then made the fault narrower, and the display was brought up by fixing the data path instead (DEV-003). Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously was the Waveshare RGB bead, a part not fitted here, which this project no longer targets. Revised 2026-12-14 (core-log entry 18): P06 was raised by xl9555::haptic_power_on, read back as an output driving high, and the DRV2605 at 0x5A initialized and buzzed on a tap."

- record_id: BRD-006
  kind: BOARD
  topic_id: BRD
  title: "There is no real-time clock on the I2C bus the node's drivers scan, but the PCF85063A sits on this board's bus at 0x51"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The T-Watch Ultra carries a PCF85063A real-time clock at I2C 0x51, on the same bus as the PMU, the expander, the haptic driver and the touch controller. It is unaddressed by this port, so wall time comes from the GNSS receiver or from SNTP and starts at 1970 until one of them answers. The I2C scan on this board reports 0x51 as present."
  consequence: "Wall time is available on this board without a network, from a part that a few register reads would drive, and until it is driven every boot begins in 1970. That matters beyond the clock itself: Reticulum refuses to announce with a timestamp it knows is wrong, so a node with no network and no clock is silent by design rather than broken. The node's own GPS-first ladder ranks a fix above SNTP above the receiver's own clock, and a real-time clock read would slot in as a fourth source that needs no sky."
  sources:
    - "Escapement .ai/core-reference.md BRD-001: the I2C bus carries a PCF85063A at 0x51"
    - "TinyDesk port ports/twatchultra/board.conf: the I2C address list"
    - "Measurement on this bench 2026-12-13 (core-log entry 24): i2c scan reported a device at 0x51"
  verification: "Presence confirmed by scan on this board 2026-12-13. Nothing reads or writes the part yet, so its registers are unverified and the record claims only that it answers at its address. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the Waveshare board having no RTC on its bus, which this project no longer targets."

- record_id: SOC-001
  kind: SOC
  topic_id: SOC
  title: "16 MB flash and 8 MB of QUAD PSRAM, and the octal feature that would not find it"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The fitted ESP32-S3 has 16 MB of flash and 8 MB of PSRAM wired in QUAD mode, not octal. The kernel's SRAM heap is 128 KB and the PSRAM is added to the heap as a separate region above the reserved userland area."
  consequence: "The PSRAM's mode is a compile-time feature of esp-hal and getting it wrong is fatal in a way that reports nothing: with `octal-psram` selected the initialisation does not find the part, and the board fails before the application can say anything. `quad-psram` is therefore the feature this tree must build with, and it is the only board-specific choice in the whole PSRAM path. With it correct the init returns and reports 6291456 bytes added to the heap at 0x3c480000, leaving 2048 KB reserved below it for userland."
  sources:
    - "kernel/Cargo.toml: esp-hal features esp32s3, unstable, quad-psram"
    - "esp-hal 0.23.1 src/soc/esp32s3/psram.rs: SpiRamFreq, FlashFreq and SpiTimingConfigCoreClock enums"
    - "Measurement on this bench 2026-12-13 (core-log entry 18): boot log '[kernel] PSRAM added to heap: 6291456 bytes @ 0x3c480000 (2048 KB reserved for Userland @ 0x3c280000)'"
  verification: "Confirmed on this board 2026-12-13 with the `quad-psram` feature: esp_hal::init returned, the heap received 6291456 bytes and the board went on to boot. The failure mode of the wrong feature was reproduced by Escapement on the same hardware and is recorded in their library as an abort at the PSRAM probe. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously stated 8 MB of octal PSRAM, which this project no longer targets."

- record_id: SOC-002
  kind: SOC
  topic_id: SOC
  title: "Userland executes from PSRAM through an instruction-bus window at 0x43800000, because 0x42800000 belongs to the data cache"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "Userland images execute from a 2 MB PSRAM region reserved at the base of the fitted PSRAM, divided into a 1.5 MB text region (32 slots of 49152 bytes) mapped on the instruction bus and a 512 KB data region (32 slots of 16384 bytes) addressed directly; the two region sizes are independent as long as both strides stay multiples of 4096 (the ELFs' p_align), so 32 slots fit the same 2 MB. The instruction-bus window is at 0x43800000. It was previously at 0x42800000 and that address does not work on this part: on the ESP32-S3 an instruction-cache MMU entry `i` serves both IROM at 0x42000000 + i*64K and DROM at 0x3C000000 + i*64K, so a window at 0x42800000 owns entries 128 to 159 and those same entries are already carrying the data cache's PSRAM pages, which here is the kernel's own heap at 0x3c480000. Remapping them makes the instruction cache fetch from pages it does not own."
  consequence: "The symptom of the wrong window is not an error but a fault on the first instruction fetched: LoadProhibited at 0x42800003 with EXCVADDR zero, inside whatever ran first, which reads as a broken program rather than a broken address. Moving the window to 0x43800000 fixes it because that base owns entries 384 to 415 for the current 2 MB region (or 384 to 447 for the former 4 MB region), whose data-side aliases begin at 0x3D800000 and end at 0x3DC00000 -- past the end of the 8 MB part, so nothing else claims them. `USER_IBUS_BASE` in the kernel and `LINK_TEXT` in the build script must move together, since userland is linked for slot 0 and the loader biases it to the slot it actually occupies. The data half still has to be read at boot rather than assumed, because the runtime PSRAM base depends on how many flash pages the image maps."
  sources:
    - "kernel/src/mm/psram_exec.rs: USER_IBUS_BASE 0x4380_0000, MMU_PAGE_SIZE 0x1_0000, USER_REGION_SIZE 0x20_0000, SLOT_SIZE 32 * 1024, and the assertion that USER_IBUS_BASE equals USERLAND_LINK_TEXT"
    - "kernel/build.rs: LINK_TEXT 0x4380_0000"
    - "Measurement on this bench 2026-12-13 (core-log entry 19): the same probe returned 42 at 0x43800000 and faulted at 0x42800000"
  verification: "Established by direct comparison on this board 2026-12-13 rather than by reasoning. The probe that copies two instructions into PSRAM and calls them through the alias faulted at 0x42800000 with LoadProhibited at 0x42800003 and EXCVADDR zero, and the same probe mapped and called at 0x43800000 returned 42. After the move the ordinary boot selftest reports 'OK: code EXECUTED from PSRAM returned 42' and userland runs, which is the operative proof. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously placed the instruction-bus window at 0x42800000, which this project no longer targets. Revised 2026-12-14 (core-log entry 87): the 32 KB per-slot text and data limits were measured from a ratatui build -- ratatui-core plus ratatui-widgets overflowed ITEXT by 75321 bytes and UDATA by 1888 bytes, while ratatui-core alone gave a tui binary with .text 24277 B and .rodata 31953 B that fits both slots. Revised 2026-12-14 (core-log entry 90): the region was raised to 4 MB with 32 slots of 64 KB (2 MB text, 2 MB data) so a TUI can grow; MemTotal is now 4325376 bytes (4 MB PSRAM heap plus 128 KB SRAM), pmap shows 64K text/data ranges (e.g. sh in slot 2 at 0x43820000 and data 0x3c4d0000), and tui, concurrent sleep jobs and the shell all ran on the new geometry. Revised 2026-12-14 (core-log entry 92): with the 64 KB slots, ratatui-widgets was measured against the linker script: a widget demo using Layout, Vec/multi-line Text and format! overflowed ITEXT by 34213 bytes, while the final tui using Block and Paragraph widgets, manual Rects, static text, a Buffer-drawn activity bar (no Gauge), and stack-buffer ANSI formatting fits with .text 46109 B and .rodata 32849 B. Revised 2026-12-15 (core-log entry 35): ratatui-core, ratatui-widgets, tui and tuidemo were removed from the tree and the pool returned to 2 MB with 32 KB slots (1 MB text, 1 MB data); MemTotal is now 6422528 bytes (about 6 MB PSRAM heap plus 128 KB SRAM), pmap shows 32K text and data ranges for sh, 224 binaries build, and the operator passed the build. Revised 2026-12-18 (slot split cycle): the equal halves were replaced by independent 44 KB text and 20 KB data slots (32 each, 45056 and 20480 bytes, both 4096 multiples) in the same 2 MB region, because gbc was within 5 bytes of the 32 KB ITEXT limit while its data was 4088 bytes; the loader biases text and data independently and the MMU maps the same 2 MB, so the split is arbitrary in 4 KB units summing to 64 KB per slot. Revised 2026-12-18 (performance cycle, core-log entry 78): rebalanced to 48 KB text and 16 KB data per slot (49152 and 16384 bytes) to give gbc headroom for the perf/stats building code; the largest userland data binary is gzip at 12088 B so 16 KB fits, and gbc text is 49244 B before the final cleanup."

- record_id: SOC-003
  kind: SOC
  topic_id: SOC
  title: "The instruction cache is 32 KB only if esp-hal's PSRAM setup is patched not to halve it"
  status: VERIFIED
  verified_date: 2026-12-19
  statement: "The ESP32-S3 instruction cache is 16 KB or 32 KB, selected by ICACHE_SIZE_MODE, bit 2 of EXTMEM_ICACHE_CTRL_REG at 0x600C4060 (0 is 16 KB, 1 is 32 KB), and takes its memory from internal SRAM at 0x40370000. Upstream esp-hal 0.23.1 configures 32 KB in configure_cpu_caches at reset, then configures 16 KB in init_psram, while its linker script reserves 32 KB (RESERVE_ICACHE = 0x8000) either way."
  consequence: "vendor/esp-hal keeps 32 KB in init_psram. It costs no RAM, because nothing is linked into the reserved half. Both cores share this cache and userland text runs from PSRAM, so a program whose hot code exceeds 16 KB, gbc above all, pays for the smaller size on every miss. tools/tests/icache_size_tests.py fails if the crate is re-vendored without the change. Timings taken before 2026-12-19 were made with 16 KB. The speed of the memory behind it is SOC-004."
  sources:
    - "ESP-IDF v5.3.1 components/soc/esp32s3/include/soc/extmem_reg.h: EXTMEM_ICACHE_CTRL_REG, EXTMEM_ICACHE_SIZE_MODE"
    - "ESP-IDF v5.3.1 components/esp_hw_support/port/esp32s3/mspi_timing_tuning_configs.h and components/esp_psram/esp32s3/Kconfig.spiram"
    - "vendor/esp-hal/src/soc/esp32s3/mod.rs: configure_cpu_caches; vendor/esp-hal/src/soc/esp32s3/psram.rs: init_psram; vendor/esp-hal/ld/esp32s3/memory.x: RESERVE_ICACHE"
    - "tinydesk-twatch ports/twatchultra/sdkconfig.defaults: CONFIG_ESP32S3_INSTRUCTION_CACHE_32KB with its NES measurements"
  verification: "Read over USB-JTAG with openocd on this watch 2026-12-19 (core-log entry 83): the register was 0xB before the change and 0xF after it. The same gnuboy core ran 2,000 frames of hp_stone at emu_avg_us 15379 with 988 over budget before and 11943 with 5 after, and Zelda DX at 12796 with 198 before and 10395 with 0 after."

- record_id: SOC-004
  kind: SOC
  topic_id: SOC
  title: "120 MHz flash and quad PSRAM need a read delay measured on the board"
  status: VERIFIED
  verified_date: 2026-12-19
  statement: "SPI0, which serves the caches, and SPI1, which runs flash commands, share one core clock and one set of input delay registers (DIN_MODE and DIN_NUM for flash at 0x600030AC and 0x600030B0, the SMEM pair for PSRAM at 0x600030C0 and 0x600030C4). In STR mode nothing up to 80 MHz needs tuning. At 120 MHz the data arrives too late for the default sampling point, so ESP-IDF reads known data through SPI1 at 12 candidate points, each a delay mode, a delay count and extra dummy cycles, and uses the middle of the longest passing run if that run is three or four long. For two STR parts at 120 MHz the core clock is 120 MHz with no divider. The calibration registers' extra-dummy field does not work in quad mode, so extra cycles go into the ordinary dummy lengths: SPI_MEM_USER1 for flash and SPI_MEM_CACHE_SCTRL for PSRAM. The ROM flash read adds byte 25 of the structure pointed to by 0x3FCEFFE4 to its own dummy count for SPI1. This flash needs no high-performance mode for 120 MHz."
  consequence: "Upstream esp-hal 0.23.1 accepts 120 MHz but has an empty tuning function, and the untuned attempt in core-log entry 34 faulted on its first fetch from PSRAM. vendor/esp-hal/src/soc/esp32s3/mspi_tuning.rs ports the sweep. If either chip has no clear answer both stay at 80 MHz with a 160 MHz core clock, where ESP-IDF would guess. Code that retimes the bus must run from RAM with no constants in flash. Every SPI1 flash command must run inside psram::with_flash_command_timing, which drivers::flash::with_flash_bus does: it freezes both caches, restores the 80 MHz settings, runs the command and switches back, because a status read has no dummy cycles to absorb the tuned delay. /proc/mspi reports the result and checks both chips on every read. The gain is small once the instruction cache is 32 KB (SOC-003). The delay is measured only at boot, and behaviour when hot or on a low battery has not been tested."
  sources:
    - "ESP-IDF v5.3.1 components/esp_hw_support: mspi_timing_tuning.c, mspi_timing_by_mspi_delay.c, port/esp32s3/mspi_timing_tuning_configs.h, port/esp32s3/mspi_timing_config.c; components/hal/esp32s3/include/hal/mspi_timing_tuning_ll.h"
    - "ESP-IDF v5.3.1 components/spi_flash/spi_flash_hpm_enable.c: no entry for JEDEC EF 40 18; components/esp_rom/include/esp_rom_spiflash.h: esp_rom_spiflash_legacy_data_t"
    - "esp32s3_rev0_rom.elf (Espressif esp-rom-elfs 20240305): _esp_rom_spiflash_read and Cache_Freeze_DCache_Enable, disassembled"
    - "vendor/esp-hal/src/soc/esp32s3/mspi_tuning.rs, mspi_select.rs; kernel/src/mm/mspi.rs; kernel/src/drivers/flash.rs: with_flash_bus"
  verification: "Measured on this watch 2026-12-19 (core-log entry 84). Every boot log read that day gave the same result: flash passed at candidates 2 to 4 and PSRAM at 2 to 5, with 3 used for both. JTAG read core clock select 1 and the flash clock undivided. 3,094 checks of 256 KB of PSRAM and 64 KB of flash with Zelda DX drawing found no error, and eight files written to flash hashed correctly before and after a reboot. Against 80 MHz, 2,000-frame hp_stone went from emu_avg_us 11943 to 11559 and emu_max_us 37333 to 31569, and Zelda DX from 10395 to 10111."

- record_id: FLS-001
  kind: FLASH
  topic_id: FLS
  title: "The app image lives at 0x20000 in a 4 MB factory slot, and the bootloader at 0x0 is not part of this tree's build"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "partitions.csv lays out 16 MB of flash with the application in a factory slot of 4 MB starting at 0x20000. The bootloader is not built by this tree -- the workspace's `members` list contains only `kernel` -- so whatever occupies 0x0 is supplied by the flash image and is not replaced by a normal build. On this board it is an ESP-IDF bootloader, and which build it is decides whether the board boots this application at all."
  consequence: "Two operational facts follow. Writing the app at 0x20000 with esptool and leaving 0x0 alone preserves the bootloader, which is why routine flashes are safe; writing a whole 16 MiB backup over 0x0 replaces it, and if the restored image carries a bootloader that will not start this application the board goes silent with nothing on the console. That happened here: restoring a TinyDesk backup brought its ESP-IDF v5.3.1 bootloader with it, and v5.3.1 refuses an image with no app descriptor. The combination that boots is the Waveshare board's ESP-IDF v5.1 bootloader at 0x0, this project's partitions.bin at 0x8000 and the kernel at 0x20000."
  sources:
    - "partitions.csv in this repository"
    - "Cargo.toml: the workspace member list names only the kernel crate"
    - "kernel/src/prelude.rs layout: FACTORY_OFFSET 0x0002_0000, FACTORY_SIZE 0x0040_0000"
    - "Measurement on this bench 2026-12-13 (core-log entry 33): a v5.3.1 bootloader produced no output at all; the v5.1 one produced the boot trace"
  verification: "Exercised repeatedly on this bench: images written at 0x20000 boot and esptool reports 'Hash of data verified', and the silent-boot case was reproduced deliberately by restoring a full backup that carried a v5.3.1 bootloader, then cleared by writing the v5.1 bootloader back at 0x0. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the same 0x20000 factory slot without the bootloader question, which this project no longer targets."

- record_id: FLS-002
  kind: FLASH
  topic_id: FLS
  title: "Root is a writable espfs partition at 0x820000, and formatting it costs about ninety seconds"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "The VFS mounts espfs read-write at root, ramfs at /tmp, /run and /mnt, procfs at /proc, sysfs at /sys and devfs at /dev, with littlefs at /mnt/lfs and the FAT32 card at /mnt/sd when one is fitted. The espfs partition in this project's table is 0x7D0000 bytes at 0x820000. On a first boot after the partition table changes, or after a restore that left foreign data in that region, espfs finds no superblock and formats the whole partition before mounting it."
  consequence: "The format is not instantaneous and looks like a hang: a boot that stops after printing the flash size and emits nothing for a minute and a half is formatting, not failing. It also installs the userland suite, so the first boot after a format spends further time writing 226 binaries and reporting each one. A test harness that waits ten seconds for a prompt will conclude the board is dead. The reformat also destroys whatever the previous firmware kept in that flash region, which on this board was the TinyDesk littlefs."
  sources:
    - "partitions.csv: fs at 0x820000 size 0x7D0000"
    - "kernel/src/prelude.rs layout: FS_OFFSET 0x0082_0000, FS_SIZE 0x007D_0000"
    - "Measurement on this bench 2026-12-13 (core-log entry 33): the boot after a partition-table change paused at the flash line and completed about ninety seconds later"
  verification: "Observed on this board 2026-12-13: the first capture after flashing a changed partition table ended at '[kernel] flash: 16 MB usable' and a capture started later showed the mount, the 220-binary install and the full boot. The mount itself has been exercised on every boot since. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the tmpfs 2 MiB ceiling on the Waveshare board, which this project no longer targets. Revised 2026-12-15 (core-log entry 25): root was described as read-only, which it is not; files written to it survive resets (FS-020), and the installed binary count is now 226."

- record_id: FLS-003
  kind: FLASH
  topic_id: FLS
  title: "The 24 KB NVS partition is one record per sector, and small values share sector 5"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "partitions.csv gives the `nvs` partition 0x6000 bytes at 0x9000, six 4096-byte sectors running to 0xf000. No NVS library is used: each record owns a whole sector and is identified by a four-byte magic at its first byte. On this watch sector 0 at 0x9000 holds the Wi-Fi credentials behind `EWC1`, sector 1 at 0xa000 the SSH host key seed behind `ESHK`, sector 2 at 0xb000 the Reticulum identity behind `ERNS`, and sector 4 at 0xd000 the Reticulum peer keys behind `ERPK`. Sector 3 at 0xc000, which `allow.rs` reserves for the allow list behind `ERAL`, held an ESP-IDF NVS page (state word 0xFFFFFFFC) left by the watch's previous firmware; that page was erased on 2026-12-13 and the sector now reads as 4096 bytes of 0xFF, so no allow list exists and the sector is free for one. Sector 5 at 0xe000 held another such page and was erased on 2026-12-13; it now holds the shared settings record behind `ESET`, version 1: a tag-length-value body of at most 256 bytes behind an eight-byte header and a checksum, with tag 1 the BLE keyboard's address type and address and tag 2 its bond, 34 octets including the LTK, which makes sector 5 a secret like sectors 0 to 2 (TOL-005)."
  consequence: "Every sector is now spoken for, so a new small persistent value is a new tag in `drivers::settings` rather than a new sector, and a large record needs a larger `nvs` entry or a new data partition -- the 60 KB between `otadata` and the factory slot at 0x20000 is now the `littlefs` data partition (`data`/`littlefs` 0x83) mounted at `/mnt/lfs`. Nothing in this kernel reads ESP-IDF NVS pages (esp-wifi 0.12's nvs hooks are `todo!()` stubs), so the stale page sector 3 used to hold was dead data; it has been erased, so the allow list now has a blank sector to be written into rather than one it first has to destroy. Every writer erases its whole sector before writing, so a record must fit in one sector including its header and checksum, and the settings module rewrites all its entries to change one. Losing sector 2 changes this node's Reticulum addresses. `WLAN_FORGET` (ioctl 4 on `/dev/wlan0`, root-only) calls `wifi_store::clear` and erases sector 0 so the next boot falls back to the compiled Wi-Fi defaults; the kernel shell already exposed `wifi forget` and now `/bin/wifi forget` reaches the same path."
  sources:
    - "partitions.csv: nvs at 0x9000 size 0x6000, otadata at 0xF000, factory at 0x20000"
    - "kernel/src/prelude.rs: layout::NVS_OFFSET 0x0000_9000, layout::NVS_SIZE 0x0000_6000"
    - "kernel/src/drivers/wifi_store.rs b\"EWC1\"; kernel/src/drivers/ssh/host_key_store.rs b\"ESHK\"; kernel/src/drivers/rns/mod.rs b\"ERNS\"; kernel/src/drivers/rns/allow.rs b\"ERAL\" at NVS_OFFSET + 0x3000; kernel/src/drivers/rns/transport.rs b\"ERPK\"; kernel/src/drivers/settings.rs b\"ESET\""
    - "esp-wifi 0.12.0 src/wifi/os_adapter.rs: nvs_get_* and nvs_set_* are todo!() stubs"
    - "Measurement on this watch 2026-12-13 (core-log entry 55): esptool read_flash of the first four bytes of sectors 0 to 4 and the whole of sector 5"
  verification: "Read off this watch on 2026-12-13 with esptool: the magics EWC1, ESHK, ERNS, fcffffff and ERPK at sectors 0 to 4, and sector 5 an active ESP-IDF NVS page (sequence 161, version 0xFE, 3903 bytes not 0xFF) byte-identical to the same sector in ~/twatch-backup/pre-chan-2026-12-06.bin and espressowatch-pre-2026-12-13T0953.bin. Only page headers and magics were read, never record bodies. Sector 5 was erased with esptool erase_region and read back as 4096 bytes of 0xFF, and the first settings write took 48 ms and read back; the bond was added as tag 2 on 2026-12-13 (core-log entry 56), its write taking 47 ms. Revised 2026-12-13 (core-log entry 55): this record previously said sector 3 held ERAL and sector 5 was erased, which was verified on the Waveshare board's flash and carried over in entry 37 without being re-read on this watch. Revised 2026-12-13 (core-log entry 64): sector 3 was read at 0xc000 showing the header fc ff ff ff 65 00 00 00 fe ff ff ff, matching the recorded state word, then erased with espflash erase-region and read back as 4096 bytes of 0xFF with no non-0xFF byte; sector 5 read 4096 bytes with the ESET magic and version 1 before and after, byte-identical, and sectors 0, 1, 2 and 4 still began EWC1, ESHK, ERNS and ERPK. A boot after the erase brought up the bonded keyboard, Wi-Fi association, DHCP and the SSH host key with no fault, which is the evidence that nothing depended on the stale page. Revised 2026-12-14 (core-log entry 98): `partitions.csv` now declares the littlefs region at 0x11000 as a `littlefs` data partition of 0xf000 bytes, and `partitions.bin` was regenerated and written at 0x8000 on the watch (read back byte-identical); after the flash the watch booted, `/mnt/lfs` mounted and a file written there survived `power reboot` and was removed again. Revised 2026-12-15 (core-log entry 32): `wifi forget` now exists in userland via `WLAN_FORGET` (4) on `/dev/wlan0`; it returned success over SSH, the next boot tried the compiled default SSID instead of the saved network, and reconnecting with the saved SSID and password restored the link."

- record_id: DEV-001
  kind: DEVICE
  topic_id: DEV
  title: "The CO5300 AMOLED is 410x502 with chamfered corners, and the controller's RAM sits 22 columns left of the glass"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The fitted panel is a 410 by 502 AMOLED driven by a CO5300 over four QSPI lanes. Its corners are chamfered at 45 degrees, so its edges are not addressable as a rectangle; the largest rectangle guaranteed to render whole is 320 by 400, inset 45 pixels on every side. Separately, the controller's own RAM begins 22 columns to the left of the visible glass, so a column written to it needs that offset added to its x. The controller is write-only: the module brings out no read line, and nothing on the glass can be read back."
  consequence: "Both offsets are required and each has its own symptom when omitted: without the 45-pixel origin the picture appears shifted up and to the left, and without the 22-column offset it is shifted left again with wraparound. Because nothing can be read back, a panel fault and a wiring fault are indistinguishable to software and the only test is to drive it and look, which means every acceptance on this display is the operator's eye. The kernel's drawable window is therefore 320 by 400 at origin 45,45, with PANEL_COL_OFFSET 22 added to every x it writes."
  sources:
    - "TinyDesk port ports/twatchultra/main/display.h: DISPLAY_W 320, DISPLAY_H 416, DISPLAY_ORIGIN_X 45, PANEL_COL_OFFSET 22"
    - "kernel/src/drivers/co5300_bb.rs: ORIGIN_X 45, ORIGIN_Y 45, DRAW_W 320, DRAW_H 400, PANEL_COL_OFFSET 22"
    - "Escapement .ai/core-reference.md DEV-001 and the LCD records: the panel has no read line"
    - "Measurement on this bench 2026-12-13 (core-log entry 36): six bands drew in the correct order and position"
  verification: "Confirmed on the glass 2026-12-13: six bands in six distinct colours appeared top to bottom inside the 320 by 400 rectangle, with the previous firmware's chrome still visible outside it, which places the window correctly and shows the region the driver does not touch. The reading of the glass and the pass verdict are the operator's. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the Waveshare ST7789 panel, which this project no longer targets. Revised 2026-12-14 (core-log entry 6): the margins outside the 320x400 window kept the previous firmware's green margin buttons, because no EspressoOS write ever addressed them; co5300::clear_panel now fills the whole 410x502 glass with 0x0000 once after bring_up, and the operator confirmed on the glass that the four side margins read solid black matching the framebuffer."

- record_id: DEV-002
  kind: DEVICE
  topic_id: DEV
  title: "A CO5300 register write is a command byte and a 24-bit address on ONE lane; only a pixel payload is quad"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "A register write to the CO5300 is the command byte 0x02, then a 24-bit address carrying the register number in bits 15:8, then the payload, and all three phases go out on a single lane. A pixel write is the command byte 0x32, then the 24-bit address 0x002C00, then the pixel data; the command and address are single-lane and only the data phase is quad, two bits per lane per clock with the high nibble first. Chip select is driven by hand and a chip-select edge is treated by the controller as end-of-burst, so a stream and its command must share one select window. Pixel values are sent high byte first."
  consequence: "Four separate ways to get a picture that never appears, all of which were walked here. Sending the command and address on four lanes makes the controller ignore every register write, because ESP-IDF's multiline flags are inert unless a QIO flag is also set and the working firmware sets neither -- its peripheral reads SPI_CTRL_REG 0x00340000 with both quad bits clear, where the broken state reads 0x00000240. Sending the QSPI opcode 0x32 with a single-lane payload produces uniform colour, because the controller slices one-lane data into nibbles and reassembles nonsense. Sending the plain DCS command 0x2C instead produces nothing at all, so 0x32 is the opcode this controller wants. And sending the low byte of an RGB565 value first inverts the colours, which turns red into dark green. None of these reports an error anywhere."
  sources:
    - "Escapement patches/kernel/display/final/co5300.c: co5300_xfer called as (0x02, cmd_w 1, reg<<8, addr_w 1, data, dw 1) for registers and (0x32, 1, 0x002C00, 1, buf, dw 4) for pixels"
    - "Escapement patches/kernel/display/STATUS.md: the SPI_CTRL_REG comparison and the note that multiline command and address are ignored without a QIO flag"
    - "kernel/src/drivers/co5300_bb.rs: cmd(), quad_byte(), and the pixel path sending the high byte first"
    - "Measurement on this bench 2026-12-13 (core-log entries 28, 35 and 36): the three pixel builds and their outcomes"
  verification: "Established on the glass 2026-12-13 by three builds that differed in one variable each: 0x32 with a single-lane payload gave uniform green, 0x2C with a single-lane payload gave black, and an init sequence with no pixel data also gave black. 0x32 with a four-lane payload gave six correct bands, which is the operative proof of the shape. The byte order was found separately by sending one solid colour and reading which colour appeared. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the Waveshare card capacity and SD addressing, which this project no longer targets."

- record_id: DEV-003
  kind: DEVICE
  topic_id: DEV
  title: "The panel's four data lanes have no IO_MUX function and must all be routed through the GPIO matrix as outputs"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The AMOLED's pins on GPIO 38, 39, 40, 42, 45, 41 and 37 have no SPI alternate function on this part, so they are reached through the GPIO matrix and each pad needs its output driver enabled. In a four-lane write all four data lanes are driven, including D1 on GPIO 39, which in single-lane SPI would be the read line. The routing is readable from the pads: after a correct configuration every one of the clock, data and chip-select pads reports an SPI signal in its output selector, and D1 reports the same kind of value rather than the plain-GPIO selector with its driver off."
  consequence: "Routing only the input path for D1, which is what an ordinary MISO setup does, leaves that pad undriven and a four-lane payload arrives with one lane dead. This was measured rather than reasoned: pin 39 read out_sel 256 with its enable bit clear while the other four pads carried SPI signals 66 to 70, and after routing it as an output it read out_sel 67 with the driver on. The ready check is to dump the output selector and the high-bank enable register for every panel pad before concluding anything about the controller."
  sources:
    - "kernel/src/drivers/co5300_bb.rs: claim_pins and quad_byte"
    - "kernel/src/drivers/co5300.rs: dump_routing, which reads GPIO_FUNCn_OUT_SEL_CFG and the GPIO ENABLE1 register"
    - "Escapement patches/kernel/display/STATUS.md bug 4: the panel pins need the GPIO matrix, and pins at or above 32 have their own enable register"
    - "Measurement on this bench 2026-12-13 (core-log entry 29): the per-pin dump before and after the fix"
  verification: "Measured on this board 2026-12-13 from the pads' own registers. Before the fix the dump read pin 38 out_sel 68, pin 40 out_sel 66, pin 42 out_sel 70, pin 45 out_sel 69 and pin 39 out_sel 256 with enabled 0; after routing D1 as an output it read out_sel 67 with enabled 1. The four-lane pixel path then produced an image (DEV-002). Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described an SD register-read token that can arrive inside the slack bytes, which this project no longer targets."

- record_id: DEV-004
  kind: DEVICE
  title: "The microSD card initialises at 3.3 V and answers nothing if its rail is held at 1.8 V"
  status: VERIFIED
  topic_id: DEV
  verified_date: 2026-12-13
  statement: "An SD card enters its initialisation sequence at 3.3 V and only negotiates down to 1.8 V for high-speed signalling after both sides agree on it, so a card whose supply is 1.8 V from reset never answers. On this board the card's supply is the AXP2101's ALDO1, which comes up enabled but at code 0x0D, which is 1.8 V."
  consequence: "The failure is silent in the worst way: the rail's enable bit reads as set, so every check that asks whether the rail is up passes while the card stays dark, and the driver reports no card rather than a power fault. Moving ALDO1 to code 0x1C, which is 3.3 V, is what makes the slot usable. The same shape recurs on this board's haptics and speaker, where a rail or an expander bit being off leaves a part that answers nothing and reports nothing."
  sources:
    - "kernel/src/drivers/axp2101.rs: code_to_mv, mv_to_code and bring_up_card_rail"
    - "Escapement .ai/core-reference.md BRD-003 and the SD record: the card's supply is ALDO1"
    - "Measurement on this bench 2026-12-13 (core-log entry 25): ALDO1 0x0D before, 0x1C after, and the card then mounting at 7618 MiB"
  verification: "Confirmed on this board 2026-12-13 by changing one register and nothing else: with ALDO1 at 0x0D the boot reported '[sd] no card (NotFound)', and with ALDO1 at 0x1C the same driver reported the card's capacity and mounted the volume. The transition from one state to the other on the same firmware is the proof. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described SPI-mode CRC being off on the SD card, which this project no longer targets."

- record_id: DEV-005
  kind: DEVICE
  topic_id: DEV
  title: "The microSD volume is FAT32 with type 0x0c, 4096-byte clusters and the label ESPWATCH"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The card fitted on this bench is SDHC with 15601664 sectors of 512 bytes, 7618 MiB, addressed by sector number rather than by byte address. Its MBR carries one FAT32 partition of type 0x0c starting at LBA 2048, and its BPB declares 512-byte sectors and 8 sectors per cluster, so 4096 bytes per cluster, with 1946140 clusters and the volume label ESPWATCH."
  consequence: "Nothing about these values may be assumed: this card's cluster size is 4096 bytes where the other board's card used 32768, and the address mode depends on the card's own capacity class, so all of it is read from the CSD and the BPB at mount time. The volume's own summary showed 1946139 free of 1946140 clusters on a freshly formatted blank card, consistent with no files stored, and the dirty flag set because the previous firmware did not unmount it cleanly -- which is a fact about the card's state and not about this driver."
  sources:
    - "Measurement on this bench 2026-12-13 (core-log entry 25): boot log '[sd] card ready: SDHC/SDXC, 15601664 sectors of 512 B (7618 MiB)' and '[fat32] volume at LBA 2048, 512 B/sector x 8 = 4096 B/cluster, 1946140 clusters, label \"ESPWATCH\", type FAT32'"
    - "kernel/src/fs/fat32.rs: the MBR scan and the BPB parse"
  verification: "Confirmed on this board 2026-12-13 by mounting rather than by reading the driver, and the mount was then used: a file written to /mnt/sd read back byte-identical, and the file was removed so the card was left blank. Revised 2026-12-13 (core-log entry 37): rewritten for the T-Watch Ultra; this record previously described the Waveshare card as FAT32 with 32768-byte clusters and label TINYNODE, which this project no longer targets."

- record_id: FS-001
  kind: PROTOCOL
  topic_id: FS
  title: "FAT32 cluster and FAT arithmetic comes from the BPB"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "The FAT32 BPB gives bytes per sector, sectors per cluster, reserved sector count, number of FATs, sectors per FAT, root cluster and the total sector count. A cluster number maps to a data offset as (cluster - 2) times sectors-per-cluster, added to the first data sector, which is the reserved run plus the FATs plus the root directory run."
  consequence: "Every one of those values is read at mount time rather than assumed, because a card formatted elsewhere will differ. Clusters are numbered from 2, so 0 and 1 are reserved and are not data, which is the classic off-by-two in this filesystem. The kernel keeps the computed first-data-sector as state so the arithmetic is done once."
  sources:
    - "Microsoft FAT32 file system specification, sections on the BPB and on FAT32 cluster numbering"
    - "kernel/src/fs/fat32.rs: Fat32Inner's BPB fields and the cluster-to-offset computation"
  verification: "Not yet independently confirmed on this project's hardware beyond the volume mounting and reading correctly, which is a coarse check: a wrong first-data-sector would be caught, a subtle error in a rarely used path would not. It is SOURCED rather than VERIFIED because no test has compared a computed offset against a known-good free-cluster map. Revised 2026-12-10 (core-log entry 22): the comparison this record was waiting for was made against an independent implementation's figures rather than against a free-cluster map. fsck.fat on this card reports the data area starting at byte 31293440, which is LBA 61120, and the kernel computes 64 reserved sectors plus two FATs of 30528 sectors as 61120; fsck reports 3905252 data clusters and the kernel computes (249997293 - 64 - 61056)/64 as 3905252. Two values derived by different code from the same BPB agree exactly, so the first-data-sector arithmetic and the cluster count are confirmed rather than merely plausible. What remains unproven is a cluster offset deep inside the data region, which the read and write paths exercise continuously but never compare against a reference number; the fragmentation test in FS-003 does at least show the walk landing on the right clusters across discontinuities."

- record_id: FS-002
  kind: PROTOCOL
  topic_id: FS
  title: "A long filename is 13 UCS-2 code units per entry, stored in reverse order"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "Long filenames are stored in entries that each carry 13 UCS-2 code units, split across three fields of 5, 6 and 2 characters. The entries carry a sequence number and are stored in reverse order immediately before the 8.3 entry they belong to, and a sequence number with the top bit set marks the last fragment."
  consequence: "Reading them in file order gives the name backwards, which is the mistake to avoid: kernel/src/fs/fat32.rs collects the fragments and assembles them in reverse. A name that fits 8.3 is stored only in the short entry, whose case is carried in a flag byte rather than in the characters, so the short name must be rendered honouring that flag or a file appears in the wrong case."
  sources:
    - "Microsoft FAT32 file system specification, section on long filename entries and their ordering"
    - "kernel/src/fs/fat32.rs: the LFN assembly and the 8.3 rendering that honours the NT lowercase bits"
  verification: "Confirmed on this bench: the card's `telemetry` directory and `sample.csv` file are long-form names and both resolve and read correctly, with sha256 matching the host digest. A mis-ordered or mis-cased assembly would have failed to open the path at all."

- record_id: FS-003
  kind: PROTOCOL
  topic_id: FS
  title: "A FAT entry's next cluster is the low 28 bits, and 0x0FFFFFF8 ends the chain"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "Each FAT entry is 32 bits but only the low 28 carry the next cluster; the top four bits are reserved and must be masked off. A chain ends at any value at or above 0x0FFFFFF8, and 0x0FFFFFF7 marks a bad cluster rather than a link."
  consequence: "Failing to mask yields cluster numbers in the billions, which read as an out-of-range offset or as an apparently endless chain. kernel/src/fs/fat32.rs masks to 28 bits and treats the reserved range as end-of-chain, and walks with a bound so a loop in a corrupt FAT terminates instead of hanging the kernel."
  sources:
    - "Microsoft FAT32 file system specification, section on FAT entry values and end-of-chain markers"
    - "kernel/src/fs/fat32.rs: the 28-bit mask and the chain walk"
  verification: "SOURCED only: the card's files are contiguous enough that a multi-cluster walk has been exercised on the 64 KiB file but not on a deliberately fragmented one, so a mis-mask that happened to work on this card would not have been caught. A fragmentation test is the confirmation this record is waiting for. Revised 2026-12-10 (core-log entry 22): a deliberately fragmented file was written and read back. Twenty single-cluster files were created, every other one deleted to leave ten isolated free clusters, and a ten-cluster file written into those holes; reading it back on the board produced a digest identical to the bytes written, 732a5a5299eaf01699ec6bd2f8653cde9b0a41d26e1b22ee8bd6fc9e028b978a, which can only happen if the walk followed the chain across every discontinuity. The record is VERIFIED for this volume and this masking; it does not prove behaviour against a deliberately corrupt FAT, which the bound-on-walk test covers separately in the host suite."

- record_id: SSH-001
  kind: PROTOCOL
  topic_id: SSH
  title: "SSH channels are window-controlled and a sender must stop at zero"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "An SSH channel is opened with an initial window size in bytes. The sender may transmit up to that window and must stop when it reaches zero, resuming only when a CHANNEL_WINDOW_ADJUST message adds to it."
  consequence: "A server that produces bulk output has to account for the window and for window adjusts, or it will transmit past what the peer will accept and stall. kernel/src/drivers/ssh/mod.rs tracks send_window, subtracts what it sends and adds what a WINDOW_ADJUST grants, and caps a single packet at the peer's maximum packet size minus framing. This is a contract the peer enforces, so the failure mode of getting it wrong is a silent stall rather than an error."
  sources:
    - "RFC 4254, section 5.2: channel window adjustment and the initial window"
    - "kernel/src/drivers/ssh/mod.rs: pump_shell_output and the SSH_MSG_CHANNEL_WINDOW_ADJUST handler"
  verification: "Confirmed on hardware on 2026-12-10. The initial window is 64 KiB, so a 4 MiB transfer necessarily exhausts it 64 times and can only complete if every CHANNEL_WINDOW_ADJUST is honoured: one such transfer completed byte-exact with `/proc/net/diag` reporting adj=60 and adj_bytes=6132021 across the session and win_stall=0, the counter that increments when the pump stops because the window reached zero. Three earlier 1 MiB transfers behaved the same way. Revised 2026-12-10 (core-log entry 13): the stall this record declined to blame was attributed separately to esp-wifi's lock (API-003) and then to the scheduler (API-005), and both were fixed; with the window now exercised deliberately, the mechanism this record describes is confirmed rather than merely implemented."

- record_id: SSH-002
  kind: PROTOCOL
  topic_id: SSH
  title: "ONLCR belongs to a terminal, and applying it to channel data corrupts binaries"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "ONLCR is a termios output flag that maps a newline to carriage-return plus newline as data leaves a terminal. It is a property of a terminal device, not of the SSH connection protocol, which transports opaque bytes on a channel."
  consequence: "The session console applied ONLCR to everything written to it, including a file being streamed to the client, so every 0x0a arrived as 0x0d 0x0a and a binary transfer was corrupted while text looked perfect. The kernel now exposes TC_RAW, an ioctl on the session console that turns output post-processing off for a caller emitting bytes and back on afterwards; the terminal behaviour is unchanged for shells. Any future program that writes binary to a session must set it, and a receiver must verify a digest rather than eyeball the data."
  sources:
    - "POSIX termios: ONLCR in c_oflag"
    - "kernel/src/session.rs: the raw flag, the onlcr_chunks bypass in write, and the TC_RAW ioctl on SessionConsole"
    - "userland/libc/src/lib.rs: set_raw and TC_RAW 0x7001"
  verification: "Confirmed by measurement on this bench: a 64 KiB file with a byte pattern arrived with an extra 0x0d before every 0x0a, and the pattern could not be located in the received stream at all. After TC_RAW the same transfer hashed to 4b640d85ab3ba30fd02c9fc9db4a8928f416322ad27022ea58a65aaee68a4df2, matching the host."

- record_id: SSH-003
  kind: PROTOCOL
  topic_id: SSH
  title: "AES-GCM in SSH keeps the length in the clear and advances its own nonce counter"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "RFC 5647 defines aes128-gcm@openssh.com and aes256-gcm@openssh.com for SSH. The 12-octet nonce is a 4-octet fixed field followed by an 8-octet invocation counter that advances once per encrypted packet. The 4-octet packet length is sent in the clear and is the additional authenticated data; the plaintext under the tag is padding_length, payload and padding, and the tag is the full 16 octets. AES has a 16-octet block, so padding must align to 16 rather than the 8 an unencrypted SSH packet requires. OpenSSH's own implementation passes the length as AAD without encrypting it (cipher_crypt copies the aadlen bytes straight through) and increments the counter before use. The counter is NOT the SSH packet sequence number: RFC 4253 sequence numbers continue across NEWKEYS and are consumed by the plaintext version and key-exchange packets, whereas this counter starts at NEWKEYS and counts only encrypted packets."
  consequence: "kernel/src/drivers/ssh/crypt.rs implements both AES variants behind the same three operations the transport already used, so the transport is unchanged apart from asking the cipher for its block size, key length and IV length. The distinction between the two nonce rules is what the transport has to carry explicitly: userland/libc-style sequence numbers feed chacha20-poly1305, while AES-GCM is fed a separate per-direction counter that resets at NEWKEYS and increments only for encrypted packets (crypt::uses_seq_nonce decides which). Getting that wrong is invisible on the first packet and fatal on the second, which is exactly how it first failed here. Because the length is cleartext, open_length returns it unmodified for AES-GCM, while chacha20-poly1305 decrypts it with its K_1 stream."
  sources:
    - "RFC 5647 sections 7.1 to 7.3: the nonce fixed field and invocation counter, the cleartext packet length as AAD, the 16-octet tag, and the 16-octet block alignment"
    - "OpenSSH cipher.c: cipher_crypt passing aadlen bytes through unencrypted and using EVP_CTRL_GCM_IV_GEN before each packet"
    - "russh src/cipher/gcm.rs: NonceSequence::advance returning the current nonce then incrementing, and decrypt_packet_length returning the length unmodified"
    - "kernel/src/drivers/ssh/crypt.rs: Cipher::new, gcm_nonce, aes_seal, aes_open, CIPHER_LIST and uses_seq_nonce"
    - "kernel/src/drivers/ssh/mod.rs: cipher_in_name/cipher_out_name, cipher_in_count/cipher_out_count, and the KDF letters A and B for the IVs"
    - "Measurement on this bench 2026-12-10 (core-log entry 11)"
  verification: "Confirmed by interoperability on hardware against OpenSSH 10.2p1 as the client, which is the definition of correct here. Before the counter rule was fixed, both AES variants completed key exchange and then closed the connection when the first encrypted packet failed to authenticate; after it, `ssh -c aes128-gcm@openssh.com` and `ssh -c aes256-gcm@openssh.com` each returned CIPHER_OK, and chacha20-poly1305 still did, so the change did not regress the existing cipher. A 1 MiB transfer from the card over each AES variant hashed to cc2cffa7208256c3d2e7fc44bc928e2b18c4390920e90bf087c97fcc4bec1f23, the recorded 16-copy digest of the test block, which exercises many encrypted packets in both directions rather than a single packet. tools/tests/ssh_proto_tests.py pins the parts that are pure logic: the negotiation preference order and the counter rule, including carry within the 8-octet field."

- record_id: SSH-004
  kind: PROTOCOL
  topic_id: SSH
  title: "SFTP v3 framing, st_mode type bits, and the EOF-then-close handshake"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "SFTP version 3 (draft-ietf-secsh-filexfer-02) frames every packet as a uint32 length followed by that many bytes, whose first is the packet type and, for every type except INIT and VERSION, a uint32 request id that the response must echo. ATTR_PERMISSIONS carries a complete POSIX st_mode, in which the file-type bits S_IFDIR 0o040000, S_IFREG 0o100000, S_IFLNK 0o120000 and S_IFCHR 0o020000 sit above the permission bits; a client tests S_ISDIR to decide whether a path is a directory to be listed or a file to be fetched. READ carries an absolute 64-bit offset rather than a sequential position. In the SSH transport, a session that is not an interactive shell ends when the client sends CHANNEL_EOF; RFC 4254 section 5.3 has the receiving side send its own EOF once it has finished sending, and the client waits for the server to close the channel before it exits."
  consequence: "kernel/src/drivers/ssh/sftp.rs serves the subsystem from the net task rather than from a spawned process, because the shell path needs a terminal and a slot while SFTP needs random-access reads. Two of these facts were bugs before they were records. Attrs built from this kernel's StatMeta carried permission bits only, because the VFS keeps the file type in a separate kind field, so every directory looked like a regular file and a client listed the path itself instead of its contents; posix_mode now composes st_mode from kind and mode. And the transport ignored CHANNEL_EOF, so an SFTP client hung at quit until it timed out; the channel is now closed once the client's EOF has been answered and the queued replies have drained. Any future stat-like output for an external client has to combine kind with mode, and any subsystem served on a channel needs an end-of-session path that does not depend on a process exiting."
  sources:
    - "draft-ietf-secsh-filexfer-02 (SFTP version 3): packet framing, the request id, ATTR_PERMISSIONS, and READ's offset"
    - "RFC 4254 section 5.3: SSH_MSG_CHANNEL_EOF and the close handshake"
    - "OpenSSH sftp client, version 10.2p1, as the interoperating implementation"
    - "kernel/src/drivers/ssh/sftp.rs: posix_mode, handle_packet, on_data"
    - "kernel/src/drivers/ssh/mod.rs: the SSH_MSG_CHANNEL_EOF branch and the sftp_eof close path"
    - "Measurement on this bench 2026-12-10 (core-log entry 13)"
  verification: "Confirmed by interoperability on hardware. With the bare-permission attrs, `ls -l /mnt/sd` printed `/mnt/sd` itself rather than its four entries, which is the client reporting the stat result for a path it did not recognise as a directory; after composing st_mode the same command listed TNPROBE.TXT at 28 bytes, blk64k.bin at 65536, and the logs and telemetry directories with a leading d. With CHANNEL_EOF ignored, `sftp` reached `quit` and then hung until the 30-second timeout killed it; after the close path was added the same session exits with status 0. Directory listing, a 65536-byte binary download hashing to 4b640d85ab3ba30fd02c9fc9db4a8928f416322ad27022ea58a65aaee68a4df2, a 28-byte text download, and an upload refused with Permission denied were all exercised in that state."

- record_id: SSH-005
  kind: PROTOCOL
  topic_id: SSH
  title: "Algorithm negotiation follows the client's preference, and MAC lists must not be empty"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "RFC 4253 section 7.1 states that the algorithm to use is the first algorithm on the CLIENT's name-list that is also on the server's. The server's own ordering therefore decides nothing when the client offers several that overlap. Separately, a name-list field may be empty only where the specification says so: for ciphers that are AEAD the MAC algorithm is unused, but implementations are entitled to validate the field, and some reject a peer that sends an empty MAC name-list with an error such as 'no acceptable macs'."
  consequence: "kernel/src/drivers/ssh/mod.rs had both mistakes, and each was invisible against OpenSSH and paramiko, which is why the server appeared to interop. Selection scanned the server's list and asked whether the client had each name, so a client whose first choice was aes256-gcm@openssh.com was answered with aes128-gcm@openssh.com; a PuTTY-derived client, which is what FileZilla uses for SSH, treats that as a protocol violation and closes the connection. The fix iterates the client's list outer and the server's inner. The MAC field was advertised empty, which paramiko rejected outright before any key exchange. Any future negotiation code here must take the ordering rule from the client's message, and any name-list field must carry at least one name even when the negotiated mode cannot use it. tools/tests/ssh_proto_tests.py pins the selection order against both a FileZilla-style and a paramiko-style client list."
  sources:
    - "RFC 4253 section 7.1: the algorithm is the first on the client's list that the server also supports"
    - "RFC 4253 section 7: name-list fields, and which may be empty"
    - "paramiko 5.0.0: IncompatiblePeer 'no acceptable macs' against an empty MAC list"
    - "kernel/src/drivers/ssh/mod.rs: negotiate() and the KEXINIT it sends"
    - "kernel/src/drivers/ssh/crypt.rs: CIPHER_LIST and MAC_LIST"
    - "Measurement on this bench 2026-12-10 (core-log entry 14)"
  verification: "Confirmed on hardware by removal and restoration. With the empty MAC list, paramiko refused the connection before key exchange with 'Incompatible ssh server (no acceptable macs)' while OpenSSH connected normally, so the defect was real but masked by the client used for testing. With server-preference selection, paramiko constrained to a FileZilla-style list negotiated aes128-gcm@openssh.com, which is not the first name it offered; after the ordering fix the same constrained client negotiated aes256-gcm@openssh.com, its own first choice, and completed authentication, SFTP listing and a 65536-byte read hashing to 4b640d85ab3ba30fd02c9fc9db4a8928f416322ad27022ea58a65aaee68a4df2. The operator then connected FileZilla itself, which had previously failed at 'Could not read from socket' after host-key verification, and reported it working, including browsing and downloading a file."

- record_id: API-010
  kind: EXTERNAL
  topic_id: API
  title: "A reassembly buffer must hold a whole packet, or the connection deadlocks"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "An SSH implementation cannot act on a partial packet: RFC 4253 section 6 frames each packet with a length followed by that many bytes, and the payload is only meaningful once all of it has arrived. A receiver that buffers inbound bytes therefore has to be able to hold its peer's largest legal packet, and MAX_PACKET bounds that at 35000 bytes of payload. If the buffer limit is smaller, the receiver stops reading once full while still waiting for the rest of a packet that can never arrive, and the TCP receive window then closes permanently."
  consequence: "kernel/src/drivers/ssh/mod.rs had MAX_RX_BUFFER_SIZE at 8192, which silently capped the server at 8 KiB inbound packets. Every earlier feature fitted under that -- shell input, channel requests, key exchange -- so it never showed, but an SFTP WRITE carrying 32 KiB deadlocked the session: read_all refused to read more once the buffer was full, next_packet consumed nothing until the packet completed, and the TCP socket sat with a full receive queue while the listener stayed occupied, so every later connection was refused. The limit is now derived from MAX_PACKET plus its length field and tag with headroom rather than picked by feel, and this is the general rule for any buffered protocol reader in this kernel: the buffer bound must be computed from the maximum message, not from what current traffic happens to need."
  sources:
    - "RFC 4253 section 6: binary packet framing, the packet_length field and the MAX_PACKET bound"
    - "kernel/src/drivers/ssh/mod.rs: MAX_RX_BUFFER_SIZE, read_all and next_packet"
    - "kernel/src/drivers/ssh/sftp.rs: SSH_FXP_WRITE, whose data a client sends as one packet"
    - "Measurement on this bench 2026-12-10 (core-log entry 15)"
  verification: "Confirmed on hardware by cause and cure. With the 8192 limit, an SFTP upload of 32768 bytes hung: after the attempt /proc/net/diag reported tcp=4 with recvq=4096, the TCP receive buffer full and the state machine no longer draining it, and subsequent connections were refused until the board was reset. A 4096-byte upload in the same build succeeded, which is the boundary the limit predicts. After the limit was raised to roughly 39 KiB, uploads of 32768 and 200000 bytes both completed and reported their full size, and the 200000-byte file hashed on the board to ec0ebf98b6f2954bf0f7b839402b1ba245996c39d18e155414e91a2b4353c157, the hash of the bytes sent."

- record_id: FS-004
  kind: PROTOCOL
  topic_id: FS
  title: "FAT write order is its only crash safety: publish the directory entry last"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "FAT32 keeps no journal and no checksums, so a volume interrupted mid-write is inconsistent until something repairs it. The order in which the structures are touched decides what that inconsistency is. If a directory entry becomes visible before the clusters it names are marked allocated, the entry points into free space and a later allocation can hand the same cluster to another file, producing a cross-link. If the clusters and their data are written first and the directory entry last, an interruption leaves allocated clusters that no entry names, which fsck.fat reclaims as lost space."
  consequence: "kernel/src/fs/fat32.rs writes in the second order. alloc_cluster marks the new cluster end-of-chain and then links it, all before its data is written; the data is written next; and the directory entry that makes the file exist is written last, after the long-name fragments but as the final reachable step. The secondary FAT copies are written before the primary so the authoritative copy is never the one caught mid-update. The consequence for a caller is that a failed upload may leave orphaned clusters, and that REMOVE, TRUNCATE and overwrite are separate risks because freeing a chain before the entry is updated would invert the safe order."
  sources:
    - "Microsoft FAT32 file system specification: the FAT, the directory entry's first-cluster and size fields, and the absence of journalling"
    - "kernel/src/fs/fat32.rs: alloc_cluster, write_cluster, create and lock_held_flush_entry"
    - "core-log entry 15"
  verification: "SOURCED, not VERIFIED: the ordering is implemented as stated, but it has not been tested against a power interruption, so the claim that an interruption leaves orphans rather than a cross-link is an argument from the structure of FAT and not a measurement. The confirmation this record is waiting for is a deliberate power-cut test -- write a file, cut power mid-write, then run fsck.fat on the card and check that it reports lost clusters and no cross-links. Revised 2026-12-10 (core-log entry 16): a stronger check than expected was made available and passed. After the operator mounted the card on a PC, `fsck.fat -n -v` on the volume reported 12 files and 17 clusters in use, with no cross-links, no invalid chains and no unused clusters, and the cluster count matched the size accounting exactly: 14 clusters for the nine files, including the 200000-byte upload spanning seven, plus 3 for the root, telemetry and logs directories. That confirms the structures this record describes are consistent after ordinary writes, which is a necessary condition, but it is not the interruption test, so the ordering claim itself remains unverified. Revised 2026-12-10 (core-log entry 22): confirmed by an actual power cut. A 40 MiB upload was cut off by unplugging USB power mid-transfer, and fsck on the resulting card reported the file's size as 3047424 bytes, exactly 93 clusters, with a chain one cluster longer, and truncated it; it reported no cross-link, no invalid chain, no duplicate entry and no unused clusters. The 94th cluster was allocated and written but never named by the size field, which is precisely the failure this order predicts: an interruption costs one unreferenced cluster that a checker reclaims, rather than an entry pointing at free space that a later allocation would cross-link. All 3047424 bytes read back byte-for-byte as the pattern sent."

- record_id: FS-005
  kind: PROTOCOL
  topic_id: FS
  title: "The FAT32 clean-shutdown flag is bit 31 of the cluster-1 FAT entry"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "FAT32 keeps two volume-state flags in the FAT entry for cluster 1, which is otherwise reserved: bit 31 is the clean-shutdown flag and bit 30 the hard-error flag. A set clean-shutdown bit means the volume was unmounted or otherwise left in a known-good state; a cleared one means a checker should verify the structures before trusting them. Linux's vfat driver clears the bit when it mounts a volume read-write and restores it on unmount, so a volume that is mounted at the moment of inspection necessarily reads as dirty."
  consequence: "kernel/src/fs/fat32.rs maintains the flag, and the granularity is the file rather than the write. `mark_dirty` clears the clean bit before the first structural change and keeps it cleared across every chunk, and `mark_clean` restores it only when the last fd referring to the file is closed, through the `Inode::on_close` hook that `vfs::close` calls when no other fd shares the inode by Arc identity. Marking clean per chunk would be wrong even though each chunk leaves the volume consistent: a client uploading a large file makes many writes, and an interruption between two of them would leave a truncated file on a volume declaring itself clean, which is the silent loss the flag exists to prevent. Fat32's `sync` is still a no-op and the boot sequence prints the state found at mount, so a dirty card is visible instead of silent. The practical corollary remains: a flag read from a mounted card proves nothing, because Linux clears it on an rw mount, so fsck must be pointed at an unmounted volume before its verdict means anything."
  sources:
    - "Microsoft FAT32 file system specification: FAT entry 1 as reserved, and the clean-shutdown and hard-error flags in it"
    - "fsck.fat 4.2 as installed on this bench: its report of a dirty bit and its automatic removal of it"
    - "Linux fs/fat/misc.c: fat_set_state, called from fat_fill_super on an rw mount and from fat_put_super on unmount"
    - "kernel/src/fs/fat32.rs: set_fat_entry preserving the top four bits of every entry it writes"
    - "Measurement on this bench 2026-12-10 (core-log entry 16)"
  verification: "Confirmed on hardware and then attributed with care. After the operator mounted the card read-write and ran `fsck.fat -n -v` on it, fsck reported 'Dirty bit is set. Fs was not properly unmounted' and removed the bit in its working copy only, since -n makes no changes. Because the volume was mounted at the time, the flag is explained by Linux's own rw mount rather than by the board, and this bench cannot tell the two apart while it is mounted: the disambiguating step is to unmount and repeat the check, which was not done. What is independently established from the code is that this kernel never writes the flag, so the gap described in consequence exists regardless of what set the bit in this particular observation. Revised 2026-12-10 (core-log entry 17): the gap is closed and both directions were then measured on hardware. A card found DIRTY at mount read clean after a completed upload and close, and a card found clean read DIRTY after an upload was cut off by a board reset partway through, with the partial file left at its truncated length. That is the whole mechanism demonstrated: the mark precedes the write, and only a successful close clears it. Revised 2026-12-10 (core-log entry 20): the clean-mark path itself was re-verified after the Arc::ptr_eq defect was found in the same helper, because a guard that could not see a second descriptor would have marked the volume clean with a file still open. Two readings from the boot log discriminate: with a write handle closed but a second read handle still open the volume came back DIRTY, and with both handles closed it came back clean, so the mark waits for the last descriptor rather than for the first close."
- record_id: FS-008
  kind: PROTOCOL
  topic_id: FS
  title: "BPB_FSInfo is relative to the volume start, not to the FAT"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "The BPB field at offset 48 names the sector holding the FSInfo structure, and that number counts from the first sector of the volume, the same origin as the reserved-sector count and the FAT locations. Adding it to the FAT LBA rather than the partition LBA lands inside FAT1, where the bytes are FAT entries and carry neither the lead signature 0x41615252 nor the structure signature 0x61417272."
  consequence: "kernel/src/fs/fat32.rs computed the FSInfo sector as fat_lba plus the BPB value, which is 64 sectors past the correct place on this card because the volume reserves 64 sectors before its first FAT. The signature check then rejected the sector and returned early, so every FSInfo update was a silent no-op while the code looked correct and the function had no error path to notice. Geometry now carries volume_lba separately from fat_lba, and the distinction is stated where it is used. The general lesson, which applies to every BPB field: an offset in the BPB is measured from the start of the volume unless the specification says otherwise, and mixing it with a FAT or data offset happens to look plausible because both are sector numbers."
  sources:
    - "Microsoft FAT32 file system specification: the BPB_FSInfo field and the reserved-sector region it indexes"
    - "fsck.fat 4.2 on this bench: 'Free cluster summary wrong' reported on every run while the update was a no-op"
    - "kernel/src/fs/fat32.rs: volume_lba and fat_lba in Geometry, and read_fsinfo_free_at used for the mount-time report"
    - "Measurement on this bench 2026-12-10 (core-log entry 19)"
  verification: "Confirmed by the change in fsck's output. With the wrong offset, fsck reported a free-cluster summary error on every single run, including after deletions that should have corrected it, and the kernel's own mount-time report could not exist because the read failed its signature check. With the offset corrected, the kernel reads and prints the on-disk count at mount, that count moved by exactly three when a three-cluster file was created and returned by exactly three when it was deleted, and fsck reported no free-cluster-summary line at all for the first time in this sequence."

- record_id: FS-009
  kind: PROTOCOL
  topic_id: FS
  title: "A FAT file must be unpublished before its chain is freed"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "Deletion touches the same two structures as creation, in the opposite order. The directory entry says the file exists; the FAT entries say which clusters it owns. Unpublishing first means an interruption leaves clusters allocated but unnamed, which a checker reports as lost and reclaims. Freeing first means an interruption leaves an entry naming clusters the FAT calls free, so a later allocation can hand one of them to another file and two names end up sharing data."
  consequence: "kernel/src/fs/fat32.rs unlink marks the short entry and its long-name run free, and only then calls free_chain and credits the count back through fsinfo_freed. The long-name run has to go in the same step: those entries sit immediately before the short one, and a reader that finds orphaned fragments attaches them to whatever file follows, silently renaming it. free_chain reads each FAT entry before clearing it, because clearing destroys the link to the next cluster, and bounds the walk by the cluster count so a corrupt or looping chain terminates. The mirror-image risk means the deletion path cannot simply reuse the creation ordering, and a future TRUNCATE or overwrite will face the same choice because both free an existing chain."
  sources:
    - "Microsoft FAT32 file system specification: directory entries, FAT chains, and the absence of journalling"
    - "fsck.fat 4.2 on this bench: its unused-cluster and duplicate-entry checks"
    - "kernel/src/fs/fat32.rs: FatInode::unlink, free_chain and fsinfo_freed"
    - "Measurement on this bench 2026-12-10 (core-log entry 19)"
  verification: "Confirmed on hardware in both directions. Nine files were deleted over SFTP, including one long-named file whose fragments had to go with it and two that fsck had earlier reported as duplicate entries; fsck then reported nine files and sixteen clusters in use with no unused clusters and no duplicate entries. A three-cluster file created and then deleted moved the on-disk free count down by three and back up by three, and blk64k.bin still hashed to 4b640d85ab3ba30fd02c9fc9db4a8928f416322ad27022ea58a65aaee68a4df2 afterwards, so unrelated data survived the deletions. Removing a directory was refused, and removing a file another descriptor held open was refused, which is a deliberate divergence from POSIX recorded in the same cycle. Revised 2026-12-10 (core-log entry 22): the freeing half is still unproven by interruption. The power-cut test exercised the write path, and its fsck showed no unused clusters, which is consistent with deletions crediting the count correctly, but no deletion was interrupted. What did get confirmed is that the free path and the summary agree under ordinary use: after ten files were deleted their clusters returned to the count exactly, and the accounting balanced against fsck's own figure of 109 clusters in use. Revised 2026-12-10 (core-log entry 27): the freeing half is now proven by an actual interruption, not a staged one. Deleting a 256 MiB file over SFTP (powdel-a.bin, 8192 clusters) drove the node into a reset partway through free_chain. On the card afterwards the entry was gone from the directory, so the unpublish had completed, and fsck.fat -n -v reported `Reclaimed 6714 unused clusters (220004352 bytes)` with no cross-link, no duplicate entry and no chain naming free space. That is the exact shape the protocol predicts: 1478 of the 8192 clusters had been freed before the reset (8192 - 6714, measured, not assumed), and the remaining 6714 were left allocated and unreferenced, which is recoverable by a checker. The arithmetic closes on every axis: 6714 x 32768 bytes is 220004352 exactly; the volume ended at 8301 clusters in use, which is the 109 baseline plus powdel-b.bin's 8192; and the FSInfo summary read 3890237 against fsck's 3896951, the difference being exactly the 6714 that fsinfo_freed never got to credit, which confirms the reset landed inside free_chain before the count was returned. The volume also came back marked DIRTY, which is `FS-012` holding in the crash direction. Had the order been reversed, an entry would have named clusters the FAT already called free and a later allocation could have handed them out twice; instead the only damage was unreferenced space, reclaimed by a read-only check. A second observation from the same check belongs here because this ordering is what makes it harmless: fsck reported `FATs differ but appear to be intact. Using first FAT.`, which is the two allocation-table copies having diverged because each entry is written to them in two separate block operations. set_fat_entry writes the second copy first and the first copy second, and a checker reads the first, so an interruption leaves the copy being read stale -- naming clusters allocated that are no longer referenced -- rather than ahead of the directory. That yields an orphan, which is reclaimable, instead of a cluster the table calls free while an entry still names it. Had the order been the other way round the divergence would point the unsafe way."
- record_id: FS-010
  kind: PROTOCOL
  topic_id: FS
  title: "A directory owns a cluster, and its dot-dot goes to zero when the parent is root"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "A FAT directory is not a special entry type with no storage: its directory entry carries a first-cluster field exactly as a file's does, and the cluster it names holds the directory's own entries. The first two of those entries are literal 11-byte names, dot and dot-dot, both with the directory attribute and a size of zero. Dot names the directory itself; dot-dot names the parent's first cluster, except when the parent is the root, where it must be 0. The root has no entry of its own to point at, and zero is the reserved value meaning exactly that."
  consequence: "kernel/src/fs/fat32.rs create() allocates and zeroes a cluster for a directory, writes its dot entries there, and only then publishes the parent's entry naming it, which is the same publish-last order as a file. Two mistakes are easy here and both were made and caught. Omitting the first-cluster field in the published entry leaves a directory that claims cluster 0, which every lookup rejects, so it appears as a file and anything nested inside it fails; that fault is invisible at the root if only creation is tested, because the entry itself looks fine. And writing the parent's cluster number into a child of the root produces a tree that a checker reports as a cross-link rather than as a naming error, so a wrong dot-dot presents as corruption. `dotdot_target` therefore answers 0 for the root specifically."
  sources:
    - "Microsoft FAT32 file system specification: the directory entry's first-cluster field, and the dot and dot-dot entries with root's parent as zero"
    - "fsck.fat 4.2 on this bench: its cross-link and unused-cluster checks, which are what a wrong dot-dot or an unpublished cluster produce"
    - "kernel/src/fs/fat32.rs: create's directory branch, write_dir_dots and dotdot_target"
    - "Measurement on this bench 2026-12-10 (core-log entry 23)"
  verification: "Confirmed on hardware. Three levels of directory were created and each level listed correctly from its parent, a file written inside the innermost directory read back intact, rmdir refused a directory holding a child and refused one holding a file, and rmdir succeeded on an empty one. The cluster-0 defect was found by exactly that test rather than by reading: root-level mkdir appeared to succeed while nested mkdir failed, and fsck later attributed the two leaked clusters to directories created by that build whose entries named cluster 0, since a later rmdir read cluster 0 and the free path treats 0 as nothing to free. fsck on the resulting volume reported no cross-link and no duplicate entry across the three-level tree, and its free-cluster arithmetic reconciled exactly with the kernel's once its own pending repairs were accounted for."
- record_id: FS-011
  kind: PROTOCOL
  topic_id: FS
  title: "A FAT rename is copy-then-delete, and the order decides what is lost"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "FAT provides no rename operation. Changing a file's name means writing a new directory entry that describes the same data and then removing the old one, so the two states before, between and after are the only ones available: the old name alone, both names, and the new name alone. No ordering reaches the last state from the first without passing through the middle, so a rename cannot be made atomic on this filesystem."
  consequence: "The middle state is chosen rather than avoided. kernel/src/fs/fat32.rs publishes the new entry first and deletes the old second, because the two possible interruptions are not equally bad: an interruption after the new entry exists leaves two names sharing one cluster chain, which a checker reports as a cross-link and can repair, with the data still readable under both names, whereas deleting first would orphan the chain and lose the file entirely. Everything describing the data -- first cluster, size, attributes, timestamps -- is copied from the old entry, so a rename moves the name and nothing else. Two further constraints are deliberate: the entry being renamed is excluded from its own collision set, or every rename to a similar name would gain a spurious numeric suffix, and renames between directories are refused with an unsupported-operation status rather than silently performed, because a client that asked to move a file must not be told it succeeded."
  sources:
    - "Microsoft FAT32 file system specification: directory entries as the only naming structure, and the absence of a rename operation"
    - "kernel/src/fs/fat32.rs: FatInode::rename_child, find_entry and free_dirent_run"
    - "kernel/src/vfs/mod.rs: rename, which requires both paths to share a normalised parent"
    - "Measurement on this bench 2026-12-10 (core-log entry 24)"
  verification: "Confirmed on hardware. A 600-byte file with a long name was renamed to a different long name, the old name disappeared, and the content hash was unchanged. A file was renamed from a short name to a long one and a new file created immediately afterwards; the new file took its own name correctly, which is the test for orphaned long-name fragments, since a fragment left behind by the rename would have been adopted by the next entry. Renaming onto an existing name was refused and the target was untouched, renaming across directories was refused and the file stayed where it was, and a rename inside a subdirectory worked. Filesystem checking on the resulting volume reported no cross-link and no duplicate entry. Revised 2026-12-10 (core-log entry 25): fsck on the volume this cycle produced reported nothing at all, which is the check the entry above could not make. Ten files and 109 clusters in use, no unused clusters, no duplicate entry, no cross-link, no free-cluster-summary error and no boot-sector difference, and the cluster count reconciled exactly against the sum of the file sizes and three directory clusters. So the copy-then-delete rename leaves no orphaned chain and no orphaned long-name run behind it on this volume."

- record_id: FS-012
  kind: PROTOCOL
  topic_id: FS
  title: "A refused operation must not be allowed to dirty the volume"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "The FAT clean-shutdown bit is the volume's only record of whether its last writer stopped on purpose, and a checker reads it to decide whether to trust the allocation state. It is a single flag with no owner, so whatever was last written decides what a later reader believes. That means the order in which an operation clears and restores it is itself part of the protocol, not an incidental detail of where the calls happen to sit."
  consequence: "kernel/src/fs/fat32.rs clears the flag at the start of a mutation and sets it again at the end, so a mutation that does not finish leaves the volume marked dirty, which is the intent. The trap is the operation that refuses: if the flag is cleared before the reason for refusal is known, a request that changes nothing still leaves the volume dirty, and no later call restores it, because the restore lives at the end of the path that was never reached. `unlink` had this defect -- it cleared the flag, then looked the name up, so asking to delete a file that did not exist left the volume dirty for the rest of the session, while `rmdir` had always looked first. The rule now applied to both is that lookup and the emptiness check come before anything is marked, so a refusal changes nothing. A second consequence follows from there being no unmount hook: the restore only ever happens at the end of a completed operation, so a session that ends by disconnecting rather than by any shutdown cannot launder a dirty volume clean, which is what makes the flag readable evidence after a power cut."
  sources:
    - "Microsoft FAT32 file system specification: the clean-shutdown and hard-error bits in the FAT32 extended boot sector flags field"
    - "kernel/src/fs/fat32.rs: mark_dirty and mark_clean, and the order in FatInode::unlink and FatInode::rmdir"
    - "kernel/src/fs/fat32.rs line 209: the mount path prints the flag rather than clearing it"
    - "Measurement on this bench 2026-12-10 (core-log entry 26)"
  verification: "Confirmed on hardware. Two deletions of names that do not exist were issued as the last write-path operations of a session, both refused, and the board was then reset with no unmount and no shutdown; the next mount printed `[fat32] volume state: clean`. Under the previous ordering the same sequence would have printed DIRTY, since the clearing call preceded the lookup and the restore call was never reached. That the flag can only be restored by a completed operation was confirmed by reading the source: mark_clean has five call sites and all of them are the tail of a successful mutation, with no shutdown or unmount path among them, so a disconnecting session leaves the flag wherever the last operation left it."

- record_id: FS-013
  kind: PROTOCOL
  topic_id: FS
  title: "A FAT write path must cache the chain tail or it is quadratic"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "A FAT chain is a linked list stored in the allocation table: a cluster's entry names the next cluster, and nothing names the last one. Reaching cluster n therefore costs n table reads, and there is no index to consult. A write path that needs the chain's tail, or needs to reach a cluster partway along it, must either pay that walk on every call or remember where the chain ended last time. Paying it per call is not merely slow, it is quadratic: a sequential transfer of n clusters walks an average of n/2 clusters per call, so total cost grows with the square of the file size while the work actually required grows only with the file size."
  consequence: "kernel/src/fs/fat32.rs keeps a WriteState per inode that caches the chain's final cluster and its length, and write_at consults it before walking. Establishing the cache costs one walk, on the first write to that inode; every later append then lands on the tail with no walk at all. Before the cache existed, write_at walked twice per call: once to find the tail it was extending from, and again to reach the cluster the write landed in. The cache handles the append case directly and falls back to a walk only for a non-sequential offset. Two details keep it honest. The cache is validated with a single table read against the recorded tail, and discarded if another inode has extended the chain, so a stale tail cannot link into a chain that already belongs to something else; and the cached length is used to decide how far to grow, so the growth loop no longer re-derives the chain length by walking either. The same shape recurred in readdir, which re-walked the directory from the start for each index -- the code noted it as the price of holding no cursor -- and was quadratic in the entry count for the same reason; it now keeps a per-inode resumption offset, and that is sound because vfs::readdir resolves the directory once and then asks for successive indices on that one inode, so two callers listing at once use different inodes and a missed cache only costs a walk. The last instance was outside this filesystem and is now closed too: the SFTP READDIR handler called vfs::stat for each entry so that sizes would be real rather than zero, and each stat resolved the name by scanning the directory from its start, so a listing cost the square of its own entry count in the protocol layer even though the walk beneath it was linear. DirEntry now carries an optional StatMeta that a filesystem fills in when it already has the values while reading the directory, and FAT does; a caller that finds it absent falls back to a lookup, which is what every caller did before. The field is optional rather than defaulted on purpose: substituting zero for metadata a filesystem did not supply would make a listing report that every file is empty, which is plausible and false, and the handler's own comment records that this project has already had to remove output of exactly that kind once."
  sources:
    - "Microsoft FAT32 file system specification: the allocation table as a singly linked chain of cluster numbers, with end-of-chain as the only terminator"
    - "kernel/src/fs/fat32.rs: WriteState, FatInode::write_at, FatInode::readdir"
    - "Measurement on this bench 2026-12-10 (core-log entry 28)"
  verification: "Confirmed on hardware by before-and-after measurement of the same SFTP upload. Before the cache, a 16 MiB upload through SFTP showed every megabyte slower than the last: 1 MiB at 17.6 s, 5 MiB at 113.3 s, 9 MiB at 256.2 s, with the per-megabyte interval growing from 17.6 s to 39.7 s. After the cache, the same upload held a constant pace across 18 MiB, with per-megabyte intervals of 14.2 to 15.4 s and no growth at all, and a single 32 KiB write measured 0.43 to 0.60 s independent of how much had already been written. Content was verified rather than assumed: a 19628032-byte file was read back in full and its SHA-256 matched the all-zero payload written. Deletion, which walks a chain once and never caches, measured 4.8 MB/s and linear, which is the control showing the quadratic behaviour was in the write path alone. What this does not establish: the constant remainder, about 0.48 s per 32 KiB write, is the SD bus at its deliberately conservative 4 MHz, roughly 7 ms per 512-byte block, and was not addressed. Revised 2026-12-10 (core-log entry 30): readdir was fixed the same way and the gain measured by A/B on the same directory. A sixty-entry listing on the console took 2.813 s before the change and 0.125 s after, a factor of about 22, and the names returned were checked to be exactly the sixty that were created, which is the test that a cursor resuming at the wrong offset would fail while still looking fast. Instrumentation confirmed the cache was hit rather than assuming it: the final end-of-listing probe reported a hit, so the sequential pattern the VFS drives is the one the cache serves. The same measurement exposed the remaining quadratic, which is worth stating because it is easy to mistake for the one just fixed: listing those sixty entries over SFTP took 4.1 s while the console took 0.125 s, and the difference is the READDIR handler calling vfs::stat per entry, each of which re-scans the directory by name. Revised 2026-12-10 (core-log entry 31): the per-entry stat is gone and the same measurement closes it. Listing sixty entries over SFTP took 4.13 s before and 0.37 s after, about eleven times faster, with the sizes checked to be the real ones rather than zero: the sixty files had been created at sizes 100 to 159 bytes and every one of them listed at its true size. The fallback path was checked for fidelity rather than assumed, because six filesystems still pass no metadata: every entry of seven directories was compared between the listing and a direct vfs::stat of the same path, 323 entries in all, and not one disagreed. That is the check that matters here, since it shows the optimisation is invisible where it does not apply and exact where it does."

- record_id: FS-014
  kind: PROTOCOL
  topic_id: FS
  title: "fsck.fat -a salvages orphaned chains into FSCKnnnn.REC rather than freeing them"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "`Reclaimed` is the wrong word for what fsck.fat does to an orphaned chain under `-a`, and reading it as recovery leads to a wrong conclusion. A chain whose clusters are allocated but referenced by no directory entry contains data the checker cannot know is unwanted, so it reparents the chain under a newly created file in the root directory named FSCKnnnn.REC instead of clearing its entries. The clusters are therefore not freed: their ownership changes from nothing to a file. The space is only returned when that file is deleted deliberately."
  consequence: "Two consequences follow, and both mislead if unanticipated. The cluster count in fsck's closing summary does not fall after such a repair -- it was 13584 before and 13584 after, which reads as a repair that failed to take -- and the file count rises by one per salvaged chain, from 10 to 12. Under `-n` the same clusters are reported and left alone, so a read-only check gives the same number and the same 'Auto-correcting' line each time; a chain is not damaged by being checked, only re-reported. The summary line also counts differently between modes: the earlier `-n` runs closed at 8301 and 109 clusters, which excluded the orphans, while the `-a` run closed at 13584, which included them, and comparing those two numbers as though they measured the same thing invites the conclusion that the repair regressed. The recorded trap is therefore to read the closing count only after confirming which mode produced it, to expect the file count to move, and to delete the FSCK files once their contents have been shown to be expendable -- without that last step the volume keeps the damage as a file forever and no error is ever raised again."
  sources:
    - "fsck.fat 4.2 on this bench, run in both -n and -a modes against the same damage (core-log entries 27 and 29)"
    - "dosfsck documentation: the FSCKnnnn.REC naming for reclaiming orphaned clusters"
    - "kernel/src/fs/fat32.rs: unlink, whose unpublish-before-free order is what produces orphans rather than cross-links"
  verification: "Confirmed on hardware by a repair whose arithmetic closes exactly. After two interrupted deletions left two chains unreferenced, `fsck.fat -n -v` reported `Reclaimed 13475 unused clusters (441548800 bytes)` and closed at 12 files and 13584 clusters in use. `fsck.fat -a -v` then reported `Reclaimed 13475 unused clusters (441548800 bytes) in 2 chains` -- naming two chains, which is the count of interrupted deletions -- and also closed at 12 files and 13584 clusters, the same figure, because the clusters had changed owner rather than been freed. Mounting confirmed the mechanism directly: FSCK0000.REC at 220004352 bytes and FSCK0001.REC at 221544448 bytes, which is 6714 and 6761 clusters, summing to exactly the 13475 reported. Both were verified to be expendable rather than assumed: the first megabyte of each was all zeros, and the whole of the smaller file was scanned for any non-NUL byte and had none, so they were the zero-filled payload of the interrupted uploads. Deleting them returned the volume to `10 files, 109/3905252 clusters` with no FAT divergence and no free-cluster-summary error, which is the same clean reading the card gave before the large-file testing began."

- record_id: FS-015
  kind: PROTOCOL
  topic_id: FS
  title: "Truncate must publish the empty entry before freeing the old chain"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "Truncating a file is the first operation that destroys data which already exists, and it touches the same two structures as deletion: a directory entry that says the file has some length and a chain that says which clusters it owns. Emptying it therefore has an order, and only one of the two orders leaves a state a reader can trust. Writing the entry to cluster zero and length zero first makes the file a complete, valid empty file before any cluster is released; freeing the chain first would leave the entry naming clusters the allocation table already calls free."
  consequence: "kernel/src/fs/fat32.rs implements this in FatInode::truncate: it flushes the directory entry to zero length and zero first cluster, invalidates the write-path cache of the chain's tail and length, and only then frees the old chain and credits the count back through fsinfo_freed. The cache invalidation is not incidental. The chain those cached values describe no longer belongs to the file, so a surviving cache would make the next append link into it and hand the file clusters that are by then on the free list -- the same cross-link the ordering exists to prevent, arriving by a different route. An interruption between the entry write and the free leaves an empty file and an unreferenced chain, which a checker reclaims; the reverse order would leave an entry naming free clusters, which a later allocation can hand to another file. This is the deletion rule of `FS-009` applied to data that already exists, and the cost of a mistake is higher because the old contents are gone the moment the entry is cleared."
  sources:
    - "Microsoft FAT32 file system specification: a directory entry's first-cluster and size fields, and zero as the representation of an empty file"
    - "kernel/src/fs/fat32.rs: FatInode::truncate, WriteState, lock_held_flush_entry and free_chain"
    - "kernel/src/vfs/file.rs: OpenFile::new, which calls inode.truncate(0) when the TRUNC flag is set"
    - "Measurement on this bench 2026-12-10 (core-log entry 32)"
  verification: "Confirmed on hardware. Re-uploading over an existing name was previously refused outright; it now works in both directions. A 4000-byte file was overwritten with 200 bytes, then with 900000 bytes, then back to 4000, and each time the size and the full content were read back and matched exactly. That the old chains were actually released was checked separately, because a truncate that forgot to free would look identical in any content test: the volume's own mount reported 109 clusters in use, which is the exact baseline for the files that remain, after all four truncations including the one that released a 900000-byte chain. Filesystem checking then reported ten files and 109 clusters in use with no unused clusters, no FAT divergence and no free-cluster-summary error, which is the same clean reading the card gave before any of this testing. The EXCL flag was verified with raw SFTP packets rather than through a client library, since paramiko's 'x' mode sets CREATE and EXCL but omits WRITE and therefore never reaches this path: WRITE|CREATE|EXCL created on a fresh name and was refused on an existing one, and WRITE|CREATE|TRUNC opened and truncated. What this does not establish: the interruption between the entry write and the chain free was not staged, so that window is reasoned from the ordering rather than observed, exactly as `FS-011` stood before its power-cut test."

- record_id: FS-016
  kind: PROTOCOL
  topic_id: FS
  title: "A slow chain free may be deferred once the name is gone"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "Deleting a file does two things of very different cost: removing its name, which is one directory write, and releasing its clusters, which is four block operations each. Only the first is what the client asked for. The second is bookkeeping, and because unpublishing the name already makes the data unreachable, the release can happen after the client has been answered instead of before. The bound on this is not correctness but patience: a 256 MiB file is about 8192 clusters, roughly 64 seconds at this bench's bus rate, and a request that spends that long inside one call exceeds any client's timeout and starves the radio, since the net task both answers clients and services esp-wifi."
  consequence: "kernel/src/fs/fat32.rs frees up to a small inline budget and queues the remainder, four blocks at a time, drained in bounded slices from the net loop and from the heartbeat task. The inline budget is what keeps small files on exactly the path they had before, with no queue and no background work; the heartbeat is what keeps a deletion typed at the serial console progressing when the radio is down and the net task does not exist. Deferral is safe only because of `FS-009`: the name is gone, so the clusters are referenced by nothing, and nothing allocates them in the meantime because the allocation table still marks them used. A slice interrupted anywhere leaves some clusters freed and the rest allocated but unreferenced, which is the same recoverable state, just smaller, and losing the queue entirely -- to a reboot or a task that never runs -- leaves exactly that state for a checker to reclaim. The volume is deliberately left marked dirty while work is queued and marked clean only when the queue empties, because clusters that are unreferenced but still marked used are not a tidy volume and saying otherwise would make a checker's report look wrong. This is a latency fix and not a correctness fix: it changes when the work happens, never the order in which the structures are changed."
  sources:
    - "kernel/src/fs/fat32.rs: free_chain_budgeted, free_or_defer, queue_free and service_pending_frees"
    - "kernel/src/drivers/wifi.rs and kernel/src/main.rs: the net loop and heartbeat drain sites"
    - "kernel/src/fs/fat32.rs: FatInode::unlink, rmdir and truncate, which share the deferred release"
    - "Measurement on this bench 2026-12-10 (core-log entry 33)"
  verification: "Confirmed on hardware by the client-visible wait time, which is the thing the change exists to reduce. Deleting an 8 MiB file -- 256 clusters, thirty-two times the inline budget -- returned from the remove call in 0.13 s, against roughly two seconds of chain freeing that it used to wait for, and a 256 MiB deletion that previously took 63.7 s now returns in about a tenth of a second. Small files were checked to be unaffected: a one-cluster delete measured 0.098 s and creates no queued work at all. That the deferred half actually completes was checked by the volume's own accounting rather than by the absence of an error: after every test the mount reported 109 clusters in use, which is the exact baseline, and filesystem checking on the resulting card reported ten files and 109 clusters with no unused clusters, so no chain was left behind. A defect in this change was found and fixed on hardware rather than by reading it: the first version of the drain had two early exits that returned before the volume was marked clean, so the cluster count was correct while the volume still declared itself DIRTY, which is precisely the false alarm that trains a reader to ignore the flag; it now has a single exit. What this does not establish: the queue being lost mid-drain, to a reboot or a task that never runs, was not staged. That case is designed to leave orphaned clusters for a checker, and it is reasoned from the ordering rather than observed."

- record_id: FS-017
  kind: PROTOCOL
  topic_id: FS
  title: "Free space is read from the volume's summary and agrees with a checker"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "FAT32 keeps the number of free clusters in an FSInfo sector, and a peer checker reads that sector rather than counting the allocation table. A filesystem that answers a free-space query from anywhere else is describing a different volume from the one a checker will describe, even when neither is obviously wrong. The only free-space figure worth reporting is the one on the card."
  consequence: "kernel/src/fs/fat32.rs reads the FSInfo sector on each query rather than caching a count, so the answer reflects what is on the medium and cannot drift from it while the write path credits and debits that same field. The block size it reports is the cluster size, because that is what FAT allocates in, which makes its numbers the same numbers a checker prints -- 3905252 blocks and 3905143 free against fsck's `109/3905252 clusters` for the same card. Three answers are deliberately uninformative rather than invented. The inode counts are zero because FAT has no inode table, and a fabricated count would be the plausible-but-false output this project has had to remove before. The volume identifier is zero because no stable one is exposed. And a summary sector that cannot be read or is marked unknown reports the volume as fully used rather than fully free: under-reporting free space makes a client refuse a write it could have completed, while over-reporting makes it begin an upload that fails partway and leaves a fragment, so the annoying failure is the one to prefer. The protocol side matters as much as the arithmetic: nothing here handled the EXTENDED request at all, so every extended request -- including the statvfs a client uses to show free space -- was answered as unsupported, and a client showed a volume of unknown size no matter what the filesystem could compute."
  sources:
    - "Microsoft FAT32 file system specification: the FSInfo sector and its free-cluster count"
    - "OpenSSH sftp protocol extensions: statvfs@openssh.com and its reply layout"
    - "kernel/src/fs/fat32.rs: Fat32::stat and read_fsinfo_free_at; kernel/src/vfs/mod.rs: statfs; kernel/src/drivers/ssh/sftp.rs: the EXTENDED arm"
    - "Measurement on this bench 2026-12-10 (core-log entry 34)"
  verification: "Confirmed on hardware against an independent checker rather than against its own arithmetic. The extended query on the card returned f_bsize 32768, f_blocks 3905252 and f_bfree 3905143, which are exactly the cluster size, total cluster count and free cluster count that fsck.fat reports for the same card, and a query on a subdirectory returned the same volume, confirming the longest-prefix resolution picks the filesystem that actually holds the path. That it tracks reality rather than repeating a cached figure was checked by changing reality: writing a 2 MiB file moved the reported free count down by exactly 64 clusters, which is 2 MiB over the 32 KiB cluster, and deleting it returned the count to the same value it started at. The other mounts were checked for regressions, since the query resolves through the VFS rather than through FAT: the flash filesystem reported 999 blocks of 4096 with 500 free and the littlefs volume 15 blocks with 14 free, both agreeing with what `df` prints from the same underlying figure. `df /mnt/sd` now reports 124968064 one-kilobyte blocks total with 3488 in use against 109 clusters of live files, which is the same information in different units, so the three consumers agree. What this does not establish: nothing here was exercised against a client that draws a free-space bar, since the test drove the extended request directly; FileZilla's own display was not observed."




- record_id: FS-006
  kind: PROTOCOL
  topic_id: FS
  title: "Uniqueness in FAT is on the 8.3 name, so long names can collide on disk"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "Every directory entry carries an 11-byte short name, and an optional run of preceding long-name entries that a reader prefers when present. Uniqueness is defined over the short name: two long names that differ only beyond the character where the short name is truncated produce the same 8.3 name, and both entries then occupy the directory with identical short names. fsck reports this as a duplicate directory entry and repairs it by renaming one to FSCK0000.000, so the data survives but the name is lost."
  consequence: "A writer must therefore test collisions against the short names actually present, not against the long names it can read back. kernel/src/fs/fat32.rs compared a candidate 8.3 name against the long names from `readdir`, which never match when a long name exists, so collision detection was dead for any file needing a numbered suffix: the first interrupted.bin became INTERR~1.BIN and interrupted2.bin became INTERR~1.BIN too. `FatInode::short_names` now reads the 8.3 names straight out of the directory entries and the whole read-then-write happens under one lock, so two concurrent creations cannot both see a name free. The general rule for this filesystem is that any uniqueness check has to be made against the form the check will be enforced in."
  sources:
    - "Microsoft FAT32 file system specification: the 8.3 directory entry name field, long-name entries, and name uniqueness"
    - "fsck.fat 4.2 on this bench: its report of a duplicate directory entry and the FSCK0000.000 rename"
    - "kernel/src/fs/fat32.rs: short_name, short_names, and FatInode::create"
    - "Measurement on this bench 2026-12-10 (core-log entry 18)"
  verification: "Found by running fsck.fat on a card this kernel had written, which reported /interrupted.bin as a duplicate directory entry with two sizes, and renamed the second to FSCK0000.000. The two names were reproduced in isolation: short_name_for('interrupted.bin') and short_name_for('interrupted2.bin') both yield INTERR~1.BIN, because both bases truncate to INTERRU before the ~1 suffix. After the fix, three files in the same family created in sequence took INTERR~2.BIN, INTERR~3.BIN and INTERR~4.BIN, and fsck on the resulting card reported no duplicate for any of them, flagging only the original pair written by the defective build, which remains on the card as unrepaired evidence."

- record_id: FS-007
  kind: PROTOCOL
  topic_id: FS
  title: "FSInfo carries a free-cluster hint that a writer must maintain"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "The sector named by BPB_FSInfo holds an FSInfo structure: lead signature 0x41615252 at offset 0, a structure signature 0x61417272 at offset 484, and the last known free-cluster count at offset 488. The count is a hint rather than authority, and the value 0xFFFFFFFF means unknown. A volume whose count drifts is still mountable and its data still readable, but every checker that compares the hint against reality reports the difference."
  consequence: "kernel/src/fs/fat32.rs allocates clusters without touching this count, so it drifted one cluster low per interrupted or misattributed allocation and fsck reported 'Free cluster summary wrong' on every run. `Fat32Inner::fsinfo_account` now decrements it by one per allocated cluster, after checking both signatures so a volume without a real FSInfo is left alone, and it leaves an unknown count unknown rather than inventing a number. The maintenance is deliberately best effort: a card that will not accept the write is still correct, and failing an allocation over a stale hint would be worse than the hint. Only the primary copy is updated, which the specification treats as the one that counts."
  sources:
    - "Microsoft FAT32 file system specification: FSInfo sector, the two signatures, the free-cluster count and the unknown value"
    - "fsck.fat 4.2 on this bench: its 'Free cluster summary wrong (3905165 vs. really 3905166)' report and its automatic correction"
    - "kernel/src/fs/fat32.rs: fsinfo_account, BPB_FSINFO, and the call from alloc_cluster"
    - "Measurement on this bench 2026-12-10 (core-log entry 18)"
  verification: "Confirmed from the disk itself, after an earlier attempt was measured the wrong way. The first version offset BPB_FSInfo from the FAT instead of the volume (FS-008), so every update was a silent no-op, and the check used statvfs on a mounted card, which reports the kernel in-memory accounting rather than the on-disk word: a completely dead feature looked like it worked for two cycles. The kernel now prints the count it reads from the disk at mount, so verification does not pass through a host driver. On the fixed build the count read 16 clusters in use; creating a 98304-byte file, exactly three clusters, moved it to 19; deleting that file returned it to 16; and fsck then reported 16 clusters in use with no free-cluster-summary line at all, having reported one on every previous run. Revised 2026-12-10 (core-log entry 19): the maintenance now works in both directions and is demonstrated rather than asserted. Revised again 2026-12-10 (core-log entry 20): the 71-cluster drift left behind by the broken version was NOT repaired by this kernel. It disappeared between an fsck that reported it and a mount-time read that did not, and the only thing that happened in between was mounting the card on a PC, whose vfat driver rewrites FSInfo on unmount. The 16 to 19 to 16 deltas above remain genuine because they were measured on the board with the host hands off, but the historical correction belongs to Linux, and attributing it to this code would have been wrong."






- record_id: TOL-001
  kind: TOOLCHAIN
  topic_id: TOL
  title: "Build with cargo, save a full image with espflash, flash it at 0x20000 with esptool"
  status: VERIFIED
  verified_date: 2026-12-12
  statement: "The kernel and its embedded userland build with cargo against the esp Rust toolchain. The resulting ELF is converted to a full flash image by espflash save-image with the chip, flash size and partition table named, and written by esptool at 0x20000."
  consequence: "espflash 3.3.0 connects to this board's native USB port for board-info (BRD-004, core-log entry 70) but has not been confirmed to flash through it, so it is used as the image builder and esptool writes the image. The recipe is: set PATH to the esp toolchain and RUSTC to ~/esp-rust/esp-os/bin/rustc, run cargo build --release at the repository root, run espflash save-image --chip esp32s3 --flash-size 16mb -T partitions.csv on target/xtensa-esp32s3-none-elf/release/kernel, then esptool --chip esp32s3 -p <port> -b 460800 --before default_reset --after hard_reset write_flash 0x20000 <image>. The serial port number changes across resets, so it must be globbed rather than assumed. A hung board is recovered with esptool read_mac, which resets it. On this Linux bench esptool is not on PATH: it is esptool 4.12.0 in the ESP-IDF Python environment, run as ~/.espressif/python_env/idf5.3_py3.14_env/bin/python -m esptool, and espflash is in ~/.cargo/bin."
  sources:
    - "espflash and esptool, as installed on this bench"
    - "Cargo.toml, rust-toolchain.toml, espflash.toml and partitions.csv in this repository"
  verification: "Exercised on this bench through the whole session: every image described in the log was built and flashed this way, the app wrote at 0x20000 with esptool reporting a verified hash, and the recipe rebuilt successfully after the tree was moved to a new path. Revised 2026-12-12 (core-log entry 79): the claim that espflash cannot connect over the native USB port was narrowed to match BRD-004 and entry 70, where espflash 3.3.0 connected for board-info over 303a:1001; flashing through espflash remains unconfirmed, so esptool is still the writer."

- record_id: TOL-002
  kind: TOOLCHAIN
  topic_id: TOL
  title: "The esp toolchain's rust-src is pruned and needs a full copy"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "The esp Rust toolchain ships a pruned rust-src that cannot build a component which needs the standard library."
  consequence: "The build is pointed at a toolchain home at ~/esp-rust/esp-os assembled as a hardlink copy with a full nightly-2026-06-30 rust-src in place, and RUSTC is set to that directory's rustc. A fresh machine needs this directory built before anything here compiles; it is a property of the toolchain distribution, not of this project, and it is recorded so the setup is repeatable rather than remembered."
  sources:
    - "esp Rust toolchain installation on this bench, and the rust-src directory it ships"
    - "~/esp-rust/esp-os on this bench: the hardlink copy with the full nightly rust-src"
  verification: "Confirmed by the build failing against the stock toolchain and succeeding against the copy, reproducibly, including after the repository was moved to a new path. The directory lives outside the repository and is therefore not backed up by it."

- record_id: TOL-003
  kind: TOOLCHAIN
  topic_id: TOL
  title: "A userland binary must be listed in APPS in kernel/build.rs"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "The kernel's build script reads an APPS list of names, rebuilds each corresponding source file under userland/apps/src/bin, patches its relocations and embeds it into the espfs image that becomes the root filesystem."
  consequence: "Writing a new program is not enough: if its name is absent from APPS, the binary is never built or embedded, and the board reports the command as unknown with nothing on the host to suggest why. The build script forces the source's modification time to make cargo rebuild it, so an edit to an already-listed program does take effect. A program also has to fit the per-process slot budget (SOC-002) to run, which is a separate and much larger constraint."
  sources:
    - "kernel/build.rs: the APPS list and the relocation patching that embeds each binary"
  verification: "Confirmed on this bench: sdread and sdbench were written, added to APPS, and became runnable; sdbench was silently absent until it was added, despite compiling cleanly on its own."

- record_id: TOL-004
  kind: TOOLCHAIN
  topic_id: TOL
  title: "openocd-esp32 and gdb halt the board over its built-in USB-JTAG"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "The ESP32-S3's USB Serial/JTAG peripheral also exposes a JTAG interface, which openocd-esp32 drives with its board/esp32s3-builtin.cfg configuration and serves to gdb on port 3333. gdb can then halt the CPU, read pc, ps and the register windows, and unwind a backtrace against the kernel ELF."
  consequence: "A board frozen with interrupts masked, which no console, sampler or watchdog in this kernel can report on, can still be inspected: start openocd from ~/.espressif/tools/openocd-esp32/v0.12.0-esp32-20240318/openocd-esp32 with -s share/openocd/scripts -f board/esp32s3-builtin.cfg, then run xtensa-esp32s3-elf-gdb from ~/.espressif/tools/xtensa-esp-elf-gdb against target/xtensa-esp32s3-none-elf/release/kernel with target extended-remote :3333, monitor halt, info registers pc ps a1 and bt. The serial console must be closed first, and openocd must be stopped by pid rather than with a pkill pattern that also matches the invoking shell."
  sources:
    - "openocd-esp32 v0.12.0-esp32-20240318 and its board/esp32s3-builtin.cfg, as installed on this bench"
    - "xtensa-esp32s3-elf-gdb from ~/.espressif/tools/xtensa-esp-elf-gdb, as installed on this bench"
  verification: "Exercised on this bench on 2026-12-09 (core-log entry 2): halting a board frozen during an SSH transfer returned a 24-frame backtrace from esp-wifi lock_mutex down to kernel::drivers::wifi::net_task, with symbols and line numbers from this project's ELF, and resume plus detach left the target as it was."

- record_id: TOL-005
  kind: TOOLCHAIN
  topic_id: TOL
  title: "A full flash dump carries credentials and must stay untracked"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "A full 16 MiB dump of this board's flash is the only complete backup of it, and it is also a copy of every secret the board holds. The NVS partition carries the Wi-Fi credentials and the host key seed that `host_key_store` persists, so an image committed to a repository publishes material that SECURITY.md and the repository's own ignore rules exist to keep private. The dump is therefore made and kept locally, and what version control records is the fact that it was taken, with its size and digest, not the bytes."
  consequence: "Make the dump with `esptool --chip esp32s3 -p /dev/ttyACM0 -b 1500000 --before default_reset --after no_reset read_flash 0x0 0x1000000`, writing to `backups/`, which .gitignore excludes along with the comment explaining why. At 460800 baud esptool 4.12.0 can land in a slow state at one third of the wire speed -- about 15 KB/s instead of 44 KB/s -- which makes 16 MB take roughly 18 minutes rather than six; at -b 1500000 the fast state measured 180.6 s for 16 MB (743.2 kbit/s), and the same one-third slow state was seen there too though even it is faster. Two checks are worth performing before trusting the file, and both are cheap. The app region at 0x20000 should compare byte for byte against the image last flashed, which proves the read covered the running firmware and not stale or misaligned data; and the partition table at 0x8000 should begin with the `aa50` entry magic, which proves the region parses. A dump named only by date is not enough on a day with more than one firmware state, so the name carries the time as well and earlier dumps are kept rather than overwritten."
  sources:
    - ".gitignore: the backups/ exclusion and its comment naming the NVS credentials and host key seed"
    - "SECURITY.md: the rule against publishing device secrets"
    - "partitions.csv, and the partition table parsed from the dump: nvs 0x9000, factory app 0x20000, fs 0x820000, coredump 0xff0000"
  verification: "Performed on this bench on 2026-12-10 (core-log entry 35). A full read of 0x0 to 0x1000000 returned 16777216 bytes in 387.5 seconds at 346.4 kbit/s, and the file was checked two ways before being kept. Its app region at 0x20000 compared byte for byte against the image flashed in the same cycle, sha256 cce69671320e3a50f800a6cd6e5e68396499ef32dcd802cfaf003e8accfe6053, so the dump contains the firmware actually running; and the partition table at 0x8000 parsed with the expected `aa50` magic into the six expected entries. The dump's own sha256 is 7a9a3bbcaaa0eb901fa38f16ec4543abd15a0c8f09ad2892f7aade02c593199c. `git check-ignore` confirmed the file is excluded by the backups/ rule, and `git status` showed no untracked entry for it, so no accidental commit is likely. An earlier dump from the same day, sha256 69bfd20d371efa53ea272ceb7fbe51955f71c0722af113b21e65a90fe582712c, was left in place rather than replaced. Revised 2026-12-14 (core-log entry 4): a 16 MiB dump at -b 1500000 completed in 180.6 seconds (743.2 kbit/s) as backups/espressowatch-2026-12-14T1321.bin with sha256 9af650825a39c0051d397464f4fcf4a7b778c90fe34717a8e30c3c8edd8b652a; its app region at 0x20000 compared byte for byte with the flashed 2889296-byte image (sha256 e10dae7a80e108651a5200665c8f45a3332322fba28969906303877496d99363) and its partition table at 0x8000 began with the aa50 magic. A first attempt at -b 460800 ran at about 15 KB/s, roughly one third of the expected 44 KB/s, and was cancelled at 71 percent; repeated 64 KB probe reads showed the same one-third slow state on some runs and full speed on others at 460800, 921600 and 1500000, so the slow state is a per-run property of the esptool stub link rather than the board."


- record_id: API-001
  kind: EXTERNAL
  topic_id: API
  title: "This kernel's Mutex disables interrupts for the guard's lifetime"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "kernel/src/arch/xtensa/sync.rs implements a Mutex whose lock disables interrupts and whose drop restores the previous interrupt state, so a guard is held with interrupts off for as long as it lives."
  consequence: "Nothing that blocks, sleeps, or waits on another task may run under one of these guards, because the task that would wake it cannot run while interrupts are off. It also means a pending timer tick is delivered the moment a guard is released, so a switch can be requested from inside a deeply nested call that thought it was alone. This is the mechanism behind the rule that read and write release the fd table guard before touching an inode, and behind the SPI bus being held across a whole transaction rather than per byte."
  sources:
    - "kernel/src/arch/xtensa/sync.rs: Mutex, CriticalSection and interrupts::disable"
    - "kernel/src/vfs/mod.rs: the comment recording that read and write release the fd guard before calling read_at and write_at"
  verification: "Read from the implementation and confirmed by behaviour: a five-minute stall with the console dead is the signature of a task waiting under a guard, and the one console wedge observed in this session was produced by nesting a syscall from inside another syscall, which is the same hazard from the other direction."

- record_id: API-002
  kind: EXTERNAL
  topic_id: API
  title: "esp-wifi runs on heap stacks this scheduler does not own"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "esp-wifi executes parts of its own code on stacks it allocates, not on the stack of the task that called into it, so a timer tick arriving inside that code produces a hardware frame whose stack pointer lies outside every task stack this scheduler knows about."
  consequence: "A scheduler that saves the frame of the current task without checking where that frame lives will store a foreign stack pointer into a process's saved context, after which the process resumes with its context on somebody else's buffer. kernel/src/scheduler/mod.rs therefore refuses to switch when the frame's stack pointer is not inside the running task's stack, and counts the refusals in `sched_deferred` in /proc/stat. Since 2026-12-14 `__level_1_interrupt` records the interrupted stack pointer and `tick` skips its whole body on a foreign stack, counting the skip in `sched_foreign_ticks`, so the deferral path is a backstop rather than the normal case. A resumed task inheriting an elevated PS.INTLEVEL was tested and disproved, because every switch enters at level 3, and must not be revived without new evidence. Foreign-stack frames occur during transfers that complete correctly, so a deferral is not by itself a failure; the whole-board freeze is a separate mechanism (API-003). The stale current-task hypothesis is no longer refuted outright, because sched_repaired has been seen at 1."
  sources:
    - "kernel/src/scheduler/mod.rs: the stack-ownership check in preempt_switch, the sched_deferred counter, and the tick-time stack check with sched_foreign_ticks"
    - "kernel/src/arch/xtensa/interrupts.rs: note_isr_sp recording save_frame.A1 at __level_1_interrupt entry"
    - "Measurement on this bench 2026-12-09: '[sched] foreign stack: cur 14 (/bin/sdbench) user true SP 3fca0c80 PC 4037a307' with 0x4037a307 resolving through addr2line to esp_wifi::common_adapter::semphr_take"
  verification: "Confirmed by addr2line against this project's own kernel ELF: the program counter of the offending frame resolves into esp_wifi, and its stack pointer lies in the DRAM heap rather than in any task stack printed at the same moment. The two disproved hypotheses are recorded because both were acted on before the counters refuted them. Revised 2026-12-09 (core-log entry 2): further frames resolved into the blob's ppCheckTxIdle and esp_wifi semphr_take, sched_deferred reached 42 in a run of twelve transfers that all completed, and one '[sched] current was 12 but the CPU is on 3's stack - correcting' was logged after a run, so sched_repaired read 1 there and the earlier claim that it stays at zero is withdrawn. Revised 2026-12-14 (core-log entry 2 of the new log): on the watch `sched_foreign_ticks` read 124 shortly after boot and 403 after several minutes with rnsh, `sleep`, `wifi scan` and network traffic, while `sched_deferred` stayed at its 8 boot-time deferrals and `sched_repaired` stayed 0; the operator passed the build."

- record_id: API-003
  kind: EXTERNAL
  topic_id: API
  title: "esp-wifi waits for a contended lock by yielding through an interrupt, so masked interrupts deadlock it"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "esp-wifi 0.12.0 runs its own preemptive switcher on the same core, driven by a level-2 timer interrupt and the level-3 Software1 interrupt, and treats all code that is not one of its own tasks as a single main task. Its blob-facing lock_mutex and sem_take loop until the lock is free, calling yield_task between attempts, and yield_task only sets Software1 pending. If the caller has interrupts masked at level 3 or above, the pending yield can never be taken, the esp-wifi task that owns the lock never runs to release it, and the caller spins forever."
  consequence: "No call that can reach the Wi-Fi blob may run under this kernel's Mutex, which masks interrupts for the guard's lifetime (API-001). smoltcp's iface.poll transmits through esp_wifi_internal_tx, so polling the interface while holding NET_SOCKETS deadlocks whenever the blob's transmit mutex is held by an esp-wifi task at that moment, which bulk TX makes likely and which freezes the whole board, console and sampler included. Because esp-wifi sees every EspressoOS task as one main task, its lock ownership cannot tell two of them apart, so only one EspressoOS task should call into the blob. Freeing a received buffer takes a blob mutex as well as transmitting does, so receive is not safe under a guard either. kernel/src/drivers/wifi_queue.rs implements the rule: smoltcp polls an in-memory QueuedDevice under NET_SOCKETS, and only the net task moves frames between it and the WifiDevice, through ingest and flush, with no kernel Mutex held."
  sources:
    - "esp-wifi 0.12.0 src/compat/common.rs: lock_mutex and sem_take, both looping on yield_task"
    - "esp-wifi 0.12.0 src/wifi/mod.rs: the comment in WifiRxToken::consume_token stating that esp_wifi_internal_free_rx_buffer locks an internal mutex and fails in an interrupt-free context"
    - "kernel/src/drivers/wifi_queue.rs: QueuedDevice, ingest and flush"
    - "esp-wifi 0.12.0 src/timer/xtensa.rs: the Priority2 timeslice handler, Software1 on interrupt 29, and yield_task setting it via intset"
    - "kernel/src/arch/xtensa/interrupts.rs: disable() executing rsil 15, used by the Mutex in kernel/src/arch/xtensa/sync.rs"
    - "kernel/src/drivers/wifi.rs: net_task taking NET_SOCKETS.lock() before iface.poll"
    - "Measurement on this bench 2026-12-09 (core-log entry 2): JTAG halt of a frozen board, TOL-004"
  verification: "Confirmed on this board by halting it while frozen during an SSH transfer: pc in critical_section acquire inside esp_wifi::compat::common::lock_mutex, called from the blob's ieee80211_output_do and esp_wifi_internal_tx, from smoltcp Interface::poll at kernel/src/drivers/wifi.rs:685 in net_task, with PS.INTLEVEL reading 5, which masks both the level-2 and level-3 interrupts the switcher needs. The freeze reproduced in 3 of 9 bulk sessions on the image recorded in core-log entry 2. Revised 2026-12-09 (core-log entry 3): with every blob call moved outside NET_SOCKETS through QueuedDevice, 36 of 36 bulk sessions completed byte-exact with no freeze, which confirms the mechanism by removing it."

- record_id: API-004
  kind: EXTERNAL
  topic_id: API
  title: "esp-hal leaves every hardware watchdog disabled at init, and its Rwdt handle needs no LPWR peripheral"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "esp-hal 0.23.1's init() applies Config::default()'s WatchdogConfig, whose WatchdogStatus defaults to Disabled, so it disables SWD (where present), RWDT, TIMG0 and TIMG1 before returning. rtc_cntl::Rwdt is a zero-sized handle whose new() takes no peripheral; its methods write RTC_CNTL registers under the WDT write-protection key 0x50D83AA1. set_timeout(stage, MicrosDurationU64) writes the stage's hold register shifted by one plus the efuse RWDT multiplier, enable() sets wdt_en and wdt_pause_in_slp with wdt_flashboot_mod_en false and stage 0's action, unlisten() restores stage 0 to ResetSystem and clears the interrupt enable, and feed() writes wdtfeed. Stage action ResetSystem is 4, and the ROM reports a reset caused by it as rtc_get_reset_reason 0x10."
  consequence: "Because nothing upstream is armed, this kernel arms the timer itself in kernel/src/drivers/watchdog.rs: stage 0 ResetSystem, 10 s by default, fed every 500 ms by the heartbeat task and at each bounded boot step. ResetReason already decodes the resulting 0x10 as RTC Watchdog Reset, so the recovery is visible on the next boot. pause_in_slp means drivers::power::enter_deep_sleep does not trip it, and since Rwdt::new() takes no LPWR the driver does not contend with the Rtc handle that drivers::power keeps. Retiming is applied together with a feed, because the hold register is compared against a counter that is already running and shortening it without a fresh feed can fire against time already spent."
  sources:
    - "esp-hal 0.23.1 src/lib.rs: init() applying WatchdogConfig, and rtc.rwdt.disable() on the Disabled arm"
    - "esp-hal 0.23.1 src/config.rs: WatchdogStatus with the Disabled variant marked default"
    - "esp-hal 0.23.1 src/rtc_cntl/mod.rs: Rwdt, set_timeout, set_enabled, unlisten, feed and set_write_protection"
    - "esp-hal 0.23.1 src/rtc_cntl/rtc/esp32s3.rs: SocResetReason SysRtcWdt = 0x10 and CpuRtcWdt = 0x0d"
    - "kernel/src/drivers/watchdog.rs: arm, feed, set_timeout and selftest_hang"
  verification: "Confirmed by reading the esp-hal source and by the board surviving its own watchdog. The Disabled default and the zero-sized Rwdt handle were read from the vendored crate at the cited lines. That the armed timer is the RTC one and not a CPU watchdog was established by the reset it produces: a deliberately hung board came back reporting the ROM's 0x10, which decodes as SysRtcWdt, rather than a CPU watchdog reason. Feeding from inside the espfs format loop was added on 2026-12-11 after a blank espfs partition made the board boot-loop, which is API-013 and is evidence that the timer really does reset a board that stops feeding it."

- record_id: API-005
  kind: EXTERNAL
  topic_id: API
  title: "Restoring PS inside a Mutex guard re-enables interrupts while the lock is held"
  status: VERIFIED
  verified_date: 2026-12-09
  statement: "interrupts::disable() is `rsil 15`, which sets PS.INTLEVEL to 15 and returns the previous PS; interrupts::restore() writes a whole PS back with `wsr.ps` and `rsync`. PS.INTLEVEL=N masks every interrupt at level N and below, so a state captured at level 1 re-enables levels 2 and above when written back. A kernel Mutex guard masks at 15 for its whole lifetime and restores the level it captured only in its Drop, which means any call to interrupts::restore() made while a guard is still live re-arms exactly the interrupts that guard was holding off."
  consequence: "kernel/src/scheduler/mod.rs preempt_switch held SCHED and, on its foreign-stack branch, called interrupts::restore(prev) and returned with the guard still in scope; prev captured inside a level-1 handler carries INTLEVEL 1. That window re-enabled esp-wifi's level-2 timer and level-3 Software1 (API-003) with the scheduler lock held, and the frame could then be left without running the guard's Drop, so the mutex owner never cleared. The next SCHED.lock() anywhere reported a re-entry -- the first one observed was sys_read's validate_user on the following syscall. The branch now records the decision in leave_cpu_alone and the single restore and return both happen after the block that owns the guard. The rule this leaves behind: release every guard before restoring interrupt state, and never restore a captured PS from inside a critical section."
  sources:
    - "kernel/src/arch/xtensa/interrupts.rs: disable() executing rsil 15 and restore() writing PS with wsr.ps"
    - "kernel/src/arch/xtensa/sync.rs: Mutex::lock masking through interrupts::disable, and MutexGuard::drop restoring it"
    - "kernel/src/scheduler/mod.rs: preempt_switch, the foreign-stack branch and leave_cpu_alone"
    - "esp-wifi 0.12.0 interrupt levels as cited in API-003"
    - "Measurement on this bench 2026-12-09 (core-log entry 5)"
  verification: "Found by measurement and a halted-chip backtrace rather than by reading: a console `sdbench` read of the card panicked with 'Kernel Mutex deadlock detected' after 5 to 170 passes in every session attempted, and the panic named only the core. Adding #[track_caller] and an owner-site field to Mutex made it name SCHED, the second site at with_sched, and the first at preempt_switch; a step marker narrowed that to the foreign-stack branch. Halting a panicked board with openocd-esp32 and gdb (TOL-004) then showed the whole chain: esp_backtrace::halt, panic_fmt, Mutex::lock, with_sched, current_task_is_user, user_region_end, validate_user, user_slice_mut, sys_read, dispatch, __exception -- a userland read tripping over a lock an interrupt had left held. After the change, 1600 passes across four boots with the boot trigger, and 600 passes from the console on the shipped image, completed with no panic; the armed watchdog still reset the board on demand and reported RTC Watchdog Reset."

- record_id: API-006
  kind: EXTERNAL
  topic_id: API
  title: "A smoltcp SocketHandle is an index, and a stale one panics or aliases another socket"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "SocketHandle is a newtype over a usize slot index. SocketSet::add places a socket in the first slot whose inner is None, and only appends when every slot is occupied, so indices are recycled as sockets are removed. get, get_mut and remove index self.sockets[handle.0] directly and panic with 'handle does not refer to a valid socket' when that slot's inner is None, and downcast panics separately on a type mismatch. None of the three validates that the handle still denotes the socket the caller meant."
  consequence: "A handle retained across the socket's removal is not a stale pointer that merely fails: once the slot is reused it silently denotes a different socket, so acting on it connects, closes or removes the wrong one. kernel/src/drivers/wifi.rs therefore queues a net-task connect as a Weak reference to the requesting SocketInode rather than as a SocketHandle, and upgrades it under the NET_SOCKETS guard before any get_mut; holding the upgraded Arc for the duration is what makes the lookup safe, because the slot is released only by SocketInode::drop, which cannot run while a strong reference is alive. The same rule governs any future deferred socket work: carry an identity that can be proven live, never a bare handle."
  sources:
    - "smoltcp 0.12.0 src/iface/socket_set.rs: SocketHandle, add's first-free-slot scan, and the panics in get, get_mut and remove"
    - "kernel/src/drivers/wifi.rs: NetCmd::Connect carrying Weak<dyn Inode>, and the upgrade before get_mut"
    - "kernel/src/vfs/socket.rs: SocketInode::drop, which calls remove and is the only slot release"
    - "Measurement on this bench 2026-12-10 (core-log entry 8)"
  verification: "Reproduced on hardware before the fix and exercised after it: `curl 93.184.215.14` and `curl 10.10.0.42 8099` each panicked at smoltcp socket_set.rs:116 with 'handle does not refer to a valid socket', because sys_connect enqueues the connect and returns WouldBlock without waiting, the client closes the fd on that negative return, and SocketInode::drop removes the slot before the net task drains the queue. After the fix both commands return to the shell on two separate boots, and ten sequential failed connects left tcp=1 unchanged with no panic, so no slot was leaked by the abandoned commands. The aliasing half of the statement is read from add's slot scan and has not been provoked on hardware, since it requires a new socket to claim the slot between the close and the drain."

- record_id: API-007
  kind: EXTERNAL
  topic_id: API
  title: "smoltcp exposes its route table and address list but not its neighbour cache"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "InterfaceInner publishes ip_addrs() returning the CIDR list, routes() and routes_mut() exposing Routes::update, and Route is a public struct carrying cidr, via_router and the two expiry fields. Its neighbour cache is a private field with no accessor of any kind, at any visibility: the only neighbour queries available are private helpers, so a caller cannot enumerate what the stack has resolved. IpCidr is an alias of Cidr, whose address() and prefix_len() are public, and Ipv4Cidr::address() returns a concrete Ipv4Addr rather than the generic Address."
  consequence: "A real ARP table cannot be mirrored from the stack, so kernel/src/drivers/netinfo.rs learns neighbours by parsing the ARP frames that pass through QueuedDevice instead. That has a property worth relying on: an entry means a host really did announce itself, so an empty table is evidence that nothing was heard -- which is exactly the question asked of /proc/net/arp while a link is suspect. The distinction must be documented wherever the file is read, because the table is an observation of the wire and not the stack's own cache: it can hold a host the stack has since aged out, and it will not show a neighbour the stack resolved from a frame this kernel never observed. Routes and addresses are published straight from the interface, so those two files do mirror the stack."
  sources:
    - "smoltcp 0.12.0 src/iface/interface/mod.rs: ip_addrs, routes, routes_mut public; neighbor_cache private with no accessor"
    - "smoltcp 0.12.0 src/iface/route.rs: Route's public cidr and via_router fields, and Routes::update"
    - "smoltcp 0.12.0 src/wire/ip.rs and src/wire/mod.rs: Cidr aliased as IpCidr, address() and prefix_len() public, Ipv4Cidr::address returning Ipv4Addr"
    - "kernel/src/drivers/netinfo.rs: parse_arp and learn_neighbor, fed from QueuedDevice::ingest"
    - "Measurement on this bench 2026-12-10 (core-log entry 9)"
  verification: "Confirmed on hardware: after the change `/proc/net/arp` held `10.10.0.1` at `e8:9f:80:1c:58:f1`, the same gateway MAC the host reports for that address, and it then learned `10.10.0.42` at `10:98:19:2b:2b:79`, which is the host interface's own MAC derived from its `fe80::1298:19ff:fe2b:2b79` link-local address. Two independent cross-checks rather than the board agreeing with itself. `/proc/net/route` reported `10.10.0.0/24` connected and a default via `10.10.0.1`, matching the address the board holds, where it had previously printed a literal `192.168.1.x` on a network the board is not on."

- record_id: API-008
  kind: EXTERNAL
  topic_id: API
  title: "A syscall handler cannot wait, so blocking reads belong in libc"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "sys_yield only calls set_need_resched and returns 0; the context switch is performed by __exception after the handler returns, when it checks need_resched and calls preempt_switch. Nothing inside a handler yields, and nothing that runs under a handler can, because the switch is deferred past the handler's return. Calling yield_now from inside a handler re-enters dispatch from within dispatch, which is the hazard the reference records as API-001."
  consequence: "A blocking socket read therefore cannot be implemented by looping inside read_at, however convenient that would be: the loop would never yield and would spin with the CPU. The wait has to be built where each attempt is its own syscall and the dispatcher returns between them, which is why userland/libc implements it in read and connect. The kernel's part is only to make the wait finite, by turning SO_RCVTIMEO into a wall-clock deadline kept on the socket inode rather than an elapsed time measured inside one call, which always read zero and could never fire. This split is also why the change cannot alter console or file reads: only fds registered as sockets take the retrying path."
  sources:
    - "kernel/src/syscall/handler.rs: sys_yield setting need_resched and returning 0"
    - "kernel/src/syscall/trap.rs: __exception checking need_resched after dispatch and calling preempt_switch"
    - "kernel/src/scheduler/mod.rs: yield_now invoking the Yield syscall"
    - "kernel/src/vfs/socket.rs: recv_deadline_ms and the deadline arithmetic in read_at"
    - "userland/libc/src/lib.rs: the retry loops in read and connect"
    - "Measurement on this bench 2026-12-10 (core-log entry 10)"
  verification: "Confirmed on hardware. Before the change a four-probe `ping` to 127.0.0.1 finished in 0.32 s, which is the signature of a single attempt per read, and `ping 1.1.1.1` had reported 100 percent loss for the life of the project. After moving the wait into libc and giving the kernel a real deadline, `ping 10.10.0.1` and `ping 1.1.1.1` each returned 4 of 4 replies with zero loss, `nslookup example.com` resolved through 8.8.8.8, and `curl` completed an HTTP round trip against a listener on the host, all on the flashed image."

- record_id: API-009
  kind: EXTERNAL
  topic_id: API
  title: "An unbound smoltcp UDP socket cannot send, and can_send does not say so"
  status: VERIFIED
  verified_date: 2026-12-10
  statement: "udp::Socket::send checks its own endpoint first and returns SendError::Unaddressable while that port is still zero, before it looks at buffer space. can_send, by contrast, only reports whether the transmit buffer is not full, so it answers true for a socket that cannot transmit at all."
  consequence: "A caller that creates a UDP socket and sends without binding gets Unaddressable, and this kernel's write_at treated that as a full or blocked buffer and fell through to WouldBlock, so the failure surfaced as a refused send rather than as an unbound socket. kernel/src/syscall/handler.rs now binds an ephemeral port when the socket is created, which is what makes `nslookup` work; a program is still free to bind its own port first, and the recorded local port is then the one it chose. The general lesson for future socket work is that can_send is not a liveness check on a UDP socket."
  sources:
    - "smoltcp 0.12.0 src/socket/udp.rs: send returning Unaddressable on a zero endpoint port, and can_send checking only the transmit buffer"
    - "kernel/src/syscall/handler.rs: the ephemeral bind in sys_socket and local_port recorded on the inode"
    - "kernel/src/vfs/socket.rs: write_at falling through to WouldBlock when send_slice fails"
    - "Measurement on this bench 2026-12-10 (core-log entry 10)"
  verification: "Revised 2026-12-11 (core-log entry 42): the same hazard was hit again by a new SNTP socket bound to port 0, where every request vanished with `clock_sntp_last: none` and eight attempts recorded, which is what the counter had to be added to see. Binding an explicit port fixed it. Found on hardware while validating the blocking-socket change: `nslookup example.com` printed 'failed to send query packet' even after reads blocked correctly, because the datagram was never transmitted. Reading udp.rs showed the check is on the socket's own endpoint, not on the buffer, which also corrected an earlier guess that can_send was the gate. After binding an ephemeral port at creation the same command resolved example.com through 8.8.8.8 on the flashed image."

- record_id: API-011
  kind: EXTERNAL
  topic_id: API
  title: "A GPIO pad drives only with IO_MUX MCU_SEL=1 and the GPIO-matrix output selector at 256"
  status: VERIFIED
  verified_date: 2026-12-12
  statement: "For a pad to carry the GPIO output latch on the ESP32-S3, its IO_MUX MCU_SEL field must select function 1, the GPIO function, which esp-hal 0.23.1 declares as GPIO_FUNCTION = AlternateFunction::_1, and its GPIO_FUNCn_OUT_SEL_CFG must select signal 256, the simple GPIO output, in a field nine bits wide. The registers are IO_MUX GPIO n at 0x6000_9000 + 4n with MCU_SEL at bits 14:12 and FUN_IE at bit 9, GPIO_FUNCn_OUT_SEL_CFG at 0x6000_4554 + 4n, and the output latches GPIO_OUT_W1TS and W1TC at 0x6000_4008 and 0x6000_400C for pins below 32 and 0x6000_4014 and 0x6000_4018 above."
  consequence: "kernel/src/drivers/gpio.rs writes IO_MUX_MCU_SEL_GPIO 1 and SIG_GPIO_OUT_IDX 256, and writes FUN_DRV and SLP_SEL to match esp-hal's init_output. The wrong values that preceded them were legal field values selecting something else -- OUT_SEL 128 is another peripheral's signal -- which is why every output write appeared to succeed while no pad moved, and why the SSD1351 on the Nano's carrier may never have been at fault. A peripheral output routed through the matrix differs from the GPIO case only in the OUT_SEL index, which is defined per signal and per SoC: the first LEDC low-speed channel is 73 on this part (core-log entry 74). FUN_IE must also be set for a read of an output pad to reflect the pad rather than return 0."
  sources:
    - "esp-hal 0.23.1 src/soc/esp32s3/gpio.rs line 57: pub(crate) const GPIO_FUNCTION: AlternateFunction = AlternateFunction::_1"
    - "esp-hal 0.23.1 src/gpio/mod.rs: init_output and init_input writing mcu_sel, fun_ie, fun_drv and slp_sel together"
    - "kernel/src/drivers/gpio.rs: IO_MUX_MCU_SEL_MASK, IO_MUX_MCU_SEL_GPIO, SIG_GPIO_OUT_IDX and the dump verb"
    - "Measurement on this bench 2026-12-11 (core-log entry 61)"
  verification: "Confirmed on this board by register comparison at core-log entry 61: the gpio dump verb printed mcu_sel=1 fun_ie=1 fun_wpu=0 fun_wpd=0 fun_drv=2 slp_sel=0 out_sel=256 oe=1 for a pin driven by esp-hal's Output and the identical fields for the same pin driven by the kernel, and the panel's CS, DC and RST then worked on the kernel driver. Revised 2026-12-12 (core-log entry 75): this record previously stated the opposite, that a pad drives with MCU_SEL=0 and OUT_SEL=128, from readings taken at entry 36; entry 61 showed that to be the broken configuration and corrected gpio.rs, but this record was not revised then."

- record_id: RNS-001
  kind: EXTERNAL
  topic_id: RNS
  title: "reticulum-rs-core is the only linkable Rust Reticulum crate, and it stops at the wire format"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "Of the Reticulum implementations published to crates.io, only reticulum-rs-core 0.17.0 can be linked into this kernel. Its library target is named rns_core rather than reticulum_rs_core, and it declares `#![cfg_attr(not(feature = \"std\"), no_std)]`, so `default-features = false, features = [\"alloc\"]` builds for bare metal; its default `std` feature is what pulls getrandom and rand_core/std. It contains packet, identity, destination, hash, ratchets and the cryptographic primitives, and nothing else: Transport, Link, Resource, receipt and every interface live in reticulum-rs-transport, whose default `storage` feature depends on rusqlite and whose runtime is tokio. The `reticulum` 0.1.0 crate is std-only (tokio full, tonic, prost, getrandom), and `reticulum-sdk` 2.3.13 is likewise std, with getrandom 0.4, libc, bzip2 and tokio."
  consequence: "The kernel takes the core crate for identity, destination and packet serialisation, and implements transport, the announce table, the path table and the UDP interface itself in kernel/src/drivers/rns. Two consequences follow for any future agent. First, \"wire compatible\" cannot be established by inspection, because the crate ships no transport to compare against: the only accepted evidence is a foreign daemon. Second, the crate's licence is EPL-2.0 OR GPL-2.0-or-later and this project elects the GPL arm, so the combined work is GPL-3.0-or-later through the \"or later\" clause and carries no EPL obligation (see THIRD_PARTY.md)."
  sources:
    - "reticulum-rs-core 0.17.0 Cargo.toml and src/lib.rs: the `rns_core` lib name, the no_std cfg_attr, and the std feature list"
    - "reticulum-rs-transport 0.17.0 Cargo.toml: the rusqlite storage feature and the tokio dependency"
    - "reticulum 0.1.0 and reticulum-sdk 2.3.13 Cargo.toml manifests, read on this bench with cargo info"
    - "kernel/Cargo.toml: the pinned dependency and its comment; kernel/src/drivers/rns/mod.rs"
    - "Measurement on this bench 2026-12-11 (core-log entry 37)"
  verification: "Confirmed by building rather than by reading descriptions. A probe crate depending on reticulum-rs-core with default-features = false and alloc compiled for xtensa-esp32s3-none-elf under this project's build-std configuration, and `cargo tree -i` showed getrandom, libc and atomicwrites absent from the active graph even though they appear in Cargo.lock for other feature sets. The same dependency is in the shipped kernel, which builds and runs on the board."

- record_id: RNS-002
  kind: PROTOCOL
  topic_id: RNS
  title: "A destination hash is derived from a name hash and the identity hash, and is not the identity hash"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "Reticulum derives three hashes that are easy to confuse. The identity hash is SHA-256 of the 64-octet public key (the 32-octet X25519 key followed by the 32-octet Ed25519 key) truncated to 16 octets. The name hash is SHA-256 of the dotted full name, app name then a period then the aspects, truncated to 10 octets. The destination hash is SHA-256 of the name hash followed by the identity hash, truncated to 16 octets. A destination is therefore addressed by a value that depends on both the key pair and the name it was registered under."
  consequence: "kernel/src/drivers/rns reports the two 16-octet values as separate fields, `ident` and `dest`, and never substitutes one for the other. This is not cosmetic: the T-Watch port printed the identity hash under the label `dest`, which made a working announce look like it was never sent and cost that project a full diagnostic cycle before a host-side recomputation showed the announce had been on the wire all along. The practical rule is that a self-report proves nothing: the figure has to be recomputed independently, from the identity hash, before it is trusted. Changing either the app name or the aspects changes the node's address."
  sources:
    - "RNS 1.5.7 (Python reference implementation) installed on this bench: Identity.from_bytes(...).hash and Destination(..., \"espressonode\", \"node\").hexhash"
    - "reticulum-rs-core 0.17.0 src/identity.rs and src/destination_parts/create_address_hash.rs: the identity and destination hash derivations"
    - "kernel/src/drivers/rns/mod.rs: APP_NAME, APP_ASPECTS, and the ident/dest split in render()"
    - "Measurement on this bench 2026-12-11 (core-log entry 37)"
  verification: "Confirmed three ways against one fixed key pair. reticulum-rs-core reported ident 47e7259bcb200efa46cfc0587b63a844 and dest 03877467a9f98f573c69ccb49b76a916. RNS 1.5.7 reported the same identity hash for the same key bytes, and computing SHA-256 of the 64-octet public key truncated to 16 reproduced it; computing SHA-256 of the name hash for espressonode.node followed by that identity hash truncated to 16 reproduced the destination. The same cross-check was then repeated on the board's own generated pair, ident 08eb8e85dfa718aa5aaaa45d0be6577d to dest 9b8c333faf166559285571508c3a1161, and matched. tools/tests/rns_tests.py pins both derivations as host tests."

- record_id: RNS-003
  kind: PROTOCOL
  topic_id: RNS
  title: "A single-destination announce is 167 bytes and its signature covers four fields"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "A Reticulum announce for a single destination is 167 octets on the wire. Two header octets carry the packet type in the low bits of the first, with hops in the second; the announce type is 1 and a freshly built packet has hops 0. Then come the 16-octet destination hash and one context octet, and then a 148-octet payload: the 64-octet public key, the 10-octet name hash, a 10-octet random blob, and a 64-octet Ed25519 signature. The signature is over the destination hash followed by the public key, the name hash and the random blob, in that order. The random blob is 5 random octets followed by a 5-octet big-endian unix timestamp, which is what orders announce freshness between peers."
  consequence: "The timestamp is why the clock is load-bearing rather than incidental: an announce built with an unset clock is formally valid and carries a 1970 timestamp, which a peer discards on freshness grounds. reticulum-rs-core refuses to build one at all in a no_std build until ratchets::set_time_override has been called, and that value is a constant rather than a callback, so it must be reinstalled as time advances. kernel/src/drivers/rns therefore defers its boot announce below 2020-01-01 instead of emitting a plausible-looking packet, and reports the deferral in /proc/net/rns rather than staying silent. The size is also a useful check on its own: 167 matched the packet length the T-Watch port recorded on the wire."
  sources:
    - "RNS 1.5.7 on this bench: the announce payload layout and the signed-field order"
    - "reticulum-rs-core 0.17.0 src/destination_parts/module_core.rs: announce(), including the 5 random plus 5 timestamp layout and the TimeSourceUnavailable error"
    - "kernel/src/drivers/rns/mod.rs: announce_packet, MIN_PLAUSIBLE_EPOCH_SECS and refresh_clock"
    - "Measurement on this bench 2026-12-11 (core-log entry 37)"
  verification: "Confirmed on a captured announce and on the board. The captured packet was 167 octets with flags 1, hops 0, the computed destination in the destination field, a 148-octet payload whose name hash equalled SHA-256 of espressonode.node truncated to 10, and a timestamp field of 1800000000 as injected. Its signature verified with a plain Ed25519 implementation over destination, public key, name hash and random blob, and failed when the destination was altered by one bit, so the field order is established by the check rather than assumed. On the board, /proc/net/rns reported last_announce_size 167 after `rns announce`, with last_announce_secs matching the time sntp had just set. tools/tests/rns_tests.py pins the layout, the timestamp offset and the signature verification."

- record_id: TOL-006
  kind: TOOLCHAIN
  topic_id: TOL
  title: "The nested userland build needs the esp toolchain's cargo first on PATH"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "kernel/build.rs invokes `cargo build --release --bin <name>` with current_dir set to userland/ once per binary in the APPS list. That nested invocation resolves `cargo` through PATH, not through the RUSTC the outer build was given, so whichever cargo is found there decides the toolchain for every userland binary."
  consequence: "When the rustup shim resolves first, the nested build fails while loading the workspace and reports that it cannot read a rust-src manifest for `std` under the pruned esp toolchain. The message reads like a dependency or rust-src problem and is really a PATH ordering one, which cost a build cycle here. The working environment is ~/esp-rust/esp-os/bin ahead of ~/.cargo/bin, RUSTC set to ~/esp-rust/esp-os/bin/rustc, and the xtensa GCC bin directory on PATH as well, because the userland link needs xtensa-esp32s3-elf-gcc. That directory is ~/.rustup/toolchains/esp/xtensa-esp-elf/<version>/xtensa-esp-elf/bin, and the version is whatever espup installed: it was esp-13.2.0_20240530 when this record was written and is esp-16.1.0_20260609 on this bench as of 2026-12-12, the only version present, so the directory must be listed rather than copied from here."
  sources:
    - "kernel/build.rs: the Command::new(\"cargo\") loop over APPS with current_dir(&uland)"
    - "userland/.cargo/config.toml: build-std for the userland workspace"
    - "Measurement on this bench 2026-12-11 (core-log entry 37)"
    - "Listing of ~/.rustup/toolchains/esp/xtensa-esp-elf on this bench 2026-12-12 (core-log entry 76)"
  verification: "Confirmed by the failure and then the cure in the same session: with only RUSTC set, the nested build panicked with the rust-src manifest error, and with ~/esp-rust/esp-os/bin first on PATH the same command completed and produced an image. The GCC requirement surfaced separately as `linker xtensa-esp32s3-elf-gcc not found` and was cleared by adding the Espressif toolchain bin directory. Revised 2026-12-12 (core-log entry 76): the GCC directory named here, esp-13.2.0_20240530, is no longer installed; the build of entry 76 used esp-16.1.0_20260609, so the record now names the path pattern and both versions rather than one version as the requirement."

- record_id: RNS-004
  kind: PROTOCOL
  topic_id: RNS
  title: "A path request goes to a PLAIN destination addressed by its name alone"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "Reticulum registers the path request destination as a PLAIN destination named rnstransport.path.request. PLAIN destinations carry no identity, and their address is therefore the full hash of the 10-octet name hash with nothing appended, truncated to 16 octets; a SINGLE destination instead hashes the name hash together with an identity hash. The packet is a HEADER_1 DATA packet to a PLAIN address, so its flags byte is 0x08. The payload is the destination hash being asked for followed by a 16-octet request tag, and a node with transport enabled inserts its own identity hash between the two, making that payload 48 octets instead of 32."
  consequence: "kernel/src/drivers/rns/transport.rs computes this address at runtime from the name rather than embedding a constant, and logs it at boot, because a wrong address here produces packets that are well formed, broadcast, and answered by nobody -- a failure with no symptom other than silence. The tag also bounds the correct length: a parser that expects only the 16-octet hash will drop a real path request from any transport node."
  sources:
    - "RNS 1.5.7 Transport.py: path_request_destination as a PLAIN destination of rnstransport, path, request, and request_path's payload construction"
    - "RNS 1.5.7 Destination.py: Destination.hash, where a None identity leaves the address as the hash of the name hash alone"
    - "RNS 1.5.7 Packet.py: HEADER_1, DATA and PLAIN constants, and the flags byte layout"
    - "kernel/src/drivers/rns/transport.rs: path_request_dest, request_path and log_addresses"
    - "Measurement on this bench 2026-12-11 (core-log entry 38)"
  verification: "Confirmed by an independent computation and then on the board. Independent derivation of the name hash and the address in Python gave 6b9f66014d9853faab220fba47d02761, and the board's boot log printed the same value from its own code. tools/tests/rns_tests.py pins the derivation, the flags byte, the payload length for a client and for a transport node, and that a PLAIN address differs from a SINGLE address built from the same name."

- record_id: API-012
  kind: EXTERNAL
  topic_id: API
  title: "This kernel's Mutex is not reentrant, so a double lock is a reboot"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "kernel/src/arch/xtensa/sync.rs implements a Mutex that tracks its owner and panics with 'Kernel Mutex deadlock detected' when the same core locks it again while a guard is alive. Because the RTC watchdog is armed at stage 0 with a reset-system action (API-004), that panic does not merely stop the offending task: it reboots the board, and every counter and every in-memory table is lost with it."
  consequence: "Writing `STATE.lock().field = STATE.lock().field.saturating_add(1)` compiles cleanly and is a reset at run time, because the left-hand guard is still alive when the right-hand lock is taken. Four such expressions in the new Reticulum transport made every packet reception reboot the node, which presented as a receive path that never received anything: the counters that would have shown arrivals were wiped by the reboot that the arrival caused. The rule is to take one guard into a binding and use it, never to name the same lock twice in one expression. When a counter seems never to increment, check whether the event it counts is what kills the board before concluding the event never happened."
  sources:
    - "kernel/src/arch/xtensa/sync.rs: the owner check and the panic in Mutex::lock"
    - "kernel/src/drivers/rns/transport.rs: the corrected lock sites, and the note at the top of the module"
    - "Measurement on this bench 2026-12-11 (core-log entry 38)"
  verification: "Found by measurement, not by reading: with the double locks in place the board reported rx_datagrams 0 and announces_rx 0 after twenty-eight datagrams had provably been sent to its address, and the serial device re-enumerated as /dev/ttyACM1 rather than /dev/ttyACM0, which is the signature of a reset rather than of a quiet network. After taking one guard per update, the same traffic produced rx_datagrams 28, announces_rx 14, announces_bad 0 and a learned path, with no reset."

- record_id: RNS-005
  kind: PROTOCOL
  topic_id: RNS
  title: "A link handshake computes the link id before the keys, and the proof signs four fields"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "An initiator opens a link with a LINKREQUEST packet to the destination, whose payload is its ephemeral X25519 public key (32), its ephemeral Ed25519 public key (32) and three signalling octets. The signalling value packs the link MTU in 21 bits with the three-bit mode shifted above it, written big-endian without the leading octet, so MTU 500 in AES-256-CBC mode is 0x2001f4. The link id is SHA-256 of the packet's hashable part -- the flags byte with the header type cleared, then the hops onward -- with the signalling octets stripped, truncated to 16. Both sides then derive a 64-octet key with HKDF-SHA256 over the X25519 shared secret, salted with the link id and with no info. The responder proves the destination identity with an Ed25519 signature over link id, its own ephemeral public key, its signing public key and the signalling octets, and returns signature, its ephemeral public key and the signalling octets in a PROOF packet with context LRPROOF. That proof packet addresses the link id, not the destination hash, with destination type SINGLE."
  consequence: "kernel/src/drivers/rns/link.rs computes the link id and the key the same way, and its proof is addressed to the link id. Two mistakes this makes possible are worth naming. Addressing the proof to the destination hash produces a packet the initiator never matches, and the failure looks like a dropped packet rather than a wrong field. Using the destination's X25519 key instead of a fresh ephemeral one breaks forward secrecy and also changes the derived key on one side only, so the proof verifies and every later packet fails to decrypt -- a failure that appears a step later than the mistake. The signalling octets must be stripped before hashing or the two sides compute different link ids, which is the same silent mismatch."
  sources:
    - "RNS 1.5.7 Link.py: __init__ request_data, link_id_from_lr_packet, handshake, prove, signalling_bytes and mode_from_lp_packet"
    - "RNS 1.5.7 Packet.py: get_hashable_part, and the LRPROOF branch of pack that writes the link id into the destination field"
    - "RNS 1.5.7 Cryptography/HKDF.py: hkdf taking the salt as the HMAC key over the shared secret"
    - "kernel/src/drivers/rns/link.rs: handle_request, link_id_for, signalling_bytes and token_decrypt"
    - "Measurement on this bench 2026-12-11 (core-log entry 39)"
  verification: "Confirmed by interoperability on hardware. An RNS 1.5.7 initiator on the host established a link to the board's destination and reported status ACTIVE with an RTT of 0.28 s and MTU 500, which cannot happen unless the proof signature verified over the fields as stated. The board's own counters agree: link_requests_rx 3, link_requests_bad 0, link_proofs_tx 3 and link_decrypt_fail 0, with a live row reading `mtu 500`. The host held the link for over 45 seconds and it stayed ACTIVE, then closed and the board's links_live returned to 0. tools/tests/rns_tests.py pins the signalling encoding at two MTUs and the link-id derivation against a fixed packet, including that the signalling octets are excluded and that clearing the header-type bits does not change the id."

- record_id: RNS-006
  kind: PROTOCOL
  topic_id: RNS
  title: "A link packet is AES-256-CBC with PKCS7 and an HMAC-SHA256 tag"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "Once a link is established, each packet is carried in a Token: a 16-octet random IV, the plaintext encrypted with AES-256-CBC under PKCS7 padding, and an HMAC-SHA256 over the IV and ciphertext appended as a 32-octet tag. The 64-octet derived key is split so the first 32 octets key the HMAC and the second 32 key AES. The construction is Fernet with the version and timestamp fields removed, which Reticulum strips to save overhead and to avoid leaking initiator metadata. The tag must be verified before decrypting, and PKCS7 always appends a full block, so a block-aligned or empty payload still produces ciphertext."
  consequence: "kernel/src/drivers/rns/link.rs implements this in token_encrypt and token_decrypt, and it is a different cipher family from the SSH layer above it: SSH here negotiates chacha20-poly1305 or AES-GCM, both AEAD with an implicit tag, while a Reticulum link is CBC plus a separate HMAC. The order matters in one direction only -- verify the tag first, then decrypt -- and doing it the other way exposes a padding oracle. Four contexts travel unencrypted and must not be passed to the token: keepalive, LRPROOF, resource proof and cache request. A keepalive in particular carries no payload, so treating it as a token would fail the tag check and, if that failure were counted as a link error, would tear down a healthy link on its own timer."
  sources:
    - "RNS 1.5.7 Cryptography/Token.py: encrypt and decrypt, the 32/32 key split, and the Fernet derivation with version and timestamp removed"
    - "RNS 1.5.7 Packet.py: the pack branches that leave KEEPALIVE, LRPROOF, resource proof and cache request unencrypted"
    - "RNS 1.5.7 Link.py: encrypt and decrypt delegating to Token over the derived key"
    - "kernel/src/drivers/rns/link.rs: token_encrypt, token_decrypt, and the keepalive and link-close branches in handle_link_packet"
    - "Measurement on this bench 2026-12-11 (core-log entry 39)"
  verification: "Confirmed in the decrypt direction on hardware and in the encrypt direction against the reference. The board decrypted the initiator's LRRTT packet after every link, nine octets of msgpack float64 for the reported RTT, with link_decrypt_fail reading 0 across three links, which requires the HMAC to verify and the CBC padding to unpad correctly. The encrypt direction was checked against Python's own cryptography primitives in tools/tests/rns_tests.py, which builds a token with the documented layout, verifies the tag, decrypts it and recovers the plaintext, and asserts that a flipped tag byte fails. What this does not establish: the board has not yet sent an encrypted packet, because nothing on its side speaks application data over a link until the LXMF cycle; every packet it emits on a link so far is a proof or a keepalive, both unencrypted."

- record_id: RNS-007
  kind: PROTOCOL
  topic_id: RNS
  title: "An LXMF message is four fields, and its signature covers its own hash"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "An LXMF message is the destination hash (16), the source hash (16), an Ed25519 signature (64) and a msgpack payload. The payload is a four-element array: timestamp, title, content and fields. Title and content are byte strings rather than text, and fields is a map. Both hashes are destination addresses -- the `lxmf.delivery` address of each end -- not identity hashes, which matters because a reply has to be addressed to the source address while the encryption salt comes from the source identity, and only the public key connects the two. The signature covers destination, source and payload, and then the sha256 of those three concatenated: `signed = dest + source + payload + sha256(dest + source + payload)`. An opportunistic delivery prepends the destination hash to the packet plaintext, since the packet's own destination field already carries it."
  consequence: "kernel/src/drivers/rns/lxmf.rs implements this in Message::unpack and build_opportunistic. Three consequences were paid for on hardware. The hashes are addresses, so a reply addresses msg.source directly and derives the sender's identity hash from its announced public key rather than from the message. The signature covers its own hash, so a validator that signs only the prefix fails on every message. And the public key a reply needs comes only from an announce, so a peer that messages without ever announcing can be read but not answered, which is why the node records `no public key for sender; reply skipped` rather than failing silently."
  sources:
    - "LXMF 1.2.1 LXMessage.py: pack, unpack_from_bytes and the signed_part construction"
    - "LXMF 1.2.1 LXMRouter.py: delivery_packet, which prepends the destination hash for opportunistic delivery"
    - "kernel/src/drivers/rns/lxmf.rs: Message::unpack, handle_link_message, build_opportunistic"
    - "Measurement on this bench 2026-12-11 (core-log entry 40)"
  verification: "Confirmed by interoperability on hardware against LXMF 1.2.1 and RNS 1.5.7. A message sent DIRECT over a link reached the board, was parsed with its content intact, and the board's reply arrived in the client's delivery callback reading `espressonode received: hello from the bench (re: test)`. The signature path is exercised by the same exchange: the reply the client accepted is signed by the board and validated by LXMF's own unpack, and an inbound message is only reported `verified=true` when its signature checks against the sender's announced key, which was observed once announces were flowing. Duplicate suppression was added after the first run produced four identical replies for one message: `lxmf_messages_rx` now reads 1 with `lxmf_duplicates` 3 and `lxmf_replies_tx` 1 for the same traffic."

- record_id: RNS-008
  kind: PROTOCOL
  topic_id: RNS
  title: "An announce payload is 148, 180 or 189 octets, and the signature covers all of it"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "A single-destination announce payload is the public key (64), the name hash (10) and a random blob (10), then optionally a ratchet (32), then the signature (64), then optionally application data of any length. That gives 148 octets with neither option, 180 with a ratchet, and 189 with a ratchet plus nine octets of app data, which is the shape an LXMF router sends because it enables ratchets and carries a display name. The signature covers the destination hash, the public key, the name hash, the random blob, the ratchet if present, and the application data if present. A packet carries a context flag when a ratchet is present."
  consequence: "kernel/src/drivers/rns/transport.rs derives both the signature offset and the signed material from the payload length rather than assuming the simple shape. Assuming 148 rejected every announce from an LXMF router with 'announce signature invalid', and omitting the application data from the signed material rejected them again after the ratchet was handled -- two separate failures with the same symptom, which is why both are recorded here rather than as one. The ratchet is also the shape a peer's announce takes when it will encrypt to us using a ratchet, though decryption falls back to the plain identity key when ratchet decryption fails, so a reply encrypted to the public key still arrives."
  sources:
    - "RNS 1.5.7 Destination.py: announce(), the signed_data and announce_data construction, and the context flag set when a ratchet is present"
    - "Measurement on this bench 2026-12-11: a captured lxmf.delivery announce, 208 octets on the wire with a 189-octet payload, signature at offset 116"
    - "kernel/src/drivers/rns/transport.rs: ANN_PUBKEY, ANN_NAME_HASH, ANN_RANDOM, ANN_SIG, ANN_RATCHET_LEN and validate_announce"
    - "Measurement on this bench 2026-12-11 (core-log entry 40)"
  verification: "Confirmed by capturing a real announce and verifying it three ways before changing any code. The capture was 208 octets with flags 0x21, a 189-octet payload, its name hash and public key reproducing the destination it was addressed to, and its signature verifying with a plain Ed25519 implementation only over destination, public key, name hash, random blob, ratchet and app data -- and failing over every layout that omitted the ratchet or the app data. After the fix the board reported announces_rx 9 with announces_bad 0. tools/tests/rns_tests.py pins the four payload shapes and their signature offsets, including the observed capture."

- record_id: RNS-009
  kind: EXTERNAL
  topic_id: RNS
  title: "No MessagePack crate links into this kernel, so the codec is local"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "Every MessagePack crate reachable from crates.io fails to build for this target for one of two reasons. `rmp` depends on `num-traits` without disabling its default `std` feature, and because Cargo unifies features across the graph a dependent cannot turn it off: the build fails inside num-traits on a literal `extern crate std`. `rmp-serde` and `lxmf-wire` additionally pull `serde_json`. Naming `num-traits` with `default-features = false` in the dependent manifest does not help, because unification takes the union and `rmp` asks for `std`."
  consequence: "kernel/src/drivers/rns/msgpack.rs implements the subset LXMF needs -- arrays, maps, strings, binary, integers, floats and nil -- in about four hundred lines. The decoder is bounded by a nesting depth and rejects a declared length larger than the bytes remaining, so a corrupt or hostile buffer cannot recurse or allocate its way into a fault. The general lesson repeats one already recorded for the SSH layer: an ecosystem crate being plausible is not the same as it linking here, and the way to find out is to build it for the target rather than to read its feature list."
  sources:
    - "cargo info rmp 0.8.15 and num-traits 0.2.19: the default `std` feature and its `std = []` definition"
    - "A probe crate depending on rmp and rmpv with default-features = false, built for xtensa-esp32s3-none-elf, failing in num-traits src/lib.rs line 23 on `extern crate std`"
    - "kernel/src/drivers/rns/msgpack.rs: Value, Encoder, Decoder and the depth and length bounds"
    - "Measurement on this bench 2026-12-11 (core-log entry 40)"
  verification: "Confirmed by building rather than by inspection: the probe failed with E0463 `can't find crate for std` pointing at num-traits, both before and after naming num-traits with default-features = false in the dependent manifest. The replacement codec is checked against RNS's own umsgpack in tools/tests/rns_tests.py, which pins the exact encoding of an LXMF payload and round-trips six shapes including an empty map, a 200-octet body and an integer-keyed field."

- record_id: RNS-010
  kind: PROTOCOL
  topic_id: RNS
  title: "An LXMF delivery announce carries display name, stamp cost and functionality"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "An LXMF delivery destination announces with application data that is a three-element msgpack array: the display name as a bin, the stamp cost the peer must pay or nil, and a list of supported functionality flags in which SF_COMPRESSION is 0x00 and is the only flag LXMF 1.2.1 defines. A client renders element 0 as the contact name, and reads element 1 through `stamp_cost_from_app_data`, which returns None for an absent, empty or unparseable blob rather than raising. The blob is part of the signed announce, so the name binds to the identity key."
  consequence: "kernel/src/drivers/rns/lxmf.rs encodes this in DISPLAY_NAME and both announce paths, and it matters twice over. Without any app data a node is still discoverable, because the announce handler swallows a parse failure and returns no stamp cost -- but it is discoverable with no name, so a client shows a hex address and an operator has nothing to recognise. With the blob present the name travels, signed, in the same packet that publishes the address. The nil stamp cost is deliberate: advertising a cost this node cannot enforce would have peers compute stamps for nothing."
  sources:
    - "LXMF 1.2.1 LXMRouter.py: get_announce_app_data, which packs [display_name, stamp_cost, supported_functionality]"
    - "LXMF 1.2.1 LXMF.py: SF_COMPRESSION and stamp_cost_from_app_data, including its tolerance of an empty blob"
    - "LXMF 1.2.1 Handlers.py: LXMFDeliveryAnnounceHandler, whose aspect filter is lxmf.delivery"
    - "kernel/src/drivers/rns/lxmf.rs: DISPLAY_NAME, announce and pump"
    - "Measurement on this bench 2026-12-11 (core-log entry 41)"
  verification: "Confirmed by capture and by the reference parser. The board's announce app data captured on the wire was 93c40c457370726573736f4e6f6465c09100, which RNS's umsgpack decodes to [b'EspressoNode', None, [0]] and LXMF.stamp_cost_from_app_data answers None for. A test client that registers LXMF''s own LXMFDeliveryAnnounceHandler -- the class Sideband uses, filtered on lxmf.delivery -- received the announce and reported that exact blob, which is the same code path a graphical client runs. The board reaches the delivery destination in RNS storage afterwards, recalled by its address with identity hash 08eb8e85dfa718aa5aaaa45d0be6577d. tools/tests/rns_tests.py pins the encoding octet by octet, including that the name is a bin rather than a str and that the stamp cost is nil."

- record_id: RNS-011
  kind: PROTOCOL
  topic_id: RNS
  title: "Link-addressed packets use destination type LINK, and a proof sent as SINGLE is dropped"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "The destination type lives in bits 2 and 3 of the flags octet: 0x00 SINGLE, 0x01 GROUP, 0x02 PLAIN, 0x03 LINK. RNS's own get_packed_flags writes LINK for any packet whose destination is a link, and its inbound proof handler attaches a proof to the originating link only inside a branch guarded by `if packet.destination_type == RNS.Destination.LINK`. A delivery proof addressed to a link id but stamped SINGLE therefore parses, carries the right link id and verifies, and is discarded for want of that branch."
  consequence: "kernel/src/drivers/rns/link.rs stamps DEST_LINK on every link-addressed packet: the delivery proof, the link-request proof and the keepalive. The omission produced exactly the symptom the operator reported: a client showing a message as sent but not delivered, with the board's own counters proving the message had arrived and a reply had gone out. The general rule is that a link id in the destination field implies destination type LINK, and that a field RNS branches on cannot be treated as cosmetic."
  sources:
    - "RNS 1.5.7 Packet.py: get_packed_flags, which ORs RNS.Destination.LINK into bits 2 and 3 for a link destination"
    - "RNS 1.5.7 Transport.py: the PROOF branch, where `if packet.destination_type == RNS.Destination.LINK` is what attaches the proof to active_links_map"
    - "kernel/src/drivers/rns/link.rs: DEST_LINK, delivery_proof, send_keepalive and handle_request"
    - "Measurement on this bench 2026-12-11 (core-log entry 42)"
  verification: "Confirmed by the operator against Sideband: before the change a message reached the board and was answered while the client stayed at 50 percent sent-but-not-delivered, and after it the message completed. The diagnosis was by reading RNS's dispatch against the board's counters, because Sideband held port 4242 and a scripted client could not reproduce the fault; the operator's test is the acceptance evidence, and it is recorded as such."

- record_id: RNS-012
  kind: PROTOCOL
  topic_id: RNS
  title: "A reply needs the sender's announced public key, which a link-only peer never publishes"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "An LXMF message names its source by destination address, not by identity, and encrypting a reply to that peer requires its 64-octet identity public key. A Reticulum announce is the only message that carries one. A peer that opens a link to this node and sends a message without ever announcing therefore produces a message this node can read and verify but cannot encrypt an answer to, because there is no key on file."
  consequence: "kernel/src/drivers/rns/lxmf.rs answers only when a key was heard, and otherwise records `no public key for sender; reply skipped` rather than failing silently or sending to a wrong address. That is honest but incomplete for a graphical client, which may connect and send in one gesture without announcing first. The available return path is the link the peer opened: a reply could travel back over that link, where the link's own derived key does the encryption and no identity key is needed. That is the next change rather than a defect in what is here."
  sources:
    - "LXMF 1.2.1 LXMessage.py: the message source is a destination address"
    - "RNS 1.5.7 Identity.py: decrypt and encrypt, both keyed on the identity rather than the destination"
    - "kernel/src/drivers/rns/lxmf.rs: finish_message's peer_pubkey lookup and the skip path"
    - "Measurement on this bench 2026-12-11 (core-log entry 42)"
  verification: "Observed on hardware: after a Sideband session in which the operator confirmed delivery, /proc/net/rns read lxmf_messages_rx 2 with lxmf_last_content `test send` and lxmf_replies_tx 0, and the reason was recorded as `no public key for sender; reply skipped`. Delivery itself is not in question -- the operator saw the message complete -- so this is the reply path only, and it is recorded as a known limitation with the link-based fix named rather than left to be rediscovered."

- record_id: RNS-013
  kind: BOARD
  topic_id: BRD
  title: "Wall time comes from SNTP, or from the PCF85063A when there is no network; the GNSS is still undriven"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The kernel's wall clock is the boot-time counter plus an offset that starts at zero, which reads 1970 until a source sets it. Four sources are ranked (core-log entry 66): GPS fix, SNTP, the receiver's battery-backed clock with no fix, and the PCF85063A real-time clock at I2C 0x51 as the lowest. Of these only two can speak today. SNTP over Wi-Fi is the accurate one, and it needs DHCP and an address rather than a name because this kernel has no resolver in the net path. The PCF85063A holds UTC in BCD, is read at boot by `drivers::pcf85063a::seed_clock` and written back once a minute once something better has set the clock; it is what makes a watch on a table know the date. The GNSS is still undriven: it is a u-blox receiver on UART1 (TX 43, RX 44), while `drivers::gps` reads a receiver over I2C at 0x10, where the Waveshare board had one and this watch has nothing, so the heartbeat's GNSS time offer is commented out in `main.rs` and both GPS ranks are unreachable. A Reticulum announce embeds a unix timestamp, and this project refuses to publish one it knows to be wrong."
  consequence: "Until Wi-Fi is up and SNTP has answered, the node is silent on Reticulum: /proc/net/rns shows `announces_built: 0` and `last_error: clock unset`, which looks like a network fault and is not one. FAT timestamps before that point also read 1970. Driving the PCF85063A would give time at boot with no network, and a UART GNSS driver would restore the GpsRtc and GpsFix rungs of the ladder (TOL-007); the I2C GNSS call must not be restored as it is, because on this watch it wedged the heartbeat task."
  sources:
    - "kernel/src/arch/xtensa/timer.rs: SYSTEM_TIME_OFFSET_US and uptime_ms"
    - "kernel/src/syscall/handler.rs: sys_settimeofday, which stores the offset"
    - "kernel/src/drivers/ntp.rs: the SNTP client, its schedule and its counters"
    - "kernel/src/drivers/gps.rs: RMC parsing and the receiver's time, over I2C at 0x10"
    - "kernel/src/drivers/clock.rs: Source, submit and the ranking"
    - "kernel/src/main.rs: the heartbeat loop, where crate::drivers::gps::submit_time() is commented out with the reason"
    - "BRD-001: the PCF85063A at 0x51 and the GNSS on UART1 at 43/44"
    - "Measurement on the previous board 2026-12-11 (core-log entries 42, 47 and 48, since archived); on this watch core-log entries 21, 24 and 57"
  verification: "Confirmed on hardware in both directions. After a reboot with no clock, /proc/net/rns read `announces_built: 0`, `last_error: clock unset`; the same board after a time source landed announced unattended. Revised 2026-12-11 (core-log entry 42): the SNTP client set the clock itself and reported `[ntp] clock set to 1797016130 (unix)` and `clock_sntp: synced` on its first attempt. Revised 2026-12-11 (core-log entry 47): the model became a ranked ladder. Revised 2026-12-11 (core-log entry 48): with the antenna connected the receiver reaches a fix and outranks SNTP, confirmed as `clock_source: gps_fix`, `clock_rank: 3` and `gnss_fix: yes`, with the board one second from the host clock. Revised 2026-12-13 (core-log entry 58): rewritten for the T-Watch Ultra; the record previously described the Waveshare board, which had no discrete RTC and a GNSS receiver at I2C 0x10 whose battery-backed clock set the time at boot. On this watch the I2C call to 0x10 wedged the heartbeat task until it was removed (core-log entry 21), a bus scan found no device at 0x10 (core-log entry 24), and the clock was set from SNTP at 7.6 s of uptime once Wi-Fi had associated, logged as `[clock] stepped ... forward from ntp` (core-log entry 57). Revised 2026-12-14 (core-log entries 66 and 69): the no-network case is now measured rather than asserted. The PCF85063A at 0x51 is driven by `drivers::pcf85063a`, which seeds the clock at boot and writes it back once a minute, and the MIA-M10Q on UART1 is driven by `drivers::gnss`, which needed BLDO1 raised from 1.8 V to 3.3 V before it would speak. With the Wi-Fi credentials erased from NVS the watch booted, the RTC seeded the clock at 2783 ms, and by 12 s `clock_source` read `gps_fix` at rank 4 with four satellites, holding for three minutes while `date -u` tracked real UTC and `clock_sntp_attempts` stayed at 0. So this node now has wall time with no network at all, which was not true when the record was written."

- record_id: RNS-014
  kind: PROTOCOL
  topic_id: RNS
  title: "An LXMF client asks for telemetry in FIELD_COMMANDS and reads it from FIELD_TELEMETRY"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "Commands travel in LXMF field 0x09 as a list of single-key dicts, one command each, keyed by Sideband's command ids: TELEMETRY_REQUEST 0x01, PING 0x02, ECHO 0x03, and SIGNAL_REPORT 0x04. The answer goes back in field 0x02 as a telemetry map keyed by sensor ids: TIME 0x01, LOCATION 0x02, PRESSURE 0x03, TEMPERATURE 0x07, HUMIDITY 0x08, MAGNETIC_FIELD 0x09, INFORMATION 0x0F, RAM 0x14, NVM 0x15 and RNS_TRANSPORT 0x19. The LOCATION 0x02 value is a seven-element positional array: latitude and longitude scaled by 1e6, then altitude, speed and course scaled by 1e2, as 4-byte big-endian signed integers; accuracy scaled by 1e2 as a 2-byte big-endian unsigned integer; and a UTC timestamp integer. A reply that carries telemetry leaves the message content empty, because a client renders a message with body text as a chat message rather than as telemetry. The field value must itself be msgpack-encoded bytes wrapping the map; a bare map is parsed by the outer decoder into a dict and rejected with 'packed data must be type bytes'."
  consequence: "kernel/src/drivers/rns/lxmf.rs parses the command list and answers ping, echo and a telemetry request, and it also answers free text, because a chat client's message arrives in the content with no command field at all and a node that only understood commands would look offline to whoever typed at it. The sensor ids are Sideband's, not this project's, so they are constants with the registry id beside each one rather than bare numbers; changing any of them silently breaks the panel without breaking delivery. LOCATION is encoded as TinyNode's telemetry_pack does and is omitted unless the receiver holds a valid fix; speed comes from RMC knots converted to metres per second, and accuracy is HDOP times a 5 m single-frequency ranging error, labelled derived because the receiver measures HDOP and not metres."
  sources:
    - "TinyNode .ai/core-reference.md LXMF-007, LXMF-008, LXMF-009, LXMF-010 and the vendored microLXMF"
    - "TinyNode ports/nanoesp32/main/node.cpp: parse_commands, telemetry_pack and lxmf_send_telemetry"
    - "kernel/src/drivers/rns/lxmf.rs: FIELD_COMMANDS, FIELD_TELEMETRY, CMD_*, SID_*, parse_commands, telemetry_map and telemetry_field"
    - "Measurement on this bench 2026-12-11 (core-log entry 43)"
  verification: "The field registry and the command ids are taken from TinyNode's own records and code rather than guessed, and this project's telemetry map is built with the same sensor ids. What is confirmed on this bench so far is the map's construction and content: /proc/net/rns reports the sensor readings that feed it, and tools/tests/rns_tests.py pins the bin-wrapped encoding, the field id, and the fact that a bare map would lose its header. The round trip through a graphical client's telemetry panel is not yet exercised, so the panel rendering is unproven here even though the wire format matches. Revised 2026-12-14 (core-log entry 72): LOCATION is now encoded in Sideband's seven-element big-endian layout from TinyNode's telemetry_pack and fed from the UART1 receiver; a telemetry request on the watch returned a 251-byte reply carrying sensor ids 1, 2, 15 and 20, and umsgpack decoded LOCATION as seven entries -- lat 33.293867, lon -111.880972, alt 371.0 m, speed 0.03 m/s, course 0.00 deg, accuracy 2.80 m and timestamp 1797260153. Revised 2026-12-14 (core-log entry 73): the graphical round trip is confirmed by the operator -- Sideband rendered telemetry from the watch, including the GPS-derived LOCATION, once Sideband's identity was added to the watch's allow list."

- record_id: RNS-015
  kind: PROTOCOL
  topic_id: RNS
  title: "A reply may travel back over the link the peer opened, needing no identity key"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "An LXMF message names its source by destination address, and encrypting an opportunistic reply to that address requires the peer's 64-octet identity public key, which only an announce carries. A peer that opens a link and sends without announcing publishes no key. The link itself is the alternative: it already holds a 64-octet derived key agreed during the handshake, so a reply encrypted with that key needs no identity lookup and no path table entry."
  consequence: "kernel/src/drivers/rns/lxmf.rs chooses its return path explicitly rather than assuming one is available: a message that arrived over a link is answered on that link, and only a message that arrived as an opportunistic packet falls back to the sender's announced key. That closes the case a graphical client hits when it connects and sends in one gesture, which previously produced 'no public key for sender; reply skipped' while the message itself arrived and was read."
  sources:
    - "RNS 1.5.7 Link.py: the derived key from X25519 and HKDF, and encrypt/decrypt delegating to Token"
    - "kernel/src/drivers/rns/link.rs: send_encrypted and is_active"
    - "kernel/src/drivers/rns/lxmf.rs: enum Return, build_reply and handle_link_message"
    - "Measurement on this bench 2026-12-11 (core-log entry 43)"
  verification: "Confirmed by inspection of the two paths against the reference and by the failure that motivated it: before this change the board recorded `no public key for sender; reply skipped` with lxmf_messages_rx counting the arrival, which is the exact case the link path exists for. The link path itself is exercised at the transport level -- a link establishes and carries encrypted payloads in both directions -- but a full round trip of a reply over a link to a graphical client is not yet observed, so what is established here is the design and the reason, not a completed conversation. Revised 2026-12-11 (core-log entry 44): the link path now carries a reply end to end -- an LXMF client received `pong (re: probe)` over the link it had opened -- but only once the reply waits for the peer's LINKIDENTIFY, because a client wires its reply callback after the delivery proof rather than when it opens the link (RNS-016). A reply sent immediately decrypted correctly and was discarded."

- record_id: RNS-016
  kind: PROTOCOL
  topic_id: RNS
  title: "A reply must wait for the peer's LINKIDENTIFY, which follows the delivery proof"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "Opening a link does not make a client ready to receive on it. An LXMF router that sends a DIRECT message wires its reply handling in a backchannel step that runs from its outbound-concluded handler, which fires when the delivery proof arrives, and that step calls identify() on the link before registering the packet callback. The identify travels as a LINKIDENTIFY packet with context 0xFB. A reply that arrives before that identify is decrypted successfully and then dropped, because the link's packet callback is still unset."
  consequence: "kernel/src/drivers/rns/lxmf.rs holds a reply until its link has seen an incoming 0xFB, falling back to a timer so a peer that answers a proof without identifying is still served. Sending immediately is what this node did first, and the failure is invisible from the sender side: the reply is built, encrypted, transmitted, decrypted by the peer and discarded, with lxmf_replies_tx counting it and nothing logged anywhere. On a slow link such as LoRa the natural airtime hides the race; on a local UDP interface the reply can beat the peer's own setup by milliseconds. The general lesson is that a delivery proof means the message was accepted, not that the sender's link is ready to be answered on."
  sources:
    - "LXMF 1.2.1 LXMRouter.py: outbound_concluded's backchannel block, which calls direct_link.identify() and then delivery_link_established()"
    - "LXMF 1.2.1 LXMRouter.py: delivery_link_established, which is what sets the link's packet callback"
    - "RNS 1.5.7 Packet.py: LINKIDENTIFY = 0xFB"
    - "kernel/src/drivers/rns/link.rs: CONTEXT_LINKIDENTIFY and its branch"
    - "kernel/src/drivers/rns/lxmf.rs: peer_identified, queue_delayed and take_due_delayed"
    - "Measurement on this bench 2026-12-11 (core-log entry 44)"
  verification: "Found by instrumenting the client rather than the board. A probe that hooks Link.__receive showed the reply arriving with decrypt ok=True, its plaintext beginning 30 46 20 c9 -- a four-element array header and a float64 timestamp -- while has_cb=False, and Link.set_packet_callback printed after it. With replies gated on the 0xFB the same probe parsed the reply as pong (re: probe), and a telemetry request returned a map carrying TIME, INFORMATION, RAM, PRESSURE, TEMPERATURE and MAGNETIC_FIELD with readings matching what the board reports in /proc/net/rns."

- record_id: RNS-017
  kind: PROTOCOL
  topic_id: RNS
  title: "The source field is the sender's delivery address, not its identity hash"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "An LXMF message carries a destination address and a source address, both 16 octets, and both hold an `lxmf.delivery` destination address. A node's delivery address is derived from its identity hash but is a different value: SHA-256 of the name hash of lxmf.delivery followed by the identity hash, truncated to 16. Encryption to that node is still salted with its identity hash, because encryption targets the identity rather than the address."
  consequence: "kernel/src/drivers/rns/lxmf.rs fills the source field with address(), the node's own delivery address, and refuses to build a message before that address exists. The two values look interchangeable -- same length, same key pair, one derived from the other -- and they are not. With the identity hash in the source field the reply was delivered, decrypted and parsed, and the client could not attribute it to a sender it knew: in the operator's words it arrived from a different address than the one the message had been sent to. The signature still verified, because the same key signed it, which is why nothing raised an error anywhere."
  sources:
    - "LXMF 1.2.1 LXMessage.py: pack, where source_hash comes from the source Destination rather than from its identity"
    - "RNS 1.5.7 Destination.py: Destination.hash, the name-hash-plus-identity derivation"
    - "kernel/src/drivers/rns/lxmf.rs: address(), and the source field in pack_message"
    - "Measurement on this bench 2026-12-11 (core-log entry 45)"
  verification: "Found by the operator reading the source address in the client, and confirmed on the wire afterwards. A probe that sends ping and inspects the reply reports content pong (re: probe), source_hash cf9410107ffdb40cfd2531f168025440 against the expected value, and signature_validated True; before the fix the same probe parsed the same reply with 08eb8e85 in that field. tools/tests/rns_tests.py pins that the delivery address differs from the identity hash and that this board's pair derives one from the other, so a future change that collapses them fails a test rather than a conversation."

- record_id: RNS-018
  kind: PROTOCOL
  topic_id: RNS
  title: "Authentication is not authorisation, and the node fails closed"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "A Reticulum message carries an Ed25519 signature over its contents, which proves the sender holds a private key and nothing else. Any party can generate a keypair, announce a destination and send, so a verified signature is evidence of identity rather than of welcome. Authorisation is therefore a decision the receiving node makes, and it cannot be derived from the protocol. kernel/src/drivers/rns/allow.rs holds that decision in one place with three states: closed when nothing is stored or nothing valid parses, open only when an operator sets it explicitly, and a list of identity hashes each carrying a uid."
  consequence: "The gate is checked per message rather than per link, so a link cannot outlive its authority: a peer authorised when it opened a link is re-checked when it sends. Refusal happens before anything is read out of the message and before any state is kept from it, because answering an unvetted peer at all would confirm the node is present. A peer that never announced publishes no public key, so it has no identity this node can recognise and is refused by the same lookup that would have skipped its reply -- unknown is not the same as trusted. This project fails closed where the T-Watch fails open: there the absence of the list meant every peer was allowed, because builds before it had no list and the change had to be compatible; here a fresh flash is quiet and the serial console is the way in. Entries carry a uid so authorisation reuses the kernel's privilege separation, though nothing this node answers today is privileged, so the uid is carried and reported rather than enforced."
  sources:
    - "tinydesk-twatch ports/twatchultra/main/reti.cpp: the s_allow table, allow_init, identity_allowed, and the note that Reticulum proves who connected while nothing decides whether that identity is welcome"
    - "tinydesk-twatch ports/twatchultra/main/rnshd.cpp: the per-message enforcement point and its refusal path"
    - "kernel/src/drivers/rns/allow.rs: Grant, permits, add, remove, set_open and the NVS record"
    - "kernel/src/drivers/rns/lxmf.rs: authorise, and its call at the top of finish_message"
    - "Measurement on this bench 2026-12-11 (core-log entry 49)"
  verification: "Confirmed on hardware. A freshly flashed board reports `allow_mode: closed` and `allow_entries: 0`, so an unlisted peer is refused by default; adding an identity with `rns allow` moves it to `allow_mode: list` with the entry and its uid shown, and that survives a reset with the entry intact; `rns disallow` returns it to closed with no entries. The storage checksum has a host test that flips one octet and expects detection, and the 32-hex parser is tested against short, non-hex and uppercase input, because an entry that parsed to the wrong identity would grant the wrong peer. Revised 2026-12-15 (core-log entry 33): re-verified persistence on this watch with the current firmware: /proc/net/rns read allow_mode list with one stored entry, adding a temporary identity made allow_entries 2 with both entries shown, a reset kept allow_mode list and both entries, removing the temporary identity returned allow_entries to 1 with the original entry intact, and a second reset kept only the original entry."

- record_id: RNS-019
  kind: PROTOCOL
  topic_id: RNS
  title: "RMC position is ddmm.mmmm with a hemisphere; the SHT4x settling delay is a previous-board fact"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "An NMEA RMC sentence carries latitude as ddmm.mmmm followed by N or S, and longitude as dddmm.mmmm followed by E or W. The degrees and decimal minutes are concatenated with no separator, so the split depends on the field: latitude has two degree digits and longitude three. Position is only meaningful when the status field is A; with V the receiver reports its last known or zeroed values. Separately, the SHT4x at I2C 0x44 is command-driven and needs up to 8.3 ms between a high-precision measure command (0xFD) and the read of its six-octet reply, which it NACKs if the read arrives early."
  consequence: "kernel/src/drivers/gps.rs holds nmea_degrees and the shared RMC, GGA and GSV decoders; parse_rmc returns latitude and longitude only when the status is A and parse_gga gates position on fix quality, because writing a position without a fix into telemetry would be a plausible lie rather than a missing value. kernel/src/drivers/gnss.rs keeps the navigation snapshot that drivers::rns::lxmf reads for LOCATION and reports in /proc/net/rns. kernel/src/drivers/sensors.rs gained the SHT4x humidity reader, which supplies SID_HUMIDITY 0x08 -- the one measurement the BMP581 cannot make -- and verifies both CRC-8 words before believing either number. The delay matters because the failure is silent: without it the command is accepted, the read is refused, and the field simply reports absent, which looks like a missing sensor rather than a timing fault. Both facts were found by running the code rather than by reading a datasheet first."
  sources:
    - "NMEA 0183 RMC sentence layout: time, status, latitude, N/S, longitude, E/W, speed, course, date"
    - "Sensirion SHT4x datasheet: measure command 0xFD, maximum measurement duration 8.3 ms, CRC-8 polynomial 0x31"
    - "kernel/src/drivers/gps.rs: nmea_degrees, parse_rmc, parse_gga and parse_gsv; kernel/src/drivers/gnss.rs: PositionFix, position, handle_gga and handle_gsv"
    - "kernel/src/drivers/sensors.rs: sht4x_humidity, delay_us and crc8"
    - "Measurement on this bench 2026-12-11 (core-log entry 50)"
  verification: "Confirmed on hardware. The board reports `gnss_position: 33.293780,-111.881018`, which is a location in Arizona and consistent with the project's America/Phoenix timezone, and it moves slightly between samples as a fix refines. `sensors_humidity` reads 33.36 percent against `sensors_temperature` 26.25 from the BMP581. Before the delay was added the humidity field reported `-` while temperature and pressure both worked, which is the silent-NACK symptom described above; with a 9 ms settle both CRCs verify and the value appears. tools/tests/rns_tests.py pins the two-digit against three-digit split, the sign convention, the rejection of minutes at or above sixty, and that an unknown hemisphere is refused. Revised 2026-12-11 (core-log entry 51): a refusal is now reported on the local console with the peer hash and the command that allows it, rate limited so a persistent peer cannot fill the console. Silence is still what the peer receives, because answering an unvetted sender confirms the node is present; the asymmetry is the point. Revised 2026-12-11 (core-log entry 52): the operator confirmed the round trip from Sideband itself -- `hello` answered and telemetry rendered -- with the board reporting `lxmf_messages_rx: 2`, `lxmf_replies_tx: 2` and `lxmf_telemetry_tx: 2` against a single allowlist entry, the client's own identity. Revised 2026-12-13 (core-log entry 58): both facts were measured on the Waveshare board. The NMEA layout is a property of the protocol and still holds; on this watch the receiver is on UART1 and undriven (RNS-013), so the parser is exercised only by the host tests. The watch has no SHT4x: the bus scan on this board found 0x1a, 0x20, 0x34, 0x51 and 0x5a and nothing at 0x44 (BRD-001), so the humidity reader has no part to read here and the delay applies only if one is fitted. Revised 2026-12-14 (core-log entry 72): the UART1 driver now fills position, altitude, HDOP and satellites in view from GGA, RMC and GSV following Escapement's TinyDesk nmea.c; /proc/net/rns read `gnss_lat: 33.293871`, `gnss_lon: -111.880986`, `gnss_alt_m: 371.0`, `gnss_hdop: 0.64` and `gnss_sats_view: 22` against `gnss_sats: 12`, and a Sideband-format LXMF telemetry request decoded LOCATION with those coordinates and accuracy 2.80 m derived from HDOP times 5 m."


- record_id: TOL-007
  kind: TOOLCHAIN
  topic_id: TOL
  title: "Wall time is a ranked ladder, and only one module may move it"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "Every wall-clock reading is `uptime + anchor + slew(now)`. `kernel/src/drivers/clock.rs` owns both terms and is the only place time enters the system. Sources are ranked: GpsFix 4, Ntp 3, GpsRtc 2, Rtc 1, Unset 0. Four rules apply to every submission. A source of lower rank than the current one is refused, so an SNTP reply cannot displace a position fix. Time never jumps backwards. A correction larger than five seconds is stepped forward; anything smaller, in either direction, is slewed over a window of sixty seconds per second of correction, a rate of 1/60 real time. The source, the reading it was set from, its age and the counters for corrections and steps are published in /proc/net/rns."
  consequence: "Concentrating this in one module is what makes the rules enforceable rather than advisory: before it, SNTP wrote the offset directly, `settimeofday` wrote it directly, and nothing prevented either from moving the clock backwards or being overwritten by a worse source. Readers were also spread across four call sites that each recomputed `uptime + offset`, so a correction model with a slew term could not have been introduced without changing all of them. FAT timestamps, `gettimeofday` and Reticulum announce timestamps now all read the same function. The slew rate has a compile-time assert: a slew faster than half of real time could stall or reverse the clock, which would defeat the no-backwards rule it exists to serve. Each source also has a deadband -- 1.5 s for a GPS reading, 50 ms for SNTP -- because a whole-second NMEA timestamp cannot resolve an error smaller than its own granularity, and the clock otherwise chases noise as signal."
  sources:
    - "kernel/src/drivers/clock.rs: Source, submit, wall_us, set_manually and render"
    - "kernel/src/syscall/handler.rs: gettimeofday and settimeofday routed through the ladder"
    - "kernel/src/fs/fat32.rs and kernel/src/drivers/rns/mod.rs: readers migrated to clock::wall_secs"
    - "Measurement on this bench 2026-12-11 (core-log entry 47)"
  verification: "Confirmed on hardware in three separate behaviours. The receiver's clock set the time at boot with no network, logged as `stepped ... forward from gps_rtc`, and SNTP then took ownership and reported `clock_source: ntp` at rank 2. A roughly six-second disagreement from SNTP stepped forward, and a later one of 1.1 seconds slewed over sixty seconds, logged as `slewing 1111330 us over 60000 ms from ntp` and `slewing 1082542 us`, so both correction paths are exercised rather than assumed. tools/tests/rns_tests.py mirrors the ranking, the step threshold and the deadbands so a policy change shows up in a test diff. Revised 2026-12-11 (core-log entry 48): the GpsFix branch is exercised rather than reasoned. With the antenna connected the receiver reports status A and /proc/net/rns reads `clock_source: gps_fix`, `clock_rank: 3`, `gnss_fix: yes`, with `clock_now` equal to `gnss_time` and the board one second from the host clock. That first run exposed two defects, both fixed: the poll read a fixed 128 octets and so drained less than the receiver produced, making each reading staler than the last and oscillating the measured error between roughly two and five seconds; and a reading was offered on every net-loop iteration, restarting the slew against a moving target. The poll now drains until the receiver is empty and takes the newest sentence, each second is offered once, and the deadband absorbs the rest. Revised 2026-12-13 (core-log entry 58): the measurements above were taken on the Waveshare board. The ladder and its rules are code and unchanged, but on this watch only the Ntp rung is live, because the GNSS is undriven (RNS-013); a boot logs `[clock] stepped ... forward from ntp` once Wi-Fi associates, which exercises the step path only. Revised 2026-12-13 (core-log entry 66): a fourth rung, Rtc, was added below GpsRtc for the PCF85063A, and the ranks above it moved up by one so GpsFix is 4, Ntp 3, GpsRtc 2, Rtc 1. On this watch the Rtc rung is live and was measured end to end: `[clock] stepped 1797228595339527 us forward from rtc` at 2660 ms of uptime seeded the clock before rns::init, /proc/net/rns read `rtc_time: 1797228598` with `rtc_bad: 0`, and once SNTP answered, `[clock] stepped 112160252 us forward from ntp` moved `clock_rank` to 3 and `[rtc] wrote 1797228723 (unix) back to the PCF85063A from ntp` persisted it. The chip had been 125 s slow, which is the drift this rung is ranked for. Revised 2026-12-15 (core-log entry 25): the statement now gives the four live rungs; boot logs of that day show the RTC seeding the clock and `[clock] slewing 1529756 us over 60000 ms from gps_fix`, so the GNSS rung is live on this watch too."


- record_id: TOL-008
  kind: TOOLCHAIN
  topic_id: TOL
  title: "Userland binaries are an explicit list, and they only link through the kernel build"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "kernel/build.rs holds `const APPS` as a literal array of binary names; a source file added to userland/apps/src/bin does not get built or installed unless its name is also added there. It then invokes cargo once per name with its own RUSTFLAGS: `-C link-arg=-nostartfiles -C force-frame-pointers -C link-arg=-T.slots/espresso.x -C link-arg=-Wl,--emit-relocs`. Building userland directly with `cargo build --bin <name>` from userland/ fails at link with `cannot open linker script file linkall.x`, because the repository-root .cargo/config.toml supplies the kernel's `-Tlinkall.x` and the kernel build overrides rustflags rather than inheriting them."
  consequence: "Two different failure modes, both of which present as something other than what they are. A binary that is not in APPS simply never appears on the board while its source sits in the tree looking complete, which is indistinguishable from a stale flash until /bin is checked. And a direct cargo invocation reports a missing linker script, which reads as a broken toolchain rather than as the wrong build entry point. A new crate needs a third step: a path dependency in userland/apps/Cargo.toml and membership in userland/Cargo.toml. Adding libfb needed all three, and the build is the only thing that checks any of them."
  sources:
    - "kernel/build.rs: the APPS array, the per-binary cargo invocation and its RUSTFLAGS"
    - ".cargo/config.toml: the target rustflags carrying -Tlinkall.x"
    - "userland/Cargo.toml and userland/apps/Cargo.toml: workspace members and the libfb dependency"
    - "Measurement on this bench 2026-12-13 (core-log entry 42)"
  verification: "Both failure modes were hit while adding libfb and fbdraw. Building userland on its own failed with `ld: cannot open linker script file linkall.x: No such file or directory` and succeeded unchanged once the kernel build was used instead. fbdraw was absent from the installed /bin until its name was added to APPS, after which the build log reported `userland fbdraw: 34224 -> 22356 B (95 fixups)` and the binary ran on the board."

- record_id: TOL-009
  kind: TOOLCHAIN
  topic_id: TOL
  title: "Public Game Boy test ROMs, and how each suite reports its result"
  status: VERIFIED
  verified_date: 2026-12-19
  statement: "c-sp/game-boy-test-roms v7.0 packages the Blargg, Mooneye, Gambatte, gbmicrotest, SameSuite, AGE, Mealybug, acid2, rtc3test and other suites in one release zip. Mooneye-style tests pass with B,C,D,E,H,L = 3,5,8,13,21,34; gbmicrotest writes 0x01 to 0xFF82; Blargg prints `Passed` through the tile map; Gambatte draws hexadecimal digits whose expected value is in the file name after `_out` for the named hardware revision, using the digit shapes in gambatte-core's test/testrunner.cpp; the rest are compared with a PNG beside the ROM."
  consequence: "Run `python3 tools/gameboy_accuracy.py` on the host, with `--save` before an emulator edit and `--against` after it. The ROMs are kept in target/gameboy-accuracy and must not be committed. The core picks DMG or CGB from the cartridge header, so Blargg's dmg_sound and oam_bug ROMs would run in CGB mode and are left out. A low total is expected, because the core draws whole lines and does not model in-scanline PPU/STAT effects; the list of changed tests is the useful output."
  sources:
    - "https://github.com/c-sp/game-boy-test-roms release v7.0, zip sha256 b9a9d7a1075aa35a3d07c07c34974048672d8520dca9e07a50178f5860c3832c"
    - "https://github.com/pokemon-speedrunning/gambatte-core commit d819bad196, test/testrunner.cpp"
    - "tools/gameboy_accuracy.py: plan and run"
    - "Measurement on this host 2026-12-19 (core-log entry 86)"
  verification: "The tool ran 4,210 tests in 11 seconds and scored the core at commit 76b7985 at 1,247 and the entry 86 core at 1,639. An earlier script with the same pass rules scored binjgb, an independent emulator, well above this core on the Gambatte, gbmicrotest and Mooneye suites, so the rules do accept a more accurate emulator. Revised 2026-12-20 (core-log entry 90): hardware timing is now event-driven rather than 8-cycle batches, taking the score to 1,924 of 4,210; a low total is still expected because in-scanline effects are not modelled."

- record_id: API-013
  kind: EXTERNAL
  topic_id: API
  title: "A boot step longer than the watchdog timeout must feed it, or the board boot-loops"
  status: VERIFIED
  verified_date: 2026-12-11
  statement: "The RTC watchdog is armed at stage 0 with a reset-system action and a 10-second default (API-004). The boot sequence feeds it at each bounded step, but the feed for a step happens after that step returns. The espfs format loop erases roughly a thousand 4 KiB sectors to rebuild an 8 MiB image, which takes far longer than ten seconds, and it runs inside `EspFs::mount`, which is ahead of the first feed in `main`."
  consequence: "A board whose espfs partition is blank therefore formats, is reset by the watchdog mid-format, finds no superblock on the next boot, and formats again: a boot loop with no output past the flash-size line and no network activity, which reads like a hang rather than a reboot cycle. kernel/src/fs/espfs/mod.rs now feeds inside the erase loop. The general rule, and the reason this is recorded rather than fixed quietly: a boot step that can exceed the timeout must feed from inside itself, because the outer feed can only run after it returns."
  sources:
    - "kernel/src/drivers/watchdog.rs: the stage 0 arm with a 10 s timeout, and feed"
    - "kernel/src/main.rs: the boot feed points, the first of which follows EspFs::mount"
    - "kernel/src/fs/espfs/mod.rs: format, its erase loop, and the added feed"
    - "kernel/src/drivers/flash.rs: erase_sector"
    - "Measurement on this bench 2026-12-11 (core-log entry 43)"
  verification: "Found by making the condition happen: the espfs partition was erased and the board then failed to boot, stopping at the flash-size line with no further output, and a JTAG halt caught it inside esp_rom_spiflash_erase_sector with the same sector number on two samples a minute apart. The watchdog had reset it each time and the loop restarted. After adding the feed the same blank partition formatted on the first boot, which the console shows reaching the shell and the node then announcing on the network. Revised 2026-12-14 (core-log entry 20): the same rule applied to espfs replay, which calls splice_extent per record and on a 6704-record log ran past the 10 s watchdog before the first boot feed; replay now feeds every 64 records, and boot from reset to shell is 5.7 s."



- record_id: API-014
  kind: EXTERNAL
  topic_id: API
  title: "The systimer preempts at 100 Hz; the counter that said otherwise was fabricated"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "A timer tick here is a real preemption point. kernel/src/arch/xtensa/timer.rs programs SYSTIMER alarm 0 as a PeriodicTimer at TICK_HZ = 100, and __level_1_interrupt in kernel/src/arch/xtensa/interrupts.rs calls scheduler::preempt_switch after handle_interrupts whenever need_resched is set, which scheduler::tick raises once QUANTUM_TICKS = 5 ticks have elapsed. Nothing stops the alarm, re-arms it by hand, or masks it after the first interrupt."
  consequence: "Whether the tick was running could not be answered from the board's own files, because /proc/interrupts and /proc/stat were fabricated. The systimer line was uptime_ms / 10, the other interrupt counters were uptime_ms / 5 + 42 and uptime_ms / 2 + 100, the cpu split was user = ms / 10 with system = user / 2 and idle = ms * 3 / 10, ctxt was user * 2 and btime was the literal 1700000000. Every one of those prints what a healthy 100 Hz scheduler prints no matter what the machine is doing, so the file reported a running tick during the period the tick was believed frozen, and the belief survived because nothing contradicted it. They now report timer::ticks(), a real idle-tick count and a switch count taken at the point where the outgoing frame is replaced. The rule: a diagnostic that is computed from the quantity it is supposed to measure cannot refute anything, and a suspected fault must first be made observable."
  sources:
    - "kernel/src/arch/xtensa/timer.rs: TICK_HZ, the PeriodicTimer setup, TICKS and the tick handler"
    - "kernel/src/arch/xtensa/interrupts.rs: __level_1_interrupt and the preempt_switch call"
    - "kernel/src/scheduler/mod.rs: tick, QUANTUM_TICKS, preempt_switch, IDLE_TICKS and SWITCHES"
    - "kernel/src/fs/procfs.rs: the Interrupts, Stat and LoadAvg arms before and after the change"
    - "Measurement on this bench 2026-12-13 (core-log entry 38)"
  verification: "Measured from the new counters on the watch. 705 ISRs across 7046 ms of idle console time is 100.07 Hz; a second sample of 3206 across 32099 ms is 99.88 Hz. Preemption was tested with a task that cannot block: `factor 30000000000000029` in the background, a 17-digit prime that holds the userland loop in trial division without a single syscall, and the console still answered `echo ALIVE`, `cat /proc/tasks` and `sleep 5` while it ran, with the tick holding 101.0 Hz (935 ISRs in 9253 ms). The same window exposes the real defect: 235704 context switches across 7046 ms, 33400 per second, loadavg 5.00 and idle_ticks 0, so the idle task is never current and the CPU never sleeps. Ratios sampled early in boot read 58 to 93 Hz because interrupts are disabled from before timer::init until the scheduler starts, so the first ~1.7 s services no ticks; that is an artefact of when the sample is taken, not a fault."

- record_id: API-015
  kind: EXTERNAL
  topic_id: API
  title: "Yield is not waiting: a poll loop keeps the ready queue non-empty and the CPU awake"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "A task that waits by looping on a clock reading and calling yield stays in the ready queue for the whole interval, so the scheduler always has something to run and the idle task is never selected. This kernel's idle task is the only path to `waiti 0`, so a machine whose every task polls never sleeps the CPU, and each yield also costs a context switch. The fix is a deadline queue: kernel/src/scheduler/mod.rs keeps SLEEPERS as (absolute tick, tid) pairs, sleep_until_tick_noswitch parks the caller and block_current_noswitch removes it from the ready queue, and the tick calls wake_sleepers to put due tasks back through unblock_task. Userland reaches it as Sleep (50), appended to the syscall table so no existing number moved."
  consequence: "Five kernel tasks (heartbeat, net, panel, init, the console shell) and two userland programs (sh waiting on an empty read, init on its supervisor tick) all polled this way, which is the whole of the 33,400 context switches per second measured in API-014. Converting them took the idle task from never running to 99.8% of ticks. Three rules fall out. A syscall handler must call the `_noswitch` form: `sleep_ms` ends in `yield_now`, which re-enters dispatch and is the hazard API-008 records, whereas parking the task and letting NEED_RESCHED carry it out at syscall exit is the same shape sys_wait uses. `wake_sleepers` must be called outside `with_sched`, because it takes SLEEPERS and then SCHED through unblock_task while the sleep path takes them in the same order, so nesting it under SCHED would be the one place taking them backwards and would deadlock against a task going to sleep. And the push onto SLEEPERS must happen under the SLEEPERS guard together with the block, because unblock_task no-ops on a task that is not Blocked, so a wake landing in that window is discarded and the task sleeps until a tick already counted."
  sources:
    - "kernel/src/scheduler/mod.rs: SLEEPERS, sleep_until_tick_noswitch, sleep_ms, sleep_ms_noswitch, wake_sleepers and the call from tick"
    - "kernel/src/syscall/table.rs: Sleep = 50, appended after Umask = 49"
    - "kernel/src/syscall/handler.rs: sys_sleep and why it uses the noswitch form"
    - "userland/libc/src/lib.rs: sleep_ms issuing syscall 50"
    - "userland/apps/src/bin/sh.rs: the read loop that used to yield on an empty read"
    - "Measurement on this bench 2026-12-13 (core-log entry 39)"
  verification: "Measured before and after on the watch, idle console, 15 to 17 s windows either side. Before: 33,400 context switches per second, idle_ticks 0, /proc/loadavg 5.00. After: 545 switches per second, idle_ticks 1704 of 1707 ticks (99.8%), loadavg 3.00 momentarily and 1.00 when nothing else is up. The tick was 99.99 Hz in the same window, so the change did not trade timer accuracy for idleness. Functionality was checked rather than assumed: `time sleep 2` reports 2.021 s real with 0.000 s user and system, `uname -a`, `ls /`, `ps` and `cat /proc/tasks` all answer, and /proc/tasks shows every periodic task blocked with idle doing the switching. A residual defect was also found and recorded rather than hidden: a `wifi scan` that never completes leaves the scan path polling, after which loadavg climbs to 6 and idle_ticks stops advancing until reset."

- record_id: API-016
  kind: EXTERNAL
  topic_id: API
  title: "Waiting on another task is a generation-armed event, not a state poll"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "When one task must wait for another to finish something, the waiter blocks on an event whose generation it read *before* asking for the work. kernel/src/scheduler/mod.rs keeps EVENTS as a waiter list plus a per-event generation under one Mutex; wait_event_timeout(ev, seen, ms) checks the generation and registers the waiter under that same lock, so a completion landing between the request and the wait is reported immediately instead of being waited for. wake_event(ev) bumps the generation and wakes the waiters. The waiter is also registered in SLEEPERS with a deadline, which gives the wait a bound; whichever path wakes it, the loser's queue entry is cleaned up on the way out."
  consequence: "Polling a state word is the natural alternative and it is wrong here for a reason that is not about latency: a polling task stays in the ready queue, so the idle task never runs and the CPU cannot sleep. Both `wifi scan` callers did exactly that -- the kernel builtin spun on scan_state() with yield_now() and /bin/wifi called yield_now() a hardcoded 80,000 times as a delay -- and a single scan was enough to pin /proc/loadavg at 6 and stop idle_ticks advancing until reset. Completion is now signalled from the net task, which is where the scan result actually lands, and both callers block. The lock order this depends on is EVENTS then SLEEPERS then SCHED, because a timed event wait holds all three while it parks; wake_event holds EVENTS then SCHED and wake_sleepers holds SLEEPERS then SCHED, so every path agrees and none can deadlock with another. The 80,000-yield pattern is worth recognising wherever it appears: it is a delay whose duration is a property of the scheduler rather than of the clock, and it cannot be reasoned about."
  sources:
    - "kernel/src/scheduler/mod.rs: EVENTS, event_generation, wait_event_timeout, wake_event"
    - "kernel/src/drivers/wifi.rs: scan_generation, and the wake_event calls on the DONE and ERROR paths"
    - "kernel/src/shell/commands/mod.rs: the scan builtin that now blocks"
    - "userland/apps/src/bin/wifi.rs: sleep_ms(50) replacing the 80,000 yields"
    - "Measurement on this bench 2026-12-13 (core-log entry 40)"
  verification: "Measured on the watch. Before, a scan left /proc/loadavg at 6 and idle_ticks frozen. After, with the scan then a background job on an otherwise idle console, 1705 of 1707 ticks landed on the idle task (99.9%) at 545 context switches per second, which is the same as with no scan at all, and the tick held 100.0 Hz. Both callers were exercised and both print results: the kernel builtin and /bin/wifi each found the same six access points. `sched_repaired` stayed 0 across repeated scans, foreground and background."

- record_id: API-017
  kind: EXTERNAL
  topic_id: API
  title: "Requesting a reschedule from unblock_task wedges the scheduler's notion of who is running"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "Adding `set_need_resched()` to kernel/src/scheduler/mod.rs's unblock_task makes the machine wedge. The symptom is two tasks permanently in state `ready` -- `/bin/sh` and the child it had just run -- neither of which ever finishes, with the child reporting roughly 1000 bytes of stack used, so it had never really executed. Alongside them the scheduler prints `current was N but the CPU is on M's stack - correcting` and the sched_repaired counter climbs. Removing that one line removes the wedge entirely."
  consequence: "The request is the obvious optimisation, because a task woken by `unblock_task` otherwise waits for the running task's slice to expire, up to QUANTUM_TICKS = 5. It is not worth it: with the request present idleness measured 545 context switches per second and 99.8% of ticks on the idle task, and without it 545 and 99.9%, so it bought nothing measurable and cost a task leak of two tasks per affected command. `unblock_task` therefore only moves the task to Ready and pushes it on the ready queue. The mechanism joining the request to the stale current-task value is not proven, and that is stated rather than guessed: what is established is that the line is the difference, reproduced across repeated commands, `wifi scan` and backgrounded jobs. Anyone re-adding it should reproduce those sequences and treat a moving `sched_repaired` as the signal."
  sources:
    - "kernel/src/scheduler/mod.rs: unblock_task and the note above it"
    - "kernel/src/scheduler/mod.rs: preempt_switch, the stack-ownership repair and REPAIRED"
    - "kernel/src/scheduler/process.rs: the nested-trap note, which is the other known cause of a stale current"
    - "Measurement on this bench 2026-12-13 (core-log entry 40)"
  verification: "Established by bisection on the board rather than by reading. The entry-38 firmware ran the same sequence -- four commands, then `wifi scan` -- and left a clean task table every time, with /bin/sh correctly `blocked`. The entry-39 firmware, which added the request, wedged a `/bin/sh` and child pair on the same sequence with sched_repaired at 2. Reverting only the request, on an otherwise identical build including the scan event work, produced a clean table with sched_repaired 0 across repeated commands, two scans and a background job."

- record_id: API-018
  kind: EXTERNAL
  topic_id: API
  title: "xtensa-lx-rt enters level-1 interrupt handlers at PS.INTLEVEL 1, letting esp-wifi's own interrupts nest inside them"
  status: VERIFIED
  verified_date: 2026-12-14
  statement: "xtensa-lx-rt 0.18.0's __default_naked_exception sets PS to (1 | PS_WOE) before calling __level_1_interrupt, so a level-1 handler runs with PS.INTLEVEL 1. On this board the level-2 Priority2 timeslice timer and the level-3 Software1 yield handler belong to esp-wifi, which runs its own tasks on heap stacks (API-002) and switches them through a trap frame (API-003); either can nest inside a kernel level-1 handler such as the systimer tick or a radio ISR and switch esp-wifi's context while the kernel handler's register windows are live on the interrupted stack."
  consequence: "Nesting corrupts esp-wifi's return address or data pointers and surfaces later as intermittent faults in the BLE blob during bring-up: measured two in 20 hard-reset boots as a LoadProhibited in r_lld_scan_frm_eof_isr_eco and an IllegalInstruction at retw.n in esp_wifi::common_adapter::semphr_take. Masking inside __level_1_interrupt closes the handler body but leaves the assembly's pre-entry window open, which still left one fault in 60 boots (IllegalInstruction at retw.n in handle_interrupts with A0=0 at PS.INTLEVEL 15). The kernel therefore vendors xtensa-lx-rt 0.18.0 at vendor/xtensa-lx-rt (selected with [patch.crates-io]) and changes .Level1Interrupt to movi a0, (15 | PS_WOE), so the handler enters fully masked with no window; the interrupted PS comes back from the trap frame on RESTORE_CONTEXT and rfe, including when preempt_switch swaps in another task's frame."
  sources:
    - "xtensa-lx-rt 0.18.0 src/exception/asm.rs: __default_naked_exception and the .Level1Interrupt arm"
    - "vendor/xtensa-lx-rt/src/exception/asm.rs: the EspressoWatch patch setting PS.INTLEVEL to 15"
    - "kernel/src/arch/xtensa/interrupts.rs: __level_1_interrupt, which masks with disable() at entry as well"
    - "esp-hal 0.23.1 src/interrupt/xtensa.rs: handle_interrupts and the level-2 timer / level-3 Software1 handlers"
    - "Measurement on this watch 2026-12-14 (core-log entries 3 and 4)"
  verification: "Measured over hard-reset boots captured on the serial port on 2026-12-14. Baseline with no masking: 2 faults in 20 boots, both during BLE bring-up. After masking inside __level_1_interrupt (core-log entry 3): 1 fault in 60 boots, an IllegalInstruction at retw.n ending handle_interrupts with A0=0 and PS=0x00060e1f; stack use was not the cause, with net using 8976 of 24576 bytes during the BLE window. After the vendored runtime patch (core-log entry 4): 60 of 60 boots reached the shell with no fault lines, and the watch stayed responsive over rnsh with sched_repaired 0. Revised 2026-12-14 (core-log entries 19 and 22): residual intermittent IllegalInstruction faults in the BLE blob were still observed during scan windows (about one boot in five to ten, in semphr_take and ble_try_turn_on_pll_track), unchanged with touch init and its task disabled, so the vendored patch reduced but did not eliminate the fault. Revised 2026-12-15 (core-log entry 23): the entry 4 image itself faulted in 1 of 60 boots when retested, so its 60 of 60 was chance; the remaining causes are API-019 and API-020, and with all three corrected 300 of 300 boots were clean."

- record_id: API-019
  kind: EXTERNAL
  topic_id: API
  title: "A software cache write-back on the ESP32-S3 must run with every interrupt masked"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "While a data-cache write-back triggered through EXTMEM_DCACHE_SYNC_CTRL_REG is in progress, an access to a line being written back can return wrong data. ESP-IDF documents two ways to hit it: the same core enters an interrupt handler that touches the line, or the other core touches it. Its workaround masks all interrupts and freezes the data cache, and its Cache_WriteBack_Addr wrapper suspends the cache's autoload around the operation. The ROM's Cache_WriteBack_All does none of this itself: it calls Cache_WriteBack_Items, which starts the write-back and polls for completion."
  consequence: "Task stacks in this kernel are in PSRAM, so an interrupt taken during the flush saves its frame into lines being written back and may reload it corrupted. The ELF loader flushes on every program launch, and startup launches programs while the BLE controller is scanning, which is why the fault appeared as an intermittent crash or hang about four seconds into boot and was attributed to the BLE blob. psram_exec::sync_caches now masks to INTLEVEL 15 with interrupts::disable, suspends and resumes the data cache autoload, and restores the previous level. It is the only caller of the write-back, and tools/tests/cache_sync_tests.py fails if the mask is lost or another caller appears. The flush took at most 1,996 us in the readings taken, so interrupts are held off for about 2 ms per launch; /proc/stat reports cache_syncs and cache_sync_max_us. The other-core case is covered by holding the other core in internal RAM for the whole flush (API-023)."
  sources:
    - "ESP-IDF components/esp_rom/patches/esp_rom_cache_writeback_esp32s3.S: the erratum description and cache_writeback_items_freeze"
    - "ESP-IDF components/esp_rom/patches/esp_rom_cache_esp32s2_esp32s3.c: Cache_WriteBack_Addr, interrupt mask and autoload suspend"
    - "ESP32-S3 rev0 ROM ELF: Cache_WriteBack_All at 0x4004eaec, Cache_WriteBack_Items at 0x4004e5a4"
    - "kernel/src/mm/psram_exec.rs: sync_caches, sync_stats"
    - "Measurement on this watch 2026-12-15 (core-log entry 23)"
  verification: "Measured with tools/boot_soak.py over hard-reset boots with a 12 s window on 2026-12-15. With API-020's fix but no mask: 7 bad of 300 (4 faults, 3 hangs), one of them a LoadProhibited at 0x4004e5e3 inside Cache_WriteBack_Items reached from Cache_WriteBack_All, with a corrupted register where a cache-control address belonged. With the mask: 0 bad of 300. Both runs were made while /etc/rc was unreadable (core-log entry 23), so both launched fewer programs at startup than a healthy boot. Revised 2026-12-15 (core-log entry 24): repeated with the filesystem repaired and startup launching everything, 0 bad of 300, and the operator passed the watch in normal use."

- record_id: API-020
  kind: EXTERNAL
  topic_id: API
  title: "A hand-built initial task frame must set PS.EXCM so its first dispatch cannot be interrupted"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "xtensa-lx-rt's .RestoreContext writes the frame's PS to the live register, then loads EPC1 with the frame's PC, then executes rfe. A frame saved from an interrupted task carries PS.EXCM because the hardware set it on entry, so interrupts up to level 3 stay masked until rfe clears it. A frame built in software without EXCM unmasks interrupts between the PS write and rfe."
  consequence: "In that gap esp-wifi's level-2 or level-3 handler can switch to one of its own tasks, whose window exceptions overwrite EPC1, and the new task then starts at an address inside the BLE code with an empty register file. init_task_stack in kernel/src/arch/xtensa/context.rs now sets PS_EXCM for both user and kernel tasks, as FreeRTOS's Xtensa port does, and tools/tests/context_tests.py fails if either loses it."
  sources:
    - "vendor/xtensa-lx-rt/src/exception/asm.rs: .RestoreContext, wsr PS, wsr EPC1, rfe"
    - "kernel/src/arch/xtensa/context.rs: init_task_stack"
    - "FreeRTOS Xtensa port: pxPortInitialiseStack sets PS_EXCM in the initial frame"
    - "Measurement on this watch 2026-12-15 (core-log entry 23)"
  verification: "Two of the three faults in 60 boots of the entry 21 image showed a new user task's untouched initial registers with the PC at a retw.n in BLE code. After the change that signature did not appear in 600 boots. Two in 120 before is a small sample, so the mechanism rests on the code path and the register dumps more than on the count."

- record_id: API-021
  kind: EXTERNAL
  topic_id: API
  title: "PID 1's supervisor must not block in wait for /bin/init, because adopted zombies look like init exiting"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "The kernel's init-sup task is PID 1 and also supervises /bin/init. When a parent exits, remove_process reparents its live children to PID 1. The old supervisor called run_program(\"init\"), which blocked in sys_wait with target 0 and therefore reaped whichever child became a zombie first. An adopted background child exiting before /bin/init was mistaken for init exiting: the supervisor freed its slot and spawned another /bin/init while the first remained alive, and the zombie could sit in the process table without being reaped."
  consequence: "init_supervisor_task in kernel/src/main.rs is now a non-blocking loop: each pass drains adopted zombies with reap_zombie_children_except(1, init_pid) and reap_orphans, and checks only the supervised init pid with has_exited before spawning a replacement after a 250 ms backoff. process.rs exposes reap_zombie_child and reap_zombie_children_except with shared release_resources, and shell::commands::spawn_program starts a program without waiting."
  sources:
    - "kernel/src/main.rs: init_supervisor_task"
    - "kernel/src/scheduler/process.rs: remove_process reparenting, reap_zombie_child, reap_zombie_children_except, reap_orphans"
    - "kernel/src/syscall/handler.rs: sys_wait target-0 reaping"
    - "Measurement on this watch 2026-12-15 (core-log entry 26)"
  verification: "Reproduced on the watch before the fix: a shell running `sleep 8 &` then `exit` left the adopted sleep child as a PID 1 zombie, the supervisor announced another Micro-Systemd supervisor and ps showed two init processes and a leaked slot. After the fix the same sequence left one init, no reaped-pid mismatch warnings and PSRAM slots back at the idle count of 4."

- record_id: API-022
  kind: EXTERNAL
  topic_id: API
  title: "The panel console is event-driven: reads block on session input and writes or decoded keys wake the panel task"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "A direct panel session had no blocking input wait: SessionChannel::read returned WouldBlock when the input ring was empty, and userland /bin/sh slept 10 ms after an empty read, so touch and keyboard input could wait one tick. The panel task itself also slept 10 ms whenever it had no output or key to process, and BLE key decoding only appended to the key ring without waking it."
  consequence: "kernel/src/session.rs now carries input_waiters per session: direct panel reads loop, enqueue the current tid and block with block_current_noswitch while holding the input ring, and push_input wakes those waiters; close also wakes them so EOF is observed. Session writes on a panel channel call wake_panel_output, which fires scheduler EVENT_PANEL and set_need_resched, and drivers::att::push_bytes fires EVENT_PANEL after queueing a key. panelterm samples the event generation before draining output/input and uses wait_event_timeout(EVENT_PANEL, seen, 10) when idle, matching the existing event-generation pattern used for scans."
  sources:
    - "kernel/src/session.rs: input_waiters, read_ring_blocking, wake_input_waiters, wake_panel_output, push_input_ring"
    - "kernel/src/scheduler/mod.rs: EVENT_PANEL, wait_event_timeout, wake_event"
    - "kernel/src/drivers/panelterm.rs: panel_task event wait"
    - "kernel/src/drivers/att.rs: push_bytes EVENT_PANEL wake"
    - "Measurement on this watch 2026-12-15 (core-log entry 27)"
  verification: "On the watch after the change the panel shell showed as blocked on input in ps with panel_input_pending 0, the panel task waited on EVENT_PANEL instead of running on a tick, and the operator tested the touch buttons and panel console and reported `works perfect. pass`."

- record_id: API-023
  kind: EXTERNAL
  topic_id: API
  title: "The other core must confirm it is spinning in internal RAM before a flash operation or cache flush"
  status: VERIFIED
  verified_date: 2026-12-16
  statement: "SPI0, which serves the instruction and data caches, shares its bus with SPI1, which performs flash reads, writes and erases. ESP-IDF requires every CPU to execute and access data only from internal RAM during an SPI1 operation, and its flash API has the other core poll in a busy loop until the operation completes. esp-storage 0.5.0 leaves this to the caller."
  consequence: "kernel/src/arch/xtensa/quiesce.rs provides with_other_core_held(f): it masks interrupts, asks the other core to hold, waits for the answer, runs f and releases it. The other core answers from a level-1 software interrupt (Software2 for core 0, Software3 for core 1) or from poll(), which SpinLock::lock calls before and while waiting. Polling is required, because the requester usually holds a kernel Mutex and a core waiting for that Mutex has interrupts masked. The hold loop is in .rwtext and uses only registers. Three rules follow: every flash operation and both cache flushes go through it; f must not take a kernel Mutex, which the held core may own; and esp-hal's critical_section must not be held while calling it or while waiting for a kernel lock, because neither of those waits polls. Code that holds a lock for long with interrupts masked should call poll() itself, as co5300::stream_scaled does per chunk. /proc/stat reports core_holds and core_hold_wait_max_us. tools/tests/flash_guard_tests.py holds the source to this shape."
  sources:
    - "ESP-IDF v5.3.1 docs/en/api-reference/peripherals/spi_flash/spi_flash_concurrency.rst: When the Caches Are Disabled"
    - "kernel/src/arch/xtensa/quiesce.rs: with_other_core_held, poll, hold"
    - "kernel/src/drivers/flash.rs, kernel/src/mm/psram_exec.rs: callers"
    - "Measurement on this watch 2026-12-16 (core-log entry 50), tools/smp_stress.py"
  verification: "Unguarded, a loop of `export A=1`, which appends to the shell history in flash, faulted after 49 and after 203 commands; in the second case both cores took an IllegalInstruction at the same valid PC. Stopping the other core with CpuControl::park_core around flash operations alone passed about 11,100 such commands, but program launches while gbc drew still failed after 11, 741, 2,441 and 3,041. JTAG on the 2,441 failure showed the first fault as an IllegalInstruction on core 1 at 0x420107c1 in co5300::dma_half_duplex, with the code there reading back identical to the image. That build also flushed the caches without holding the other core, so the measurements do not separate that from the arbitrary stop point as the cause. With the hold used for both, 10,000 launches with gbc drawing and 10,000 `export` commands completed with no fault. The longest wait for the other core read after boot was 109 us; it was not read under load."

- record_id: API-024
  kind: EXTERNAL
  topic_id: API
  title: "A task being switched away from still occupies its stack after the scheduler lock is released"
  status: INFERRED
  verified_date: 2026-12-16
  statement: "xtensa-lx-rt's exception exit runs on the stack of the task that was interrupted: window spills and the return through the handler use it until .RestoreContext loads the next task's frame and executes rfe. On one core nothing else can run in that interval. On two cores the other core can take the scheduler lock as soon as it is released and dispatch that task, or reap it and free its stack, while it is still in use."
  consequence: "Scheduler::leaving in kernel/src/scheduler/mod.rs records, per core, the task that core last switched away from. preempt_switch sets it on a switch and clears it when the same core next enters, by which time it is on another stack. reap_zombies_except does not free a task listed there, and policy::next_ready does not give it to the other core."
  sources:
    - "vendor/xtensa-lx-rt/src/exception/asm.rs: .RestoreContext and the interrupt return path"
    - "kernel/src/scheduler/mod.rs: preempt_switch, leaving, reap_zombies_except"
    - "kernel/src/scheduler/policy.rs: next_ready"
  verification: "Inferred from the code path; no capture shows this race happening. The stress runs recorded in API-023 passed with the rule in place, but that does not isolate it."

- record_id: API-025
  kind: EXTERNAL
  topic_id: API
  title: "esp-hal 0.23.1's blocking I2C FIFO waits are unbounded, so an unanswered read hangs the caller with interrupts masked"
  status: VERIFIED
  verified_date: 2026-12-16
  statement: "In esp-hal 0.23.1 src/i2c/master/mod.rs, read_all_from_fifo_blocking spins until the RX FIFO read and write addresses differ and write_remaining_tx_fifo_blocking spins on the TX FIFO watermark bit; neither loop has a timeout. If a slave acknowledges its address and then supplies no data, the caller never returns, and because the kernel's I2C Mutex masks interrupts for the whole transaction the heartbeat task cannot feed the RTC watchdog and the board resets."
  consequence: "The kernel vendors esp-hal 0.23.1 at vendor/esp-hal through [patch.crates-io] with both blocking waits bounded at I2C_FIFO_TIMEOUT_US = 10 ms; on expiry the peripheral is reset and Error::Timeout returned. This lets the touch task poll the controller every 20 ms while a finger is down without a missed response wedging the board, and bounds every other blocking I2C user on the shared bus."
  sources:
    - "esp-hal 0.23.1 src/i2c/master/mod.rs: read_all_from_fifo_blocking, write_remaining_tx_fifo_blocking, check_errors, reset"
    - "vendor/esp-hal/src/i2c/master/mod.rs: I2C_FIFO_TIMEOUT_US and the bounded waits"
    - "Cargo.toml: [patch.crates-io] esp-hal path"
    - "Measurement on the watch 2026-12-16 (core-log entry 58): rapid A taps with 20 ms touch polling reset the board as RTC Watchdog Reset"
  verification: "Observed on the watch 2026-12-16: after the touch task began polling every 20 ms while pressed, rapid A taps froze the board and the subsequent boot reported Boot reset reason: RTC Watchdog Reset; with the vendored bounded waits flashed, the operator repeated rapid A taps and reported `pass. works good`."

- record_id: API-026
  kind: EXTERNAL
  topic_id: API
  title: "A process's file descriptors close at exit, before the parent reaps it"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "POSIX.1-2017 _exit() specifies that all of the file descriptors, directory streams, conversion descriptors and message catalog descriptors open in the calling process are closed as part of process termination, which precedes the parent obtaining the status through wait. Linux implements this in kernel/exit.c do_exit(), which calls exit_files() before exit_notify() signals the parent. A pipe reader therefore sees end of file once every writer has exited, whether or not those writers have been reaped, and the popen and command-substitution pattern of reading a child's output to EOF before calling waitpid is safe."
  consequence: "This kernel released a process's fd table only in release_resources at reap, so an exited child kept its copy of a pipe's write end until its parent called waitpid; a parent reading that pipe to EOF first never saw EOF, and the shell's $(...) deadlocked with the child sitting Zombie. Shell pipelines had escaped it only because run_stages reaps the stages in order. scheduler::process::close_files_at_exit now calls vfs::cleanup_process_fds from both exit paths, sys_exit and terminate_current_on_fault, after the process is marked Zombie and before the parent is woken; the image slot, heap and frame-sender slot still wait for the reap because the zombie's task is still on its stack, and the reap-time cleanup_process_fds finds the table gone and returns."
  sources:
    - "POSIX.1-2017 (IEEE Std 1003.1-2017), System Interfaces, _Exit/_exit: consequences of process termination"
    - "Linux kernel/exit.c: do_exit, exit_files, exit_notify"
    - "kernel/src/scheduler/process.rs: close_files_at_exit, terminate_current_on_fault, release_resources; kernel/src/syscall/handler.rs: sys_exit; kernel/src/vfs/mod.rs: cleanup_process_fds"
    - "Measurement on this watch 2026-12-22 (core-log entry 13 in the rolled-over log)"
  verification: "Reproduced and cured on this watch 2026-12-22 (core-log entry 13 in the rolled-over log): with fds closed at reap, `echo $(echo hello)` on the serial console hung with the parent shell (pid 13) blocked on the pipe and its `sh -c` child (pid 14) in State Zombie per /proc/14/status; with fds closed at exit the same command printed `hello`, `echo hi | cat` still reached end of file, and six SSH sessions with a pty in a row all ran against a pool of four ptys."

- record_id: API-027
  kind: EXTERNAL
  topic_id: API
  title: "Terminal foreground groups, console graphics mode and shell job control, as the model for glass ownership"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "POSIX tcsetpgrp sets the foreground process group of a terminal to a group in the caller's session, and only that group receives the terminal's interrupt characters. Linux TIOCSCTTY makes a terminal the controlling terminal of a calling session leader (taking one held by another session needs arg 1 and CAP_SYS_ADMIN) and sets the terminal's foreground group to the caller's group. Linux KDSETMODE with KD_GRAPHICS tells the console to stop drawing on that virtual terminal until KD_TEXT, which is how a display server owns the screen. POSIX sh's -m option runs each job in its own process group, and shells enable it by default only when interactive (the bash manual: on by default for interactive shells), so a non-interactive script's commands run in the script's own group."
  consequence: "kernel/src/drivers/glass.rs makes seat0's foreground process group the glass owner: a graphics request (GLASS_GRAPHICS, DEV-023) is honoured for a member of that group, the most recent holder is shown, a dead foreground group falls back to the console and a live one without graphics keeps the last frame. GLASS_SETCTTY (0x4B01 on /dev/glass, root only) is setsid plus TIOCSCTTY on the seat and is what the Launcher calls at startup. A root process from another session taking the glass is the chvt/openvt case. userland/apps/src/bin/sh.rs does setpgid and tcsetpgrp only in its interactive loop, so gbc-menu's picker and game stay in the Launcher's foreground group."
  sources:
    - "POSIX.1-2017 (IEEE Std 1003.1-2017), System Interfaces: tcsetpgrp; Shell and Utilities: set -m, 2.11 Job Control"
    - "Linux man-pages ioctl_tty(2): TIOCSCTTY; ioctl_console(2): KDSETMODE, KD_TEXT, KD_GRAPHICS; drivers/tty/tty_jobctrl.c: tiocsctty, __proc_set_tty"
    - "GNU Bash Reference Manual, The Set Builtin: -m monitor mode"
    - "kernel/src/drivers/glass.rs: request, compute, reconcile, setctty; kernel/src/session.rs: SessionChannel::set_fg_pgid, NEXT_ID; userland/apps/src/bin/sh.rs: JOB_CONTROL, run_capture; userland/apps/src/bin/launcher.rs: GLASS_SETCTTY"
    - "Measurement on this watch 2026-12-22 (core-log entry 15 in the rolled-over log)"
  verification: "Confirmed on this watch 2026-12-22 (core-log entry 15 in the rolled-over log): /dev/glass showed the Launcher as seat0's foreground group and graphics owner at boot; a root files started from the serial console took the glass and returned it to the Launcher when killed; a non-root SSH login was refused; quitting the Launcher returned the console, and the operator passed Files and two gbc-menu games from the Launcher."

- record_id: API-028
  kind: EXTERNAL
  topic_id: API
  title: "The Linux evdev input_event format, as the model for the glass owner's input device"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "A Linux evdev node (/dev/input/eventN) is read as a stream of struct input_event records: a struct timeval, then u16 type, u16 code and s32 value, 16 bytes on a 32-bit ABI. Events are grouped into packets ended by EV_SYN SYN_REPORT. A key or button is EV_KEY with value 1 for press, 0 for release and 2 for autorepeat, and its code comes from include/uapi/linux/input-event-codes.h (KEY_ESC 1, KEY_BACKSPACE 14, KEY_TAB 15, KEY_ENTER 28, KEY_UP 103, KEY_PAGEUP 104, KEY_LEFT 105, KEY_RIGHT 106, KEY_DOWN 108, KEY_PAGEDOWN 109, KEY_POWER 116, BTN_TOUCH 0x14a). A single-touch device reports the contact position as EV_ABS ABS_X and ABS_Y and contact as EV_KEY BTN_TOUCH 1 on touch-down and 0 on lift, sending ABS_X/ABS_Y only when they change. When a client's buffer overflows the kernel drops the queued events and sends EV_SYN SYN_DROPPED, after which the client must resynchronise its state. A non-blocking read returns EAGAIN when no event is queued, and a client waits with poll or select."
  consequence: "kernel/src/drivers/input.rs serves /dev/input/event0 in this format to the process that owns the glass with graphics, from one 64-event queue that glass::reconcile empties whenever the owner changes and that is replaced by a single SYN_DROPPED on overflow. kernel/src/drivers/touch.rs sends a press on a shown margin slot as EV_KEY with the code from the owner's layout, value 1 then 0 at release, and a framebuffer touch as ABS_X, ABS_Y and BTN_TOUCH, with ABS moves while the finger stays down and BTN_TOUCH 0 at lift; a release after the owner changed is not sent. kernel/src/drivers/button.rs sends the power key as KEY_POWER to a layout owner. This kernel has no poll for devices yet, so read never blocks and INPUT_IOC_WAIT (0x4501, a timeout in milliseconds) sleeps on EVENT_INPUT and returns the queued count. The layout itself is a #[repr(C)] array of thirteen 12-byte slots (u16 code, u16 flags with SLOT_SHOWN 1, SLOT_ARROW 2 and SLOT_ACCENT 4, and an 8-byte label) set with GLASS_SET_LAYOUT (0x4B03) on /dev/glass, kept per holder and repainted by the kernel on every handoff; userland/apps/src/glass_input.rs is the shared client used by userland/apps/src/bin/launcher.rs and userland/apps/src/bin/files.rs."
  sources:
    - "Linux Documentation/input/input.rst (struct input_event) and Documentation/input/event-codes.rst (EV_SYN, SYN_REPORT, SYN_DROPPED, EV_KEY values, BTN_TOUCH, single-touch ABS_X/ABS_Y)"
    - "Linux include/uapi/linux/input.h and include/uapi/linux/input-event-codes.h"
    - "kernel/src/drivers/input.rs: push_group, key, touch_down, touch_move, touch_up, clear, INPUT_IOC_WAIT; kernel/src/drivers/margins_geom.rs: Slot, Layout, slot_at, fb_clamp, the EV_ and KEY_ constants; kernel/src/drivers/glass.rs: GLASS_GRAPHICS, GLASS_SET_LAYOUT, slot_code, reconcile; kernel/src/drivers/touch.rs: EvGesture, EvEmit; kernel/src/drivers/margins.rs: paint_layout"
    - "tools/tests/margin_host/main.rs: case_layout_slots"
    - "Measurement on this watch 2026-12-22 (core-log entry 16 in the rolled-over log)"
  verification: "Confirmed on this watch 2026-12-22 (core-log entry 16 in the rolled-over log): the Launcher held graphics as kind gfx with /dev/input/event0 present; its margin keys paged and scrolled the grid and icon taps launched Files and gbc-menu; Files navigated with the layout keys and quit on the power key; a root files started from the serial console took the glass while an SSH session stayed connected and returned it to the Launcher when killed; a non-root SSH files was refused; and the operator reported `works great. pass`."

- record_id: API-029
  kind: EXTERNAL
  topic_id: API
  title: "POSIX execve and environ, the shell's export, and Linux binfmt_script, as the model for starting programs"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "POSIX execve(path, argv, envp) gives the new program its arguments and its environment as two NULL-terminated arrays of strings, envp holding NAME=value entries that the program sees as environ and reads with getenv; nothing else of the caller's variables reaches it. In the System V process start-up layout the environment array follows argv's NULL. The POSIX shell keeps variables local to itself until export marks them, passes only exported variables to the commands it runs, runs $(...) in a subshell environment that sees every variable, and gives a script $0, the positional parameters $1.., $#, $* and $@, and shift. Linux binfmt_script runs a file whose first two bytes are #! by reading the first line for the interpreter path and at most one optional argument (the rest of the line, trimmed, as a single word), then running the interpreter with argv [interpreter, optional argument, script path, original argv[1..]] and the same envp; the line is read from a fixed-size buffer (BINPRM_BUF_SIZE, 256 bytes)."
  consequence: "Syscall 6 (spawn) takes envp as its fourth argument, 0 meaning an empty environment, and kernel/src/fs/elf.rs write_args lays out [argc][argv][NULL][envp][NULL][strings] at the top of the child's 16 KB data slot, refusing a blob that would reach the image's own data. kernel/src/fs/exec.rs prepare reads up to SHEBANG_MAX (128) bytes and, for a #! file, loads the interpreter instead; the interpreter must be an ELF, so a script naming a script is refused, and a #! line longer than 128 bytes is refused rather than truncated. sys_spawn and the kernel fallback shell's spawn_child both start programs through prepare. libc's _start keeps the blob so environ, env_entry and getenv work; libc::spawn passes the caller's own environment and spawn_env an explicit one. /bin/sh stores each variable as NAME=value with an exported flag, passes only exported ones to children, and imports its environment at start, reading /etc/profile instead when that is empty, so login shells on the panel, serial, SSH and rnsh no longer share variables through a file. Because /bin/sh cannot fork, $(...) runs a new sh that is handed every variable, exported or not, and the shell's positional parameters; and \"$@\" is joined like \"$*\" because the shell has no word list. A child cannot change its parent's environment, so the /bin/export program was retired and the kernel deletes a leftover /bin/export at boot."
  sources:
    - "POSIX.1-2017 (The Open Group Base Specifications Issue 7): exec (execve, environ), getenv, Shell Command Language 2.5 Parameters and Variables, 2.12 Shell Execution Environment, export, shift"
    - "System V Application Binary Interface, process initialization: argc, argv, NULL, envp, NULL on the initial stack"
    - "Linux fs/binfmt_script.c (load_script) and include/uapi/linux/binfmts.h (BINPRM_BUF_SIZE)"
    - "kernel/src/fs/exec_args.rs: parse_shebang, SHEBANG_MAX, blob_len, write_blob; kernel/src/fs/exec.rs: prepare; kernel/src/fs/elf.rs: write_args; kernel/src/syscall/handler.rs: sys_spawn, user_argv; kernel/src/shell/commands/mod.rs: spawn_child; kernel/src/main.rs: RETIRED_BINARIES, install_userland"
    - "userland/libc/src/lib.rs: _start, __libc_start, environ, env_entry, getenv, spawn, spawn_env; userland/apps/src/bin/sh.rs: env_set, env_export, build_envp, init_env, run_capture, pos, pos_count, set_positional; userland/apps/src/bin/env.rs; userland/apps/src/bin/printenv.rs"
    - "tools/tests/exec_args_host/main.rs: case_shebang, case_blob"
    - "Measurement on this watch 2026-12-22 (core-log entry 19 in the rolled-over log)"
  verification: "Confirmed on this watch 2026-12-22 (core-log entry 19 in the rolled-over log): on the serial console `sh -c 'echo [$1] [$#] [$0]' x a b` printed `[a] [2] [x]`; after `export FOO=1` and `BAR=2`, `printenv FOO` printed 1 while `printenv BAR` failed, `env BAZ=3 printenv BAZ` printed 3 and `$(printenv BAR)` printed 2; a #!/bin/sh script in /tmp started by name printed its $0, $1, $2, $# and, after shift, $1 and $*; /bin/export was gone after the reflash; over SSH the serial shell's FOO was absent, USER and HOME were the account's, an exported variable reached `sh -c` while an unexported one did not; and the Launcher's GBC icon starts /bin/gbc-menu by name."

- record_id: API-030
  kind: EXTERNAL
  topic_id: API
  title: "freedesktop desktop entries, mimeapps.list, mime.types and the icon theme, as the model for opening files and building the app grid"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "The freedesktop Desktop Entry Specification describes an application in a key=value file whose [Desktop Entry] group holds Type, Name, Exec, MimeType and NoDisplay. The Exec value is split into arguments, double quotes grouping one argument and a backslash inside them escaping a double quote, backtick, dollar sign or backslash; the field codes %f and %F stand for files, %u and %U for URLs, %% is a literal percent sign, and the deprecated or unused codes are removed. The MIME Applications Associations specification names the default application for a type in the [Default Applications] group of mimeapps.list as a semicolon-separated list of desktop-file ids, tried in order until one is installed, with the user's $XDG_CONFIG_HOME/mimeapps.list (~/.config) read before the system's $XDG_CONFIG_DIRS/mimeapps.list (/etc/xdg) and the distribution's $XDG_DATA_DIRS/applications/mimeapps.list. A directory has the type inode/directory, and /etc/mime.types lists one MIME type per line followed by its file extensions. xdg-utils' xdg-open exits 1 for a usage error, 2 when the file does not exist, 3 when no tool for the action is found and 4 when the action fails. The Desktop Entry Specification also gives an entry its Icon key, an icon name looked up through the Icon Theme Specification, whose fallback theme hicolor keeps fixed-size application icons under $XDG_DATA_DIRS/icons/hicolor/<size>x<size>/apps/<name>.<ext> with the extensions png, svg and xpm; Hidden=true means the entry is treated as deleted and NoDisplay=true that it is not shown in menus; and an Exec field code with no file to expand is removed."
  consequence: "userland/apps/src/xdg.rs implements the mime.types lookup by extension without regard to ASCII case, the INI group and key lookup, the default-application list and Exec splitting with field-code expansion; xdg-open (userland/apps/src/bin/xdg-open.rs) uses it, reads only /usr/share/applications for desktop files, does not fall back to MimeType keys or a mimeinfo.cache when no default is named, types an unknown extension as application/octet-stream, resolves the program through $PATH, starts it with the caller's environment and waits, so a graphics application takes the glass from its caller and returns it on exit. Files runs xdg-open on Enter outside --pick through Glass::run in userland/apps/src/glass_input.rs, the same start-wait-reclaim the Launcher uses. The image's data files are kept in userland/share/ at the paths they mirror; kernel/build.rs embeds them as USERLAND_SHARE and kernel/src/main.rs install_share installs them at boot through install_file, the verified write and read-back that /bin uses, replacing a copy that differs, so local choices belong in /etc/xdg/mimeapps.list or ~/.config/mimeapps.list, which the image never writes. The image installs /etc/mime.types (gb, gbc), gbc.desktop (Exec=gbc %f, the Game Boy ROM types, NoDisplay), files.desktop (Exec=files %f, inode/directory, Icon=folder) and the default mimeapps.list. The Launcher (userland/apps/src/bin/launcher.rs load_apps) builds its grid from the same directory: every entry with Type=Application and a Name, and without NoDisplay=true or Hidden=true, is an icon labelled with its Name in capitals, and its Icon name is read from /usr/share/icons/hicolor/64x64/apps/<name>.pgm, deviating from the specification's PNG/SVG/XPM with an 8-bit binary PGM coverage map so the watch needs no decoder, rounded to four tint levels; tools/launcher_icons.py renders those files from the vendored Tabler SVGs named by the Icon keys and checks them with --check. The order is the project's own launcher.order, not part of any freedesktop specification: one desktop-file id per line from /etc/xdg/launcher.order if it exists, else /usr/share/applications/launcher.order, listed ids first with duplicates and uninstalled ids skipped, then the rest sorted by lowercase Name and id (userland/apps/src/launcher_apps.rs grid_order); the image never writes the /etc/xdg copy. A tap runs the entry's Exec with field codes removed through Glass::run, and an entry without Exec does nothing; the image carries gbc-menu.desktop (Exec=gbc-menu) and 34 placeholder entries without Exec, marked X-Espresso-Placeholder=true, giving the same 36 icons in the same order as the former built-in table."
  sources:
    - "freedesktop.org Desktop Entry Specification 1.5: Recognized desktop entry keys, The Exec key (quoting and field codes)"
    - "freedesktop.org Association between MIME types and applications (MIME Applications Associations) 1.0.1: File name and location, Default Application"
    - "freedesktop.org shared-mime-info: inode/directory, application/x-gameboy-rom, application/x-gameboy-color-rom"
    - "xdg-utils xdg-open(1): EXIT CODES"
    - "freedesktop.org Desktop Entry Specification 1.5: Recognized desktop entry keys (Icon, Hidden, NoDisplay); Icon Theme Specification 0.13: Directory Layout, Icon Lookup (hicolor fallback)"
    - "userland/apps/src/bin/launcher.rs: load_apps, load_icon, run_app; userland/apps/src/launcher_apps.rs: parse_pgm, coverage_level, grid_order; userland/share/usr/share/applications/launcher.order; userland/share/usr/share/icons/hicolor/64x64/apps/; tools/launcher_icons.py"
    - "tools/tests/launcher_apps_host/main.rs: pgm, level, order cases; tools/tests/launcher_icons_tests.py"
    - "userland/apps/src/xdg.rs: mime_for_name, ini_value, default_apps, desktop_key, expand_exec; userland/apps/src/bin/xdg-open.rs: find_exec, resolve, main; userland/apps/src/bin/files.rs: open_with_default, State::reload; userland/apps/src/glass_input.rs: Glass::run"
    - "kernel/build.rs: USERLAND_SHARE; kernel/src/main.rs: install_file, install_share; userland/share/"
    - "tools/tests/xdg_host/main.rs: case_mime, case_list, case_desktop, case_exec"
    - "Measurement on this watch 2026-12-22 (core-log entries 20 and 21 in the rolled-over log)"
  verification: "Confirmed on this watch 2026-12-22 (core-log entry 20 in the rolled-over log): /usr/share/applications held files.desktop, gbc.desktop and mimeapps.list and /etc/mime.types was installed; xdg-open exited 2 for a missing file, 3 with `no application for application/octet-stream` for a .zip and 1 with no argument; with a temporary echo.desktop named in /etc/xdg/mimeapps.list for inode/directory, `xdg-open /tmp` printed `opened /tmp`, showing the override read first and %f expanded; `xdg-open` on a .gbc ROM from the root serial shell started gbc, which took the glass, and stopping gbc returned it to the Launcher; and the operator opened a ROM from Files launched by the Launcher, returned to Files on quitting the game and reported `works great. pass`. Revised 2026-12-22 (core-log entry 21): added the Icon key, the hicolor icon theme with this project's PGM deviation, Hidden, removal of field codes with no file, and the Launcher's grid and launcher.order; on the watch /usr/share/icons/hicolor/64x64/apps held 36 icons, the rendered PGMs rounded to the former built-in masks with all 147,456 pixels identical, a /etc/xdg/launcher.order listing about.desktop and gbc-menu.desktop put ABOUT and GBC first with the rest by name, GBC and FILES started from that grid, a placeholder tap did nothing, and the operator reported `works perfect. pass`."

- record_id: API-031
  kind: PROTOCOL
  topic_id: API
  title: "/dev/ble0 hands programs the controller state and the seen-device list as fixed binary records, and the watch's advertising does not reach the air"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "BLE_INFO (ioctl 19) copies a 24-byte record into the caller's BleTextReq { buf, len } buffer and returns the bytes copied: layout version 1, the ble_hci step number, flag bits (enabled 0x01, linked 0x04, encrypted 0x08, remembered 0x10, scanning 0x20, watching 0x40, ATT ready 0x80; bit 1 unused), the seen count, the last disconnect reason, the link handle, the peer address and the remembered device address (least significant octet first). BLE_SEEN_LIST (ioctl 20) copies up to eight 32-byte records, one per remembered advertiser, and returns the number of whole records: slot, RSSI in dBm, name length, address and up to 20 name bytes. A zero argument is refused, since a binary record has no console form."
  consequence: "The layouts and ioctl numbers live in kernel/src/drivers/ble_abi.rs, which the kernel compiles and userland includes by path, so encoder and decoder cannot drift; tools/tests/ble_abi_host pins every byte offset. The slot in a seen record is the index BLE_CONNECT_INDEX takes, so a program connects to exactly the row it shows. BLE_INFO reads only counters and brief mutexes and reports the remembered address from KNOWN_KBD in RAM rather than the stored bond, whose read goes to flash, so a program may poll it; BLE_FORGET clears both together. Advertising is deliberately absent from the record: drivers::ble::start_advertising writes LE Set Advertising Parameters, Data and Enable, and its ADVERTISING flag turns on, but the watch never appears to a host scan, by name or by address, even with the watch's own scanning stopped. Its advertising data also declares 14 significant bytes where the flags and the EspressoOS name need 15, cutting the name's last byte. The watch acts only as a central and has no GATT server, so a connection made to it would serve nothing; advertising stays out of the settings app until something on the watch serves incoming connections."
  sources:
    - "kernel/src/drivers/ble_abi.rs: BleInfo, SeenRecord, format_addr; kernel/src/drivers/ble.rs: ioctl, emit_bytes, start_advertising; kernel/src/drivers/ble_hci.rs: info, seen_records, known_keyboard"
    - "userland/apps/src/bin/ble.rs: show_info, show_list"
    - "tools/tests/ble_abi_host/main.rs: info, seen, addr cases"
    - "Bluetooth Core 5.x Vol 4 Part E 7.8.5, 7.8.7 and 7.8.9: LE Set Advertising Parameters, Data and Enable"
    - "Measurement on this watch 2026-12-22 (core-log entry 24), with bluetoothctl scan on the bench host"
  verification: "Confirmed on this watch 2026-12-22 (core-log entry 24): after flashing, ble info over SSH reported the controller enabled and watching for the K06 with the remembered address D1:14:38:F6:3A:FF and 8 devices seen, and ble list printed the 8 records with slot, address, RSSI and name, matching ble seen. With ble advertise issued, with and without the watch's scanning stopped, bluetoothctl scan on the bench host saw nearby devices including the same ET-2800 printer but never EspressoOS or the watch's address 80:45:6B:46:DF:56. The operator's own test of ble info and ble list is pending."

- record_id: DEV-007
  kind: DEVICE
  topic_id: DEV
  title: "The display primitive is a 320x400 RGB565 framebuffer in PSRAM, presented on demand"
  status: VERIFIED
  verified_date: 2026-12-14
  statement: "kernel/src/drivers/fb.rs owns one 256000-byte RGB565 frame, allocated from the heap at boot so it lands in PSRAM rather than in the 512 KiB of internal DRAM, and exposes it as /dev/fb0 for byte-offset read and write. Two ioctls matter to a client: FBIO_GET_VSCREENINFO returns (width << 16) | height, and FBIO_PRESENT sends the frame to the panel through kernel/src/drivers/co5300.rs, which writes the 320x400 window (or a requested band) and streams the payload four lanes at a time at 80 MHz using DMA in 25 KB chunks staged through a DRAM buffer with 32-bit word copies, following the framing DEV-002 records. FBIO_MAP writes an FbMap struct (addr, width, height, stride) to a validated user pointer so a drawing client can write the PSRAM frame directly, and FBIO_PRESENT_BAND pushes one horizontal band; the panel is never refreshed on a timer."
  consequence: "This is the layer every drawing client is meant to share. A console wants cells and a scroll region; a watch face and an emulator want pixels and no notion of a cell at all. Putting the framebuffer underneath both means neither has to know the panel's wire protocol, and the kernel's own boot pattern is just another client of the same surface. Presenting takes 18 ms for the full 250 KiB, about 55 frames per second, down from 32 to 33 ms at 40 MHz, 43 to 44 ms with the old FIFO loop, and seconds for the bit-banged bring-up that preceded it. DMA is staged through a 25 KB DRAM buffer with 32-bit word copies because a direct DMA from the PSRAM framebuffer hangs on this board, and the panel and PSRAM both run at 80 MHz. The frame is shared with userland through FBIO_MAP, so a drawing client writes PSRAM directly with no copy and presents only the band it changed; a full-frame write through the write fallback is 400 row writes of 640 bytes and measured 50 ms from userland."
  sources:
    - "kernel/src/drivers/fb.rs: the frame, the device, and the ioctl set"
    - "kernel/src/drivers/co5300.rs: present, present_band, with_panel, Panel and the DMA transfer helper"
    - "kernel/src/main.rs: the boot path that initialises SPI3, DMA_CH0, brings the panel up and presents the bands"
    - "userland/apps/src/bin/fbtest.rs: a client that queries, draws 400 rows and presents"
    - "userland/apps/src/bin/fbanim.rs: mapped-framebuffer moving-block benchmark using FBIO_PRESENT_BAND"
    - "Measurement on this bench 2026-12-13 (core-log entry 41); DMA path measured 2026-12-14 (core-log entry 78); shared map measured 2026-12-14 (core-log entry 80)"
  verification: "Measured on the watch. The boot log reports the frame presented from the framebuffer, 320x400 and 250 KiB, in 43 ms, and the same path driven from userland by fbtest reports 400 rows drawn in 50 ms and presented in 44 ms. The buffer's contents were checked by reading it back through /dev/fb0 at the centre of each of the six bands: f800, 07e0, 001f, ffff, 0000 and 8410, in that order, which is the intended red, green, blue, white, black and grey. Presenting is on demand, so idling is unaffected: with the panel up and a frame already on it the board still sits at 96.5% of ticks on the idle task with sched_repaired at 0. Revised 2026-12-14 (core-log entry 78): the present path now uses DMA (GDMA channel 0, 16 KB chunks staged in DRAM) and fbtest reports 400 rows drawn in 54 to 56 ms and presented in 32 to 33 ms. A direct DmaTxBuf over the PSRAM framebuffer hung in the first DMA completion wait on this board, even at 4000-byte single-descriptor chunks and with 64-byte burst config and alignment; staging through DRAM completed for all 16 chunks and reached the shell. Revised 2026-12-14 (core-log entry 80): FBIO_MAP and FBIO_PRESENT_BAND were added; fbanim printed mapped=true at address 0x3c4b0b00 and measured 60 frames in 99 ms (~606 fps) and 300 frames in 471 ms (~636 fps) for a moving 32x32 block presented as a 32-row band, while fbdraw dropped from 105 to 56 ms to draw and fbtest still presented in 32 to 33 ms. Revised 2026-12-15 (core-log entry 34): the panel SPI clock was raised from 40 to 80 MHz, DMA chunks from 16 to 32 KB, command and address are folded into the first pixel chunk, the DRAM stage copy uses 32-bit word moves, and PSRAM was configured at 80 MHz (160 MHz core, 80 MHz flash); fbtest reports 400 rows drawn in 30 ms and presented in 18 ms, fbdraw reports 29 ms draw and 18 ms present, fbanim reports 120 frames in 122 ms (~983 fps), and an instrumented full frame split as 10.7 ms copy plus 6.5 ms DMA. A 120 MHz PSRAM attempt crashed on the instruction-bus self-test and was not kept."

- record_id: DEV-008
  kind: DEVICE
  topic_id: DEV
  title: "The drawing layer is embedded-graphics over /dev/fb0, and the copy into the frame costs more than the bus"
  status: VERIFIED
  verified_date: 2026-12-14
  statement: "userland/libfb turns /dev/fb0 into an embedded-graphics DrawTarget, so programs draw with rectangles, lines, circles, arcs, triangles, polylines and monospace fonts without implementing any of them or knowing the panel exists. embedded-graphics 0.8 with default-features = false is no_std and needs no allocator; it builds and links for xtensa-esp32s3-none-elf and adds about 2 KB to a binary that uses it. Fb::open asks FBIO_MAP for the frame's direct PSRAM address and, when mapped, writes pixels there with no syscall or copy; the untouched run coalescing and row writes remain as the fallback path. present_band(y, h) pushes one horizontal band through FBIO_PRESENT_BAND."
  consequence: "Measured rather than reasoned, and the result overturns the obvious optimisation order. Before the shared mapping, a full-screen clear was 400 row writes and took 49 ms, ~22 us per write syscall and ~95 us for a 640-byte write, with the copy into the framebuffer running at roughly 8.6 MB/s and dominating; with FBIO_MAP, libfb writes the PSRAM frame directly and fbdraw's full scene dropped from 105 to 56 ms. Presenting the whole 250 KiB frame over SPI with DMA takes 18 ms at 80 MHz panel and PSRAM clocks (down from 32 to 33 ms at 40 MHz, staging through a 32 KB DRAM buffer because direct PSRAM DMA hangs on this board), and FBIO_PRESENT_BAND pushes a band; fbanim, a moving 32x32 block in a fixed 32-row band, measured about 983 fps. Two smaller facts remain from the write-path numbers: a client should never clear a full screen it is about to paint over, and the seek elision in libfb matters only once the tracked offset is updated from the return of write."
  sources:
    - "userland/libfb/src/lib.rs: the DrawTarget impl, FBIO_MAP and FBIO_PRESENT_BAND, RUN_PX, position and the two write helpers"
    - "userland/apps/src/bin/fbdraw.rs: the scene and the bench subcommand"
    - "userland/apps/src/bin/fbanim.rs: the mapped-framebuffer animation benchmark"
    - "userland/Cargo.toml and userland/apps/Cargo.toml: the dependency, with default-features off"
    - "kernel/build.rs: libfb, fbdraw and fbanim registered, since userland binaries are listed explicitly"
    - "Measurement on this bench 2026-12-13 (core-log entry 42); shared mapping measured 2026-12-14 (core-log entry 80)"
  verification: "Established on the glass and in the numbers. Pixels were read back at five chosen points and matched the scene exactly: the background band read 0841, the thin rectangle's stroke ffff, its empty interior 0000, the filled rectangle's body 001f, and a cyan line 07ff; a glyph row showed ffff strokes on the 0841 band, so text renders through draw_iter coalescing. fbdraw reports 105 ms to draw (clear 49, shapes 33, text 23) and 43 ms to present. The bench reports 400 x 640-byte writes at 38 ms and 400 x 8-byte writes at 9 ms. The host suite stayed at 619 passing. Revised 2026-12-14 (core-log entry 78): with the DMA present path fbtest reports 400 rows drawn in 54 to 56 ms and presented in 32 to 33 ms, and the host suite is 634 of 634. Revised 2026-12-14 (core-log entry 80): with FBIO_MAP the watch reports mapped=true and address 0x3c4b0b00; fbdraw's scene draw dropped to 56 ms (clear 34, shapes 18, text 4) with the present still 33 ms; fbanim measured 60 frames in 99 ms (~606 fps) and 300 frames in 471 ms (~636 fps) for a moving 32x32 block presented as a 32-row band. Revised 2026-12-15 (core-log entry 34): with the 80 MHz panel and PSRAM clocks, 32 KB DMA chunks, word staging copy and the command folded into the first chunk, fbdraw reports 29 ms draw (clear 17, shapes 9, text 3) and 18 ms present, fbanim reports 120 frames in 122 ms (~983 fps), and fbtest reports 30 ms draw and 18 ms present."

- record_id: DEV-009
  kind: DEVICE
  topic_id: DEV
  title: "The panel console is Lumen at one dot per pixel, 45x40 in the 320x400 window"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "kernel/src/drivers/panelterm.rs feeds the panel session's output bytes into a vt100::Parser sized to the framebuffer's 45x40 text grid with 64 rows of scrollback, and renders the parser's visible screen into the framebuffer through fb::draw_text_row_cp in Lumen at one font dot per pixel. vt100 supplies the standard terminal model -- cursor addressing (CUP), erase display/line (ED/EL), scrolling regions, alternate screen, SGR foreground and background colours, bold, dim, italic, underline, inverse and blink, plus wide-character cells -- and the renderer maps ANSI 16-colour, 6x6x6 cube and grayscale indices plus RGB to RGB565 (bold brightens the base eight). The crate is a locally patched copy in vendor/vt100 that adds blink tracking (SGR 5/6/25) to its Attributes and Cell. Each cell is drawn through fb::draw_text_row_cp_styled with its own foreground, background and flags: inverse swaps its foreground and background, underline draws the bottom pixel row in the effective foreground, hidden suppresses the glyph and underline, italic shears the upper half of the glyph one pixel right, dim halves the colour channels, blink hides the glyph on the off phase (the panel task wakes every 500 ms while any blinking cell is visible), and wide cells draw the glyph stretched over two cells with their background spanning both while the continuation cell is skipped. A redraw compares each visible row's codepoints, foreground, background and flags against a shadow of what was last composed, skips unchanged rows, and presents only the changed rows as a single windowed band through fb::present_band and co5300::present_band. A framebuffer generation counter, bumped by every kernel framebuffer mutation and by the FBIO_PRESENT and FBIO_PRESENT_BAND ioctls, invalidates the shadow whenever another client has changed and presented the frame, forcing a full repaint. The panel session's TC_WINSIZE answers 45x40 from fb::TEXT_COLS/TEXT_ROWS (it previously returned st7789's stale 24x30). It previously called st7789, which drove the other board's 172x320 panel on pins that are this panel's data lanes, so it drew nothing here; the redirect needed three call sites -- fill, draw_text_row_cp and draw_text_line -- plus a palette that no longer borrows ST7789's colour constants."
  consequence: "Three rules follow from the shape. A glyph resolves through drivers::font, never from a table directly: the two tables are not interchangeable, because Lumen is a 5x7 dot-matrix with a side bearing in columns 0 and 6 while font_box is full bleed so rules join between cells, and a lookup that knows only Lumen renders every frame character as '?'. The terminal model is the crate's, not this driver's: escape parsing, cursor movement, scrolling, alternate screen and scrolling regions are vt100's, and this file only translates its grid into framebuffer rows -- so a full-screen program emitting ESC[row;colH renders correctly, and the kernel no longer carries a hand-written CSI state machine. Incremental redraw is only safe while the framebuffer generation matches what the shadow was last presented against: a write from another client invalidates it and forces a full repaint, otherwise those rows would stay stale. All common SGR attributes are rendered per cell: bold, dim, italic, underline, inverse and blink, plus wide-character cells (drawn stretched across two columns with the continuation skipped). Hidden suppresses the glyph and underline; the cursor itself is not drawn."
  sources:
    - "kernel/src/drivers/panelterm.rs: Parser, redraw, feed, cell_cp, cell_colour and the WELCOME banner"
    - "kernel/Cargo.toml: vt100 0.18.1 with default-features = false"
    - "kernel/src/drivers/fb.rs: draw_text_row_cp, draw_text_line, TEXT_COLS and TEXT_ROWS"
    - "kernel/src/drivers/font.rs: the two-table codepoint lookup"
    - "vt100 0.18.1: Parser::new/process/screen, Screen::cell/cursor_position/scrollback_len/alternate_screen, Cell::contents/fgcolor/bold"
    - "Measurement on this bench 2026-12-13 (core-log entries 44 and 45); vt100 port 2026-12-14 (core-log entry 85)"
  verification: "Verified on the glass, which is the only admissible evidence for a write-only panel. The banner's frame was checked by dumping pixels rather than by looking: the top rule at y=5 and the bottom rule at y=85 are unbroken from column 3 rightward and the vertical rules are lit at consecutive rows, which a '?' fallback cannot produce because Lumen's side bearings leave columns 0 and 6 empty. The grid reports 45 cols x 40 rows at boot, and /proc/panel reports lit-pixel count, the first lit coordinate and a bitmask of which text rows contain ink, which is what distinguishes a black screen from text drawn in the wrong place. Revised 2026-12-14 (core-log entry 76): redraw is incremental -- a shadow row cache plus fb::present_band -- and measured on the watch: keystroke redraws 2-3 ms with one row drawn and 39 skipped per key (panel_rows_drawn/panel_rows_skipped and panel_present_bands added to /proc/panel), down from 78-123 ms; after fbtest wrote /dev/fb0 the next redraw detected the framebuffer generation mismatch, repainted all 40 rows (59 to 99 drawn, skipped unchanged) and restored the console. Revised 2026-12-14 (core-log entry 83): the active line is placed directly under the committed lines while short and only pinned to the bottom once the grid fills; the watch's /proc/panel screen dump after boot shows the banner rows then the shell heading and prompt immediately beneath them. Revised 2026-12-14 (core-log entry 85): panelterm now uses vt100::Parser for the screen model and the panel session reports 45x40 winsize; after flashing, the watch's /proc/panel screen dump showed the full banner, shell heading and prompt at cursor row 10 col 11, with panel_scrollback 0, panel_alt_screen no and panel_cursor fields reported. Revised 2026-12-14 (core-log entry 94): per-cell background, inverse and underline are rendered through fb::draw_text_row_cp_styled and tracked in the row shadow; the tui demo now exercises them (selected row black on green, underlined hint, reversed footer) and its emitted SGR sequences were confirmed on the serial console. Revised 2026-12-14 (core-log entry 96): italic, dim, blink and wide cells were added. A locally patched vt100 in vendor/vt100 adds SGR blink (5/6/25) to its Attrs and Cell; panelterm maps italic, dim, blink and is_wide/is_wide_continuation into fb flags, redraw handles the blink phase and schedules a wake while blinking cells exist, and fb::draw_text_row_cp_styled draws italic shear, dimmed colours, stretched wide glyphs with wide backgrounds and hidden/underline suppression. A new `tuidemo` showcase app (Block/Paragraph boxes, all attributes, 16/256/RGB colours, box/block glyphs, wide chars, animate bar) was added; run over the serial console it emitted SGR 2/3/4/5/7 and 38;5/38;2 sequences and wide UTF-8, and the indexed/RGB SGR bug in both ANSI backends (30;5/30;2 instead of 38;5/38;2) was fixed. Host suite 634/634, image 2889072 B sha256 ab36ee857e68c811d2c1a42c57bcd44004bf7753bb525093ce3deebf0e8b3b9d. Revised 2026-12-15 (core-log entry 40): FBIO_PRESENT_SCALED (0x4609, FbScaled) streams an integer-scaled user frame directly into the DMA staging buffer through co5300::present_scaled without touching the PSRAM framebuffer; gbc uses it with Rgb565Be at 32.4 ms/frame. Revised 2026-12-15 (core-log entry 41): gbc opts into the internal-SRAM pool via the second Heap-syscall argument (1 = internal, 0 = PSRAM), and libc prefer_internal_heap routes exact-size chunks there first, cutting gbc to about 30.4 ms/frame. Revised 2026-12-14 (core-log entry 87): a full-screen `tui` demo built on `ratatui-core` with a custom ANSI `Backend` runs on the console over the vt100-emulated panel, serial console and (via the same ANSI output) SSH and rnsh. `ratatui-widgets` was measured to overflow the 32 KB userland text slot by 75 KB, while `ratatui-core` alone fits (tui .text 24277 B, .rodata 31953 B); userland heap comes from the new `Heap` syscall (51) on the kernel PSRAM heap, the libc allocator is a first-fit heap backed by it (replacing the 32 KB static bump array), and the process's heap is freed on reap. Revised 2026-12-14 (core-log entry 92): `ratatui-widgets` now fits the 64 KB slots when the demo uses Block and Paragraph with manual rectangles and static text, omits Layout/Gauge/Vec and UI format!, draws the activity bar with block glyphs into the Buffer, and formats ANSI escapes into stack buffers; tui measures .text 46109 B and .rodata 32849 B."

- record_id: DEV-010
  kind: DEVICE
  topic_id: DEV
  title: "The K06 BLE keyboard needs a pairing host: unpaired it withholds input for about 45 s and refuses to reconnect; bonded it types within a second"
  status: VERIFIED
  verified_date: 2026-12-13
  statement: "The K06 in LE mode advertises as \"K06 BLE Keyboard\" only in pairing mode, and in that mode accepts a connection, GATT discovery and CCCD writes on an unencrypted link: HID service 0x0011..0x0034, six CCCDs with the first at 0x0016, keyboard reports on 0x001E, and an ATT MTU exchange answered with 23. With the host neither pairing nor encrypting, it then sends no input report for 45 to 47 s after the link comes up, whether or not keys are pressed. About 1 s after connecting it sends an L2CAP LE Connection Parameter Update Request (interval 8..16 x 1.25 ms, latency 4, timeout 2 s); about 40 s after connecting it sends a second (6..6, latency 44, 3 s); the first input report follows about 5 s later. Answering both requests and applying them with LE Connection Update, confirmed by LE Connection Update Complete, does not shorten the wait. Unanswered, the second request is repeated once a second. After the host goes away the keyboard advertises connectable ADV_IND at the address of its last link with a one-byte payload and no name in either the advert or the scan response, and a CONNECT_IND from this unbonded host is not answered: the link drops after about 350 ms with HCI reason 0x3E. Each new pairing gives it a new random static address, the second octet rising by one."
  consequence: "A host must pair with this keyboard before it is usable, and must bond to reconnect to it. drivers::smp pairs with LE legacy Just Works as soon as the link is up, before ATT discovery, the order TinyTang and BlueZ use; the K06 accepts that (responder IO NoInputNoOutput, AuthReq bonding only, 16-octet key, distributing its encryption key), sends its second parameter request as soon as setup is done instead of after 40 s, and sends keys as they are typed. The bond (LTK, EDIV, Rand) is kept as settings tag 2 (FLS-003); after a watch reset the keyboard advertises to this watch, is recognised by its stored address, and on LE Enable Encryption with the stored key starts sending keys before ATT has re-subscribed, because a bonded peer keeps its CCCD state. Matching by name cannot find it in reconnect mode, since it advertises nameless, so the stored address is the only match. The L2CAP signalling channel must still be answered (ble_hci::handle_signalling). Pairing it with another host gives it a new address and makes the stored key wrong: the stored key is then refused with 0x06 and dropped, and the keyboard must be put in pairing mode again. `ble status` reports the link itself -- handle, peer, encryption, ATT subscription and CCCD count, key counters and the watch counters -- so a connected keyboard reads as `state: connected` rather than `inactive` (core-log entry 62); `ble hci` shows smp_state and the pairing counters, and the variable-length diagnostic text from `ble att`, `ble hci`, `ble panel` and `ble seen` is copied into a caller-supplied `BleTextReq { buf, len }` user buffer through ioctls 14, 17, 16 and 10 respectively (returning the full length, with zero preserving the old console print), so those counters can be read over SSH and the panel instead of only the serial console (core-log entry 30). `ble forget` (ioctl `BLE_FORGET`, 18) erases the bond and the remembered address in the net task and disconnects, which returns the watch to its pre-pairing state; the name watch keeps running, so a keyboard put into pairing mode is found and paired afresh (core-log entry 61). With Wi-Fi up the name watch scans 300 ms out of every 5 s (6 percent radio duty, down from 1 s in 16 s) so a dropped keyboard is rediscovered within about 5 s instead of 16 s while keeping the same airtime budget (core-log entry 31)."
  sources:
    - "kernel/src/drivers/att.rs: the MTU, service search, characteristic discovery and CCCD subscription state machine"
    - "kernel/src/drivers/ble_hci.rs: the scan, connect and stored-address match, handle_signalling, and the [diag] trace"
    - "Bluetooth Core 5.x Vol 3 Part A 4.20 and 4.21: Connection Parameter Update Request and Response"
    - "TinyTang ports/bl616/tang_ble.c: hid_connected() calling bt_conn_set_security(BT_SECURITY_L2) before discovery, hid_security_changed(), the bond store and whitelist reconnect; TinyTang .ai/core-reference.md BLE-019 for this keyboard's HID layout and address rotation"
    - "Measurement on this bench 2026-12-13 (core-log entry 55): timestamped HCI, advert and ACL traces over five boots with the operator typing throughout"
    - "kernel/src/drivers/smp.rs: LE legacy pairing, bonding and encryption with the stored key; Bluetooth Core Vol 3 Part H 2.2.3 and 2.2.4 for c1 and s1 and their sample data"
    - "Measurement on this bench 2026-12-13 (core-log entry 56): a pairing run and two reconnect runs"
  verification: "Measured on the board on 2026-12-13 from serial traces with the operator typing continuously: first input report at link-up plus 45.1 s, 47.1 s and 45.3 s in three boots, the last with both parameter requests answered and applied; 125 s of nameless ADV_IND from D1:12:38:F6:3A:FF at -46 to -52 dBm with no match; and in Run B repeated 0x3E drops for a minute against D1:13:38:F6:3A:FF in reconnect mode, where the same connect parameters had connected it in pairing mode. Revised 2026-12-13 (core-log entry 55): this record previously said the K06 needs no pairing and that the lack of SMP never comes into play; that was concluded from sessions that observed keys only after the fallback timer had expired, and is withdrawn Revised 2026-12-13 (core-log entry 56): the pairing explanation is now verified -- in pairing mode the watch paired, was encrypted and bonded within 0.9 s of link-up, subscribed at 5.8 s of uptime, and the operator saw keys as soon as typing began; with the keyboard left out of pairing mode and the watch reset, it encrypted with the stored key 0.3 s after link-up and the first key arrived 0.7 s after link-up, with no 0x3E drops, and a second reconnect run on the build without the trace repeated it. Revised 2026-12-13 (core-log entry 61): `ble forget` was added, so a bond that has gone stale no longer needs the keyboard's pairing button to clear -- erasing both records and disconnecting was measured to be followed by an automatic re-pair 18 s later, from the name watch, with the new bond surviving a reset. Revised 2026-12-15 (core-log entry 30): `ble att`, `ble hci`, `ble panel` and `ble seen` now copy their rendered text into a user-supplied buffer via `BleTextReq` and return the full length instead of printing only to the serial console; a zero argument keeps the console print for older callers, and on the watch all four commands printed correctly over SSH. Revised 2026-12-15 (core-log entry 31): the paced scan was changed from 1 s in 16 s to 300 ms in 5 s, keeping the duty cycle at 6 percent; the boot log reported a 5 s fallback, ble_watch_scans advanced 39 to 43 in 20 s (one scan per cycle), Wi-Fi stayed at 8 of 8 pings with 22 ms average latency, and the operator reported the keyboard synced much faster."

- record_id: DEV-011
  kind: DEVICE
  topic_id: DEV
  title: "The glass margins carry the TinyDesk button chrome: five rounded slots down each side and three across the bottom, violet outlines over dark grey faces, with 2x green labels on the bottom buttons"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "The 410x502 glass outside the 320x400 framebuffer at (45,45) is painted once at boot by drivers::margins::paint with the button geometry from TinyDesk's ports/twatchultra/main/display.c and edges.h: five slots down the left column (x 0..44, controller x 22..66) and five mirrored down the right column (x 365..409, controller x 387..431), all spanning y 45..444, plus three slots across the bottom strip (x 45..364, y 445..501). Slot bounds come from floor(i*H/N), so 400 rows over 5 give 80 rows each and 320 columns over 3 give 106, 107, 107. Each slot is a 2-pixel outline in violet 0x58CB over a dark grey 0x10A2 fill (TinyDesk's COL_FILL_DEFAULT, RGB565(2,5,2), about 8% grey) with a 10-pixel corner radius, rounded on the edge facing the framebuffer on every slot, at the outer ends of each group (top of slot 0 and bottom of slot 4 for columns, both bottom outer corners for the strip), and cut on the desk-facing side at each separator so the gaps open toward the desktop; pixels outside the button shapes stay black 0x0000. The three bottom slots are labelled \"Next\", \"Enter\" and \"Quit\" from left to right, in Lumen (7x10 cell) at 2x scale, bright green 0x07E0, centred horizontally in each button face inside the radius inset and raised by a quarter of its height above the vertical centre, with the glyph gated on the dark grey fill so the ink cannot overlap the violet border; the five left-column buttons are labelled \"OPT\", \"APPS\", \"ABCD\", \"ABCD\" and \"ABCD\" at 2x in the same green in the main UI (the emulator repurposes slot 1 for LOAD/SAVE), rotated 90 degrees clockwise so the text reads top to bottom (glyph rows become pixel columns with row 0 on the right, bit 6 at the top, characters running top to bottom, matching TinyDesk's LABEL_CW) and shifted a quarter of the label thickness toward the desk-facing edge; right-column slot 0 is an unlabelled Hold button with the label green 0x07E0 face, and slots 1..4 carry the arrow keys from top to bottom U+2190 left, U+2192 right, U+2191 up and U+2193 down drawn upright at 2x (never rotated, since rotating an arrow turns it into a different arrow) from the custom font_symbol table through drivers::font::glyph, centred horizontally in the face and raised a quarter of their height. The border is exact rather than approximate: the shape minus a copy of itself inset by the two-pixel border with the radius reduced by the same, so the stroke is even around arcs and straight edges."
  consequence: "margins::paint runs after co5300::clear_panel and before the console task owns the framebuffer, using co5300::push_rect_ctrl with a DRAM-staged DMA stream over the same framing as present_band. Each window starts one column early in controller RAM (column 21, off the glass for the left column, the framebuffer's last column for the right, the black margin under the left column for the strip) and the columns also start one row early (row 44), because the CO5300 drops the first row and column of a new window; those sacrificial pixels are black so the outlines keep their true coordinates whether or not the drop occurs. drivers::margins_geom holds the shared slot geometry and hit_test, covering the painted faces minus the 2-pixel gaps; actionable buttons send Next=Tab, Enter=Enter, Quit=Ctrl+C and the four right-column cursor sequences, while the left column and the top-right Hold slot are Noop. While the glass shows text the touch service tracks any finger on the Hold face and calls margins::set_hold(held), which repaints the full columns, so the other side-column labels clear while it is held and return on release; a fresh press on the Hold face fires a haptic tap and no console key. A TapTracker accepts only the first down of each gesture. A graphics owner replaces these margins with its own layout (DEV-023); while the glass is frozen touches are dropped, and when it returns to text margins::paint redraws the console chrome above and the panel console redraws. The top status strip is drawn separately by drivers::status_strip (DEV-015)."
  sources:
    - "TinyDesk ports/twatchultra/main/edges.h: LEFT_X0..RIGHT_X1, COL_Y0..COL_Y1, BTN_X0..BTN_Y1, COL_N 5, BTN_N 3, BTN_SEP 2, BTN_RADIUS 10, col_slot_y and btn_slot_x"
    - "TinyDesk ports/twatchultra/main/display.c: BTN_BORDER 2, COL_FILL_DEFAULT, COL_EDGE_DEFAULT 0x58CB, corners_t, button_has, button_pixel, bar_corners, column_corners, paint_buttons, paint_column_range"
    - "Escapement docs/panel-geometry.md: the first row and column of a panel window are swallowed"
    - "kernel/src/drivers/margins.rs and kernel/src/drivers/co5300.rs: paint, paint_layout, paint_layout_changed, push_rect_ctrl, fill_rect_ctrl, set_window_ctrl, fill_rect"
    - "kernel/src/drivers/margins.rs: paint_layout, paint_layout_changed; kernel/src/drivers/glass.rs: reconcile, applied_layout"
  verification: "Confirmed on the glass 2026-12-14 (core-log entry 7): the three groups of violet rounded outlines appeared in the margins around the console in the expected slots and corner directions, and the operator reported they looked perfect. Revised 2026-12-14 (core-log entry 8): the button interiors are now filled with dark grey 0x10A2 with the gaps still black, and the operator confirmed on the glass that the grey faces looked right. Revised 2026-12-14 (core-log entry 9): the bottom-right button now carries the 2x bright green Ctrl+C label and the operator confirmed on the glass it looked good. Revised 2026-12-14 (core-log entry 10): all three bottom buttons now carry 2x bright green labels -- Next, Enter and Quit, the last replacing Ctrl+C -- and the operator confirmed on the glass it looked good. Revised 2026-12-14 (core-log entry 11): the three bottom labels are raised by a quarter of the label height (5 px at 2x) above the vertical centre of the face, and the operator confirmed on the glass it looked good. Revised 2026-12-14 (core-log entry 12): the five left-column buttons now carry rotated 2x bright green ABC labels and the operator confirmed on the glass it looked good. Revised 2026-12-14 (core-log entry 13): the left-column labels are now four characters, ABCD, giving a 56 px tall rotated box that fits the 60 px face between the radius insets, and the operator confirmed on the glass it looked good. Revised 2026-12-14 (core-log entry 14): the five right-column buttons now carry the mirrored counter-clockwise 2x bright green ABCD labels and the operator confirmed on the glass the mirror pair looked good. Revised 2026-12-14 (core-log entry 17): the right column now carries the upright arrow key labels (blank, left, right, up, down) from font_symbol instead of rotated ABCD, and the operator confirmed on the glass it looked good. The reading of the glass and the pass verdict are the operator's. Revised 2026-12-15 (core-log entry 26): touch hit-testing now drives all margin buttons through margins_geom::hit_test and TapTracker, with host tests covering edges, gaps, Noop buttons, tap, hold and slide, and the operator passed the buttons on the glass. Revised 2026-12-16 (core-log entry 54): while gbc runs, margins::hide_for_emu blacks out the lower two slots of both columns and the bottom strip; hidden_in_emu makes Up, Down, Next, Enter and Quit inert to touch, the host emu_hidden case checks the rectangles and visible buttons, leave_emu_mode and emu_process_exit repaint the full chrome, and the operator tested a gbc run on the watch and reported `works great. pass`. Revised 2026-12-16 (core-log entry 55): when emulator mode starts, gamepad::paint now draws the Game Boy d-pad and A/B circles over the blacked lower glass (DEV-018) and the console asks for a redraw on exit; the operator reported `work good. pass`. Revised 2026-12-16 (core-log entry 57): while emulator mode is active the right margin's second and third buttons now read SEL and STRT and drive Game Boy Select and Start, with the old framebuffer-strip fallback removed; the operator tested on the watch and reported `pass`. Revised 2026-12-20 (core-log entry 92): the top-right button now carries the unlabelled green 0x07E0 Hold face in the main UI too, tracks a finger in both modes through set_hold to clear and restore the other side-column labels, and fires a haptic tap; the left column second button reads APPS in the main UI while the emulator keeps LOAD/SAVE there, and the operator tested the build and reported `pass. looks great`. Revised 2026-12-20 (core-log entry 96): app mode for the Files launcher repaints the margins with PgUp/PgDn on the right column and Up on the bottom strip while the Hold slot stays inert (DEV-023), and the operator reported `looks great. pass`. Revised 2026-12-22 (core-log entry 16 in the rolled-over log): a glass owner can set the labels, key codes, arrow, accent and shown flags of all thirteen slots through GLASS_SET_LAYOUT (DEV-023, API-028), drawn by paint_layout in this chrome. Revised 2026-12-22 (core-log entry 17 in the rolled-over log): a layout change from the same owner repaints only the slots that differ, each side slot as its own band whose sacrificial row is the previous slot's unchanged edge, so gbc's drawn cluster beside its unchanged hidden slots survives Hold and volume relabels; the operator reported `works great. pass`. Revised 2026-12-22 (core-log entry 18 in the rolled-over log): the emulator and app margin modes, hide_for_emu and the kernel's Select/Start, LOAD/SAVE and volume handling were removed, leaving the console chrome and owner layouts; the operator checked the console margins, including Hold, on the resulting build and reported `works great. pass`."

- record_id: DEV-012
  kind: DEVICE
  topic_id: DEV
  title: "The firmware font is three glyph tables resolved in one place, with the four arrows redrawn in font_symbol because Lumen's collapse at 7x10"
  status: VERIFIED
  verified_date: 2026-12-14
  statement: "A glyph cell is 7x10 dots with bit 6 the leftmost column. drivers::font::glyph resolves a codepoint across three tables in order: font_lumen (ASCII 32..126 from the Lumen typeface, ink kept in columns 1..5 with side bearing), font_box (41 box-drawing and block glyphs at U+2500..U+2593, full bleed so adjacent rules join), and font_symbol (four arrows U+2190..U+2193 drawn as new artwork: a 4-row triangular head over a one-dot shaft, full extents on the pointing axis, left/right and up/down exact mirrors). The Lumen face itself carries these arrows, but rasterised at the firmware's 7x10 settings they collapse into indistinguishable blobs, so the custom table is consulted and wins over the face's own shapes. font_box.rs and font_symbol.rs are generated by tools/box_glyphs.py and tools/symbol_glyphs.py respectively."
  consequence: "Any driver drawing a non-ASCII codepoint must go through drivers::font::glyph rather than indexing font_lumen directly; a Lumen-only lookup renders box glyphs and arrows as '?'. The three tables obey different layout rules (side bearing vs full bleed) and only the table matching the job is correct. tools/font_sheet.py reads all three tables plus the full Lumen face via fontTools, and tools/tests/font_tests.py enforces unique codepoints, no collision with the Lumen range, the arrow mirror symmetry and the single shared lookup."
  sources:
    - "kernel/src/drivers/font.rs: glyph, missing, glyph_byte"
    - "kernel/src/drivers/font_lumen.rs: FONT_CELL_W 7, FONT_CELL_H 10, FONT_FIRST 32, FONT_LAST 126"
    - "kernel/src/drivers/font_box.rs and tools/box_glyphs.py"
    - "kernel/src/drivers/font_symbol.rs and tools/symbol_glyphs.py"
    - "tools/font_sheet.py and tools/tests/font_tests.py"
    - "Measurement on this bench 2026-12-14 (core-log entries 15 and 16): the full Lumen face sheet showed the arrows as blobs, and the four custom arrows were approved on the preview sheet"
  verification: "The full Lumen face was rendered at the firmware's settings (em 10, wght 900, ROND 0) with tools/font_sheet.py --face on 2026-12-14 and the four arrows were inspected; the custom artwork was then previewed at 1x, 2x and 14x, approved by the operator, and committed with tests asserting the mirror pairs. The font sheet and host suite confirmed the tables parse and resolve: 637 tests OK. Revised 2026-12-14 (core-log entry 17): the arrows were placed on the right margin buttons upright at 2x and the operator confirmed on the glass they looked good."

- record_id: DEV-013
  kind: DEVICE
  topic_id: DEV
  title: "The DRV2605 haptic amplifier is at I2C 0x5A on the XL9555 P06 rail; ERM library 1 with internal trigger, and a tap writes effect, terminator and GO"
  status: VERIFIED
  verified_date: 2026-12-14
  statement: "The DRV2605 haptic driver sits at I2C address 0x5A on the shared bus and drives an ERM vibration motor. Its rail is XL9555 P06, so XL9555 CONFIG0 bit 6 must be cleared and OUTPUT0 bit 6 set before the chip is used; the part answers I2C even unpowered. STATUS (0x00) bits 7:5 read 0xE0 for the DRV2605, and FEEDBACK (0x1A) bit 7 is 0 (read 0x36) meaning ERM, so effect library 1 is selected rather than the LRA library 6. MODE (0x01) is written 0x00 for internal trigger; a play writes WAVESEQ1 (0x04) with the effect (1 is Strong Click), WAVESEQ2 (0x05) with 0 as the sequence terminator, and GO (0x0C) with 1. Effect 0 is not a waveform and ERM effects run 1..=123."
  consequence: "drivers::haptic::init raises the expander rail, verifies the device id, configures mode and library once, and leaves a silent sequence loaded so a stray GO cannot replay earlier firmware's effect; tap/play/stop act after that. The driver is exposed as /dev/haptic0 with HAPTIC_IOC_TAP 0x4801, HAPTIC_IOC_PLAY 0x4802, HAPTIC_IOC_STOP 0x4803 and HAPTIC_IOC_STATUS 0x4804, and userland `haptic <tap|play N|stop|status>` drives it. Each accepted actionable margin-button press calls haptic::tap once from the touch poll task, and during emulator mode each fresh touch-down on the drawn Game Boy d-pad, A or B, or on the right margin's SEL or STRT button, also calls haptic::tap once from the touch service. The same silent-failure shape as the SD rail applies: an unpowered DRV2605 still answers I2C, so the rail readback is the only evidence the motor can move."
  sources:
    - "TinyDesk ports/twatchultra/main/haptic.c and haptic.h: register sequence, FEEDBACK bit 7 library choice, WAVESEQ2 terminator and GO"
    - "TinyDesk ports/twatchultra/main/power.c: P06 haptic rail and the silent-failure note"
    - "kernel/src/drivers/haptic.rs, kernel/src/drivers/xl9555.rs haptic_power_on, kernel/src/vfs/devfs.rs /dev/haptic0, userland/apps/src/bin/haptic.rs"
    - "Measurement on this bench 2026-12-14 (core-log entry 18): haptic status reported status 0xE0, feedback 0x36, ERM, library 1, rail up"
  verification: "On this watch 2026-12-14 the driver initialized at boot with the rail raised: `haptic status` read haptic_addr 0x5a, haptic_ready true, haptic_rail up, haptic_status 0xe0, haptic_feedback 0x36, haptic_motor ERM, haptic_library 1. Two `haptic tap` calls over rnsh incremented haptic_plays from 0 to 2, and the operator felt the motor vibrate and passed. Revised 2026-12-15 (core-log entry 26): the margin buttons now call haptic::tap once per accepted press, and the operator passed the button feedback on the watch. Revised 2026-12-16 (core-log entry 56): while emulator mode is active, a fresh touch-down hitting the drawn Game Boy d-pad, A or B now calls haptic::tap once from the touch service; the operator tested the build and reported `works good, pass`. Revised 2026-12-16 (core-log entry 57): the right margin's SEL and STRT buttons now tap the haptic too, and the operator reported `pass`."

- record_id: DEV-014
  kind: DEVICE
  topic_id: DEV
  title: "The CST9220/CST9217 touch controller at I2C 0x1A reports 410x502 panel coordinates in a 15-byte block that must be acked, and its idle NACKs wedge esp-hal's blocking I2C unless INT gates the reads"
  status: VERIFIED
  verified_date: 2026-12-14
  statement: "The T-Watch Ultra's capacitive touch controller answers at I2C 0x1A on the shared 400 kHz Fast-mode bus and identifies itself as chip type 0x9220 (the driver accepts 0x9217 and 0x9220), checkcode 0xCACA4E20, resolution 410x502 and firmware 0x01000003. Bring-up is LilyGo SensorLib's sequence: two-byte command 0xD1 0x01 to enter command mode, reads of 0xD1FC checkcode, 0xD1F8 resolution (little-endian x then y), 0xD204 chip type and 0xD208 firmware, then two-byte command 0xD1 0x09 back to normal mode (probe 0x0002 reads 0x00 0x09). A report is the whole 15-byte block at 0xD000, read in one transaction and acknowledged with a separate write 0xD000 = 0xAB or the buffer never advances. Point 0 lives in bytes 1..3 with validity marker byte 6; a second point lives in bytes 8..10 with event byte 7 and marker byte 12, decoded when the finger count is two, byte 7 is not 0xFF and byte 12 is 0xAB; an event byte 0x16 promotes the surviving finger of a chord into point 0 and is still contact. A block is a press only when byte 0 is exactly 0x06, byte 6 is 0xAB and byte 5's low seven bits give 1 or 2 fingers; byte 0x16 is a chord survivor, not a fresh press. Coordinates decode as x = (b1 << 4) | (b3 >> 4), y = (b2 << 4) | (b3 & 0x0F), already in panel coordinates over the 410x502 glass. The controller emits no release event, so a release is inferred after 100 ms with no contact report. INT is GPIO 12, active low and open-drain, so the pad needs its internal pull-up (FUN_WPU); polling is gated on it: at rest the controller NACKs reads, and esp-hal 0.23's blocking write_read spins forever in its RX-FIFO wait with interrupts masked (the kernel I2C Mutex masks them), so repeated idle reads locked the board until the watchdog reset it."
  consequence: "drivers::touch fetches the reset pulse via xl9555::touch_reset_release (P08 active low 20 ms, high, 60 ms settle), exposes the driver as /dev/touch0 with TOUCH_IOC_STATUS 0x4901, TOUCH_IOC_CLEAR 0x4902 and TOUCH_IOC_LAST 0x4903, and is driven by userland `touchpad <status|clear|last>`. i2c::init configures the shared bus at 400 kHz like TinyDesk; GPIO 12 is armed as a falling-edge interrupt whose handler clears the GPIO latch, records IRQ_COUNT, bumps EVENT_TOUCH and calls set_need_resched without touching I2C. The touch task samples the event generation before checking IRQ_PENDING/INT, reads the bus when INT is asserted or a finger is down (polling every 20 ms while pressed so the all-0xFF idle block is seen immediately on lift), rejects 0x00/0xAB no-data blocks as contact, keeps the 100 ms release as a fallback, tracks both decoded points in `TouchState` and exposes them through `TOUCH_IOC_POINTS` (0x4904, a count and two coordinates), dispatches accepted margin-button presses immediately to panelterm and haptic (haptic also fires when a second finger arrives on a drawn Game Boy control), and uses wait_event_timeout(EVENT_TOUCH) with 20 ms while pressed and 50 ms idle. Since esp-hal 0.23.1's blocking I2C FIFO waits are unbounded, the kernel vendors esp-hal at `vendor/esp-hal` (patched via `[patch.crates-io]`) with those waits bounded at 10 ms and a peripheral reset on expiry (API-025). `touchpad status` reports `touch_irqs` beside `touch_reads`. A touch driver written to index font::glyph-style I2C reads without acknowledging blocks freezes the controller buffer, and one that polls the bus while idle wedges esp-hal's blocking I2C on the NACK -- both were hit and are the reason the code is shaped this way."
  sources:
    - "TinyDesk ports/twatchultra/main/touch.c and touch.h: bring-up sequence, report decode, 0xAB ack, release timeout, INT pull-up"
    - "TinyDesk ports/twatchultra/main/power.c: touch reset pulse on expander P08"
    - "kernel/src/drivers/touch.rs, kernel/src/drivers/touch_report.rs, kernel/src/drivers/gpio.rs input_pullup, kernel/src/drivers/xl9555.rs touch_reset_release, kernel/src/vfs/devfs.rs /dev/touch0, userland/apps/src/bin/touchpad.rs"
    - "esp-hal 0.23.1 src/i2c/master/mod.rs write_read/read_all_from_fifo_blocking and src/delay.rs"
    - "Measurement on this watch 2026-12-14 (core-log entry 19): touchpad status read chip 0x9220, fw 0x01000003, res 410x502, mode 0x09; press/release pairs captured at five corners and a drag"
  verification: "Confirmed on the glass 2026-12-14 with the operator touching the panel: the driver reported ready true, chip 0x9220, checkcode 0xcaca4e20, res 410x502, mode 0x09, int=true, and captured presses and releases at (53,56), (355,43), (378,424), (45,446), (199,247) and a drag (268,373) to (310,383) with presses and releases counting 1..6 and touch_down toggling true/false. The coordinates match the ordered touch points (top-left, top-right, bottom-right, bottom-left, centre), confirming x grows right and y grows down over the 410x502 panel. The INT pull-up and INT-gated polling were confirmed by the clean idle run (touch_reads 0 at rest, no shell corruption) and the earlier failures without them. Revised 2026-12-15 (core-log entry 26): on the watch a 50 ms release timeout released a held press between contact reports and made the next held report look like a new tap, so the fixed button repeated while held; restoring the 100 ms timeout and refreshing the gesture on any contact report fixed it, polling moved to the 10 ms tick with immediate button dispatch for responsive taps, and the operator passed the margin buttons and hold behavior. Revised 2026-12-15 (core-log entry 27): the operator still found touch laggy compared with TinyDesk, so the bus was raised from esp-hal's 100 kHz default to TinyDesk's 400 kHz, GPIO 12 was changed from tick-sampled to a falling-edge interrupt waking EVENT_TOUCH with 20/50 ms poll fallback, and touch_irqs was added to touchpad status; the operator reported touch and console `works perfect. pass` after the console was made event-driven as well. Revised 2026-12-16 (core-log entry 58): after a release-latency fix made the touch task poll every 20 ms while pressed, a rapid sequence of A taps froze the board and the next boot reported RTC Watchdog Reset; bounding esp-hal's blocking I2C FIFO waits and rejecting 0x00 no-data blocks fixed it, and the operator reported `pass. works good`. Revised 2026-12-16 (core-log entry 59): two-point decoding was added through `kernel/src/drivers/touch_report.rs` and `TOUCH_IOC_POINTS`, and `gbc` now ORs both active points into the Game Boy pad so a held d-pad direction plus A or B works together; the operator tested the chord and reported `works great. pass`."

- record_id: DEV-015
  kind: DEVICE
  topic_id: DEV
  title: "The top status strip above the framebuffer shows DD-MM at 1x, HH:MM at 2x centred, and 100% at 1x in Lumen white on black"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "The 43 rows of glass above the 320x400 framebuffer carry a status strip in the layout of TinyDesk's ports/twatchultra/main/statusbar.c adapted to Lumen 7x10 cells: date without year as DD-MM at scale 1 on the left, time as HH:MM at scale 2 centred at x=200 on the visible band, and a static 100% battery label at scale 1 on the right, all sharing one baseline and separated by one scale-2 cell (14 px). The date and clock are rendered in the local zone named by /etc/timezone through a fixed-offset table with America/Phoenix as the default seeded on a fresh filesystem, while the wall clock itself remains UTC. With Lumen's 7x10 cell the fields occupy x 116..277 and y 12..32. An unset clock shows TinyDesk's --/-- and --:-- placeholders. The strip is white 0xFFFF on black 0x0000, occupies rows 1..43 (row 0 is swallowed by the CO5300 and row 44 belongs to the side margins' sacrificial row), and its window starts one glass column left and one row up to spend the controller's dropped first pixel."
  consequence: "kernel/src/drivers/status_strip_core.rs holds the pure Howard Hinnant civil-date formatting with the local offset, field strings and layout; kernel/src/drivers/timezone_core.rs holds the fixed-offset zone table and kernel/src/drivers/timezone.rs reads /etc/timezone through the VFS and caches it for 5 s, keeping the last good offset on a failed read. kernel/src/drivers/status_strip.rs composes Lumen glyphs through font::glyph and pushes one rectangle with co5300::push_rect_ctrl. main calls status_strip::paint after margins::paint and spawns the statusbar task when the panel bus is ready; the task checks at 1 Hz and only pushes when the date/time/battery fields, timezone or clock-set state change. /proc/statusbar reports statusbar_date, statusbar_time, statusbar_battery, statusbar_clock_set, statusbar_timezone, statusbar_utc_offset, its x0/x1/y0/y1 bounds, pushes and fails. A fresh filesystem seeds /etc/timezone as America/Phoenix and timedatectl knows and lists America/Phoenix; wall time and syscalls remain UTC."
  sources:
    - "TinyDesk ports/twatchultra/main/statusbar.c and statusbar.h: SB_ROW_TOP 1, SB_ROW_BOT 43, SB_GLASS_CX 200, scale-2 clock, scale-1 date and battery, baseline alignment, DD-MM date and HH:MM clock, 1 Hz task and change-gated pushes"
    - "kernel/src/drivers/status_strip_core.rs: format, layout, StatusFields, StatusLayout; kernel/src/drivers/timezone_core.rs: offset_secs; kernel/src/drivers/timezone.rs: offset_secs, zone_name"
    - "kernel/src/drivers/status_strip.rs: paint, update, task, render, compose"
    - "kernel/src/main.rs: /etc/timezone seed, status_strip::paint and statusbar task spawn; kernel/src/fs/procfs.rs: /proc/statusbar; userland/apps/src/bin/timedatectl.rs: tz_offset_secs, list-timezones"
    - "Measurement on this watch 2026-12-15 (core-log entry 28): boot reported '[lcd] top status strip painted', task 'statusbar' was created, and /proc/statusbar read 16-12, 00:05, 100%, bounds 116..277 by 12..32, pushes 1, fails 0"
    - "Measurement on this watch 2026-12-15 (core-log entry 29): after timedatectl set-timezone America/Phoenix and a reboot, /etc/timezone read America/Phoenix and /proc/statusbar read 15-12, 17:49, timezone America/Phoenix, utc_offset -25200, pushes 1, fails 0"
  verification: "Confirmed on the watch 2026-12-15: the release image (2,925,888 bytes, sha256 4caa10c91be9e0472e1530728cddd941bd27faf532fdf931242e134f5691bbb5) booted with the strip painted, /proc/statusbar showed the formatted fields and bounds with pushes 1 and fails 0, and the operator reported `works perfect. pass`. Host tests in tools/tests/status_strip_tests.py cover unset placeholders, a known timestamp, leap day and midnight, month rollover, and field sizes, gaps, centring, baseline and chamfer clearance. Revised 2026-12-15 (core-log entry 29): the strip now applies the /etc/timezone offset to its date and clock while wall time stays UTC, seeds America/Phoenix on a fresh filesystem, reports statusbar_timezone and statusbar_utc_offset, and timedatectl knows America/Phoenix; on the watch the strip showed 15-12 17:49 at offset -25200 after the timezone was set and the operator passed it."

- record_id: DEV-016
  kind: DEVICE
  topic_id: DEV
  title: "Game Boy frames are emulated on core 1 and sent to the panel from core 0"
  status: VERIFIED
  verified_date: 2026-12-16
  statement: "One Game Boy frame is 70224 clocks at 4194304 Hz, 16.743 ms or 59.73 frames per second, and emulating a frame and then sending it on the same core takes longer than that. gbc on core 1 hands each finished frame to kernel/src/drivers/frame_sender.rs through FBIO_SUBMIT_INDEXED and emulates the next into a second buffer while the framesend task on core 0 sends the first. The two cores share one instruction cache and one data cache."
  consequence: "Five things make it fit. A frame is one byte per pixel plus a palette list and a palette choice per row, so both pixel buffers fit the internal pool; with the second one in PSRAM, emulation took about 1.4 ms longer per frame. The sender looks the colours up while it doubles the pixels. It and the esp-hal SPI driver (ESP_HAL_CONFIG_PLACE_SPI_DRIVER_IN_RAM in .cargo/config.toml) run from RAM, which took the instruction cache misses it adds from about 1,100 to 600 per frame. Submitting a frame interrupts core 0, because its tick is 10 ms. gbc times itself with the cycle counter, since a clock system call cost it about 100 us. Rules that follow: co5300::send_scaled empties BUS for the whole frame with interrupts enabled, so framesend must outrank every task on core 0 and must not sleep mid-frame; a window and the pixels that fill it are always sent under one with_panel; and frame_sender::release runs before a process's heap is freed. The emulator must not render a frame with the LCD off into the other buffer unseen, which Gnuboy::finish_frame handles by copying rows that were not drawn. Everything FBIO_SUBMIT_INDEXED is given by address must be a heap allocation that Gnuboy::swap_frame moves by pointer: a table stored inline in Frame is exchanged in place by the swap, so the sender then reads the next frame's, which showed as white flashes whenever a game changed palettes."
  sources:
    - "kernel/src/drivers/frame_sender.rs, kernel/src/drivers/co5300.rs: send_scaled, stream_scaled, with_panel"
    - "userland/apps/src/bin/gbc.rs, vendor/gnuboy/src/lib.rs: Frame, finish_frame, swap_frame"
    - "tinydesk-twatch ports/twatchultra/main/gb.c: gb_task is pinned to core 0 and gbblit to core 1, with two frame buffers; Escapement record EMU-023 describes the two arrangements the other way round"
    - "Measurement on this watch 2026-12-16 (core-log entry 52), with the cache counters in EXTMEM"
  verification: "In the Zelda DX storm intro, emulation alone took 15.9 ms per frame before this work, of which drawing was 5.5 ms; afterwards it took 13.8 to 14.2 ms with frames being sent. 4,200 frames from power-on through the title took 70.33 s against 83.6 s before, with 4,200 handed over and 4,200 shown. New and old cores gave the same pictures over 240,000 host frames. Revised 2026-12-18 (core-log entry 80): after the interpreter and audio hot-path work recorded in core-log entry 78, the operator tested the flashed build on the watch and reported no frame dips, judging the optimization sufficient. Revised 2026-12-18 (core-log entry 81): the operator then reported screen tearing fixed on Zelda DX, a small flicker remaining when closing the main menu, and that Harry Potter and the Sorcerer's Stone was not keeping frame rate; that ROM and Zelda DX both run in CGB double speed, and the interpreter, mixer and PPU were reworked (`irq_take` cached flag, HALT batch skip, 16/64-cycle hardware batches, folded ALU dispatch, inline sound counter steps, 256-entry tile spread tables, out-of-line PPU scans shrinking lcd_renderline from 6.0 to 1.7 KB). At the old batch size the new core produced identical frames and audio over 400 host frames of both games, the host suite passed 698 of 698 (1 skip), and the final image (sha256 974f3f236125efc7a5e520caa17e06ae601f8eb97d3346de9535a67098bb1237) measured 600-frame hp_stone emu_avg_us 11988 (from 13444) with over 3 (from 31) and Zelda DX emu_avg_us 13157 with over 3, both with te_timeouts 0. Revised 2026-12-18 (core-log entry 82): the operator reported that image glitched at the bottom of the Sorcerer's Stone screen and still popped audio as if underrunning. A 1200-frame host comparison of the 16/64-cycle batch against the original 8-cycle batch showed emulated timing diverged on 243 of 1200 frames, falling to 40 when only the LCD update stayed at 8 cycles, so the hardware update batch is back to 8 in both CPU modes (the batch-64 speedup is given up), the one-instruction EI delay is restored (it had been made immediate), and the TAC timer shift is cached in Cpu and rebuilt on TAC writes and state loads; the core again matches the pre-optimization core byte for byte over 400 host frames of both games, host suite 698 of 698 (1 skip), and image sha256 bec8f31d3ccf27243df5e2e681ea0734a11c0d71144ace49265795f87ce4d162 measured 600-frame hp_stone emu_avg_us 13563 with over 36 of 600 and te_timeouts 0, so double-speed games are not yet holding the 16.74 ms frame budget. Revised 2026-12-19 (core-log entry 83): the operator reported the bottom-of-screen glitch gone on that image; with the instruction cache restored to 32 KB (SOC-003) the same core measured 2,000-frame hp_stone emu_avg_us 11943 with over 5 and Zelda DX 10395 with over 0, the operator found Zelda DX's speed good and Harry Potter and the Sorcerer's Stone much faster though not perfect, and the menu-close flicker remained with no frame over budget for emulation and te_timeouts 0. Revised 2026-12-19 (core-log entry 84): with flash and PSRAM at 120 MHz (SOC-004) the same runs measured hp_stone 11559 with over 5 and Zelda DX 10111 with over 0, and the operator found Harry Potter and the Sorcerer's Stone smoother and Zelda DX good. Revised 2026-12-19 (core-log entry 85): the menu-close flicker was the row palette table being inline in Frame; replaying the operator's savestate on the host as the sender reads it gave three fully white frames in the fade-in before the table moved to the heap and no wrong frame after, the sent_frame host test covers it, and the operator reported the flicker fixed on the watch. Revised 2026-12-20 (core-log entry 89): the register-level APU rewrite kept the watch speed at 2,000-frame averages of 10,586 us for Zelda DX with 0 over budget and 11,541 us for Harry Potter and the Sorcerer's Stone with 2 over."

- record_id: DEV-017
  kind: DEVICE
  topic_id: DEV
  title: "Game Boy sprite priority is resolved before background priority, so a hidden higher-priority sprite masks lower-priority ones"
  status: VERIFIED
  verified_date: 2026-12-19
  statement: "On the Game Boy, opaque sprite pixels are considered in drawing-priority order -- in CGB mode the lowest OAM index first, and in DMG the lower X coordinate first with OAM index breaking ties -- and one sprite pixel is selected before its BG/OBJ priority attribute is applied. If that selected sprite pixel is hidden behind BG color 1-3, it still masks lower-priority sprites at the same position, so the background is shown instead; in CGB mode the BG map attribute bit 7, OAM priority bit 7 and LCDC bit 0 combine, with BG priority when LCDC bit 0 and either priority bit are set. C gnuboy's `spr_scan` instead leaves the previous lower-priority sprite pixel in place when a sprite is hidden."
  consequence: "`vendor/gnuboy/src/lcd.rs` `spr_scan` now copies the saved background pixel from `bgdup` back over the destination when an opaque sprite pixel is hidden by BG priority, in both the OAM-priority branch and the CGB BG-priority branch, so the Rust port follows the hardware rather than C gnuboy's show-through behaviour. With LCDC bit 0 clear in CGB mode, `lcd_renderline` clears the priority data first so that every sprite is in front; in DMG mode it blanks the background and window. The divergence is deliberate: host picture tests in `tools/tests/gnuboy_host/main.rs` compare the core against an independent per-pixel hardware-rule renderer and include a targeted `sprite_priority` case, and any future port update must preserve this rule. The Game Boy priority rule and CGB flag table are from Pan Docs (`OAM.md` Drawing priority, `Tile_Maps.md` BG-to-OBJ Priority in CGB Mode)."
  sources:
    - "Pan Docs (gbdev/pandocs): OAM.md 'Drawing priority' and 'Interaction with BG over OBJ flag'; Tile_Maps.md 'BG-to-OBJ Priority in CGB Mode'"
    - "vendor/gnuboy/src/lcd.rs: spr_scan"
    - "Escapement/third_party/gnuboy/lcd.c: spr_scan, the C reference that shows the old behaviour"
    - "tools/tests/gnuboy_host/main.rs: Scene::pixel and sprite_priority"
    - "Measurement on this host 2026-12-16 (core-log entry 53): the old core failed the targeted case on 64 pixels and random scenes 3, 6 and 7"
  verification: "Confirmed on the host 2026-12-16: the targeted sprite-priority case and random picture cases failed before the fix and passed after it, with the full host suite at 677 of 677 tests and one skip. The release image (2,814,064 bytes, sha256 c3a53f77b7cc80da9f2abe5f6806c8e9d5760f58e9e8d87764cba5b7ac613d9f) was flashed at 0x20000 with the hash verified, booted to the userland shell, and the operator tested it on the watch and reported `works great. pass.` Revised 2026-12-19 (core-log entry 86): added the LCDC bit 0 handling, confirmed by the cgb-acid2 and dmg-acid2 pictures and the random picture cases, which now clear that bit too. Revised 2026-12-20 (core-log entry 87): the operator tested the entry 86 build with Zelda DX on the watch and reported it works perfect. Revised 2026-12-20 (core-log entry 88): the operator tested the same build with Super Mario Land, an original non-Color Game Boy game, and reported it works perfect."

- record_id: DEV-018
  kind: DEVICE
  topic_id: DEV
  title: "The Game Boy d-pad and A/B circles are drawn on the lower glass with Lumen glyphs in TinyDesk's Game Boy layout"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "While `gbc` runs it draws TinyDesk's Game Boy control cluster on the lower glass itself, through GLASS_BLIT (DEV-023), in visible-glass panel coordinates: an upright 148-pixel d-pad at x 44..191, y 343..490 whose arms are the outer thirds with 5-pixel rounded tips, outlined 2 pixels in violet `0x58CB` over a dark grey `0x10A2` face, with the four arrow glyphs in bright green `0x07E0`; and two 74-pixel circles in the same colours, A centred at (350, 378) and B at (290, 460), each labelled with its letter. The glyphs are the firmware's Lumen 7x10 tables drawn at 3x (`0x2191`, `0x2193`, `0x2190`, `0x2192`, `A`, `B`), not TinyDesk's 8x16 console font. The touch geometry matches TinyDesk: 111-pixel A/B discs with the nearest centre winning where they overlap, and a 94-pixel d-pad disc around (118, 417) split into quadrants with an 8-pixel dead centre. Select and Start are the right column's second and third buttons down, labelled SEL and STRT in 2x counter-clockwise green by gbc's margin layout."
  consequence: "`userland/apps/src/gamepad_geom.rs` holds the pure geometry, pixel colours and `hit_test`. It is compiled only on the host: `tools/tests/gbc_pad_host` builds it with the kernel's font tables, `tools/tests/gbc_pad_tests.py` checks the bounds, colours and hit regions, and `tools/gbc_pad_image.py` writes the 1,916-byte run-length image `userland/apps/src/gbc_pad_image.rs` (palette index in bits 7..6, run length in bits 5..0, with a black sacrificial row and column), which the tests decode back to `pixel` and compare against a fresh generation. `userland/apps/src/bin/gbc.rs` decodes the image into a block from the kernel's PSRAM heap and blits it after taking the glass. Its `pad_hit` repeats `hit_test` and the margin faces for the pad, Hold, LOAD, volume, Select and Start, reading both fingers from TOUCH_IOC_POINTS and tapping the haptic motor on every newly pressed control. The kernel no longer paints the cluster."
  sources:
    - "tinydesk-twatch ports/twatchultra/main/gb.c: GB_DPAD_S 148, GB_BTN_D 74, GB_BTN_A_X 268, GB_BTN_B_X 208, GB_DPAD_HIT_R 94, GB_BTN_HIT_D 111, GB_COL_SLOTS 3"
    - "tinydesk-twatch ports/twatchultra/main/gamepad.c and gamepad.h: gp_cross, gp_dpad_inside, gp_core, gp_arrow_ink, gp_pad_inside, gp_pad_label_ink, gamepad_hit"
    - "tinydesk-twatch ports/twatchultra/main/display.c: COL_FILL_DEFAULT 0x10A2, COL_EDGE_DEFAULT 0x58CB"
    - "userland/apps/src/gamepad_geom.rs; userland/apps/src/gbc_pad_image.rs; userland/apps/src/bin/gbc.rs: draw_pad, pad_hit, LAYOUT, LAYOUT_HELD"
    - "tools/gbc_pad_image.py; tools/tests/gbc_pad_host/main.rs: case_pixels, case_hit, case_multitouch, case_rle, emit"
    - "Measurement on this host 2026-12-16 (core-log entry 55)"
    - "Measurement on this watch 2026-12-22 (core-log entries 17 and 18 in the rolled-over log)"
  verification: "Confirmed on the host 2026-12-16 by tools/tests/gbc_pad_tests.py checking the painted bounds, colours, rounded tips and hit regions, with the full host suite at 680 of 680 tests and one skip. The release image (2,815,504 bytes, sha256 208e9f40886bcf271eca73376bedae79321d2bf6cce840c461bcb6252b4c6100) was flashed at 0x20000 with the hash verified, booted to the userland shell, and a 60-frame gbc run completed cleanly; the operator tested the controls on the watch and reported `work good. pass`. Revised 2026-12-16 (core-log entry 56): fresh touches on the drawn d-pad, A or B now fire one haptic tap in emulator mode, and the operator reported `works good, pass`. Revised 2026-12-16 (core-log entry 57): Select and Start moved to the right margin's second and third buttons as SEL and STRT, and the operator reported `pass`. Revised 2026-12-22 (core-log entry 17 in the rolled-over log): gbc now draws the cluster through GLASS_BLIT from a 1,916-byte run-length image that host tests decode back to gamepad_geom::pixel for every pixel and compare against a fresh generation, labels its own margins and gives its own haptic taps; the operator played two games from the GBC icon, checked the cluster, controls, haptics, Hold, LOAD/SAVE and volume, and reported `works great. pass`. Revised 2026-12-22 (core-log entry 18 in the rolled-over log): the kernel painter was removed and the geometry moved to userland/apps/src/gamepad_geom.rs as the image generator's source; the operator played gbc from the GBC icon on the resulting build and reported `works great. pass`."

- record_id: DEV-019
  kind: DEVICE
  topic_id: DEV
  title: "The MAX98357A speaker amplifier is on I2S0 with its supply on AXP2101 BLDO2, and 48000 Hz is the one exact rate esp-hal programs"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "The MAX98357A speaker amplifier is on the board's I2S pins BCLK GPIO 9, WS GPIO 10 and DOUT GPIO 11, and its supply is the AXP2101's BLDO2, which boots off (bit 5 of 0x90 clear); the driver sets BLDO2 to 3.3 V (code 0x1C) and enables it, reading both back. I2S0 is a Philips master TX with 16-bit stereo data on DMA_CH1, because the panel owns DMA channel 0. 48000 Hz is the rate esp-hal 0.23.1's I2S clock calculator divides exactly: 160 MHz / 256 = 625 kHz and (13 + 1/48) * 256 = 48000; 44100 and 16009 need a larger fractional denominator and make it program a malformed divider."
  consequence: "`kernel/src/drivers/audio.rs` exposes `/dev/snd0` with ioctls `0x5001` start, `0x5002` stop, `0x5003` status and `0x5004` set volume (SND_IOC_SET_VOLUME, the stream owner only: step 0 mute to 4 for 100%, ramped); one process owns playback, writes from any other process or before a start are refused with `Busy`, and `process_exit` stops a session whose owner exits or is reaped. The driver plays interleaved stereo `s16le` PCM from a 32 KB ring in the PSRAM heap (holding it in the 128 KB internal-SRAM heap left `esp_wifi_start` failing with `EspErrNoMem`) into a heap-allocated 16368-byte circular DMA buffer of four 4092-byte descriptors in internal SRAM, because the I2S DMA can only reach internal RAM; a larger static `.bss` DMA buffer made the board crash around fifteen seconds into boot with `InstrProhibited` or `IllegalInstruction`, while the heap-allocated buffer boots. A linear resampler with a 16.16 step steers toward 12288 bytes of buffered audio, with a 2048-byte deadband and at most 1966/65536 (3%) adjustment per output frame, holding the last sample when starved instead of zero-padding, and the audio task runs at priority 40 so it cannot preempt the priority-41 frame sender mid-panel-transfer. The emulator volume button drives an 8.8 fixed-point gain over 0..256 ramped at `GAIN_SLEW_Q8` 2 per output frame. The audio task wakes on the 100 Hz scheduler tick, so four queued descriptors give about 64 ms of audio ahead of a refill."
  sources:
    - "kernel/src/drivers/audio.rs: RATE_HZ, RING_BYTES, CUSHION_BYTES, CIRC_BYTES, CIRC_DESCS, alloc_psram, alloc_internal, SND_IOC_START, SND_IOC_STOP, SND_IOC_STATUS, fill_resampled, process_exit"
    - "kernel/src/drivers/axp2101.rs: BLDO2, bring_up_speaker_rail"
    - "kernel/src/main.rs: drivers::audio::init(I2S0, GPIO9, GPIO10, GPIO11, DMA_CH1)"
    - "kernel/src/drivers/audio.rs: VOLUME_STEP, volume_gain_q8, GAIN_SLEW_Q8"
    - "esp-hal 0.23.1 i2s clock calculator, as patched in vendor/esp-hal"
    - "Measurement on this watch 2026-12-16 and 2026-12-17 (core-log entries 61, 62, 64, 65, 66 and 78)"
    - "kernel/src/drivers/audio.rs: SND_IOC_SET_VOLUME; userland/apps/src/bin/gbc.rs: VOLUME_SLOTS"
  verification: "Confirmed on the watch 2026-12-16 when the rail read back enabled=1 at 3300 mV, the 48 kHz path played the Game Boy soundtrack through /dev/snd0, and the operator reported the audio quality was good while pops and crackles remained (core-log entry 61); a 1200-frame run recorded snd_written_bytes 3829932 and snd_dropped_bytes 0. Revised 2026-12-17 (core-log entry 64): moving the 32 KB ring to the PSRAM heap let Wi-Fi associate again after allocating it from internal SRAM made controller.start() return EspErrNoMem, and a 600-frame gbc run completed with 592 submitted and shown while Wi-Fi parked and reconnected. Revised 2026-12-17 (core-log entries 65 and 66): the emulator volume button's MUTE/25%/50%/75%/100% states were wired to the gain ramp, /dev/snd0 reported snd_volume_step 4, and the operator reported volume changes work perfect. Revised 2026-12-18 (core-log entry 78): the audio task was lowered from priority 42 to 40, the ring copy became 32-bit word moves, and the gain ramp skips once it reaches target. Revised 2026-12-18 (core-log entry 81): the sound mixers now advance the length, envelope and sweep counters inline on calls where a step lands inside the mix instead of calling a helper per sample; at the previous batch size the new core produced a byte-identical audio stream to the previous core over 400 host frames of random sound-register writes, and the operator reported that audio sounded good. Revised 2026-12-18 (core-log entry 82): after the 16/64-cycle hardware batch build the operator reported audio still popping as if underrunning; /dev/snd0 counters after a 2000-frame hp_stone run showed snd_dropped_bytes 170536 and snd_underruns 330 over 1618 fills with snd_errors 0. With the batch restored to 8 cycles the core again produces an audio stream byte-identical to the pre-optimization core over 400 host frames of random sound-register writes, and the pops track the frame-rate overruns that delay the emulator's audio writes. Revised 2026-12-22 (core-log entry 17 in the rolled-over log): the volume step is now set by its stream owner through SND_IOC_SET_VOLUME (0x5004), which gbc sends from its own volume button, starting each run muted; /dev/snd0 showed snd_volume_step 0 and snd_gain_q8 0 at the start of a run, and the operator confirmed the steps on the watch and reported `works great. pass`."

- record_id: DEV-020
  kind: DEVICE
  topic_id: DEV
  title: "The frame sender aligns each emulator frame write to the panel's TE output so a frame never tears mid-write"
  status: VERIFIED
  verified_date: 2026-12-18
  statement: "The CO5300's tearing-effect output is on GPIO 6, and with TEON M=0 the line is high through the vertical porch and low while the frame's rows scan, so its rising edge marks the end of the last active line and its falling edge the start of the next frame's first active row. On this board init_te_sync measured a 16638 us period (60 Hz) with a 451 us high pulse. Rows are scanned top to bottom during the low part, so a write may start either in the window after the rising edge before the beam reaches the image's top row, or just after the beam has passed the image's bottom row and before it returns to the top on the next frame; starting anywhere else leaves old rows above new ones on the glass."
  consequence: "kernel/src/drivers/co5300.rs measures the TE timing at boot (polling GPIO 6 with the GPIO edge latch rather than an interrupt, whose timestamps had 7 to 40 ms of jitter) and frame_sender calls co5300::wait_te_window before each send_scaled; the wait runs on core 0 at the frame sender's priority, polling the pin directly so the start time does not depend on interrupt latency, and a timeout is reported and the write proceeds. kernel/src/drivers/panel_sync_core.rs holds the pure classify, write_budget_us and windows arithmetic, tested on the host by tools/tests/panel_sync_host and tools/tests/panel_sync_tests.py. The sender records te_timeouts, te_start_max_us and wake_sum_us in FBIO_SEND_STATS, and gbc's stats mode prints them with wake_avg_us and double_speed."
  sources:
    - "kernel/src/drivers/co5300.rs: init_te_sync, wait_te_window, observe_te_edge"
    - "kernel/src/drivers/panel_sync_core.rs and tools/tests/panel_sync_host/main.rs"
    - "kernel/src/drivers/frame_sender.rs: task, SendStats"
    - "kernel/src/drivers/gpio.rs: arm_edge_latch, clear_edge_latch, edge_latched"
    - "Measurement on this watch 2026-12-18 (core-log entry 81): TE period 16638 us, pulse 451 us; 600-frame gbc stats runs with te_timeouts 0 and te_start_max_us about 13.06 ms"
  verification: "Confirmed on the watch 2026-12-18: the boot log reported the measured TE timing, the panel sync host tests passed 5 of 5 and the full host suite 698 of 698 (1 skip), and after flashing the TE-gated build the operator reported screen tearing on Zelda DX's map scroll fixed, with a small flicker still visible when the menu fades away on close, later traced to the frame hand-off rather than to panel timing (DEV-016, core-log entry 85). For the 320x288 emulator image with its origin at row 45, the window math gives w1_end 1686 us, w2_start 11690 us and w2_end 13111 us at 60 Hz with a 451 us pulse; the final image's 600-frame hp_stone and Zelda DX stats runs reported te_timeouts 0."

- record_id: DEV-021
  kind: DEVICE
  topic_id: DEV
  title: "Game Boy APU register behaviour and the DIV-APU frame sequencer"
  status: VERIFIED
  verified_date: 2026-12-20
  statement: "The Game Boy APU is clocked by a 512 Hz DIV-APU counter that steps an 8-step frame sequencer: steps 0 and 4 clock length, steps 2 and 6 clock sweep and length, and step 7 clocks envelopes. A channel's length timer counts 64 at 256 Hz (256 on channel 3) and disables the channel when it reaches zero; an NRx4 write in the half of the frame where the next step does not clock length can apply an extra length clock on a disabled-to-enabled transition, and a trigger reloads an expired length to maximum, minus one when length is enabled in that half. Sweep copies the frequency to a shadow register on trigger, enables itself when period or shift is nonzero, checks overflow above 0x7FF immediately when shift is nonzero, counts the period at 128 Hz treating period 0 as 8, writes the new frequency back only when shift is nonzero, and disables the channel on overflow; clearing the direction bit after a subtraction calculation disables it too. Channels 1, 2 and 4 have their DAC on when NRx2 bits 7-3 are not all zero and channel 3's DAC is NR30 bit 7; a disabled DAC turns the channel off immediately and prevents a trigger from turning it on. Register read-back has fixed 1 bits (NR10 0x80, NRx1 0x3F, NRx4 0xBF, NR30 0x7F, NR32 0x9F, NRx3/NR31/NR41 0xFF, NR52 0x70), powering off clears NR10-NR51 to zero while leaving wave RAM intact, and writes to registers other than NR52 are ignored while off. Wave RAM reads return the byte currently addressed by the playing channel when it is on and the addressed byte otherwise."
  consequence: "vendor/gnuboy/src/sound.rs implements this model, synchronising register accesses through the shared event-driven hardware clock at the instruction's last machine cycle (DEV-022) and mixing samples on the fixed output grid. This closes all twelve Blargg cgb_sound tests; tools/tests/gnuboy_host's sound_regs case covers the read masks, power-off clearing, length expiry and sweep overflow. Savestate version 2 stores the new channel state and a version 1 state loads by rebuilding timing from the I/O registers."
  sources:
    - "Pan Docs: Audio.md, Audio_Registers.md (NR10-NR52, DIV-APU, triggering, DACs, obscure behavior), Audio_details.md"
    - "Blargg cgb_sound test sources and readme (retrio/gb-test-roms cgb_sound/source)"
    - "binjgb src/emulator.c: read_apu, write_nrx4_reg, update_sweep, update_lengths, apu_update"
    - "vendor/gnuboy/src/sound.rs, cpu.rs, hw.rs; tools/tests/gnuboy_host/main.rs sound_regs"
  verification: "On the host 2026-12-20 (core-log entry 89): all twelve Blargg cgb_sound single ROMs and the combined cgb_sound.gb pass; tools/gameboy_accuracy.py went from 1,639 to 1,701 of 4,210 (65 gained, 3 Gambatte sound-timing tests lost); the host suite passed 715 of 715 with one skip. On the watch the 2,000-frame runs averaged 10,586 us for Zelda DX with 0 over budget and 11,541 us for Harry Potter and the Sorcerer's Stone with 2 over, and the operator reported the sound build sounds good. Revised 2026-12-20 (core-log entry 90): register accesses now sync through the shared event-driven hardware clock (DEV-022) in place of the 8-cycle batch; the cgb_sound tests still pass and the host suite is 716 of 716 with one skip."

- record_id: DEV-022
  kind: DEVICE
  topic_id: DEV
  title: "The Game Boy core advances hardware lazily on I/O access and at the next due event, not once per 8-cycle batch"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "The gnuboy port keeps hardware time in half-dot units (2.097 MHz): a pending time at the current instruction boundary and a synced time already applied. The divider, timer, serial port, LCD, APU and RTC advance lazily. A register write, a sound register read and a read of DIV or TIMA first sync the hardware to the instruction's last machine cycle. Any other register read, and a write to a CGB palette index or data register (BCPS, BCPD, OCPS, OCPD), syncs only when an event is already due, because between events no other register changes and no line is rendered, so the result is the same as syncing first. At each instruction boundary the event deadline is checked so an LCD state change, timer overflow or serial completion is applied before the next instruction is fetched. The divider, timer and serial port are clocked from the CPU clock, so in CGB double-speed mode they tick twice as fast per unit of wall time, while the LCD, APU and RTC keep wall time. The cartridge RTC advances on the same half-dot clock and is synced when the RTC latch or a selected RTC register is accessed. No interrupt may be dispatched in the middle of an instruction; the event check runs only between instructions."
  consequence: "Implemented in vendor/gnuboy/src/cpu.rs (cpu_emulate), vendor/gnuboy/src/hw.rs (hw_sync, hw_schedule, timer_advance, serial_advance) and its callers in sound.rs. This replaces the fixed 8-cycle hardware batch, which had presented stale register reads and late interrupt flags between flushes. Tools/tests/gnuboy_host's timing case covers TIMA increments, overflow reload and IF, and the double-speed rate. Cycle-exact in-scanline PPU/STAT, window and sprite effects remain outside the model by agreement; they are the bulk of the Gambatte tests that stopped passing when the stale-read crutch was removed. The read and palette shortcuts are io_needs_sync and pal_write in hw.rs; they exist because Aladdin's intro polls STAT and writes 32 palette bytes on about 110 lines a frame, which cost about 6,800 syncs a frame against about 900 for Zelda DX. The raster_palette host case pins a per-line palette effect, and a loop that reads STAT and LY and writes the palette at every point of a line in both CPU speeds, to the earlier core's result."
  sources:
    - "Pan Docs CGB_Registers.md: in double-speed mode the CPU, timer and divider, serial port and OAM DMA run twice as fast, while the LCD, HDMA and all sound timings are unchanged"
    - "Blargg instr_timing (instr_timing.s, common/timer.s) and interrupt_time (interrupt_time.s): instruction-cycle timing measured through TIMA"
    - "rtc3test (aaaaaa123456789/rtc3test) timing.asm, wait.asm and tests.md: sub-second RTC write behaviour measured with the timer"
    - "vendor/gnuboy/src/cpu.rs: cpu_emulate; vendor/gnuboy/src/hw.rs: hw_sync, hw_schedule, timer_advance, serial_advance, io_needs_sync, pal_write; vendor/gnuboy/src/sound.rs: sound_read, sound_write"
    - "tools/tests/gnuboy_host/main.rs: timing, raster_palette, palette_race"
  verification: "Measured on the host 2026-12-20 (core-log entry 90): tools/gameboy_accuracy.py went from 1,701 to 1,924 of 4,210 (500 gained, 277 lost); Blargg instr_timing and interrupt_time and all three rtc3test parts pass; the host suite passed 716 of 716 with one skip, and the timing case fails on the previous core. On the watch the 2,000-frame runs averaged 10,957 us for Zelda DX with 0 over budget and 12,093 us for Harry Potter and the Sorcerer's Stone with 2 over, and the operator reported the build plays great. Revised 2026-12-22 (core-log entry 22): non-timer register reads and CGB palette writes no longer sync when no event is due. On the host the frame and audio hashes matched the previous core over 3,000 frames each of Aladdin, Zelda DX and Harry Potter and the Sorcerer's Stone and 1,500 frames each of 14 other games, and the host suite passed 734 of 734. Two deliberately broken versions of the change failed raster_palette. On the watch, 1,800 Aladdin frames went from emu_avg_us 18,512 with 1,626 over budget and 35.5 s to 15,231 with 417 over and 30.27 s, which is full speed. Zelda DX and Harry Potter and the Sorcerer's Stone measured 10,896 and 11,807 us against 10,932 and 11,857 on the previous image. The operator reported Aladdin's intro and another game working perfectly."

- record_id: FS-018
  kind: PROTOCOL
  topic_id: FS
  title: "Replaying an append-only espfs log must not rebuild the extent list per record, and it must feed the watchdog"
  status: VERIFIED
  verified_date: 2026-12-14
  statement: "The espfs root filesystem is an append-only record log whose replay walks the active half from its start and calls splice_extent for each Write record, MkFile, Truncate and Unlink. splice_extent drained the file's whole extent list, copied every non-overlapping extent into a new Vec, pushed the new extent and sorted the result -- O(extents) per write and therefore O(records^2) over a log. By 2026-12-14 the active half held 6704 records (about 2.7 MB: 4055 Write, 1528 SetAttr, 726 Truncate, mostly appends to .sh_history (1771 writes), /var/log/messages (1202), the generated /etc/rc (411) and /var/log/syslog (355)), and replay alone took roughly 50 s. The RTC watchdog is 10 s and replay ran ahead of the first feed after the mounts, so the board was reset mid-replay every boot, which appended no new records and so boot-looped. The same shape applies to any writer that appends sequentially: when a new write's offset is at or past the end of the last extent the extent list stays sorted, so the extent can simply be pushed (O(1)); overwrites still take the rebuild path. Replay also feeds the watchdog every 64 records so a large log can never starve the timer again."
  consequence: "Splice fast path in kernel/src/fs/espfs/mod.rs; the replay loop also feeds every 64 records. The fix stops the quadratic rebuild and the watchdog starve without changing on-disk format or the general overwrite path. The log growth is dominated by /var/log/messages and /var/log/syslog appending from the logger and shell history; anything that appends to those in a loop adds records. Automatic compaction was added later in core-log entry 21 and is recorded in FS-019."
  sources:
    - "kernel/src/fs/espfs/mod.rs: splice_extent, replay, compact, append"
    - "kernel/src/fs/espfs/wire.rs: HEADER_LEN, record_total_len, RecType"
    - "kernel/src/drivers/watchdog.rs and .ai/core-reference.md API-013: 10 s RTC watchdog stage 0 reset-system, boot feed points"
    - "Measurement on this watch 2026-12-14 (core-log entry 20): backup parse showed 6704 records in the active half; boot before the fix ~55-70 s, after the fix 5.7 s to the shell prompt"
  verification: "Measured on the watch 2026-12-14: with the fix the boot from reset to the shell prompt took 5.7 s (epfs mounted, RTC seeded at 3.7 s, touch ready, watchdog reset_reason Other/Unknown Reset), where the same board before the fix took about 55-70 s and the RTC watchdog reset it mid-replay as a loop. The backup at backups/espressowatch-2026-12-14T1457.bin was parsed offline to count 6704 records / 2,726,648 bytes in the active half and identify the hot files. Revised 2026-12-14 (core-log entry 21): automatic compaction is now implemented and measured in FS-019."

- record_id: FS-019
  kind: PROTOCOL
  topic_id: FS
  title: "Espfs compacts automatically at 60% active-half use when enough bytes are dead, erasing lazily with 64 KiB ROM block erases"
  status: VERIFIED
  verified_date: 2026-12-14
  statement: "Espfs compacts automatically when the active half is at least 60% used (3/5 of half_size, about 2.34 MB of the 3.9 MB half) and at least a quarter of the used space is dead (used minus live extent bytes is at least live/4). The check runs at mount after replay and at append before writing, so a filesystem that is already past the high-water mark compacts on the next boot or write; the dead-space guard stops a filesystem whose live set is above 60% from compacting on every append. Compaction erases the destination half lazily, only as far as records being written reach, instead of erasing the whole 3.9 MB half up front: aligned full 64 KiB regions use the ESP32-S3 ROM block erase at 0x40000a08 after unlock at 0x40000a2c, with 4 KiB sector erases at the half's unaligned ends. Each live file is rewritten in 16 KiB chunks, and the watchdog is fed after every erase. On this watch a 1.6 MB live set compacted in 10.4 s with lazy erases (10,446 ms in the final run) versus 18.9 s when erasing the whole half with block erases and much longer with 4 KiB sector erases alone."
  consequence: "Implemented in kernel/src/fs/espfs/mod.rs (COMPACT_HIGH_WATER_NUM/DEN, COMPACT_DEAD_DIV, should_compact, live_bytes, erase_to, COMPACT_CHUNK = 16384) and kernel/src/drivers/flash.rs (erase_block and the two .rwtext ROM wrappers). Compaction still blocks the filesystem mutex and interrupts while it runs, so a compaction takes about 10 s of wall time on a 1.6 MB live set; the watchdog feeds inside erase_to keep the 10 s RTC watchdog from resetting the board. The log still grows with appends to /var/log/messages, /var/log/syslog and .sh_history but no longer fills a half without reclaiming dead records."
  sources:
    - "kernel/src/fs/espfs/mod.rs: should_compact, live_bytes, append, compact, erase_to, COMPACT_CHUNK"
    - "kernel/src/drivers/flash.rs: erase_block, ROM_SPIFLASH_ERASE_BLOCK 0x40000a08, ROM_SPIFLASH_UNLOCK 0x40000a2c, BLOCK_SIZE 65536"
    - "esp-hal 0.23.1 ld/esp32s3/rom/esp32s3.rom.ld: esp_rom_spiflash_erase_block = 0x40000a08, esp_rom_spiflash_unlock = 0x40000a2c"
    - "Measurement on this watch 2026-12-14 (core-log entry 21): writing and deleting a 900 KB file triggered automatic compaction; console printed compacted half 0 -> 1 in 10446 ms (1602584 bytes used), df / returned to 39% used, shell and /bin worked afterward"
  verification: "Confirmed on the watch 2026-12-14: after flashing image 2,916,016 bytes sha256 af17f9d3eade614fff0c1c005a48cda35976874bc490a1fb67db793f45f41d8d, a 220x4096 dd of /dev/urandom to /big filled the active half past 60%, deleting /big and writing a small file triggered [espfs] compacting half 0 -> 1 followed by [espfs] compacted half 0 -> 1 in 10446 ms (1602584 bytes used); the shell prompt returned, df / reported 1566 of 3996 1K-blocks used (39%), and commands continued to run. Earlier builds measured 18,865 ms for the full-half erase with block erases and 10,334 ms for lazy erases. Host suite 637/637 OK and release build passed. Revised 2026-12-15 (core-log entry 24): the lazy erase left old data ahead of the log and corrupted later appends once they reached it; FS-020 records the defect and the fix. The image size quoted above is wrong, the backup showing 2,916,080 bytes for that digest."

```

- record_id: FS-020
  kind: PROTOCOL
  topic_id: FS
  title: "Espfs must make the flash ahead of the log blank before every append"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "NOR flash programming can only clear bits, so a record must be written to erased flash. Compaction (FS-019) erases the destination half only as far as it copies, and a half that has been used before still holds an older log past that point. A record programmed over it becomes the AND of both, fails its CRC, and ends the next replay there, which hides it and every record after it. The next boot appends at the same place and fails the same way, so the filesystem stops keeping anything without reporting an error. A write cut short by a reset leaves the same kind of damaged tail."
  consequence: "FsState in kernel/src/fs/espfs/mod.rs carries erased_end, the end of the flash known to be blank. append calls extend_blank, which checks each sector ahead and erases only those that are not blank, up to one record header past the record, so that replay can never run on into an older log's records. After replay, inspect_tail checks the rest of the sector holding the end of the log; if it is not blank the sector also holds live records and cannot be erased, so tail_dirty is set and mount compacts into the other half. If that compaction fails, append retries it and returns its error rather than accepting data it would lose. A failed flash write sets tail_dirty too."
  sources:
    - "kernel/src/fs/espfs/mod.rs: extend_blank, inspect_tail, blank_need, is_blank, append, compact, EspFs::mount"
    - "tools/tests/espfs_flash_tests.py and tools/tests/espfs_host/main.rs: the kernel's own espfs compiled for the host over simulated NOR flash"
    - "Partition dumps of this watch, 2026-12-14 and 2026-12-15 (core-log entries 23 and 24)"
  verification: "Found on this watch 2026-12-15: the log was stuck at flash 0xd9ffcc on a record with a bad CRC that crossed 0xda0000, where the previous day's backup shows old data beginning, and /etc/rc, rewritten every boot, read back as garbage. After the fix the first boot reported the damaged record and compacted half 1 to 0 in 10,613 ms, /etc/rc ran again and a test file survived resets. Over the following 300 hard-reset boots the log grew through 34 sectors from 0x9b0000 that all held old data, and the partition read back with 3,323 valid records and no damaged tail. Six of the seven host tests fail on the code before the fix."


- record_id: FS-021
  kind: PROTOCOL
  topic_id: FS
  title: "FAT32 must not hold the interrupt-masking filesystem lock across a whole SD read"
  status: VERIFIED
  verified_date: 2026-12-15
  statement: "This kernel's Mutex masks interrupts for the whole guard, and FatInode::read_at used to hold the FAT32 filesystem lock across the complete requested read. At the SD bus rate a 1 MiB read takes seconds, longer than the 10 s RTC watchdog timeout, so the heartbeat task could not run to feed the watchdog and the board reset during ordinary file reads. The 512-byte block wait loops in the SD driver could also spin long enough to starve the timer. In addition, read_chain walked the cluster chain from the first cluster on every call, making a sequential read quadratic in SD block reads."
  consequence: "kernel/src/fs/fat32.rs now splits read_at into 8 KiB chunks, releasing fs.lock between chunks and feeding the watchdog after each; a per-inode read cursor continues from the previous cluster when the chain and offset still match, and readdir feeds the watchdog while scanning. kernel/src/drivers/sd.rs feeds the watchdog at the start and end of block transfers and during token/busy waits, and sd::init retries the CMD0/CMD8/ACMD41/CMD58 handshake three times with the bus deselected and idled between attempts so a card left mid-frame by a reset recovers without a power cycle."
  sources:
    - "kernel/src/fs/fat32.rs: read_at, read_chain_cursor, cluster_for_read, ReadCursor, readdir"
    - "kernel/src/drivers/sd.rs: read_block, write_block, wait_for_token, try_init, init"
    - "kernel/src/arch/xtensa/sync.rs: Mutex::lock masks interrupts for the guard"
  verification: "Confirmed on the watch 2026-12-15: after flashing image 2,807,872 bytes sha256 88e0583ec0fb66c91ee0cb25d19c460ac90c803ca9bcb85e22a243b22b69aaa1 the boot log showed card ready and [fat32] mounted on /mnt/sd, and sha256sum of the 1,048,576-byte Zelda ROM on SD returned 5dee5816ed9b46cfc4a2d94f275e555dd3c5080eca00ded975a41a881a6d4c06 over SSH with uptime advancing 26,967 to 34,793 ms and no reset (reset_reason Other / Unknown Reset); gbc loaded the same 1 MiB ROM in 3,429 ms and ran 10 frames without a reset. The host suite passed 661 of 661 tests with one skip."

- record_id: FS-022
  kind: PROTOCOL
  topic_id: FS
  title: "A FAT32 directory scan must keep its chain cursor and sector between entries"
  status: VERIFIED
  verified_date: 2026-12-20
  statement: "FAT32 directory scans in this kernel read one 32-byte directory entry at a time. Reading an entry through read_dirent walked the directory's cluster chain from its first cluster on every entry and re-read the containing 512-byte sector for each of the sixteen entries that share it, so a 600-entry directory with long names cost quadratic chain reads and sixteen times too many card reads while holding the interrupt-masking filesystem lock; listing /mnt/sd/media/gb/retail over SSH failed to answer and wedged the board. A directory scan must keep its chain position and the last sector read between entries, and listings, name lookups, free-slot scans and short-name collision checks must all use that scan."
  consequence: "kernel/src/fs/fat32.rs adds DirScan, which carries the chain cursor and caches the current 512-byte sector, advancing the chain only when the byte offset crosses a cluster; FatInode::readdir stores a DirScan in its per-inode scan resumption point, and find_entry, find_free_run, short_names and readdir use it. The block reads in kernel/src/drivers/sd.rs are unchanged; the scan still runs under the filesystem lock but now walks the chain once and reads a sector per sixteen entries."
  sources:
    - "FAT32 directory entries are 32 bytes and a 512-byte sector holds sixteen; long-name entries precede the 8.3 entry they belong to (FS-002, FS-003)"
    - "kernel/src/fs/fat32.rs: DirScan, read_dirent, FatInode::readdir, find_entry, find_free_run, short_names"
    - "Measurement on this bench 2026-12-20 (core-log entry 93): listing media/gb/retail after populating 1,143 ROMs on the SD card"
  verification: "Confirmed on the watch 2026-12-20 (core-log entry 93): after the change, listing the 601-file /mnt/sd/media/gb/retail plus /mnt/sd/saves/gb over SSH completed in 0.79 s; before it the same listing failed to answer and the board stopped answering SSH. gbc loaded a ROM at the end of the 601-file folder (Zool - Ninja of the 'Nth' Dimension) and ran 30 frames, and ran zelda_dx.gbc and Super Mario Land from the new media paths with saves directed to saves/gbc and saves/gb; the host suite passed 716 of 716 with one skip."

- record_id: DEV-023
  kind: DEVICE
  topic_id: DEV
  title: "A graphics program owns the glass and its margins through /dev/glass layouts and reads its input from /dev/input/event0"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "A graphics program such as the Launcher, Files or gbc sets its margin layout with GLASS_SET_LAYOUT (0x4B03): thirteen 12-byte slots (left column 0-4, right column 5-9, bottom strip 10-12), each a Linux key code, SLOT_SHOWN, SLOT_ARROW and SLOT_ACCENT flags and an 8-byte label. It asks for graphics with GLASS_GRAPHICS (0x4B02, 1 holds, 0 releases), and the ownership rules of API-027 decide whether it is shown. The kernel draws the shown owner's layout in the margin chrome (DEV-011), repaints it on every change of hands, and repaints only the changed slots when the owner changes its own layout. A press on a shown slot with a nonzero code arrives on /dev/input/event0 as that key with one haptic tap, framebuffer touches arrive as single-touch events, and the power key arrives as KEY_POWER (API-028); hidden slots are black and inert. GLASS_BLIT (0x4B04, owner only) writes an RGB565 image anywhere on the 410x502 glass. Owning the glass parks only the console's drawing; a program that needs the network parked holds WLAN_PARK (8, root) on /dev/wlan0, which parks Wi-Fi, the network stack, Reticulum, GNSS and the status strip until released or the holder is reaped. The earlier /dev/touch0 app and home modes (TOUCH_IOC_APP_MODE 0x4905, TOUCH_IOC_APP_BUTTON 0x4906, TOUCH_IOC_HOME_MODE 0x4907, TOUCH_IOC_APP_TAP 0x4908) and the /dev/wlan0 emulator requests (WLAN_EMU_MODE 5, WLAN_EMU_STOP 6, WLAN_EMU_STATE 7) were removed on 2026-12-22."
  consequence: "kernel/src/drivers/glass.rs keeps the holders, their layouts and the last painted layout and calls margins::paint_layout or margins::paint_layout_changed from reconcile; it also answers GLASS_BLIT through co5300::push_rect_ctrl. kernel/src/drivers/touch.rs sends layout keys and framebuffer touches to kernel/src/drivers/input.rs while a layout owner holds the glass, queues the console's own margin buttons only while the glass shows text, and drops input while it is frozen. kernel/src/drivers/wifi.rs holds WLAN_PARK requests, and the net loop, GNSS and the status strip test parked(). userland/apps/src/glass_input.rs is the shared client: the Launcher and Files use APP_LAYOUT with key codes, and gbc uses inert labelled slots and reads its margin buttons from TOUCH_IOC_POINTS so two-finger presses work. docs/ARCHITECTURE.md describes the whole arrangement."
  sources:
    - "kernel/src/drivers/glass.rs: GLASS_GRAPHICS, GLASS_SET_LAYOUT, GLASS_BLIT, request, set_layout, blit, reconcile"
    - "kernel/src/drivers/margins.rs: paint_layout, paint_layout_changed, layout_column_pixel; kernel/src/drivers/margins_geom.rs: Slot, Layout, slot_at, fb_point, fb_clamp"
    - "kernel/src/drivers/touch.rs: service, EvGesture, EvEmit; kernel/src/drivers/input.rs; kernel/src/drivers/button.rs: KEY_POWER"
    - "kernel/src/drivers/wifi.rs: WLAN_PARK, parked, park_process_exit"
    - "userland/apps/src/glass_input.rs; userland/apps/src/bin/launcher.rs; userland/apps/src/bin/files.rs; userland/apps/src/bin/gbc.rs; docs/ARCHITECTURE.md"
    - "tools/tests/margin_host/main.rs: case_layout_slots, case_fb_tap, case_gbc_faces"
    - "Measurement on this watch 2026-12-20 (core-log entry 96)"
    - "Measurement on this watch 2026-12-22 (core-log entries 11, 15, 16, 17 and 18 in the rolled-over log)"
  verification: "Confirmed on the watch 2026-12-20 (core-log entry 96): the Files app launched from the serial console entered app mode, displayed the launcher and relabelled margins, accepted the margin buttons for navigation, and exited back to the main chrome on Quit; killing the process restored the main margins and Wi-Fi. The host suite passed 717 of 717 with one skip, and the operator reported `looks great. pass`. Revised 2026-12-20 (core-log entry 97): the Files app list was compacted to one 20 px 2x Lumen cell per entry with 18 visible rows and PgUp/PgDn paging by 18 (the 42 px layout left too much space per item), and the operator reported `looks great. pass`. Revised 2026-12-20 (core-log entry 98): the selected label now scrolls as a marquee when it does not fit: 1 s at the start, left at 40 px/s until the end is visible, 1 s hold, snap back to the start, 1 s wait, repeat; the operator reported `works perfect now. pass`. Revised 2026-12-20 (core-log entry 100): the Files app gained a virtual storage root above /mnt/sd, reached by Up from the SD card root, whose one entry is labelled `SD Storage` and opens /mnt/sd; the operator reported `Looks good. pass`. Revised 2026-12-20 (core-log entry 2 in the rolled-over log): the Files app virtual storage root now carries a single `Filesystem` entry opening `/`, replacing the SD Storage entry and the planned Internal Storage entry, with `/mnt/sd` reached through the filesystem tree; the operator reported `pass`. Revised 2026-12-20 (core-log entry 3 in the rolled-over log): the new `launcher` app also claims app mode, draws a static 4x4 grid of 64x64 tiles with native 32x32 icons, exhibits the PgUp/PgDn/Up/Enter/Quit app margins on the glass, and exits on Quit; the operator reported `looks good. pass`. Revised 2026-12-20 (core-log entry 10 in the rolled-over log): the Launcher now runs at boot from `/etc/services.d/launcher.service` and claims a separate home mode through `TOUCH_IOC_HOME_MODE` (0x4907); home mode owns the framebuffer and margin buttons while leaving the status strip, GNSS and Wi-Fi running, parks only the panel console's drawing, and the panel shell remains alive as fallback; the operator reported `works good. pass`. Revised 2026-12-22 (core-log entry 11 in the rolled-over log): the kernel now queues framebuffer touch-downs for the app or home owner through `TOUCH_IOC_APP_TAP` (0x4908), and app or emulator mode suspends home mode and returns it to the home launcher when the app leaves; tapping the Launcher's FILES icon starts `/bin/files`, quitting Files returns to the Launcher without a console flash, and the operator reported `works good. pass`. Revised 2026-12-22 (core-log entry 15 in the rolled-over log): the EMU_MODE, APP_MODE, HOME_MODE, EMU_OWNER and HOME_SUSPENDED flags were replaced by seat0 glass ownership in kernel/src/drivers/glass.rs (API-027); the mode ioctls are now shims that request graphics with a kind choosing the margin layout and network parking, the Launcher joins seat0 with GLASS_SETCTTY so the programs it starts own the glass and return it on exit, and the operator passed Files and gbc-menu from the Launcher. Revised 2026-12-22 (core-log entry 16 in the rolled-over log): the Launcher and Files moved to owner-set margin layouts on /dev/glass and Linux input events on /dev/input/event0 (API-028), Files no longer parks the network, the power key quits Files as KEY_POWER, and the operator reported `works great. pass`. Revised 2026-12-22 (core-log entry 17 in the rolled-over log): gbc moved off emulator mode onto the same interface, plus GLASS_BLIT (0x4B04, owner only) to draw its control cluster anywhere on the glass and a WLAN_PARK (8, root) request on /dev/wlan0 that parks Wi-Fi, Reticulum, GNSS and the status strip until released or the holder exits; no program uses the app, home or emulator mode ioctls any more, and the operator reported `works great. pass`. Revised 2026-12-22 (core-log entry 18 in the rolled-over log): the app, home and emulator mode ioctls and their kernel paths were removed and the record rewritten for the layout interface; the Launcher, Files, gbc-menu and gbc, a root take from serial and a non-root SSH refusal passed on the watch, and the operator reported `works great. pass`."


- record_id: DEV-024
  kind: DEVICE
  topic_id: DEV
  title: "Reading a CGB palette data register returns palette memory at the selected index, so after an auto-incrementing write it is the next byte"
  status: VERIFIED
  verified_date: 2026-12-22
  statement: "BCPS (FF68) and OCPS (FF6A) select a byte of the 64-byte background or object palette memory in bits 0-5, with bit 7 set to advance the index after each write to BCPD (FF69) or OCPD (FF6B). Reading BCPD or OCPD returns the palette memory byte at the index currently selected, so after an auto-incrementing write the read gives the following byte, not the byte just written."
  consequence: "vendor/gnuboy/src/hw.rs pal_write keeps the BCPD and OCPD read value equal to palette memory at the selected index after every index write and data write. Before this, a data write left the written byte as the read value even after the index advanced; Alice in Wonderland fades by reading colours back through BCPD, darkening them and writing them back, so its fades flashed through unrelated colours and its title screen kept wrong colours. Across the 543 GBC images on the card over 900 frames, only Alice in Wonderland, Little Nicky, and Pooh and Tigger's Hunny Safari changed. Palette memory is inaccessible to the CPU during mode 3 on hardware (writes ignored, though they still advance the index, and reads return 0xFF); the core does not model that lockout, and no game found so far depends on it."
  sources:
    - "Pan Docs (gbdev/pandocs) Palettes.md: BCPS/BGPI and BCPD/BGPD, OCPS/OBPI and OCPD/OBPD, and the mode-3 access note"
    - "vendor/gnuboy/src/hw.rs: pal_write"
    - "tools/tests/gnuboy_host/main.rs: palette_readback"
    - "gambatte-libretro (libretro/gambatte-libretro), built on the host as a reference for the Alice in Wonderland intro frames"
    - "Measurement on this watch 2026-12-22 (core-log entry 23)"
  verification: "Confirmed 2026-12-22 (core-log entry 23): over 1,800 Alice in Wonderland intro frames compared with gambatte, the average pixel mismatch fell from 19.4% to 1.8% and the frames more than 5% off from 1,132 to 100, the rest being animation steps a frame apart. Pooh and Tigger's Hunny Safari fell from 16.2% to 5.5% and Little Nicky from 4.5% to 4.2% over 900 frames. The palette_readback host case fails on the previous core and passes, and the host suite passed 735 of 735. On the watch, 600 Alice frames ran at full speed with emu_avg_us 10,989, and the operator reported the intro and another game working perfectly."
---

## 6. Record template

```yaml
- record_id: <TOPIC>-<NNN>
  kind: BOARD | SOC | FLASH | DEVICE | PROTOCOL | EXTERNAL | TOOLCHAIN
  topic_id: <TOPIC>
  title: "Short noun phrase"
  status: VERIFIED | SOURCED | INFERRED
  verified_date: YYYY-MM-DD
  statement: "What the source says, with exact values and units"
  consequence: "What it means for this project, or where it is implemented"
  sources:
    - "Document or repository, revision/path/symbol, or datasheet name and revision"
  verification: "How and when it was confirmed, or why it is not yet confirmed; then any 'Revised <date> (core-log entry N): ...' notes"
```

---

## 7. Maintenance boundary

- Keep external facts, their sources, and their verification status here.
- Facts shared with the upstream EspressoOS project or with TinyNode belong to those projects' references, not this file. TinyNode's reference is archived in `.ai/archived_logs/` and remains live in the TinyNode repository; cite it rather than copying it record by record.
- Keep build results, failures, rationale, and chronology in `core-log.md`; cite a log entry number in `verification` instead of repeating it. An image's size and hash are log material, not reference material.
- Do not add speculative records for topics that have not been looked up. An unanswered question stays out of this file until a source answers it.
- Keep this file current rather than historical: when a record's source is replaced by a newer document or tool version, or its fact changes, revise the record in place and let git and `core-log.md` carry the history (section 1).
- A record whose status is SOURCED is a to-do with a citation: the first hardware or tool observation that confirms it should move it to VERIFIED and date it. BRD-006 was confirmed on 2026-12-12 by RMT frames whose colours the operator checked by eye (core-log entry 76). FS-001, FS-003 and FS-004 were confirmed on 2026-12-10 by a power-cut test and a fragmentation test (core-log entry 22), SSH-001 by the channel-window measurement in entry 13, and FS-009 by the interrupted deletion in entry 27.
- A `core-syntax.md` audit is required whenever this file changes, per `.ai/core.md`.

```yaml
last_reviewed: 2026-12-22
```

---

## 8. Retired record ids

These ids are no longer records. Each one's facts that are still true were carried into the record named, so code, documents and log entries that cite a retired id should be read as citing that record. The full text is in git history.

| Retired id | Now in | What it said |
|---|---|---|
| DEV-006 | (none) | The BMP581's register order and XLSB-first counts. That part is fitted to the Waveshare ESP32-S3-LCD-1.47B and not to this board, so the fact has no successor here; the text is in git history. |

Records BRD-001 to BRD-006, SOC-001 to SOC-002, FLS-001 to FLS-003 and DEV-001 to DEV-005 were not retired. They were rewritten in place on 2026-12-13 for the T-Watch Ultra, because they describe the board this project targets and the board changed. Their previous text, which described the Waveshare ESP32-S3-LCD-1.47B, is in git history at the commit before core-log entry 37.

---
