//! Banjos: strings that are solved together with the bridge, a stretched head, the air in the pot, and the sound around it.
//! The output is dry stereo as from two microphones near the instrument; the room and effects belong to what follows.
#![cfg_attr(not(test), no_std)]

pub mod profile;

use core::mem::MaybeUninit;
use plucked_string_core::allocator::StringAllocator;
use plucked_string_core::drum_head::HEAD_MODES;
use plucked_string_core::dynamics::{soft_ceil, Shelf};
use plucked_string_core::event::PlayEvent;
use plucked_string_core::instrument::{Fretboard, Instrument};
use plucked_string_core::math::{clamp, exp2_f32, exp_f32, floor_f32, midi_to_hz, sqrt_f32, Rng};
use plucked_string_core::player::{Hands, Note, StringPlayer};
use plucked_string_core::sound_box::{detuning, BoxMode, SoundBoard};
use plucked_string_core::string_wg::Articulation;
use profile::{drum_head, string_spec, Model, Setup, StringSet, LAST_CAPO, STRING_COUNT};

/// Slots of a string: down to 94 Hz at 192 kHz.
const LEN: usize = 2048;
/// The body has four modes for each.
const BODY_LANES: usize = HEAD_MODES / 4;
/// The part of the force along the head that turns the bridge, and moves the head with it.
const ROCKING: f32 = 0.3;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum BanjoParamId {
    MasterGain = 1,
    /// See [`Model`].
    Model = 2,
    /// See [`StringSet`].
    Strings = 3,
    /// The fret it sits on. The short string goes up with the others.
    Capo = 4,
    /// 0 is a slack head, 0.5 the one of the model, 1 a tight one.
    HeadTension = 5,
    /// Weight that is clipped on the bridge: 1 is 10 g, for practice at night.
    Mute = 6,
    /// How far the microphones stand apart: 0 is mono.
    Width = 7,
    /// The highs of the output: 1 is 12 dB more.
    Tone = 8,
    /// From the bridge, as a part of the long strings.
    PluckPosition = 9,
    PickHardness = 10,
    PickNoise = 11,
    /// 0 plays with a pick or with picks on the fingers, 1 with the bare fingers.
    FingerMix = 12,
    /// Bare fingers: 0 plays with the flesh, 1 with the nail.
    Nail = 13,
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

impl BanjoParamId {
    pub const ALL: [Self; 23] = [
        Self::MasterGain, Self::Model, Self::Strings, Self::Capo, Self::HeadTension, Self::Mute, Self::Width, Self::Tone,
        Self::PluckPosition, Self::PickHardness, Self::PickNoise, Self::FingerMix, Self::Nail, Self::FretBuzz, Self::SqueakLevel,
        Self::StringDamping, Self::Inharmonicity, Self::PalmMuteDepth, Self::PitchGlide, Self::SympatheticLevel, Self::TuningDrift,
        Self::VibratoRate, Self::VibratoDepth,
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
            Self::Capo => (0.0, 7.0, 0.0),
            Self::HeadTension => (0.0, 1.0, 0.5),
            Self::Mute => (0.0, 1.0, 0.0),
            Self::Width => (0.0, 1.0, 0.6),
            Self::Tone => (-1.0, 1.0, 0.0),
            Self::PluckPosition => (0.03, 0.48, 0.15),
            Self::PickHardness => (0.0, 1.0, 0.7),
            Self::PickNoise => (0.0, 1.0, 0.25),
            Self::FingerMix => (0.0, 1.0, 0.0),
            Self::Nail => (0.0, 1.0, 0.6),
            Self::FretBuzz => (0.0, 1.0, 0.3),
            Self::SqueakLevel => (0.0, 1.0, 0.2),
            Self::StringDamping => (0.0, 1.0, 0.3),
            Self::Inharmonicity => (0.0, 1.0, 0.5),
            Self::PalmMuteDepth => (0.0, 1.0, 0.7),
            Self::PitchGlide => (0.0, 1.0, 0.5),
            Self::SympatheticLevel => (0.0, 1.0, 0.5),
            Self::TuningDrift => (0.0, 15.0, 1.0),
            Self::VibratoRate => (0.1, 12.0, 5.2),
            Self::VibratoDepth => (0.0, 100.0, 14.0),
        }
    }
}

