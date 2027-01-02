//! Plays the models from notes: who takes which note, when a note is a slur, what bends and swells it, and when all is silent again.
//!
//! A soloist has one instrument. A note that begins while another is held is a slur to it, and notes that begin together are a chord, which the
//! violins play as double stops and the others with more players. Everything else has one seat for each note.
use crate::{bars, bars::Bar, free::Reeds, half::{Resample, BLOCK}, kinds::Kind as Tube, same::Same, plucked, plucked::Plucked, table::learnt, violin, violin::{Stroke, Violin}, voice::Singers, wind::{four, Wind}};
use core::mem::{align_of, size_of, MaybeUninit};
use plucked_string_core::simd::F32x4 as V;
use soraoto_dsp::Zeroed;

#[derive(Copy, Clone, Debug, PartialEq)]
#[repr(u8)]
pub enum Family { SoloStrings, StringSection, Woodwind, OrchestralBrass, PipeOrgan, FreeReed, PluckedString, ChromaticPercussion, Singer }
use Family::*;

impl Family {
    pub const ALL: [Self; 9] = [SoloStrings, StringSection, Woodwind, OrchestralBrass, PipeOrgan, FreeReed, PluckedString, ChromaticPercussion, Singer];
    /// How many instruments it has. Except for the organ, which has one, its first setting says which.
    pub const fn models(self) -> usize {
        match self { SoloStrings => 4, StringSection => 2, Woodwind => 10, OrchestralBrass => 5, PipeOrgan => 1, FreeReed => 2, PluckedString => 7, ChromaticPercussion => 8, Singer => 2 }
    }
    /// How many settings it has.
    pub const fn params(self) -> usize {
        match self { PipeOrgan => 4, PluckedString => 1, Woodwind | ChromaticPercussion | Singer => 3, _ => 2 }
    }
    /// Its models run at the rate of the output, and no faster.
    const fn slow(self) -> bool { matches!(self, PipeOrgan | Singer) }
    /// The place of its first instrument in `LEVELS`.
    const fn first(self) -> usize {
        let (mut i, mut n) = (0, 0);
        while i < self as usize { n += Self::ALL[i].models(); i += 1; }
        n
    }
}

pub const MOST_PARAMS: usize = 4;
/// Gain of each instrument, in the order of the families: with the settings as they come all are as loud as the specification asks. Measured
/// with `cargo run --release -p soraoto-synth --example render -- --quiet`.
#[rustfmt::skip]
const LEVELS: [f32; 41] = [
    3.544, 3.981, 3.357, 1.324, // violin, viola, cello, contrabass
    0.8423, 1.174, // sustained, tremolo
    0.7656, 0.7736, 0.7898, 0.7762, 0.7789, 0.7456, 0.6288, 0.7861, 0.7798, 0.7178, // clarinet, oboe, bassoon, alto_sax, tenor_sax, flute, piccolo, recorder, shakuhachi, pan_flute
    0.7178, 1.13, 0.8953, 0.7516, 0.6405, // trumpet, trombone, french_horn, tuba, section
    0.5248, // organ
    4.477, 4.742, // accordion, harmonica
    1.963, 1.845, 3.045, 3.274, 15.9, 1.117, 5.116, // harp, harpsichord, koto, shamisen, sitar, clavinet, pizzicato
    0.3944, 0.871, 0.3051, 0.3512, 0.2887, 33.54, 46.23, 0.77, // marimba, xylophone, vibraphone, glockenspiel, celesta, music_box, kalimba, electric_piano
    4.131, 3.292, // solo, choir
];

/// Numbers of the articulations in the descriptor.
pub(crate) const STACCATO: u32 = 14;
pub(crate) const LEGATO: u32 = 18;

/// The most seats, and the most instruments, pipes or players in them.
const SEATS: usize = 24;
const UNITS: usize = 24;
/// Samples between two looks at bends and swells.
const CONTROL: usize = BLOCK;
/// The same for instruments that are costly to change.
const HEAVY: usize = 4 * CONTROL;
/// Notes that begin within this time are a chord, and a slur follows the end of a note within it, in s.
const TOGETHER: f32 = 0.02;

const fn larger(a: usize, b: usize) -> usize { if a > b { a } else { b } }
const PLACE: usize = larger(larger(larger(8 * size_of::<Violin>(), UNITS * size_of::<Wind>()), larger(size_of::<Plucked>(), UNITS * size_of::<Bar>())), larger(8 * size_of::<Reeds>(), 8 * size_of::<Singers>()));

#[repr(C, align(16))]
struct Place([MaybeUninit<u8>; PLACE]);
impl Place {
    /// # Safety
    /// The first `n` of this type have to stand here, or to be written before they are read.
    unsafe fn all<T>(&mut self, n: usize) -> &mut [T] {
        const { assert!(align_of::<T>() <= align_of::<Place>()) };
        assert!(n * size_of::<T>() <= PLACE);
        core::slice::from_raw_parts_mut(self.0.as_mut_ptr().cast(), n)
    }
}

