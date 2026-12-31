//! The hands of the player: which string a note goes to, and when each string of a stroke is met.
use plucked_string_core::{
    event::PlayEvent,
    instrument::{Fretboard, Instrument, MOST_STRINGS},
    math::{floor_f32, Rng},
    string_wg::{Articulation, PickDirection},
    strum::{chord_change_lift_sec, plan_strum, StrumParams, StrumStroke},
};

const WAITING: usize = 16;
/// A stroke has at least this many notes. One or two are plucked together.
const STROKE: usize = 3;
const NEVER: u32 = u32::MAX;
const SEED: u64 = 0x5047_a070_2026_1231;

/// A note between its event and its pluck.
#[derive(Copy, Clone)]
struct Waiting {
    id: u64,
    pitch: f32,
    velocity: f32,
    articulation: Articulation,
    direction: PickDirection,
    /// None: the instrument chooses.
    place: Option<(usize, i32)>,
    /// Frames until the pluck, and how many it were at first.
    delay: u32,
    offset: u32,
    /// Frames until the finger leaves the string, or `NEVER`.
    lift: u32,
    /// In frames as written, 0 when nobody knows.
    length: u32,
    bend: f32,
    pressure: f32,
    timbre: Option<f32>,
    volume: f32,
    planned: bool,
}

pub struct Hand {
    pub strum: StrumParams,
    pub strummed: bool,
    /// Plain notes are slapped with the thumb on the low strings and popped on the high ones.
    pub slap: bool,
    pub bpm: f32,
    rate: f32,
    waiting: [Option<Waiting>; WAITING],
    /// Notes that the hand will leave, and the frames until then.
    lifts: [(u64, u32); MOST_STRINGS],
    /// The latest note. A slur stays on its string.
    latest: u64,
    timbre: bool,
    rng: Rng,
}

fn is_slur(a: Articulation) -> bool {
    matches!(a, Articulation::Hammer | Articulation::Pull | Articulation::Slide | Articulation::Gliss)
}

impl Hand {
    pub fn new(rate: f32) -> Self {
        Self {
            strum: StrumParams::default_const(),
            strummed: false,
            slap: false,
            bpm: 120.0,
            rate,
            waiting: [None; WAITING],
            lifts: [(0, NEVER); MOST_STRINGS],
            latest: 0,
            timbre: false,
            rng: Rng::new(SEED),
        }
    }

    /// Keeps the settings and the tempo.
    pub fn reset(&mut self) {
        (self.waiting, self.lifts) = ([None; WAITING], [(0, NEVER); MOST_STRINGS]);
        (self.latest, self.timbre, self.rng) = (0, false, Rng::new(SEED));
    }

    pub fn idle(&self) -> bool {
        self.waiting.iter().all(Option::is_none)
    }

    pub fn note_on(&mut self, id: u64, pitch: f32, velocity: f32, articulation: u32, length: u32) {
        let articulation = Articulation::from_id(articulation);
        let note = Waiting { id, pitch, velocity, articulation, direction: PickDirection::Auto, place: None, delay: 0, offset: 0, lift: NEVER, length, bend: 0.0, pressure: 0.0, timbre: None, volume: 1.0, planned: false };
        if let Some(free) = self.waiting.iter_mut().find(|w| w.is_none()) {
            *free = Some(note);
        }
    }

    pub fn note_off(&mut self, x: &mut dyn Instrument, id: u64, velocity: f32) {
        if let Some(w) = self.waiting.iter_mut().flatten().find(|w| w.id == id) {
            // It sounds as long as written, only later. `stroke` adds the delay of one that has no plan yet.
            w.lift = w.lift.min(w.offset);
        } else {
            self.forget(id);
            x.handle_event(PlayEvent::NoteOff { event_id: id, release_velocity: if velocity > 0.0 { velocity } else { 0.5 } });
        }
    }

    fn forget(&mut self, id: u64) {
        self.lifts.iter_mut().filter(|l| l.0 == id).for_each(|l| l.1 = NEVER);
    }

    pub fn express(&mut self, x: &mut dyn Instrument, id: u64, expression: u32, value: f32) {
        if !value.is_finite() {
            return;
        }
        if let Some(w) = self.waiting.iter_mut().flatten().find(|w| w.id == id) {
            match expression {
                1 => w.bend = value,
                2 => w.pressure = value,
                3 => w.timbre = Some(value.clamp(0.0, 1.0)),
                4 => w.volume = value.clamp(0.0, 1.0),
                _ => {}
            }
        } else if expression == 1 {
            x.handle_event(PlayEvent::PitchBend { event_id: id, semitones: value });
        } else if expression == 2 {
            x.handle_event(PlayEvent::Pressure { event_id: id, value });
        }
    }

