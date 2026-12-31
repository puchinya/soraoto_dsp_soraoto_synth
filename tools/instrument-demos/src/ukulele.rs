//! Demos of the ukuleles: dry as from the microphones, and in a small room for listening only.

use std::path::Path;

use plucked_string_core::event::PlayEvent;
use plucked_string_core::math::Rng;
use plucked_string_core::string_wg::{Articulation as A, PickDirection as D};
use plucked_string_core::strum::{plan_strum, StrumParams, StrumStroke};
use ukulele_core::profile::{Model, LOW_G, STANDARD_TUNING};
use ukulele_core::{UkuleleEngine, UkuleleParamId as P};

use crate::acoustic_bass::room;
use crate::{write_wav_stereo_16, Timeline, SAMPLE_RATE};

/// Frets of the strings G C E A.
type Chord = [i32; 4];

/// Beat, length in beats, string, fret, velocity.
type Step = (f32, f32, u8, i32, f32, A);

struct Score {
    t: Timeline,
    bpm: f32,
    low_g: bool,
    held: [u64; 4],
    rng: Rng,
}

impl Score {
    fn new(bpm: f32, low_g: bool) -> Self {
        Self { t: Timeline::new(), bpm, low_g, held: [0; 4], rng: Rng::new(7) }
    }

    fn sec(&self, beat: f32) -> f32 {
        0.1 + beat * 60.0 / self.bpm
    }

    fn on(&mut self, sec: f32, string: u8, fret: i32, velocity: f32, articulation: A, pick_direction: D) -> u64 {
        let id = self.t.alloc_id();
        let open = if string == 4 && self.low_g { LOW_G } else { STANDARD_TUNING[string as usize - 1] };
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
            let id = self.on(self.sec(at), string, fret, velocity, articulation, if string >= 3 { D::Thumb } else { D::Finger });
            self.t.push_sec(self.sec(at + beats), PlayEvent::NoteOff { event_id: id, release_velocity: 0.3 });
        }
    }

    fn play(mut self, model: Model, params: &[(P, f32)], sec: f32) -> [Vec<f32>; 2] {
        let mut e = Box::new(UkuleleEngine::new(model));
        e.set_param(P::LowG, self.low_g as u8 as f32);
        for (id, v) in params {
            e.set_param(*id, *v);
        }
        e.prepare(SAMPLE_RATE);
        let (l, r) = self.t.play(&mut *e, sec, UkuleleEngine::handle_event, UkuleleEngine::process_block);
        [l, r]
    }
}

const C: Chord = [0, 0, 0, 3];
const AM: Chord = [2, 0, 0, 0];
const F: Chord = [2, 0, 1, 0];
const G7: Chord = [0, 2, 1, 2];
const EM: Chord = [0, 4, 3, 2];
const DM7: Chord = [2, 2, 1, 3];
const G: Chord = [0, 2, 3, 2];

/// Down, down-up, up-down-up.
const ISLAND: &[(f32, f32, bool, f32, A)] = &[
    (0.0, 1.0, true, 0.74, A::Normal), (1.0, 0.5, true, 0.66, A::Normal), (1.5, 0.5, false, 0.52, A::Normal),
    (2.5, 0.5, false, 0.56, A::Normal), (3.0, 0.5, true, 0.68, A::Normal), (3.5, 0.5, false, 0.52, A::Normal),
];

/// A swing with the hand falling on the strings on two and four.
const CHUNK: &[(f32, f32, bool, f32, A)] = &[
    (0.0, 0.6, true, 0.74, A::Normal), (0.64, 0.3, false, 0.5, A::Normal), (1.0, 0.6, true, 0.75, A::Brush), (1.64, 0.3, false, 0.56, A::Normal),
    (2.0, 0.6, true, 0.68, A::Normal), (2.64, 0.3, false, 0.5, A::Normal), (3.0, 0.6, true, 0.78, A::Brush), (3.64, 0.3, false, 0.56, A::Normal),
];

fn strummed(bpm: f32, chords: &[Chord], pattern: &[(f32, f32, bool, f32, A)]) -> Score {
    let mut s = Score::new(bpm, false);
    s.bars(chords, pattern);
    let end = 4.0 * chords.len() as f32;
    s.strum(end, 4.0, C, true, 0.62, A::Normal);
    let stop = s.sec(end + 3.5);
    s.off(stop);
    s
}

/// Broken chords over the low G, with a small melody on top.
fn picked() -> Score {
    let mut s = Score::new(84.0, true);
    let bars: [(Chord, [(i32, f32); 2]); 8] = [
        (C, [(3, 0.72), (7, 0.66)]), (G, [(5, 0.7), (2, 0.6)]), (AM, [(0, 0.68), (3, 0.64)]), (EM, [(2, 0.66), (2, 0.55)]),
        (F, [(0, 0.68), (5, 0.7)]), (C, [(3, 0.7), (0, 0.6)]), (DM7, [(3, 0.66), (0, 0.6)]), (G, [(2, 0.68), (2, 0.5)]),
    ];
    for (bar, (chord, top)) in bars.into_iter().enumerate() {
        let at = 4.0 * bar as f32;
        let [g, c, e, _] = chord;
        s.line(&[
            (at, 3.9, 4, g, 0.62, A::Normal), (at, 1.9, 1, top[0].0, top[0].1, A::Normal), (at + 0.5, 3.4, 3, c, 0.42, A::Normal),
            (at + 1.0, 2.9, 2, e, 0.46, A::Normal), (at + 1.5, 0.9, 3, c, 0.4, A::Normal), (at + 2.0, 1.9, 1, top[1].0, top[1].1, A::Normal),
            (at + 2.5, 1.4, 3, c, 0.42, A::Normal), (at + 3.0, 0.9, 2, e, 0.46, A::Normal), (at + 3.5, 0.45, 3, c, 0.38, A::Normal),
        ]);
    }
    s.strum(32.0, 4.0, C, true, 0.55, A::Normal);
    let stop = s.sec(36.0);
    s.off(stop);
    s
}