/// Pipes or players on one key: instrument, semitones from the key, loudness, and place from left to right.
type Rank = (Tube, f32, f32, f32);
const BRASS_SECTION: [Rank; 2] = [(Tube::Trumpet, 0.0, 0.8, -0.4), (Tube::Trombone, -12.0, 0.8, 0.4)];
const ORGAN: [Rank; 4] = [(Tube::Pipe, 0.0, 1.0, -0.2), (Tube::Pipe, 12.0, 1.0, 0.3), (Tube::Pipe, 24.0, 1.0, -0.3), (Tube::StoppedPipe, -12.0, 1.0, 0.1)];
/// Instrument and how far its player shakes the breath.
const WOODS: [(Tube, f32); 10] = [(Tube::Clarinet, 0.0), (Tube::Oboe, 0.5), (Tube::Bassoon, 0.2), (Tube::AltoSax, 0.5), (Tube::TenorSax, 0.5), (Tube::Flute, 0.6), (Tube::Piccolo, 0.4), (Tube::Recorder, 0.2), (Tube::Shakuhachi, 0.8), (Tube::PanFlute, 0.5)];
const BRASS: [(Tube, f32); 4] = [(Tube::Trumpet, 0.3), (Tube::Trombone, 0.2), (Tube::Horn, 0.0), (Tube::Tuba, 0.0)];
const STRINGS: [(violin::Kind, f64); 4] = [(violin::Kind::Violin, 18.0), (violin::Kind::Viola, 17.0), (violin::Kind::Cello, 16.0), (violin::Kind::Bass, 8.0)];
const PLUCKED: [plucked::Kind; 7] = { use plucked::Kind::*; [Harp, Harpsichord, Koto, Shamisen, Sitar, Clavinet, Pizzicato] };
const BARS: [bars::Kind; 8] = { use bars::Kind::*; [Marimba, Xylophone, Vibraphone, Glockenspiel, Celesta, MusicBox, Kalimba, ElectricPiano] };
/// Semitones and loudness of the four tongues of a key.
const ACCORDION: [(f32, f32); 4] = [(0.0, 1.0), (0.12, 0.8), (-0.10, 0.7), (-12.0, 0.6)];
const HARMONICA: [(f32, f32); 4] = [(0.0, 1.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)];

/// Who plays one note at a time.
#[derive(Copy, Clone)]
struct Seat {
    id: u64, pitch: f32, velocity: f32,
    /// What the expressions ask for, and where bend, pressure and volume are on their way.
    want: [f32; 3], now: [f32; 3],
    /// The key is down; and the note is held, by the key or by the pedal.
    down: bool, held: bool,
    sounds: bool,
    /// Samples since the note began and since it was let go, and since anything was heard.
    began: u32, ended: u32, quiet: u32,
    /// The loudest sample since the last look.
    most: f32,
    /// A bend or swell has not reached the instrument yet.
    due: bool,
    /// It took over an instrument that was still heard, whose volume must not jump.
    rang: bool,
    /// Took a note while another rang, and lets that fade first.
    next: Option<(f32, f32)>, fade: f32,
}
impl Seat { const FREE: Self = Self { id: 0, pitch: 0.0, velocity: 0.0, want: [0.0, 0.0, 1.0], now: [0.0, 0.0, 1.0], down: false, held: false, sounds: false, began: u32::MAX, ended: u32::MAX, quiet: 0, most: 0.0, due: false, rang: false, next: None, fade: 1.0 }; }

/// The volume of a seat over a few samples.
#[derive(Copy, Clone)]
struct Way { volume: f32, want: f32, slow: f32, fade: f32, quick: f32, most: f32 }
impl Way {
    fn of(s: &Seat, slow: f32, quick: f32) -> Self { Self { volume: s.now[2], want: s.want[2], slow, fade: s.fade, quick: if s.next.is_some() { quick } else { 0.0 }, most: 0.0 } }
    #[inline(always)]
    fn add(&mut self, left: &mut [f32], right: &mut [f32], mut next: impl FnMut() -> [f32; 2]) {
        for (l, r) in left.iter_mut().zip(right) {
            let x = next();
            let g = self.volume * self.fade;
            *l += x[0] * g; *r += x[1] * g;
            self.most = self.most.max(x[0].abs()).max(x[1].abs());
            self.volume += (self.want - self.volume) * self.slow;
            self.fade = (self.fade - self.quick).max(0.0);
        }
    }
}