/// Chance starts here again after each `reset`, so the same notes give the same sound.
const SEED: u64 = 0x5eed_ba27;

pub struct BanjoEngine {
    sample_rate: f32,
    values: [f32; BanjoParamId::ALL.len()],
    tuning: [f32; STRING_COUNT],
    players: [StringPlayer<LEN>; STRING_COUNT],
    allocator: StringAllocator<STRING_COUNT>,
    body: SoundBoard<BODY_LANES>,
    modes: [[BoxMode; 4]; BODY_LANES],
    /// The modes are to be computed again. That takes about a millisecond, so there are some samples in between.
    body_due: bool,
    since_tuned: u32,
    /// What the strings together set against the motion of the bridge.
    impedance: f32,
    shelf: Shelf,
    gain: f32,
    palm_mute: f32,
    let_ring: f32,
    damper: f32,
    pick_position: Option<f32>,
    rng: Rng,
}

impl BanjoEngine {
    pub fn new(model: Model) -> Self {
        let mut slot = MaybeUninit::uninit();
        Self::init(&mut slot, model);
        // SAFETY: `init` made it.
        unsafe { slot.assume_init() }
    }

    /// The same in memory of the caller. The engine is too large for a small stack, such as that of a plugin.
    pub fn init(slot: &mut MaybeUninit<Self>, model: Model) -> &mut Self {
        let mut values = [0.0; BanjoParamId::ALL.len()];
        for (v, id) in values.iter_mut().zip(BanjoParamId::ALL) {
            *v = id.range().2;
        }
        values[BanjoParamId::Model as usize - 1] = model as i32 as f32;
        let at = slot.as_mut_ptr();
        // SAFETY: `at` is valid for writes, and nothing is read before it is written.
        unsafe {
            (&raw mut (*at).sample_rate).write(48_000.0);
            (&raw mut (*at).values).write(values);
            (&raw mut (*at).tuning).write(*model.tuning());
            for s in 0..STRING_COUNT {
                let (spec, roughness) = string_spec(&Setup { model, strings: StringSet::Steel, capo: 0, damping: 1.0, stiffness: 1.0, buzz: 0.4 }, s);
                StringPlayer::init_at(&raw mut (*at).players[s], spec, roughness);
            }
            (&raw mut (*at).allocator).write(StringAllocator::new());
            (&raw mut (*at).body).write(SoundBoard::new());
            (&raw mut (*at).modes).write([[BoxMode::default(); 4]; BODY_LANES]);
            (&raw mut (*at).body_due).write(true);
            (&raw mut (*at).since_tuned).write(u32::MAX);
            (&raw mut (*at).impedance).write(0.0);
            (&raw mut (*at).shelf).write(Shelf::default());
            (&raw mut (*at).gain).write(0.0);
            (&raw mut (*at).palm_mute).write(0.0);
            (&raw mut (*at).let_ring).write(0.0);
            (&raw mut (*at).damper).write(0.0);
            (&raw mut (*at).pick_position).write(None);
            (&raw mut (*at).rng).write(Rng::new(SEED));
        }
        // SAFETY: every field is written; this list does not compile when one is missing.
        let e = unsafe { slot.assume_init_mut() };
        let Self { sample_rate: _, values: _, tuning: _, players: _, allocator: _, body: _, modes: _, body_due: _, since_tuned: _, impedance: _, shelf: _, gain: _, palm_mute: _, let_ring: _, damper: _, pick_position: _, rng: _ } = e;
        e.prepare(48_000.0);
        e
    }

    fn get(&self, id: BanjoParamId) -> f32 {
        self.values[id as usize - 1]
    }

    pub fn param(&self, id: BanjoParamId) -> f32 {
        self.get(id)
    }

