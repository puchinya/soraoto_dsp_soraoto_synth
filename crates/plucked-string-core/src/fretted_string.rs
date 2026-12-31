//! A string over a neck: two polarisations as velocity waves in SI units, and its contact with frets or a smooth fingerboard.
//!
//! The waves of a polarisation run in one loop of delay. The nut is its end, where the filters for loss and stiffness sit, and the
//! bridge is its middle, so a point at a distance from the bridge is passed twice: before and after the middle. Everything near the
//! bridge (pluck, pickups, high frets) is at its true distance. The string reads and pushes at such points through two slots.
//!
//! A contact is a one-sided spring solved in closed form with a discrete gradient. What the string loses is what the spring stores,
//! at any stiffness and any sample rate, so contacts cannot add energy. See `docs/design/string-method.md` for the comparison with
//! other methods.

use crate::math::{abs_f32, atan_f32, clamp, cos_f32, exp2_f32, exp_f32, floor_f32, midi_to_hz, sin_f32, sqrt_f32, TWO_PI};
use crate::simd::F32x4;

pub const MAX_CONTACTS: usize = 24;
/// The contacts look this many samples ahead at once.
const CHUNK: usize = 4;
/// Changes of pitch and damping are taken over this often.
const CONTROL: u32 = 16;
/// Allpasses for the stiffness. Half of them work on the output of the others from the sample before, which fills four lanes.
const STAGES: usize = 6;
/// Slots after the end of the loop that repeat its start, for reads of four at once.
const GUARD: usize = 4;

/// What the string can hit.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum NeckSurface {
    /// Nothing, for a string that is far from its neck.
    None,
    /// This many frets.
    Frets(u8),
    /// A fingerboard without frets that ends this many semitones above the nut.
    Smooth(u8),
}

#[derive(Copy, Clone, Debug)]
pub struct Neck {
    pub surface: NeckSurface,
    /// Height of the open string over the frets or the fingerboard at the nut and at the bridge.
    pub nut_height_m: f32,
    pub bridge_height_m: f32,
    /// Stiffness of a contact in N/m.
    pub stiffness: f32,
    /// Part of the speed that a contact takes from the string for each sample at 48 kHz: 0 for none.
    pub loss: f32,
}

/// The values of a string, at the tuning `open_midi`.
#[derive(Copy, Clone, Debug)]
pub struct FrettedStringSpec {
    pub open_midi: f32,
    pub length_m: f32,
    pub mass_kg_per_m: f32,
    /// `B` of the open string: partial n is at `n f0 sqrt(1 + B n^2)`.
    pub inharmonicity: f32,
    /// Decay in 1/s at frequency `f`: `decay + decay_hf * f^2`.
    pub decay: f32,
    pub decay_hf: f32,
    /// What a finger that stops the string adds to `decay` and to `decay_hf`: little behind a fret, more where only the flesh holds it.
    pub stopped_decay: f32,
    pub stopped_decay_hf: f32,
    /// How much sharper the string swings along the neck's surface than towards it.
    pub detune_cents: f32,
    /// How fast the swing turns from one direction to the other, in rad/s.
    pub turn_rate: f32,
    /// Tension rises by this part for each unit of stretch (`E A / T`): the pitch of a strong note starts high.
    pub elasticity: f32,
    pub neck: Neck,
}

/// What acts on the string during one sample.
#[derive(Copy, Clone, Debug, Default)]
pub struct Push {
    /// Force in newtons, away from the neck and along its surface.
    pub force: [f32; 2],
    /// Where the force acts, from the bridge.
    pub distance_m: f32,
    /// Speed of the bridge in m/s, moved by the other strings and the body.
    pub bridge_speed: [f32; 2],
    /// Soft things that rest on the string: the pick or finger before it lets go, a hand that mutes, a finger on a node.
    pub touch: [Touch; 2],
}

/// Something soft on the string at one point. It only takes energy: a damper, solved together with the string.
#[derive(Copy, Clone, Debug, Default)]
pub struct Touch {
    pub distance_m: f32,
    /// 0 for no contact; 0.5 swallows as much of the passing waves as one point can; 1 holds the string still there.
    pub grip: f32,
}

/// Something with a mass that hits the string from above and bounces off: the thumb of a slap.
#[derive(Copy, Clone, Debug, Default)]
pub struct Hammer {
    pub mass_kg: f32,
    /// Of its surface, in N/m.
    pub stiffness: f32,
    /// Away from the neck, so it is negative on the way to the string.
    pub speed: f32,
    /// How far the string is pressed into it. 0 where they meet, negative with room between them.
    pub depth_m: f32,
}

#[derive(Copy, Clone)]
struct Contact {
    /// Samples since the wave left the filters at the nut, on its way to the bridge and on its way back.
    out: u32,
    back: u32,
    /// Room under the string at rest: now, and where it belongs. They differ after the string was stopped elsewhere, until it has
    /// risen: a fret that comes nearer must not find the string inside itself, which would be energy from nothing.
    clearance: f32,
    nominal: f32,
    height: f32,
    /// Which fret, or which point of a smooth fingerboard.
    number: i32,
}

/// `LEN` is a power of two and at least [`required_len`] of the lowest note.
#[derive(Clone)]
pub struct FrettedString<const LEN: usize> {
    spec: FrettedStringSpec,
    sample_rate: f32,
    dt: f32,
    /// Speed that one newton gives to each of the two waves: `1 / (2 Z)`.
    half_admittance: f32,
    y: [f32; LEN],
    x: [f32; LEN],
    y_guard: [f32; GUARD],
    x_guard: [f32; GUARD],
    pos: usize,
    /// Where the waves turned at the bridge in the last sample: the slot, and how far it was past it.
    bridge_at: usize,
    bridge_part: f32,
    clock: u32,
    awake: bool,
    // Wanted state
    pitch: f32,
    stop: f32,
    new_length: bool,
    mute: f32,
    mute_hf: f32,
    // State that follows it
    mute_now: f32,
    mute_hf_now: f32,
    allpass: f32,
    allpass_target: f32,
    delay: [f32; 2],
    delay_step: [f32; 2],
    delay_target: [f32; 2],
    moving: bool,
    known: [f32; 6],
    half_period: f32,
    speaking_m: f32,
    // Filters
    read: [usize; 2],
    lagrange: [[f32; 4]; 2],
    gain: f32,
    lowpass: f32,
    turn: [f32; 2],
    lp_state: [f32; 4],
    ap_state: [[f32; 4]; STAGES / 2],
    ap_between: [f32; 4],
    // Contacts
    contacts: [Contact; MAX_CONTACTS],
    contact_count: usize,
    lowest_clearance: f32,
    contacts_hold: u32,
    contacts_on: bool,
    /// Something moved the string at a contact, so the heights must be taken from the waves again.
    heights_stale: bool,
    contact_damping: f32,
    // Mean square of the waves
    level: f32,
    level_rate: f32,
    level_smooth: f32,
}

