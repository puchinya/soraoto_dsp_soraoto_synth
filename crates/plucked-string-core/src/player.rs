//! Two hands on a [`FrettedString`]: turns notes and articulations into forces, fingers that touch the string, and changes of its
//! length and tension. The instruments share it; the values that depend on the instrument are in [`Hands`].

use crate::event::PlayEvent;
use crate::fretted_string::{FrettedString, FrettedStringSpec, Hammer, NeckSurface, Push, Touch};
use crate::math::{abs_f32, clamp, cos_f32, exp2_f32, floor_f32, midi_to_hz, sin_f32, sqrt_f32, Rng, PI, TWO_PI};
use crate::string_wg::{Articulation, PickDirection};

/// The state of the hands is looked at this often.
const CONTROL: u32 = 16;

/// How the instrument is played now. The same for all strings.
#[derive(Copy, Clone, Debug)]
pub struct Hands {
    /// Force of the hardest pluck in newtons.
    pub force_n: f32,
    /// Where the string is plucked, from the bridge.
    pub pluck_m: f32,
    /// The pull before the string is let go lasts a part of the period, but not longer than this.
    pub longest_pull_s: f32,
    /// Where the thumb slaps and a finger pops, from the bridge.
    pub slap_m: f32,
    /// On an upright bass a slap pulls the string off and lets it snap back on the board, and a brush is the palm that beats the strings
    /// down on it.
    pub slap_pulls: bool,
    /// Speed of the hardest slap in m/s and force of the hardest pop in newtons.
    pub slap_speed: f32,
    pub pop_n: f32,
    /// 0 is a soft pick, 1 a hard one.
    pub pick_hardness: f32,
    pub pick_noise: f32,
    /// 0 plays with the pick, 1 with the fingers.
    pub finger_mix: f32,
    /// How long the string rolls off a finger: 1 for the soft tip, less for one that plays with the edge of the nail.
    pub fingertip: f32,
    /// How firmly a palm-muted note is held, and what the controller adds to every note.
    pub palm_mute: f32,
    pub palm_mute_always: f32,
    pub let_ring: f32,
    pub vibrato_hz: f32,
    pub vibrato_cents: f32,
    pub tuning_drift_cents: f32,
    pub squeak: f32,
    /// How firmly strings that are not played are held: 0 lets them ring along.
    pub idle_mute: f32,
}

#[derive(Copy, Clone, Debug)]
pub struct Note {
    pub event_id: u64,
    /// The sounding pitch if the string is stopped at `fret`, or the pitch of the harmonic if `harmonic_node` is 0.
    pub pitch: f32,
    /// Stop above the nut in semitones, with the capo.
    pub stop: f32,
    pub velocity: f32,
    pub articulation: Articulation,
    pub direction: PickDirection,
    pub harmonic_node: i32,
}

impl Note {
    /// The pitch that a string must have so that a harmonic at `harmonic_node` gives `pitch`.
    pub fn string_pitch(pitch: f32, articulation: Articulation, harmonic_node: i32) -> f32 {
        if articulation == Articulation::Harmonic && harmonic_node == 0 { pitch - 12.0 } else { pitch }
    }
}

/// A force on the string over time.
#[derive(Copy, Clone, Debug, Default)]
struct Stroke {
    force: [f32; 2],
    distance_m: f32,
    /// Samples of the pull and of the release.
    pull: f32,
    release: f32,
    noise: f32,
    grip: f32,
    at: f32,
    on: bool,
}

