//! Mandolins: four pairs of steel strings that are solved together with a stiff top, the air in the box, and the sound around it.
//! The output is dry stereo as from two microphones near the instrument; the room and effects belong to what follows.
#![cfg_attr(not(test), no_std)]

pub mod profile;

use core::mem::MaybeUninit;
use plucked_string_core::allocator::StringAllocator;
use plucked_string_core::course::{Course, Stroke};
use plucked_string_core::dynamics::{soft_ceil, Shelf};
use plucked_string_core::event::PlayEvent;
use plucked_string_core::instrument::{Fretboard, Instrument};
use plucked_string_core::math::{clamp, exp2_f32, exp_f32, floor_f32, midi_to_hz, Rng, TWO_PI};
use plucked_string_core::player::{Hands, Note};
use plucked_string_core::sound_box::{SoundBoard, SoundBox};
use plucked_string_core::string_wg::{Articulation, PickDirection};
use profile::{sound_box, string_spec, Model, Setup, StringSet, COURSE_COUNT, FRETS, STANDARD_TUNING};

/// Slots of a string: down to 94 Hz at 192 kHz, far below the lowest note.
const LEN: usize = 2048;
/// The body has four modes for each.
const BODY_LANES: usize = 24;
/// The part of the force along the top that turns the bridge, and moves the top with it.
const ROCKING: f32 = 0.3;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MandolinParamId {
    MasterGain = 1,
    /// See [`Model`].
    Model = 2,
    /// See [`StringSet`].
    Strings = 3,
    /// How far the two strings of a pair are apart in pitch, in cents.
    CourseDetune = 4,
    /// Time from one string of a pair to the other in ms, for a stroke of medium strength.
    CourseGap = 5,
    /// Strokes per second while a note is held, down and up in turn: 0 for no tremolo.
    TremoloRate = 6,
    /// 0 is a small body, 0.5 the one of the model, 1 a large one.
    BodySize = 7,
    /// 0 is the sound of the microphones, 1 that of the pickup under the bridge, 0.5 both in full.
    Pickup = 8,
    /// How far the microphones stand apart: 0 is mono.
    Width = 9,
    /// The highs of the output: 1 is 12 dB more.
    Tone = 10,
    PluckPosition = 11,
    PickHardness = 12,
    PickNoise = 13,
    FretBuzz = 14,
    SqueakLevel = 15,
    StringDamping = 16,
    Inharmonicity = 17,
    PalmMuteDepth = 18,
    PitchGlide = 19,
    SympatheticLevel = 20,
    TuningDrift = 21,
    VibratoRate = 22,
    VibratoDepth = 23,
}

impl MandolinParamId {
    pub const ALL: [Self; 23] = [
        Self::MasterGain, Self::Model, Self::Strings, Self::CourseDetune, Self::CourseGap, Self::TremoloRate, Self::BodySize,
        Self::Pickup, Self::Width, Self::Tone, Self::PluckPosition, Self::PickHardness, Self::PickNoise, Self::FretBuzz,
        Self::SqueakLevel, Self::StringDamping, Self::Inharmonicity, Self::PalmMuteDepth, Self::PitchGlide, Self::SympatheticLevel,
        Self::TuningDrift, Self::VibratoRate, Self::VibratoDepth,
    ];

    pub fn from_u32(id: u32) -> Option<Self> {
        Self::ALL.get((id as usize).wrapping_sub(1)).copied()
    }

