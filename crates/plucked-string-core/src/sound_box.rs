//! The body of an acoustic instrument in SI units: one bank of modes gives both the motion of the bridge and the sound around it.
//!
//! The lowest two modes come from the size of the box: the top as a piston, the air in the hole, and the air in the box as the
//! spring between them. The others are those of a plate, spread as a plate of that mobility has them on average.

use crate::math::{sin_f32, sqrt_f32, Rng, PI, TWO_PI};
use crate::simd::F32x4;

pub(crate) const AIR_DENSITY: f32 = 1.2;
pub(crate) const SOUND_SPEED: f32 = 343.0;

/// One mode, seen from the bridge.
#[derive(Copy, Clone, Debug, Default)]
pub struct BoxMode {
    pub freq_hz: f32,
    pub q: f32,
    /// Mass that the bridge feels.
    pub mass_kg: f32,
    /// Air that the mode moves for one metre of the bridge, divided by its distance from the left and from the right microphone.
    pub heard_m: [f32; 2],
}

/// The sizes of a box with a top and a hole.
#[derive(Copy, Clone, Debug)]
pub struct SoundBox {
    /// Lowest resonance of the top with its bridge and braces, without the air in the box.
    pub top_hz: f32,
    pub top_q: f32,
    /// Mass and area of the piston that moves like the lowest mode of the top.
    pub top_kg: f32,
    pub top_m2: f32,
    pub volume_m3: f32,
    pub hole_radius_m: f32,
    pub air_q: f32,
    /// From here on the modes of the plate follow, at first in these steps, which widen towards the highest one.
    pub plate_from_hz: f32,
    pub plate_step_hz: f32,
    pub plate_to_hz: f32,
    pub plate_q: f32,
    /// Mean mobility of the bridge over the plate modes, in s/kg.
    pub plate_mobility: f32,
    /// Air that a plate mode moves below `bright_hz`. Above, neighbouring parts of the plate cancel each other more and more.
    pub plate_m2: f32,
    pub bright_hz: f32,
    /// Lowest resonance of a tall bridge that stands on the top, 0 for a flat one. It lets the strings move the plate more around its
    /// resonance and less and less above, as measured on violins, cellos and double basses.
    pub bridge_hz: f32,
    pub bridge_q: f32,
    /// Distances of the left and the right microphone from the top, and from the hole.
    pub mics_m: [[f32; 2]; 2],
    /// Two boxes with other seeds are two trees.
    pub seed: u64,
}

impl SoundBox {
    /// The same box, `size` times as long, wide, deep and thick.
    pub fn scaled(&self, size: f32) -> Self {
        let (s2, s3) = (size * size, size * size * size);
        Self {
            top_hz: self.top_hz / size,
            top_kg: self.top_kg * s3,
            top_m2: self.top_m2 * s2,
            volume_m3: self.volume_m3 * s3,
            hole_radius_m: self.hole_radius_m * size,
            plate_from_hz: self.plate_from_hz / size,
            plate_step_hz: self.plate_step_hz / size,
            plate_mobility: self.plate_mobility / s2,
            plate_m2: self.plate_m2 * s2,
            bright_hz: self.bright_hz / size,
            bridge_hz: self.bridge_hz / size,
            ..*self
        }
    }

    /// The top and the air in the hole, coupled by the air in the box: the lower and the higher of their two modes.
    pub fn air_and_top(&self) -> [BoxMode; 2] {
        let hole_m2 = PI * self.hole_radius_m * self.hole_radius_m;
        // A thin edge, and the air that moves along on both sides of it.
        let air_kg = AIR_DENSITY * hole_m2 * (0.003 + 1.7 * self.hole_radius_m);
        let spring = AIR_DENSITY * SOUND_SPEED * SOUND_SPEED / self.volume_m3;
        let top = TWO_PI * self.top_hz;
        let (a, s) = (self.top_m2 / sqrt_f32(self.top_kg), hole_m2 / sqrt_f32(air_kg));
        // The symmetric matrix [[p, r], [r, q]] of the squared frequencies.
        let (p, q, r) = (top * top + spring * a * a, spring * s * s, spring * a * s);
        let half = 0.5 * (p - q);
        let root = sqrt_f32(half * half + r * r);
        [-root, root].map(|d| {
            let square = 0.5 * (p + q) + d;
            // How much the air moves for the top, both scaled by the root of their mass.
            let air = (square - p) / r;
            // Each part loses on its own; the mode loses what its share is.
            let loss = (1.0 / self.top_q + air * air / self.air_q) / (1.0 + air * air);
            let hole = hole_m2 * air * sqrt_f32(self.top_kg / air_kg);
            BoxMode { freq_hz: sqrt_f32(square) / TWO_PI, q: 1.0 / loss, mass_kg: self.top_kg * (1.0 + air * air), heard_m: self.mics_m.map(|[to_top, to_hole]| self.top_m2 / to_top + hole / to_hole) }
        })
    }