#[derive(Clone)]
pub struct StringPlayer<const LEN: usize> {
    pub string: FrettedString<LEN>,
    length_m: f32,
    /// No frets: the finger glides, and its vibrato goes both ways.
    smooth: bool,
    /// 1 for a rough winding, 0 for a plain or flat one.
    roughness: f32,
    sample_rate: f32,
    clock: u32,
    event_id: u64,
    held: bool,
    let_ring: bool,
    articulation: Articulation,
    base_pitch: f32,
    drift: f32,
    stop: f32,
    // Slide
    slide_to: f32,
    slide_step: u32,
    slide_left: u32,
    slide_offset: f32,
    /// How far one step goes, in semitones: from fret to fret, or a small part of it on a smooth board.
    slide_grain: f32,
    squeak: f32,
    noise_state: f32,
    stroke: Stroke,
    /// The thumb of a slap, and how long it stays near the string.
    thumb: Hammer,
    thumb_m: f32,
    thumb_left: u32,
    node: Touch,
    node_left: u32,
    palm: f32,
    touching: Touch,
    release_decay: f32,
    age: u32,
    staccato_at: u32,
    bend: f32,
    bend_target: f32,
    vibrato: f32,
    vibrato_target: f32,
    vibrato_phase: f32,
    pressure: f32,
}

impl<const LEN: usize> StringPlayer<LEN> {
    pub const fn new(spec: FrettedStringSpec, roughness: f32) -> Self {
        Self {
            string: FrettedString::new(spec),
            length_m: spec.length_m,
            smooth: matches!(spec.neck.surface, NeckSurface::Smooth(_)),
            roughness,
            sample_rate: 48_000.0,
            clock: 0,
            event_id: 0,
            held: false,
            let_ring: false,
            articulation: Articulation::Normal,
            base_pitch: spec.open_midi,
            drift: 0.0,
            stop: 0.0,
            slide_to: 0.0,
            slide_step: 1,
            slide_left: 0,
            slide_offset: 0.0,
            slide_grain: 1.0,
            squeak: 0.0,
            noise_state: 0.0,
            stroke: Stroke { force: [0.0; 2], distance_m: 0.0, pull: 1.0, release: 1.0, noise: 0.0, grip: 0.0, at: 0.0, on: false },
            thumb: Hammer { mass_kg: 1.0, stiffness: 0.0, speed: 0.0, depth_m: 0.0 },
            thumb_m: 0.0,
            thumb_left: 0,
            node: Touch { distance_m: 0.0, grip: 0.0 },
            node_left: 0,
            palm: 0.0,
            touching: Touch { distance_m: 0.0, grip: 0.0 },
            release_decay: 0.0,
            age: 0,
            staccato_at: u32::MAX,
            bend: 0.0,
            bend_target: 0.0,
            vibrato: 0.0,
            vibrato_target: 0.0,
            vibrato_phase: 0.0,
            pressure: 0.0,
        }
    }

    /// Makes a player at `at`, where nothing has to be yet, without a copy of it on the stack. Call [`prepare`](Self::prepare) afterwards.
    ///
    /// # Safety
    /// `at` must be valid for writes and aligned.
    pub unsafe fn init_at(at: *mut Self, spec: FrettedStringSpec, roughness: f32) {
        // What is not written below starts at zero, as in `new`. The first value of each enum in here is 0.
        at.write_bytes(0, 1);
        FrettedString::init_at(&raw mut (*at).string, spec);
        (&raw mut (*at).length_m).write(spec.length_m);
        (&raw mut (*at).smooth).write(matches!(spec.neck.surface, NeckSurface::Smooth(_)));
        (&raw mut (*at).roughness).write(roughness);
        (&raw mut (*at).sample_rate).write(48_000.0);
        (&raw mut (*at).articulation).write(Articulation::Normal);
        (&raw mut (*at).base_pitch).write(spec.open_midi);
        (&raw mut (*at).slide_step).write(1);
        (&raw mut (*at).slide_grain).write(1.0);
        (&raw mut (*at).stroke.pull).write(1.0);
        (&raw mut (*at).stroke.release).write(1.0);
        (&raw mut (*at).thumb.mass_kg).write(1.0);
        (&raw mut (*at).staccato_at).write(u32::MAX);
    }

