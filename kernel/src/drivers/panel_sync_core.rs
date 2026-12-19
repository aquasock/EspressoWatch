//! Pure timing rules for the panel's tearing-effect synchronisation.
//!
//! Kept free of driver dependencies so the same acceptance and safe-window
//! arithmetic the kernel runs can be compiled and tested on the host.

/// The panel's tearing-effect output.
pub const TE_PIN: u8 = 6;
/// Panel height in scanned rows, matching `co5300::PANEL_H`.
pub const PANEL_H: u32 = 502;
/// Rows from the top of the glass to the drawable window, matching
/// `co5300::ORIGIN_Y`.
pub const ORIGIN_Y: u32 = 45;
/// Plausible frame periods for a TE pulse: 25 Hz to 200 Hz. A measured pulse
/// outside this range is noise, not a frame boundary.
pub const PERIOD_MIN_US: u32 = 5_000;
pub const PERIOD_MAX_US: u32 = 40_000;
/// Upper bound on one wait for a TE edge, a little over one 60 Hz refresh so a
/// missed edge is reported instead of stalling the sender.
pub const WAIT_TIMEOUT_MS: u64 = 25;
/// Safety margin subtracted from both ends of a start window for the window
/// command and refill latency before the first pixel byte.
pub const MARGIN_US: u32 = 250;
/// Bus throughput used to budget a pixel write: 80 MHz on four lanes is
/// 40 MB/s, so 320x288 RGB565 is about 4.6 ms plus fixed overhead.
pub const BUS_BYTES_PER_US: u32 = 40;
pub const WRITE_OVERHEAD_US: u32 = 600;

/// A measured tearing-effect waveform: rising edges one `period_us` apart,
/// with the line high for `high_us` after each one. TEON M=0 holds TE high
/// through the vertical porch (VFP and VBP), so the rising edge is the end of
/// the last active line and the falling edge is the start of the next frame's
/// first active line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TeTiming {
    pub period_us: u32,
    pub high_us: u32,
}

/// Accepts a measured period and pulse width only when they can be a real
/// frame boundary: a plausible period with a pulse shorter than the period.
pub fn classify(period_us: u32, high_us: u32) -> Option<TeTiming> {
    if period_us < PERIOD_MIN_US || period_us > PERIOD_MAX_US {
        return None;
    }
    if high_us == 0 || high_us >= period_us {
        return None;
    }
    Some(TeTiming { period_us, high_us })
}

/// Conservative duration of one whole-frame write in microseconds.
pub fn write_budget_us(width_px: u32, height_px: u32) -> u32 {
    let bytes = width_px.saturating_mul(height_px).saturating_mul(2);
    bytes / BUS_BYTES_PER_US + WRITE_OVERHEAD_US
}

/// Safe start phases within one frame, measured from the TE rising edge.
///
/// Rows are scanned top to bottom during the low part of TE. A write that
/// starts in the first window writes its rows before the beam reaches them, so
/// the whole new frame is shown. A write that starts in the second window
/// begins after the beam has passed the image's last row and finishes before
/// the beam returns to its first row on the next frame, so the whole new frame
/// is shown one refresh later. Starting anywhere else shows old rows above new
/// ones, which is the visible tear.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Windows {
    pub w1_end: u32,
    pub w2_start: u32,
    pub w2_end: u32,
}

pub fn windows(t: TeTiming, top: u32, height: u32, write_us: u32) -> Windows {
    let active = t.period_us.saturating_sub(t.high_us);
    // Round the row time up: the beam is never assumed to be further along
    // than it really is.
    let row_us = (active + PANEL_H - 1) / PANEL_H;
    let beam_top = t.high_us.saturating_add(top.saturating_mul(row_us));
    let beam_bottom = t
        .high_us
        .saturating_add(top.saturating_add(height).saturating_mul(row_us));
    let w1_end =
        core::cmp::min(beam_top, beam_bottom.saturating_sub(write_us)).saturating_sub(MARGIN_US);
    let w2_start = beam_bottom.saturating_add(MARGIN_US);
    let w2_end = t
        .period_us
        .saturating_add(beam_top)
        .saturating_sub(write_us.saturating_add(MARGIN_US));
    Windows {
        w1_end,
        w2_start,
        w2_end,
    }
}

impl Windows {
    /// Whether a write may start at `phase` (time since the rising edge).
    pub fn allows(&self, phase: u32) -> bool {
        phase <= self.w1_end
            || (self.w2_start <= self.w2_end && phase >= self.w2_start && phase <= self.w2_end)
    }

    pub fn second_valid(&self) -> bool {
        self.w2_start <= self.w2_end
    }
}
