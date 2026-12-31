//! The body of a banjo in SI units: a round stretched head, the air around it and in the pot, and the bridge that stands on it.
//!
//! The modes of the bare head follow from its size, tension and mass, with the air that moves along (Woodhouse, Politzer and Mansour,
//! Acta Acustica 5, 16 (2021)). The air in the pot, the mass of the bridge and its springs are attached one after another. Each of them
//! couples all modes in a single direction, so the new frequencies lie between the old ones and are found one by one. What comes out is
//! again a list of modes, which a [`SoundBoard`](crate::sound_box::SoundBoard) plays.

use crate::math::{exp_f32, ln_f32, sin_f32, sqrt_f32, Rng, PI, TWO_PI};
use crate::sound_box::{BoxMode, AIR_DENSITY, SOUND_SPEED};

/// Nodal diameters `n`, zero `z` of the Bessel function `J_n`, and `J_n+1(z)`, for the lowest modes of a round membrane.
const MEMBRANE: [(u8, f32, f32); 96] = [
    (0, 2.4048, 0.51915), (1, 3.8317, 0.40276), (2, 5.1356, 0.33967), (0, 5.5201, -0.34026), (3, 6.3802, 0.29827), (1, 7.0156, -0.30012),
    (4, 7.5883, 0.26836), (2, 8.4172, -0.27138), (0, 8.6537, 0.27145), (5, 8.7715, 0.24543), (3, 9.7610, -0.24942), (6, 9.9361, 0.22713),
    (1, 10.1735, 0.24970), (4, 11.0647, -0.23188), (7, 11.0864, 0.21209), (2, 11.6198, 0.23244), (0, 11.7915, -0.23246), (8, 12.2251, 0.19944),
    (5, 12.3386, -0.21743), (3, 13.0152, 0.21828), (1, 13.3237, -0.21836), (9, 13.3543, 0.18862), (6, 13.5893, -0.20525), (4, 14.3725, 0.20636),
    (10, 14.4755, 0.17922), (2, 14.7960, -0.20654), (7, 14.8213, -0.19479), (0, 14.9309, 0.20655), (11, 15.5898, 0.17097), (5, 15.7002, 0.19615),
    (8, 16.0378, -0.18569), (3, 16.2235, -0.19644), (1, 16.4706, 0.19647), (12, 16.6982, 0.16365), (6, 17.0038, 0.18726), (9, 17.2412, -0.17766),
    (4, 17.6160, -0.18766), (13, 17.8014, 0.15710), (2, 17.9598, 0.18773), (0, 18.0711, -0.18773), (7, 18.2876, 0.17942), (10, 18.4335, -0.17052),
    (14, 18.9000, 0.15119), (5, 18.9801, -0.17993), (3, 19.4094, 0.18005), (8, 19.5545, 0.17244), (1, 19.6159, -0.18006), (11, 19.6160, -0.16410),
    (15, 19.9944, 0.14583), (6, 20.3208, -0.17305), (12, 20.7899, -0.15830), (9, 20.8070, 0.16617), (4, 20.8269, 0.17323), (16, 21.0851, 0.14094),
    (2, 21.1170, -0.17326), (0, 21.2116, 0.17327), (7, 21.6415, -0.16688), (13, 21.9562, -0.15303), (10, 22.0470, 0.16049), (17, 22.1725, 0.13646),
    (5, 22.2178, 0.16712), (3, 22.5827, -0.16718), (1, 22.7601, 0.16718), (8, 22.9452, -0.16130), (14, 23.1158, -0.14820), (18, 23.2568, 0.13232),
    (11, 23.2759, 0.15533), (6, 23.5861, 0.16159), (4, 24.0190, -0.16168), (9, 24.2339, -0.15622), (15, 24.2692, -0.14376), (2, 24.2701, 0.16170),
    (19, 24.3382, 0.12850), (0, 24.3525, -0.16170), (12, 24.4949, 0.15059), (7, 24.9349, 0.15657), (16, 25.4170, -0.13966), (20, 25.4171, 0.12496),
    (5, 25.4303, -0.15669), (10, 25.5095, -0.15156), (13, 25.7051, 0.14624), (3, 25.7482, 0.15672), (1, 25.9037, -0.15672), (8, 26.2668, 0.15196),
    (21, 26.4936, 0.12165), (17, 26.5598, -0.13585), (11, 26.7733, -0.14727), (6, 26.8202, -0.15212), (14, 26.9074, 0.14221), (4, 27.1991, 0.15217),
    (2, 27.4206, -0.15218), (0, 27.4935, 0.15218), (22, 27.5679, 0.11857), (9, 27.5837, 0.14773), (18, 27.6979, -0.13231), (12, 28.0267, -0.14331),
];
/// Above the modes of the table, single ones stand for groups of neighbours. The other two are the air in the opening and the bridge.
pub const HEAD_MODES: usize = 128;
const GROUPS: usize = HEAD_MODES - 2 - MEMBRANE.len();
const HIGHEST_HZ: f32 = 12_000.0;
/// Added mass of the air, as a part of the air within a wavelength of sound (the same paper, figure 5).
const AIR_LOAD: f32 = 0.15;

