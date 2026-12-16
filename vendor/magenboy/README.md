# magenboy_core (vendored)

Game Boy / Game Boy Color emulator core from [alloncm/MagenBoy](https://github.com/alloncm/MagenBoy)
at commit `0f8770adb5b11d801d37ab926c8a60fe3d2ad286` (2025-06-21), GPL-3.0-only.
See `LICENSE` for the upstream licence.

Local changes for EspressoWatch userland:

- `extern crate alloc` and the `global_static_alloctor` helpers allocate through the
  global allocator instead of a 16 MB static array.
- `machine::mbc_initializer::initialize_mbc` borrows the ROM slice instead of copying it
  and returns a boxed MBC trait object.
- The PPU screen buffers, VRAM, WRAM and APU sample buffer use heap `Vec`s so the core
  object stays small enough to construct on the 16 KB user task stack.
- `audio_device::AudioDevice::push_buffer` takes a slice.
- `log` is compiled with `max_level_off`.
