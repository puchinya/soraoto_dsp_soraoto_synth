//! The strings hear each other and the body through the bridge.

use crate::math::{clamp, cos_f32, exp_f32, one_pole_coeff, sanitize, PI, TWO_PI};
use crate::simd::F32x4;

/// Couples `N` strings at one bridge: a band-limited sum of the other strings, and three low modes of the body that push back.
///
/// For every sample: [`begin`](Self::begin), then for each string [`drive`](Self::drive) and [`collect`](Self::collect), then
/// [`finish`](Self::finish).
#[derive(Clone)]
pub struct BridgeCoupling<const N: usize> {
    last_bus: f32,
    last_raw: f32,
    last_string_lp: [f32; N],
    force: [f32; N],
    hp_state: f32,
    hp_a: f32,
    lp_a: f32,
    // Bidirectional low-frequency body mode resonators (passive reactive feedback)
    mode_g: [f32; 4],
    mode_a1: [f32; 4],
    mode_a2: [f32; 4],
    mode_x1: [f32; 4],
    mode_x2: [f32; 4],
    mode_y1: [f32; 4],
    mode_y2: [f32; 4],
}

impl<const N: usize> BridgeCoupling<N> {
    /// Ready for 48 kHz. `prepare` and `tune` set it for other rates.
    pub const fn new() -> Self {
        Self {
            last_bus: 0.0,
            last_raw: 0.0,
            last_string_lp: [0.0; N],
            force: [0.0; N],
            hp_state: 0.0,
            hp_a: 0.9915,
            lp_a: 0.7953,
            mode_g: [0.00045, 0.00067, 0.00095, 0.0],
            mode_a1: [-1.9980, -1.9960, -1.9930, 0.0],
            mode_a2: [0.9991, 0.9986, 0.9981, 0.0],
            mode_x1: [0.0; 4],
            mode_x2: [0.0; 4],
            mode_y1: [0.0; 4],
            mode_y2: [0.0; 4],
        }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.lp_a = one_pole_coeff(1750.0, sample_rate);
        self.hp_a = one_pole_coeff(65.0, sample_rate);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.last_bus = 0.0;
        self.last_raw = 0.0;
        self.last_string_lp = [0.0; N];
        self.force = [0.0; N];
        self.hp_state = 0.0;
        self.mode_x1 = [0.0; 4];
        self.mode_x2 = [0.0; 4];
        self.mode_y1 = [0.0; 4];
        self.mode_y2 = [0.0; 4];
    }

    /// Sets the three modes of the body without touching their state.
    pub fn tune(&mut self, freqs_hz: [f32; 3], qs: [f32; 3], sample_rate: f32) {
        for m in 0..3 {
            let r = clamp(exp_f32(-PI * freqs_hz[m] / (qs[m] * sample_rate)), 0.0, 0.9992);
            self.mode_g[m] = 0.5 * (1.0 - r * r);
            self.mode_a1[m] = -2.0 * r * cos_f32(TWO_PI * freqs_hz[m] / sample_rate);
            self.mode_a2[m] = r * r;
        }
    }

    /// Moves the body on by one sample and returns its push on the strings.
    ///
    /// The negative reactive return acts as passive mechanical loading at the exact mode resonance (zero runaway) while
    /// feeding back phase-shifted bloom of cavity, top and back.
    #[inline(always)]
    pub fn begin(&mut self, body_gain: f32) -> f32 {
        // One lane per mode; the fourth stays 0.
        let raw_in = F32x4::splat(self.last_raw);
        let (x1, y1) = (F32x4::load(&self.mode_x1), F32x4::load(&self.mode_y1));
        let y = F32x4::load(&self.mode_g) * (raw_in - F32x4::load(&self.mode_x2))
            - F32x4::load(&self.mode_a1) * y1
            - F32x4::load(&self.mode_a2) * F32x4::load(&self.mode_y2);
        self.mode_x2 = x1.to_array();
        self.mode_x1 = raw_in.to_array();
        self.mode_y2 = y1.to_array();
        self.mode_y1 = y.sanitize().to_array();
        let y_modes = self.mode_y1;
        clamp(-(y_modes[0] * 0.48 + y_modes[1] * 0.36 + y_modes[2] * 0.16) * body_gain, -0.045, 0.045)
    }