    /// Decides about the notes that came since the last call: strings, frets, and the times of a stroke.
    fn plan(&mut self, x: &dyn Instrument) {
        let (mut fresh, mut count) = ([0usize; WAITING], 0);
        for (i, w) in self.waiting.iter_mut().enumerate() {
            if let Some(w) = w.as_mut().filter(|w| !w.planned) {
                w.planned = true;
                fresh[count] = i;
                count += 1;
            }
        }
        if !self.strummed || count < STROKE {
            return;
        }
        let pitch = |i: usize| self.waiting[i].map_or(0.0, |w| w.pitch);
        let down = pitch(fresh[0]) <= pitch(fresh[count - 1]);
        // From the highest.
        fresh[..count].sort_unstable_by(|a, b| pitch(*b).total_cmp(&pitch(*a)));
        // The highest ones and the lowest.
        let board = x.fretboard();
        let usable = board.frets[..board.count].iter().filter(|f| **f > 0).count();
        while count > usable {
            count -= 1;
            self.waiting[fresh[count - 1]] = None;
            fresh[count - 1] = fresh[count];
        }
        let mut pitches = [0.0; MOST_STRINGS];
        for (p, i) in pitches.iter_mut().zip(&fresh[..count]) {
            *p = self.waiting[*i].map_or(0.0, |w| w.pitch);
        }
        // A chord that no hand can grip is left to the instrument, note by note.
        if let Some(strings) = shape(&board, &pitches[..count]) {
            for (i, s) in fresh[..count].iter().zip(strings) {
                if let Some(w) = &mut self.waiting[*i] {
                    w.place = Some((s, floor_f32(w.pitch - board.open[s] + 0.5) as i32));
                }
            }
            self.stroke(&fresh[..count], down);
        }
    }

    /// Spreads a chord over the time that the hand needs. The first string sounds when the chord is written.
    fn stroke(&mut self, notes: &[usize], down: bool) {
        const N: usize = MOST_STRINGS;
        let (mut voicing, mut of) = ([None; N], [usize::MAX; N]);
        let (mut sum, mut length, mut articulation) = (0.0, 0, Articulation::Normal);
        for &i in notes {
            let Some((w, (s, fret))) = self.waiting[i].and_then(|w| Some((w, w.place?))) else { continue };
            // From the last string.
            voicing[N - 1 - s] = Some(fret);
            of[s] = i;
            sum += w.velocity;
            length = length.max(w.length);
            articulation = w.articulation;
        }
        let velocity = (sum / notes.len() as f32).max(0.01);
        let beats = if length > 0 { length as f32 / self.rate * self.bpm / 60.0 } else { 1.0 };
        let stroke = StrumStroke { voicing, down, velocity, bpm: self.bpm, duration_beats: beats, articulation, is_arp: false, is_fermata: false, soft_thumb: false };
        let plan = plan_strum(&self.strum, &stroke, &mut self.rng);
        let first = plan.as_slice().iter().fold(f32::MAX, |m, h| m.min(h.offset_sec));
        let gap = (chord_change_lift_sec(&self.strum, self.bpm, voicing) * self.rate) as u32;
        for hit in plan.as_slice() {
            let i = core::mem::replace(&mut of[hit.string as usize - 1], usize::MAX);
            let Some(w) = self.waiting.get_mut(i).and_then(Option::as_mut) else { continue };
            w.delay = ((hit.offset_sec - first) * self.rate) as u32;
            w.offset = w.delay;
            w.velocity = (hit.velocity * w.velocity / velocity).clamp(0.02, 1.0);
            w.direction = hit.direction;
            if w.lift != NEVER {
                w.lift = w.lift.saturating_add(w.delay);
            } else if w.length > 0 && w.articulation != Articulation::LetRing {
                w.lift = w.length.saturating_sub(gap).max(w.length / 2).max(w.delay);
            }
        }
        // The hand does not reach the others.
        for i in of {
            if let Some(w) = self.waiting.get_mut(i) {
                *w = None;
            }
        }
    }

