//! Upright basses that are plucked: strings over a smooth fingerboard, solved together with a tall bridge, a large body and the sound
//! around it. The output is dry stereo as from two microphones near the bass; the room and effects belong to what follows.
#![cfg_attr(not(test), no_std)]

pub mod profile;

use core::mem::MaybeUninit;
use plucked_string_core::allocator::StringAllocator;
use plucked_string_core::dynamics::{soft_ceil, Shelf};
use plucked_string_core::event::PlayEvent;
use plucked_string_core::instrument::{Fretboard, Instrument};
use plucked_string_core::math::{clamp, exp2_f32, exp_f32, floor_f32, midi_to_hz, Rng, TWO_PI};
use plucked_string_core::player::{Hands, Note, StringPlayer};
use plucked_string_core::sound_box::{SoundBoard, SoundBox};
use profile::{sound_box, string_spec, Model, StringSet, Setup, BOARD_END, LEAN, SCALE_M, STANDARD_TUNING, STRING_COUNT};

/// Slots of a string: down to 23.5 Hz at 192 kHz.
const LEN: usize = 8192;
/// The body has four modes for each.
const BODY_LANES: usize = 24;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum UprightBassParamId {
    MasterGain = 1,
    /// See [`Model`].
    Model = 2,
    /// See [`StringSet`].
    Strings = 3,
    /// 5 adds the low B.
    StringCount = 4,
    /// 0 is a small body, 0.5 the one of the model, 1 a large one.
    BodySize = 5,
    /// 0 is the sound of the microphones, 1 that of the pickup under the saddle, 0.5 both in full.
    Pickup = 6,
    /// How far the microphones stand apart: 0 is mono.
    Width = 7,
    /// The highs of the output: 1 is 12 dB more.
    Tone = 8,
    PluckPosition = 9,
    /// 0 plucks with the hard tip, 1 with the soft side of the finger.
    Fingertip = 10,
    /// How low the strings lie: the lower, the more they growl on the board.
    Growl = 11,
    SqueakLevel = 12,
    StringDamping = 13,
    Inharmonicity = 14,
    PalmMuteDepth = 15,
    PitchGlide = 16,
    SympatheticLevel = 17,
    TuningDrift = 18,
    VibratoRate = 19,
    VibratoDepth = 20,
}

impl UprightBassParamId {
    pub const ALL: [Self; 20] = [
        Self::MasterGain, Self::Model, Self::Strings, Self::StringCount, Self::BodySize, Self::Pickup, Self::Width, Self::Tone,
        Self::PluckPosition, Self::Fingertip, Self::Growl, Self::SqueakLevel, Self::StringDamping, Self::Inharmonicity,
        Self::PalmMuteDepth, Self::PitchGlide, Self::SympatheticLevel, Self::TuningDrift, Self::VibratoRate, Self::VibratoDepth,
    ];

    pub fn from_u32(id: u32) -> Option<Self> {
        Self::ALL.get((id as usize).wrapping_sub(1)).copied()
    }

    /// Lowest, highest and first value.
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Self::MasterGain => (0.0, 2.0, 0.72),
            Self::Model => (0.0, 1.0, 0.0),
            Self::Strings => (0.0, 1.0, 0.0),
            Self::StringCount => (4.0, 5.0, 4.0),
            Self::BodySize => (0.0, 1.0, 0.5),
            Self::Pickup => (0.0, 1.0, 0.15),
            Self::Width => (0.0, 1.0, 0.6),
            Self::Tone => (-1.0, 1.0, 0.0),
            Self::PluckPosition => (0.05, 0.45, 0.25),
            Self::Fingertip => (0.0, 1.0, 0.5),
            Self::Growl => (0.0, 1.0, 0.5),
            Self::SqueakLevel => (0.0, 1.0, 0.3),
            Self::StringDamping => (0.0, 1.0, 0.3),
            Self::Inharmonicity => (0.0, 1.0, 0.5),
            Self::PalmMuteDepth => (0.0, 1.0, 0.7),
            Self::PitchGlide => (0.0, 1.0, 0.5),
            Self::SympatheticLevel => (0.0, 1.0, 0.2),
            Self::TuningDrift => (0.0, 15.0, 1.5),
            Self::VibratoRate => (0.1, 12.0, 4.8),
            Self::VibratoDepth => (0.0, 100.0, 28.0),
        }
    }
}

