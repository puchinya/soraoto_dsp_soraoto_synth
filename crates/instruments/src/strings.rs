//! Four bowed strings side by side, one in each lane: the strings of one violin, or one string of each of four players.
//!
//! A string is a pair of velocity waves, cut at the bow: a line to the bridge, a line back, and one line to the nut and back with the
//! loss at its end. All meetings (bow, bridge) see waves that left at least one sample before, so nothing has to be iterated.
//!
//! The bow is one point of friction. Rosin gets soft as it slides and heats up, so the friction falls while the string slips and
//! recovers while it sticks. The force that holds the string to the bow is known in closed form, and friction only limits it.
use crate::same::Same;
use plucked_string_core::simd::F32x4;

/// Enough for E1 at twice 96 kHz.
pub const LEN: usize = 4096;
const MASK: usize = LEN - 1;
const GUARD: usize = 3;
type V = F32x4;

#[derive(Copy, Clone, Debug)]
pub struct Spec {
    pub open_midi: f64,
    pub length_m: f64,
    pub tension_n: f64,
    /// Decay in 1/s: `decay + decay_hf * f^2`.
    pub decay: f64,
    pub decay_hf: f64,
}

impl Spec {
    pub fn impedance(&self) -> f64 {
        self.tension_n / (2.0 * self.length_m * hz(self.open_midi))
    }
}

pub fn hz(midi: f64) -> f64 {
    440.0 * ((midi - 69.0) / 12.0).exp2_s()
}

struct Line {
    ring: [[f32; LEN + GUARD]; 4],
    at: [usize; 4],
    weights: [[f32; 4]; 4],
}

impl Line {
    /// Third-order Lagrange, or between two samples where the way is shorter than two. A delay of 1 reads what was written in the last sample.
    fn set(&mut self, lane: usize, delay: f64) {
        let delay = delay.clamp(1.0, (LEN - 8) as f64);
        // The middle section where there is room for it.
        let whole = (delay.floor() as usize - 1).max(1);
        let d = (delay - whole as f64) as f32;
        self.at[lane] = whole + 3;
        // Outside its middle section the curve makes high sound louder, and a wave that runs there and back grows. A straight line never does.
        if d < 1.0 { self.weights[lane] = [0.0, 0.0, d, 1.0 - d]; return; }
        self.weights[lane] = [
            d * (d - 1.0) * (d - 2.0) / 6.0,
            -d * (d - 1.0) * (d - 3.0) / 2.0,
            d * (d - 2.0) * (d - 3.0) / 2.0,
            -(d - 1.0) * (d - 2.0) * (d - 3.0) / 6.0,
        ];
    }
    #[inline(always)]
    fn read(&self, pos: usize) -> V {
        let lane = |l: usize| {
            let i = pos.wrapping_sub(self.at[l]) & MASK;
            let four: &[f32; 4] = self.ring[l][i..i + 4].try_into().unwrap();
            V::load(four) * V::load(&self.weights[l])
        };
        let (a, b) = (lane(0).sums(lane(1)), lane(2).sums(lane(3)));
        a.low_halves(b)
    }
    #[inline(always)]
    fn write(&mut self, pos: usize, v: V) {
        let i = pos & MASK;
        for (ring, v) in self.ring.iter_mut().zip(v.to_array()) {
            ring[i] = v;
            if i < GUARD {
                ring[LEN + i] = v;
            }
        }
    }
}

/// What the player does with each string.
#[derive(Copy, Clone, Debug)]
pub struct Hand {
    pub midi: [f64; 4],
    /// Bow to bridge, as a part of the string.
    pub beta: [f64; 4],
    /// Added losses: the flesh of the finger, a hand that stops the string.
    pub touch: [f64; 4],
    pub touch_hf: [f64; 4],
}

pub struct Strings {
    pub spec: [Spec; 4],
    rate: f64,
    pos: usize,
    to_bridge: Line,
    from_bridge: Line,
    nut: Line,
    gain: V,
    lowpass: V,
    lp: V,
    /// Speed that a newton gives to each wave, and to the surface of the string, which can also roll.
    push: V,
    give: V,
    stiff: V,
    z2: V,
    heat: V,
    cool: V,
    /// What the rolling of the string gives back, and how soon: it is held at both ends too.
    rolled: V,
    roll: V,
    back: V,
    /// Last speed between hair and string, for the measurements.
    pub slip: [f32; 4],
}

/// Friction of rosin that has been heated by sliding: 1.2 at rest, 0.35 hot. Sliding steadily at speed `v` gives the curve that
/// Smith and Woodhouse measured (J. Mech. Phys. Solids 48, 2000) within a tenth.
const HOT: f32 = 0.35;
const COLD: f32 = 0.85;
const SOFT: f32 = 1.0 / 0.025;
/// Seconds in which the contact takes on the heat of the sliding and loses it again.
const HEAT: f64 = 0.00005;
/// Heat at which the rosin is as soft as it gets.
const MOST_HEAT: f32 = 1.0 / 0.15;
/// A string rolls more stiffly than it swings.
const ROLL: f64 = 0.3;

impl Strings {
    /// Puts the strings on, in zeroed memory: they are too large for a small stack.
    pub fn init(&mut self, spec: [Spec; 4], rate: f64) {
        self.rate = rate;
        for line in [&mut self.to_bridge, &mut self.from_bridge, &mut self.nut] { line.at = [3; 4]; }
        self.cool = V::splat((1.0 - (-1.0 / (HEAT * rate)).exp_s()) as f32);
        self.restring(spec);
    }

