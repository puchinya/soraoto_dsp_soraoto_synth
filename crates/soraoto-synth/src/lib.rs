//! Soraoto Synth: a polyphonic instrument. Its voices are two morphing wavetable oscillators with a sub-oscillator and noise,
//! one of the physical models of `soraoto-synth-physical`, or the hammers of the concert grand of `soraoto-synth-grand-piano`. The guitar of
//! `soraoto-synth-acoustic-guitar` and the instruments of `soraoto-synth-fretted` and `soraoto-synth-instruments` have players of their own
//! instead of voices.
#![cfg_attr(target_arch = "wasm32", no_std)]
mod output;
mod patch;
mod tables;
mod voice;

use index as p;
use output::{guard, Chorus, ChorusSettings, Decimator};
use patch::{Patch, Source, Values as Plain};
use soraoto_dsp::{math::sine_turns_x4, rng::Noise, simd::F32x4, svf};
use soraoto_synth_acoustic_guitar::{AcousticGuitar, PARAMS as GUITAR_PARAMS};
use soraoto_synth_fretted::{Fretted, Kind, StrumParams};
use soraoto_synth_instruments::{Family, Player};
use soraoto_synth_grand_piano::{key_of, GrandPiano, Settings, KEYS};
use soraoto_synth_physical::Pluck;
use soraoto_plugin_sdk::{export_plugin, include_metadata, Audio, Buffer, Change, Config, Event, Heap, Metadata, Plugin, Values};
use tables::Tables;
use voice::{soften, Shared, Voice};

include_metadata!();
export_plugin!(SoraotoSynth);

const OUT: u32 = 2;
const VOICES: usize = 32;
const SEED: u32 = 0x7f4a_7c15;

/// A key that is down, for the mono modes.
#[derive(Copy, Clone)]
struct Held {
    id: u64,
    pitch: f32,
    velocity: f32,
}

struct Synth {
    rate: f32,
    tables: Tables,
    voices: [Voice; VOICES],
    /// One delay line for the string of each voice.
    strings: Buffer<f32>,
    string_len: usize,
    /// The concert grand, a single one. Building it takes many milliseconds, so that waits until it is selected.
    piano: Buffer<GrandPiano>,
    piano_built: bool,
    /// The acoustic guitar, a single one. It is built when it is selected.
    guitar: Buffer<AcousticGuitar>,
    guitar_built: bool,
    /// One of the other fretted instruments. It is built when it is selected.
    fretted: Buffer<Fretted>,
    /// Strings, winds, reeds, bars and singers: one family of them at a time. It is built when it is selected.
    player: Buffer<Player>,
    /// The filter behind the electric ones.
    tone: svf::Svf,
    offline: bool,
    /// One bit per sounding voice.
    active: u32,
    /// In the order they were pressed.
    held: [Held; VOICES],
    held_count: usize,
    noise: Noise,
    smooth_noise: f32,
    lfo: [f32; 2],
    /// Smoothed cutoff and output level. None: take the values of the parameters.
    smooth: Option<[f32; 2]>,
    decimators: [Decimator; 2],
    chorus: Chorus,
}

pub struct SoraotoSynth {
    values: Values<{ p::COUNT }>,
    patch: Option<Patch>,
    synth: Synth,
}

/// Gain of each engine model, in the order of `engine_model`: with the default values every model is as loud as the
/// specification asks. Measured with `cargo run --release -p soraoto-synth --example render -- --quiet --models`.
#[rustfmt::skip]
const LEVELS: [f32; 27] = [
    1.52, // wavetable
    3.75, // pluck
    2.32, // tine
    3.03, // bowed
    1.54, // flute
    2.45, // reed
    2.17, // brass
    2.05, // vocal
    4.18, // concert_grand
    1.45, // acoustic_guitar
    2.32, // electric_guitar
    2.23, // electric_bass
    1.51, // acoustic_bass
    1.23, // upright_bass
    3.76, // ukulele
    3.67, // mandolin
    2.47, // twelve_string
    3.13, // banjo
    // These have a level for each instrument in their own crate.
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
];

/// The value of `engine_model` for the concert grand.
const PIANO: f32 = 8.0;
/// The one for the acoustic guitar.
const GUITAR: f32 = 9.0;
/// The one for the first of `Kind::ALL`. The others follow.
const FRETTED: f32 = 10.0;
/// Where the settings of each of them begin. They stand in one row, in the order it wants them.
const FRETTED_ROWS: [usize; Kind::ALL.len()] = [p::ELECTRIC_GUITAR_MODEL, p::ELECTRIC_BASS_MODEL, p::ACOUSTIC_BASS_MODEL, p::UPRIGHT_BASS_MODEL, p::UKULELE_MODEL, p::MANDOLIN_MODEL, p::TWELVE_STRING_MODEL, p::BANJO_MODEL];

/// The value for the first of `Family::ALL`. The others follow.
const FAMILIES: f32 = FRETTED + Kind::ALL.len() as f32;
/// Where the settings of each of them begin. They stand in one row, in the order it wants them.
const FAMILY_ROWS: [usize; Family::ALL.len()] = [p::SOLO_STRINGS_MODEL, p::STRING_SECTION_TECHNIQUE, p::WOODWIND_MODEL, p::ORCHESTRAL_BRASS_MODEL, p::PIPE_ORGAN_PRINCIPAL_8, p::FREE_REED_MODEL, p::PLUCKED_STRING_MODEL, p::CHROMATIC_PERCUSSION_MODEL, p::SINGER_MODEL];

fn family(model: f32) -> Option<Family> {
    if model < FAMILIES { None } else { Family::ALL.get((model - FAMILIES) as usize).copied() }
}

fn family_settings(family: Family, v: &Plain) -> &[f32] {
    &v[FAMILY_ROWS[family as usize]..][..family.params()]
}

fn fretted_kind(model: f32) -> Option<Kind> {
    if model < FRETTED { None } else { Kind::ALL.get((model - FRETTED) as usize).copied() }
}

/// Long enough for the highest oversampling.
fn string_len(config: &Config) -> usize {
    Pluck::len(config.sample_rate * 4.0)
}

fn on(value: f32) -> bool {
    value >= 0.5
}