#[derive(Copy, Clone, Debug)]
pub struct DrumHead {
    pub diameter_m: f32,
    pub kg_per_m2: f32,
    pub tension_n_per_m: f32,
    /// Where the bridge stands, and the radius of the patch it stands on.
    pub from_edge_m: f32,
    pub foot_m: f32,
    /// Loss factor of the head itself. What it radiates comes on top.
    pub loss: f32,
    pub volume_m3: f32,
    /// Area and effective length of the way from the pot to the outside.
    pub vent_m2: f32,
    pub vent_m: f32,
    /// The bridge: its upper part on a spring on its feet.
    pub top_kg: f32,
    pub feet_kg: f32,
    pub bridge_hz: f32,
    pub bridge_loss: f32,
    /// A weight that is clipped on top of the bridge.
    pub mute_kg: f32,
    /// Spring of the strings, which bend over the bridge, and the resistance of all that touches it.
    pub strings_n_per_m: f32,
    pub resistance: f32,
    /// Distance of the microphones, and how much more of the highs they get in front of the head than all around it.
    pub mic_m: f32,
    pub front: f32,
    pub seed: u64,
}

/// A mode of unit mass.
#[derive(Copy, Clone, Default)]
struct Mode {
    /// Square of the angular frequency.
    x: f64,
    /// Decay of its energy in 1/s.
    loss: f64,
    /// Motion under the feet and of the top of the bridge.
    feet: f64,
    top: f64,
    /// Air that is pushed out of the instrument.
    volume: f64,
    /// Sound that no net volume accounts for, left and right.
    heard: [f64; 2],
}

/// `J_n(x)` from its integral. The sum is exact but for rounding as long as it has more steps than `x + n`.
fn bessel(n: u8, x: f32) -> f32 {
    const STEPS: usize = 48;
    let mut sum = 0.0;
    for i in 0..STEPS {
        // The middle of each step.
        let t = PI * (i as f32 + 0.5) / STEPS as f32;
        sum += sin_f32(n as f32 * t - x * sin_f32(t) + 0.5 * PI);
    }
    sum / STEPS as f32
}

/// What is attached to all modes at once.
#[derive(Copy, Clone)]
enum Part {
    Spring(f64),
    Mass(f64),
}

fn sqrt(x: f64) -> f64 {
    let s = sqrt_f32(x as f32) as f64;
    if s > 0.0 { 0.5 * (s + x / s) } else { 0.0 }
}