/// Chance starts here again after each `reset`, so the same notes give the same sound.
const SEED: u64 = 0x5eed_0b55;

pub struct UprightBassEngine {
    sample_rate: f32,
    values: [f32; UprightBassParamId::ALL.len()],
    tuning: [f32; STRING_COUNT],
    players: [StringPlayer<LEN>; STRING_COUNT],
    four: StringAllocator<4>,
    five: StringAllocator<5>,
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

impl UprightBassEngine {
    pub fn new(model: Model) -> Self {
        let mut slot = MaybeUninit::uninit();
        Self::init(&mut slot, model);
        // SAFETY: `init` made it.
        unsafe { slot.assume_init() }
    }

    /// The same in memory of the caller. The engine is too large for a small stack, such as that of a plugin.
    pub fn init(slot: &mut MaybeUninit<Self>, model: Model) -> &mut Self {
        let mut values = [0.0; UprightBassParamId::ALL.len()];
        for (v, id) in values.iter_mut().zip(UprightBassParamId::ALL) {
            *v = id.range().2;
        }
        values[UprightBassParamId::Model as usize - 1] = model as i32 as f32;
        let at = slot.as_mut_ptr();
        // SAFETY: `at` is valid for writes, and nothing is read before it is written.
        unsafe {
            (&raw mut (*at).sample_rate).write(48_000.0);
            (&raw mut (*at).values).write(values);
            (&raw mut (*at).tuning).write(STANDARD_TUNING);
            for s in 0..STRING_COUNT {
                let (spec, roughness) = string_spec(&Setup { strings: StringSet::Steel, damping: 1.0, stiffness: 1.0, growl: 0.5 }, s);
                StringPlayer::init_at(&raw mut (*at).players[s], spec, roughness);
            }
            (&raw mut (*at).four).write(StringAllocator::new());
            (&raw mut (*at).five).write(StringAllocator::new());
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
        let Self { sample_rate: _, values: _, tuning: _, players: _, four: _, five: _, body: _, impedance: _, shelf: _, saddle: _, gain: _, palm_mute: _, let_ring: _, damper: _, pick_position: _, rng: _ } = e;
        e.prepare(48_000.0);
        e
    }

    fn get(&self, id: UprightBassParamId) -> f32 {
        self.values[id as usize - 1]
    }

    pub fn param(&self, id: UprightBassParamId) -> f32 {
        self.get(id)
    }

    /// Model, strings and what belongs to the strings themselves silence the bass; everything else can change while it sounds.
    pub fn set_param(&mut self, id: UprightBassParamId, value: f32) {
        use UprightBassParamId as P;
        let (lo, hi, first) = id.range();
        let mut v = if value.is_finite() { clamp(value, lo, hi) } else { first };
        if matches!(id, P::Model | P::Strings | P::StringCount) {
            v = floor_f32(v + 0.5);
        }
        if v == self.get(id) {
            return;
        }
        self.values[id as usize - 1] = v;
        match id {
            P::Model | P::Strings | P::StringCount | P::Growl | P::StringDamping | P::Inharmonicity | P::PitchGlide => self.string_up(),
            P::BodySize => self.tune_body(),
            P::Tone => self.shelf.set(v, self.sample_rate),
            _ => {}
        }
    }

    /// Open pitches of string 1 (the highest), string 2, ... The fifth is used with five strings.
    pub fn set_tuning(&mut self, open_midi: [f32; STRING_COUNT]) {
        self.tuning = open_midi.map(|p| clamp(p, 19.0, 60.0));
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = clamp(sample_rate, 22_050.0, 192_000.0);
        self.string_up();
    }

    fn string_up(&mut self) {
        use UprightBassParamId as P;
        let setup = Setup {
            strings: if self.get(P::Strings) >= 0.5 { StringSet::Gut } else { StringSet::Steel },
            damping: 0.55 + 1.5 * self.get(P::StringDamping),
            stiffness: 2.0 * self.get(P::Inharmonicity),
            growl: self.get(P::Growl),
        };
        self.impedance = 0.0;
        for s in 0..STRING_COUNT {
            let (mut spec, roughness) = string_spec(&setup, s);
            spec.elasticity *= 2.0 * self.get(P::PitchGlide);
            self.players[s].refit(spec, roughness);
            self.players[s].prepare(self.sample_rate);
            if s < self.string_count() {
                self.impedance += (1.0 + LEAN[s] * LEAN[s]) * self.players[s].string.impedance();
            }
        }
        self.shelf.set(self.get(P::Tone), self.sample_rate);
        self.tune_body();
        self.reset();
    }

    pub fn reset(&mut self) {
        for p in &mut self.players {
            p.reset();
        }
        self.four.reset();
        self.five.reset();
        self.shelf.state = [0.0; 2];
        self.body.reset();
        self.saddle = [0.0; 2];
        self.gain = self.get(UprightBassParamId::MasterGain);
        (self.palm_mute, self.let_ring, self.damper, self.pick_position) = (0.0, 0.0, 0.0, None);
        self.rng = Rng::new(SEED);
    }

    fn sound_box(&self) -> SoundBox {
        let model = Model::from_index(self.get(UprightBassParamId::Model) as i32);
        let size = exp2_f32(0.5 * (self.get(UprightBassParamId::BodySize) - 0.5));
        sound_box(model).scaled(size)
    }

    fn tune_body(&mut self) {
        self.body.tune(&self.sound_box(), self.sample_rate);
    }

    /// 4 or 5.
    pub fn string_count(&self) -> usize {
        self.get(UprightBassParamId::StringCount) as usize
    }

    /// True while a string still moves.
    pub fn is_sounding(&self) -> bool {
        self.players.iter().any(|p| p.string.is_awake())
    }

    fn hands(&self) -> Hands {
        use UprightBassParamId as P;
        let position = self.pick_position.unwrap_or(self.get(P::PluckPosition));
        Hands {
            force_n: 14.0,
            pluck_m: position * SCALE_M,
            longest_pull_s: 0.011,
            // Over the end of the board.
            slap_m: 0.27 * SCALE_M,
            slap_pulls: true,
            // The palm.
            slap_speed: 4.5,
            pop_n: 34.0,
            pick_hardness: 0.0,
            pick_noise: 0.0,
            finger_mix: 1.0,
            fingertip: 0.25 + 0.9 * self.get(P::Fingertip),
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
                let count = self.string_count();
                let wanted = Note::string_pitch(pitch_semitones, articulation, harmonic_node);
                let (s, fret) = match string {
                    Some(n) if (1..=count as u8).contains(&n) => {
                        let s = n as usize - 1;
                        let fret = fret.unwrap_or(floor_f32(wanted - open[s] + 0.5) as i32).clamp(0, BOARD_END);
                        self.four.record_fret(s, fret);
                        self.five.record_fret(s, fret);
                        (s, fret)
                    }
                    _ => {
                        let same = |p: &StringPlayer<LEN>| p.event_id() == event_id && event_id != 0 && p.string.is_awake();
                        // A legato note goes on where its event sounds.
                        match self.players.iter().position(same).filter(|s| wanted >= open[*s] - 0.5 && wanted <= open[*s] + BOARD_END as f32 + 0.5) {
                            Some(s) => (s, floor_f32(wanted - open[s] + 0.5) as i32),
                            None => {
                                let busy = self.players.iter().enumerate().fold(0, |m, (s, p)| m | (p.is_busy() as u32) << s);
                                let [g, d, a, e, _] = open;
                                if count == 5 {
                                    self.five.choose_poly_fallback(wanted, &open, busy, BOARD_END)
                                } else {
                                    self.four.choose_poly_fallback(wanted, &[g, d, a, e], busy, BOARD_END)
                                }
                            }
                        }
                    }
                };
                // The body gives way and pulls the notes near its resonances off pitch. The player tunes that away.
                let body = self.body.detuning(&self.sound_box(), midi_to_hz(wanted), (1.0 + LEAN[s] * LEAN[s]) * self.players[s].string.impedance(), false);
                // The finger stands where the pitch is.
                let stop = if fret > 0 { clamp(wanted - open[s], 0.0, BOARD_END as f32) } else { 0.0 };
                let note = Note { event_id, pitch: pitch_semitones - body, stop, velocity, articulation, direction: pick_direction, harmonic_node };
                let hands = self.hands();
                self.players[s].start(&note, &hands, &mut self.rng);
            }
            PlayEvent::NoteOff { event_id, release_velocity } => {
                let hands = self.hands();
                for p in self.players.iter_mut().filter(|p| event_id != 0 && p.event_id() == event_id) {
                    p.release(release_velocity, &hands);
                }
            }
            PlayEvent::PitchBend { event_id, .. } | PlayEvent::Pressure { event_id, .. } | PlayEvent::Vibrato { event_id, .. } => {
                for p in self.players.iter_mut().filter(|p| event_id != 0 && p.event_id() == event_id) {
                    p.express(&event);
                }
            }
            PlayEvent::Timbre { value, .. } | PlayEvent::ControllerPickPosition(value) => {
                self.pick_position = Some(0.04 + 0.41 * clamp(value, 0.0, 1.0));
            }
            // The tone belongs to the bass, not to a string.
            PlayEvent::Brightness { value, .. } => self.set_param(UprightBassParamId::Tone, 2.0 * value - 1.0),
            PlayEvent::ControllerPalmMute(v) => self.palm_mute = clamp(v, 0.0, 1.0),
            PlayEvent::ControllerLetRing(v) => self.let_ring = clamp(v, 0.0, 1.0),
            PlayEvent::ControllerDamper(v) => {
                if v >= 0.5 && self.damper < 0.5 {
                    for p in &mut self.players {
                        p.stop_hard();
                    }
                }
                self.damper = v;
            }
        }
    }