    /// Puts another string on. Call [`prepare`](Self::prepare) afterwards.
    pub fn refit(&mut self, spec: FrettedStringSpec, roughness: f32) {
        self.string.refit(spec);
        self.length_m = spec.length_m;
        self.smooth = matches!(spec.neck.surface, NeckSurface::Smooth(_));
        self.roughness = roughness;
        (self.stop, self.slide_offset) = (0.0, 0.0);
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.string.prepare(sample_rate);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.string.reset();
        self.clock = 0;
        self.event_id = 0;
        self.held = false;
        self.let_ring = false;
        self.stroke.on = false;
        self.thumb_left = 0;
        self.node_left = 0;
        self.slide_left = 0;
        self.squeak = 0.0;
        self.palm = 0.0;
        self.touching = Touch::default();
        (self.stop, self.slide_offset, self.noise_state, self.vibrato_phase, self.age) = (0.0, 0.0, 0.0, 0.0, 0);
        // Another string can wake this one before it has a note of its own.
        (self.base_pitch, self.drift) = (self.string.spec().open_midi, 0.0);
        self.release_decay = 0.0;
        self.staccato_at = u32::MAX;
        (self.bend, self.bend_target, self.vibrato, self.vibrato_target, self.pressure) = (0.0, 0.0, 0.0, 0.0, 0.0);
    }

    pub fn event_id(&self) -> u64 {
        self.event_id
    }

    /// Where the finger stands, in semitones above the nut.
    pub fn stop_now(&self) -> f32 {
        self.stop + self.slide_offset
    }

    /// A note is on it that has not faded away: another note should take another string if it can.
    pub fn is_busy(&self) -> bool {
        self.stroke.on || self.thumb_left > 0 || (self.string.is_awake() && (self.held || self.let_ring) && self.string.level() > 1e-7)
    }

    fn samples(&self, sec: f32) -> f32 {
        sec * self.sample_rate
    }