/// Positions of the bits that are set.
fn bits(mut mask: u32) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        let i = mask.trailing_zeros();
        mask &= mask.wrapping_sub(1);
        (i < 32).then_some(i as usize)
    })
}

/// Bends loud sounds, and leaves quiet ones alone.
#[inline(always)]
fn saturate(x: F32x4, amount: f32) -> F32x4 {
    if amount <= 0.0001 {
        return x;
    }
    let drive = F32x4::splat(1.0 + amount * 5.0);
    x + (soften(x * drive) / drive - x) * F32x4::splat(amount)
}

impl Synth {
    /// How many voices the settings allow. The dynamic limit is lower for sounds that cost more.
    fn voice_limit(v: &Plain) -> usize {
        let limit = v[p::POLYPHONY_LIMIT] as usize;
        if !on(v[p::DYNAMIC_VOICE_LIMIT]) {
            return limit;
        }
        let source = if v[p::ENGINE_MODEL] == 0.0 { 1.0 + 0.12 * (v[p::UNISON_VOICES] - 1.0) } else if v[p::ENGINE_MODEL] == PIANO { 2.0 } else { 1.45 };
        let cost = source * [1.0, 1.35, 1.85][v[p::OVERSAMPLE] as usize];
        limit.min(((VOICES as f32 * v[p::CPU_BUDGET] / cost + 0.5) as usize).clamp(4, VOICES))
    }

    /// Oversampling as a power of two. The adaptive one is lower for many voices, but not for harsh sounds.
    #[inline(always)]
    fn oversampling(&self, v: &Plain) -> usize {
        let wanted = v[p::OVERSAMPLE] as usize;
        if !on(v[p::ADAPTIVE_QUALITY]) || wanted == 0 || v[p::ENGINE_MODEL] != 0.0 {
            return wanted;
        }
        let (budget, active) = (v[p::CPU_BUDGET], self.active.count_ones());
        let harsh = |fm, resonance, saturation| v[p::FM_AMOUNT] > fm || v[p::FILTER_RESONANCE] > resonance || v[p::SATURATION] > saturation;
        if active >= 26 && budget < 0.45 && !harsh(0.18, 0.55, 0.18) {
            0
        } else if (v[p::UNISON_VOICES] >= 6.0 && budget < 0.88) || (active >= 18 && budget < 0.82) || (active >= 26 && budget < 0.95) {
            1
        } else {
            wanted
        }
    }

    fn start(&mut self, slot: usize, key: Held, v: &Plain) {
        let sounding = self.active & 1 << slot != 0;
        self.active |= 1 << slot;
        self.voices[slot].start(key.id, key.pitch, key.velocity, sounding, v, &mut self.noise);
        self.excite(slot, v);
    }

    /// Plucks or strikes the string of a voice.
    fn excite(&mut self, slot: usize, v: &Plain) {
        if v[p::ENGINE_MODEL] == PIANO {
            let (key, velocity) = self.voices[slot].hammer(v);
            self.set_piano(v);
            self.piano[0].strike(key, velocity, v[p::PIANO_HAMMER_HARDNESS]);
        }
        if let Source::String(string) = Source::new(v, self.rate * (1 << self.oversampling(v)) as f32) {
            self.voices[slot].pluck(&string, &mut self.strings[slot * self.string_len..][..self.string_len], &mut self.noise);
        }
    }

    /// In a mono mode: moves the sounding voice to another key.
    fn change_key(&mut self, slot: usize, key: Held, v: &Plain) {
        if v[p::VOICE_MODE] == 1.0 || on(v[p::LEGATO_RETRIGGER]) {
            self.start(slot, key, v);
        } else {
            self.voices[slot].retarget(key.id, key.pitch, key.velocity);
            self.excite(slot, v);
        }
    }

    fn build_piano(&mut self) {
        self.piano[0].init(self.rate as f64, self.offline);
        self.piano_built = true;
    }

    /// The guitar takes over from the voices, or they from it.
    fn change_model(&mut self, v: &Plain) {
        let model = v[p::ENGINE_MODEL];
        if model >= GUITAR {
            (self.active, self.held_count) = (0, 0);
            self.decimators = [Decimator::new(), Decimator::new()];
        }
        self.tone = svf::Svf::default();
        self.fretted[0].reset();
        if let Some(kind) = fretted_kind(model) {
            self.fretted[0].select(kind, self.rate);
        }
        self.player[0].rest();
        if let Some(family) = family(model) {
            self.player[0].select(family, family_settings(family, v), self.rate);
        }
        if model == GUITAR {
            if !self.guitar_built {
                self.guitar[0].init(self.rate);
                self.guitar_built = true;
            }
        } else if self.guitar_built && !self.guitar[0].silent() {
            self.guitar[0].reset();
        }
        if model == PIANO && !self.piano_built {
            self.build_piano();
        }
    }

    /// The settings of the guitar stand in one row, in the order it wants them.
    fn set_guitar(&mut self, v: &Plain) {
        if let Some(settings) = v[p::GUITAR_MODEL..].first_chunk::<GUITAR_PARAMS>() {
            self.guitar[0].set(settings);
        }
    }

    /// The guitar for a stretch of samples, up to the chorus.
    fn play_guitar(&mut self, v: &Plain, left: &mut [f32], right: &mut [f32]) {
        self.set_guitar(v);
        self.guitar[0].process(left, right);
        for (l, r) in left.iter_mut().zip(right) {
            let [_, gain] = self.follow(v);
            let [x, y, ..] = saturate(F32x4::new([*l, *r, 0.0, 0.0]), v[p::SATURATION]).to_array();
            [*l, *r] = self.finish([x, y], v, gain);
        }
    }

