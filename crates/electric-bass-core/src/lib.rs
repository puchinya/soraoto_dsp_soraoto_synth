//! Electric basses up to the jack: strings over frets or a smooth board, magnetic pickups, and the circuit with its controls.
//! The output is dry and mono on both channels; amplifier, cabinet and effects belong to what follows.
#![cfg_attr(not(test), no_std)]

pub mod profile;

use core::mem::MaybeUninit;
use plucked_string_core::allocator::StringAllocator;
use plucked_string_core::body_modes::BodyModes;
use plucked_string_core::dynamics::soft_ceil;
use plucked_string_core::event::PlayEvent;
use plucked_string_core::instrument::{Fretboard, Instrument};
use plucked_string_core::math::{abs_f32, clamp, exp2_f32, exp_f32, floor_f32, Rng, TWO_PI};
use plucked_string_core::pickup_set::PickupSet;
use plucked_string_core::player::{Hands, Note, StringPlayer};
use profile::{profile, string_spec, ElectricBassProfile, Model, StringSet, Setup, FRETS, SMOOTH_END, STANDARD_TUNING, STRING_COUNT};

/// Slots of a string: down to 23.5 Hz at 192 kHz.
const LEN: usize = 8192;
/// Strings in groups of four lanes.
const GROUPS: usize = STRING_COUNT.div_ceil(4);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ElectricBassParamId {
    MasterGain = 1,
    /// See [`Model`].
    Model = 2,
    /// See [`StringSet`].
    Strings = 3,
    /// 5 adds the low B.
    StringCount = 4,
    /// 1 takes the frets out.
    Fretless = 5,
    /// 0 is the bridge pickup, 1 the neck pickup, for a bass with two.
    Pickup = 6,
    Volume = 7,
    Tone = 8,
    /// Of the preamplifier, for a bass that has one: 1 is 15 dB more.
    Bass = 9,
    Treble = 10,
    PluckPosition = 11,
    PickHardness = 12,
    PickNoise = 13,
    /// 0 plays with the pick, 1 with the fingers.
    FingerMix = 14,
    FretBuzz = 15,
    SqueakLevel = 16,
    StringDamping = 17,
    Inharmonicity = 18,
    PalmMuteDepth = 19,
    PitchGlide = 20,
    SympatheticLevel = 21,
    TuningDrift = 22,
    BodyResonance = 23,
    VibratoRate = 24,
    VibratoDepth = 25,
}

impl ElectricBassParamId {
    pub const ALL: [Self; 25] = [
        Self::MasterGain, Self::Model, Self::Strings, Self::StringCount, Self::Fretless, Self::Pickup,
        Self::Volume, Self::Tone, Self::Bass, Self::Treble, Self::PluckPosition, Self::PickHardness,
        Self::PickNoise, Self::FingerMix, Self::FretBuzz, Self::SqueakLevel, Self::StringDamping, Self::Inharmonicity,
        Self::PalmMuteDepth, Self::PitchGlide, Self::SympatheticLevel, Self::TuningDrift, Self::BodyResonance, Self::VibratoRate,
        Self::VibratoDepth,
    ];

    pub fn from_u32(id: u32) -> Option<Self> {
        Self::ALL.get((id as usize).wrapping_sub(1)).copied()
    }

    /// Lowest, highest and first value.
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Self::MasterGain => (0.0, 2.0, 0.72),
            Self::Model => (0.0, 2.0, 0.0),
            Self::Strings => (0.0, 1.0, 0.0),
            Self::StringCount => (4.0, 5.0, 4.0),
            Self::Fretless => (0.0, 1.0, 0.0),
            Self::Pickup => (0.0, 1.0, 0.5),
            Self::Volume => (0.0, 1.0, 1.0),
            Self::Tone => (0.0, 1.0, 1.0),
            Self::Bass => (-1.0, 1.0, 0.0),
            Self::Treble => (-1.0, 1.0, 0.0),
            Self::PluckPosition => (0.03, 0.45, 0.19),
            Self::PickHardness => (0.0, 1.0, 0.6),
            Self::PickNoise => (0.0, 1.0, 0.35),
            Self::FingerMix => (0.0, 1.0, 1.0),
            Self::FretBuzz => (0.0, 1.0, 0.4),
            Self::SqueakLevel => (0.0, 1.0, 0.25),
            Self::StringDamping => (0.0, 1.0, 0.3),
            Self::Inharmonicity => (0.0, 1.0, 0.5),
            Self::PalmMuteDepth => (0.0, 1.0, 0.7),
            Self::PitchGlide => (0.0, 1.0, 0.5),
            Self::SympatheticLevel => (0.0, 1.0, 0.2),
            Self::TuningDrift => (0.0, 15.0, 1.5),
            Self::BodyResonance => (0.0, 1.0, 0.5),
            Self::VibratoRate => (0.1, 12.0, 4.8),
            Self::VibratoDepth => (0.0, 100.0, 20.0),
        }
    }
}

