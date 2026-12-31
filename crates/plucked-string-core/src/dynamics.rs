//! Level control at the output of an instrument.

use crate::math::{abs_f32, clamp, exp2_f32, exp_f32, one_pole_coeff, sanitize, tanh_f32, TWO_PI};
use crate::simd::F32x4;

/// RMS threshold = 0.095 (-20.4 dBFS RMS -> gentle musical optical glue for DAW-ready loudness)
const RMS_THRESH_SQ: f32 = 0.095 * 0.095;
/// Transparent peak-limiter knee (instant peak capture + single-stage 0.085 ms smooth attack /
/// 180 ms slow release -> zero transient soft_ceil clipping AND zero bass-cycle IM buzz!)
const PEAK_THRESH: f32 = 0.60;
/// Wide smooth C1-continuous emergency safety ceiling (never engages on normal or ff acoustic playing)
const SOFT_KNEE_T: f32 = 0.82;
const SOFT_KNEE_CEIL: f32 = 0.96;
const SOFT_KNEE_SPAN: f32 = SOFT_KNEE_CEIL - SOFT_KNEE_T;

/// Leaves everything up to 0.82 as it is and stays below 0.96.
#[inline]
pub fn soft_ceil(x: f32) -> f32 {
    let ax = abs_f32(x);
    if ax <= SOFT_KNEE_T {
        x
    } else {
        let mag = SOFT_KNEE_T + SOFT_KNEE_SPAN * tanh_f32((ax - SOFT_KNEE_T) / SOFT_KNEE_SPAN);
        if x < 0.0 { -mag } else { mag }
    }
}

/// A stereo shelf of the first order around 1.8 kHz for the tone of an instrument.
#[derive(Copy, Clone, Debug, Default)]
pub struct Shelf {
    gain: f32,
    rate: f32,
    pub state: [f32; 2],
}

impl Shelf {
    /// `tone` 1 is 12 dB more highs, -1 is 12 dB less.
    pub fn set(&mut self, tone: f32, sample_rate: f32) {
        self.gain = exp2_f32(12.0 / 6.0206 * tone) - 1.0;
        self.rate = 1.0 - exp_f32(-TWO_PI * 1800.0 / sample_rate);
    }

    #[inline(always)]
    pub fn process(&mut self, side: usize, x: f32) -> f32 {
        let s = &mut self.state[side];
        *s += (x - *s) * self.rate + 1e-20;
        x + self.gain * (x - *s)
    }
}

/// Smoothed gain, true-RMS optical leveler with a 130 Hz sidechain high-pass, peak limiter and safety ceiling.
///
/// 28 ms RMS integration has no bass-cycle ripple; 18 ms attack and 220 ms release keep acoustic clarity.
#[derive(Clone)]
pub struct OutputLeveler {
    gain_smooth: f32,
    rms_sq_env: f32,
    sc_hp: [f32; 2],
    sc_hp_a: f32,
    comp_gain_smooth: f32,
    peak_env: f32,
    peak_gain_smooth: f32,
    gain_alpha: f32,
    rms_alpha: f32,
    gain_att: f32,
    gain_rel: f32,
    peak_att: f32,
    peak_rel: f32,
}

impl OutputLeveler {
    /// Ready for 48 kHz. `prepare` sets it for other rates.
    pub const fn new(gain: f32) -> Self {
        Self {
            gain_smooth: gain,
            rms_sq_env: 0.0,
            sc_hp: [0.0; 2],
            sc_hp_a: 0.9831,
            comp_gain_smooth: 1.0,
            peak_env: 0.0,
            peak_gain_smooth: 1.0,
            gain_alpha: 0.010417,
            rms_alpha: 0.0007437,
            gain_att: 0.0011567,
            gain_rel: 0.00009469,
            peak_att: 0.0257,
            peak_rel: 0.000130,
        }
    }