/// A slow melody with slides, hammers, vibrato and harmonics.
const SOLO: &[Step] = &[
    (0.0, 1.9, 1, 3, 0.7, A::Vibrato), (0.0, 1.9, 3, 0, 0.45, A::Normal), (1.0, 0.9, 2, 0, 0.4, A::Normal), (2.0, 0.2, 1, 5, 0.75, A::Normal), (2.2, 0.8, 1, 7, 0.7, A::Slide),
    (3.0, 0.9, 1, 5, 0.62, A::Normal), (4.0, 1.4, 1, 3, 0.68, A::Vibrato), (4.0, 1.9, 4, 2, 0.45, A::Normal), (5.0, 0.9, 2, 0, 0.4, A::Normal),
    (5.5, 0.2, 1, 3, 0.7, A::Normal), (5.7, 0.3, 1, 5, 0.65, A::Hammer), (6.0, 1.9, 1, 0, 0.66, A::Normal), (7.0, 0.9, 3, 2, 0.4, A::Normal),
    (8.0, 0.9, 2, 1, 0.66, A::Normal), (8.0, 1.9, 4, 2, 0.45, A::Normal), (9.0, 0.25, 2, 1, 0.7, A::Normal), (9.25, 0.25, 2, 3, 0.65, A::Hammer), (9.5, 0.45, 2, 1, 0.6, A::Pull),
    (10.0, 1.9, 1, 0, 0.68, A::Vibrato), (11.0, 0.9, 3, 0, 0.4, A::Normal), (12.0, 0.9, 1, 2, 0.68, A::Normal), (12.0, 1.9, 3, 2, 0.45, A::Normal),
    (13.0, 0.3, 1, 2, 0.8, A::Normal), (13.3, 0.7, 1, 10, 0.75, A::Gliss), (14.0, 1.9, 1, 8, 0.74, A::Vibrato), (15.0, 0.9, 2, 7, 0.42, A::Normal),
    (16.0, 2.9, 1, 7, 0.68, A::Vibrato), (16.0, 2.9, 3, 0, 0.5, A::Normal), (16.05, 2.8, 2, 3, 0.45, A::Normal),
    (19.0, 3.0, 4, 12, 0.7, A::Harmonic), (19.4, 2.6, 3, 12, 0.7, A::Harmonic), (19.8, 2.2, 2, 12, 0.7, A::Harmonic), (20.2, 1.8, 1, 12, 0.7, A::Harmonic),
];

/// Every note of the tune on another string, so that they ring into each other like small bells.
fn bells() -> Score {
    let mut s = Score::new(104.0, false);
    let run: [(u8, i32); 16] = [
        (3, 0), (2, 0), (4, 0), (1, 0), (2, 7), (1, 3), (4, 7), (1, 7), (2, 8), (4, 9), (1, 3), (2, 7), (1, 0), (4, 0), (2, 1), (2, 0),
    ];
    for turn in 0..3 {
        for (n, (string, fret)) in run.into_iter().enumerate() {
            let at = turn as f32 * 8.0 + 0.5 * n as f32;
            s.line(&[(at, 1.9, string, fret, if n % 4 == 0 { 0.7 } else { 0.55 }, A::Normal)]);
        }
    }
    s.strum(24.0, 4.0, C, true, 0.6, A::Normal);
    let stop = s.sec(28.0);
    s.off(stop);
    s
}

pub(crate) fn render_all(dir: &Path) {
    println!("Rendering ukuleles...");
    let both = |name: &str, x: [Vec<f32>; 2]| {
        for (kind, [l, r]) in [("room", room(&x)), ("dry", x)] {
            let name = format!("{name}_{kind}.wav");
            let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
            write_wav_stereo_16(&dir.join(&name), &l, &r).expect("write wav");
            println!("  {name}: {:.1} s, peak {:.1} dBFS", l.len() as f32 / SAMPLE_RATE, 20.0 * peak.log10());
        }
    };
    let song = [C, AM, F, G7, C, AM, F, G7];
    both("k1_concert_strum", strummed(108.0, &song, ISLAND).play(Model::Concert, &[], 22.0));
    both("k2_soprano_chunk", strummed(138.0, &[C, G, AM, F, C, G, F, G7], CHUNK).play(Model::Soprano, &[(P::Nail, 0.8)], 18.0));
    both("k3_tenor_low_g_picking", picked().play(Model::Tenor, &[(P::PluckPosition, 0.28)], 28.5));
    let mut solo = Score::new(72.0, false);
    solo.line(SOLO);
    both("k4_tenor_solo", solo.play(Model::Tenor, &[(P::Strings, 1.0), (P::PluckPosition, 0.26)], 21.0));
    both("k5_concert_fluorocarbon_strum", strummed(108.0, &song, ISLAND).play(Model::Concert, &[(P::Strings, 1.0)], 22.0));
    both("k6_concert_bells", bells().play(Model::Concert, &[(P::PluckPosition, 0.24)], 18.0));
}