/// Number of slots that a string needs for its lowest note.
pub fn required_len(sample_rate: f32, lowest_midi: f32) -> usize {
    ((sample_rate / midi_to_hz(lowest_midi)) as usize + 8).next_power_of_two()
}

/// Lag of an allpass `(a + z^-1) / (1 + a z^-1)` and of the lowpass `(1 - a) / (1 - a z^-1)` in radians.
#[inline]
fn allpass_lag(a: f32, w: f32, sin: f32, cos: f32) -> f32 {
    w - 2.0 * atan_f32(a * sin / (1.0 + a * cos))
}
#[inline]
fn lowpass_lag(a: f32, sin: f32, cos: f32) -> f32 {
    atan_f32(a * sin / (1.0 - a * cos))
}

impl<const LEN: usize> FrettedString<LEN> {
    const MASK: usize = LEN - 1;

    pub const fn new(spec: FrettedStringSpec) -> Self {
        assert!(LEN.is_power_of_two() && LEN >= 64);
        let none = Contact { out: 0, back: 0, clearance: 0.0, nominal: 0.0, height: 0.0, number: 0 };
        Self {
            spec,
            sample_rate: 0.0,
            dt: 0.0,
            half_admittance: 0.0,
            y: [0.0; LEN],
            x: [0.0; LEN],
            y_guard: [0.0; GUARD],
            x_guard: [0.0; GUARD],
            pos: 0,
            bridge_at: 0,
            bridge_part: 0.0,
            clock: 0,
            awake: false,
            pitch: 0.0,
            stop: 0.0,
            new_length: false,
            mute: 0.0,
            mute_hf: 0.0,
            mute_now: 0.0,
            mute_hf_now: 0.0,
            allpass: 0.0,
            allpass_target: 0.0,
            delay: [0.0; 2],
            delay_step: [0.0; 2],
            delay_target: [0.0; 2],
            moving: false,
            known: [0.0; 6],
            half_period: 0.0,
            speaking_m: 0.0,
            read: [0; 2],
            lagrange: [[0.0; 4]; 2],
            gain: 0.0,
            lowpass: 0.0,
            turn: [1.0, 0.0],
            lp_state: [0.0; 4],
            ap_state: [[0.0; 4]; STAGES / 2],
            ap_between: [0.0; 4],
            contacts: [none; MAX_CONTACTS],
            contact_count: 0,
            lowest_clearance: 0.0,
            contacts_hold: 0,
            contacts_on: false,
            heights_stale: false,
            contact_damping: 0.0,
            level: 0.0,
            level_rate: 0.0,
            level_smooth: 0.0,
        }
    }

    /// Makes a string at `at`, where nothing has to be yet, without a copy of it on the stack. Call [`prepare`](Self::prepare) afterwards.
    ///
    /// # Safety
    /// `at` must be valid for writes and aligned.
    pub unsafe fn init_at(at: *mut Self, spec: FrettedStringSpec) {
        // Everything but these two is made of numbers and flags that start at zero, as in `new`.
        at.write_bytes(0, 1);
        (&raw mut (*at).spec).write(spec);
        (&raw mut (*at).turn).write([1.0, 0.0]);
    }

    /// Puts another string on, in place: a string is too large to pass over a small stack. Call [`prepare`](Self::prepare) afterwards.
    pub fn refit(&mut self, spec: FrettedStringSpec) {
        self.spec = spec;
    }

    /// Call it before the first note and when the sample rate changes. The string is silent and open afterwards.
    pub fn prepare(&mut self, sample_rate: f32) {
        let s = &self.spec;
        self.sample_rate = sample_rate;
        self.dt = 1.0 / sample_rate;
        // Equal to nothing, so that everything is tuned again.
        self.known = [f32::NAN; 6];
        self.half_admittance = 0.5 / (s.mass_kg_per_m * 2.0 * s.length_m * midi_to_hz(s.open_midi));
        self.level_rate = 1.0 - exp_f32(-self.dt / 0.020);
        self.contact_damping = 1.0 - exp2_f32((48_000.0 * self.dt) * crate::math::ln_f32(1.0 - clamp(s.neck.loss, 0.0, 0.99)) / 0.693_147_2);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.silence();
        (self.mute, self.mute_hf, self.mute_now, self.mute_hf_now) = (0.0, 0.0, 0.0, 0.0);
        self.clock = 0;
        // With the ring empty these only decide about the last bits, but the same notes must give the same bits.
        (self.pos, self.bridge_at, self.bridge_part) = (0, 0, 0.0);
        (self.allpass, self.allpass_target, self.heights_stale) = (0.0, 0.0, true);
        self.known = [f32::NAN; 6];
        self.note(self.spec.open_midi, 0.0);
    }

    fn silence(&mut self) {
        self.y.fill(0.0);
        self.x.fill(0.0);
        self.y_guard = [0.0; GUARD];
        self.x_guard = [0.0; GUARD];
        self.lp_state = [0.0; 4];
        self.ap_state = [[0.0; 4]; STAGES / 2];
        self.ap_between = [0.0; 4];
        self.level = 0.0;
        self.level_smooth = 0.0;
        self.contacts_on = false;
        self.contacts_hold = 0;
        self.awake = false;
    }

    /// Stops the string `stop` semitones above the open one (a fret, or any place on a smooth fingerboard) and tunes it to `pitch`.
    /// A string that still sounds glides to the new length within milliseconds.
    pub fn note(&mut self, pitch: f32, stop: f32) {
        self.stop = stop.max(0.0);
        self.pitch = pitch;
        self.speaking_m = self.spec.length_m * exp2_f32(-self.stop / 12.0);
        self.new_length = true;
        if !self.awake {
            // Once for the loss, which the allpasses are matched to, and once to take over both.
            self.control(true);
            self.control(true);
        }
    }

    /// Changes the pitch by the tension, for a bend or vibrato, without a change of the length.
    pub fn set_pitch(&mut self, pitch: f32) {
        self.pitch = pitch;
    }

    /// A hand on the string: more decay in 1/s, and more by `f^2`. Zero for a free string.
    pub fn set_mute(&mut self, decay: f32, decay_hf: f32) {
        self.mute = decay.max(0.0);
        self.mute_hf = decay_hf.max(0.0);
    }

    pub fn spec(&self) -> &FrettedStringSpec {
        &self.spec
    }

    pub fn is_awake(&self) -> bool {
        self.awake
    }

    /// Force in newtons that holds the string at one point for each m/s of a wave.
    pub fn impedance(&self) -> f32 {
        0.5 / self.half_admittance
    }

    /// Mean square of the waves in (m/s)^2.
    pub fn level(&self) -> f32 {
        self.level
    }

    fn inharmonicity(&self) -> f32 {
        let r = self.spec.length_m / self.speaking_m;
        self.spec.inharmonicity * r * r
    }