/// Modes with `part` attached to the motion `at`, and `resistance` along with it. The modes must be in order.
///
/// The squares `x` of the new frequencies solve `c + sum w / (p - x) = 0`, with a pole `p` at the square of each old frequency and, for a
/// mass, one more at 0. There is one between each two poles and, for a spring, one above them all.
/// It is found as Bunch, Nielsen and Sorensen do (Numerische Mathematik 31 (1978)), in a few steps.
fn attach(modes: &mut [Mode; HEAD_MODES], at: impl Fn(&Mode) -> f64, part: Part, resistance: f64) {
    let old = *modes;
    let mut pole = [0.0f64; HEAD_MODES + 1];
    let mut arm = [0.0f64; HEAD_MODES + 1];
    let mut weight = [0.0f64; HEAD_MODES + 1];
    // A mode that does not move there keeps its place.
    let own = |m: &Mode| { let v = at(m); if v.abs() < 1e-5 { 1e-5 } else { v } };
    // The pole of the mass comes before the others, and nothing comes after them.
    let (first, constant) = match part {
        Part::Spring(k) => (0, 1.0 / k),
        Part::Mass(m) => {
            weight[0] = 1.0 / m;
            (1, 0.0)
        }
    };
    for (i, m) in old.iter().enumerate() {
        pole[first + i] = m.x;
        arm[first + i] = own(m);
        weight[first + i] = arm[first + i] * arm[first + i];
    }
    let count = HEAD_MODES + first;
    let (pole, arm, weight) = (&pole[..count], &arm[..count], &weight[..count]);
    let push: f64 = weight.iter().sum();
    for (i, new) in modes.iter_mut().enumerate() {
        // Distances from the pole below.
        let last = i + 1 == count;
        let gap = if last { push / constant } else { pole[i + 1] - pole[i] };
        let (mut lo, mut hi, mut t) = (0.0, gap, 0.5 * gap);
        for _ in 0..24 {
            // The poles below and above, each as a constant and a single pole beside the gap with the same value and slope.
            let side = |from: usize, to: usize| {
                let (mut value, mut slope) = (0.0, 0.0);
                for (p, w) in pole[from..to].iter().zip(&weight[from..to]) {
                    let part = 1.0 / (p - pole[i] - t);
                    value += w * part;
                    slope += w * part * part;
                }
                (value, slope)
            };
            let ((below, below_slope), (above, above_slope)) = (side(0, i + 1), side(i + 1, count));
            let (near, next) = (below_slope * t * t, above_slope * (gap - t) * (gap - t));
            let rest = constant + below + below_slope * t + above - above_slope * (gap - t);
            let b = near + next + rest * gap;
            let root = if last {
                near / rest
            } else if b > 0.0 {
                2.0 * near * gap / (b * (1.0 + sqrt((1.0 - 4.0 * rest * near * gap / (b * b)).max(0.0))))
            } else {
                (b - sqrt(b * b - 4.0 * rest * near * gap)) / (2.0 * rest)
            };
            if (root - t).abs() <= (1e-9 * t.min(gap - t)).max(1e-13 * gap) {
                break;
            }
            if constant + below + above < 0.0 { lo = t } else { hi = t }
            t = if root > lo && root < hi { root } else { 0.5 * (lo + hi) };
        }
        let mut part_of = [0.0f64; HEAD_MODES];
        let (mut norm, mut moves) = (0.0, 0.0);
        for (j, p) in part_of.iter_mut().enumerate() {
            let apart = pole[first + j] - pole[i] - t;
            *p = arm[first + j] / if apart == 0.0 { 1e-9 } else { apart };
            norm += *p * *p;
            moves += *p * arm[first + j];
        }
        if let Part::Mass(m) = part {
            norm += m * moves * moves;
        }
        let scale = 1.0 / sqrt(norm);
        *new = Mode { x: pole[i] + t, loss: resistance * (moves * scale) * (moves * scale), ..Mode::default() };
        for (p, m) in part_of.iter().zip(&old) {
            let p = p * scale;
            new.loss += p * p * m.loss;
            new.feet += p * m.feet;
            new.top += p * m.top;
            new.volume += p * m.volume;
            new.heard[0] += p * m.heard[0];
            new.heard[1] += p * m.heard[1];
        }
    }
}

/// Puts the last mode where it belongs.
fn sort_last(modes: &mut [Mode; HEAD_MODES], used: usize) {
    let mut i = used - 1;
    while i > 0 && modes[i - 1].x > modes[i].x {
        modes.swap(i - 1, i);
        i -= 1;
    }
}

