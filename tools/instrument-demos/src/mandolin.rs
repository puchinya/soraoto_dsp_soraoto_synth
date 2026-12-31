//! Demos of the mandolins: dry as from the microphones, and in a small room for listening only.

use std::path::Path;

use mandolin_core::profile::{Model, STANDARD_TUNING};
use mandolin_core::{MandolinEngine, MandolinParamId as P};
use plucked_string_core::event::PlayEvent;
use plucked_string_core::math::Rng;
use plucked_string_core::string_wg::{Articulation as A, PickDirection as D};
use plucked_string_core::strum::{plan_strum, StrumParams, StrumStroke};

use crate::acoustic_bass::room;
use crate::{write_wav_stereo_16, Timeline, SAMPLE_RATE};

/// Frets of the pairs G D A E.
type Chord = [i32; 4];

/// Beat, length in beats, string, fret, velocity.
type Step = (f32, f32, u8, i32, f32, A);

struct Score {
    t: Timeline,
    bpm: f32,
    held: [u64; 4],
    rng: Rng,
}

impl Score {
    fn new(bpm: f32) -> Self {
        Self { t: Timeline::new(), bpm, held: [0; 4], rng: Rng::new(7) }
    }

    fn sec(&self, beat: f32) -> f32 {
        0.1 + beat * 60.0 / self.bpm
    }

    fn on(&mut self, sec: f32, string: u8, fret: i32, velocity: f32, articulation: A, pick_direction: D) -> u64 {
        let id = self.t.alloc_id();
        let open = STANDARD_TUNING[string as usize - 1];
        let harmonic = articulation == A::Harmonic;
        self.t.push_sec(sec, PlayEvent::NoteOn {
            event_id: id, pitch_semitones: open + if harmonic { 12.0 } else { fret as f32 }, velocity, articulation, string: Some(string),
            fret: Some(if harmonic { 0 } else { fret }), pick_direction, harmonic_node: if harmonic { 12 } else { 0 },
        });
        id
    }

    fn off(&mut self, sec: f32) {
        for id in std::mem::take(&mut self.held) {
            self.t.push_sec(sec, PlayEvent::NoteOff { event_id: id, release_velocity: 0.5 });
        }
    }

    fn strum(&mut self, beat: f32, beats: f32, chord: Chord, down: bool, velocity: f32, articulation: A) {
        let stroke = StrumStroke {
            voicing: chord.map(Some), down, velocity, bpm: self.bpm, duration_beats: beats, articulation, is_arp: false, is_fermata: beats > 3.0, soft_thumb: false,
        };
        let plan = plan_strum(&StrumParams::default_const(), &stroke, &mut self.rng);
        for hit in plan.as_slice() {
            let at = (self.sec(beat) + hit.offset_sec).max(0.0);
            self.held[hit.voicing_idx] = self.on(at, hit.string, hit.fret, hit.velocity, articulation, hit.direction);
        }
    }

    /// Strokes of a bar: beat, length, down, velocity, articulation.
    fn bars(&mut self, chords: &[Chord], pattern: &[(f32, f32, bool, f32, A)]) {
        for (bar, chord) in chords.iter().enumerate() {
            for &(at, beats, down, velocity, articulation) in pattern {
                self.strum(4.0 * bar as f32 + at, beats, *chord, down, velocity, articulation);
            }
        }
    }

    fn line(&mut self, steps: &[Step]) {
        for (n, &(at, beats, string, fret, velocity, articulation)) in steps.iter().enumerate() {
            // A finger that slides or hammers needs a string that still sounds.
            let legato = steps[n + 1..].iter().find(|s| s.2 == string).filter(|s| matches!(s.5, A::Slide | A::Gliss | A::Hammer | A::Pull));
            let beats = legato.map_or(beats, |s| s.0 - at + 0.1);
            let id = self.on(self.sec(at), string, fret, velocity, articulation, if (at * 4.0).round() as i32 % 2 == 0 { D::Down } else { D::Up });
            self.t.push_sec(self.sec(at + beats), PlayEvent::NoteOff { event_id: id, release_velocity: 0.3 });
        }
    }

