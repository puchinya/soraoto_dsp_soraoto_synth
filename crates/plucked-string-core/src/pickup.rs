//! A magnetic pickup: the flux of a moving string, and the circuit from the coil to the input of the amplifier.
//!
//! The flux is a static curve of the place of the string over the pole, and the coil gives its time derivative (Paiva, Pakarinen and
//! Välimäki 2012; Novak et al., DAFx-16; Mohamad et al., DAFx-18). The derivative is written with the speed of the string, so nothing
//! is differentiated numerically. The circuit is linear and solved as a whole, so its controls act on each other as they do in wood.

use crate::math::{clamp, sin_f32, cos_f32, PI};
use crate::simd::F32x4;

/// Where a string runs over a pole.
#[derive(Copy, Clone, Debug)]
pub struct PoleSpec {
    /// Distance of the string at rest from the pole.
    pub gap_m: f32,
    /// How far the field spreads: the larger, the straighter the curve.
    pub spread_m: f32,
    /// How far the string runs beside the middle of the pole, which lets the pickup hear the swing along the neck's surface.
    pub offset_m: f32,
}

/// The flux of four strings over one pickup.
#[derive(Copy, Clone, Debug)]
pub struct Poles {
    gap: [f32; 4],
    offset: f32,
    spread2: f32,
    scale: f32,
    keep: f32,
    dt: f32,
    y: [f32; 4],
    x: [f32; 4],
}

impl Poles {
    pub const fn new() -> Self {
        Self { gap: [0.003; 4], offset: 0.0, spread2: 0.0, scale: 0.0, keep: 0.0, dt: 0.0, y: [0.0; 4], x: [0.0; 4] }
    }

    pub fn prepare(&mut self, spec: &PoleSpec, sample_rate: f32) {
        self.gap = [spec.gap_m; 4];
        self.offset = spec.offset_m;
        self.spread2 = spec.spread_m * spec.spread_m;
        let u0 = spec.gap_m * spec.gap_m + spec.offset_m * spec.offset_m + self.spread2;
        // Voltage 1 for a slow 1 m/s right above the pole.
        self.scale = u0 * u0 / spec.gap_m;
        self.dt = 1.0 / sample_rate;
        // The place of the string is the sum of its speed; what is slower than 5 Hz is forgotten.
        self.keep = 1.0 - 2.0 * PI * 5.0 / sample_rate;
        self.reset();
    }

    pub fn reset(&mut self) {
        (self.y, self.x) = ([0.0; 4], [0.0; 4]);
    }

    /// Voltage of each string for its speed away from the pole and beside it.
    #[inline(always)]
    pub fn process(&mut self, vy: F32x4, vx: F32x4) -> F32x4 {
        let (keep, dt) = (F32x4::splat(self.keep), F32x4::splat(self.dt));
        let y = F32x4::load(&self.y) * keep + vy * dt;
        let x = F32x4::load(&self.x) * keep + vx * dt;
        self.y = y.sanitize().to_array();
        self.x = x.sanitize().to_array();
        // Flux 1 / u with u the squared distance from the field's origin; its derivative is -2 (dy vy + dx vx) / u^2.
        let dy = F32x4::load(&self.gap) + y;
        let dx = F32x4::splat(self.offset) + x;
        let u = dy * dy + dx * dx + F32x4::splat(self.spread2);
        (dy * vy + dx * vx) * F32x4::splat(self.scale) / (u * u)
    }
}

impl Default for Poles {
    fn default() -> Self {
        Self::new()
    }
}

/// The coil of a pickup.
#[derive(Copy, Clone, Debug)]
pub struct CoilSpec {
    pub inductance_h: f32,
    pub resistance_ohm: f32,
    pub capacitance_f: f32,
    /// What the eddy currents in poles and cover take, as a resistor beside the inductance.
    pub eddy_ohm: f32,
}

impl CoilSpec {
    /// Two pickups that are switched on together.
    pub fn beside(&self, o: &Self) -> Self {
        let p = |a: f32, b: f32| a * b / (a + b);
        Self {
            inductance_h: p(self.inductance_h, o.inductance_h),
            resistance_ohm: p(self.resistance_ohm, o.resistance_ohm),
            capacitance_f: self.capacitance_f + o.capacitance_f,
            eddy_ohm: p(self.eddy_ohm, o.eddy_ohm),
        }
    }
}