    pub fn start(&mut self, n: &Note, h: &Hands, rng: &mut Rng) {
        let vel = clamp(n.velocity, 0.02, 1.0);
        if n.articulation == Articulation::Mute {
            self.stop_hard();
            return;
        }
        let sounding = self.string.is_awake() && self.string.level() > 1e-6;
        let legato = sounding && matches!(n.articulation, Articulation::Hammer | Articulation::Pull | Articulation::Slide | Articulation::Gliss);
        self.event_id = n.event_id;
        self.articulation = n.articulation;
        self.held = true;
        self.let_ring = matches!(n.articulation, Articulation::LetRing | Articulation::Harmonic);
        self.release_decay = 0.0;
        self.age = 0;
        self.staccato_at = if n.articulation == Articulation::Staccato { self.samples(0.11) as u32 } else { u32::MAX };
        self.vibrato_target = if n.articulation == Articulation::Vibrato { 0.75 } else { 0.0 };
        self.pressure = 0.0;
        self.bend_target = 0.0;
        self.node_left = 0;
        self.slide_left = 0;
        self.slide_offset = 0.0;
        self.thumb_left = 0;
        self.clock = 0;

        let from = self.stop;
        self.base_pitch = Note::string_pitch(n.pitch, n.articulation, n.harmonic_node);
        self.stop = n.stop;
        let old_length = self.length_m * exp2_f32(-from / 12.0);
        let length = self.length_m * exp2_f32(-self.stop / 12.0);
        if !legato {
            self.bend = 0.0;
            self.drift = 0.01 * rng.next_bipolar() * clamp(h.tuning_drift_cents, 0.0, 15.0);
        }

        // Harder playing is stronger and opens the tone, as the pick slips off faster.
        let accent = if n.articulation == Articulation::Accent { 1.25 } else { 1.0 };
        let force = h.force_n * accent * (0.04 + 0.96 * vel * sqrt_f32(vel));
        if legato {
            match n.articulation {
                Articulation::Slide | Articulation::Gliss if abs_f32(self.stop - from) >= 1.0 => {
                    let way = abs_f32(self.stop - from);
                    let short = if self.smooth { 0.090 } else { 0.055 };
                    let sec = if n.articulation == Articulation::Slide { short } else { 0.012 * floor_f32(way) + 0.05 };
                    let steps = if self.smooth { clamp(8.0 * way, 1.0, self.samples(sec) / (2 * CONTROL) as f32) as u32 } else { way as u32 };
                    self.slide_grain = if self.smooth { way / steps as f32 } else { 1.0 };
                    self.slide_to = self.stop;
                    self.slide_left = steps;
                    self.slide_step = ((self.samples(sec) / steps as f32) as u32).max(1);
                    self.slide_offset = from - self.stop;
                    self.squeak = h.squeak * self.roughness * vel * 0.05;
                }
                Articulation::Hammer => {
                    // The finger beats the string down to the fret.
                    self.tune();
                    self.stroke = Stroke {
                        force: [-0.13 * force, 0.02 * force],
                        distance_m: 0.93 * length,
                        pull: self.samples(0.0008),
                        release: self.samples(0.0008),
                        on: true,
                        ..Stroke::default()
                    };
                }
                Articulation::Pull => {
                    // The finger pulls the string aside where it was stopped.
                    self.tune();
                    self.stroke = Stroke {
                        force: [0.11 * force, 0.26 * force],
                        distance_m: old_length.min(0.95 * length),
                        pull: self.samples(0.0025),
                        release: self.samples(0.0007),
                        on: true,
                        ..Stroke::default()
                    };
                }
                _ => self.tune(),
            }
            return;
        }
        self.tune();
        let (palm, pulled) = (h.slap_pulls && n.articulation == Articulation::Brush, h.slap_pulls && n.articulation == Articulation::Slap);
        if palm || (n.articulation == Articulation::Slap && !pulled) {
            // The side of the thumb with the weight of the hand behind it.
            self.stroke.on = false;
            self.thumb = Hammer { mass_kg: 0.016, stiffness: 1.6e5, speed: -h.slap_speed * (0.10 + 0.90 * vel), depth_m: 0.0 };
            self.thumb_m = h.slap_m.min(0.47 * length);
            self.thumb_left = self.samples(0.030) as u32;
            if palm {
                // It stays there.
                self.node = Touch { distance_m: self.thumb_m, grip: 0.4 };
                self.node_left = u32::MAX;
            }
            return;
        }
        if n.articulation == Articulation::Pop || pulled {
            let force = h.pop_n * (0.08 + 0.92 * vel);
            self.stroke = Stroke {
                force: [force, 0.25 * force],
                distance_m: (0.85 * h.slap_m).min(0.47 * length),
                pull: self.samples(h.longest_pull_s.min(0.005)),
                release: self.samples(0.0004).max(1.5),
                grip: if sounding { 0.5 } else { 0.0 },
                on: true,
                ..Stroke::default()
            };
            return;
        }
        let finger = match n.direction {
            PickDirection::Finger | PickDirection::Thumb => h.finger_mix.max(1.0),
            _ => h.finger_mix,
        };
        let finger = clamp(finger, 0.0, 1.0);
        let up = n.direction == PickDirection::Up;
        let dead = matches!(n.articulation, Articulation::DeadNote | Articulation::Brush);
        // A pick sweeps along the strings, a finger also lifts them.
        let (fy, fx) = (0.50 + 0.12 * finger, if up { -0.86 } else { 0.86 });
        let edge = (0.00042 - 0.00030 * clamp(h.pick_hardness, 0.0, 1.0)) * (1.5 - 0.6 * vel);
        let release = edge + ((0.0011 - 0.0005 * vel) * h.fingertip - edge) * finger;
        let period = 1.0 / midi_to_hz(self.base_pitch);
        let place = h.pluck_m * (1.0 + 0.03 * rng.next_bipolar()) * if n.direction == PickDirection::Thumb { 1.25 } else { 1.0 };
        self.stroke = Stroke {
            force: [fy * force, fx * force],
            distance_m: place.min(0.47 * length),
            pull: self.samples(clamp(0.35 * period, 0.0012, h.longest_pull_s)),
            release: self.samples(release).max(1.5),
            noise: h.pick_noise * (0.02 + 0.05 * self.roughness) * (1.0 - finger),
            grip: if sounding { 0.5 } else { 0.0 },
            at: 0.0,
            on: true,
        };
        if n.articulation == Articulation::Harmonic {
            // Nodes from the bridge, as parts of the length.
            let part = match n.harmonic_node {
                3 => 5.0 / 6.0,
                4 => 0.8,
                5 => 0.75,
                7 => 2.0 / 3.0,
                9 => 0.6,
                16 => 0.4,
                19 => 1.0 / 3.0,
                24 => 0.25,
                _ => 0.5,
            };
            self.node = Touch { distance_m: part * length, grip: 0.35 };
            self.node_left = self.samples((9.0 * period).max(0.05)) as u32;
        } else if dead {
            // The fretting hand lies on the string.
            self.node = Touch { distance_m: 0.72 * length, grip: 0.5 };
            self.node_left = u32::MAX;
        }
    }