/// The loudness of a seat for each sample of a stretch, and how loud its instruments were before that.
struct Ramp { gain: [f32; BLOCK], way: Way }
impl Ramp {
    fn new(mut way: Way, n: usize) -> Self {
        let mut gain = [0.0; BLOCK];
        for g in &mut gain[..n.min(BLOCK)] { *g = way.volume * way.fade; way.volume += (way.want - way.volume) * way.slow; way.fade = (way.fade - way.quick).max(0.0); }
        Self { gain, way }
    }
    /// One instrument of the seat, with its loudness on both sides.
    fn add(&mut self, left: &mut [f32], right: &mut [f32], x: &[f32; BLOCK], sides: [f32; 2]) {
        for (out, side) in [left, right].into_iter().zip(sides) { for ((o, x), g) in out.iter_mut().zip(x).zip(&self.gain) { *o += x * side * g; } }
        let mut most = V::splat(0.0);
        for x in x.chunks_exact(4) { most = most.max(V::new([x[0], x[1], x[2], x[3]]).abs()); }
        self.way.most = most.to_array().into_iter().fold(self.way.most, |a, b| a.max(b * sides[0].abs().max(sides[1].abs())));
    }
}

/// A key that is down although its player has gone on to another note by a slur.
#[derive(Copy, Clone)]
struct Under { id: u64, pitch: f32, velocity: f32, want: [f32; 3], seat: usize }
/// What an expression asks of a note: 1 pitch in semitones, 2 pressure, 4 volume.
fn ask(want: &mut [f32; 3], expression: u32, value: f32) {
    match expression { 1 => want[0] = value.clamp(-48.0, 48.0), 2 => want[1] = value.clamp(0.0, 1.0), 4 => want[2] = value.clamp(0.0, 1.0), _ => {} }
}

/// Lives in zeroed memory, because it is too large for a stack. `select` makes it ready.
pub struct Player {
    place: Place,
    family: Family,
    /// The place has this family's instruments. A flag, because zeroed memory must say no.
    ready: bool,
    model: usize,
    out_rate: f32,
    rate: f32,
    resample: Resample,
    settings: [f32; MOST_PARAMS],
    seats: [Seat; SEATS],
    /// How many seats there are, how many units each has, and the seat for the next note.
    count: usize, ranks: usize, next: usize,
    under: [Option<Under>; SEATS],
    /// The loudness of each stop of the organ, on its way to the setting.
    stops: [f32; 4],
    /// Where they were at the look before: in between they move in a straight line.
    stops_from: [f32; 4],
    /// The pipes that are computed. Settled only when a note begins and at each look at the seats: the blocks asked for must not matter.
    blows: [bool; SEATS],
    pedal: bool,
    clock: usize,
}
// SAFETY: numbers, flags, arrays and options of them, and enums that all have a value 0. Until it is ready nothing looks into the place.
unsafe impl Zeroed for Player {}

impl Player {
    /// Takes these instruments into the hands. They are silent afterwards.
    pub fn select(&mut self, family: Family, settings: &[f32], out_rate: f32) {
        (self.family, self.out_rate) = (family, out_rate);
        self.resample.init(out_rate, family.slow());
        self.rate = self.resample.rate();
        self.settings = [0.0; MOST_PARAMS];
        for (a, b) in self.settings.iter_mut().zip(settings) { *a = *b; }
        self.model = if family == PipeOrgan { 0 } else { (self.settings[0] as usize).min(family.models() - 1) };
        self.build();
    }

    /// Another engine plays from now on.
    pub fn rest(&mut self) { self.ready = false; }

    pub fn reset(&mut self) { if self.ready { self.resample.init(self.out_rate, self.family.slow()); self.build(); } }

    /// The settings of the family, in their order. Another model is another instrument, so it begins in silence.
    pub fn set(&mut self, settings: &[f32], pedal: bool) {
        if !self.ready { return; }
        if self.family != PipeOrgan && settings.first().is_some_and(|m| *m as usize != self.model) { self.select(self.family, settings, self.out_rate); }
        // A bow, a breath and a throat stop when the player stops.
        let pedal = pedal && matches!(self.family, StringSection | PipeOrgan | FreeReed | PluckedString | ChromaticPercussion);
        if self.pedal && !pedal { for s in 0..self.count { if self.seats[s].held && !self.seats[s].down { self.release(s); } } }
        self.pedal = pedal;
        for i in 0..self.family.params() { if let Some(v) = settings.get(i).filter(|v| **v != self.settings[i]) { self.settings[i] = *v; self.shake(); } }
    }