    /// Other strings on the same instrument, at rest.
    pub fn restring(&mut self, spec: [Spec; 4]) {
        let z = spec.map(|s| s.impedance());
        let v = |f: &dyn Fn(f64) -> f64| V::new(z.map(|z| f(z) as f32));
        self.spec = spec;
        (self.push, self.give) = (v(&|z| 0.5 / z), v(&|z| 0.5 / z * (1.0 + ROLL)));
        (self.stiff, self.z2, self.roll) = (v(&|z| 2.0 * z / (1.0 + ROLL)), v(&|z| 2.0 * z), v(&|z| 0.5 / z * ROLL));
        for line in [&mut self.to_bridge, &mut self.from_bridge, &mut self.nut] { for ring in line.ring.iter_mut() { ring.fill(0.0); } }
        (self.lp, self.heat, self.rolled) = (V::splat(0.0), V::splat(0.0), V::splat(0.0));
    }

    pub fn impedance(&self) -> f32 {
        self.spec.iter().map(|s| s.impedance() as f32).sum()
    }

    /// Slow changes: pitch, place of the bow, losses.
    pub fn control(&mut self, h: &Hand) {
        let (mut gain, mut low, mut back) = ([0.0; 4], [0.0; 4], [0.0f32; 4]);
        for l in 0..4 {
            let f0 = hz(h.midi[l]);
            let period = self.rate / f0;
            let (decay, decay_hf) = (self.spec[l].decay + h.touch[l], self.spec[l].decay_hf + h.touch_hf[l]);
            let high = (3.0 * f0).clamp(3000.0, 0.25 * self.rate);
            let r2 = (-2.0 * decay_hf * (high * high - f0 * f0).max(0.0) / f0).exp_s().max(1e-4);
            let cos_high = (core::f64::consts::TAU * high / self.rate).cos_s();
            let a = if r2 > 0.99999 { 0.0 } else {
                let q = (1.0 - r2 * cos_high) / (1.0 - r2);
                (q - (q * q - 1.0).max(0.0).sqrt()).clamp(0.0, 0.97)
            };
            let w = core::f64::consts::TAU / period;
            let at_f0 = (1.0 - a) / (1.0 - 2.0 * a * w.cos_s() + a * a).sqrt();
            gain[l] = (-(decay + decay_hf * f0 * f0) / f0).exp_s().min(0.99999 * at_f0) / at_f0;
            low[l] = a;
            let lag = (a * w.sin_s()).atan2_s(1.0 - a * w.cos_s()) / w;
            // The waves of the rolling run about five times as fast.
            back[l] = (1.0 - (-5.2 / (h.beta[l] * period)).exp_s()) as f32;
            let half = 0.5 * period;
            let bridge = (h.beta[l] * half).max(1.0);
            self.to_bridge.set(l, bridge);
            self.from_bridge.set(l, bridge);
            self.nut.set(l, period - 2.0 * bridge - lag);
        }
        self.back = V::new(back);
        self.gain = V::new(gain.map(|g| -g as f32));
        self.lowpass = V::new(low.map(|a| a as f32));
    }

    /// One sample. `bow` is its speed in m/s and `press` its force on the string in N, `rough` a factor near 1 on the friction.
    /// Returns the force of each string on a bridge that stands still, and what [`turn`](Self::turn) needs.
    #[inline(always)]
    pub fn tick(&mut self, bow: V, press: V, rough: V) -> (V, V) {
        let from_bridge = self.from_bridge.read(self.pos);
        let nut = self.nut.read(self.pos);
        self.lp = (nut * (V::splat(1.0) - self.lowpass) + self.lp * self.lowpass).sanitize();
        let nut = self.lp * self.gain;

        let free = bow - (from_bridge + nut) + self.rolled;
        let warm = self.heat * V::splat(SOFT);
        let one = V::splat(1.0);
        let mu = V::splat(HOT) + V::splat(COLD) / (one + warm + warm * warm);
        let most = mu * press * rough;
        // The force that would hold the string to the bow, no more than friction can give: clamp to -most..most.
        let hold = free * self.stiff;
        let force = V::splat(0.5) * ((hold + most).abs() - (hold - most).abs());
        let slip = free - force * self.give;
        let warmth = mu * slip.abs();
        self.heat = (self.heat + (warmth / (one + warmth * V::splat(MOST_HEAT)) - self.heat) * self.cool).sanitize();
        self.slip = slip.to_array();

        self.rolled = self.rolled + (force * self.roll - self.rolled) * self.back;
        let v = force * self.push;
        let arriving = self.to_bridge.read(self.pos);
        self.to_bridge.write(self.pos, nut + v);
        self.nut.write(self.pos, from_bridge + v);
        (arriving * self.z2, arriving)
    }

    /// The waves turn at a bridge that moves with `speed`.
    #[inline(always)]
    pub fn turn(&mut self, arriving: V, speed: V) {
        self.from_bridge.write(self.pos, speed - arriving);
        self.pos = self.pos.wrapping_add(1);
    }
}

/// Whatever the way is, no sound comes out of it louder than it went in.
#[cfg(test)]
#[test]
fn no_way_makes_a_wave_louder() {
    let mut line = Line { ring: [[0.0; LEN + GUARD]; 4], at: [3; 4], weights: [[0.0; 4]; 4] };
    for i in 0..400 {
        let delay = 1.0 + 0.01 * i as f64;
        line.set(0, delay);
        for k in 0..=50 {
            let w = core::f64::consts::PI * k as f64 / 50.0;
            let (re, im) = line.weights[0].iter().enumerate().fold((0.0, 0.0), |(re, im), (n, g)| (re + *g as f64 * (w * n as f64).cos_s(), im + *g as f64 * (w * n as f64).sin_s()));
            assert!((re * re + im * im).sqrt() < 1.000_01, "{delay} samples, {k}/50 of the highest sound: {}", (re * re + im * im).sqrt());
        }
    }
}