    fn pluck(&mut self, x: &mut dyn Instrument, mut w: Waiting) {
        let board = x.fretboard();
        if is_slur(w.articulation) {
            // It goes on where the latest note sounds, if the string reaches it.
            let reach = |s: &usize| (0..=board.frets[*s]).contains(&(floor_f32(w.pitch - board.open[*s] + 0.5) as i32));
            w.place = x.string_of(self.latest).filter(reach).map(|s| (s, floor_f32(w.pitch - board.open[s] + 0.5) as i32)).or(w.place);
        }
        if self.slap && w.articulation == Articulation::Normal {
            w.articulation = if w.pitch < board.open[1] { Articulation::Slap } else { Articulation::Pop };
        }
        match w.timbre {
            Some(value) => x.handle_event(PlayEvent::Timbre { event_id: w.id, value }),
            None if self.timbre => x.free_pick_position(),
            None => {}
        }
        self.timbre = w.timbre.is_some();
        x.handle_event(PlayEvent::NoteOn {
            event_id: w.id,
            pitch_semitones: w.pitch,
            velocity: w.velocity * w.volume,
            articulation: w.articulation,
            string: w.place.map(|(s, _)| s as u8 + 1),
            fret: w.place.map(|(_, fret)| fret),
            pick_direction: w.direction,
            harmonic_node: 0,
        });
        if w.bend != 0.0 {
            x.handle_event(PlayEvent::PitchBend { event_id: w.id, semitones: w.bend });
        }
        if w.pressure != 0.0 {
            x.handle_event(PlayEvent::Pressure { event_id: w.id, value: w.pressure });
        }
        self.latest = w.id;
        if w.lift != NEVER {
            if let Some(free) = self.lifts.iter_mut().find(|l| l.1 == NEVER) {
                *free = (w.id, w.lift);
            }
        }
    }

    pub fn process(&mut self, x: &mut dyn Instrument, left: &mut [f32], right: &mut [f32]) {
        self.plan(x);
        let (mut at, frames) = (0, left.len());
        while at < frames {
            for i in 0..WAITING {
                if let Some(w) = self.waiting[i].filter(|w| w.delay == 0) {
                    self.waiting[i] = None;
                    self.pluck(x, w);
                }
            }
            for l in self.lifts.iter_mut().filter(|l| l.1 == 0) {
                l.1 = NEVER;
                x.handle_event(PlayEvent::NoteOff { event_id: l.0, release_velocity: 0.5 });
            }
            let next = self.waiting.iter().flatten().map(|w| w.delay).chain(self.lifts.map(|l| l.1)).fold((frames - at) as u32, u32::min);
            let end = at + next as usize;
            x.process_block(&mut left[at..end], &mut right[at..end]);
            let pass = |t: &mut u32| if *t != NEVER { *t = t.saturating_sub(next) };
            self.lifts.iter_mut().for_each(|l| pass(&mut l.1));
            self.waiting.iter_mut().flatten().for_each(|w| {
                w.delay -= next;
                pass(&mut w.lift);
            });
            at = end;
        }
    }
}

/// Strings for a chord whose notes come from the highest: one note each, higher notes on higher strings, with the least
/// stretch of the hand and then the lowest frets.
pub fn shape(board: &Fretboard, pitches: &[f32]) -> Option<[usize; MOST_STRINGS]> {
    // A string that is tuned higher than its neighbours, as on the ukulele, has another place in this order.
    let mut order: [usize; MOST_STRINGS] = core::array::from_fn(|s| s);
    order[..board.count].sort_unstable_by(|a, b| board.open[*b].total_cmp(&board.open[*a]));
    let mut best: Option<((i32, i32), [usize; MOST_STRINGS])> = None;
    for mask in 1u32..1 << board.count {
        if mask.count_ones() as usize != pitches.len() {
            continue;
        }
        let (mut strings, mut rest) = ([0; MOST_STRINGS], mask);
        let (mut low, mut high, mut sum, mut fits) = (i32::MAX, 0, 0, true);
        for (n, pitch) in pitches.iter().enumerate() {
            let s = order[rest.trailing_zeros() as usize];
            rest &= rest - 1;
            strings[n] = s;
            let fret = floor_f32(pitch - board.open[s] + 0.5) as i32;
            fits &= board.frets[s] > 0 && (0..=board.frets[s]).contains(&fret);
            if fret > 0 {
                (low, high) = (low.min(fret), high.max(fret));
            }
            sum += fret;
        }
        let cost = (if high > 0 { high - low } else { 0 }, sum);
        if fits && best.is_none_or(|(least, _)| cost < least) {
            best = Some((cost, strings));
        }
    }
    best.map(|(_, strings)| strings)
}