    /// Plucks the note that sounds once more, as in a tremolo: what the fretting hand does goes on.
    pub fn pluck_again(&mut self, n: &Note, h: &Hands, rng: &mut Rng) {
        let hand = (self.drift, self.bend, self.bend_target, self.vibrato, self.vibrato_target, self.pressure);
        self.start(n, h, rng);
        (self.drift, self.bend, self.bend_target, self.vibrato, self.vibrato_target, self.pressure) = hand;
        self.tune();
    }

    /// Tells the string its new length.
    fn tune(&mut self) {
        self.string.note(self.base_pitch + self.slide_offset + self.drift + self.bend, self.stop + self.slide_offset);
    }

    pub fn release(&mut self, velocity: f32, h: &Hands) {
        self.held = false;
        if !self.let_ring && h.let_ring < 0.5 {
            // The finger lifts and stays on the string for a moment.
            self.release_decay = 28.0 + 45.0 * clamp(velocity, 0.0, 1.0);
        }
    }

    /// The hand comes down on the string.
    pub fn stop_hard(&mut self) {
        self.held = false;
        self.let_ring = false;
        self.stroke.on = false;
        self.thumb_left = 0;
        self.node_left = 0;
        self.release_decay = 220.0;
    }

    /// Takes the events that belong to a sounding note.
    pub fn express(&mut self, e: &PlayEvent) {
        match *e {
            PlayEvent::PitchBend { semitones, .. } => self.bend_target = clamp(semitones, -24.0, 24.0),
            PlayEvent::Vibrato { depth_norm, .. } => self.vibrato_target = clamp(depth_norm, 0.0, 1.0),
            PlayEvent::Pressure { value, .. } => self.pressure = clamp(value, 0.0, 1.0),
            _ => {}
        }
    }