    fn build(&mut self) {
        (self.seats, self.under, self.next, self.clock, self.pedal, self.stops, self.stops_from, self.blows) = ([Seat::FREE; SEATS], [None; SEATS], 0, 0, false, self.settings, self.settings, [true; SEATS]);
        (self.count, self.ranks) = match self.family {
            SoloStrings => (4, 1), StringSection | FreeReed => (8, 1), Woodwind => (4, 1), OrchestralBrass => if self.model < 4 { (4, 1) } else { (8, 2) },
            PipeOrgan => (6, 4), PluckedString => (plucked::SOUNDING / if self.model == 1 { 2 } else if self.model == 6 { 3 } else { 1 }, 1), ChromaticPercussion => (16, 1), Singer => if self.model == 0 { (4, 1) } else { (8, 1) },
        };
        let (rate, model) = (self.rate, self.model);
        // SAFETY: each unit is written here before anything reads it, and none of them needs `Drop`.
        unsafe {
            match self.family {
                SoloStrings => self.place.all::<Violin>(1)[0].init(STRINGS[model].0, rate as f64, false),
                StringSection => for (i, v) in self.place.all::<Violin>(self.count).iter_mut().enumerate() { v.init(violin::Kind::Violin, rate as f64, true); v.seat(i as u32, 1.0); },
                Woodwind | OrchestralBrass | PipeOrgan => for i in 0..self.count * self.ranks { let kind = self.rank(i % self.ranks).0; self.place.all::<Wind>(i + 1)[i].init(kind, rate as f64); },
                FreeReed => for v in self.place.all::<MaybeUninit<Reeds>>(self.count) { v.write(Reeds::new(rate, model == 1)); },
                PluckedString => { let p = &mut self.place.all::<Plucked>(1)[0]; p.init(PLUCKED[model], rate); if model == 1 { (p.ranks, p.rank_count) = ([0.0, 0.02, 0.0], 2); } }
                ChromaticPercussion => for v in self.place.all::<MaybeUninit<Bar>>(self.count) { v.write(Bar::new(BARS[model], rate)); },
                Singer => for v in self.place.all::<MaybeUninit<Singers>>(self.count) { v.write(Singers::new(rate, true, if model == 0 { 1 } else { 4 })); },
            }
        }
        self.ready = true;
        self.shake();
    }

    /// What one unit of a seat is.
    fn rank(&self, r: usize) -> Rank {
        match self.family {
            PipeOrgan => ORGAN[r], OrchestralBrass if self.model == 4 => BRASS_SECTION[r],
            OrchestralBrass => (BRASS[self.model].0, 0.0, 1.0, 0.0), _ => (WOODS[self.model.min(9)].0, 0.0, 1.0, 0.0),
        }
    }

    // Safety of these: `build` has written as many of them as it says, and they are asked for only by their family, when it is ready.
    fn violins(&mut self) -> &mut [Violin] { let n = if self.family == SoloStrings { 1 } else { self.count }; unsafe { self.place.all(n) } }
    fn winds(&mut self) -> &mut [Wind] { let n = self.count * self.ranks; unsafe { self.place.all(n) } }
    fn reeds(&mut self) -> &mut [Reeds] { let n = self.count; unsafe { self.place.all(n) } }
    fn strings(&mut self) -> &mut Plucked { unsafe { &mut self.place.all(1)[0] } }
    fn bars(&mut self) -> &mut [Bar] { let n = self.count; unsafe { self.place.all(n) } }
    fn singers(&mut self) -> &mut [Singers] { let n = self.count; unsafe { self.place.all(n) } }

    /// The settings that change how a note is shaken or sung.
    fn shake(&mut self) {
        let (model, much) = (self.model, self.settings[1]);
        match self.family {
            SoloStrings => self.violins()[0].vibrato = STRINGS[model].1 * much as f64,
            StringSection => for v in self.violins() { v.vibrato = 14.0 * much as f64; },
            Woodwind => { let airy = self.settings[2].clamp(0.0, 10.0); for w in self.winds() { (w.vibrato, w.airy) = (WOODS[model].1 * much, airy); } }
            OrchestralBrass => { let usual = if model == 4 { 0.1 } else { BRASS[model].1 }; for w in self.winds() { w.vibrato = usual * much; } }
            FreeReed => for v in self.reeds() { v.tremble = if model == 1 { 0.25 * much } else { 0.0 }; },
            ChromaticPercussion => { let hard = self.settings[2].clamp(0.0625, 16.0); for b in self.bars() { (b.fan_hz, b.hard) = (if model == 2 { much } else { 0.0 }, hard); } }
            Singer => { let much = self.settings[2]; for v in self.singers() { v.vibrato = if model == 0 { 0.5 } else { 0.4 } * much; } }
            PipeOrgan | PluckedString => {}
        }
    }

    /// One player plays one line.
    fn solo(&self) -> bool { matches!(self.family, SoloStrings | Woodwind) || matches!(self.family, OrchestralBrass) && self.model < 4 || self.family == Singer && self.model == 0 }
    /// All notes sound through one body.
    fn shares(&self) -> bool { matches!(self.family, SoloStrings | PluckedString) }
    /// A note that dies away while its key is down.
    fn dies(&self) -> bool { matches!(self.family, PluckedString | ChromaticPercussion) }