    /// The coefficient of the allpasses that puts a partial near 2.3 kHz in its place; those below follow closely.
    fn design_allpass(&self) -> f32 {
        let f0 = midi_to_hz(self.pitch);
        let b = self.inharmonicity();
        let m = floor_f32(2300.0 / f0).max(3.0);
        let f = m * f0 * sqrt_f32((1.0 + b * m * m) / (1.0 + b));
        if f > 0.4 * self.sample_rate {
            return 0.0;
        }
        let (w0, w) = (TWO_PI * f0 * self.dt, TWO_PI * f * self.dt);
        let (s0, c0, s, c) = (sin_f32(w0), cos_f32(w0), sin_f32(w), cos_f32(w));
        let stages = STAGES as f32;
        let ratio = w / w0;
        // How far the partial lags behind its place, in radians.
        let error = |a: f32| {
            let at0 = stages * allpass_lag(a, w0, s0, c0) + lowpass_lag(self.lowpass, s0, c0);
            let at = stages * allpass_lag(a, w, s, c) + lowpass_lag(self.lowpass, s, c);
            (TWO_PI - at0) * ratio + at - TWO_PI * m
        };
        // The loop must keep room for its reads and at least a part of the string.
        let longest = (TWO_PI / w0 * 0.25).min(TWO_PI / w0 - 14.0).max(stages);
        let steepest = -clamp((longest - stages) / (longest + stages), 0.0, 0.92);
        let (mut near, mut far) = (0.0, 0.0);
        let mut found = false;
        for i in 1..=12 {
            far = steepest * i as f32 / 12.0;
            if error(far) <= 0.0 {
                found = true;
                break;
            }
            near = far;
        }
        if !found {
            return far;
        }
        for _ in 0..12 {
            let mid = 0.5 * (near + far);
            if error(mid) > 0.0 { near = mid } else { far = mid }
        }
        0.5 * (near + far)
    }

    /// Takes over what changed. `now` jumps there, for a string without sound.
    fn control(&mut self, now: bool) {
        let s = self.spec;
        let follow = if now { 1.0 } else { 0.25 };
        for (value, target) in [(&mut self.mute_now, self.mute), (&mut self.mute_hf_now, self.mute_hf), (&mut self.allpass, self.allpass_target)] {
            *value = if abs_f32(target - *value) < 1e-3 * abs_f32(target) + 1e-12 { target } else { *value + (target - *value) * follow };
        }
        self.level_smooth += (self.level - self.level_smooth) * if now { 1.0 } else { 0.1 };
        // Mean square of the slope: both waves of both polarisations over the speed of sound squared.
        let c = 2.0 * s.length_m * midi_to_hz(s.open_midi);
        let stretch = 0.5 * s.elasticity * 2.0 * self.level_smooth / (c * c);
        let glide = 0.5 * stretch.min(0.12);

        let on = self.contact_count > 0 && {
            // Height of a string that swings at its fundamental, with room for peaks.
            let reach = 8.0 * sqrt_f32(self.level) * self.half_period * self.dt;
            self.contacts_hold > 0 || reach > self.lowest_clearance
        };
        // The heights follow the speed from sample to sample. Now and then they are taken from the waves, against rounding errors.
        if on && (!self.contacts_on || self.heights_stale || self.clock % 8192 == 0) {
            self.heights_stale = false;
            for i in 0..self.contact_count {
                self.contacts[i].height = self.height(self.contacts[i].out, self.contacts[i].back);
            }
        }
        self.contacts_on = on;
        self.contacts_hold = self.contacts_hold.saturating_sub(CONTROL);

        // 0.02 cents is far below what can be heard.
        let glide = floor_f32(glide * 1.0e5 + 0.5) * 1.0e-5;
        let known = [self.pitch, self.stop, self.mute_now, self.mute_hf_now, self.allpass, glide];
        if known != self.known {
            self.known = known;
            self.retune(glide, now);
        }
        if self.new_length {
            self.new_length = false;
            self.allpass_target = self.design_allpass();
        }
        if self.moving {
            for p in 0..2 {
                let left = self.delay_target[p] - self.delay[p];
                // At most 0.4 samples per sample: the wave is then never read backwards.
                self.delay_step[p] = clamp(left / CONTROL as f32, -0.4, 0.4);
                if abs_f32(left) < 2e-4 {
                    self.delay[p] = self.delay_target[p];
                    self.delay_step[p] = 0.0;
                }
            }
            self.moving = self.delay_step != [0.0; 2];
            self.set_read();
            self.place_contacts();
        }
    }

    fn retune(&mut self, glide: f32, now: bool) {
        let s = self.spec;
        let longest = (LEN - 8) as f32;
        let period = clamp(self.sample_rate / (midi_to_hz(self.pitch) * (1.0 + glide)), 18.0, longest);
        let f0 = self.sample_rate / period;
        let w0 = TWO_PI / period;
        let (sin, cos) = (sin_f32(w0), cos_f32(w0));
        self.half_period = 0.5 * period;

        // Loss of one round trip, right at the fundamental and at a high frequency.
        let finger = if self.stop > 0.0 { [s.stopped_decay, s.stopped_decay_hf] } else { [0.0; 2] };
        let decay = s.decay + self.mute_now + finger[0];
        let decay_hf = s.decay_hf + self.mute_hf_now + finger[1];
        let high = clamp(3.0 * f0, 2500.0, 0.3 * self.sample_rate);
        let cos_high = cos_f32(TWO_PI * high * self.dt);
        // |H|^2 = (1 - a)^2 / (1 - 2 a cos + a^2) = r^2, solved for a
        let r2 = exp_f32(-2.0 * decay_hf * (high * high - f0 * f0) / f0).max(1e-4);
        let lowpass = if r2 > 0.999_99 { 0.0 } else {
            let q = (1.0 - r2 * cos_high) / (1.0 - r2);
            q - sqrt_f32((q * q - 1.0).max(0.0))
        };
        self.lowpass = clamp(lowpass, 0.0, 0.97);
        let a = self.lowpass;
        let at_f0 = (1.0 - a) / sqrt_f32(1.0 - 2.0 * a * cos + a * a);
        self.gain = (exp_f32(-(decay + decay_hf * f0 * f0) / f0) / at_f0).min(0.999_99);

        let angle = clamp(s.turn_rate / f0, 0.0, 0.05);
        self.turn = [sqrt_f32(1.0 - angle * angle), angle];

        // One more sample passes between the two halves of the allpasses.
        let filters = (STAGES as f32 * allpass_lag(self.allpass, w0, sin, cos) + lowpass_lag(a, sin, cos)) / w0 + 1.0;
        self.delay_target = [period - filters, period * exp2_f32(-s.detune_cents / 1200.0) - filters];
        for d in &mut self.delay_target {
            *d = d.max(8.0);
        }
        if now {
            self.delay = self.delay_target;
            self.delay_step = [0.0; 2];
            self.set_read();
            self.place_contacts();
        }
        self.moving = !now;
    }