    fn control(&mut self, h: &Hands) {
        self.age = self.age.saturating_add(CONTROL);
        if self.age >= self.staccato_at && self.held {
            self.held = false;
            self.release_decay = 60.0;
        }
        if self.slide_left > 0 && self.age >= self.slide_step {
            self.age = 0;
            self.slide_left -= 1;
            let toward = if self.slide_offset > 0.0 { self.slide_grain } else { -self.slide_grain };
            self.slide_offset = if self.slide_left == 0 { 0.0 } else { self.slide_offset - toward };
            if self.slide_left == 0 {
                self.squeak = 0.0;
                self.stop = self.slide_to;
            }
            self.tune();
        }
        // Bend and vibrato are in the tension.
        let rate = CONTROL as f32 / self.sample_rate;
        self.bend += (self.bend_target - self.bend) * (rate / 0.006).min(1.0);
        self.vibrato += (self.vibrato_target.max(self.pressure * 0.5) - self.vibrato) * (rate / 0.080).min(1.0);
        let mut vibrato = 0.0;
        if self.vibrato > 1e-3 {
            self.vibrato_phase += h.vibrato_hz * rate;
            if self.vibrato_phase >= 1.0 {
                self.vibrato_phase -= 1.0;
            }
            let turn = TWO_PI * self.vibrato_phase;
            // Behind a fret a finger can only pull the string sharp. On a smooth board it rolls to both sides.
            vibrato = 0.01 * h.vibrato_cents * self.vibrato * if self.smooth { sin_f32(turn) } else { 1.0 - cos_f32(turn) };
        }
        self.string.set_pitch(self.base_pitch + self.slide_offset + self.drift + self.bend + vibrato);

        // The palm lies near the bridge: it takes the high partials first.
        let palm = if self.articulation == Articulation::PalmMute { h.palm_mute } else { 0.0 }.max(h.palm_mute_always);
        self.palm += (palm - self.palm) * 0.3;
        let (mut decay, mut decay_hf) = (self.release_decay + 16.0 * self.palm, 1.6e-6 * self.palm);
        if self.release_decay > 0.0 {
            decay_hf += 1.0e-5;
        }
        if self.stroke.on && self.stroke.grip > 0.0 {
            decay += 60.0;
        }
        if matches!(self.articulation, Articulation::DeadNote | Articulation::Brush) {
            decay += 35.0;
            decay_hf += 6.0e-6;
        }
        if !self.held && !self.let_ring && h.let_ring < 0.5 {
            decay += 14.0 * h.idle_mute;
        }
        self.string.set_mute(decay, decay_hf);
        if self.node_left > 0 {
            self.node_left = if self.node_left == u32::MAX { u32::MAX } else { self.node_left.saturating_sub(CONTROL) };
            self.touching = self.node;
        } else {
            self.touching = Touch { distance_m: 0.030, grip: 0.12 * self.palm };
        }
    }

    /// Moves the string on by one sample. Returns its force on the bridge.
    #[inline]
    pub fn tick(&mut self, bridge_speed: [f32; 2], h: &Hands, rng: &mut Rng) -> [f32; 2] {
        if self.clock % CONTROL == 0 && (self.string.is_awake() || self.stroke.on || self.thumb_left > 0) {
            self.control(h);
        }
        self.clock = self.clock.wrapping_add(1);
        let mut push = Push { bridge_speed, ..Push::default() };
        push.touch[1] = self.touching;
        if self.thumb_left > 0 {
            self.thumb_left -= 1;
            self.string.strike(&mut self.thumb, self.thumb_m);
        }
        if self.stroke.on {
            self.pluck(&mut push, rng);
        } else if self.squeak > 0.0 {
            // The fingertip rubs over the winding.
            let n = rng.next_bipolar();
            self.noise_state += (n - self.noise_state) * 0.45;
            push.force = [self.squeak * (n - self.noise_state), self.squeak * n];
            push.distance_m = 0.9 * self.length_m * exp2_f32(-(self.stop + self.slide_offset) / 12.0);
        }
        self.string.tick(&push)
    }