    pub fn process_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        use UprightBassParamId as P;
        let hands = self.hands();
        let master = self.get(P::MasterGain);
        let follow = 1.0 - exp_f32(-1.0 / (0.005 * self.sample_rate));
        let [slow, fast] = [25.0, 3000.0].map(|f| 1.0 - exp_f32(-TWO_PI * f / self.sample_rate));
        // `LEVEL` leaves room above a hard slap. The pickup is as loud as the microphones.
        const LEVEL: f32 = 0.21;
        const SADDLE: f32 = 0.18;
        let pickup = self.get(P::Pickup);
        let (air, wire, width) = (LEVEL * (2.0 - 2.0 * pickup).min(1.0), LEVEL * SADDLE * (2.0 * pickup).min(1.0), 0.5 * self.get(P::Width));
        let count = self.string_count();

        for (l, r) in out_l.iter_mut().zip(out_r.iter_mut()) {
            let mut force = 0.0;
            for (player, lean) in self.players[..count].iter_mut().zip(LEAN) {
                let f = player.tick([0.0; 2], &hands, &mut self.rng);
                force += lean * f[0] + f[1];
            }
            let (speed, [left, right]) = self.body.process(force, self.impedance);
            for (player, lean) in self.players[..count].iter_mut().zip(LEAN) {
                player.string.move_bridge([lean * speed, speed]);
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

impl Instrument for UprightBassEngine {
    fn set(&mut self, id: u32, value: f32) {
        if let Some(id) = UprightBassParamId::from_u32(id) {
            self.set_param(id, value);
        }
    }
    fn range(id: u32) -> Option<(f32, f32, f32)> {
        UprightBassParamId::from_u32(id).map(UprightBassParamId::range)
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
        Fretboard::new(&self.tuning[..self.string_count()], |_| BOARD_END)
    }
    fn string_of(&self, event_id: u64) -> Option<usize> {
        self.players.iter().position(|p| p.event_id() == event_id && p.string.is_awake())
    }
    fn free_pick_position(&mut self) {
        self.pick_position = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plucked_string_core::string_wg::{Articulation, PickDirection};
    use UprightBassParamId as P;

    fn engine(model: Model, sr: f32) -> Box<UprightBassEngine> {
        let mut e = Box::new(UprightBassEngine::new(model));
        e.set_param(P::TuningDrift, 0.0);
        e.set_param(P::StringCount, 5.0);
        e.prepare(sr);
        e
    }

    fn on(id: u64, pitch: f32, velocity: f32, string: Option<u8>) -> PlayEvent {
        play(id, pitch, velocity, string, Articulation::Normal)
    }

    fn play(id: u64, pitch: f32, velocity: f32, string: Option<u8>, articulation: Articulation) -> PlayEvent {
        PlayEvent::NoteOn {
            event_id: id, pitch_semitones: pitch, velocity, articulation, string, fret: None, pick_direction: PickDirection::Finger, harmonic_node: 0,
        }
    }

    fn run(e: &mut UprightBassEngine, sec: f32) -> Vec<f32> {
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
                for fret in [0.0, 7.0, 19.0] {
                    let mut e = engine(model, sr);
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
                    let limit = 12.0;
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
            for id in 1..=5 {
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

    #[test]
    fn the_low_string_is_there_only_with_five() {
        for (count, busy) in [(4.0, 3), (5.0, 4)] {
            let mut e = engine(Model::Carved, 48_000.0);
            e.set_param(P::StringCount, count);
            e.handle_event(on(1, 23.0, 0.6, None));
            run(&mut e, 0.05);
            assert!(e.players[busy].is_busy(), "{count} strings");
        }
    }

    #[test]
    fn the_controls_change_the_sound() {
        let sound = |change: &[(P, f32)]| {
            let mut e = engine(Model::Carved, 48_000.0);
            for (id, v) in change {
                e.set_param(*id, *v);
            }
            for (s, open) in STANDARD_TUNING.into_iter().enumerate() {
                e.handle_event(PlayEvent::NoteOn {
                    event_id: s as u64 + 1, pitch_semitones: open + 3.0, velocity: 0.7, articulation: Articulation::Normal,
                    string: Some(s as u8 + 1), fret: None, pick_direction: PickDirection::Down, harmonic_node: 0,
                });
            }
            run(&mut e, 0.5)
        };
        let differ = |a: &[f32], b: &[f32]| rms(&a.iter().zip(b).map(|(a, b)| a - b).collect::<Vec<_>>()) / rms(a);
        let plain = sound(&[]);
        for (id, v) in [
            (P::Model, 1.0), (P::Strings, 1.0), (P::StringCount, 4.0), (P::BodySize, 0.0), (P::BodySize, 1.0), (P::Pickup, 1.0), (P::Width, 0.0),
            (P::Tone, -1.0), (P::Tone, 1.0), (P::PluckPosition, 0.1), (P::Fingertip, 0.0), (P::Growl, 1.0), (P::StringDamping, 1.0),
            (P::Inharmonicity, 1.0), (P::PitchGlide, 1.0), (P::MasterGain, 0.4),
        ] {
            let d = differ(&plain, &sound(&[(id, v)]));
            assert!(d > 0.01, "{id:?} {v}: {d}");
        }
        assert!(high(&sound(&[(P::Tone, -1.0)])) < high(&plain) && high(&plain) < high(&sound(&[(P::Tone, 1.0)])));
        // Gut is darker once the pluck is over.
        let late = |x: &[f32]| high(&x[12_000..]);
        assert!(late(&sound(&[(P::Strings, 1.0)])) < 0.85 * late(&plain), "{} {}", late(&sound(&[(P::Strings, 1.0)])), late(&plain));
    }

    fn high(x: &[f32]) -> f32 {
        rms(&x.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect::<Vec<_>>()) / rms(x)
    }

    /// The finger stands where the pitch is: a quarter tone sounds as one.
    #[test]
    fn any_pitch_can_be_stopped() {
        let mut e = engine(Model::Carved, 48_000.0);
        let f = midi_to_hz(45.5) as f64;
        e.handle_event(on(1, 45.5, 0.4, Some(2)));
        run(&mut e, 0.3);
        assert!((e.players[1].stop_now() - 7.5).abs() < 0.01);
        let x = run(&mut e, 0.5);
        let level = |f: f64| {
            let (re, im) = x.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, v)| {
                let (s, c) = (std::f64::consts::TAU * f * n as f64 / 48_000.0).sin_cos();
                (re + *v as f64 * c, im + *v as f64 * s)
            });
            (re * re + im * im).sqrt()
        };
        assert!(level(f) > 3.0 * level(f * 1.0293) && level(f) > 3.0 * level(f / 1.0293));
    }

    /// The palm beats the strings on the board: a click that is gone at once.
    #[test]
    fn the_palm_clicks() {
        for model in Model::ALL {
            let mut e = engine(model, 48_000.0);
            e.handle_event(play(1, 28.0, 0.9, Some(4), Articulation::Brush));
            let x = run(&mut e, 0.5);
            assert!(rms(&x[..2400]) > 0.005, "{}", rms(&x[..2400]));
            assert!(rms(&x[14_400..]) < 0.03 * rms(&x[..2400]), "{} {}", rms(&x[14_400..]), rms(&x[..2400]));
        }
    }

    /// Slaps and pops are bright and stand out, but no technique jumps out of the mix or gets lost.
    #[test]
    fn articulations_keep_their_place() {
        for model in Model::ALL {
            for (string, fret) in [(1u8, 5.0), (3, 5.0), (4, 3.0), (5, 2.0)] {
                let sound = |articulation, up: f32| {
                    let mut e = engine(model, 48_000.0);
                    let pitch = STANDARD_TUNING[string as usize - 1] + fret;
                    if up != 0.0 {
                        e.handle_event(on(1, pitch - up, 0.7, Some(string)));
                        run(&mut e, 0.3);
                    }
                    e.handle_event(play(2, pitch, 0.7, Some(string), articulation));
                    let x = run(&mut e, 0.6);
                    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                    (peak, rms(&x[19_200..]), high(&x[..4800]))
                };
                let (open, ringing, tone) = sound(Articulation::Normal, 0.0);
                for (a, up) in [(Articulation::Hammer, 2.0), (Articulation::Pull, -2.0), (Articulation::Slide, 2.0)] {
                    let ratio = sound(a, up).0 / open;
                    // The first note may be on a resonance of the body and the second beside it, or the other way round.
                    assert!((0.2..2.0).contains(&ratio), "{model:?} string {string} {a:?}: {ratio}");
                }
                for a in [Articulation::Slap, Articulation::Pop] {
                    let (peak, late, bright) = sound(a, 0.0);
                    assert!((0.5..3.4).contains(&(peak / open)), "{model:?} string {string} {a:?}: {}", peak / open);
                    assert!((0.25..3.0).contains(&(late / ringing)), "{model:?} string {string} {a:?} rings: {}", late / ringing);
                    // The thumb works on the low strings, the finger pops the high ones.
                    assert!((a == Articulation::Slap) != (string >= 3) || bright > 1.5 * tone, "{model:?} string {string} {a:?}: {bright} {tone}");
                }
                let (peak, late, _) = sound(Articulation::PalmMute, 0.0);
                assert!((0.4..1.1).contains(&(peak / open)), "{model:?} string {string} palm: {}", peak / open);
                assert!(late / ringing < 0.35, "{model:?} string {string} palm rings on: {}", late / ringing);
            }
        }
    }
}