    /// Third-order Lagrange interpolation in its middle section, where its gain is at most 1.
    fn set_read(&mut self) {
        for p in 0..2 {
            let whole = self.delay[p] as usize - 1;
            let d = self.delay[p] - whole as f32;
            // Oldest first, as the slots lie in memory.
            self.read[p] = whole + 3;
            self.lagrange[p] = [
                d * (d - 1.0) * (d - 2.0) / 6.0,
                -d * (d - 1.0) * (d - 3.0) / 2.0,
                d * (d - 2.0) * (d - 3.0) / 2.0,
                -(d - 1.0) * (d - 2.0) * (d - 3.0) / 6.0,
            ];
        }
    }

    /// Samples between the bridge and a point.
    #[inline(always)]
    fn samples_from_bridge(&self, distance_m: f32) -> f32 {
        clamp(distance_m / self.speaking_m * self.half_period, 0.0, 0.5 * self.delay[0] - 3.0)
    }

    fn place_contacts(&mut self) {
        let neck = self.spec.neck;
        let (first, last) = match neck.surface {
            NeckSurface::None => (1, 0),
            NeckSurface::Frets(n) => (self.stop as i32 + 1, n as i32),
            NeckSurface::Smooth(_) => (1, MAX_CONTACTS as i32),
        };
        let middle = 0.5 * self.delay[0];
        let end = self.delay[0].min(self.delay[1]) as u32 - 1;
        // A stopped string lies on the neck where the finger is.
        let start = if self.stop > 0.0 { 0.0 } else { neck.nut_height_m };
        let (mut count, mut last_out) = (0, 0u32);
        let before = self.contacts;
        let mut found = 0;
        self.lowest_clearance = f32::MAX;
        for k in first..=last {
            let semitones = match neck.surface {
                // Closer together next to the finger, where the string leaves the board at a flat angle.
                NeckSurface::Smooth(end) => {
                    let above = if k <= 8 { 0.5 * k as f32 } else { (k - 4) as f32 };
                    if self.stop + above > end as f32 {
                        break;
                    }
                    above
                }
                _ => k as f32 - self.stop,
            };
            let part = exp2_f32(-semitones / 12.0);
            let p = part * self.half_period;
            let (out, back) = ((middle - p + 0.5) as i32, (middle + p + 0.5) as u32);
            // The slots of a chunk must be written, not yet read, and used by one contact only.
            if out < CHUNK as i32 || back > end || (count > 0 && out as u32 - last_out < CHUNK as u32) || back - (out as u32) < CHUNK as u32 {
                continue;
            }
            if count == MAX_CONTACTS {
                break;
            }
            let clearance = (start + (neck.bridge_height_m - start) * (1.0 - part)).max(1.0e-4);
            // The same fret keeps the height of the string over it. Both lists run from the nut to the bridge.
            while found < self.contact_count && before[found].number < k {
                found += 1;
            }
            let mut room_before = f32::MAX;
            let height = if !self.contacts_on {
                0.0
            } else if found < self.contact_count && before[found].number == k {
                // Its slots moved a little: take in or leave out the ones between.
                let b = before[found];
                room_before = b.clearance;
                let slots = |from: u32, to: u32| (from..to).map(|d| self.y[self.pos.wrapping_sub(d as usize) & Self::MASK]).sum::<f32>();
                let (out, back) = (out as u32, back);
                b.height + self.dt * (slots(out + 1, b.out + 1) - slots(b.out + 1, out + 1) + slots(b.back + 1, back + 1) - slots(back + 1, b.back + 1))
            } else {
                self.height(out as u32, back)
            };
            let now = clearance.max((-height).min(room_before));
            self.contacts[count] = Contact { out: out as u32, back, clearance: now, nominal: clearance, height, number: k };
            self.lowest_clearance = self.lowest_clearance.min(clearance);
            last_out = out as u32;
            count += 1;
        }
        self.contact_count = count;
    }

    /// Height of the string at a contact over its place at rest. The waves are the slope, so their sum from there to the bridge is it.
    /// The slot at `out` is the next one to pass, so it does not count yet.
    fn height(&self, out: u32, back: u32) -> f32 {
        let (mut d, last) = (out as usize + 1, back as usize);
        let mut sum = F32x4::splat(0.0);
        while d + 3 <= last {
            sum = sum + Self::four(&self.y, &self.y_guard, self.pos.wrapping_sub(d + 3) & Self::MASK);
            d += 4;
        }
        let mut sum = sum.sum();
        while d <= last {
            sum += self.y[self.pos.wrapping_sub(d) & Self::MASK];
            d += 1;
        }
        sum * self.dt
    }

    #[inline(always)]
    fn add(ring: &mut [f32; LEN], guard: &mut [f32; GUARD], slot: usize, v: f32) {
        ring[slot] += v;
        if slot < GUARD {
            guard[slot] = ring[slot];
        }
    }

    /// Four slots in a row, over the end of the loop if needed.
    #[inline(always)]
    fn four(ring: &[f32; LEN], guard: &[f32; GUARD], slot: usize) -> F32x4 {
        match ring.get(slot..slot + 4).and_then(|s| <&[f32; 4]>::try_from(s).ok()) {
            Some(v) => F32x4::load(v),
            None => {
                let at = |i: usize| if slot + i < LEN { ring[slot + i] } else { guard[slot + i - LEN] };
                F32x4::new([at(0), at(1), at(2), at(3)])
            }
        }
    }

    /// Force of the spring over one sample, for `depth` before it and the speed `v` that the string has without it.
    #[inline(always)]
    fn spring(depth: f32, v: f32, dt: f32, half_admittance: f32, k: f32) -> f32 {
        let free = -dt * v;
        if depth < 0.0 && depth + free <= 0.0 {
            return 0.0;
        }
        let c = 0.5 * dt * half_admittance * k;
        if depth >= 0.0 {
            let d = (free - 2.0 * c * depth) / (1.0 + c);
            if depth + d >= 0.0 {
                return k * (depth + 0.5 * d);
            }
            // It leaves: d^2 - free d - c depth^2 = 0, the lower root.
            let d = 0.5 * (free - sqrt_f32(free * free + 4.0 * c * depth * depth));
            return if d < -1e-18 { -0.5 * k * depth * depth / d } else { 0.0 };
        }
        // It arrives: (1 + c) d^2 + (2 c depth - free) d + c depth^2 = 0, the upper root.
        let b = 2.0 * c * depth - free;
        let d = 0.5 * (sqrt_f32((b * b - 4.0 * (1.0 + c) * c * depth * depth).max(0.0)) - b) / (1.0 + c);
        let end = (depth + d).max(0.0);
        if d > 1e-18 { 0.5 * k * end * end / d } else { 0.0 }
    }