    /// The same for the other fretted instruments. The electric ones go through the filter.
    fn play_fretted(&mut self, kind: Kind, v: &Plain, left: &mut [f32], right: &mut [f32]) {
        let strum = StrumParams {
            strum_speed: v[p::GUITAR_STRUM_SPEED],
            strum_tempo_sync: v[p::GUITAR_STRUM_TEMPO_SYNC],
            strum_vel_speed: v[p::GUITAR_STRUM_VEL_SPEED],
            strum_curve: v[p::GUITAR_STRUM_CURVE],
            strum_up_strings: v[p::GUITAR_STRUM_UP_STRINGS] as u8,
            strum_humanize: v[p::GUITAR_STRUM_HUMANIZE],
            chord_change_gap: v[p::GUITAR_CHORD_CHANGE_GAP],
        };
        let slap = kind == Kind::ElectricBass && on(v[p::ELECTRIC_BASS_SLAP]);
        self.fretted[0].set(&v[FRETTED_ROWS[kind as usize]..][..kind.params() - 1], strum, slap);
        self.fretted[0].process(left, right);
        // An open lowpass lets everything through.
        let filtered = matches!(kind, Kind::ElectricGuitar | Kind::ElectricBass) && !(v[p::FILTER_MODE] == 0.0 && v[p::FILTER_CUTOFF] >= 20_000.0);
        let quiet = filtered && self.fretted[0].silent();
        let mut tuning = None;
        for (i, (l, r)) in left.iter_mut().zip(right).enumerate() {
            let [cutoff, gain] = self.follow(v);
            let mut x = F32x4::new([*l, *r, 0.0, 0.0]);
            if filtered {
                if i % 16 == 0 {
                    tuning = None;
                }
                let t = tuning.get_or_insert_with(|| svf::Tuning::new(cutoff, svf::FLAT * (1.0 - v[p::FILTER_RESONANCE]), self.rate));
                let [low, band, high] = self.tone.run(t, x);
                x = match v[p::FILTER_MODE] {
                    1.0 => band,
                    2.0 => high,
                    _ => low,
                };
            }
            let [x, y, ..] = saturate(x, v[p::SATURATION]).to_array();
            [*l, *r] = self.finish([x, y], v, gain);
        }
        if quiet && self.tone.peak() < 1e-6 {
            self.tone = svf::Svf::default();
        }
    }

    /// The same for the strings, winds, reeds, bars and singers.
    fn play_family(&mut self, family: Family, v: &Plain, left: &mut [f32], right: &mut [f32]) {
        self.player[0].set(family_settings(family, v), on(v[p::SUSTAIN_PEDAL]));
        self.player[0].process(left, right);
        for (l, r) in left.iter_mut().zip(right) {
            let [_, gain] = self.follow(v);
            let [x, y, ..] = saturate(F32x4::new([*l, *r, 0.0, 0.0]), v[p::SATURATION]).to_array();
            [*l, *r] = self.finish([x, y], v, gain);
        }
    }

    fn set_piano(&mut self, v: &Plain) {
        self.piano[0].set(Settings {
            damping: v[p::PIANO_STRING_DAMPING] as f64,
            sympathetic: v[p::PIANO_SYMPATHETIC] as f64,
            inharmonicity: v[p::PIANO_INHARMONICITY] as f64,
            unison: v[p::PIANO_STRING_UNISON] as f64,
            size: v[p::PIANO_SOUNDBOARD_SIZE] as f64,
        });
    }

    /// What applies to the piano for the next `frames`: settings, pedals and the keys that are down.
    fn prepare_piano(&mut self, frames: usize, v: &Plain) {
        if v[p::ENGINE_MODEL] != PIANO {
            if self.piano_built {
                self.piano[0].silence();
            }
            return;
        }
        self.set_piano(v);
        self.piano[0].set_oversampling(v[p::OVERSAMPLE] as usize);
        let bit = |pitch: f32| 1u128 << key_of(pitch);
        let owned = bits(self.active).filter_map(|i| self.voices[i].held_key()).fold(0, |keys, pitch| keys | bit(pitch));
        let down = self.held[..self.held_count].iter().fold(owned, |keys, h| keys | bit(h.pitch));
        let undamped = if on(v[p::SUSTAIN_PEDAL]) { (1 << KEYS) - 1 } else { down };
        self.piano[0].hold(undamped, owned, frames as f32 / self.rate);
    }

    fn note_on(&mut self, key: Held, v: &Plain) {
        self.lift(key.id);
        if self.held_count == VOICES {
            self.held.copy_within(1.., 0);
            self.held_count -= 1;
        }
        self.held[self.held_count] = key;
        self.held_count += 1;
        if v[p::VOICE_MODE] != 0.0 {
            let Some(slot) = bits(self.active).next() else { return self.start(0, key, v) };
            bits(self.active & !(1 << slot)).for_each(|i| self.voices[i].release());
            return self.change_key(slot, key, v);
        }
        let limit = Self::voice_limit(v);
        let least = (1..limit).fold(0, |a, b| if self.voices[b].importance() < self.voices[a].importance() { b } else { a });
        let free = (!self.active).trailing_zeros() as usize;
        self.start(if free < limit { free } else { least }, key, v);
    }

    fn lift(&mut self, id: u64) {
        if let Some(at) = self.held[..self.held_count].iter().position(|h| h.id == id) {
            self.held.copy_within(at + 1..self.held_count, at);
            self.held_count -= 1;
        }
    }

    /// The held key that sounds in a mono mode.
    fn chosen(&self, priority: f32) -> Option<Held> {
        self.held[..self.held_count].iter().copied().reduce(|a, b| match priority {
            1.0 if b.pitch >= a.pitch => a,
            2.0 if b.pitch <= a.pitch => a,
            _ => b,
        })
    }

    fn note_off(&mut self, id: u64, v: &Plain) {
        self.lift(id);
        for i in bits(self.active) {
            if self.voices[i].id != id {
                continue;
            }
            self.voices[i].key_down = false;
            if v[p::VOICE_MODE] != 0.0 {
                if let Some(next) = self.chosen(v[p::NOTE_PRIORITY]) {
                    return self.change_key(i, next, v);
                }
            }
            if !on(v[p::SUSTAIN_PEDAL]) && !self.voices[i].sostenuto {
                self.voices[i].release();
            }
        }
    }

    fn sustain(&mut self, down: bool) {
        if !down {
            for i in bits(self.active) {
                if !self.voices[i].key_down && !self.voices[i].sostenuto {
                    self.voices[i].release();
                }
            }
        }
    }

    fn sostenuto(&mut self, down: bool, sustain: bool) {
        self.voices.iter_mut().for_each(|x| x.sostenuto = down && x.key_down);
        self.sustain(down || sustain);
    }