    /// Force on the top for one newton of the strings, as a spring with the mass of the bridge on it passes it on.
    fn through_bridge(&self, freq_hz: f32) -> f32 {
        if self.bridge_hz <= 0.0 {
            return 1.0;
        }
        let x = freq_hz / self.bridge_hz;
        let (rest, loss) = (1.0 - x * x, x / self.bridge_q);
        // Other ways through the wood remain at high frequencies.
        (1.0 / sqrt_f32(rest * rest + loss * loss)).max(0.05)
    }

    /// Fills `out` with the modes, those of the plate as many as there is room for.
    pub fn modes(&self, out: &mut [BoxMode]) {
        let mut rng = Rng::new(self.seed);
        let low = self.air_and_top();
        let count = out.len().saturating_sub(2) as f32;
        // Steps that grow evenly, so that the last mode is at `plate_to_hz`.
        let grow = (2.0 * ((self.plate_to_hz - self.plate_from_hz) / count - self.plate_step_hz) / count).max(0.0);
        for (i, m) in out.iter_mut().enumerate() {
            if i < 2 {
                *m = low[i];
                continue;
            }
            let n = (i - 2) as f32;
            let step = self.plate_step_hz + grow * n;
            let freq_hz = self.plate_from_hz + n * self.plate_step_hz + 0.5 * grow * n * n + 0.35 * step * rng.next_bipolar();
            // The mean of the real part of the mobility is pi / (2 m dw).
            let mean_kg = 0.5 * PI / (TWO_PI * step * self.plate_mobility);
            // The bridge stands near a node of some modes and far from it for others.
            let place = 1.0 + 0.6 * rng.next_bipolar();
            // What reaches the plate works on it with the square of the force, and comes out as sound with the force itself.
            let bridge = self.through_bridge(freq_hz);
            let sign = if rng.next_bipolar() < 0.0 { -1.0 } else { 1.0 };
            let fall = (self.bright_hz / freq_hz).min(1.0);
            // The sides hear the same low modes and different high ones.
            let apart = 0.8 * (freq_hz / 800.0).min(1.0) * rng.next_bipolar();
            // A few modes stand for the many of a real plate: their power adds up, not their amplitude.
            let area = sign * self.plate_m2 * fall * sqrt_f32(place) * (self.plate_from_hz / freq_hz) / bridge;
            *m = BoxMode {
                freq_hz,
                q: self.plate_q * (1.0 + 0.3 * rng.next_bipolar()),
                mass_kg: mean_kg / (place * bridge * bridge),
                heard_m: [area * (1.0 + apart) / self.mics_m[0][0], area * (1.0 - apart) / self.mics_m[1][0]],
            };
        }
    }
}

/// See [`SoundBoard::detuning`].
pub fn detuning(modes: &[BoxMode], freq_hz: f32, impedance: f32, one_way: bool) -> f32 {
    let (mut lost, mut stored) = (0.0, 0.0);
    for m in modes {
        // Below its resonance a mode is a spring, which makes the string longer.
        let apart = m.q * (m.freq_hz / freq_hz - freq_hz / m.freq_hz);
        let part = m.q / (TWO_PI * m.freq_hz * m.mass_kg) / (1.0 + apart * apart);
        lost += part;
        stored += part * apart;
    }
    // Against the second or so in which a pitch is heard.
    let decay = if one_way { freq_hz * impedance * lost } else { 0.0 };
    -12.0 / core::f32::consts::LN_2 / PI * impedance * stored / (1.0 + decay * decay)
}

/// `LANES` times four modes that sound.
#[derive(Clone)]
pub struct SoundBoard<const LANES: usize> {
    gain: [[f32; 4]; LANES],
    a1: [[f32; 4]; LANES],
    a2: [[f32; 4]; LANES],
    left: [[f32; 4]; LANES],
    right: [[f32; 4]; LANES],
    y1: [[f32; 4]; LANES],
    /// What the modes will do in the next sample without a new force.
    ahead: [[f32; 4]; LANES],
    /// The sum of `ahead`, and the speed that one newton gives at once.
    coming: f32,
    at_once: f32,
    force: f32,
    flow: [f32; 2],
    rate: f32,
}