    /// Lowest, highest and first value.
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Self::MasterGain => (0.0, 2.0, 0.72),
            Self::Model => (0.0, 2.0, 2.0),
            Self::Strings => (0.0, 1.0, 0.0),
            Self::CourseDetune => (0.0, 25.0, 2.5),
            Self::CourseGap => (0.0, 8.0, 1.5),
            Self::TremoloRate => (0.0, 20.0, 0.0),
            Self::BodySize => (0.0, 1.0, 0.5),
            Self::Pickup => (0.0, 1.0, 0.0),
            Self::Width => (0.0, 1.0, 0.6),
            Self::Tone => (-1.0, 1.0, 0.0),
            Self::PluckPosition => (0.04, 0.48, 0.17),
            Self::PickHardness => (0.0, 1.0, 0.65),
            Self::PickNoise => (0.0, 1.0, 0.35),
            Self::FretBuzz => (0.0, 1.0, 0.3),
            Self::SqueakLevel => (0.0, 1.0, 0.25),
            Self::StringDamping => (0.0, 1.0, 0.3),
            Self::Inharmonicity => (0.0, 1.0, 0.5),
            Self::PalmMuteDepth => (0.0, 1.0, 0.7),
            Self::PitchGlide => (0.0, 1.0, 0.5),
            Self::SympatheticLevel => (0.0, 1.0, 0.35),
            Self::TuningDrift => (0.0, 15.0, 1.0),
            Self::VibratoRate => (0.1, 12.0, 5.5),
            Self::VibratoDepth => (0.0, 100.0, 14.0),
        }
    }
}

/// Chance starts here again after each `reset`, so the same notes give the same sound.
const SEED: u64 = 0x5eed_3a2d;

pub struct MandolinEngine {
    sample_rate: f32,
    values: [f32; MandolinParamId::ALL.len()],
    tuning: [f32; COURSE_COUNT],
    courses: [Course<LEN, 2>; COURSE_COUNT],
    allocator: StringAllocator<COURSE_COUNT>,
    body: SoundBoard<BODY_LANES>,
    /// What the strings together set against the motion of the bridge.
    impedance: f32,
    shelf: Shelf,
    /// The pickup hears no steady force, and the saddle on it takes the highest part.
    saddle: [f32; 2],
    gain: f32,
    palm_mute: f32,
    let_ring: f32,
    damper: f32,
    pick_position: Option<f32>,
    rng: Rng,
}

impl MandolinEngine {
    pub fn new(model: Model) -> Self {
        let mut slot = MaybeUninit::uninit();
        Self::init(&mut slot, model);
        // SAFETY: `init` made it.
        unsafe { slot.assume_init() }
    }

    /// The same in memory of the caller. The engine is too large for a small stack, such as that of a plugin.
    pub fn init(slot: &mut MaybeUninit<Self>, model: Model) -> &mut Self {
        let mut values = [0.0; MandolinParamId::ALL.len()];
        for (v, id) in values.iter_mut().zip(MandolinParamId::ALL) {
            *v = id.range().2;
        }
        values[MandolinParamId::Model as usize - 1] = model as i32 as f32;
        let at = slot.as_mut_ptr();
        // SAFETY: `at` is valid for writes, and nothing is read before it is written.
        unsafe {
            (&raw mut (*at).sample_rate).write(48_000.0);
            (&raw mut (*at).values).write(values);
            (&raw mut (*at).tuning).write(STANDARD_TUNING);
            for s in 0..COURSE_COUNT {
                let (spec, roughness) = string_spec(&Setup { model, strings: StringSet::Bronze, damping: 1.0, stiffness: 1.0, buzz: 0.3 }, s);
                Course::init_at(&raw mut (*at).courses[s], spec, roughness);
            }
            (&raw mut (*at).allocator).write(StringAllocator::new());
            (&raw mut (*at).body).write(SoundBoard::new());
            (&raw mut (*at).impedance).write(0.0);
            (&raw mut (*at).shelf).write(Shelf::default());
            (&raw mut (*at).saddle).write([0.0; 2]);
            (&raw mut (*at).gain).write(0.0);
            (&raw mut (*at).palm_mute).write(0.0);
            (&raw mut (*at).let_ring).write(0.0);
            (&raw mut (*at).damper).write(0.0);
            (&raw mut (*at).pick_position).write(None);
            (&raw mut (*at).rng).write(Rng::new(SEED));
        }
        // SAFETY: every field is written; this list does not compile when one is missing.
        let e = unsafe { slot.assume_init_mut() };
        let Self { sample_rate: _, values: _, tuning: _, courses: _, allocator: _, body: _, impedance: _, shelf: _, saddle: _, gain: _, palm_mute: _, let_ring: _, damper: _, pick_position: _, rng: _ } = e;
        e.prepare(48_000.0);
        e
    }