/// Bass and treble of a preamplifier: two shelves of the first order around 90 Hz and 3 kHz.
#[derive(Copy, Clone, Default)]
struct Preamp {
    gain: [f32; 2],
    rate: [f32; 2],
    state: [f32; 2],
}

impl Preamp {
    fn set(&mut self, bass: f32, treble: f32, sample_rate: f32) {
        self.gain = [bass, treble].map(|v| exp2_f32(15.0 / 6.0206 * v) - 1.0);
        self.rate = [90.0, 3000.0].map(|f| 1.0 - exp_f32(-TWO_PI * f / sample_rate));
    }

    #[inline(always)]
    fn process(&mut self, x: f32) -> f32 {
        for (s, r) in self.state.iter_mut().zip(self.rate) {
            *s += (x - *s) * r + 1e-20;
        }
        x + self.gain[0] * self.state[0] + self.gain[1] * (x - self.state[1])
    }
}

/// Chance starts here again after each `reset`, so the same notes give the same sound.
const SEED: u64 = 0x5eed_ba55;

pub struct ElectricBassEngine {
    sample_rate: f32,
    values: [f32; ElectricBassParamId::ALL.len()],
    tuning: [f32; STRING_COUNT],
    profile: &'static ElectricBassProfile,
    players: [StringPlayer<LEN>; STRING_COUNT],
    four: StringAllocator<4>,
    five: StringAllocator<5>,
    modes: BodyModes,
    pickups: PickupSet<GROUPS>,
    preamp: Preamp,
    circuit_stale: bool,
    gain: f32,
    bridge_speed: f32,
    palm_mute: f32,
    let_ring: f32,
    damper: f32,
    pick_position: Option<f32>,
    rng: Rng,
}

impl ElectricBassEngine {
    pub fn new(model: Model) -> Self {
        let mut slot = MaybeUninit::uninit();
        Self::init(&mut slot, model);
        // SAFETY: `init` made it.
        unsafe { slot.assume_init() }
    }

    /// The same in memory of the caller. The engine is too large for a small stack, such as that of a plugin.
    pub fn init(slot: &mut MaybeUninit<Self>, model: Model) -> &mut Self {
        let p = profile(model);
        let mut values = [0.0; ElectricBassParamId::ALL.len()];
        for (v, id) in values.iter_mut().zip(ElectricBassParamId::ALL) {
            *v = id.range().2;
        }
        values[ElectricBassParamId::Model as usize - 1] = model as i32 as f32;
        let at = slot.as_mut_ptr();
        // SAFETY: `at` is valid for writes, and nothing is read before it is written.
        unsafe {
            (&raw mut (*at).sample_rate).write(48_000.0);
            (&raw mut (*at).values).write(values);
            (&raw mut (*at).tuning).write(STANDARD_TUNING);
            (&raw mut (*at).profile).write(p);
            for s in 0..STRING_COUNT {
                let (spec, roughness) = string_spec(p, &Setup { strings: StringSet::Round, fretless: false, damping: 1.0, stiffness: 1.0, buzz: 0.4 }, s);
                StringPlayer::init_at(&raw mut (*at).players[s], spec, roughness);
            }
            (&raw mut (*at).four).write(StringAllocator::new());
            (&raw mut (*at).five).write(StringAllocator::new());
            (&raw mut (*at).modes).write(BodyModes::new());
            (&raw mut (*at).pickups).write(PickupSet::new());
            (&raw mut (*at).preamp).write(Preamp::default());
            (&raw mut (*at).circuit_stale).write(true);
            (&raw mut (*at).gain).write(0.0);
            (&raw mut (*at).bridge_speed).write(0.0);
            (&raw mut (*at).palm_mute).write(0.0);
            (&raw mut (*at).let_ring).write(0.0);
            (&raw mut (*at).damper).write(0.0);
            (&raw mut (*at).pick_position).write(None);
            (&raw mut (*at).rng).write(Rng::new(SEED));
        }
        // SAFETY: every field is written; this list does not compile when one is missing.
        let e = unsafe { slot.assume_init_mut() };
        let Self { sample_rate: _, values: _, tuning: _, profile: _, players: _, four: _, five: _, modes: _, pickups: _, preamp: _, circuit_stale: _, gain: _, bridge_speed: _, palm_mute: _, let_ring: _, damper: _, pick_position: _, rng: _ } = e;
        e.prepare(48_000.0);
        e
    }