    fn reset(&mut self) {
        self.voices = [Voice::idle(); VOICES];
        (self.active, self.held_count, self.noise, self.smooth_noise, self.lfo, self.smooth) = (0, 0, Noise(SEED), 0.0, [0.0; 2], None);
        self.decimators = [Decimator::new(), Decimator::new()];
        self.chorus.reset();
        if self.piano_built {
            self.build_piano();
        }
        if self.guitar_built {
            self.guitar[0].reset();
        }
        self.fretted[0].reset();
        self.player[0].reset();
        self.tone = svf::Svf::default();
    }

    /// The strings and the board of the piano.
    #[inline(always)]
    fn board(&mut self, v: &Plain) -> F32x4 {
        /// The model was fitted with the output level, output width and stereo width of the preset.
        const LEVEL: f32 = 0.48 / 0.65;
        const WIDTH: f32 = LEVEL / (1.7 * 0.95);
        let [l, r] = self.piano[0].next();
        let mix = v[p::PIANO_SOUNDBOARD_MIX];
        let mid = 0.5 * (l + r) * mix * LEVEL;
        let side = 0.5 * (l - r) * mix * WIDTH * v[p::PIANO_STEREO_WIDTH];
        F32x4::new([mid + side, mid - side, 0.0, 0.0])
    }

    /// All voices at one instant of the oversampled time.
    #[inline(always)]
    fn voices(&mut self, v: &Plain, patch: &Patch, cutoff: f32) -> F32x4 {
        let [a, b, ..] = sine_turns_x4(F32x4::new([self.lfo[0], self.lfo[1], 0.0, 0.0])).to_array();
        for (phase, hz) in self.lfo.iter_mut().zip(patch.lfo_steps) {
            *phase += hz / patch.rate;
            *phase -= if *phase >= 1.0 { 1.0 } else { 0.0 };
        }
        let mut shared = Shared { values: v, patch, tables: &self.tables, cutoff, lfo: [a, b], piano: &self.piano[0], noise: &mut self.noise, smooth_noise: &mut self.smooth_noise };
        let mut sum = F32x4::splat(0.0);
        for i in bits(self.active) {
            match self.voices[i].next(&mut shared, &mut self.strings[i * self.string_len..][..self.string_len]) {
                Some(x) => sum = sum + x,
                None => self.active &= !(1 << i),
            }
        }
        if let Source::Piano = patch.source {
            sum = sum + self.board(v);
        }
        saturate(sum, v[p::SATURATION])
    }

    /// The smoothed cutoff and output level, one step further.
    #[inline(always)]
    fn follow(&mut self, v: &Plain) -> [f32; 2] {
        let smooth = self.smooth.get_or_insert([v[p::FILTER_CUTOFF], v[p::MASTER_GAIN]]);
        smooth[0] += (v[p::FILTER_CUTOFF] - smooth[0]) * 0.012;
        smooth[1] += (v[p::MASTER_GAIN] - smooth[1]) * 0.008;
        *smooth
    }

    /// Chorus, width and level.
    #[inline(always)]
    fn finish(&mut self, x: [f32; 2], v: &Plain, gain: f32) -> [f32; 2] {
        let gain = gain * LEVELS[v[p::ENGINE_MODEL] as usize];
        let chorus = ChorusSettings { mix: v[p::CHORUS_MIX], rate: v[p::CHORUS_RATE], depth: v[p::CHORUS_DEPTH], feedback: v[p::CHORUS_FEEDBACK] };
        let [l, r] = self.chorus.next(x, &chorus);
        let (mid, side) = ((l + r) * 0.5, (l - r) * 0.5 * v[p::OUTPUT_WIDTH]);
        [mid + side, mid - side].map(|x| guard(x * gain))
    }

    #[inline(always)]
    fn next(&mut self, v: &Plain, patch: &mut Option<Patch>) -> [f32; 2] {
        let oversampling = self.oversampling(v);
        let rate = self.rate * (1 << oversampling) as f32;
        let patch = match patch {
            Some(known) if known.rate == rate => known,
            _ => patch.insert(Patch::new(v, rate)),
        };
        let [cutoff, gain] = self.follow(v);
        let mut out = self.voices(v, patch, cutoff);
        if oversampling > 0 {
            self.decimators[0].push(out);
            for sub in 1..1 << oversampling {
                let x = self.voices(v, patch, cutoff);
                self.decimators[0].push(x);
                if sub % 2 == 1 {
                    out = self.decimators[0].read();
                    if oversampling == 2 {
                        self.decimators[1].push(out);
                    }
                }
            }
            if oversampling == 2 {
                out = self.decimators[1].read();
            }
        }
        let [l, r, ..] = out.to_array();
        self.finish([l, r], v, gain)
    }

    fn silent(&self, v: &Plain) -> bool {
        let near = |i: usize, index: usize| self.smooth.is_none_or(|s| (s[i] - v[index]).abs() <= 0.0001 * v[index]);
        self.active == 0 && (v[p::ENGINE_MODEL] != PIANO || self.piano[0].silent()) && (v[p::ENGINE_MODEL] != GUITAR || self.guitar[0].silent()) && (v[p::ENGINE_MODEL] < FRETTED || (self.player[0].silent() && self.fretted[0].silent() && self.tone.peak() == 0.0)) && self.chorus.silent() && self.decimators.iter().take(v[p::OVERSAMPLE] as usize).all(Decimator::silent) && near(0, p::FILTER_CUTOFF) && near(1, p::MASTER_GAIN)
    }
}

impl Plugin for SoraotoSynth {
    const METADATA: &'static Metadata = &METADATA;

    fn heap_bytes(config: &Config) -> usize {
        Tables::heap_bytes() + Heap::bytes::<f32>(VOICES * string_len(config)) + Heap::bytes::<GrandPiano>(1) + Heap::bytes::<AcousticGuitar>(1) + Heap::bytes::<Fretted>(1) + Heap::bytes::<Player>(1) + Chorus::heap_bytes(config)
    }

    fn new(config: &Config, heap: &mut Heap) -> Self {
        // A pluck fills the whole line of its string, so what the tables leave there does not matter.
        let mut strings = heap.take::<f32>(VOICES * string_len(config));
        let synth = Synth {
            rate: config.sample_rate,
            tables: Tables::new(config, heap, &mut strings[..Tables::WORK]),
            voices: [Voice::idle(); VOICES],
            strings,
            string_len: string_len(config),
            piano: heap.take(1),
            piano_built: false,
            guitar: heap.take(1),
            guitar_built: false,
            fretted: heap.take(1),
            player: heap.take(1),
            tone: svf::Svf::default(),
            offline: config.offline,
            active: 0,
            held: [Held { id: 0, pitch: 0.0, velocity: 0.0 }; VOICES],
            held_count: 0,
            noise: Noise(SEED),
            smooth_noise: 0.0,
            lfo: [0.0; 2],
            smooth: None,
            decimators: [Decimator::new(), Decimator::new()],
            chorus: Chorus::new(config, heap),
        };
        Self { values: Values::default(), patch: None, synth }
    }