    fn get(&self, id: MandolinParamId) -> f32 {
        self.values[id as usize - 1]
    }

    pub fn param(&self, id: MandolinParamId) -> f32 {
        self.get(id)
    }

    /// Model, strings and what belongs to the strings themselves silence the mandolin; everything else can change while it sounds.
    pub fn set_param(&mut self, id: MandolinParamId, value: f32) {
        use MandolinParamId as P;
        let (lo, hi, first) = id.range();
        let mut v = if value.is_finite() { clamp(value, lo, hi) } else { first };
        if matches!(id, P::Model | P::Strings) {
            v = floor_f32(v + 0.5);
        }
        if v == self.get(id) {
            return;
        }
        self.values[id as usize - 1] = v;
        match id {
            P::Model | P::Strings | P::FretBuzz | P::StringDamping | P::Inharmonicity | P::PitchGlide => self.string_up(),
            P::CourseDetune => self.tune_courses(),
            P::BodySize => self.tune_body(),
            P::Tone => self.shelf.set(v, self.sample_rate),
            _ => {}
        }
    }

    /// Open pitches of pairs 1 to 4.
    pub fn set_tuning(&mut self, open_midi: [f32; COURSE_COUNT]) {
        self.tuning = open_midi.map(|p| clamp(p, 47.0, 81.0));
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = clamp(sample_rate, 22_050.0, 192_000.0);
        self.string_up();
    }

    fn string_up(&mut self) {
        use MandolinParamId as P;
        let setup = Setup {
            model: self.model(),
            strings: if self.get(P::Strings) >= 0.5 { StringSet::Flatwound } else { StringSet::Bronze },
            damping: 0.55 + 1.5 * self.get(P::StringDamping),
            stiffness: 2.0 * self.get(P::Inharmonicity),
            buzz: self.get(P::FretBuzz),
        };
        self.impedance = 0.0;
        for s in 0..COURSE_COUNT {
            let (mut spec, roughness) = string_spec(&setup, s);
            spec.elasticity *= 2.0 * self.get(P::PitchGlide);
            for p in &mut self.courses[s].players {
                p.refit(spec, roughness);
                p.prepare(self.sample_rate);
            }
            self.impedance += (1.0 + ROCKING * ROCKING) * self.courses[s].impedance();
        }
        self.shelf.set(self.get(P::Tone), self.sample_rate);
        self.tune_body();
        self.tune_courses();
        self.reset();
    }

    pub fn reset(&mut self) {
        for c in &mut self.courses {
            c.reset();
        }
        self.allocator.reset();
        self.shelf.state = [0.0; 2];
        self.body.reset();
        self.saddle = [0.0; 2];
        self.gain = self.get(MandolinParamId::MasterGain);
        (self.palm_mute, self.let_ring, self.damper, self.pick_position) = (0.0, 0.0, 0.0, None);
        self.rng = Rng::new(SEED);
    }

    /// No pair is out of tune by the same amount.
    fn tune_courses(&mut self) {
        let apart = 0.01 * self.get(MandolinParamId::CourseDetune);
        for (c, part) in self.courses.iter_mut().zip([0.85, -1.0, 1.2, -0.95]) {
            c.offset = [0.5 * part * apart, -0.5 * part * apart];
        }
    }

    pub fn model(&self) -> Model {
        Model::from_index(self.get(MandolinParamId::Model) as i32)
    }

    fn sound_box(&self) -> SoundBox {
        let size = exp2_f32(0.5 * (self.get(MandolinParamId::BodySize) - 0.5));
        sound_box(self.model()).scaled(size)
    }

    fn tune_body(&mut self) {
        self.body.tune(&self.sound_box(), self.sample_rate);
    }

    /// True while a string still moves.
    pub fn is_sounding(&self) -> bool {
        self.courses.iter().any(|c| c.is_awake())
    }