    /// What string `s` receives: the other strings, without itself, and the body.
    #[inline(always)]
    pub fn drive(&self, s: usize, sympathetic_gain: f32, body: f32, admittance: f32) -> f32 {
        (self.last_bus - self.last_string_lp[s]) * sympathetic_gain + body * admittance
    }

    /// Takes the bridge force of string `s`. The other strings hear it with the next sample.
    #[inline(always)]
    pub fn collect(&mut self, s: usize, force: f32) {
        self.force[s] = force;
    }

    /// Closes the sample. `force` is the sum of all strings.
    #[inline(always)]
    pub fn finish(&mut self, force: f32) {
        self.last_raw = sanitize(force);
        // The lowpass of all strings, four at once.
        let (new, old) = (F32x4::splat(1.0 - self.lp_a), F32x4::splat(self.lp_a));
        let mut lp = self.last_string_lp.chunks_exact_mut(4);
        let mut forces = self.force.chunks_exact(4);
        for (lp, f) in (&mut lp).zip(&mut forces) {
            let now = new * F32x4::new([f[0], f[1], f[2], f[3]]) + old * F32x4::new([lp[0], lp[1], lp[2], lp[3]]);
            lp.copy_from_slice(&now.sanitize().to_array());
        }
        let (lp, f) = (lp.into_remainder(), forces.remainder());
        if !lp.is_empty() {
            let four = |v: &[f32]| F32x4::new([v[0], v.get(1).copied().unwrap_or(0.0), v.get(2).copied().unwrap_or(0.0), 0.0]);
            let now = (new * four(f) + old * four(lp)).sanitize().to_array();
            let n = lp.len();
            lp.copy_from_slice(&now[..n]);
        }
        // Band-limited (65 Hz .. 1750 Hz) bridge bus for musical harmonic sympathy
        let mut bus = self.last_string_lp[0];
        for s in 1..N {
            bus += self.last_string_lp[s];
        }
        self.hp_state = sanitize((1.0 - self.hp_a) * bus + self.hp_a * self.hp_state);
        self.last_bus = sanitize(bus - self.hp_state);
    }
}

impl<const N: usize> Default for BridgeCoupling<N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_hears_the_others_but_not_itself() {
        let mut bridge = BridgeCoupling::<4>::new();
        bridge.prepare(48_000.0);
        let (mut own, mut other) = (0.0f32, 0.0f32);
        for n in 0..9600 {
            assert_eq!(bridge.begin(0.0), 0.0);
            let force = crate::math::sin_f32((n % 100) as f32 / 100.0 * TWO_PI);
            bridge.collect(2, force);
            bridge.finish(force);
            if n > 4800 {
                own = own.max(bridge.drive(2, 1.0, 0.0, 1.0).abs());
                other = other.max(bridge.drive(0, 1.0, 0.0, 1.0).abs());
            }
        }
        // What is left of its own sound is the part below 65 Hz that the bus leaves out.
        assert!(own < 0.2 * other, "own={own} other={other}");
        let other = bridge.drive(0, 1.0, 0.0, 1.0);
        assert_eq!(other, bridge.drive(3, 1.0, 0.0, 1.0));
    }

    #[test]
    fn the_body_rings_out() {
        let mut bridge = BridgeCoupling::<1>::new();
        bridge.prepare(48_000.0);
        bridge.tune([98.0, 192.0, 250.0], [7.0, 9.0, 8.5], 48_000.0);
        bridge.finish(1.0);
        let mut late = 0.0f32;
        for n in 0..48_000 {
            let body = bridge.begin(1.0);
            bridge.finish(0.0);
            if n > 47_000 {
                late = late.max(body.abs());
            }
        }
        assert!(late < 1e-6, "late={late}");
    }
}