impl DrumHead {
    /// Frequency of a mode with the wave number `k`, and the mass of a square metre with the air on it.
    fn loaded(&self, k: f32) -> (f32, f32) {
        let mut hz = k / TWO_PI * sqrt_f32(self.tension_n_per_m / self.kg_per_m2);
        let mut mass = self.kg_per_m2;
        for _ in 0..12 {
            mass = self.kg_per_m2 + AIR_LOAD * AIR_DENSITY * SOUND_SPEED / hz;
            hz = 0.5 * (hz + k / TWO_PI * sqrt_f32(self.tension_n_per_m / mass));
        }
        (hz, mass)
    }

    /// The bare head: what a point at the bridge feels, and what is heard of it.
    fn head(&self, modes: &mut [Mode; HEAD_MODES]) {
        let mut rng = Rng::new(self.seed);
        let a = 0.5 * self.diameter_m;
        let area = PI * a * a;
        // The force spreads over the feet.
        let patch = |k: f32| 2.0 * bessel(1, k * self.foot_m) / (k * self.foot_m);
        let mut finish = |m: &mut Mode, n: u8, hz: f32, spread: f32| {
            let w = TWO_PI * hz;
            // A mode with nodal diameters pushes the air to and fro, and radiates as if it moved less volume. The scale is that of the
            // second round mode, on which measured losses and this formula agree.
            let part = match n { 0 => 1.0, 1 => 0.45, 2 => 0.25, _ => 0.16 } * (1.0 + 0.4 * rng.next_bipolar());
            let alike = 0.13 * (700.0 / hz) * part;
            let source = if n == 0 { m.volume as f32 } else { alike };
            let radiated = AIR_DENSITY * w * source * source / (4.0 * PI * SOUND_SPEED);
            m.x = (w * w) as f64;
            m.loss = (w * (radiated + self.loss + spread)) as f64;
            if n > 0 {
                let front = alike * exp_f32(self.front * ln_f32((hz / 300.0).max(1.0)));
                let sign = if rng.next_bipolar() < 0.0 { -1.0 } else { 1.0 };
                let apart = 0.8 * (hz / 1500.0).min(1.0) * rng.next_bipolar();
                m.heard = [(sign * front * (1.0 + apart)) as f64, (sign * front * (1.0 - apart)) as f64];
            }
        };
        for (m, (n, z, next)) in modes.iter_mut().zip(MEMBRANE) {
            let k = z / a;
            let (hz, mass) = self.loaded(k);
            // Only the one of each pair that moves the bridge.
            let twice = if n == 0 { 1.0 } else { 2.0 };
            let unit = sqrt_f32(twice / (area * mass)) / next;
            m.feet = (unit * bessel(n, k * (a - self.from_edge_m)) * patch(k)) as f64;
            m.volume = if n == 0 { (unit * area * 2.0 * next / z) as f64 } else { 0.0 };
            finish(m, n, hz, 0.0);
        }
        // `z^2 / 8` modes that move the bridge lie below `z`.
        let first = MEMBRANE[MEMBRANE.len() - 1].1;
        let last = HIGHEST_HZ * TWO_PI * a / sqrt_f32(self.tension_n_per_m / self.kg_per_m2);
        let grow = exp_f32(ln_f32(last / first) / GROUPS as f32);
        let mut from = first;
        for m in &mut modes[MEMBRANE.len()..MEMBRANE.len() + GROUPS] {
            let to = from * grow;
            let k = 0.5 * (from + to) / a;
            let (hz, mass) = self.loaded(k);
            let count = (to * to - from * from) / 8.0;
            m.feet = (sqrt_f32(2.0 * count / (area * mass)) * patch(k)) as f64;
            finish(m, 3, hz, 0.35 * (grow - 1.0));
            from = to;
        }
    }