    fn hands(&self) -> Hands {
        use MandolinParamId as P;
        let position = self.pick_position.unwrap_or(self.get(P::PluckPosition));
        let scale = self.model().scale_m();
        Hands {
            force_n: 3.4,
            pluck_m: position * scale,
            longest_pull_s: 0.003,
            slap_m: 0.40 * scale,
            slap_pulls: true,
            slap_speed: 1.0,
            pop_n: 3.2,
            // Even a soft mandolin pick is stiffer than one for the guitar.
            pick_hardness: 0.4 + 0.6 * self.get(P::PickHardness),
            pick_noise: self.get(P::PickNoise),
            finger_mix: 0.0,
            fingertip: 0.6,
            palm_mute: self.get(P::PalmMuteDepth),
            palm_mute_always: self.palm_mute * self.get(P::PalmMuteDepth),
            let_ring: self.let_ring,
            vibrato_hz: self.get(P::VibratoRate),
            vibrato_cents: self.get(P::VibratoDepth),
            tuning_drift_cents: self.get(P::TuningDrift),
            squeak: self.get(P::SqueakLevel),
            idle_mute: 1.0 - self.get(P::SympatheticLevel),
        }
    }

    pub fn handle_event(&mut self, event: PlayEvent) {
        match event {
            PlayEvent::NoteOn { event_id, pitch_semitones, velocity, articulation, string, fret, pick_direction, harmonic_node } => {
                let open = self.tuning;
                let wanted = Note::string_pitch(pitch_semitones, articulation, harmonic_node);
                let (s, fret) = match string {
                    Some(n) if (1..=COURSE_COUNT as u8).contains(&n) => {
                        let s = n as usize - 1;
                        let fret = fret.unwrap_or(floor_f32(wanted - open[s] + 0.5) as i32).clamp(0, FRETS);
                        self.allocator.record_fret(s, fret);
                        (s, fret)
                    }
                    _ => {
                        let same = |c: &Course<LEN, 2>| c.event_id() == event_id && event_id != 0 && c.is_awake();
                        // A legato note goes on where its event sounds.
                        match self.courses.iter().position(same).filter(|s| wanted >= open[*s] - 0.5 && wanted <= open[*s] + FRETS as f32 + 0.5) {
                            Some(s) => (s, floor_f32(wanted - open[s] + 0.5) as i32),
                            None => {
                                let busy = self.courses.iter().enumerate().fold(0, |m, (s, c)| m | (c.is_busy() as u32) << s);
                                self.allocator.choose_poly_fallback(wanted, &open, busy, FRETS)
                            }
                        }
                    }
                };
                // The body gives way and pulls the notes near its resonances off pitch, at first more than later, when what is left swings
                // along the top or the two strings against each other. The player tunes the middle of both away.
                let (sound_box, impedance) = (self.sound_box(), self.courses[s].impedance());
                let body = [false, true].map(|late| 0.5 * self.body.detuning(&sound_box, midi_to_hz(wanted), impedance, late));
                let body = body[0] + body[1];
                // A chop is a chord that the fretting hand lets go of at once.
                let chop = articulation == Articulation::Brush;
                let articulation = if chop { Articulation::Normal } else { articulation };
                let direction = if pick_direction == PickDirection::Up { PickDirection::Up } else { PickDirection::Down };
                let note = Note { event_id, pitch: pitch_semitones - body, stop: fret as f32, velocity, articulation, direction, harmonic_node };
                let mut hands = self.hands();
                if matches!(articulation, Articulation::Hammer | Articulation::Pull) {
                    // One finger moves both strings.
                    hands.force_n *= 1.6;
                }
                let rate = self.get(MandolinParamId::TremoloRate);
                let trembles = rate >= 1.0 && !chop && !matches!(articulation, Articulation::Harmonic | Articulation::Staccato | Articulation::DeadNote | Articulation::Slap | Articulation::Pop | Articulation::Mute);
                let stroke = Stroke {
                    // A harder stroke is a faster one.
                    gap: 0.001 * self.get(MandolinParamId::CourseGap) * (1.5 - clamp(velocity, 0.0, 1.0)) * self.sample_rate,
                    keep: if direction == PickDirection::Up { 0.80 } else { 0.92 },
                    again: if trembles { self.sample_rate / rate } else { 0.0 },
                    stop: if chop { 0.040 * self.sample_rate } else { 0.0 },
                };
                self.courses[s].start(&note, stroke, &hands, &mut self.rng);
            }
            PlayEvent::NoteOff { event_id, release_velocity } => {
                let hands = self.hands();
                for c in self.courses.iter_mut().filter(|c| event_id != 0 && c.event_id() == event_id) {
                    c.release(release_velocity, &hands);
                }
            }
            PlayEvent::PitchBend { event_id, .. } | PlayEvent::Pressure { event_id, .. } | PlayEvent::Vibrato { event_id, .. } => {
                for c in self.courses.iter_mut().filter(|c| event_id != 0 && c.event_id() == event_id) {
                    c.express(&event);
                }
            }
            PlayEvent::Timbre { value, .. } | PlayEvent::ControllerPickPosition(value) => {
                self.pick_position = Some(0.04 + 0.44 * clamp(value, 0.0, 1.0));
            }
            // The tone belongs to the instrument, not to a string.
            PlayEvent::Brightness { value, .. } => self.set_param(MandolinParamId::Tone, 2.0 * value - 1.0),
            PlayEvent::ControllerPalmMute(v) => self.palm_mute = clamp(v, 0.0, 1.0),
            PlayEvent::ControllerLetRing(v) => self.let_ring = clamp(v, 0.0, 1.0),
            PlayEvent::ControllerDamper(v) => {
                if v >= 0.5 && self.damper < 0.5 {
                    for c in &mut self.courses {
                        c.stop_hard();
                    }
                }
                self.damper = v;
            }
        }
    }