    /// Model, strings and what belongs to the strings themselves silence the banjo; everything else can change while it sounds.
    pub fn set_param(&mut self, id: BanjoParamId, value: f32) {
        use BanjoParamId as P;
        let (lo, hi, first) = id.range();
        let mut v = if value.is_finite() { clamp(value, lo, hi) } else { first };
        if matches!(id, P::Model | P::Strings | P::Capo) {
            v = floor_f32(v + 0.5);
        }
        if v == self.get(id) {
            return;
        }
        self.values[id as usize - 1] = v;
        if id == P::Model {
            self.tuning = *self.model().tuning();
        }
        match id {
            P::Model | P::Strings | P::Capo | P::FretBuzz | P::StringDamping | P::Inharmonicity | P::PitchGlide => self.string_up(),
            P::HeadTension | P::Mute => self.body_due = true,
            P::Tone => self.shelf.set(v, self.sample_rate),
            _ => {}
        }
    }

    /// Pitches of the open strings 1 to 5 without a capo. A new model has its own again.
    pub fn set_tuning(&mut self, open_midi: [f32; STRING_COUNT]) {
        self.tuning = open_midi.map(|p| clamp(p, 45.0, 79.0));
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = clamp(sample_rate, 22_050.0, 192_000.0);
        self.string_up();
    }

    fn string_up(&mut self) {
        use BanjoParamId as P;
        let setup = Setup {
            model: self.model(),
            strings: if self.get(P::Strings) >= 0.5 { StringSet::Nylon } else { StringSet::Steel },
            capo: self.capo(),
            damping: 0.55 + 1.5 * self.get(P::StringDamping),
            stiffness: 2.0 * self.get(P::Inharmonicity),
            buzz: self.get(P::FretBuzz),
        };
        self.impedance = 0.0;
        for s in 0..STRING_COUNT {
            let (mut spec, roughness) = string_spec(&setup, s);
            spec.elasticity *= 2.0 * self.get(P::PitchGlide);
            self.players[s].refit(spec, roughness);
            self.players[s].prepare(self.sample_rate);
            if s < self.string_count() {
                self.impedance += (1.0 + ROCKING * ROCKING) * self.players[s].string.impedance();
            }
        }
        self.shelf.set(self.get(P::Tone), self.sample_rate);
        self.tune_body();
        self.since_tuned = u32::MAX;
        self.reset();
    }

    pub fn reset(&mut self) {
        for p in &mut self.players {
            p.reset();
        }
        self.allocator.reset();
        self.shelf.state = [0.0; 2];
        self.body.reset();
        self.gain = self.get(BanjoParamId::MasterGain);
        (self.palm_mute, self.let_ring, self.damper, self.pick_position) = (0.0, 0.0, 0.0, None);
        self.rng = Rng::new(SEED);
    }

    pub fn model(&self) -> Model {
        Model::from_index(self.get(BanjoParamId::Model) as i32)
    }

    /// 5, or 4 on the tenor.
    pub fn string_count(&self) -> usize {
        self.model().string_count()
    }

    fn capo(&self) -> i32 {
        (self.get(BanjoParamId::Capo) as i32).clamp(0, LAST_CAPO)
    }

    fn tune_body(&mut self) {
        let mut head = *drum_head(self.model());
        head.tension_n_per_m *= exp2_f32(1.4 * (self.get(BanjoParamId::HeadTension) - 0.5));
        head.mute_kg = 0.010 * self.get(BanjoParamId::Mute);
        if self.get(BanjoParamId::Strings) >= 0.5 {
            // Nylon gives way along its length, and pulls less.
            head.strings_n_per_m *= 0.5;
        }
        self.modes.as_flattened_mut().copy_from_slice(&head.modes());
        self.body.tune_modes(&self.modes, self.sample_rate);
        self.body_due = false;
        self.since_tuned = 0;
    }

    /// Follows a control that moves, 25 times a second.
    fn follow_controls(&mut self) {
        if self.body_due && self.since_tuned as f32 >= 0.04 * self.sample_rate {
            self.tune_body();
        }
    }

