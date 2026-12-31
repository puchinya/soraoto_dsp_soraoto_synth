//! Demos of the twelve-string guitars: dry as from the microphones, and in a small room for listening only.

use std::path::Path;

use twelve_string_core::profile::{Model, STANDARD_TUNING};
use twelve_string_core::{TwelveStringEngine, TwelveStringParamId as P};
use plucked_string_core::event::PlayEvent;
use plucked_string_core::math::Rng;
use plucked_string_core::string_wg::{Articulation as A, PickDirection as D};
use plucked_string_core::strum::{plan_strum, StrumParams, StrumStroke};

use crate::acoustic_bass::room;
use crate::{write_wav_stereo_16, Timeline, SAMPLE_RATE};

/// Frets of the pairs E A D G B E above the capo, -1 for one that is left out.
type Chord = [i32; 6];

/// Beat, length in beats, string, fret, velocity.
type Step = (f32, f32, u8, i32, f32, A);

struct Score {
    t: Timeline,
    bpm: f32,
    held: [u64; 6],
    capo: i32,
    rng: Rng,
}

impl Score {
    fn new(bpm: f32) -> Self {
        Self { t: Timeline::new(), bpm, held: [0; 6], capo: 0, rng: Rng::new(7) }
    }

    fn sec(&self, beat: f32) -> f32 {
        0.1 + beat * 60.0 / self.bpm
    }

