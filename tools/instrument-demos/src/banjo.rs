//! Demos of the banjos: dry as from the microphones, and in a small room for listening only.

use std::path::Path;

use banjo_core::profile::Model;
use banjo_core::{BanjoEngine, BanjoParamId as P};
use plucked_string_core::event::PlayEvent;
use plucked_string_core::math::Rng;
use plucked_string_core::string_wg::{Articulation as A, PickDirection as D};
use plucked_string_core::strum::{plan_strum, StrumParams, StrumStroke};

use crate::acoustic_bass::room;
use crate::{write_wav_stereo_16, Timeline, SAMPLE_RATE};

/// Beat, length in beats, string, fret, velocity.
type Step = (f32, f32, u8, i32, f32, A);

struct Score {
    t: Timeline,
    bpm: f32,
    held: Vec<u64>,
    model: Model,
    capo: i32,
    rng: Rng,
}

impl Score {
    fn new(model: Model, bpm: f32) -> Self {
        Self { t: Timeline::new(), bpm, held: Vec::new(), model, capo: 0, rng: Rng::new(7) }
    }

    fn sec(&self, beat: f32) -> f32 {
        0.1 + beat * 60.0 / self.bpm
    }

    fn on(&mut self, sec: f32, string: u8, fret: i32, velocity: f32, articulation: A, pick_direction: D) -> u64 {
        let id = self.t.alloc_id();
        let open = self.model.tuning()[string as usize - 1] + self.capo as f32;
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

    /// Frets from the lowest string to the first, -1 for one that is left out.
    fn strum<const N: usize>(&mut self, beat: f32, beats: f32, chord: [i32; N], down: bool, velocity: f32, articulation: A) {
        let stroke = StrumStroke {
            voicing: chord.map(|f| (f >= 0).then_some(f)), down, velocity, bpm: self.bpm, duration_beats: beats, articulation, is_arp: false, is_fermata: beats > 3.0, soft_thumb: false,
        };
        let plan = plan_strum(&StrumParams::default_const(), &stroke, &mut self.rng);
        for hit in plan.as_slice() {
            let at = (self.sec(beat) + hit.offset_sec).max(0.0);
            let id = self.on(at, hit.string, hit.fret, hit.velocity, articulation, hit.direction);
            self.held.push(id);
        }
    }

    /// Sixteenths from a beat on, in the tablature `string.fret`: `h`, `p` and `s` hammer, pull and slide, `-` is a rest, and `+` joins two
    /// strings. Each note rings until its string is played again.
    fn roll(&mut self, from: f32, soft: f32, tab: &str) {
        for (n, notes) in tab.split_whitespace().enumerate() {
            let at = from + 0.25 * n as f32;
            for note in notes.split('+').filter(|n| *n != "-") {
                let (articulation, note) = match note.as_bytes()[0] {
                    b'h' => (A::Hammer, &note[1..]),
                    b'p' => (A::Pull, &note[1..]),
                    b's' => (A::Slide, &note[1..]),
                    b'v' => (A::Vibrato, &note[1..]),
                    _ => (A::Normal, note),
                };
                let (string, fret) = note.split_once('.').expect("string.fret");
                let accent = if n % 4 == 0 { 0.10 } else if n % 2 == 0 { 0.03 } else { 0.0 };
                let late = 0.004 * self.rng.next_bipolar();
                // The thumb has the fifth string and mostly the low ones.
                let hand = if matches!(string, "5" | "4") { D::Down } else { D::Up };
                let velocity = soft * (0.66 + accent + 0.05 * self.rng.next_bipolar());
                let sec = self.sec(at) + late;
                let id = self.on(sec, string.parse().unwrap(), fret.parse().unwrap(), velocity, articulation, hand);
                self.held.push(id);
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

    fn play(mut self, params: &[(P, f32)], sec: f32) -> [Vec<f32>; 2] {
        let mut e = Box::new(BanjoEngine::new(self.model));
        e.set_param(P::Capo, self.capo as f32);
        for (id, v) in params {
            e.set_param(*id, *v);
        }
        e.prepare(SAMPLE_RATE);
        let (l, r) = self.t.play(&mut *e, sec, BanjoEngine::handle_event, BanjoEngine::process_block);
        [l, r]
    }
}

/// A tune with three-finger rolls: eight notes to two beats.
fn breakdown() -> Score {
    let mut s = Score::new(Model::Resonator, 116.0);
    let a = "3.2 h3.3 2.0 1.0 5.0 3.0 1.0 5.0  3.0 2.0 5.0 1.0 3.0 2.0 1.0 5.0 \
             3.0 h3.2 2.0 5.0 1.0 2.0 3.0 1.0  4.0 2.0 5.0 1.0 3.0 2.0 5.0 1.0 \
             4.2 2.1 5.0 1.2 3.0 2.1 1.2 5.0   2.1 1.2 5.0 2.1 1.2 5.0 2.1 1.2 \
             4.0 h4.2 3.0 s3.2 5.0 1.0 2.0 5.0 3.0 1.0 5.0 3.2 p3.0 4.2 3.0 -";
    let b = "2.8 1.9 5.0 2.8 1.9 5.0 2.8 1.9   2.8 s2.10 5.0 1.9 2.8 1.9 5.0 1.7 \
             2.5 1.5 5.0 2.5 1.5 5.0 2.5 1.5   3.4 s3.5 2.5 5.0 1.5 2.5 1.2 5.0 \
             4.4 3.2 1.4 2.3 5.0 3.2 1.4 2.3   3.2 2.1 1.4 5.0 3.2 2.1 1.2 1.0 \
             3.2 h3.3 2.0 1.0 5.0 3.0 1.0 5.0  4.0 h4.2 3.0 s3.2 5.0 1.0 3.0 -";
    for (n, part) in [a, a, b, a].into_iter().enumerate() {
        s.roll(16.0 * n as f32, 1.0, part);
    }
    s.roll(64.0, 1.0, "3.2 h3.3 2.0 1.0 5.0 3.0 1.0 5.0 3.0+4.5 - - - 3.0+2.0+1.0");
    s
}

/// Clawhammer: the nail strikes a note, then brushes down, and the thumb rings the short string.
fn clawhammer() -> Score {
    let mut s = Score::new(Model::OpenBack, 104.0);
    s.capo = 2;
    let tune: [[(u8, i32, i32); 4]; 8] = [
        [(3, 0, 2), (2, 0, -1), (1, 0, -1), (1, 2, -1)], [(1, 5, -1), (1, 2, 0), (2, 0, -1), (3, 0, -1)],
        [(4, 2, -1), (2, 1, -1), (1, 2, 0), (2, 1, 0)], [(3, 0, 2), (3, 0, -1), (4, 0, 2), (3, 0, -1)],
        [(1, 5, -1), (1, 5, -1), (1, 2, 5), (1, 2, 0)], [(2, 0, 1), (1, 0, -1), (2, 0, -1), (3, 0, 2)],
        [(4, 0, -1), (3, 2, -1), (2, 1, -1), (3, 2, 0)], [(3, 0, -1), (4, 0, 2), (3, 0, -1), (3, 0, -1)],
    ];
    for turn in 0..2 {
        for (bar, notes) in tune.iter().enumerate() {
            for (n, &(string, fret, then)) in notes.iter().enumerate() {
                let at = 32.0 * turn as f32 + 4.0 * bar as f32 + n as f32;
                s.line(&[(at, 0.95, string, fret, if n % 2 == 0 { 0.80 } else { 0.68 }, A::Normal)]);
                if then >= 0 {
                    s.line(&[(at + 0.25, 0.7, string, then, 0.62, if then > fret { A::Hammer } else { A::Pull })]);
                }
                let chord = match bar { 2 if n < 3 => [-1, -1, 0, 1, 2], 6 => [-1, -1, 2, 1, 0], _ => [-1, -1, 0, 0, 0] };
                if n % 2 == 1 {
                    s.strum(at + 0.5, 0.3, chord, true, 0.50, A::Normal);
                }
                s.line(&[(at + 0.75, 1.0, 5, 0, 0.56, A::Normal)]);
            }
        }
    }
    s.strum(64.0, 4.0, [0, 0, 0, 0, 0], true, 0.72, A::Normal);
    s
}

/// Early jazz on the tenor: strokes on every beat with short upstrokes, a chorus in tremolo at the end.
fn tenor() -> Score {
    let mut s = Score::new(Model::Tenor, 184.0);
    const C: [i32; 4] = [0, 0, 2, 3];
    const E7: [i32; 4] = [2, 1, 2, 2];
    const A7: [i32; 4] = [1, 2, 2, 0];
    const D7: [i32; 4] = [2, 2, 4, 3];
    const G7: [i32; 4] = [2, 0, 3, 2];
    const F: [i32; 4] = [0, 2, 3, 3];
    const FM: [i32; 4] = [0, 1, 3, 3];
    for (bar, chord) in [C, E7, A7, A7, D7, G7, C, G7, C, E7, A7, A7, D7, G7, C, C].into_iter().enumerate() {
        let from = 4.0 * bar as f32;
        for (at, down, v) in [(0.0, true, 0.72), (1.0, true, 0.86), (1.62, false, 0.50), (2.0, true, 0.70), (3.0, true, 0.88), (3.62, false, 0.54)] {
            s.strum(from + at, 0.35, chord, down, v, A::Normal);
        }
        let stop = s.sec(from + 3.95);
        s.off(stop);
    }
    for (bar, chord) in [F, FM, C, A7, D7, G7].into_iter().enumerate() {
        for n in 0..12 {
            let v = 0.52 + 0.20 * (n as f32 / 11.0) + if n == 0 { 0.12 } else { 0.0 };
            s.strum(64.0 + 4.0 * bar as f32 + n as f32 / 3.0, 0.3, chord, n % 2 == 0, v, A::Normal);
        }
    }
    s.strum(88.0, 1.0, C, true, 0.90, A::Normal);
    s.strum(90.0, 1.0, G7, true, 0.86, A::Normal);
    s.strum(92.0, 4.0, C, true, 0.94, A::Normal);
    let stop = s.sec(95.0);
    s.off(stop);
    s
}

/// A slow air on nylon, with the bare fingers.
fn air() -> Score {
    let mut s = Score::new(Model::OpenBack, 58.0);
    s.roll(0.0, 0.92, "4.0 3.0 2.0 3.0 1.0 3.0 2.0 3.0   4.2 3.0 2.1 3.0 1.2 3.0 2.1 5.0 \
        4.0 3.0 2.0 3.0 1.5 2.0 v1.4 -        4.4 3.2 2.3 3.2 1.4 - p1.2 1.0 \
        4.2 3.0 2.1 3.0 1.2 3.0 1.5 5.0       4.0 3.0 2.0 3.0 1.0 3.0 2.0 - \
        4.0 3.2 2.1 3.2 1.4 - s1.5 -          4.0 3.0 2.0 5.0 1.5 - - -");
    s
}

/// The high neck, slides, chokes and harmonics, slowly enough to hear each one.
fn lead() -> Score {
    let mut s = Score::new(Model::Resonator, 92.0);
    s.roll(0.0, 1.05, "2.10 1.12 5.0 2.10 1.12 5.0 2.10 1.12  2.8 1.10 5.0 2.8 1.9 5.0 2.8 1.9 \
        3.5 s3.7 2.8 1.9 5.0 2.8 1.9 5.0          2.5 1.5 5.0 2.5 h2.7 1.5 5.0 1.7 \
        1.12 - v1.10 - - - 1.9 -                   2.10 p2.8 1.9 5.0 2.8 3.9 s3.7 5.0");
    s.line(&[
        (12.0, 3.5, 4, 0, 0.95, A::Harmonic), (12.25, 3.2, 3, 0, 0.95, A::Harmonic), (12.5, 3.0, 2, 0, 0.95, A::Harmonic), (12.75, 2.8, 1, 0, 0.95, A::Harmonic),
        (14.0, 0.4, 3, 2, 0.80, A::Normal), (14.25, 1.2, 3, 4, 0.76, A::Slide), (15.0, 0.9, 2, 3, 0.74, A::Vibrato),
    ]);
    s.roll(16.0, 1.0, "3.2 h3.3 2.0 1.0 5.0 3.0 1.0 5.0  4.0 h4.2 3.0 2.0 5.0 1.0 2.0 3.0 3.0+2.0+1.0+5.0");
    s
}

/// The same bars four times: as it is, with a slack head, with a tight one, and with the mute on the bridge.
fn heads() -> Score {
    let mut s = Score::new(Model::Resonator, 104.0);
    for n in 0..2 {
        s.roll(8.0 * n as f32, 1.0, "3.0 2.0 1.0 5.0 3.0 2.0 1.0 5.0  4.2 2.1 1.2 5.0 3.0 2.1 1.2 5.0 \
            4.0 3.2 1.4 2.1 5.0 3.2 1.4 2.1  3.0 h3.2 2.0 5.0 1.0 2.0 3.0 -");
    }
    let stop = s.sec(15.7);
    s.off(stop);
    s
}

pub(crate) fn render_all(dir: &Path) {
    println!("Rendering banjos...");
    let both = |name: &str, x: [Vec<f32>; 2]| {
        for (kind, [l, r]) in [("room", room(&x)), ("dry", x)] {
            let name = format!("{name}_{kind}.wav");
            let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
            write_wav_stereo_16(&dir.join(&name), &l, &r).expect("write wav");
            println!("  {name}: {:.1} s, peak {:.1} dBFS", l.len() as f32 / SAMPLE_RATE, 20.0 * peak.log10());
        }
    };
    both("j1_resonator_breakdown", breakdown().play(&[(P::PluckPosition, 0.13), (P::PickHardness, 0.8)], 37.0));
    both("j2_openback_clawhammer", clawhammer().play(&[(P::FingerMix, 0.8), (P::Nail, 0.9), (P::PluckPosition, 0.24)], 40.0));
    both("j3_tenor_jazz", tenor().play(&[(P::PluckPosition, 0.17), (P::PickHardness, 0.6)], 33.0));
    both("j4_openback_nylon_air", air().play(&[(P::Strings, 1.0), (P::FingerMix, 1.0), (P::Nail, 0.4), (P::PluckPosition, 0.26)], 19.0));
    both("j5_resonator_lead", lead().play(&[(P::PluckPosition, 0.15)], 16.5));
    let mut all = [Vec::new(), Vec::new()];
    for change in [None, Some((P::HeadTension, 0.0)), Some((P::HeadTension, 1.0)), Some((P::Mute, 1.0))] {
        let part = heads().play(change.as_slice(), 10.0);
        for (whole, part) in all.iter_mut().zip(part) {
            whole.extend(part);
        }
    }
    both("j6_resonator_heads", all);
}