impl<const LANES: usize> SoundBoard<LANES> {
    pub const fn new() -> Self {
        const fn z<const L: usize>() -> [[f32; 4]; L] { [[0.0; 4]; L] }
        Self {
            gain: z(), a1: z(), a2: z(), left: z(), right: z(), y1: z(), ahead: z(),
            coming: 0.0, at_once: 0.0, force: 0.0, flow: [0.0; 2], rate: 0.0,
        }
    }

    /// Can be called while it sounds.
    pub fn tune(&mut self, body: &SoundBox, sample_rate: f32) {
        // `modes` wants one slice, and the lanes are one.
        let mut modes = [[BoxMode::default(); 4]; LANES];
        body.modes(modes.as_flattened_mut());
        self.tune_modes(&modes, sample_rate);
    }

    /// The same for the modes of any other body.
    pub fn tune_modes(&mut self, modes: &[[BoxMode; 4]; LANES], sample_rate: f32) {
        self.at_once = 0.0;
        for (i, m) in modes.as_flattened().iter().enumerate() {
            let (l, k) = (i / 4, i % 4);
            // Modes that this rate cannot carry stay silent.
            let on = if m.freq_hz < 0.42 * sample_rate { 1.0 } else { 0.0 };
            // As in `BodyModes`: exact close to the edge of stability.
            let x = 0.5 * PI * m.freq_hz / (m.q * sample_rate);
            let r = (1.0 - x) / (1.0 + x);
            let half = sin_f32(PI * (on * m.freq_hz) / sample_rate);
            let mobility = m.q / (TWO_PI * m.freq_hz * m.mass_kg);
            self.gain[l][k] = on * 0.5 * (1.0 - r * r) * mobility;
            self.a1[l][k] = on * 2.0 * r * (1.0 - 2.0 * half * half);
            self.a2[l][k] = on * -r * r;
            self.left[l][k] = m.heard_m[0];
            self.right[l][k] = m.heard_m[1];
            self.at_once += self.gain[l][k];
        }
        // The pressure: the change of the flow, times density / (4 pi).
        self.rate = AIR_DENSITY / (4.0 * PI) * sample_rate;
    }

    /// How much a string of this impedance sounds sharp (above 0) or flat on this body at a frequency, in semitones. If `one_way`, only
    /// one direction of the swing moves the body: close to a resonance the body swallows it, and what goes on to sound is the other,
    /// which keeps its pitch.
    pub fn detuning(&self, body: &SoundBox, freq_hz: f32, impedance: f32, one_way: bool) -> f32 {
        let mut modes = [[BoxMode::default(); 4]; LANES];
        body.modes(modes.as_flattened_mut());
        detuning(modes.as_flattened(), freq_hz, impedance, one_way)
    }

    pub fn reset(&mut self) {
        self.y1 = [[0.0; 4]; LANES];
        self.ahead = [[0.0; 4]; LANES];
        (self.coming, self.force, self.flow) = (0.0, 0.0, [0.0; 2]);
    }

    /// True if nothing moves any more.
    pub fn is_still(&self) -> bool {
        self.y1.as_flattened().iter().chain(self.ahead.as_flattened()).all(|v| crate::math::abs_f32(*v) < 1e-9)
    }

    /// Takes the force of the strings on a bridge that stands still, in newtons, and the sum of their wave impedances. The bridge gives
    /// way in the same sample, which takes force away again. Returns its speed in m/s and the pressure in Pa left and right.
    #[inline(always)]
    pub fn process(&mut self, blocked_force: f32, impedance: f32) -> (f32, [f32; 2]) {
        let speed = (self.coming + self.at_once * blocked_force) / (1.0 + self.at_once * impedance);
        let force = crate::math::sanitize(blocked_force - impedance * speed);
        let (now, before) = (F32x4::splat(force), F32x4::splat(self.force));
        let zero = F32x4::splat(0.0);
        let (mut coming, mut left, mut right) = (zero, zero, zero);
        for l in 0..LANES {
            let g = F32x4::load(&self.gain[l]);
            let y1 = F32x4::load(&self.y1[l]);
            let y = F32x4::load(&self.ahead[l]).add_mul(g, now).sanitize();
            let ahead = F32x4::load(&self.a1[l]) * y + F32x4::load(&self.a2[l]) * y1 - g * before;
            left = left.add_mul(F32x4::load(&self.left[l]), y);
            right = right.add_mul(F32x4::load(&self.right[l]), y);
            coming = coming + ahead;
            self.y1[l] = y.to_array();
            self.ahead[l] = ahead.to_array();
        }
        self.coming = coming.sum();
        self.force = force;
        let [l, r] = left.sums(right).first_two();
        let out = [(l - self.flow[0]) * self.rate, (r - self.flow[1]) * self.rate];
        self.flow = [l, r];
        (speed, out)
    }