/// Controls of the instrument, its cable and the input that it feeds.
#[derive(Copy, Clone, Debug)]
pub struct ControlSpec {
    pub volume_ohm: f32,
    pub tone_ohm: f32,
    pub tone_cap_f: f32,
    pub cable_f: f32,
    pub input_ohm: f32,
}

/// Coil, volume, tone, cable and input as one linear system of four states, taken over with the bilinear transform.
#[derive(Copy, Clone, Debug)]
pub struct PickupCircuit {
    /// Columns: how the next state follows from each state and from the input.
    next: [[f32; 4]; 4],
    input: [f32; 4],
    /// Current of the coil, voltage of the pickup, of the output and of the tone capacitor.
    state: [f32; 4],
    before: f32,
}

impl PickupCircuit {
    pub const fn new() -> Self {
        Self { next: [[0.0; 4]; 4], input: [0.0; 4], state: [0.0; 4], before: 0.0 }
    }

    pub fn reset(&mut self) {
        self.state = [0.0; 4];
        self.before = 0.0;
    }

    /// `volume` and `tone` are the resistance of the turned part of the control: 1 is open. The state goes on, so they can be turned
    /// while it sounds.
    pub fn set(&mut self, coil: &CoilSpec, c: &ControlSpec, volume: f32, tone: f32, sample_rate: f32) {
        let volume = clamp(volume, 0.0, 1.0);
        let top = (c.volume_ohm * (1.0 - volume)).max(1000.0);
        let bottom = (c.volume_ohm * volume).max(1.0);
        let load = 1.0 / bottom + 1.0 / c.input_ohm;
        let tone_ohm = c.tone_ohm * clamp(tone, 0.0, 1.0) + 100.0;
        // Voltage over the inductance: vl = (e - va - R i) k. Current into the pickup's node: i + vl / eddy.
        let k = 1.0 / (1.0 + coil.resistance_ohm / coil.eddy_ohm);
        let (l, r, ge) = (coil.inductance_h, coil.resistance_ohm, k / coil.eddy_ohm);
        let (ca, cb) = (coil.capacitance_f, c.cable_f);
        // Scaled so that all states are near 1: the current is counted in units of 1 / 100 kOhm.
        let s = 1.0e5;
        let a = [
            [-r * k / l, -k / l * s, 0.0, 0.0],
            [(1.0 - r * ge) / ca / s, (-ge - 1.0 / top - 1.0 / tone_ohm) / ca, 1.0 / top / ca, 1.0 / tone_ohm / ca],
            [0.0, 1.0 / top / cb, (-1.0 / top - load) / cb, 0.0],
            [0.0, 1.0 / tone_ohm / c.tone_cap_f, 0.0, -1.0 / tone_ohm / c.tone_cap_f],
        ];
        let b = [k / l * s, ge / ca, 0.0, 0.0];
        // The resonance stays where it is.
        let w = 1.0 / crate::math::sqrt_f32(l * (ca + cb));
        let x = clamp(0.5 * w / sample_rate, 0.001, 1.2);
        let half = sin_f32(x) / cos_f32(x) / w;
        // Solve (1 - A h) [next, input] = [1 + A h, b h] by elimination with pivots.
        let mut m = [[0.0f64; 9]; 4];
        for row in 0..4 {
            for col in 0..4 {
                let (one, ah) = (if row == col { 1.0 } else { 0.0 }, a[row][col] as f64 * half as f64);
                m[row][col] = one - ah;
                m[row][4 + col] = one + ah;
            }
            m[row][8] = b[row] as f64 * half as f64;
        }
        for i in 0..4 {
            let mut p = i;
            for r in i + 1..4 {
                if m[r][i].max(-m[r][i]) > m[p][i].max(-m[p][i]) {
                    p = r;
                }
            }
            m.swap(i, p);
            let d = 1.0 / m[i][i];
            for v in &mut m[i] {
                *v *= d;
            }
            let pivot = m[i];
            for (r, row) in m.iter_mut().enumerate() {
                if r != i {
                    let f = row[i];
                    for (v, p) in row.iter_mut().zip(&pivot) {
                        *v -= f * p;
                    }
                }
            }
        }
        for row in 0..4 {
            for col in 0..4 {
                self.next[col][row] = m[row][4 + col] as f32;
            }
            self.input[row] = m[row][8] as f32;
        }
    }