    /// The contacts for the next four samples. Their slots are written already and do not overlap.
    fn touch_neck(&mut self) {
        let (dt, ha, k) = (self.dt, self.half_admittance, self.spec.neck.stiffness);
        let keep = 1.0 - self.contact_damping;
        for i in 0..self.contact_count {
            let c = self.contacts[i];
            let a = self.pos.wrapping_sub(c.out as usize) & Self::MASK;
            let b = self.pos.wrapping_sub(c.back as usize) & Self::MASK;
            let v = Self::four(&self.y, &self.y_guard, a) - Self::four(&self.y, &self.y_guard, b);
            let mut height = c.height;
            if height - dt * v.abs().sum() > -c.clearance {
                height += dt * v.sum();
            } else {
                // One sample depends on the one before, so this part is not for lanes. It is short: few contacts are close.
                for (j, v) in v.to_array().into_iter().enumerate() {
                    let depth = -(height + c.clearance);
                    // Not in the sample of the arrival: braked, the string might not arrive, and then its depth would come from nothing.
                    let keep = if depth >= 0.0 { keep } else { 1.0 };
                    let force = Self::spring(depth, v * keep, dt, ha * keep, k);
                    let mut after = v;
                    if force > 0.0 {
                        // A damper beside the spring, solved together with it: it brakes what the wave and the spring give.
                        after = (v + force * ha) * keep;
                        let change = after - v;
                        Self::add(&mut self.y, &mut self.y_guard, (a + j) & Self::MASK, change);
                        Self::add(&mut self.y, &mut self.y_guard, (b + j) & Self::MASK, -change);
                    }
                    height += dt * after;
                }
            }
            self.contacts[i].height = height;
            if c.clearance > c.nominal {
                self.contacts[i].clearance = c.nominal.max(c.clearance.min(-height));
            }
        }
    }

    /// Moves the string on by one sample and returns its force on the bridge in newtons, away from the neck and along its surface.
    #[inline]
    pub fn tick(&mut self, push: &Push) -> [f32; 2] {
        let forced = push.force != [0.0; 2];
        if !self.awake {
            if !forced && abs_f32(push.bridge_speed[0]) + abs_f32(push.bridge_speed[1]) < 1e-7 {
                return [0.0; 2];
            }
            self.awake = true;
            self.clock = 0;
        }
        if forced {
            self.contacts_hold = (0.1 * self.sample_rate) as u32;
        }
        if self.clock % CONTROL == 0 {
            self.control(false);
            if self.level < 1e-13 && self.contacts_hold == 0 && self.clock > self.sample_rate as u32 / 4 {
                self.silence();
                return [0.0; 2];
            }
        }
        if self.contacts_on && self.clock % CHUNK as u32 == 0 {
            self.touch_neck();
        }
        self.clock = self.clock.wrapping_add(1);

        let middle = 0.5 * self.delay[0];
        if forced {
            let p = self.samples_from_bridge(push.distance_m);
            let (near, far) = ((middle - p + 0.5) as usize, (middle + p + 0.5) as usize);
            let a = self.pos.wrapping_sub(near) & Self::MASK;
            let b = self.pos.wrapping_sub(far) & Self::MASK;
            let v = push.force.map(|f| f * self.half_admittance);
            if self.contacts_on {
                // A height is the sum of the slots between the two of its contact, and the contacts have counted those of the whole chunk.
                let ahead = CHUNK - (self.clock as usize - 1) % CHUNK;
                for c in &mut self.contacts[..self.contact_count] {
                    let counted = |slot: usize| if slot + ahead > c.out as usize && slot + ahead <= c.back as usize { 1.0 } else { 0.0 };
                    c.height += self.dt * v[0] * (counted(near) - counted(far));
                }
            }
            Self::add(&mut self.y, &mut self.y_guard, a, v[0]);
            Self::add(&mut self.y, &mut self.y_guard, b, -v[0]);
            Self::add(&mut self.x, &mut self.x_guard, a, v[1]);
            Self::add(&mut self.x, &mut self.x_guard, b, -v[1]);
        }
        if self.awake {
            for t in &push.touch {
                if t.grip > 0.0 {
                    self.touch(t, middle);
                }
            }
        }
        let arrived = self.waves(middle);
        self.bridge_at = self.pos.wrapping_sub(middle as usize) & Self::MASK;
        self.bridge_part = middle - (middle as usize) as f32;
        let bridge = [arrived[0] / self.half_admittance, arrived[1] / self.half_admittance];
        let turned = self.pos.wrapping_sub(middle as usize + 1) & Self::MASK;
        Self::add(&mut self.y, &mut self.y_guard, turned, -push.bridge_speed[0]);
        Self::add(&mut self.x, &mut self.x_guard, turned, -push.bridge_speed[1]);

        // End of the loop
        if self.moving {
            for p in 0..2 {
                self.delay[p] += self.delay_step[p];
            }
            self.set_read();
        }
        let ry = self.pos.wrapping_sub(self.read[0]) & Self::MASK;
        let rx = self.pos.wrapping_sub(self.read[1]) & Self::MASK;
        let read = (Self::four(&self.y, &self.y_guard, ry) * F32x4::load(&self.lagrange[0]))
            .sums(Self::four(&self.x, &self.x_guard, rx) * F32x4::load(&self.lagrange[1]));

        // Lanes: both polarisations in the first half of the allpasses, both in the second half.
        let lp = read * F32x4::splat(1.0 - self.lowpass)
            + F32x4::load(&self.lp_state) * F32x4::splat(self.lowpass);
        let lp = lp.sanitize();
        let mut v = (lp * F32x4::splat(self.gain)).low_halves(F32x4::load(&self.ap_between));
        let a = F32x4::splat(self.allpass);
        for state in &mut self.ap_state {
            let out = F32x4::load(state).add_mul(a, v);
            *state = (v - a * out).sanitize().to_array();
            v = out;
        }
        self.lp_state = lp.to_array();
        self.ap_between = v.to_array();
        // A slow turn of the direction of the swing: a rotation, which keeps the energy.
        let [cos, sin] = self.turn;
        let [vy, vx] = v.high_halves(v).first_two();
        let (ny, nx) = (cos * vy + sin * vx, cos * vx - sin * vy);
        self.y[self.pos] = ny;
        self.x[self.pos] = nx;
        if self.pos < GUARD {
            self.y_guard[self.pos] = ny;
            self.x_guard[self.pos] = nx;
        }
        self.level += (0.5 * (ny * ny + nx * nx) * 2.0 - self.level) * self.level_rate;
        self.pos = (self.pos + 1) & Self::MASK;
        bridge
    }