    /// As [`process`](Self::process) for a force that no bridge feels: only what is heard, with the same bits.
    #[inline]
    pub fn heard(&mut self, force: f32) -> [f32; 2] {
        // Nothing else comes in, so it is enough to look at the force.
        let force = crate::math::sanitize(force);
        let (now, before) = (F32x4::splat(force), F32x4::splat(self.force));
        let zero = F32x4::splat(0.0);
        let (mut left, mut right) = (zero, zero);
        for l in 0..LANES {
            let g = F32x4::load(&self.gain[l]);
            let y1 = F32x4::load(&self.y1[l]);
            let y = F32x4::load(&self.ahead[l]).add_mul(g, now);
            let ahead = F32x4::load(&self.a1[l]) * y + F32x4::load(&self.a2[l]) * y1 - g * before;
            left = left.add_mul(F32x4::load(&self.left[l]), y);
            right = right.add_mul(F32x4::load(&self.right[l]), y);
            self.y1[l] = y.to_array();
            self.ahead[l] = ahead.to_array();
        }
        self.force = force;
        let [l, r] = left.sums(right).first_two();
        let out = [(l - self.flow[0]) * self.rate, (r - self.flow[1]) * self.rate];
        self.flow = [l, r];
        out
    }
}

impl<const LANES: usize> Default for SoundBoard<LANES> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fretted_string::{FrettedString, FrettedStringSpec, Neck, NeckSurface, Push};

    const BOX: SoundBox = SoundBox {
        top_hz: 150.0, top_q: 18.0, top_kg: 0.16, top_m2: 0.055, volume_m3: 0.022, hole_radius_m: 0.05, air_q: 22.0,
        plate_from_hz: 240.0, plate_step_hz: 32.0, plate_to_hz: 9000.0, plate_q: 40.0, plate_mobility: 0.008,
        plate_m2: 0.012, bright_hz: 1800.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[1.0, 1.0]; 2], seed: 7,
    };

    /// The air in the box pushes both modes apart, and the hole cancels the top far below them.
    #[test]
    fn the_air_couples_with_the_top() {
        let hole = PI * 0.05 * 0.05;
        let alone = SOUND_SPEED / TWO_PI * (hole / (0.022 * (0.003 + 1.7 * 0.05f32))).sqrt();
        let [a, t] = BOX.air_and_top();
        assert!(a.freq_hz < alone.min(150.0) && t.freq_hz > alone.max(150.0), "{a:?} {t:?} {alone}");
        // The mobilities of both at a high frequency are that of the top alone.
        assert!((1.0 / a.mass_kg + 1.0 / t.mass_kg - 1.0 / 0.16).abs() < 1e-3);
        // An open box sheds no air at rest: the flows of both under a steady force cancel.
        let still = |m: &BoxMode| m.heard_m[0] / (m.mass_kg * m.freq_hz * m.freq_hz);
        assert!((still(&a) + still(&t)).abs() < 0.01 * still(&a).abs(), "{} {}", still(&a), still(&t));
    }

    #[test]
    fn the_plate_has_the_mean_mobility() {
        let mut b = SoundBoard::<24>::new();
        b.tune(&BOX, 48_000.0);
        // The spectrum of the response to one sample of force.
        let y: Vec<f32> = (0..24_000).map(|n| b.process(if n == 0 { 1.0 } else { 0.0 }, 0.0).0).collect();
        let mut sum = 0.0;
        for i in 0..400 {
            let w = std::f64::consts::TAU * (400.0 + 10.0 * i as f64) / 48_000.0;
            let re: f64 = y.iter().enumerate().map(|(n, v)| *v as f64 * (w * n as f64).cos()).sum();
            assert!(re > 0.0, "the body only takes energy");
            sum += re / 400.0;
        }
        assert!((sum / 0.008 - 1.0).abs() < 0.25, "{sum}");
    }

    /// The mean mobility follows the square of what the bridge passes on: a hill at its resonance and a fall above.
    #[test]
    fn a_tall_bridge_makes_a_hill() {
        let tall = SoundBox { bridge_hz: 1000.0, bridge_q: 2.0, ..BOX };
        let mut b = SoundBoard::<24>::new();
        b.tune(&tall, 48_000.0);
        let y: Vec<f32> = (0..24_000).map(|n| b.process(if n == 0 { 1.0 } else { 0.0 }, 0.0).0).collect();
        let mean = |from: f64, to: f64| (0..60).map(|i| {
            let w = std::f64::consts::TAU * (from + (to - from) * i as f64 / 60.0) / 48_000.0;
            let re: f64 = y.iter().enumerate().map(|(n, v)| *v as f64 * (w * n as f64).cos()).sum();
            assert!(re > 0.0);
            re / 60.0
        }).sum::<f64>();
        let (low, hill, high) = (mean(300.0, 500.0), mean(850.0, 1150.0), mean(2200.0, 3000.0));
        assert!(hill > 2.0 * low && high < 0.25 * low, "{low} {hill} {high}");
    }

    /// Strings without loss on a body without loss: what leaves the strings is in the body, and the sum does not grow.
    #[test]
    fn strings_and_body_never_gain_energy() {
        for sr in [44_100.0f32, 48_000.0, 96_000.0] {
            let lossless = SoundBox { top_q: 1.0e5, air_q: 1.0e5, plate_q: 1.0e5, plate_mobility: 0.05, ..BOX };
            let mut body = SoundBoard::<24>::new();
            body.tune(&lossless, sr);
            let mut strings: Vec<Box<FrettedString<8192>>> = [(28.0, 0.038), (33.0, 0.024), (38.0, 0.0145), (43.0, 0.007)].iter().map(|(open, mass)| {
                let mut s = Box::new(FrettedString::new(FrettedStringSpec {
                    open_midi: *open, length_m: 0.864, mass_kg_per_m: *mass, inharmonicity: 6.0e-5, decay: 0.0, decay_hf: 0.0,
                    stopped_decay: 0.0, stopped_decay_hf: 0.0, detune_cents: 0.3, turn_rate: 1.0, elasticity: 0.0,
                    neck: Neck { surface: NeckSurface::None, nut_height_m: 0.0, bridge_height_m: 0.0, stiffness: 1.0, loss: 0.0 },
                }));
                s.prepare(sr);
                s
            }).collect();
            let z: f32 = strings.iter().map(|s| s.impedance()).sum::<f32>() * (1.0 + 0.09);
            let mut loudest = [0.0f32; 8];
            for n in 0..(8.0 * sr) as usize {
                let f = if n < (0.006 * sr) as usize { 20.0 } else { 0.0 };
                let mut force = 0.0;
                for (i, s) in strings.iter_mut().enumerate() {
                    let got = s.tick(&Push { force: if i < 2 { [f, 0.4 * f] } else { [0.0; 2] }, distance_m: 0.16, ..Push::default() });
                    force += got[0] + 0.3 * got[1];
                }
                let (v, p) = body.process(force, z);
                assert!(v.is_finite() && p[0].is_finite());
                for s in &mut strings {
                    s.move_bridge([v, 0.3 * v]);
                }
                let level: f32 = strings.iter().map(|s| s.level() * s.impedance()).sum();
                let part = &mut loudest[(n as f32 / sr) as usize];
                *part = part.max(level);
            }
            assert!(loudest[0] > 0.0);
            assert!(loudest[2..].iter().all(|l| *l < 1.05 * loudest[0]), "{sr}: {loudest:?}");
        }
    }

    /// A string below the lowest resonance hangs on a spring and sounds flat; one between a resonance and the next hangs on a mass.
    #[test]
    fn the_body_pulls_the_pitch() {
        let b = SoundBoard::<24>::new();
        let [air, _] = BOX.air_and_top();
        let at = |f: f32| b.detuning(&BOX, f, 1.5, true);
        assert!(at(air.freq_hz * 0.85) < -0.01 && at(air.freq_hz * 0.85) > -0.2, "{}", at(air.freq_hz * 0.85));
        let [mut flat, mut sharp] = [0.0f32; 2];
        for i in 0..400 {
            let d = at(40.0 + i as f32);
            (flat, sharp) = (flat.min(d), sharp.max(d));
        }
        assert!(flat > -0.3 && sharp > 0.0 && sharp < 0.3, "{flat} {sharp}");
    }

    #[test]
    fn it_comes_to_rest() {
        let mut b = SoundBoard::<24>::new();
        b.tune(&BOX, 48_000.0);
        b.process(100.0, 5.0);
        assert!(!b.is_still());
        for _ in 0..96_000 {
            b.process(0.0, 5.0);
        }
        assert!(b.is_still());
    }
}