    fn on(&mut self, sec: f32, string: u8, fret: i32, velocity: f32, articulation: A, pick_direction: D) -> u64 {
        let id = self.t.alloc_id();
        let open = STANDARD_TUNING[string as usize - 1] + self.capo as f32;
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
            voicing: chord.map(|f| (f >= 0).then_some(f)), down, velocity, bpm: self.bpm, duration_beats: beats, articulation, is_arp: false, is_fermata: beats > 3.0, soft_thumb: false,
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

    fn play(mut self, model: Model, params: &[(P, f32)], sec: f32) -> [Vec<f32>; 2] {
        let mut e = Box::new(TwelveStringEngine::new(model));
        e.set_param(P::Capo, self.capo as f32);
        for (id, v) in params {
            e.set_param(*id, *v);
        }
        e.prepare(SAMPLE_RATE);
        let (l, r) = self.t.play(&mut *e, sec, TwelveStringEngine::handle_event, TwelveStringEngine::process_block);
        [l, r]
    }
}

const G: Chord = [3, 2, 0, 0, 3, 3];
const D: Chord = [-1, -1, 0, 2, 3, 2];
const D_F: Chord = [2, -1, 0, 2, 3, 2];
const DSUS: Chord = [-1, -1, 0, 2, 3, 3];
const EM7: Chord = [0, 2, 2, 0, 3, 3];
const CADD: Chord = [-1, 3, 2, 0, 3, 3];
const C: Chord = [-1, 3, 2, 0, 1, 0];
const AM: Chord = [-1, 0, 2, 2, 1, 0];
const AM7: Chord = [-1, 0, 2, 0, 1, 0];
const F7: Chord = [-1, -1, 3, 2, 1, 0];
const E7: Chord = [0, 2, 0, 1, 0, 0];

const FOLK_ROCK: &[(f32, f32, bool, f32, A)] = &[
    (0.0, 1.0, true, 0.80, A::Normal), (1.0, 0.5, true, 0.62, A::Normal), (1.5, 0.5, false, 0.52, A::Normal), (2.0, 0.5, true, 0.50, A::Normal),
    (2.5, 0.5, false, 0.60, A::Normal), (3.0, 0.5, true, 0.72, A::Normal), (3.5, 0.5, false, 0.55, A::Normal),
];

fn strummed() -> Score {
    let mut s = Score::new(112.0);
    s.bars(&[G, G, CADD, CADD, EM7, D, CADD, DSUS, G, G], FOLK_ROCK);
    s.strum(40.0, 4.0, G, true, 0.8, A::Normal);
    let stop = s.sec(43.5);
    s.off(stop);
    s
}

/// Eighths over held chords: beats 0 to 3.5 of a bar, the voices counted from the lowest pair.
fn broken(s: &mut Score, from: f32, chords: &[Chord], voices: &[[usize; 8]], soft: f32) {
    for (bar, chord) in chords.iter().enumerate() {
        for (n, &voice) in voices[bar % voices.len()].iter().enumerate() {
            let at = from + 4.0 * bar as f32 + 0.5 * n as f32;
            let velocity = soft * if n == 0 { 0.80 } else if n % 2 == 0 { 0.66 } else { 0.58 };
            // The string rings until the chord changes.
            s.line(&[(at, 3.95 - 0.5 * n as f32, 6 - voice as u8, chord[voice], velocity, A::Normal)]);
        }
    }
}

fn jingle() -> Score {
    let mut s = Score::new(120.0);
    let up = [2, 3, 4, 5, 4, 3, 5, 4];
    broken(&mut s, 0.0, &[D, D, CADD, G, D, D, EM7, G], &[up, [2, 4, 3, 5, 4, 3, 4, 5], [1, 3, 4, 5, 3, 4, 2, 3], [0, 3, 4, 5, 4, 3, 2, 3]], 1.0);
    s.strum(32.0, 2.0, CADD, true, 0.74, A::Normal);
    s.strum(34.0, 2.0, G, true, 0.74, A::Normal);
    s.strum(36.0, 4.0, D, true, 0.82, A::Normal);
    let stop = s.sec(40.0);
    s.off(stop);
    s
}

/// The thumb goes to and fro on the basses, the fingers sing above.
fn picked() -> Score {
    let mut s = Score::new(92.0);
    let song: [(Chord, [usize; 4], [(f32, usize, i32); 4]); 8] = [
        (C, [1, 2, 1, 3], [(0.0, 5, 0), (1.5, 4, 1), (2.5, 5, 0), (3.5, 4, 3)]), (AM, [1, 2, 1, 3], [(0.0, 4, 1), (1.5, 5, 0), (2.5, 4, 1), (3.5, 3, 2)]),
        (F7, [2, 3, 2, 3], [(0.0, 4, 1), (1.5, 5, 0), (2.5, 5, 1), (3.5, 4, 1)]), (G, [0, 2, 0, 3], [(0.0, 5, 3), (1.5, 4, 0), (2.5, 5, 1), (3.5, 5, 0)]),
        (C, [1, 2, 1, 3], [(0.0, 5, 0), (1.5, 4, 1), (2.5, 5, 3), (3.5, 5, 0)]), (E7, [0, 2, 0, 3], [(0.0, 4, 0), (1.5, 5, 0), (2.5, 4, 3), (3.5, 4, 0)]),
        (F7, [2, 3, 2, 3], [(0.0, 4, 1), (1.5, 5, 1), (2.5, 5, 0), (3.5, 4, 1)]), (G, [0, 2, 0, 3], [(0.0, 4, 3), (1.5, 4, 0), (2.5, 4, 1), (3.5, 4, 0)]),
    ];
    for (bar, (chord, thumb, tune)) in song.into_iter().enumerate() {
        let from = 4.0 * bar as f32;
        for (n, voice) in thumb.into_iter().enumerate() {
            s.line(&[(from + n as f32, 1.9, 6 - voice as u8, chord[voice], if n % 2 == 0 { 0.62 } else { 0.48 }, A::Normal)]);
        }
        for (at, voice, fret) in tune {
            s.line(&[(from + at, 0.95, 6 - voice as u8, fret, 0.66, A::Normal)]);
        }
    }
    for (n, voice) in [1usize, 2, 3, 4, 5].into_iter().enumerate() {
        s.line(&[(32.0 + 0.09 * n as f32, 3.5, 6 - voice as u8, C[voice], 0.6, A::Normal)]);
    }
    s
}

/// High up with a capo at the fifth fret: broken chords first, then strummed.
fn ballad() -> Score {
    let mut s = Score::new(76.0);
    s.capo = 5;
    broken(&mut s, 0.0, &[AM, G, C, D_F], &[[1, 3, 4, 5, 4, 3, 4, 3], [0, 3, 4, 5, 4, 3, 4, 3], [1, 3, 4, 5, 4, 3, 5, 3], [0, 3, 4, 5, 4, 3, 5, 4]], 0.95);
    for (n, chord) in [AM7, G, C].into_iter().enumerate() {
        let at = 16.0 + 4.0 * n as f32;
        for (t, beats, down, v) in [(0.0, 1.5, true, 0.66), (1.5, 0.5, false, 0.44), (2.0, 1.0, true, 0.56), (3.0, 0.5, true, 0.48), (3.5, 0.5, false, 0.46)] {
            s.strum(at + t, beats, chord, down, v, A::Normal);
        }
    }
    s.strum(28.0, 4.0, AM, true, 0.6, A::Brush);
    let stop = s.sec(31.5);
    s.off(stop);
    s
}

/// A heavy walking bass with its octaves, answered by the high strings.
const BLUES: &[Step] = &[
    (0.0, 0.9, 6, 0, 0.88, A::Normal), (1.0, 0.45, 6, 3, 0.80, A::Normal), (1.5, 0.45, 6, 4, 0.76, A::Hammer), (2.0, 0.9, 5, 2, 0.84, A::Normal), (3.0, 0.45, 5, 4, 0.78, A::Normal), (3.5, 0.45, 5, 5, 0.76, A::Normal),
    (4.0, 0.9, 5, 2, 0.84, A::Normal), (5.0, 0.3, 1, 0, 0.70, A::Normal), (5.0, 0.3, 2, 3, 0.66, A::Normal), (5.5, 0.9, 1, 0, 0.72, A::Normal), (5.5, 0.9, 2, 3, 0.70, A::Normal), (6.5, 0.45, 3, 1, 0.70, A::Normal), (7.0, 0.9, 2, 0, 0.72, A::Normal),
    (8.0, 0.9, 5, 0, 0.88, A::Normal), (9.0, 0.45, 5, 3, 0.80, A::Normal), (9.5, 0.45, 5, 4, 0.76, A::Hammer), (10.0, 0.9, 4, 2, 0.84, A::Normal), (11.0, 0.45, 4, 4, 0.78, A::Normal), (11.5, 0.45, 4, 5, 0.76, A::Normal),
    (12.0, 0.9, 4, 2, 0.82, A::Normal), (13.0, 0.25, 3, 5, 0.74, A::Normal), (13.25, 1.2, 3, 7, 0.72, A::Slide), (14.5, 0.45, 2, 5, 0.70, A::Normal), (15.0, 0.9, 3, 5, 0.70, A::Vibrato),
    (16.0, 0.9, 6, 0, 0.88, A::Normal), (17.0, 0.45, 6, 3, 0.80, A::Normal), (17.5, 0.45, 6, 4, 0.76, A::Hammer), (18.0, 0.45, 5, 2, 0.80, A::Normal), (18.5, 0.45, 5, 1, 0.74, A::Normal), (19.0, 0.45, 5, 0, 0.78, A::Normal), (19.5, 0.45, 6, 3, 0.80, A::Normal),
    (20.0, 3.8, 6, 0, 0.90, A::Normal), (20.03, 3.7, 5, 2, 0.78, A::Normal), (20.06, 3.7, 4, 0, 0.76, A::Normal), (20.09, 3.7, 3, 1, 0.76, A::Normal), (20.12, 3.7, 2, 3, 0.76, A::Normal), (20.15, 3.7, 1, 0, 0.76, A::Normal),
];

/// Muted chords, a tune with slides and pulls, and harmonics.
fn pieces() -> Score {
    let mut s = Score::new(96.0);
    for (bar, chord) in [EM7, G, CADD, D].into_iter().enumerate() {
        for n in 0..8 {
            s.strum(4.0 * bar as f32 + 0.5 * n as f32, 0.45, chord, true, if n % 3 == 0 { 0.82 } else { 0.62 }, A::PalmMute);
        }
    }
    s.line(&[
        (16.0, 0.25, 2, 5, 0.72, A::Normal), (16.25, 1.2, 2, 7, 0.68, A::Slide), (16.0, 3.8, 4, 0, 0.62, A::Normal), (17.5, 0.45, 1, 5, 0.70, A::Normal), (18.0, 1.4, 1, 7, 0.74, A::Vibrato), (19.5, 0.45, 1, 5, 0.62, A::Normal),
        (20.0, 0.5, 1, 3, 0.72, A::Normal), (20.5, 0.4, 1, 2, 0.64, A::Pull), (21.0, 0.9, 1, 0, 0.68, A::Normal), (20.0, 3.8, 5, 3, 0.62, A::Normal), (22.0, 0.5, 2, 1, 0.70, A::Normal), (22.5, 1.4, 2, 3, 0.66, A::Hammer),
        (24.0, 3.8, 6, 3, 0.70, A::Normal), (24.0, 1.4, 3, 4, 0.66, A::Normal), (25.5, 2.3, 3, 0, 0.62, A::Pull), (25.5, 2.3, 2, 0, 0.64, A::Normal),
        (28.0, 4.0, 4, 12, 0.74, A::Harmonic), (28.5, 3.5, 3, 12, 0.74, A::Harmonic), (29.0, 3.0, 2, 12, 0.74, A::Harmonic), (29.5, 2.5, 1, 12, 0.74, A::Harmonic), (30.0, 2.0, 6, 12, 0.78, A::Harmonic),
    ]);
    s
}

pub(crate) fn render_all(dir: &Path) {
    println!("Rendering twelve-string guitars...");
    let both = |name: &str, x: [Vec<f32>; 2]| {
        for (kind, [l, r]) in [("room", room(&x)), ("dry", x)] {
            let name = format!("{name}_{kind}.wav");
            let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
            write_wav_stereo_16(&dir.join(&name), &l, &r).expect("write wav");
            println!("  {name}: {:.1} s, peak {:.1} dBFS", l.len() as f32 / SAMPLE_RATE, 20.0 * peak.log10());
        }
    };
    both("t1_dreadnought_strum", strummed().play(Model::Dreadnought, &[], 27.0));
    both("t2_jumbo_jingle", jingle().play(Model::Jumbo, &[(P::PluckPosition, 0.14)], 24.0));
    both("t3_auditorium_fingers", picked().play(Model::Auditorium, &[(P::FingerMix, 1.0), (P::PluckPosition, 0.22)], 26.0));
    both("t4_dreadnought_capo", ballad().play(Model::Dreadnought, &[(P::PickHardness, 0.4)], 28.0));
    let mut blues = Score::new(100.0);
    blues.line(BLUES);
    both("t5_jumbo_bass_run", blues.play(Model::Jumbo, &[(P::PickHardness, 0.7)], 18.0));
    both("t6_auditorium_pieces", pieces().play(Model::Auditorium, &[], 24.0));
}