    fn set_param(&mut self, index: usize, change: Change) {
        let was = on(self.values.get()[index]);
        self.values.set(index, change);
        self.patch = None;
        let (is, v) = (on(change.value), self.values.get());
        match index {
            p::ENGINE_MODEL => self.synth.change_model(v),
            p::SUSTAIN_PEDAL if was != is => self.synth.sustain(is),
            p::SOSTENUTO_PEDAL if was != is => self.synth.sostenuto(is, on(v[p::SUSTAIN_PEDAL])),
            _ => {}
        }
    }

    fn event(&mut self, event: Event) {
        let v = self.values.get();
        if v[p::ENGINE_MODEL] == GUITAR {
            let guitar = &mut self.synth.guitar[0];
            return match event {
                Event::NoteOn { id, pitch, velocity, articulation, length, .. } => guitar.note_on(id, pitch, velocity, articulation, length),
                Event::NoteOff { id, velocity } => guitar.note_off(id, velocity),
                Event::Expression { id, expression, value } => guitar.express(id, expression, value as f32),
                Event::Controller { .. } => {}
            };
        }
        if fretted_kind(v[p::ENGINE_MODEL]).is_some() {
            let fretted = &mut self.synth.fretted[0];
            return match event {
                Event::NoteOn { id, pitch, velocity, articulation, length, .. } => fretted.note_on(id, pitch, velocity, articulation, length),
                Event::NoteOff { id, velocity } => fretted.note_off(id, velocity),
                Event::Expression { id, expression, value } => fretted.express(id, expression, value as f32),
                Event::Controller { .. } => {}
            };
        }
        if let Some(family) = family(v[p::ENGINE_MODEL]) {
            let player = &mut self.synth.player[0];
            // What was set since the last sound counts for a note that begins now.
            player.set(family_settings(family, v), on(v[p::SUSTAIN_PEDAL]));
            return match event {
                Event::NoteOn { id, pitch, velocity, articulation, .. } => player.note_on(id, pitch, velocity, articulation),
                Event::NoteOff { id, .. } => player.note_off(id),
                Event::Expression { id, expression, value } => player.express(id, expression, value as f32),
                Event::Controller { .. } => {}
            };
        }
        match event {
            Event::NoteOn { id, pitch, velocity, .. } => self.synth.note_on(Held { id, pitch, velocity }, v),
            Event::NoteOff { id, .. } => self.synth.note_off(id, v),
            Event::Expression { id, expression, value } => {
                for i in bits(self.synth.active) {
                    if self.synth.voices[i].id == id {
                        self.synth.voices[i].express(expression, value as f32);
                    }
                }
            }
            Event::Controller { .. } => {}
        }
    }

    /// Only the strokes follow it.
    fn tempo(&mut self, bpm: f32) {
        self.synth.fretted[0].tempo(bpm);
        if self.synth.guitar_built {
            self.synth.guitar[0].tempo(bpm);
        }
    }

    fn process(&mut self, audio: &mut Audio) {
        let frames = audio.frames();
        let Some([left, right]) = audio.stereo_output(OUT) else { return };
        let (synth, patch) = (&mut self.synth, &mut self.patch);
        self.values.each(frames, |range, v| {
            if v[p::ENGINE_MODEL] == GUITAR {
                return synth.play_guitar(v, &mut left[range.clone()], &mut right[range]);
            }
            if let Some(kind) = fretted_kind(v[p::ENGINE_MODEL]) {
                return synth.play_fretted(kind, v, &mut left[range.clone()], &mut right[range]);
            }
            if let Some(family) = family(v[p::ENGINE_MODEL]) {
                return synth.play_family(family, v, &mut left[range.clone()], &mut right[range]);
            }
            let ramp = range.len() < frames;
            synth.prepare_piano(range.len(), v);
            for i in range {
                [left[i], right[i]] = synth.next(v, patch);
            }
            if ramp {
                *patch = None;
            }
        });
    }

    /// Restarts the random numbers as well, so that every playback from the start sounds the same.
    fn reset(&mut self) {
        self.synth.reset();
    }