    /// Moves the bridge in the sample that [`tick`](Self::tick) has just computed, for a body that is solved together with the strings.
    /// The bridge then feels the force that `tick` returned less [`impedance`](Self::impedance) times this speed. It acts with the same
    /// weights as the force was read with, so the string never gets more than the bridge gives. Leave [`Push::bridge_speed`] at 0.
    #[inline]
    pub fn move_bridge(&mut self, speed: [f32; 2]) {
        if !self.awake {
            if abs_f32(speed[0]) + abs_f32(speed[1]) < 1e-7 {
                return;
            }
            self.awake = true;
            self.clock = 0;
            self.bridge_at = self.pos.wrapping_sub((0.5 * self.delay[0]) as usize + 1) & Self::MASK;
        }
        let (i, j) = (self.bridge_at, self.bridge_at.wrapping_sub(1) & Self::MASK);
        let (near, far) = (1.0 - self.bridge_part, self.bridge_part);
        Self::add(&mut self.y, &mut self.y_guard, i, -near * speed[0]);
        Self::add(&mut self.y, &mut self.y_guard, j, -far * speed[0]);
        Self::add(&mut self.x, &mut self.x_guard, i, -near * speed[1]);
        Self::add(&mut self.x, &mut self.x_guard, j, -far * speed[1]);
    }

    /// One sample of the contact with `h` at a distance from the bridge. Call it before [`tick`](Self::tick), as long as they are close.
    /// It is solved like a fret that moves: what the hammer loses is what the string and the spring between them get. It hits past the
    /// last contact, as the contacts have already looked at the samples that pass them next.
    pub fn strike(&mut self, h: &mut Hammer, distance_m: f32) {
        if !self.awake {
            self.awake = true;
            self.clock = 0;
        }
        self.contacts_hold = (0.1 * self.sample_rate) as u32;
        let middle = 0.5 * self.delay[0];
        let p = self.samples_from_bridge(distance_m);
        let (mut near, mut far) = (middle - p + 0.5, middle + p + 0.5);
        if let Some(last) = self.contacts[..self.contact_count].last() {
            near = near.max((last.out as usize + CHUNK + 1) as f32).min(middle);
            far = far.min((last.back as usize - CHUNK - 1) as f32).max(middle + 1.0);
        }
        let a = self.pos.wrapping_sub(near as usize) & Self::MASK;
        let b = self.pos.wrapping_sub(far as usize) & Self::MASK;
        let give = 0.5 * self.dt / h.mass_kg;
        let apart = h.speed - (self.y[a] - self.y[b]);
        let force = Self::spring(h.depth_m, apart, self.dt, self.half_admittance + give, h.stiffness);
        h.depth_m -= self.dt * (apart + force * (self.half_admittance + give));
        h.speed += 2.0 * give * force;
        if force > 0.0 {
            let v = force * self.half_admittance;
            Self::add(&mut self.y, &mut self.y_guard, a, -v);
            Self::add(&mut self.y, &mut self.y_guard, b, v);
        }
    }

    fn touch(&mut self, t: &Touch, middle: f32) {
        let p = self.samples_from_bridge(t.distance_m);
        let near = (middle - p + 0.5) as usize;
        let a = self.pos.wrapping_sub(near) & Self::MASK;
        let b = self.pos.wrapping_sub((middle + p + 0.5) as usize) & Self::MASK;
        let vy = -t.grip * (self.y[a] - self.y[b]);
        let vx = -t.grip * (self.x[a] - self.x[b]);
        Self::add(&mut self.y, &mut self.y_guard, a, vy);
        Self::add(&mut self.y, &mut self.y_guard, b, -vy);
        Self::add(&mut self.x, &mut self.x_guard, a, vx);
        Self::add(&mut self.x, &mut self.x_guard, b, -vx);
        // The contacts looked at these slots already.
        if self.contacts_on && self.contact_count > 0 && near <= self.contacts[self.contact_count - 1].out as usize + CHUNK {
            self.heights_stale = true;
        }
    }

    /// Both waves `delay` samples after the nut.
    #[inline(always)]
    fn waves(&self, delay: f32) -> [f32; 2] {
        let whole = delay as usize;
        let part = delay - whole as f32;
        let i = self.pos.wrapping_sub(whole) & Self::MASK;
        let j = self.pos.wrapping_sub(whole + 1) & Self::MASK;
        [self.y[i] + (self.y[j] - self.y[i]) * part, self.x[i] + (self.x[j] - self.x[i]) * part]
    }