    /// The modes as the strings feel them on the bridge.
    pub fn modes(&self) -> [BoxMode; HEAD_MODES] {
        let mut m = [Mode::default(); HEAD_MODES];
        self.head(&mut m);
        // The air in the vent, which nothing holds yet but the air in the pot.
        let plug = self.vent_m2 / sqrt_f32(AIR_DENSITY * self.vent_m2 * self.vent_m);
        let radiated = |w: f32| AIR_DENSITY * w * plug * plug / (4.0 * PI * SOUND_SPEED);
        m[HEAD_MODES - 2] = Mode { x: 1.0, loss: (TWO_PI * 300.0 * (radiated(TWO_PI * 300.0) + 0.03)) as f64, volume: plug as f64, ..Mode::default() };
        // Out of the way until its turn comes.
        m[HEAD_MODES - 1] = Mode { x: 1.0e12, ..Mode::default() };
        sort_last(&mut m, HEAD_MODES - 1);
        let air = AIR_DENSITY * SOUND_SPEED * SOUND_SPEED / self.volume_m3;
        attach(&mut m, |m| m.volume, Part::Spring(air as f64), 0.0);
        attach(&mut m, |m| m.feet, Part::Mass(self.feet_kg as f64), self.resistance as f64);
        // The top of the bridge under the strings. Free in the air, both parts of it would swing at `bridge_hz`.
        let w = TWO_PI * self.bridge_hz;
        let spring = w * w * self.top_kg * self.feet_kg / (self.top_kg + self.feet_kg);
        let top_kg = self.top_kg + self.mute_kg;
        m[HEAD_MODES - 1] = Mode { x: (self.strings_n_per_m / top_kg) as f64, top: 1.0 / sqrt_f32(top_kg) as f64, ..Mode::default() };
        sort_last(&mut m, HEAD_MODES);
        attach(&mut m, |m| m.top - m.feet, Part::Spring(spring as f64), (spring * self.bridge_loss / w) as f64);

        let mut out = [BoxMode::default(); HEAD_MODES];
        for (o, m) in out.iter_mut().zip(&m) {
            let w = sqrt_f32(m.x as f32);
            let top = if m.top < 0.0 { m.top.min(-1e-4) } else { m.top.max(1e-4) };
            *o = BoxMode {
                freq_hz: w / TWO_PI,
                q: (w as f64 / m.loss) as f32,
                mass_kg: (1.0 / (top * top)) as f32,
                heard_m: m.heard.map(|h| ((h + m.volume) / top) as f32 / self.mic_m),
            };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fretted_string::{FrettedString, FrettedStringSpec, Neck, NeckSurface, Push};
    use crate::sound_box::SoundBoard;

    /// The banjo of the paper, without the back.
    const HEAD: DrumHead = DrumHead {
        diameter_m: 0.268, kg_per_m2: 0.30, tension_n_per_m: 5330.0, from_edge_m: 0.085, foot_m: 0.006, loss: 0.004, volume_m3: 0.0056,
        vent_m2: 0.010, vent_m: 0.05, top_kg: 0.0011, feet_kg: 0.0004, bridge_hz: 3500.0, bridge_loss: 0.36, mute_kg: 0.0,
        strings_n_per_m: 20_000.0, resistance: 1.0, mic_m: 0.45, front: 0.4, seed: 1,
    };

    /// Power mean of the mobility in dB over a third of an octave.
    fn mobility(modes: &[BoxMode], hz: f32) -> f32 {
        let sum: f32 = (0..100).map(|i| {
            let f = hz * 2f32.powf((i as f32 / 100.0 - 0.5) / 3.0);
            let (mut re, mut im) = (0.0, 0.0);
            for m in modes {
                let apart = m.q * (m.freq_hz / f - f / m.freq_hz);
                let part = m.q / (TWO_PI * m.freq_hz * m.mass_kg) / (1.0 + apart * apart);
                re += part;
                im += part * apart;
            }
            re * re + im * im
        }).sum();
        10.0 * (sum / 100.0).log10()
    }

    /// The lowest mode of the head was measured at 290 Hz, and lies at 380 Hz without the air.
    #[test]
    fn the_air_weighs_on_the_head() {
        let k = MEMBRANE[0].1 / 0.134;
        let free = k / TWO_PI * (HEAD.tension_n_per_m / HEAD.kg_per_m2).sqrt();
        assert!((free - 380.0).abs() < 5.0 && (HEAD.loaded(k).0 - 290.0).abs() < 8.0, "{free} {}", HEAD.loaded(k).0);
    }

    /// Figure 11 of the paper: a spring at first, a hill from 500 to 900 Hz, a mass, and the small hill of the bridge.
    #[test]
    fn the_bridge_moves_as_measured() {
        let m = HEAD.modes();
        for (hz, db) in [(100.0, -33.0), (200.0, -25.0), (700.0, -9.0), (1500.0, -20.0), (3500.0, -25.0), (6000.0, -30.0)] {
            let got = mobility(&m, hz);
            assert!((got - db).abs() < 4.5, "{hz} Hz: {got} dB, measured {db}");
        }
        assert!(mobility(&m, 3500.0) > mobility(&m, 2500.0) + 2.0);
        let heavy = DrumHead { mute_kg: 0.010, ..HEAD }.modes();
        assert!(mobility(&heavy, 1500.0) < mobility(&m, 1500.0) - 10.0);
    }

    /// Whatever is attached, the modes stay in order, lose energy, and share the mass at the top of the bridge.
    #[test]
    fn attached_parts_keep_the_books() {
        for h in [HEAD, DrumHead { tension_n_per_m: 3000.0, ..HEAD }, DrumHead { tension_n_per_m: 9000.0, mute_kg: 0.01, ..HEAD }, DrumHead { volume_m3: 0.05, bridge_hz: 6000.0, ..HEAD }] {
            let m = h.modes();
            assert!(m.windows(2).all(|w| w[0].freq_hz <= w[1].freq_hz));
            assert!(m.iter().all(|m| m.freq_hz > 20.0 && m.q > 0.4 && m.q < 1000.0 && m.mass_kg > 0.0 && m.heard_m.iter().all(|h| h.is_finite())));
            let share: f32 = m.iter().map(|m| 1.0 / m.mass_kg).sum();
            assert!((share * (h.top_kg + h.mute_kg) - 1.0).abs() < 1e-4, "{share}");
        }
    }

    /// Strings without loss on a head without loss, which moves far more than any other body.
    #[test]
    fn strings_and_head_never_gain_energy() {
        for sr in [44_100.0f32, 48_000.0, 96_000.0] {
            let mut modes = [[BoxMode::default(); 4]; HEAD_MODES / 4];
            modes.as_flattened_mut().copy_from_slice(&HEAD.modes());
            for m in modes.as_flattened_mut() {
                m.q = 1.0e5;
            }
            let mut body = SoundBoard::<{ HEAD_MODES / 4 }>::new();
            body.tune_modes(&modes, sr);
            let mut strings: Vec<Box<FrettedString<2048>>> = [(50.0, 0.00146), (55.0, 0.00066), (59.0, 0.00047), (62.0, 0.00039)].iter().map(|(open, mass)| {
                let mut s = Box::new(FrettedString::new(FrettedStringSpec {
                    open_midi: *open, length_m: 0.67, mass_kg_per_m: *mass, inharmonicity: 2.0e-5, decay: 0.0, decay_hf: 0.0,
                    stopped_decay: 0.0, stopped_decay_hf: 0.0, detune_cents: 0.3, turn_rate: 1.0, elasticity: 0.0,
                    neck: Neck { surface: NeckSurface::None, nut_height_m: 0.0, bridge_height_m: 0.0, stiffness: 1.0, loss: 0.0 },
                }));
                s.prepare(sr);
                s
            }).collect();
            let z: f32 = strings.iter().map(|s| s.impedance()).sum::<f32>() * 1.09;
            let mut loudest = [0.0f32; 6];
            for n in 0..(6.0 * sr) as usize {
                let f = if n < (0.002 * sr) as usize { 2.0 } else { 0.0 };
                let mut force = 0.0;
                for (i, s) in strings.iter_mut().enumerate() {
                    let got = s.tick(&Push { force: if i < 2 { [f, 0.4 * f] } else { [0.0; 2] }, distance_m: 0.1, ..Push::default() });
                    force += got[0] + 0.3 * got[1];
                }
                let (v, _) = body.process(force, z);
                assert!(v.is_finite());
                for s in &mut strings {
                    s.move_bridge([v, 0.3 * v]);
                }
                let level: f32 = strings.iter().map(|s| s.level() * s.impedance()).sum();
                let part = &mut loudest[(n as f32 / sr) as usize];
                *part = part.max(level);
            }
            assert!(loudest[0] > 0.0 && loudest[1..].iter().all(|l| *l < 1.05 * loudest[0]), "{sr}: {loudest:?}");
        }
    }
}