    fn can_sleep(&self) -> bool {
        self.synth.silent(self.values.get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soraoto_plugin_sdk::testing::{Rig, Stereo};

    const RATE: f32 = 48000.0;
    type Synth = Rig<SoraotoSynth>;

    fn set(rig: &mut Synth, index: usize, value: f32) {
        rig.plugin.set_param(index, Change { value, end: value });
    }
    fn synth(values: &[(usize, f32)]) -> Synth {
        let mut rig = Rig::new(RATE);
        values.iter().for_each(|(i, v)| set(&mut rig, *i, *v));
        rig
    }
    fn on(rig: &mut Synth, pitch: f32) {
        rig.plugin.event(Event::NoteOn { id: pitch as u64, pitch, velocity: 0.8, channel: 0xffff, articulation: 0, length: 0 });
    }
    fn off(rig: &mut Synth, pitch: f32) {
        rig.plugin.event(Event::NoteOff { id: pitch as u64, velocity: 0.0 });
    }
    fn run(rig: &mut Synth, frames: usize) -> Stereo {
        rig.run(&[(1, &[vec![0.0; frames], vec![0.0; frames]])], OUT)
    }
    fn peak(c: &[f32]) -> f32 {
        c.iter().fold(0.0, |m, x| x.abs().max(m))
    }
    /// Keys whose voices still sound, except while they fade out.
    fn sounding(rig: &Synth) -> Vec<u64> {
        let s = &rig.plugin.synth;
        let mut ids: Vec<_> = bits(s.active).filter(|i| !s.voices[*i].releasing()).map(|i| s.voices[i].id).collect();
        ids.sort();
        ids
    }
    /// Nothing but a sine wave.
    const PURE: [(usize, f32); 12] = [
        (p::OSC_A_POSITION, 0.0),
        (p::OSC_B_LEVEL, 0.0),
        (p::SUB_LEVEL, 0.0),
        (p::NOISE_LEVEL, 0.0),
        (p::UNISON_VOICES, 1.0),
        (p::VOICE_DRIFT, 0.0),
        (p::VOICE_AGE_MOTION, 0.0),
        (p::VOICE_TIMBRE_SPREAD, 0.0),
        (p::TIMBRE_TO_POSITION, 0.0),
        (p::CHORUS_MIX, 0.0),
        (p::SATURATION, 0.0),
        (p::FILTER_CUTOFF, 20000.0),
    ];

    #[test]
    fn every_preset_sounds_and_ends_in_silence() {
        let check = |id: u32| {
            let mut rig = Synth::new(RATE).preset(id);
            assert!(rig.plugin.can_sleep());
            on(&mut rig, 57.0);
            assert!(!rig.plugin.can_sleep());
            let [l, r] = run(&mut rig, 48000);
            assert!((0.001..1.0).contains(&peak(&l)) && (0.001..1.0).contains(&peak(&r)), "preset {id}: {}", peak(&l));
            off(&mut rig, 57.0);
            let seconds = (0..20).find(|_| {
                run(&mut rig, 48000);
                rig.plugin.can_sleep()
            });
            assert!(seconds.is_some() && peak(&run(&mut rig, 128)[0]) == 0.0, "preset {id} does not end");
        };
        // Each has an engine of its own, so a few can play at the same time.
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| while let Some((id, _)) = METADATA.presets.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { check(*id); });
            }
        });
    }

    #[test]
    fn every_key_is_in_tune() {
        for key in 57..69 {
            let mut rig = synth(&PURE);
            on(&mut rig, key as f32);
            run(&mut rig, 4800);
            let [l, _] = run(&mut rig, 48000);
            // Times of the first and last rising zero crossing, between samples.
            let rises: Vec<f64> = l.windows(2).enumerate().filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0).map(|(i, w)| i as f64 + (w[0] / (w[0] - w[1])) as f64).collect();
            let hz = (rises.len() - 1) as f64 * RATE as f64 / (rises[rises.len() - 1] - rises[0]);
            let cents = 1200.0 * (hz / (440.0 * 2f64.powf((key - 69) as f64 / 12.0))).log2();
            assert!(cents.abs() < 0.05, "key {key}: {cents} cents");
        }
    }

    #[test]
    fn a_plucked_string_follows_a_glide() {
        let mut rig = synth(&PURE);
        for (id, x) in [(p::ENGINE_MODEL, 1.0), (p::VOICE_MODE, 2.0), (p::PORTAMENTO, 0.05), (p::AMP_SUSTAIN, 1.0)] {
            set(&mut rig, id, x);
        }
        on(&mut rig, 57.0);
        run(&mut rig, 4800);
        on(&mut rig, 45.0);
        run(&mut rig, 24000);
        let [l, _] = run(&mut rig, 24000);
        let level = |hz: f64| {
            let part = |f: fn(f64) -> f64| l.iter().enumerate().map(|(i, x)| *x as f64 * f(std::f64::consts::TAU * hz / RATE as f64 * i as f64)).sum::<f64>();
            part(f64::sin).hypot(part(f64::cos))
        };
        assert!(level(110.0) > 10.0 * level(104.0).max(level(116.5)) && level(110.0) > 1.0, "{} {}", level(110.0), level(116.5));
    }

    #[test]
    fn plays_the_same_again_after_a_reset() {
        for model in [0.0, GUITAR, FRETTED, FRETTED + 7.0].into_iter().chain((0..Family::ALL.len()).map(|f| FAMILIES + f as f32)) {
            let mut rig = synth(&[(p::ENGINE_MODEL, model)]);
            let play = |rig: &mut Synth| {
                [48.0, 60.0, 67.0].into_iter().for_each(|k| on(rig, k));
                run(rig, 9600)
            };
            let first = play(&mut rig);
            rig.plugin.reset();
            assert!(rig.plugin.can_sleep());
            assert!(first == play(&mut rig), "{model}");
        }
    }

    #[test]
    fn the_guitar_plays_its_articulations_without_pedals() {
        let play = |articulation: u32, pedal: f32| {
            let mut rig = synth(&[(p::ENGINE_MODEL, GUITAR), (p::SUSTAIN_PEDAL, pedal)]);
            rig.plugin.event(Event::NoteOn { id: 1, pitch: 52.0, velocity: 0.8, channel: 0xffff, articulation, length: 0 });
            let mut out = run(&mut rig, 9600)[0].clone();
            off(&mut rig, 1.0);
            out.extend(&run(&mut rig, 24000)[0]);
            out
        };
        assert!(play(0, 0.0) == play(0, 1.0));
        assert!(play(0, 0.0) != play(9, 0.0));
        assert!(peak(&play(13, 0.0)[24000..]) > 2.0 * peak(&play(0, 0.0)[24000..]));
    }

    #[test]
    fn a_change_of_the_model_leaves_nothing_behind() {
        let mut rig = synth(&[(p::ENGINE_MODEL, GUITAR), (p::CHORUS_MIX, 0.0)]);
        on(&mut rig, 57.0);
        run(&mut rig, 4800);
        set(&mut rig, p::ENGINE_MODEL, 0.0);
        run(&mut rig, 48000);
        assert!(rig.plugin.can_sleep());
        on(&mut rig, 57.0);
        run(&mut rig, 4800);
        set(&mut rig, p::ENGINE_MODEL, GUITAR);
        run(&mut rig, 48000);
        assert!(rig.plugin.can_sleep());
        on(&mut rig, 60.0);
        assert!(peak(&run(&mut rig, 4800)[0]) > 0.01);
    }

    /// The guitar gets its settings as one row, so their order matters.
    #[test]
    fn the_settings_of_the_guitar_stand_in_a_row() {
        let names = METADATA.params[p::GUITAR_MODEL..][..GUITAR_PARAMS].iter().map(|x| x.id).collect::<Vec<_>>();
        assert_eq!(names, (158..158 + GUITAR_PARAMS as u32).collect::<Vec<_>>());
        assert_eq!([p::GUITAR_CAPO, p::GUITAR_STRUM_SPEED, p::GUITAR_GAIN, p::GUITAR_VIBRATO_DEPTH].map(|i| i - p::GUITAR_MODEL), [15, 23, 34, 36]);
    }

    /// The descriptor repeats what the instruments say, in their order.
    #[test]
    fn the_settings_of_the_fretted_instruments_are_theirs() {
        for (kind, row) in Kind::ALL.into_iter().zip(FRETTED_ROWS) {
            for id in 2..=kind.params() as u32 {
                let (low, high, first) = kind.range(id).unwrap();
                let x = &METADATA.params[row + id as usize - 2];
                let [a, b, c] = [0.0, 1.0, x.default].map(|n| x.plain(n));
                assert!([a - low, b - high, c - first].iter().all(|d| d.abs() < 1e-4 * high.abs().max(1.0)), "{kind:?} {id}: {a} {b} {c}");
            }
        }
        assert_eq!(p::ELECTRIC_BASS_SLAP, FRETTED_ROWS[7] + Kind::Banjo.params() - 1);
    }

    #[test]
    fn a_change_between_fretted_instruments_leaves_nothing_behind() {
        let mut rig = synth(&[(p::ENGINE_MODEL, FRETTED), (p::CHORUS_MIX, 0.0)]);
        for i in 0..Kind::ALL.len() {
            on(&mut rig, 60.0);
            assert!(peak(&run(&mut rig, 9600)[0]) > 0.005, "{i}");
            set(&mut rig, p::ENGINE_MODEL, if i + 1 < Kind::ALL.len() { FRETTED + i as f32 + 1.0 } else { 0.0 });
            run(&mut rig, 48000);
            assert!(rig.plugin.can_sleep(), "{i}");
        }
    }

    /// A family gets its settings as one row too. The first one chooses the instrument, except for the organ.
    #[test]
    fn the_settings_of_the_families_stand_in_rows() {
        let ends = FAMILY_ROWS.into_iter().skip(1).chain([METADATA.params.len()]);
        for ((family, row), end) in Family::ALL.into_iter().zip(FAMILY_ROWS).zip(ends) {
            assert_eq!(row + family.params(), end, "{family:?}");
            let x = &METADATA.params[row];
            if family != Family::PipeOrgan {
                assert_eq!([x.plain(0.0), x.plain(1.0)], [0.0, family.models() as f32 - 1.0], "{family:?}");
            }
        }
        let engine = &METADATA.params[p::ENGINE_MODEL];
        assert_eq!(engine.plain(1.0), FAMILIES + Family::ALL.len() as f32 - 1.0);
    }

    /// Every instrument of every family, one after the other, each while a note of the one before still sounds.
    #[test]
    fn a_change_between_families_leaves_nothing_behind() {
        let mut rig = synth(&[(p::ENGINE_MODEL, FAMILIES), (p::CHORUS_MIX, 0.0)]);
        for (i, (family, row)) in Family::ALL.into_iter().zip(FAMILY_ROWS).enumerate() {
            for model in 0..family.models() {
                set(&mut rig, p::ENGINE_MODEL, 0.0);
                run(&mut rig, 4800);
                assert!(rig.plugin.can_sleep(), "{family:?} {model}");
                set(&mut rig, p::ENGINE_MODEL, FAMILIES + i as f32);
                if model > 0 {
                    on(&mut rig, 60.0);
                    run(&mut rig, 2400);
                    set(&mut rig, row, model as f32);
                }
                let play = |rig: &mut Synth| {
                    on(rig, 62.0);
                    run(rig, 9600)
                };
                run(&mut rig, 4800);
                let after = play(&mut rig);
                let values = [(p::ENGINE_MODEL, FAMILIES + i as f32), (p::CHORUS_MIX, 0.0), (row, if family == Family::PipeOrgan { 1.0 } else { model as f32 })];
                let fresh = play(&mut synth(&values));
                assert!(peak(&after[0]) > 0.005, "{family:?} {model}");
                assert!(after == fresh, "{family:?} {model}");
            }
        }
    }

    #[test]
    fn the_filter_works_on_the_electric_ones_only() {
        let play = |model: f32, cutoff: f32| {
            let mut rig = synth(&[(p::ENGINE_MODEL, model), (p::FILTER_CUTOFF, cutoff), (p::CHORUS_MIX, 0.0), (p::SATURATION, 0.0)]);
            on(&mut rig, 60.0);
            run(&mut rig, 9600)[0].clone()
        };
        assert!(play(FRETTED, 300.0) != play(FRETTED, 20000.0));
        assert!(play(FRETTED + 4.0, 300.0) == play(FRETTED + 4.0, 20000.0));
    }

    #[test]
    fn pedals_hold_the_notes_they_should() {
        let mut rig = synth(&[]);
        on(&mut rig, 60.0);
        set(&mut rig, p::SOSTENUTO_PEDAL, 1.0);
        on(&mut rig, 64.0);
        off(&mut rig, 60.0);
        off(&mut rig, 64.0);
        assert_eq!(sounding(&rig), [60]);
        set(&mut rig, p::SUSTAIN_PEDAL, 1.0);
        on(&mut rig, 67.0);
        off(&mut rig, 67.0);
        set(&mut rig, p::SOSTENUTO_PEDAL, 0.0);
        assert_eq!(sounding(&rig), [60, 67]);
        set(&mut rig, p::SUSTAIN_PEDAL, 0.0);
        assert_eq!(sounding(&rig), [0u64; 0]);
    }

    #[test]
    fn mono_modes_play_the_key_with_priority() {
        for (priority, expected) in [(0.0, [62, 55, 60]), (1.0, [55, 55, 60]), (2.0, [62, 60, 60])] {
            let mut rig = synth(&[(p::VOICE_MODE, 2.0), (p::NOTE_PRIORITY, priority)]);
            [60.0, 55.0, 62.0].into_iter().for_each(|k| on(&mut rig, k));
            // The newest key always sounds first; priority decides what follows when it is lifted.
            assert_eq!(sounding(&rig), [62]);
            on(&mut rig, 70.0);
            let after = [70.0, 62.0, 55.0].map(|k| {
                off(&mut rig, k);
                sounding(&rig)[0]
            });
            assert_eq!(after, expected, "priority {priority}");
        }
    }

    /// It does not go on fading with the one before.
    #[test]
    fn a_legato_note_after_the_phrase_has_its_own_attack() {
        for mode in [1.0, 2.0] {
            let mut rig = synth(&[(p::VOICE_MODE, mode), (p::AMP_RELEASE, 0.5)]);
            on(&mut rig, 60.0);
            run(&mut rig, 9600);
            off(&mut rig, 60.0);
            run(&mut rig, 4800);
            on(&mut rig, 62.0);
            run(&mut rig, 24000);
            assert!(sounding(&rig) == [62] && peak(&run(&mut rig, 4800)[0]) > 0.01, "mode {mode}");
        }
    }

    #[test]
    fn a_voice_changes_its_note_without_a_click() {
        for retrigger in [0.0, 1.0] {
            let mut rig = synth(&PURE);
            [(p::VOICE_MODE, 1.0), (p::RETRIGGER, retrigger), (p::PHASE_RANDOM, 1.0)].into_iter().for_each(|(i, v)| set(&mut rig, i, v));
            on(&mut rig, 45.0);
            let step = |c: &[f32]| c.windows(2).fold(0.0, |m: f32, w| m.max((w[1] - w[0]).abs()));
            let before = step(&run(&mut rig, 4811)[0][2400..]);
            on(&mut rig, 47.0);
            assert!(step(&run(&mut rig, 2400)[0]) < 3.0 * before, "retrigger {retrigger}");
        }
    }

    #[test]
    fn the_least_important_voice_makes_room() {
        let mut rig = synth(&[(p::POLYPHONY_LIMIT, 3.0)]);
        [50.0, 60.0, 70.0].into_iter().for_each(|k| on(&mut rig, k));
        run(&mut rig, 4800);
        off(&mut rig, 60.0);
        on(&mut rig, 80.0);
        assert_eq!(sounding(&rig), [50, 70, 80]);
    }

    #[test]
    fn expressions_reach_only_their_note() {
        let mut rig = synth(&PURE);
        on(&mut rig, 60.0);
        rig.plugin.event(Event::Expression { id: 1, expression: 4, value: 0.0 });
        assert!(peak(&run(&mut rig, 4800)[0]) > 0.01);
        rig.plugin.event(Event::Expression { id: 60, expression: 4, value: 0.0 });
        run(&mut rig, 4800);
        assert!(peak(&run(&mut rig, 128)[0]) < 1e-5);
    }

    /// The pulse width shapes the waves between the saw and the vowel, and leaves the others alone.
    #[test]
    fn the_pulse_width_works_around_the_square_and_the_thin_pulse() {
        let play = |position: f32, width: f32| {
            let still = [p::TIMBRE_TO_POSITION, p::VOICE_TIMBRE_SPREAD, p::LFO2_POSITION].map(|i| (i, 0.0));
            let mut rig = synth(&still);
            [(p::OSC_A_POSITION, position), (p::OSC_B_POSITION, position), (p::PULSE_WIDTH, width)].iter().for_each(|(i, v)| set(&mut rig, *i, *v));
            on(&mut rig, 48.0);
            run(&mut rig, 9600)[0].clone()
        };
        let change = |position| {
            let (even, thin) = (play(position, 0.5), play(position, 0.2));
            let power = |x: &mut dyn Iterator<Item = f32>| x.map(|v| v * v).sum::<f32>();
            power(&mut even.iter().zip(&thin).map(|(a, b)| a - b)) / power(&mut even.iter().copied())
        };
        for position in [0.0, 0.14, 0.23, 0.78, 1.0] {
            assert_eq!(change(position), 0.0, "position {position}");
        }
        let [square, middle, thin] = [0.43, 0.5, 0.57].map(change);
        assert!(square > 0.01 && middle > 0.01 && thin > 0.01, "{square} {middle} {thin}");
        assert_eq!([0.28, 0.5, 0.72].map(|x| tables::Morph::new(x).pulse), [0.0, 1.0, 0.0]);
    }

    /// Strength of a sine wave in `x`.
    fn level(x: &[f32], hz: f64) -> f64 {
        let part = |f: fn(f64) -> f64| x.iter().enumerate().map(|(i, x)| *x as f64 * f(std::f64::consts::TAU * hz / RATE as f64 * i as f64)).sum::<f64>();
        part(f64::sin).hypot(part(f64::cos)) / x.len() as f64
    }

    #[test]
    fn a_low_saw_has_its_high_partials() {
        let mut rig = synth(&PURE);
        [(p::OSC_A_POSITION, 2.0 / 7.0), (p::KEYTRACK, 0.0), (p::FILTER_ENV_AMOUNT, 0.0)].into_iter().for_each(|(i, v)| set(&mut rig, i, v));
        on(&mut rig, 33.0);
        run(&mut rig, 4800);
        let [l, _] = run(&mut rig, 48000);
        let partial = |n: usize| level(&l, 55.0 * n as f64);
        for n in [40, 80, 160] {
            assert!(partial(n) > 0.2 * partial(1) / n as f64, "{n}: {} {}", partial(n), partial(1));
        }
    }

    /// Both arrive at their time, and are past the middle long before.
    #[test]
    fn decay_and_release_slow_down_towards_their_end() {
        let mut rig = synth(&PURE);
        [(p::FILTER_ENV_AMOUNT, 0.0), (p::AMP_ATTACK, 0.001), (p::AMP_DECAY, 1.0), (p::AMP_SUSTAIN, 0.2), (p::AMP_RELEASE, 1.0)].into_iter().for_each(|(i, v)| set(&mut rig, i, v));
        on(&mut rig, 69.0);
        let loud = |rig: &mut Synth, frames: usize| peak(&run(rig, frames)[0][frames - 480..]);
        let start = loud(&mut rig, 960);
        let [middle, end, later] = [23040, 24960, 24000].map(|n| loud(&mut rig, n) / start);
        assert!((0.24..0.36).contains(&middle) && (0.19..0.23).contains(&end) && (end / later - 1.0).abs() < 0.03, "{middle} {end} {later}");
        off(&mut rig, 69.0);
        let middle = loud(&mut rig, 24000) / start;
        assert!((0.005..0.05).contains(&middle), "{middle}");
        run(&mut rig, 25000);
        assert!(peak(&run(&mut rig, 480)[0]) < 1e-6);
    }
}