    /// Equal steps of `step` beats, picked down and up in turn, each on the highest pair that has it in reach. 0 is a rest.
    fn run(&mut self, from: f32, step: f32, pitches: &[i32]) {
        for (n, &pitch) in pitches.iter().enumerate().filter(|(_, p)| **p > 0) {
            let string = STANDARD_TUNING.iter().position(|open| pitch >= *open as i32).unwrap_or(3);
            let at = from + n as f32 * step;
            let beat = if n % 4 == 0 { 0.80 } else if n % 2 == 0 { 0.66 } else { 0.56 };
            let id = self.on(self.sec(at), string as u8 + 1, pitch - STANDARD_TUNING[string] as i32, beat, A::Normal, if n % 2 == 0 { D::Down } else { D::Up });
            let rests = pitches[n + 1..].iter().take_while(|p| **p == 0).count() as f32;
            self.t.push_sec(self.sec(at + step * (rests + 0.95)), PlayEvent::NoteOff { event_id: id, release_velocity: 0.3 });
        }
    }

    fn play(mut self, model: Model, params: &[(P, f32)], sec: f32) -> [Vec<f32>; 2] {
        let mut e = Box::new(MandolinEngine::new(model));
        for (id, v) in params {
            e.set_param(*id, *v);
        }
        e.prepare(SAMPLE_RATE);
        let (l, r) = self.t.play(&mut *e, sec, MandolinEngine::handle_event, MandolinEngine::process_block);
        [l, r]
    }
}

const G: Chord = [0, 0, 2, 3];
const C: Chord = [0, 2, 3, 0];
const D7: Chord = [2, 0, 3, 2];
const EM: Chord = [0, 2, 2, 0];
const AM: Chord = [2, 2, 0, 0];
/// Closed shapes, which the hand can let go of.
const G_UP: Chord = [7, 5, 2, 3];
const C_UP: Chord = [5, 2, 3, 3];
const D_UP: Chord = [7, 4, 5, 5];

/// The bass on one and three, the chop on two and four.
const CHOP: &[(f32, f32, bool, f32, A)] = &[(1.0, 1.0, true, 0.86, A::Brush), (3.0, 1.0, true, 0.90, A::Brush)];

const FOLK: &[(f32, f32, bool, f32, A)] = &[
    (0.0, 1.0, true, 0.76, A::Normal), (1.0, 0.5, true, 0.62, A::Normal), (1.5, 0.5, false, 0.50, A::Normal), (2.0, 0.5, true, 0.70, A::Normal),
    (2.5, 0.5, false, 0.52, A::Normal), (3.0, 0.5, true, 0.64, A::Normal), (3.5, 0.5, false, 0.52, A::Normal),
];

/// A fast reel in G, one note for each stroke of the pick.
fn reel() -> Score {
    let mut s = Score::new(112.0);
    let a = [
        67, 69, 71, 74, 76, 74, 71, 74, 79, 76, 74, 71, 69, 71, 69, 67, 64, 67, 69, 71, 72, 71, 69, 67, 69, 71, 72, 74, 76, 74, 72, 69,
        67, 69, 71, 74, 76, 74, 71, 74, 79, 81, 83, 81, 79, 76, 74, 71, 72, 76, 74, 72, 71, 74, 71, 69, 67, 62, 64, 66, 67, 0, 0, 0,
    ];
    let b = [
        79, 0, 83, 79, 86, 83, 79, 83, 84, 83, 81, 79, 78, 79, 81, 78, 76, 0, 79, 76, 84, 79, 76, 79, 78, 76, 74, 73, 74, 76, 78, 81,
        79, 78, 79, 83, 86, 83, 79, 76, 74, 76, 74, 71, 67, 69, 71, 74, 72, 71, 69, 67, 66, 67, 69, 66, 67, 62, 59, 57, 55, 0, 0, 0,
    ];
    s.run(0.0, 0.25, &a);
    s.run(16.0, 0.25, &b);
    s.strum(32.0, 4.0, G, true, 0.8, A::Normal);
    let stop = s.sec(35.0);
    s.off(stop);
    s
}