    pub fn process_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        use MandolinParamId as P;
        let hands = self.hands();
        let master = self.get(P::MasterGain);
        let follow = 1.0 - exp_f32(-1.0 / (0.005 * self.sample_rate));
        let [slow, fast] = [25.0, 5000.0].map(|f| 1.0 - exp_f32(-TWO_PI * f / self.sample_rate));
        // `LEVEL` leaves room above a hard slap. The pickup is as loud as the microphones.
        const LEVEL: f32 = 0.36;
        const SADDLE: f32 = 0.18;
        let pickup = self.get(P::Pickup);
        let (air, wire, width) = (LEVEL * (2.0 - 2.0 * pickup).min(1.0), LEVEL * SADDLE * (2.0 * pickup).min(1.0), 0.5 * self.get(P::Width));

        for (l, r) in out_l.iter_mut().zip(out_r.iter_mut()) {
            let mut force = 0.0;
            for course in &mut self.courses {
                let f = course.tick(&hands, &mut self.rng);
                force += f[0] + ROCKING * f[1];
            }
            let (speed, [left, right]) = self.body.process(force, self.impedance);
            for course in &mut self.courses {
                course.move_bridge([speed, ROCKING * speed]);
            }
            let felt = force - self.impedance * speed;
            self.saddle[0] += (felt - self.saddle[0]) * slow + 1e-20;
            self.saddle[1] += (felt - self.saddle[0] - self.saddle[1]) * fast + 1e-20;

            self.gain += (master - self.gain) * follow;
            let (middle, side) = (0.5 * (left + right) * air + self.saddle[1] * wire, (left - right) * air * width);
            *l = soft_ceil(self.shelf.process(0, middle + side) * self.gain);
            *r = soft_ceil(self.shelf.process(1, middle - side) * self.gain);
        }
        if !self.is_sounding() && self.body.is_still() {
            self.body.reset();
        }
    }
}