    /// The lowest and the highest key that this instrument reaches.
    fn range(&self) -> (f32, f32) {
        match self.family { SoloStrings => Violin::range(STRINGS[self.model].0), StringSection => (28.0, 106.0), PluckedString => (24.0, 108.0), _ => (12.0, 120.0) }
    }
    /// The pitch that a key has on this instrument: what it cannot reach at all sounds in another octave.
    fn reach(&self, pitch: f32) -> f32 {
        let (low, high) = self.range();
        // Far beyond any key a step of an octave would be lost in the number.
        let mut p = pitch.clamp(-1200.0, 1200.0);
        while p < low { p += 12.0; }
        while p > high { p -= 12.0; }
        p
    }

    /// How far a note is bent now. There is an end where the fingerboard ends, or the shortest tube, and below 16 Hz, where
    /// no pitch is heard. A string that is plucked may be pulled on, but one that grazes its bridge is thrown by more than an octave.
    fn bend(&self, s: usize) -> f32 {
        let (seat, plucked) = (&self.seats[s], self.family == PluckedString);
        let most = if plucked && matches!(PLUCKED[self.model], plucked::Kind::Shamisen | plucked::Kind::Sitar) { 12.0 } else { 48.0 };
        let top = if plucked { 120.0 } else { self.range().1 };
        seat.now[0].clamp(-most, most).min(top - seat.pitch).max(12.0 - seat.pitch)
    }

    /// `articulation` is a number of the list in the descriptor, 0 for a plain note.
    pub fn note_on(&mut self, id: u64, pitch: f32, velocity: f32, articulation: u32) {
        if !self.ready || !pitch.is_finite() || velocity.is_nan() { return; }
        let (pitch, velocity, near) = (self.reach(pitch), velocity.clamp(0.0, 1.0), (TOGETHER * self.rate) as u32);
        let latest = |s: &[Seat], f: fn(&Seat) -> u32| (0..s.len()).min_by_key(|i| f(&s[*i]));
        // A slur: from the latest note that is held, or, if it is written as one, from the one that has just ended.
        let seats = &self.seats[..self.count];
        let asked = articulation == LEGATO && !self.dies();
        let from = latest(seats, |s| if s.down { s.began } else { u32::MAX }).filter(|i| self.solo() && seats[*i].down && seats[*i].began >= near)
            .or(latest(seats, |s| if s.down { u32::MAX } else { s.ended }).filter(|i| asked && !seats[*i].down && seats[*i].ended < near));
        if let Some(s) = from {
            if self.seats[s].down { let old = self.seats[s]; if let Some(free) = self.under.iter_mut().find(|u| u.is_none()) { *free = Some(Under { id: old.id, pitch: old.pitch, velocity: old.velocity, want: old.want, seat: s }); } }
            else if self.seats[s].next.is_none() { self.hold(s); }
            return self.start(s, id, pitch, velocity, Stroke::Legato);
        }
        let s = self.seat(pitch, near);
        self.start(s, id, pitch, velocity, if articulation == STACCATO { Stroke::Staccato } else { Stroke::Detache });
    }

    /// Who takes a new note.
    fn seat(&mut self, pitch: f32, near: u32) -> usize {
        let seats = &self.seats[..self.count];
        // A soloist goes on with the same instrument. Only a chord needs more.
        if self.solo() { return seats.iter().position(|s| !(s.down && s.began < near)).unwrap_or(0); }
        // A key has one bar.
        if self.family == ChromaticPercussion { if let Some(i) = seats.iter().position(|s| s.sounds && s.pitch == pitch && s.next.is_none()) { return i; } }
        let round = |i: usize| (self.next + i) % self.count;
        let free = (0..self.count).map(round).find(|i| !seats[*i].sounds && !seats[*i].held);
        let s = free.or_else(|| (0..self.count).map(round).filter(|i| !seats[*i].held).max_by_key(|i| seats[*i].ended)).unwrap_or_else(|| (0..self.count).max_by_key(|i| seats[*i].began).unwrap_or(0));
        self.next = (s + 1) % self.count;
        s
    }

    fn start(&mut self, s: usize, id: u64, pitch: f32, velocity: f32, stroke: Stroke) {
        let slur = stroke == Stroke::Legato;
        // Another bar, tongue or throat takes over: what rings fades within 3 ms.
        let other = matches!(self.family, ChromaticPercussion) && self.seats[s].pitch != pitch || !slur && matches!(self.family, FreeReed) || !slur && self.family == Singer && self.model == 1;
        // Nor can a slur come from a note that has not begun because the one before still fades.
        let rings = self.seats[s].sounds && (other || self.seats[s].next.is_some());
        // A string whose place on the list is needed is damped.
        if self.family == PluckedString && self.seats[s].held { self.release(s); }
        // The looks begin with the sound, so that they do not depend on how the silence before was cut into blocks.
        if self.silent() { self.clock = 0; }
        // What is still heard keeps its volume and goes from there to that of the new note. The strings of a soloist share it.
        let heard = |s: &Seat| (s.sounds && (s.began > 0 || s.rang)).then_some(s.now[2]);
        let volume = if self.family == SoloStrings { self.seats[..self.count].iter().find_map(heard) } else { heard(&self.seats[s]) };
        let seat = &mut self.seats[s];
        *seat = Seat { id, pitch, velocity, down: true, held: true, sounds: true, began: 0, now: [0.0, 0.0, volume.unwrap_or(1.0)], rang: volume.is_some(), fade: if rings { seat.fade } else { 1.0 }, next: if rings { Some((pitch, velocity)) } else { None }, ..Seat::FREE };
        if !rings { self.sound(s, stroke); }
    }