/// The mandolin as the drum of the band, and two bars of open strings at the end.
fn chopped() -> Score {
    let mut s = Score::new(124.0);
    let song = [(G_UP, 3, 5), (G_UP, 3, 5), (C_UP, 4, 5), (G_UP, 3, 5), (D_UP, 4, 7), (D_UP, 4, 7), (G_UP, 3, 5), (G_UP, 3, 5)];
    s.bars(&song.map(|b| b.0), CHOP);
    for (bar, (_, string, fret)) in song.into_iter().enumerate() {
        for at in [0.0, 2.0] {
            s.line(&[(4.0 * bar as f32 + at, 0.7, string, fret, 0.68, A::Normal)]);
        }
    }
    for (n, chord) in [G, C, G, D7].into_iter().enumerate() {
        let at = 32.0 + 2.0 * n as f32;
        s.strum(at, 1.0, chord, true, 0.8, A::Normal);
        s.strum(at + 1.0, 0.5, chord, true, 0.66, A::Normal);
        s.strum(at + 1.5, 0.5, chord, false, 0.56, A::Normal);
    }
    s.strum(40.0, 4.0, G, true, 0.85, A::Normal);
    let stop = s.sec(43.0);
    s.off(stop);
    s
}

/// A song without words, its long notes held by the tremolo. The second time in thirds and sixths.
fn serenade() -> Score {
    let mut s = Score::new(66.0);
    let tune: [(f32, f32, i32, i32, f32); 18] = [
        (0.0, 1.5, 76, 72, 0.50), (1.5, 0.5, 77, 74, 0.52), (2.0, 1.0, 79, 76, 0.58), (3.0, 2.0, 84, 76, 0.66), (5.0, 1.0, 83, 74, 0.58),
        (6.0, 1.5, 81, 77, 0.62), (7.5, 0.5, 79, 76, 0.54), (8.0, 1.0, 77, 74, 0.52), (9.0, 2.8, 79, 76, 0.56),
        (12.0, 1.5, 81, 77, 0.60), (13.5, 0.5, 83, 79, 0.62), (14.0, 1.0, 84, 81, 0.68), (15.0, 2.0, 88, 84, 0.78), (17.0, 1.0, 86, 83, 0.70),
        (18.0, 1.5, 84, 76, 0.64), (19.5, 0.5, 81, 77, 0.56), (20.0, 1.0, 83, 74, 0.56), (21.0, 3.0, 84, 76, 0.52),
    ];
    for (turn, from) in [(0, 0.0), (1, 24.0)] {
        for (at, beats, high, low, velocity) in tune {
            for (pitch, string, soft) in [(high, 0, 1.0), (low, 1, 0.8)].into_iter().take(1 + turn) {
                let id = s.on(s.sec(from + at), string as u8 + 1, pitch - STANDARD_TUNING[string] as i32, velocity * soft, A::Normal, D::Down);
                let end = s.sec(from + at + 0.99 * beats);
                s.t.push_sec(end, PlayEvent::NoteOff { event_id: id, release_velocity: 0.2 });
            }
        }
    }
    s
}

fn folk() -> Score {
    let mut s = Score::new(104.0);
    s.bars(&[G, C, G, D7, EM, C, D7, G], FOLK);
    s.strum(32.0, 4.0, G, true, 0.7, A::Normal);
    let stop = s.sec(35.5);
    s.off(stop);
    s
}