    /// Speed of the string in m/s at a distance from the bridge, for a pickup there. Call it after [`tick`](Self::tick).
    #[inline]
    pub fn speed_at(&self, distance_m: f32) -> [f32; 2] {
        if !self.awake {
            return [0.0; 2];
        }
        let p = self.samples_from_bridge(distance_m);
        // The slot of this sample is one behind the position now.
        let middle = 0.5 * self.delay[0] + 1.0;
        let (near, far) = (middle - p, middle + p);
        let (n, f) = (near as usize, far as usize);
        let at = |d: usize| self.pos.wrapping_sub(d) & Self::MASK;
        let (n0, n1, f0, f1) = (at(n), at(n + 1), at(f), at(f + 1));
        let first = F32x4::new([self.y[n0], self.x[n0], self.y[f0], self.x[f0]]);
        let second = F32x4::new([self.y[n1], self.x[n1], self.y[f1], self.x[f1]]);
        let (pn, pf) = (near - n as f32, far - f as f32);
        let v = first.add_mul(second - first, F32x4::new([pn, pn, pf, pf]));
        (v - v.high_halves(v)).first_two()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEN: usize = 8192;
    const NECK: Neck = Neck { surface: NeckSurface::Frets(24), nut_height_m: 0.0005, bridge_height_m: 0.0036, stiffness: 1.0e6, loss: 0.0 };

    fn spec(open_midi: f32) -> FrettedStringSpec {
        // Long strings for low notes; the tension stays near that of a real set.
        let length_m = if open_midi < 44.0 { 0.864 } else if open_midi < 65.0 { 0.648 } else { 0.35 };
        let c = 2.0 * length_m * midi_to_hz(open_midi);
        FrettedStringSpec {
            open_midi, length_m, mass_kg_per_m: (if length_m > 0.8 { 180.0 } else { 75.0 }) / (c * c), inharmonicity: 6.0e-5,
            decay: 0.9, decay_hf: 6.0e-7, stopped_decay: 0.4, stopped_decay_hf: 0.0, detune_cents: 0.0, turn_rate: 0.0, elasticity: 0.0, neck: NECK,
        }
    }

    fn string(s: FrettedStringSpec, sr: f32) -> Box<FrettedString<LEN>> {
        let mut b = Box::new(FrettedString::new(s));
        b.prepare(sr);
        b
    }

    /// Pulls for 6 ms and lets go.
    fn pull(s: &FrettedString<LEN>, n: usize, newton: f32) -> Push {
        let t = n as f32 / s.sample_rate;
        let f = if t < 0.006 { newton * t / 0.006 } else { 0.0 };
        Push { force: [f, 0.4 * f], distance_m: 0.16 * s.speaking_m, ..Push::default() }
    }

    /// A pluck over the frets, as on a ukulele: the contacts know where the string is, and it only gets quieter after it is let go.
    #[test]
    fn a_pluck_over_the_frets_keeps_the_heights() {
        for sr in [44_100.0f32, 48_000.0, 96_000.0] {
            for part in 0..12 {
                let mut s = string(spec(69.0), sr);
                let distance_m = (0.26 + 0.02 * part as f32) * 0.35;
                let mut loudest = [0.0f32; 10];
                for n in 0..(0.5 * sr) as usize {
                    let t = n as f32 / sr;
                    let f = if t < 0.004 { 2.5 * t / 0.004 } else { 0.0 };
                    s.tick(&Push { force: [f, 0.0], distance_m, ..Push::default() });
                    if s.contacts_on && s.clock % 1024 == 0 {
                        for c in &s.contacts[..s.contact_count] {
                            let waves = s.height(c.out, c.back);
                            assert!((waves - c.height).abs() < 3.0e-5, "{sr} {part} fret {}: {waves} {}", c.number, c.height);
                        }
                    }
                    let l = &mut loudest[(t / 0.05) as usize];
                    *l = l.max(s.level());
                }
                assert!(loudest.windows(2).skip(1).all(|w| w[1] < 1.05 * w[0]), "{sr} {part}: {loudest:?}");
            }
        }
    }

    /// Amplitude and phase of a frequency under a Hann window.
    fn tone(x: &[f32], f: f64, sr: f64) -> (f64, f64) {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, v) in x.iter().enumerate() {
            let win = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / x.len() as f64).cos();
            let (s, c) = (std::f64::consts::TAU * f * n as f64 / sr).sin_cos();
            re += win * *v as f64 * c;
            im -= win * *v as f64 * s;
        }
        ((re * re + im * im).sqrt() / x.len() as f64, im.atan2(re))
    }

    fn cents_off(open: f32, fret: f32, sr: f32) -> f64 {
        let mut s = string(spec(open), sr);
        s.note(open + fret, fret);
        let f = 440.0 * 2f64.powf((open + fret - 69.0) as f64 / 12.0);
        let window = ((12.0 / f).max(0.1) * sr as f64) as usize;
        let hop = (0.1 * sr as f64) as usize;
        let start = (0.05 * sr) as usize;
        let mut x = Vec::new();
        for n in 0..start + window + hop {
            let p = pull(&s, n, 0.1);
            x.push(s.tick(&p)[0]);
        }
        let (a, b) = (&x[start..start + window], &x[start + hop..]);
        let turns = (tone(b, f, sr as f64).1 - tone(a, f, sr as f64).1) / std::f64::consts::TAU - f * hop as f64 / sr as f64;
        let turns = turns - turns.round();
        1200.0 * (1.0 + turns / (f * hop as f64 / sr as f64)).log2()
    }

    fn check_tuning(sr: f32) {
        for open in [[43.0, 38.0, 33.0, 28.0].as_slice(), &[23.0], &[64.0, 59.0, 55.0, 50.0, 45.0, 40.0], &[76.0]].concat() {
            assert!(required_len(sr, open) <= LEN);
            for fret in [0.0, 1.0, 12.0, if open == 76.0 { 20.0 } else { 24.0 }] {
                let off = cents_off(open, fret, sr);
                assert!(off.abs() < 1.5, "{sr} Hz, open {open}, fret {fret}: {off:.2} cents");
            }
        }
    }
    #[test]
    fn in_tune_at_44k() { check_tuning(44_100.0); }
    #[test]
    fn in_tune_at_48k() { check_tuning(48_000.0); }
    #[test]
    fn in_tune_at_96k() { check_tuning(96_000.0); }
    #[test]
    fn in_tune_at_192k() { check_tuning(192_000.0); }

    #[test]
    fn stiffness_raises_the_high_partials() {
        let s = string(spec(40.0), 48_000.0);
        let (w0, a, l) = (TWO_PI * midi_to_hz(40.0) / 48_000.0, s.allpass, s.lowpass);
        let lag = |w: f32| s.delay[0] * w + w + 6.0 * allpass_lag(a, w, sin_f32(w), cos_f32(w)) + lowpass_lag(l, sin_f32(w), cos_f32(w));
        for m in [5.0f32, 10.0, 20.0, 27.0] {
            let w = w0 * m * ((1.0 + 6.0e-5 * m * m) / (1.0 + 6.0e-5f32)).sqrt();
            let cents = -1200.0 * (lag(w) / (TWO_PI * m)).log2();
            assert!(cents.abs() < 14.0, "partial {m}: {cents:.1} cents");
        }
    }

    #[test]
    fn contacts_never_add_energy() {
        let frets = NeckSurface::Frets(24);
        for (open, sr, loss, surface, thumb) in [
            (28.0, 48_000.0, 0.0, frets, false), (43.0, 44_100.0, 0.0, frets, false), (40.0, 96_000.0, 0.0, frets, false),
            (28.0, 48_000.0, 0.05, frets, false), (43.0, 44_100.0, 0.5, frets, false), (28.0, 48_000.0, 0.0, NeckSurface::Smooth(24), false),
            (28.0, 48_000.0, 0.0, frets, true), (43.0, 44_100.0, 0.0, frets, true), (23.0, 96_000.0, 0.0, NeckSurface::Smooth(24), true),
        ] {
            let mut sp = spec(open);
            (sp.neck.loss, sp.neck.surface) = (loss, surface);
            let mut s = string(sp, sr);
            let mut rest = Push::default();
            for n in 0..(0.006 * sr) as usize {
                rest = pull(&s, n, 60.0);
                s.tick(&rest);
            }
            // No loss and no filters, and a whole number of samples: the energy is the sum over the loop and the springs.
            (s.gain, s.lowpass, s.allpass, s.allpass_target, s.known[4]) = (1.0, 0.0, 0.0, 0.0, 0.0);
            s.delay = [floor_f32(s.delay[0]); 2];
            (s.delay_target, s.delay_step, s.moving) = (s.delay, [0.0; 2], false);
            s.set_read();
            s.place_contacts();
            rest.force = [0.0; 2];
            let mut hammer = Hammer { mass_kg: 0.02, stiffness: 1.5e5, speed: if thumb { -4.0 } else { 0.0 }, depth_m: -1.0e-3 };
            let energy = |s: &FrettedString<LEN>, h: &Hammer| {
                let mut e = 0.0f64;
                for p in 0..2 {
                    let ring = if p == 0 { &s.y } else { &s.x };
                    for k in 1..s.read[p] - 1 { e += (ring[s.pos.wrapping_sub(k) & (LEN - 1)] as f64).powi(2); }
                    for st in &s.ap_state { e += (st[p] as f64).powi(2) + (st[p + 2] as f64).powi(2); }
                    e += (s.ap_between[p] as f64).powi(2);
                }
                let springs: f64 = s.contacts[..s.contact_count].iter().map(|c| 0.5e6 * (-(c.height + c.clearance)).max(0.0).powi(2) as f64).sum();
                let thumb = 0.5 * h.mass_kg as f64 * (h.speed as f64).powi(2) + 0.5 * (h.stiffness * h.depth_m.max(0.0).powi(2)) as f64;
                e * s.dt as f64 * 0.5 / s.half_admittance as f64 + springs + thumb
            };
            let start = energy(&s, &hammer);
            let mut before = start;
            let mut touched = false;
            for _ in 0..200 {
                for _ in 0..(0.02 * sr) as usize {
                    s.contacts_hold = 1 << 20;
                    if thumb {
                        s.strike(&mut hammer, 0.25);
                    }
                    s.tick(&rest);
                    touched |= s.contacts[..s.contact_count].iter().any(|c| c.height < -c.clearance);
                }
                let e = energy(&s, &hammer);
                assert!(e <= before + start * 1e-5, "open {open} loss {loss}: {before} J grew to {e} J");
                before = e;
            }
            assert!(touched && start > 0.01);
            assert!(!thumb || hammer.speed > -4.0, "the thumb met the string");
        }
    }

    #[test]
    fn hard_playing_stays_finite_and_the_string_sleeps_afterwards() {
        for surface in [NeckSurface::Frets(24), NeckSurface::Smooth(24), NeckSurface::None] {
            let mut sp = spec(28.0);
            sp.neck = Neck { surface, loss: 0.05, ..NECK };
            (sp.elasticity, sp.detune_cents, sp.turn_rate) = (400.0, 1.5, 2.0);
            let mut s = string(sp, 48_000.0);
            let mut top = 0.0f32;
            for hit in 0..40 {
                let fret = (hit * 7 % 20) as f32;
                s.note(28.0 + fret, fret);
                for n in 0..4800 {
                    if n % 64 == 0 { s.set_pitch(28.0 + fret + 0.5 * sin_f32(n as f32 * 0.002)); }
                    let p = pull(&s, n, -300.0);
                    let f = s.tick(&p);
                    assert!(f[0].is_finite() && f[1].is_finite());
                    top = top.max(f[0].abs());
                }
            }
            assert!(top < 20_000.0, "{surface:?}: {top} N");
            s.set_mute(60.0, 1.0e-5);
            for _ in 0..48_000 { s.tick(&Push::default()); }
            assert!(!s.is_awake(), "{surface:?} level {}", s.level());
            assert_eq!(s.tick(&Push::default()), [0.0; 2]);
        }
    }

    #[test]
    fn the_height_over_a_fret_is_the_sum_of_the_waves() {
        let mut s = string(spec(28.0), 48_000.0);
        let mut largest = 0.0f32;
        for n in 0..6000 {
            if n % 16 == 0 { s.set_pitch(28.0 + 0.3 * sin_f32(n as f32 * 0.003)); }
            let p = pull(&s, n, 6.0);
            s.tick(&p);
            if s.clock % 4 == 0 && n > 1000 {
                for c in &s.contacts[..s.contact_count] {
                    let sum = s.height(c.out, c.back);
                    largest = largest.max(sum.abs());
                    assert!((c.height - sum).abs() < 1.0e-7, "{} m by speed, {sum} m by the waves", c.height);
                }
            }
        }
        assert!(largest > 1.0e-3);
    }

    #[test]
    fn a_pickup_does_not_hear_a_partial_with_a_node_there() {
        let mut s = string(spec(40.0), 48_000.0);
        let (mut third, mut fifth) = (Vec::new(), Vec::new());
        for n in 0..24_000 {
            let p = pull(&s, n, 0.1);
            s.tick(&p);
            if n >= 2400 {
                third.push(s.speed_at(0.864 / 3.0)[0]);
                fifth.push(s.speed_at(0.864 / 5.0)[0]);
            }
        }
        let f = |m: f64| m * 82.4069 * ((1.0 + 6.0e-5 * m * m) / (1.0 + 6.0e-5f64)).sqrt();
        let level = |x: &[f32], m: f64| 20.0 * tone(x, f(m), 48_000.0).0.log10();
        assert!(level(&third, 3.0) < level(&fifth, 3.0) - 25.0);
        assert!(level(&fifth, 5.0) < level(&third, 5.0) - 25.0);
        assert!((level(&third, 1.0) - level(&fifth, 1.0) - 20.0 * (60f64.to_radians().sin() / 36f64.to_radians().sin()).log10()).abs() < 0.5);
    }

    /// Moving the finger along a string that swings widely over low frets must not make it louder.
    #[test]
    fn stopping_elsewhere_gives_no_energy() {
        for (from, to) in [(3.0, 5.0), (5.0, 3.0), (1.0, 9.0), (12.0, 2.0)] {
            for open in [40.0, 64.0] {
                let mut sp = spec(open);
                sp.neck = Neck { nut_height_m: 0.0003, bridge_height_m: 0.0022, loss: 0.05, ..NECK };
                let mut s = string(sp, 48_000.0);
                s.note(open + from, from);
                let mut loudest = [0.0f32; 2];
                for n in 0..24_000 {
                    if n == 7200 {
                        s.note(open + to, to);
                    }
                    s.tick(&pull(&s, n, 2.5));
                    if n > 6000 {
                        let part = (n > 7200) as usize;
                        loudest[part] = loudest[part].max(s.level());
                    }
                }
                assert!(loudest[1] < 1.5 * loudest[0], "{open} {from} {to}: {loudest:?}");
            }
        }
    }

    /// A finger on the middle leaves the partials that have a node there.
    #[test]
    fn a_touched_node_leaves_the_harmonic() {
        let sr = 48_000.0;
        let play = |grip: f32| {
            let mut s = string(spec(45.0), sr);
            let touch = Touch { distance_m: 0.5 * s.speaking_m, grip };
            let out: Vec<f32> = (0..48_000)
                .map(|n| {
                    let mut p = pull(&s, n, 1.0);
                    p.touch[0] = if n < 6000 { touch } else { Touch::default() };
                    s.tick(&p)[0]
                })
                .collect();
            [110.0, 220.0, 330.0, 440.0].map(|f| tone(&out[12_000..], f, sr as f64).0)
        };
        let (free, held) = (play(0.0), play(0.4));
        assert!(held[0] < 0.01 * free[0] && held[2] < 0.01 * free[2], "{held:?} {free:?}");
        assert!(held[1] > 0.7 * free[1] && held[3] > 0.7 * free[3], "{held:?} {free:?}");
    }

    #[test]
    fn a_strong_note_starts_sharp() {
        let mut sp = spec(40.0);
        sp.elasticity = 400.0;
        sp.neck.surface = NeckSurface::None;
        let mut s = string(sp, 48_000.0);
        let mut early = 0.0;
        for n in 0..96_000 {
            let p = pull(&s, n, 8.0);
            s.tick(&p);
            if n == 4800 { early = s.delay_target[0]; }
        }
        let cents = 1200.0 * (s.delay_target[0] / early).log2();
        assert!(cents > 2.0 && cents < 80.0, "{cents} cents");
    }
}