    fn sound(&mut self, s: usize, stroke: Stroke) {
        let Seat { pitch, velocity, id, .. } = self.seats[s];
        let (slur, rate) = (stroke == Stroke::Legato, self.rate as f64);
        match self.family {
            SoloStrings => self.violins()[0].play(s as u64 + 1, pitch as f64, velocity as f64, stroke),
            StringSection => { let stroke = if self.model == 1 { Stroke::Tremolo } else { stroke }; self.violins()[s].play(1, pitch as f64, velocity as f64, stroke) }
            Woodwind | OrchestralBrass | PipeOrgan => for r in 0..self.ranks {
                // A stop that is shut has no wind.
                if self.family == PipeOrgan && self.settings[r] <= 0.0 { continue; }
                let (kind, step, ..) = self.rank(r);
                // The smallest pipes of an organ repeat the octave below.
                let mut pitch = pitch + step; while pitch > 120.0 { pitch -= 12.0; }
                if let Some(t) = learnt(kind, pitch as f64, rate) { let i = s * self.ranks + r; self.winds()[i].note(&t, velocity as f64, slur); self.blows[i] = true; }
            },
            FreeReed => { let set = if self.model == 0 { ACCORDION } else { HARMONICA }; let bend = self.bend(s); let v = &mut self.reeds()[s]; v.bend = bend; v.note(pitch, velocity, set) }
            PluckedString => self.strings().note(id, pitch, velocity),
            ChromaticPercussion => self.bars()[s].note(pitch, velocity),
            Singer => { let vowel = self.settings[1]; self.singers()[s].note(pitch, velocity, vowel, slur) }
        }
    }

    fn hold(&mut self, s: usize) {
        match self.family {
            SoloStrings => self.violins()[0].hold(s as u64 + 1), StringSection => self.violins()[s].hold(1),
            Woodwind | OrchestralBrass | PipeOrgan => for r in 0..self.ranks { let i = s * self.ranks + r; self.winds()[i].hold(); },
            FreeReed => self.reeds()[s].hold(), Singer => self.singers()[s].hold(), PluckedString | ChromaticPercussion => {}
        }
    }

    fn release(&mut self, s: usize) {
        (self.seats[s].held, self.seats[s].ended) = (false, 0);
        let id = self.seats[s].id;
        match self.family {
            SoloStrings => self.violins()[0].off(s as u64 + 1), StringSection => self.violins()[s].off(1),
            Woodwind | OrchestralBrass | PipeOrgan => for r in 0..self.ranks { let i = s * self.ranks + r; self.winds()[i].off(); },
            FreeReed => self.reeds()[s].off(), PluckedString => self.strings().off(id), Singer => self.singers()[s].off(),
            ChromaticPercussion => if self.seats[s].next.is_none() { self.bars()[s].off() },
        }
    }

    pub fn note_off(&mut self, id: u64) {
        if !self.ready { return; }
        for u in &mut self.under { if u.is_some_and(|u| u.id == id) { *u = None; } }
        let Some(s) = (0..self.count).find(|s| self.seats[*s].down && self.seats[*s].id == id) else { return };
        // Back to the key that is still down.
        if let Some(back) = self.under.iter_mut().rev().find(|u| u.is_some_and(|u| u.seat == s)).and_then(Option::take) {
            self.start(s, back.id, back.pitch, back.velocity, Stroke::Legato);
            let seat = &mut self.seats[s];
            (seat.want, seat.now[0], seat.now[1], seat.due) = (back.want, back.want[0], back.want[1], true);
            return;
        }
        self.seats[s].down = false;
        if !self.pedal { self.release(s); }
    }

    /// `expression`: 1 pitch in semitones, 2 pressure, 4 volume.
    pub fn express(&mut self, id: u64, expression: u32, value: f32) {
        if !self.ready || !value.is_finite() { return; }
        for u in self.under.iter_mut().flatten().filter(|u| u.id == id) { ask(&mut u.want, expression, value); }
        if self.family == PluckedString && expression == 4 { self.strings().loud(id, value.clamp(0.0, 1.0)); }
        for s in self.seats.iter_mut().filter(|s| s.id == id && (s.held || s.sounds)) {
            ask(&mut s.want, expression, value);
            // At the very start there is nothing to glide from.
            if s.began == 0 { s.now = [s.want[0], s.want[1], if s.rang { s.now[2] } else { s.want[2] }]; s.due = true; }
        }
    }