/// A slow air with slides, hammers, a double stop and harmonics.
const AIR: &[Step] = &[
    (0.0, 0.25, 2, 5, 0.70, A::Normal), (0.25, 1.7, 2, 7, 0.62, A::Slide), (2.0, 0.9, 1, 3, 0.70, A::Normal), (3.0, 0.9, 1, 0, 0.60, A::Normal),
    (4.0, 1.9, 2, 5, 0.68, A::Vibrato), (4.0, 2.9, 4, 0, 0.50, A::Normal), (4.5, 2.4, 3, 0, 0.44, A::Normal), (6.0, 0.25, 2, 2, 0.66, A::Normal), (6.25, 0.6, 2, 3, 0.60, A::Hammer),
    (7.0, 0.9, 2, 0, 0.60, A::Normal), (8.0, 1.9, 3, 2, 0.70, A::Vibrato), (8.0, 2.9, 4, 0, 0.52, A::Normal), (10.0, 0.9, 2, 0, 0.58, A::Normal),
    (11.0, 0.9, 2, 3, 0.62, A::Normal), (12.0, 0.25, 1, 3, 0.80, A::Normal), (12.25, 1.7, 1, 7, 0.74, A::Slide), (12.0, 1.9, 2, 5, 0.55, A::Normal), (14.0, 0.25, 1, 7, 0.70, A::Normal),
    (14.25, 0.25, 1, 5, 0.62, A::Pull), (14.5, 0.45, 1, 3, 0.60, A::Pull), (15.0, 0.9, 1, 0, 0.60, A::Normal),
    (16.0, 3.8, 2, 2, 0.66, A::Normal), (16.0, 3.8, 1, 3, 0.62, A::Normal), (16.0, 3.8, 3, 0, 0.56, A::Normal), (16.0, 3.8, 4, 0, 0.60, A::Normal),
    (20.0, 3.5, 4, 12, 0.72, A::Harmonic), (20.5, 3.0, 3, 12, 0.72, A::Harmonic), (21.0, 2.5, 2, 12, 0.72, A::Harmonic), (21.5, 2.0, 1, 12, 0.72, A::Harmonic),
];

/// Broken chords that ring into each other, as in a study for the classical mandolin.
fn study() -> Score {
    let mut s = Score::new(92.0);
    for (bar, chord) in [G, EM, AM, D7, G, C, D7, G].into_iter().enumerate() {
        for (n, voice) in [0, 1, 2, 3, 2, 1, 2, 3, 0, 2, 1, 3, 2, 3, 2, 1].into_iter().enumerate() {
            let at = 4.0 * bar as f32 + 0.25 * n as f32;
            let velocity = if n % 8 == 0 { 0.74 } else if voice == 3 { 0.62 } else { 0.52 };
            s.line(&[(at, 0.9, 4 - voice as u8, chord[voice], velocity, A::Normal)]);
        }
    }
    s.strum(32.0, 4.0, G, true, 0.6, A::Normal);
    let stop = s.sec(35.5);
    s.off(stop);
    s
}

pub(crate) fn render_all(dir: &Path) {
    println!("Rendering mandolins...");
    let both = |name: &str, x: [Vec<f32>; 2]| {
        for (kind, [l, r]) in [("room", room(&x)), ("dry", x)] {
            let name = format!("{name}_{kind}.wav");
            let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
            write_wav_stereo_16(&dir.join(&name), &l, &r).expect("write wav");
            println!("  {name}: {:.1} s, peak {:.1} dBFS", l.len() as f32 / SAMPLE_RATE, 20.0 * peak.log10());
        }
    };
    both("m1_fhole_reel", reel().play(Model::FHole, &[], 21.0));
    both("m2_fhole_chop", chopped().play(Model::FHole, &[(P::PluckPosition, 0.2)], 23.0));
    both("m3_bowlback_tremolo", serenade().play(Model::BowlBack, &[(P::TremoloRate, 14.0), (P::PluckPosition, 0.22), (P::PickHardness, 0.5)], 46.0));
    both("m4_oval_folk_strum", folk().play(Model::OvalHole, &[], 23.0));
    let mut air = Score::new(69.0);
    air.line(AIR);
    both("m5_oval_slow_air", air.play(Model::OvalHole, &[(P::PluckPosition, 0.22)], 23.0));
    both("m6_bowlback_study", study().play(Model::BowlBack, &[], 25.0));
}