    #[inline(always)]
    pub fn process(&mut self, voltage: f32) -> f32 {
        let s = self.state;
        let mut v = F32x4::load(&self.input) * F32x4::splat(voltage + self.before);
        for (column, s) in self.next.iter().zip(s) {
            v = v.add_mul(F32x4::load(column), F32x4::splat(s));
        }
        self.before = voltage;
        self.state = v.sanitize().to_array();
        self.state[2]
    }
}

impl Default for PickupCircuit {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COIL: CoilSpec = CoilSpec { inductance_h: 2.4, resistance_ohm: 6.0e3, capacitance_f: 110e-12, eddy_ohm: 900e3 };
    const CONTROLS: ControlSpec = ControlSpec { volume_ohm: 250e3, tone_ohm: 250e3, tone_cap_f: 22e-9, cable_f: 470e-12, input_ohm: 1e6 };

    /// Gain of the circuit in the steady state.
    fn gain(volume: f32, tone: f32, f: f64, sr: f32) -> f64 {
        let mut c = PickupCircuit::new();
        c.set(&COIL, &CONTROLS, volume, tone, sr);
        let (mut re, mut im) = (0.0, 0.0);
        let n = (sr * 0.2) as usize;
        for i in 0..2 * n {
            let w = std::f64::consts::TAU * f * i as f64 / sr as f64;
            let y = c.process(w.sin() as f32) as f64;
            if i >= n {
                re += y * w.sin();
                im += y * w.cos();
            }
        }
        2.0 * (re * re + im * im).sqrt() / n as f64
    }

    /// The same circuit from its impedances.
    fn expected(volume: f64, tone: f64, f: f64) -> f64 {
        type C = (f64, f64);
        let add = |a: C, b: C| (a.0 + b.0, a.1 + b.1);
        let mul = |a: C, b: C| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
        let inv = |a: C| { let d = a.0 * a.0 + a.1 * a.1; (a.0 / d, -a.1 / d) };
        let w = std::f64::consts::TAU * f;
        let coil = add((6.0e3, 0.0), inv(add(inv((0.0, w * 2.4)), (1.0 / 900e3, 0.0))));
        let out = inv(add((1.0 / (250e3 * volume) + 1e-6, 0.0), (0.0, w * 470e-12)));
        let top = ((250e3 * (1.0 - volume)).max(1000.0), 0.0);
        let tone = inv(add((250e3 * tone + 100.0, 0.0), inv((0.0, w * 22e-9))));
        let node = inv(add(add(inv(add(top, out)), tone), (0.0, w * 110e-12)));
        let va = mul(node, inv(add(node, coil)));
        let g = mul(va, mul(out, inv(add(out, top))));
        (g.0 * g.0 + g.1 * g.1).sqrt()
    }

    #[test]
    fn the_circuit_has_the_response_of_its_parts() {
        for (volume, tone) in [(1.0, 1.0), (1.0, 0.0), (0.4, 1.0), (0.6, 0.3)] {
            for sr in [44_100.0, 48_000.0, 96_000.0] {
                for f in [100.0, 1000.0, 3000.0, 4300.0, 6000.0] {
                    let (g, e) = (gain(volume, tone, f, sr), expected(volume as f64, tone as f64, f));
                    let db = 20.0 * (g / e).log10();
                    assert!(db.abs() < 1.0, "volume {volume} tone {tone} {f} Hz at {sr}: {db} dB");
                }
            }
        }
    }

    #[test]
    fn a_wide_swing_makes_overtones_and_a_small_one_does_not() {
        let mut p = Poles::new();
        let second = |p: &mut Poles, swing_m: f64| {
            p.prepare(&PoleSpec { gap_m: 0.003, spread_m: 0.004, offset_m: 0.0 }, 48_000.0);
            let mut sums = [0.0f64; 4];
            for n in 0..96_000 {
                let w = std::f64::consts::TAU * 200.0 * n as f64 / 48_000.0;
                let v = (swing_m * std::f64::consts::TAU * 200.0 * w.cos()) as f32;
                let e = p.process(F32x4::splat(v), F32x4::splat(0.0)).to_array()[0] as f64;
                if n >= 48_000 {
                    for (i, h) in [1.0, 2.0].into_iter().enumerate() {
                        sums[2 * i] += e * (h * w).sin();
                        sums[2 * i + 1] += e * (h * w).cos();
                    }
                }
            }
            ((sums[2].powi(2) + sums[3].powi(2)) / (sums[0].powi(2) + sums[1].powi(2))).sqrt()
        };
        assert!(second(&mut p, 1.0e-3) > 0.05);
        assert!(second(&mut p, 1.0e-5) < 0.002);
    }
}