    /// True while a string still moves.
    pub fn is_sounding(&self) -> bool {
        self.players.iter().any(|p| p.string.is_awake())
    }

    fn hands(&self) -> Hands {
        use BanjoParamId as P;
        let position = self.pick_position.unwrap_or(self.get(P::PluckPosition));
        let scale = self.model().scale_m();
        Hands {
            // The strings are light and lie low.
            force_n: 1.6,
            pluck_m: position * scale,
            longest_pull_s: 0.003,
            // Over the last frets.
            slap_m: 0.42 * scale,
            // A slap snaps the string on the frets; a brush is the hand that falls on the strings.
            slap_pulls: true,
            slap_speed: 1.2,
            pop_n: 2.4,
            // Picks of metal on the fingers, or a stiff one: the string is off at once.
            pick_hardness: 0.5 + 0.5 * self.get(P::PickHardness),
            pick_noise: self.get(P::PickNoise),
            finger_mix: self.get(P::FingerMix),
            fingertip: 0.66 - 0.52 * self.get(P::Nail),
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
                self.follow_controls();
                let (model, capo, count) = (self.model(), self.capo(), self.string_count());
                let mut open = self.tuning.map(|p| p + capo as f32);
                if count < STRING_COUNT {
                    // No note is low enough for a string that is not there.
                    open[4] = 200.0;
                }
                let wanted = Note::string_pitch(pitch_semitones, articulation, harmonic_node);
                let (s, fret) = match string {
                    Some(n) if (1..=count as u8).contains(&n) => {
                        let s = n as usize - 1;
                        let fret = fret.unwrap_or(floor_f32(wanted - open[s] + 0.5) as i32).clamp(0, model.frets(s) - capo);
                        self.allocator.record_fret(s, fret);
                        (s, fret)
                    }
                    _ => {
                        let same = |p: &StringPlayer<LEN>| p.event_id() == event_id && event_id != 0 && p.string.is_awake();
                        // A legato note goes on where its event sounds.
                        match self.players.iter().position(same).filter(|s| wanted >= open[*s] - 0.5 && wanted <= open[*s] + (model.frets(*s) - capo) as f32 + 0.5) {
                            Some(s) => (s, floor_f32(wanted - open[s] + 0.5) as i32),
                            None => {
                                let mut busy = self.players.iter().enumerate().fold(0, |m, (s, p)| m | (p.is_busy() as u32) << s);
                                // The short string is hardly ever stopped: only its open note goes there.
                                if (wanted - open[4]).abs() > 0.5 {
                                    busy |= 1 << 4;
                                }
                                let (s, fret) = self.allocator.choose_poly_fallback(wanted, &open, busy, model.frets(0) - capo);
                                if s < count { (s, fret.min(model.frets(s) - capo)) } else { (0, model.frets(0) - capo) }
                            }
                        }
                    }
                };
                // The body gives way and pulls the notes near its resonances off pitch. The player tunes that away.
                let body = detuning(self.modes.as_flattened(), midi_to_hz(wanted), self.players[s].string.impedance(), true);
                let note = Note { event_id, pitch: pitch_semitones - body, stop: fret as f32, velocity, articulation, direction: pick_direction, harmonic_node };
                let mut hands = self.hands();
                // A finger lifts a string as high as it needs to snap back. The heavy ones, which move the bridge more, need less.
                let impedance = self.players[s].string.impedance();
                let tension = impedance * 2.0 * model.scale_m() * if s == 4 { 0.75 } else { 1.0 } * midi_to_hz(self.tuning[s]);
                hands.pop_n *= sqrt_f32(0.155 / impedance) * tension / 58.0;
                if matches!(articulation, Articulation::Hammer | Articulation::Pull) {
                    // Light strings, which a finger moves as far as heavy ones.
                    hands.force_n *= 2.0;
                }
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
                self.pick_position = Some(0.05 + 0.43 * clamp(value, 0.0, 1.0));
            }
            // The tone belongs to the instrument, not to a string.
            PlayEvent::Brightness { value, .. } => self.set_param(BanjoParamId::Tone, 2.0 * value - 1.0),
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
        use BanjoParamId as P;
        self.follow_controls();
        self.since_tuned = self.since_tuned.saturating_add(out_l.len() as u32);
        let hands = self.hands();
        let master = self.get(P::MasterGain);
        let follow = 1.0 - exp_f32(-1.0 / (0.005 * self.sample_rate));
        // `LEVEL` leaves room above a hard slap.
        const LEVEL: f32 = 0.23;
        let (width, count) = (0.5 * self.get(P::Width), self.string_count());

        for (l, r) in out_l.iter_mut().zip(out_r.iter_mut()) {
            let mut force = 0.0;
            for player in &mut self.players[..count] {
                let f = player.tick([0.0; 2], &hands, &mut self.rng);
                force += f[0] + ROCKING * f[1];
            }
            let (speed, [left, right]) = self.body.process(force, self.impedance);
            for player in &mut self.players[..count] {
                player.string.move_bridge([speed, ROCKING * speed]);
            }
            self.gain += (master - self.gain) * follow;
            let (middle, side) = (0.5 * LEVEL * (left + right), LEVEL * width * (left - right));
            *l = soft_ceil(self.shelf.process(0, middle + side) * self.gain);
            *r = soft_ceil(self.shelf.process(1, middle - side) * self.gain);
        }
        if !self.is_sounding() && self.body.is_still() {
            self.body.reset();
        }
    }
}

