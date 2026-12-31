//! The bridge of an instrument whose strings are in SI units: up to four modes that turn the force of the strings into speed.
//!
//! Each mode is a passive band-pass (its real part is positive at every frequency), so the strings lose energy to it and get back
//! only what it holds.

use crate::math::{sin_f32, PI};
use crate::simd::F32x4;

#[derive(Copy, Clone, Debug)]
pub struct BodyMode {
    pub freq_hz: f32,
    pub q: f32,
    /// Speed for one newton at the peak, in s/kg.
    pub mobility: f32,
}

#[derive(Clone)]
pub struct BodyModes {
    gain: [f32; 4],
    a1: [f32; 4],
    a2: [f32; 4],
    x1: f32,
    x2: f32,
    y1: [f32; 4],
    y2: [f32; 4],
}

impl BodyModes {
    pub const fn new() -> Self {
        Self { gain: [0.0; 4], a1: [0.0; 4], a2: [0.0; 4], x1: 0.0, x2: 0.0, y1: [0.0; 4], y2: [0.0; 4] }
    }

    /// `scale` multiplies all mobilities.
    pub fn tune(&mut self, modes: &[BodyMode; 4], scale: f32, sample_rate: f32) {
        for (m, mode) in modes.iter().enumerate() {
            // Low modes are close to the edge of stability, so these must be exact near 1: no `exp_f32` and `cos_f32` here.
            let x = 0.5 * PI * mode.freq_hz / (mode.q * sample_rate);
            let r = (1.0 - x) / (1.0 + x);
            let half = sin_f32(PI * mode.freq_hz / sample_rate);
            self.gain[m] = 0.5 * (1.0 - r * r) * mode.mobility * scale;
            self.a1[m] = 2.0 * r * (1.0 - 2.0 * half * half);
            self.a2[m] = -r * r;
        }
    }

    pub fn reset(&mut self) {
        (self.x1, self.x2, self.y1, self.y2) = (0.0, 0.0, [0.0; 4], [0.0; 4]);
    }

    /// Takes the force of all strings in newtons, returns the speed of the bridge in m/s.
    #[inline(always)]
    pub fn process(&mut self, force: f32) -> f32 {
        let y1 = F32x4::load(&self.y1);
        let y = (F32x4::load(&self.gain) * F32x4::splat(force - self.x2)
            + F32x4::load(&self.a1) * y1
            + F32x4::load(&self.a2) * F32x4::load(&self.y2))
        .sanitize();
        self.x2 = self.x1;
        self.x1 = force;
        self.y2 = y1.to_array();
        self.y1 = y.to_array();
        y.sum()
    }
}

impl Default for BodyModes {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_peak_has_the_given_mobility() {
        let off = BodyMode { freq_hz: 5000.0, q: 1.0, mobility: 0.0 };
        let mut b = BodyModes::new();
        b.tune(&[BodyMode { freq_hz: 200.0, q: 20.0, mobility: 0.03 }, off, off, off], 1.0, 48_000.0);
        let mut peak = 0.0f32;
        for n in 0..48_000 {
            let v = b.process((std::f32::consts::TAU * 200.0 * n as f32 / 48_000.0).sin());
            if n > 40_000 {
                peak = peak.max(v.abs());
            }
        }
        assert!((peak - 0.03).abs() < 0.001, "{peak}");
    }
}