    fn get(&self, id: ElectricBassParamId) -> f32 {
        self.values[id as usize - 1]
    }

    pub fn param(&self, id: ElectricBassParamId) -> f32 {
        self.get(id)
    }

    /// Model, strings and what belongs to the strings themselves silence the bass; everything else can change while it sounds.
    pub fn set_param(&mut self, id: ElectricBassParamId, value: f32) {
        use ElectricBassParamId as P;
        let (lo, hi, first) = id.range();
        let mut v = if value.is_finite() { clamp(value, lo, hi) } else { first };
        if matches!(id, P::Model | P::Strings | P::StringCount | P::Fretless) {
            v = floor_f32(v + 0.5);
        }
        if v == self.get(id) {
            return;
        }
        self.values[id as usize - 1] = v;
        match id {
            P::Model | P::Strings | P::StringCount | P::Fretless | P::FretBuzz | P::StringDamping | P::Inharmonicity | P::PitchGlide => {
                self.string_up()
            }
            P::BodyResonance => self.tune_body(),
            P::Pickup => self.blend(),
            P::Volume | P::Tone | P::Bass | P::Treble => self.circuit_stale = true,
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
        use ElectricBassParamId as P;
        self.profile = profile(Model::from_index(self.get(P::Model) as i32));
        let setup = Setup {
            strings: if self.get(P::Strings) >= 0.5 { StringSet::Flat } else { StringSet::Round },
            fretless: self.fretless(),
            damping: 0.55 + 1.5 * self.get(P::StringDamping),
            stiffness: 2.0 * self.get(P::Inharmonicity),
            buzz: self.get(P::FretBuzz),
        };
        for s in 0..STRING_COUNT {
            let (mut spec, roughness) = string_spec(self.profile, &setup, s);
            spec.elasticity *= 2.0 * self.get(P::PitchGlide);
            self.pickups.set_string(s, spec.mass_kg_per_m);
            self.players[s].refit(spec, roughness);
            self.players[s].prepare(self.sample_rate);
        }
        self.pickups.prepare(self.profile.pickups, self.sample_rate);
        self.tune_body();
        self.blend();
        self.reset();
    }

    pub fn reset(&mut self) {
        for p in &mut self.players {
            p.reset();
        }
        self.four.reset();
        self.five.reset();
        self.preamp.state = [0.0; 2];
        self.modes.reset();
        self.pickups.reset();
        self.gain = self.get(ElectricBassParamId::MasterGain);
        self.bridge_speed = 0.0;
        (self.palm_mute, self.let_ring, self.damper, self.pick_position) = (0.0, 0.0, 0.0, None);
        self.rng = Rng::new(SEED);
    }

    fn tune_body(&mut self) {
        self.modes.tune(&self.profile.modes, 2.0 * self.get(ElectricBassParamId::BodyResonance), self.sample_rate);
    }

    fn blend(&mut self) {
        let neck = if self.profile.pickups.len() > 1 { self.get(ElectricBassParamId::Pickup) } else { 0.0 };
        self.pickups.switch([1.0 - neck, neck, 0.0]);
        self.circuit_stale = true;
    }

    fn fretless(&self) -> bool {
        self.get(ElectricBassParamId::Fretless) >= 0.5
    }

    /// 4 or 5.
    pub fn string_count(&self) -> usize {
        self.get(ElectricBassParamId::StringCount) as usize
    }

    /// True while a string still moves.
    pub fn is_sounding(&self) -> bool {
        self.players.iter().any(|p| p.string.is_awake())
    }

    fn hands(&self) -> Hands {
        use ElectricBassParamId as P;
        let position = self.pick_position.unwrap_or(self.get(P::PluckPosition));
        Hands {
            force_n: 4.6,
            pluck_m: position * self.profile.scale_m,
            longest_pull_s: 0.008,
            // Over the last fret.
            slap_m: 0.285 * self.profile.scale_m,
            slap_pulls: false,
            slap_speed: 2.0,
            pop_n: 4.6,
            pick_hardness: self.get(P::PickHardness),
            pick_noise: self.get(P::PickNoise),
            finger_mix: self.get(P::FingerMix),
            fingertip: 1.0,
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
                let highest = if self.fretless() { SMOOTH_END } else { FRETS };
                let wanted = Note::string_pitch(pitch_semitones, articulation, harmonic_node);
                let (s, fret) = match string {
                    Some(n) if (1..=count as u8).contains(&n) => {
                        let s = n as usize - 1;
                        let fret = fret.unwrap_or(floor_f32(wanted - open[s] + 0.5) as i32).clamp(0, highest);
                        self.four.record_fret(s, fret);
                        self.five.record_fret(s, fret);
                        (s, fret)
                    }
                    _ => {
                        let same = |p: &StringPlayer<LEN>| p.event_id() == event_id && event_id != 0 && p.string.is_awake();
                        // A legato note goes on where its event sounds.
                        match self.players.iter().position(same).filter(|s| wanted >= open[*s] - 0.5 && wanted <= open[*s] + highest as f32 + 0.5) {
                            Some(s) => (s, floor_f32(wanted - open[s] + 0.5) as i32),
                            None => {
                                let busy = self.players.iter().enumerate().fold(0, |m, (s, p)| m | (p.is_busy() as u32) << s);
                                let [g, d, a, e, _] = open;
                                if count == 5 {
                                    self.five.choose_poly_fallback(wanted, &open, busy, highest)
                                } else {
                                    self.four.choose_poly_fallback(wanted, &[g, d, a, e], busy, highest)
                                }
                            }
                        }
                    }
                };
                // Without frets the finger stands where the pitch is.
                let stop = if self.fretless() && fret > 0 { clamp(wanted - open[s], 0.0, highest as f32) } else { fret as f32 };
                let note = Note { event_id, pitch: pitch_semitones, stop, velocity, articulation, direction: pick_direction, harmonic_node };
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
            // The tone control is on the bass, not on a string.
            PlayEvent::Brightness { value, .. } => self.set_param(ElectricBassParamId::Tone, value),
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
        if self.circuit_stale {
            self.pickups.wire(&self.profile.controls, self.get(ElectricBassParamId::Volume), self.get(ElectricBassParamId::Tone));
            self.preamp.set(self.get(ElectricBassParamId::Bass), self.get(ElectricBassParamId::Treble), self.sample_rate);
            self.circuit_stale = false;
        }
        let hands = self.hands();
        let master = self.get(ElectricBassParamId::MasterGain);
        let follow = 1.0 - plucked_string_core::math::exp_f32(-1.0 / (0.005 * self.sample_rate));

        self.pickups.begin_block();
        for (l, r) in out_l.iter_mut().zip(out_r.iter_mut()) {
            let mut force = 0.0;
            // The bridge moves little along the top.
            let bridge = [self.bridge_speed, 0.25 * self.bridge_speed];
            for (s, player) in self.players.iter_mut().enumerate() {
                let f = player.tick(bridge, &hands, &mut self.rng);
                if !player.string.is_awake() {
                    continue;
                }
                force += f[0] + 0.25 * f[1];
                self.pickups.listen(s, &player.string);
            }
            self.bridge_speed = self.modes.process(force);

            let voltage = self.pickups.process(0.0);
            let voltage = if self.profile.active { self.preamp.process(voltage) } else { voltage };
            self.gain += (master - self.gain) * follow;
            // `LEVEL` leaves room above a hard slap.
            const LEVEL: f32 = 0.09;
            let out = soft_ceil(voltage * self.gain * LEVEL);
            *l = out;
            *r = out;
        }
        if self.bridge_speed != 0.0 && abs_f32(self.bridge_speed) < 1e-9 && !self.is_sounding() {
            self.bridge_speed = 0.0;
            self.modes.reset();
        }
    }
}

impl Instrument for ElectricBassEngine {
    fn set(&mut self, id: u32, value: f32) {
        if let Some(id) = ElectricBassParamId::from_u32(id) {
            self.set_param(id, value);
        }
    }
    fn range(id: u32) -> Option<(f32, f32, f32)> {
        ElectricBassParamId::from_u32(id).map(ElectricBassParamId::range)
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
        Fretboard::new(&self.tuning[..self.string_count()], |_| FRETS)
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
    use plucked_string_core::math::midi_to_hz;
    use plucked_string_core::string_wg::{Articulation, PickDirection};
    use ElectricBassParamId as P;

    fn engine(model: Model, sr: f32) -> Box<ElectricBassEngine> {
        let mut e = Box::new(ElectricBassEngine::new(model));
        e.set_param(P::TuningDrift, 0.0);
        e.set_param(P::PickNoise, 0.0);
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

    fn run(e: &mut ElectricBassEngine, sec: f32) -> Vec<f32> {
        let mut out = vec![0.0; (sec * e.sample_rate) as usize];
        let mut other = [0.0; 128];
        for block in out.chunks_mut(128) {
            let n = block.len();
            e.process_block(block, &mut other[..n]);
            assert_eq!(block, &other[..n]);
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
        for (model, fretless) in [(Model::SplitCoil, 0.0), (Model::TwinSingle, 1.0), (Model::Active, 0.0)] {
            // Every string: open, in the middle and at the last fret.
            for (s, open) in STANDARD_TUNING.into_iter().enumerate() {
                for fret in [0.0, 7.0, 21.0] {
                    let mut e = engine(model, sr);
                    e.set_param(P::Fretless, fretless);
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
                    assert!(cents.abs() < 5.0, "{model:?} string {} fret {fret} at {sr}: {cents} cents", s + 1);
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
        for (model, fretless) in [(Model::SplitCoil, 0.0), (Model::TwinSingle, 1.0), (Model::Active, 0.0)] {
            let mut e = engine(model, sr);
            e.set_param(P::Fretless, fretless);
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
            let mut e = engine(Model::SplitCoil, 48_000.0);
            e.set_param(P::StringCount, count);
            e.handle_event(on(1, 23.0, 0.6, None));
            run(&mut e, 0.05);
            assert!(e.players[busy].is_busy(), "{count} strings");
        }
    }

    #[test]
    fn the_controls_change_the_sound() {
        let sound = |change: &[(P, f32)]| {
            let mut e = engine(Model::TwinSingle, 48_000.0);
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
            (P::Model, 0.0), (P::Model, 2.0), (P::Strings, 1.0), (P::StringCount, 4.0), (P::Fretless, 1.0), (P::Pickup, 0.0), (P::Pickup, 1.0),
            (P::Volume, 0.5), (P::Tone, 0.0), (P::PluckPosition, 0.1), (P::FingerMix, 0.0), (P::FretBuzz, 1.0), (P::StringDamping, 1.0),
            (P::Inharmonicity, 1.0), (P::PitchGlide, 1.0), (P::BodyResonance, 1.0), (P::MasterGain, 0.4),
        ] {
            let d = differ(&plain, &sound(&[(id, v)]));
            assert!(d > 0.01, "{id:?} {v}: {d}");
        }
        let active = sound(&[(P::Model, 2.0)]);
        for id in [P::Bass, P::Treble] {
            assert!(differ(&active, &sound(&[(P::Model, 2.0), (id, 0.6)])) > 0.05, "{id:?}");
            assert_eq!(differ(&plain, &sound(&[(id, 0.6)])), 0.0, "{id:?} without a preamplifier");
        }
        // The tone control takes the high partials. Two differences weigh them by the square of the frequency.
        assert!(high(&sound(&[(P::Tone, 0.0)])) < 0.6 * high(&plain));
    }

    fn high(x: &[f32]) -> f32 {
        rms(&x.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect::<Vec<_>>()) / rms(x)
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
                    assert!((0.2..1.6).contains(&ratio), "{model:?} string {string} {a:?}: {ratio}");
                }
                for a in [Articulation::Slap, Articulation::Pop] {
                    let (peak, late, bright) = sound(a, 0.0);
                    assert!((0.7..3.2).contains(&(peak / open)), "{model:?} string {string} {a:?}: {}", peak / open);
                    assert!((0.25..2.5).contains(&(late / ringing)), "{model:?} string {string} {a:?} rings: {}", late / ringing);
                    // The thumb works on the low strings, the finger pops the high ones.
                    assert!((a == Articulation::Slap) != (string >= 3) || bright > 1.5 * tone, "{model:?} string {string} {a:?}: {bright} {tone}");
                }
                let (peak, late, _) = sound(Articulation::PalmMute, 0.0);
                assert!((0.4..1.1).contains(&(peak / open)), "{model:?} string {string} palm: {}", peak / open);
                assert!(late / ringing < 0.35, "{model:?} string {string} palm rings on: {}", late / ringing);
            }
        }
    }

    /// Without frets a slide passes every pitch between, and quarter tones are where they were asked.
    #[test]
    fn a_fretless_slide_glides() {
        let steps = |fretless: f32| {
            let mut e = engine(Model::TwinSingle, 48_000.0);
            e.set_param(P::Fretless, fretless);
            e.handle_event(on(1, 40.0, 0.7, Some(3)));
            run(&mut e, 0.3);
            e.handle_event(play(1, 45.0, 0.7, Some(3), Articulation::Gliss));
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..200 {
                e.process_block(&mut [0.0; 32], &mut [0.0; 32]);
                seen.insert((e.players[2].stop_now() * 100.0).round() as i32);
            }
            assert_eq!(e.players[2].stop_now(), 12.0);
            seen.len()
        };
        assert!(steps(0.0) <= 6 && steps(1.0) >= 25, "{} {}", steps(0.0), steps(1.0));
    }
}