impl Instrument for BanjoEngine {
    fn set(&mut self, id: u32, value: f32) {
        if let Some(id) = BanjoParamId::from_u32(id) {
            self.set_param(id, value);
        }
    }
    fn range(id: u32) -> Option<(f32, f32, f32)> {
        BanjoParamId::from_u32(id).map(BanjoParamId::range)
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
    // The short string is not fretted in a chord.
    fn fretboard(&self) -> Fretboard {
        Fretboard::new(&self.tuning.map(|p| p + self.capo() as f32)[..self.string_count()], |s| if s == 4 { 0 } else { self.model().frets(s) - self.capo() })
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
    use plucked_string_core::string_wg::PickDirection;
    use BanjoParamId as P;

    fn engine(model: Model, sr: f32) -> Box<BanjoEngine> {
        let mut e = Box::new(BanjoEngine::new(model));
        e.set_param(P::TuningDrift, 0.0);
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

    fn run(e: &mut BanjoEngine, sec: f32) -> Vec<f32> {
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

    /// Size and phase of a partial.
    fn partial(x: &[f32], f: f64, sr: f64) -> (f64, f64) {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, v) in x.iter().enumerate() {
            let win = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / x.len() as f64).cos();
            let w = std::f64::consts::TAU * f * n as f64 / sr;
            re += win * *v as f64 * w.cos();
            im -= win * *v as f64 * w.sin();
        }
        (re.hypot(im), im.atan2(re))
    }

    fn check_range(sr: f32) {
        for model in Model::ALL {
            // Every string: open, in the middle and at the last fret.
            for s in 0..model.string_count() {
                let open = model.tuning()[s];
                for fret in [0.0, 5.0, 7.0, 12.0, model.frets(s) as f32] {
                    let mut e = engine(model, sr);
                    let f = midi_to_hz(open + fret) as f64;
                    e.handle_event(on(1, open + fret, 0.2, Some(s as u8 + 1)));
                    run(&mut e, 0.4);
                    let hop = (0.1 * sr as f64 * f).floor() / f;
                    let n = (0.4 * sr) as usize;
                    let x = run(&mut e, 0.55);
                    let shift = hop.round() as usize;
                    // The head may swallow the fundamental: each of the first partials counts by its power.
                    let (mut sum, mut power) = (0.0, 0.0);
                    for f in [f, 2.0 * f, 3.0 * f, 4.0 * f] {
                        let ((size, late), (_, early)) = (partial(&x[shift..shift + n], f, sr as f64), partial(&x[..n], f, sr as f64));
                        let turned = late - early - std::f64::consts::TAU * f * shift as f64 / sr as f64;
                        let turned = (turned / std::f64::consts::TAU + 0.5).rem_euclid(1.0) - 0.5;
                        sum += size * size * 1200.0 * (1.0 + turned * sr as f64 / shift as f64 / f).log2();
                        power += size * size;
                    }
                    let cents = sum / power;
                    // On a resonance of the head the pitch wavers, as the swing towards the head dies first.
                    let limit = 20.0;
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
                for (s, open) in model.tuning().iter().enumerate().take(model.string_count()) {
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

    /// Only its open note goes to the short string, and the tenor has none.
    #[test]
    fn notes_find_their_strings() {
        for (model, capo, pitch, string) in [
            (Model::Resonator, 0.0, 67.0, 4), (Model::Resonator, 0.0, 69.0, 0), (Model::Resonator, 0.0, 50.0, 3), (Model::Resonator, 2.0, 69.0, 4),
            (Model::Resonator, 2.0, 52.0, 3), (Model::Tenor, 0.0, 67.0, 1), (Model::Tenor, 0.0, 48.0, 3), (Model::Tenor, 0.0, 76.0, 0),
        ] {
            let mut e = engine(model, 48_000.0);
            e.set_param(P::Capo, capo);
            e.handle_event(on(1, pitch, 0.6, None));
            run(&mut e, 0.05);
            assert!(e.players[string].is_busy(), "{model:?} {capo} {pitch}");
        }
    }

    /// The pitch of an event is the one that sounds, with a capo too. `fret` counts from the capo.
    #[test]
    fn the_capo_keeps_the_pitch() {
        for (s, fret) in [(4usize, 0), (0, 3), (3, 5)] {
            let mut e = engine(Model::Resonator, 48_000.0);
            e.set_param(P::Capo, 4.0);
            let pitch = Model::Resonator.tuning()[s] + 4.0 + fret as f32;
            e.handle_event(PlayEvent::NoteOn { event_id: 1, pitch_semitones: pitch, velocity: 0.5, articulation: Articulation::Normal,
                string: Some(s as u8 + 1), fret: Some(fret), pick_direction: PickDirection::Down, harmonic_node: 0 });
            run(&mut e, 0.1);
            let x = run(&mut e, 0.4);
            let exact = |f: f64| {
                let p = |q: f64| x.iter().enumerate().fold(0.0, |a, (n, v)| a + *v as f64 * (std::f64::consts::TAU * (f * n as f64 / 48_000.0 + q)).cos());
                p(0.0).hypot(p(0.25))
            };
            // The head pulls a note some cents off, which is more than the width of one line of this spectrum.
            let level = |f: f64| (-3..=3).map(|c| exact(f * 2f64.powf(c as f64 / 120.0))).fold(0.0, f64::max);
            let f = midi_to_hz(pitch) as f64;
            assert!([0.89, 0.944, 1.059, 1.12].iter().all(|r| level(f) + level(2.0 * f) > 3.0 * (level(r * f) + level(2.0 * r * f))), "{s} {fret}");
        }
    }

    /// The hand falls on the strings: a short sound without a pitch.
    #[test]
    fn the_chunk_is_short() {
        for model in Model::ALL {
            for (s, open) in model.tuning().iter().enumerate().take(model.string_count()) {
                let mut e = engine(model, 48_000.0);
                e.handle_event(play(1, *open, 0.8, Some(s as u8 + 1), Articulation::Brush));
                let x = run(&mut e, 0.5);
                assert!(rms(&x[..2400]) > 0.002, "{model:?} {s}: {}", rms(&x[..2400]));
                assert!(rms(&x[14_400..]) < 0.03 * rms(&x[..2400]), "{model:?} {s}: {} {}", rms(&x[14_400..]), rms(&x[..2400]));
            }
        }
    }

    #[test]
    fn the_controls_change_the_sound() {
        let sound = |change: &[(P, f32)]| {
            let mut e = engine(Model::OpenBack, 48_000.0);
            for (id, v) in change {
                e.set_param(*id, *v);
            }
            for (s, open) in e.model().tuning().iter().enumerate().take(e.string_count()) {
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
            (P::Model, 0.0), (P::Model, 2.0), (P::Strings, 1.0), (P::Capo, 2.0), (P::HeadTension, 0.0), (P::HeadTension, 1.0), (P::Mute, 1.0),
            (P::Width, 0.0), (P::Tone, -1.0), (P::Tone, 1.0), (P::PluckPosition, 0.3), (P::PickHardness, 0.0), (P::PickNoise, 1.0),
            (P::FingerMix, 1.0), (P::FretBuzz, 1.0), (P::StringDamping, 1.0), (P::Inharmonicity, 1.0), (P::PitchGlide, 1.0), (P::MasterGain, 0.4),
        ] {
            let d = differ(&plain, &sound(&[(id, v)]));
            assert!(d > 0.003, "{id:?} {v}: {d}");
        }
        assert!(high(&sound(&[(P::Tone, -1.0)])) < 0.7 * high(&sound(&[(P::Tone, 1.0)])));
        assert!(high(&sound(&[(P::FingerMix, 1.0), (P::Nail, 1.0)])[..4800]) > high(&sound(&[(P::FingerMix, 1.0), (P::Nail, 0.0)])[..4800]));
        // Nylon loses its highs first, and a weight on the bridge keeps the sound in.
        let kept = |x: &[f32]| high(&x[12_000..]) * rms(&x[12_000..]) / (high(&x[..4800]) * rms(&x[..4800]));
        assert!(kept(&sound(&[(P::Strings, 1.0)])) < kept(&plain));
        let muted = sound(&[(P::Mute, 1.0)]);
        assert!(rms(&muted) < 0.7 * rms(&plain) && high(&muted) < 0.8 * high(&plain), "{} {}", rms(&muted) / rms(&plain), high(&muted) / high(&plain));
    }

    fn high(x: &[f32]) -> f32 {
        rms(&x.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect::<Vec<_>>()) / rms(x)
    }

    /// Slaps and pops are bright and stand out, but no technique jumps out of the mix or gets lost.
    #[test]
    fn articulations_keep_their_place() {
        for model in Model::ALL {
            for (string, fret) in [(1u8, 5.0), (2, 3.0), (3, 4.0), (4, 2.0)] {
                let sound = |articulation, up: f32| {
                    let mut e = engine(model, 48_000.0);
                    let pitch = model.tuning()[string as usize - 1] + fret;
                    if up != 0.0 {
                        e.handle_event(on(1, pitch - up, 0.7, Some(string)));
                        run(&mut e, 0.12);
                    }
                    e.handle_event(play(2, pitch, 0.7, Some(string), articulation));
                    let x = run(&mut e, 0.6);
                    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                    (peak, rms(&x[19_200..]), high(&x[..4800]))
                };
                let (open, ringing, tone) = sound(Articulation::Normal, 0.0);
                for (a, up) in [(Articulation::Hammer, 2.0), (Articulation::Pull, -2.0), (Articulation::Slide, 2.0)] {
                    let ratio = sound(a, up).0 / open;
                    // The first note may be on a resonance of the head and the second beside it, and a finger may meet a low string at the
                    // height of its swing.
                    assert!((0.12..2.8).contains(&ratio), "{model:?} string {string} {a:?}: {ratio}");
                }
                let (peak, late, bright) = sound(Articulation::Slap, 0.0);
                assert!((0.5..4.0).contains(&(peak / open)), "{model:?} string {string} slap: {}", peak / open);
                assert!((0.15..4.5).contains(&(late / ringing)), "{model:?} string {string} slap rings: {}", late / ringing);
                assert!(bright > 0.9 * tone, "{model:?} string {string} slap: {bright} {tone}");
                let (peak, late, _) = sound(Articulation::PalmMute, 0.0);
                assert!((0.4..1.1).contains(&(peak / open)), "{model:?} string {string} palm: {}", peak / open);
                assert!(late / ringing < 0.35, "{model:?} string {string} palm rings on: {}", late / ringing);
            }
        }
    }
}