    fn pluck(&mut self, push: &mut Push, rng: &mut Rng) {
        let s = &mut self.stroke;
        s.at += 1.0;
        let shape = if s.at < s.pull {
            push.touch[0] = Touch { distance_m: s.distance_m, grip: s.grip * (1.0 - s.at / s.pull) };
            sin_f32(0.5 * PI * s.at / s.pull)
        } else {
            let t = (s.at - s.pull) / s.release;
            if t >= 1.0 {
                s.on = false;
                return;
            }
            0.5 + 0.5 * cos_f32(PI * t)
        };
        let rough = if s.noise > 0.0 { 1.0 + s.noise * rng.next_bipolar() } else { 1.0 };
        push.force = [s.force[0] * shape * rough, s.force[1] * shape * rough];
        push.distance_m = s.distance_m;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fretted_string::{Neck, NeckSurface};

    const SR: f32 = 48_000.0;
    const HANDS: Hands = Hands {
        force_n: 1.6, pluck_m: 0.09, longest_pull_s: 0.005, slap_m: 0.18, slap_pulls: false, slap_speed: 3.0, pop_n: 5.0, pick_hardness: 0.6, pick_noise: 0.0, finger_mix: 0.0, fingertip: 1.0, palm_mute: 0.7, palm_mute_always: 0.0,
        let_ring: 0.0, vibrato_hz: 5.0, vibrato_cents: 20.0, tuning_drift_cents: 0.0, squeak: 0.3, idle_mute: 1.0,
    };

    fn player() -> Box<StringPlayer<2048>> {
        let c = 2.0 * 0.648 * midi_to_hz(45.0);
        let mut p = Box::new(StringPlayer::new(FrettedStringSpec {
            open_midi: 45.0, length_m: 0.648, mass_kg_per_m: 72.0 / (c * c), inharmonicity: 8.0e-5, decay: 0.7, decay_hf: 4.0e-7,
            stopped_decay: 0.3, stopped_decay_hf: 0.0, detune_cents: 0.5, turn_rate: 1.0, elasticity: 0.0,
            neck: Neck { surface: NeckSurface::Frets(22), nut_height_m: 0.0005, bridge_height_m: 0.0034, stiffness: 1.0e6, loss: 0.05 },
        }, 1.0));
        p.prepare(SR);
        p
    }

    /// Another string wakes it through the bridge. It has to ring at its own open pitch, also after a capo or another string was put on.
    #[test]
    fn a_new_string_has_its_own_pitch_before_its_first_note() {
        let mut p = player();
        p.refit(FrettedStringSpec { open_midi: 50.0, ..*p.string.spec() }, 1.0);
        p.prepare(SR);
        assert_eq!((p.base_pitch, p.drift), (50.0, 0.0));
        p.start(&note(57.0, 7.0, Articulation::Normal), &HANDS, &mut Rng::new(3));
        p.reset();
        assert_eq!((p.base_pitch, p.drift), (50.0, 0.0));
    }

    fn note(pitch: f32, stop: f32, articulation: Articulation) -> Note {
        Note { event_id: 1, pitch, stop, velocity: 0.7, articulation, direction: PickDirection::Down, harmonic_node: 0 }
    }

    fn run(p: &mut StringPlayer<2048>, h: &Hands, sec: f32) -> Vec<f32> {
        let mut rng = Rng::new(1);
        (0..(sec * SR) as usize).map(|_| p.tick([0.0; 2], h, &mut rng)[0]).collect()
    }

    fn tone(x: &[f32], f: f32) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, v) in x.iter().enumerate() {
            let win = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / x.len() as f64).cos();
            let w = std::f64::consts::TAU * f as f64 * n as f64 / SR as f64;
            re += win * *v as f64 * w.cos();
            im += win * *v as f64 * w.sin();
        }
        (re * re + im * im).sqrt() / x.len() as f64
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn every_articulation_changes_the_sound() {
        let all: Vec<Vec<f32>> = [
            Articulation::Normal, Articulation::Hammer, Articulation::Pull, Articulation::Slide, Articulation::Gliss,
            Articulation::Vibrato, Articulation::PalmMute, Articulation::Harmonic, Articulation::DeadNote, Articulation::Staccato,
            Articulation::Accent, Articulation::Mute, Articulation::Slap, Articulation::Pop,
        ]
        .into_iter()
        .map(|a| {
            let mut p = player();
            let mut rng = Rng::new(3);
            p.start(&note(47.0, 2.0, Articulation::Normal), &HANDS, &mut rng);
            run(&mut p, &HANDS, 0.3);
            p.start(&note(50.0, 5.0, a), &HANDS, &mut rng);
            run(&mut p, &HANDS, 0.6)
        })
        .collect();
        for i in 0..all.len() {
            assert!(all[i].iter().all(|v| v.is_finite()));
            for j in 0..i {
                let d: Vec<f32> = all[i].iter().zip(&all[j]).map(|(a, b)| a - b).collect();
                assert!(rms(&d) > 0.02 * rms(&all[i]).max(rms(&all[j])), "{i} and {j}");
            }
        }
    }

    #[test]
    fn legato_and_slides_arrive_at_the_new_pitch() {
        for a in [Articulation::Hammer, Articulation::Pull, Articulation::Slide, Articulation::Gliss] {
            let mut p = player();
            let mut rng = Rng::new(3);
            let (from, to) = if a == Articulation::Pull { (7.0, 4.0) } else { (4.0, 7.0) };
            p.start(&note(45.0 + from, from, Articulation::Normal), &HANDS, &mut rng);
            run(&mut p, &HANDS, 0.3);
            p.start(&note(45.0 + to, to, a), &HANDS, &mut rng);
            let out = run(&mut p, &HANDS, 0.8);
            let end = &out[(0.3 * SR) as usize..];
            let (new, old) = (tone(end, midi_to_hz(45.0 + to)), tone(end, midi_to_hz(45.0 + from)));
            assert!(new > 20.0 * old, "{a:?}: {new} {old}");
        }
    }

    #[test]
    fn a_harmonic_sounds_at_the_pitch_that_was_asked() {
        let mut p = player();
        p.start(&note(57.0, 0.0, Articulation::Harmonic), &HANDS, &mut Rng::new(3));
        let out = run(&mut p, &HANDS, 1.0);
        let end = &out[(0.3 * SR) as usize..];
        assert!(tone(end, 220.0) > 30.0 * tone(end, 110.0));
    }

    /// Another string at another rate sounds the same whether it is new or put on in place of one that was played.
    #[test]
    fn a_string_put_on_is_like_a_new_one() {
        let mut used = player();
        used.start(&note(50.0, 5.0, Articulation::Slide), &HANDS, &mut Rng::new(3));
        run(&mut used, &HANDS, 0.3);
        let c = 2.0 * 0.62 * midi_to_hz(45.0);
        let spec = FrettedStringSpec {
            open_midi: 45.0, length_m: 0.62, mass_kg_per_m: 60.0 / (c * c), inharmonicity: 2.0e-4, decay: 1.7, decay_hf: 9.0e-7,
            stopped_decay: 0.3, stopped_decay_hf: 1.0e-7, detune_cents: 0.7, turn_rate: 2.0, elasticity: 100.0,
            neck: Neck { surface: NeckSurface::Smooth(24), nut_height_m: 0.0004, bridge_height_m: 0.003, stiffness: 5.0e5, loss: 0.05 },
        };
        let mut new = Box::new(StringPlayer::<2048>::new(spec, 0.5));
        used.refit(spec, 0.5);
        let [a, b] = [&mut used, &mut new].map(|p| {
            p.prepare(44_100.0);
            p.start(&note(50.0, 5.0, Articulation::Normal), &HANDS, &mut Rng::new(3));
            run(p, &HANDS, 0.3)
        });
        assert!(rms(&a) > 0.0 && a == b);
    }

    #[test]
    fn a_released_string_falls_asleep() {
        for a in [Articulation::Normal, Articulation::PalmMute, Articulation::DeadNote] {
            let mut p = player();
            p.start(&note(50.0, 5.0, a), &HANDS, &mut Rng::new(3));
            run(&mut p, &HANDS, 0.4);
            assert!(p.is_busy() || a != Articulation::Normal);
            p.release(0.5, &HANDS);
            run(&mut p, &HANDS, 2.0);
            assert!(!p.string.is_awake(), "{a:?} {}", p.string.level());
        }
    }
}