    pub fn silent(&self) -> bool { !self.ready || self.seats[..self.count].iter().all(|s| !s.sounds && !s.held) }

    /// A look at all seats: who has become silent, which note can take over, and bends and swells a little further on their way.
    fn control(&mut self) {
        let (long, dies, shared) = ((0.1 * self.rate) as u32, self.dies(), self.shares());
        let most = self.seats[..self.count].iter().fold(0.0f32, |m, s| m.max(s.most));
        // A string that is turned down has not died away.
        let waits = self.family == PluckedString && self.strings().waits();
        // Tubes and throats are costly to change, and glide from one change to the next by themselves.
        let heavy = matches!(self.family, Woodwind | OrchestralBrass | PipeOrgan | Singer);
        let blown = heavy || self.family == FreeReed;
        for s in 0..self.count {
            let seat = &mut self.seats[s];
            if !seat.sounds { continue; }
            // Below -120 dB nobody hears it, nor below -100 dB long after a breath or a bellows has stopped.
            let least = if blown && !seat.held && seat.ended > long * 20 { 1e-5 } else { 1e-6 };
            seat.quiet = if if shared { most } else { seat.most } > least || waits || seat.began == 0 { 0 } else { seat.quiet.saturating_add(CONTROL as u32) };
            seat.most = 0.0;
            if seat.quiet > long && (dies || !seat.held) { seat.sounds = false; seat.held &= seat.down; continue; }
            if seat.next.is_some() { if seat.fade <= 0.0 { self.take_over(s); } continue; }
            let was = seat.now;
            for i in 0..2 { let d = seat.want[i] - seat.now[i]; seat.now[i] = if d.abs() < 1e-3 { seat.want[i] } else { seat.now[i] + 0.15 * d }; }
            seat.due |= was[..2] != seat.now[..2];
            if !seat.due && self.family != Singer || heavy && self.clock % HEAVY != 0 && seat.began >= HEAVY as u32 { continue; }
            let bend = self.bend(s); let seat = &mut self.seats[s];
            let (pitch, loud, id) = (seat.pitch + bend, seat.velocity + (1.0 - seat.velocity) * seat.now[1], seat.id);
            seat.due = false;
            match self.family {
                SoloStrings | StringSection => { let (v, id) = if self.family == SoloStrings { (0, s as u64 + 1) } else { (s, 1) }; let v = &mut self.violins()[v]; v.bend(id, pitch as f64); v.swell(id, loud as f64); }
                // A tube that is still changing its length takes it at the next look.
                Woodwind | OrchestralBrass | PipeOrgan => { let by = (bend as f64 / 12.0).exp2_s(); for r in 0..self.ranks { let i = s * self.ranks + r; if !self.winds()[i].lead(loud as f64, by, HEAVY as u32) { self.seats[s].due = true; } } }
                FreeReed => { let v = &mut self.reeds()[s]; v.bend = bend; v.swell(loud); }
                PluckedString => self.strings().bend(id, pitch),
                Singer => { let vowel = self.settings[1]; let v = &mut self.singers()[s]; v.bend(pitch); v.swell(loud, vowel); }
                // A bar cannot be bent.
                ChromaticPercussion => {}
            }
        }
        if self.family == PipeOrgan { self.stops_from = self.stops; for (a, b) in self.stops.iter_mut().zip(self.settings) { let d = b - *a; *a = if d.abs() < 1e-3 { b } else { *a + 0.1 * d }; }
            // The pipes of a stop that is shut are not blown, once they have fallen silent.
            for i in 0..self.count * self.ranks { self.blows[i] = self.stops[i % self.ranks].max(self.stops_from[i % self.ranks]) > 0.0 || self.winds()[i].sounds(); }
        }
    }