    /// Keeps the smoothed gain where it is.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sample_rate;
        self.sc_hp_a = one_pole_coeff(130.0, sr);
        self.gain_alpha = 1.0 - one_pole_coeff(80.0, sr);
        self.rms_alpha = 1.0 - exp_f32(-1.0 / (0.028 * sr).max(1.0));
        self.gain_att = 1.0 - exp_f32(-1.0 / (0.018 * sr).max(1.0));
        self.gain_rel = 1.0 - exp_f32(-1.0 / (0.220 * sr).max(1.0));
        self.peak_att = 1.0 - exp_f32(-1.0 / (0.000085 * sr).max(1.0));
        self.peak_rel = 1.0 - exp_f32(-1.0 / (0.180 * sr).max(1.0));
        self.clear();
    }

    /// Forgets the past and starts at `gain`.
    pub fn reset(&mut self, gain: f32) {
        self.clear();
        self.gain_smooth = gain;
    }

    fn clear(&mut self) {
        self.rms_sq_env = 0.0;
        self.sc_hp = [0.0; 2];
        self.comp_gain_smooth = 1.0;
        self.peak_env = 0.0;
        self.peak_gain_smooth = 1.0;
    }

    /// One stereo sample at the wanted `gain`.
    #[inline(always)]
    pub fn process(&mut self, left: f32, right: f32, gain: f32) -> (f32, f32) {
        self.gain_smooth += (gain - self.gain_smooth) * self.gain_alpha;

        // DAW-calibrated studio drive (matches standard VSTi loudness with ample linear headroom)
        let drive = self.gain_smooth * 0.84;
        // Left and right in two lanes
        let dry = (F32x4::new([left, right, 0.0, 0.0]) * F32x4::splat(drive)).sanitize();

        // 130 Hz sidechain HPF (68% HPF + 32% fullband) prevents low E2/A0 boom from pumping treble sparkle
        let hp = F32x4::splat(1.0 - self.sc_hp_a) * dry
            + F32x4::splat(self.sc_hp_a) * F32x4::new([self.sc_hp[0], self.sc_hp[1], 0.0, 0.0]);
        let hp = hp.sanitize();
        let side = dry - F32x4::splat(0.68) * hp;
        let hp = hp.to_array();
        self.sc_hp = [hp[0], hp[1]];

        // Stereo-linked max-channel true-RMS energy integration (catches panned treble & bass peaks equally!)
        let square = (side * side).to_array();
        let inst_sq = square[0].max(square[1]);
        self.rms_sq_env = sanitize(self.rms_sq_env + (inst_sq - self.rms_sq_env) * self.rms_alpha);

        // Gentle optical gain curve computed smoothly in power domain (no sqrt/log needed)
        let target_comp_g = if self.rms_sq_env > RMS_THRESH_SQ {
            let ratio = self.rms_sq_env / RMS_THRESH_SQ;
            1.0 / (1.0 + 0.32 * (ratio - 1.0))
        } else {
            1.0
        };
        let target_comp_g = clamp(target_comp_g, 0.45, 1.0);
        let g_rate = if target_comp_g < self.comp_gain_smooth { self.gain_att } else { self.gain_rel };
        self.comp_gain_smooth += (target_comp_g - self.comp_gain_smooth) * g_rate;

        let makeup = self.comp_gain_smooth * 1.15;
        let made = (dry * F32x4::splat(makeup)).sanitize();

        // Transparent peak-hold envelope + single-stage attack / slow-release leveler:
        // Eliminates 2-stage attack lag so ff 6-string strum transients NEVER slam into soft_ceil!
        let peak = made.abs().to_array();
        let inst_pk = peak[0].max(peak[1]);
        if inst_pk > self.peak_env {
            self.peak_env = inst_pk;
        } else {
            self.peak_env = sanitize(self.peak_env + (inst_pk - self.peak_env) * self.peak_rel);
        }
        let target_pk_g = if self.peak_env > PEAK_THRESH {
            clamp(PEAK_THRESH / self.peak_env, 0.35, 1.0)
        } else {
            1.0
        };
        let pg_rate = if target_pk_g < self.peak_gain_smooth { self.peak_att } else { self.peak_rel };
        self.peak_gain_smooth += (target_pk_g - self.peak_gain_smooth) * pg_rate;

        let out = (made * F32x4::splat(self.peak_gain_smooth)).sanitize().to_array();
        (soft_ceil(out[0]), soft_ceil(out[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loud_input_stays_below_the_ceiling_and_quiet_input_keeps_its_level() {
        let mut out = OutputLeveler::new(1.0);
        out.prepare(48_000.0);
        let mut peak = 0.0f32;
        for n in 0..48_000 {
            let x = crate::math::sin_f32((n % 480) as f32 / 480.0 * crate::math::TWO_PI);
            let (l, r) = out.process(8.0 * x, -8.0 * x, 1.0);
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak <= SOFT_KNEE_CEIL, "peak={peak}");
        out.reset(1.0);
        let (l, _) = out.process(0.01, 0.01, 1.0);
        assert!((l - 0.01 * 0.84 * 1.15).abs() < 1e-6, "l={l}");
    }
}