impl Instrument for MandolinEngine {
    fn set(&mut self, id: u32, value: f32) {
        if let Some(id) = MandolinParamId::from_u32(id) {
            self.set_param(id, value);
        }
    }
    fn range(id: u32) -> Option<(f32, f32, f32)> {
        MandolinParamId::from_u32(id).map(MandolinParamId::range)
    }
    fn prepare(&mut self, sample_rate: f32) {
        self.prepare(sample_rate);
    }
    fn reset(&mut self) {
        self.reset();
    }
    fn handle_event(&mut self, event: PlayEvent) {
        self.handle_event(event);
    }
    fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.process_block(left, right);
    }
    fn is_sounding(&self) -> bool {
        self.is_sounding()
    }
    fn fretboard(&self) -> Fretboard {
        Fretboard::new(&self.tuning, |_| FRETS)
    }
    fn string_of(&self, event_id: u64) -> Option<usize> {
        self.courses.iter().position(|c| c.event_id() == event_id && c.is_awake())
    }
    fn free_pick_position(&mut self) {
        self.pick_position = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MandolinParamId as P;

    fn engine(model: Model, sr: f32) -> Box<MandolinEngine> {
        let mut e = Box::new(MandolinEngine::new(model));
        e.set_param(P::TuningDrift, 0.0);
        e.set_param(P::CourseDetune, 0.0);
        e.prepare(sr);
        e
    }

    fn on(id: u64, pitch: f32, velocity: f32, string: Option<u8>) -> PlayEvent {
        play(id, pitch, velocity, string, Articulation::Normal)
    }

    fn play(id: u64, pitch: f32, velocity: f32, string: Option<u8>, articulation: Articulation) -> PlayEvent {
        PlayEvent::NoteOn {
            event_id: id, pitch_semitones: pitch, velocity, articulation, string, fret: None, pick_direction: PickDirection::Down, harmonic_node: 0,
        }
    }

    fn run(e: &mut MandolinEngine, sec: f32) -> Vec<f32> {
        let mut out = vec![0.0; (sec * e.sample_rate) as usize];
        let mut other = [0.0; 128];
        for block in out.chunks_mut(128) {
            let n = block.len();
            e.process_block(block, &mut other[..n]);
            assert!(other[..n].iter().all(|v| v.is_finite() && v.abs() < 1.0));
        }
        assert!(out.iter().all(|v| v.is_finite() && v.abs() < 1.0));
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn phase(x: &[f32], f: f64, sr: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, v) in x.iter().enumerate() {
            let win = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / x.len() as f64).cos();
            let w = std::f64::consts::TAU * f * n as f64 / sr;
            re += win * *v as f64 * w.cos();
            im -= win * *v as f64 * w.sin();
        }
        im.atan2(re)
    }

    fn check_range(sr: f32) {
        for model in Model::ALL {
            // Every string: open, in the middle and at the last fret.
            for (s, open) in STANDARD_TUNING.into_iter().enumerate() {
                for fret in [0.0, 7.0, 12.0, FRETS as f32] {
                    let mut e = engine(model, sr);
                    // Open strings that ring along with the same note would pull the measured pitch to and fro.
                    e.set_param(P::SympatheticLevel, 0.0);
                    let f = midi_to_hz(open + fret) as f64;
                    e.handle_event(on(1, open + fret, 0.2, Some(s as u8 + 1)));
                    run(&mut e, 0.4);
                    let hop = (0.1 * sr as f64 * f).floor() / f;
                    let n = (0.4 * sr) as usize;
                    let x = run(&mut e, 0.55);
                    let shift = hop.round() as usize;
                    let turned = phase(&x[shift..shift + n], f, sr as f64) - phase(&x[..n], f, sr as f64)
                        - std::f64::consts::TAU * f * shift as f64 / sr as f64;
                    let turned = (turned / std::f64::consts::TAU + 0.5).rem_euclid(1.0) - 0.5;
                    let cents = 1200.0 * (1.0 + turned * sr as f64 / shift as f64 / f).log2();
                    // On a resonance of the body the pitch wavers, as the swing towards the top dies first.
                    let limit = 15.0;
                    assert!(cents.abs() < limit, "{model:?} string {} fret {fret} at {sr}: {cents} cents", s + 1);
                }
            }
        }
    }
    #[test]
    fn in_tune_at_44k() { check_range(44_100.0); }
    #[test]
    fn in_tune_at_48k() { check_range(48_000.0); }
    #[test]
    fn in_tune_at_96k() { check_range(96_000.0); }

    fn sleeps_after_hard_playing(sr: f32) {
        for model in Model::ALL {
            let mut e = engine(model, sr);
            for (hit, articulation) in [Articulation::Normal, Articulation::Slap, Articulation::Pop, Articulation::Slap].into_iter().enumerate() {
                for (s, open) in STANDARD_TUNING.into_iter().enumerate() {
                    e.handle_event(play(s as u64 + 1, open + 2.0 * hit as f32, 1.0, Some(s as u8 + 1), articulation));
                }
                assert!(rms(&run(&mut e, 0.3)) > 0.01);
            }
            for id in 1..=COURSE_COUNT as u64 {
                e.handle_event(PlayEvent::NoteOff { event_id: id, release_velocity: 0.5 });
            }
            run(&mut e, 4.0);
            assert!(!e.is_sounding());
            assert!(rms(&run(&mut e, 0.1)) < 1e-6);
        }
    }
    #[test]
    fn sleeps_at_44k() { sleeps_after_hard_playing(44_100.0); }
    #[test]
    fn sleeps_at_48k() { sleeps_after_hard_playing(48_000.0); }
    #[test]
    fn sleeps_at_96k() { sleeps_after_hard_playing(96_000.0); }

    /// The hand lets go of the chord at once.
    #[test]
    fn the_chop_is_short() {
        for model in Model::ALL {
            for (s, open) in STANDARD_TUNING.into_iter().enumerate() {
                let mut e = engine(model, 48_000.0);
                e.handle_event(play(1, open + 4.0, 0.8, Some(s as u8 + 1), Articulation::Brush));
                let x = run(&mut e, 0.5);
                assert!(rms(&x[..2400]) > 0.01, "{model:?} {s}: {}", rms(&x[..2400]));
                assert!(rms(&x[9600..]) < 0.03 * rms(&x[..2400]), "{model:?} {s}: {} {}", rms(&x[9600..]), rms(&x[..2400]));
            }
        }
    }

    /// Two strings a few cents apart beat, and none is louder than both together.
    #[test]
    fn a_pair_beats() {
        let envelope = |cents: f32| {
            let mut e = engine(Model::OvalHole, 48_000.0);
            e.set_param(P::CourseDetune, cents);
            e.handle_event(on(1, 69.0 + 3.0, 0.5, Some(2)));
            run(&mut e, 0.2);
            let x = run(&mut e, 1.2);
            let level: Vec<f32> = x.chunks(2400).map(rms).collect();
            // How often it gets louder again.
            level.windows(2).map(|w| (w[1] - w[0]).max(0.0)).sum::<f32>() / level[0]
        };
        let (still, beating) = (envelope(0.0), envelope(12.0));
        assert!(beating > still + 0.15, "{still} {beating}");
    }

    #[test]
    fn a_tremolo_keeps_a_note_alive() {
        let mut e = engine(Model::BowlBack, 48_000.0);
        let late = |e: &mut MandolinEngine| {
            e.handle_event(on(1, 79.0, 0.6, None));
            let first = rms(&run(e, 0.5));
            run(e, 2.0);
            let late = rms(&run(e, 0.5)) / first;
            e.handle_event(PlayEvent::NoteOff { event_id: 1, release_velocity: 0.5 });
            run(e, 2.0);
            assert!(!e.is_sounding());
            late
        };
        assert!(late(&mut e) < 0.2);
        e.set_param(P::TremoloRate, 13.0);
        let kept = late(&mut e);
        assert!((0.6..1.6).contains(&kept), "{kept}");
    }

    #[test]
    fn the_controls_change_the_sound() {
        let sound = |change: &[(P, f32)]| {
            let mut e = engine(Model::FHole, 48_000.0);
            for (id, v) in change {
                e.set_param(*id, *v);
            }
            for (s, open) in STANDARD_TUNING.into_iter().enumerate() {
                e.handle_event(PlayEvent::NoteOn {
                    event_id: s as u64 + 1, pitch_semitones: open + 3.0, velocity: 0.9, articulation: Articulation::Normal,
                    string: Some(s as u8 + 1), fret: None, pick_direction: PickDirection::Down, harmonic_node: 0,
                });
            }
            run(&mut e, 0.5)
        };
        let differ = |a: &[f32], b: &[f32]| rms(&a.iter().zip(b).map(|(a, b)| a - b).collect::<Vec<_>>()) / rms(a);
        let plain = sound(&[]);
        for (id, v) in [
            (P::Model, 0.0), (P::Model, 1.0), (P::Strings, 1.0), (P::CourseDetune, 12.0), (P::CourseGap, 5.0), (P::TremoloRate, 12.0),
            (P::BodySize, 0.0), (P::BodySize, 1.0), (P::Pickup, 1.0), (P::Width, 0.0), (P::Tone, -1.0), (P::Tone, 1.0), (P::PluckPosition, 0.1),
            (P::PickHardness, 0.0), (P::PickHardness, 1.0), (P::FretBuzz, 1.0), (P::StringDamping, 1.0), (P::Inharmonicity, 1.0), (P::PitchGlide, 1.0),
            (P::MasterGain, 0.4),
        ] {
            let d = differ(&plain, &sound(&[(id, v)]));
            assert!(d > 0.01, "{id:?} {v}: {d}");
        }
        assert!(high(&sound(&[(P::Tone, -1.0)])) < 0.6 * high(&plain));
        assert!(high(&sound(&[(P::PickHardness, 1.0)])[..4800]) > high(&sound(&[(P::PickHardness, 0.0)])[..4800]));
        let low = |strings: f32| {
            let mut e = engine(Model::FHole, 48_000.0);
            e.set_param(P::Strings, strings);
            e.handle_event(on(1, 57.0, 0.8, Some(4)));
            high(&run(&mut e, 0.6)[12_000..])
        };
        assert!(low(1.0) < 0.8 * low(0.0), "{} {}", low(1.0), low(0.0));
    }

    fn high(x: &[f32]) -> f32 {
        rms(&x.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect::<Vec<_>>()) / rms(x)
    }

    /// Slaps stand out, but no technique jumps out of the mix or gets lost.
    #[test]
    fn articulations_keep_their_place() {
        for model in Model::ALL {
            for (string, fret) in [(1u8, 5.0), (2, 3.0), (3, 4.0), (4, 2.0)] {
                let sound = |articulation, up: f32| {
                    let mut e = engine(model, 48_000.0);
                    let pitch = STANDARD_TUNING[string as usize - 1] + fret;
                    if up != 0.0 {
                        e.handle_event(on(1, pitch - up, 0.7, Some(string)));
                        run(&mut e, 0.12);
                    }
                    e.handle_event(play(2, pitch, 0.7, Some(string), articulation));
                    let x = run(&mut e, 0.6);
                    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                    (peak, rms(&x[19_200..]))
                };
                let (open, ringing) = sound(Articulation::Normal, 0.0);
                for (a, up) in [(Articulation::Hammer, 2.0), (Articulation::Pull, -2.0), (Articulation::Slide, 2.0)] {
                    let ratio = sound(a, up).0 / open;
                    // The first note may be on a resonance of the body and the second beside it, or the other way round.
                    assert!((0.12..2.0).contains(&ratio), "{model:?} string {string} {a:?}: {ratio}");
                }
                let (peak, late) = sound(Articulation::Slap, 0.0);
                assert!((0.5..3.4).contains(&(peak / open)), "{model:?} string {string} slap: {}", peak / open);
                // Where the body swallows the plain note quickly, more is left of the slap.
                assert!((0.15..4.0).contains(&(late / ringing)), "{model:?} string {string} slap rings: {}", late / ringing);
                let (peak, late) = sound(Articulation::PalmMute, 0.0);
                assert!((0.4..1.1).contains(&(peak / open)), "{model:?} string {string} palm: {}", peak / open);
                assert!(late / ringing < 0.35, "{model:?} string {string} palm rings on: {}", late / ringing);
            }
        }
    }
}