    /// Up to `CONTROL` samples at the rate of the models.
    fn stretch(&mut self, left: &mut [f32], right: &mut [f32]) {
        let (slow, quick) = (240.0 / self.rate, 1.0 / (0.003 * self.rate));
        if self.shares() {
            if !self.seats[..self.count].iter().any(|s| s.sounds) { return; }
            if self.family == PluckedString {
                // Each string has its own volume on the way to the body.
                let (p, mut most) = (self.strings(), 0.0f32);
                for (l, r) in left.iter_mut().zip(right) { let x = p.next(); *l += x[0]; *r += x[1]; most = most.max(x[0].abs()).max(x[1].abs()); }
                for s in self.seats[..self.count].iter_mut().filter(|s| s.sounds) { s.most = s.most.max(most); }
                return;
            }
            // A soloist has one bow, and the volume is that of the latest note it holds.
            let Some(s) = (0..self.count).rev().filter(|s| self.seats[*s].sounds).min_by_key(|s| (!self.seats[*s].held, self.seats[*s].began)) else { return };
            let mut way = Way::of(&self.seats[s], slow, quick);
            let mut x = [[0.0; 2]; BLOCK]; self.violins()[0].block(&mut x[..left.len()]); let mut x = x.into_iter(); way.add(left, right, || x.next().unwrap_or_default());
            for s in self.seats[..self.count].iter_mut().filter(|s| s.sounds) { (s.now[2], s.most) = (way.volume, s.most.max(way.most)); }
            return;
        }
        // Winds play four at a time, and are mixed in the order of their seats.
        let mut blown = [[0.0; BLOCK]; SEATS];
        if matches!(self.family, Woodwind | OrchestralBrass | PipeOrgan) {
            let (mut who, mut n) = ([0u8; SEATS], 0);
            for s in 0..self.count { for r in 0..self.ranks {
                if !self.seats[s].sounds { continue; }
                let i = s * self.ranks + r;
                if (self.family != PipeOrgan || self.blows[i]) && n < SEATS { who[n] = i as u8; n += 1; }
            } }
            four::play(self.winds(), &who[..n], left.len(), &mut blown);
        }
        for s in 0..self.count {
            if !self.seats[s].sounds { continue; }
            let mut way = Way::of(&self.seats[s], slow, quick);
            match self.family {
                StringSection => { let mut x = [[0.0; 2]; BLOCK]; self.violins()[s].block(&mut x[..left.len()]); let mut x = x.into_iter(); way.add(left, right, || x.next().unwrap_or_default()); }
                FreeReed => { let v = &mut self.reeds()[s]; way.add(left, right, || [v.next(); 2]); }
                ChromaticPercussion => { let v = &mut self.bars()[s]; way.add(left, right, || [v.next(); 2]); }
                Singer => { let v = &mut self.singers()[s]; way.add(left, right, || v.next()); }
                _ => {
                    let mut ramp = Ramp::new(way, left.len());
                    for r in 0..self.ranks {
                        let (_, _, g, pan) = self.rank(r);
                        let x = &mut blown[(s * self.ranks + r).min(SEATS - 1)];
                        let g = if self.family != PipeOrgan { g } else {
                            let (from, to) = (self.stops_from[r], self.stops[r]);
                            if from == to { to } else {
                                let at = self.clock % CONTROL;
                                for (i, x) in x[..left.len()].iter_mut().enumerate() { *x *= from + (to - from) * ((at + i + 1) as f32 / CONTROL as f32); }
                                1.0
                            }
                        };
                        ramp.add(left, right, x, [g * (1.0 - pan), g * (1.0 + pan)]);
                    }
                    way = ramp.way;
                }
            }
            let seat = &mut self.seats[s];
            (seat.now[2], seat.fade, seat.most) = (way.volume, way.fade, seat.most.max(way.most));
        }
    }

    /// The old note of a seat has faded, and the new one begins on a fresh instrument.
    fn take_over(&mut self, s: usize) {
        let (rate, model) = (self.rate, self.model);
        match self.family {
            FreeReed => self.reeds()[s] = Reeds::new(rate, model == 1), ChromaticPercussion => self.bars()[s] = Bar::new(BARS[model], rate),
            Singer => self.singers()[s] = Singers::new(rate, true, if model == 0 { 1 } else { 4 }), _ => {}
        }
        self.shake();
        let seat = &mut self.seats[s]; (seat.next, seat.fade, seat.now[2]) = (None, 1.0, seat.want[2]);
        self.sound(s, Stroke::Detache);
        if !self.seats[s].held { self.release(s); }
    }

    /// Samples at the rate of the models.
    fn run(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0); right.fill(0.0);
        let mut at = 0;
        while at < left.len() {
            if self.clock % CONTROL == 0 { self.control(); }
            let n = (CONTROL - self.clock % CONTROL).min(left.len() - at);
            self.stretch(&mut left[at..at + n], &mut right[at..at + n]);
            for s in &mut self.seats[..self.count] { (s.began, s.ended) = (s.began.saturating_add(n as u32), s.ended.saturating_add(if s.held { 0 } else { n as u32 })); }
            self.clock = self.clock.wrapping_add(n); at += n;
        }
        let g = LEVELS[self.family.first() + self.model];
        for x in left.iter_mut().chain(right) { *x *= g; }
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.silent() && self.resample.still() { left.fill(0.0); right.fill(0.0); return; }
        if self.resample.same() { return self.run(left, right); }
        let (mut a, mut b, mut made, mut used, mut missing) = ([0.0; BLOCK], [0.0; BLOCK], 0, 0, self.resample.needs(left.len()));
        for (l, r) in left.iter_mut().zip(right) {
            while self.resample.wants() {
                if used == made { (made, used) = (missing.clamp(1, BLOCK), 0); missing -= missing.min(made); self.run(&mut a[..made], &mut b[..made]); }
                self.resample.push([a[used], b[used]]); used += 1;
            }
            [*l, *r] = self.resample.pull();
        }
    }
}
