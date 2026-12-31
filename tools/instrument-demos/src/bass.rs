//! Demos of the electric basses: dry as from the jack, and through a small amplifier for listening only.

use std::path::Path;

use electric_bass_core::profile::{Model, STANDARD_TUNING};
use electric_bass_core::{ElectricBassEngine, ElectricBassParamId as P};
use plucked_string_core::event::PlayEvent;
use plucked_string_core::string_wg::{Articulation as A, PickDirection as D};

use crate::electric::{amp, save};
use crate::{Timeline, SAMPLE_RATE};

/// Start and length in beats, string (1 is G, 5 the low B), fret, velocity, articulation.
pub(crate) type Step = (f32, f32, u8, f32, f32, A);

pub(crate) fn line(bpm: f32, direction: D, steps: &[Step]) -> Timeline {
    let mut t = Timeline::new();
    for &(at, beats, string, fret, velocity, articulation) in steps {
        let id = t.alloc_id();
        let start = 0.1 + at * 60.0 / bpm;
        // A pick goes up on every second eighth.
        let direction = if direction == D::Down && (at * 2.0) as i32 % 2 == 1 { D::Up } else { direction };
        let harmonic = articulation == A::Harmonic;
        t.push_sec(start, PlayEvent::NoteOn {
            event_id: id,
            pitch_semitones: STANDARD_TUNING[string as usize - 1] + if harmonic { 0.0 } else { fret },
            velocity,
            articulation,
            string: Some(string),
            fret: Some(if harmonic { 0 } else { fret.round() as i32 }),
            pick_direction: direction,
            harmonic_node: if harmonic { fret as i32 } else { 0 },
        });
        t.push_sec(start + beats * 60.0 / bpm, PlayEvent::NoteOff { event_id: id, release_velocity: 0.5 });
    }
    t
}

fn play(mut t: Timeline, model: Model, params: &[(P, f32)], sec: f32) -> Vec<f32> {
    let mut e = Box::new(ElectricBassEngine::new(model));
    for (id, v) in params {
        e.set_param(*id, *v);
    }
    e.prepare(SAMPLE_RATE);
    t.play(&mut *e, sec, ElectricBassEngine::handle_event, ElectricBassEngine::process_block).0
}

/// The steps again, `bars` of four beats later.
pub(crate) fn twice(steps: &[Step], bars: f32) -> Vec<Step> {
    steps.iter().copied().chain(steps.iter().map(|s| (s.0 + 4.0 * bars, s.1, s.2, s.3, s.4, s.5))).collect()
}

/// A finger groove in A with ghost notes, a hammer-on and a slide.
const GROOVE: &[Step] = &[
    (0.0, 0.7, 4, 5.0, 0.8, A::Normal), (0.75, 0.2, 4, 5.0, 0.4, A::DeadNote), (1.0, 0.4, 3, 7.0, 0.65, A::Normal), (1.5, 0.4, 2, 5.0, 0.7, A::Normal),
    (1.75, 0.2, 2, 5.0, 0.35, A::DeadNote), (2.0, 0.2, 2, 5.0, 0.7, A::Normal), (2.25, 0.5, 2, 7.0, 0.7, A::Hammer), (2.75, 0.2, 3, 7.0, 0.55, A::Normal),
    (3.0, 0.4, 4, 5.0, 0.7, A::Normal), (3.5, 0.2, 4, 8.0, 0.7, A::Normal), (3.75, 0.2, 4, 7.0, 0.6, A::Normal),
    (4.0, 0.7, 4, 3.0, 0.8, A::Normal), (4.75, 0.2, 4, 3.0, 0.4, A::DeadNote), (5.0, 0.4, 3, 5.0, 0.65, A::Normal), (5.5, 0.4, 2, 3.0, 0.7, A::Normal),
    (6.0, 0.4, 3, 0.0, 0.75, A::Normal), (6.5, 0.4, 3, 5.0, 0.7, A::Normal), (7.0, 0.3, 2, 5.0, 0.7, A::Normal), (7.35, 0.6, 2, 7.0, 0.7, A::Slide),
];

/// Eighth notes with a pick, half of them under the palm.
fn picked() -> Vec<Step> {
    let mut v = Vec::new();
    for (bar, (string, fret)) in [(4u8, 0.0), (4, 3.0), (3, 0.0), (3, 2.0)].into_iter().enumerate() {
        for n in 0..8 {
            let at = bar as f32 * 4.0 + n as f32 * 0.5;
            let palm = bar < 2 && n % 4 != 0;
            let (string, fret) = if n == 7 { (3, [2.0, 5.0, 4.0, 0.0][bar]) } else { (string, fret) };
            v.push((at, 0.46, string, fret, if n % 4 == 0 { 0.9 } else { 0.72 }, if palm { A::PalmMute } else { A::Normal }));
        }
    }
    v
}

/// Thumb and pops in E.
const SLAP: &[Step] = &[
    (0.0, 0.45, 4, 0.0, 0.9, A::Slap), (0.5, 0.2, 4, 0.0, 0.45, A::DeadNote), (0.75, 0.2, 2, 2.0, 0.7, A::Pop), (1.0, 0.2, 4, 0.0, 0.8, A::Slap),
    (1.25, 0.2, 4, 3.0, 0.7, A::Hammer), (1.5, 0.2, 3, 0.0, 0.8, A::Slap), (1.75, 0.2, 1, 0.0, 0.65, A::Pop), (2.0, 0.2, 3, 2.0, 0.85, A::Slap),
    (2.25, 0.2, 3, 2.0, 0.4, A::DeadNote), (2.5, 0.4, 1, 2.0, 0.75, A::Pop), (3.0, 0.2, 4, 0.0, 0.85, A::Slap), (3.25, 0.2, 4, 0.0, 0.5, A::Slap),
    (3.5, 0.2, 2, 0.0, 0.7, A::Pop), (3.75, 0.25, 2, 2.0, 0.7, A::Hammer),
    (4.0, 0.45, 4, 3.0, 0.9, A::Slap), (4.5, 0.2, 4, 3.0, 0.45, A::DeadNote), (4.75, 0.2, 2, 5.0, 0.7, A::Pop), (5.0, 0.4, 4, 3.0, 0.8, A::Slap),
    (5.5, 0.4, 1, 4.0, 0.75, A::Pop), (6.0, 0.4, 3, 0.0, 0.9, A::Slap), (6.5, 0.2, 1, 2.0, 0.7, A::Pop), (6.75, 0.2, 3, 0.0, 0.6, A::Slap),
    (7.0, 0.4, 3, 2.0, 0.85, A::Slap), (7.5, 0.5, 1, 4.0, 0.8, A::Pop),
];

/// A slow melody on a bass without frets.
const FRETLESS: &[Step] = &[
    (0.0, 1.9, 4, 3.0, 0.75, A::Normal), (1.5, 0.5, 2, 5.0, 0.6, A::Normal), (2.0, 1.4, 1, 7.0, 0.75, A::Vibrato), (3.5, 0.5, 1, 5.0, 0.6, A::Normal),
    (4.0, 1.9, 1, 4.0, 0.75, A::Slide), (6.0, 0.95, 2, 5.0, 0.7, A::Vibrato), (7.0, 0.95, 2, 7.0, 0.7, A::Slide),
    (8.0, 0.9, 3, 3.0, 0.75, A::Normal), (9.0, 0.9, 2, 10.0, 0.75, A::Normal), (10.0, 1.9, 1, 9.0, 0.8, A::Vibrato),
    (12.0, 0.9, 1, 11.0, 0.75, A::Slide), (13.0, 0.9, 1, 7.0, 0.75, A::Gliss), (14.0, 2.6, 2, 7.0, 0.75, A::Vibrato),
    (17.0, 2.5, 2, 12.0, 0.8, A::Harmonic), (17.1, 2.4, 1, 12.0, 0.8, A::Harmonic), (17.0, 2.5, 4, 3.0, 0.6, A::Normal),
];

/// Five strings: the low B, then a fill with thumb and pops.
const LOW: &[Step] = &[
    (0.0, 0.9, 5, 0.0, 0.85, A::Normal), (1.0, 0.2, 5, 0.0, 0.7, A::Normal), (1.5, 0.45, 5, 3.0, 0.8, A::Normal), (2.0, 0.7, 4, 0.0, 0.8, A::Normal),
    (2.75, 0.2, 5, 5.0, 0.6, A::Normal), (3.0, 0.9, 5, 3.0, 0.8, A::Normal), (4.0, 0.45, 5, 1.0, 0.85, A::Normal), (4.5, 0.4, 5, 0.0, 0.85, A::Normal),
    (5.0, 0.4, 3, 2.0, 0.7, A::Normal), (5.5, 0.4, 2, 4.0, 0.7, A::Normal), (6.0, 0.2, 5, 0.0, 0.9, A::Slap), (6.25, 0.2, 2, 4.0, 0.7, A::Pop),
    (6.5, 0.2, 4, 2.0, 0.85, A::Slap), (6.75, 0.2, 1, 4.0, 0.7, A::Pop), (7.0, 0.9, 5, 5.0, 0.9, A::Slap),
];

/// An old bass with flat strings and the tone turned down.
const SOUL: &[Step] = &[
    (0.0, 0.45, 3, 3.0, 0.75, A::Normal), (0.75, 0.2, 3, 3.0, 0.5, A::Normal), (1.0, 0.2, 2, 2.0, 0.65, A::Normal), (1.25, 0.2, 2, 5.0, 0.65, A::Normal),
    (1.5, 0.4, 1, 2.0, 0.65, A::Normal), (2.0, 0.2, 2, 5.0, 0.7, A::Normal), (2.25, 0.2, 3, 3.0, 0.45, A::DeadNote), (2.5, 0.4, 2, 2.0, 0.65, A::Normal),
    (3.0, 0.4, 3, 3.0, 0.7, A::Normal), (3.5, 0.2, 3, 2.0, 0.6, A::Normal), (3.75, 0.2, 3, 1.0, 0.6, A::Normal),
    (4.0, 0.45, 3, 0.0, 0.75, A::Normal), (4.75, 0.2, 3, 0.0, 0.5, A::Normal), (5.0, 0.4, 2, 2.0, 0.65, A::Normal), (5.5, 0.4, 1, 0.0, 0.65, A::Normal),
    (6.0, 0.4, 2, 5.0, 0.7, A::Normal), (6.5, 0.2, 2, 2.0, 0.6, A::Normal), (6.75, 0.2, 3, 3.0, 0.45, A::DeadNote), (7.0, 0.45, 4, 3.0, 0.75, A::Normal),
    (7.5, 0.45, 3, 2.0, 0.7, A::Normal),
];

pub(crate) fn render_all(dir: &Path) {
    println!("Rendering electric basses...");
    let both = |name: &str, x: Vec<f32>, drive: f32| {
        save(dir, &format!("{name}_amp.wav"), &[amp(&x, drive, 22.0)]);
        save(dir, &format!("{name}_dry.wav"), &[x]);
    };
    both("b1_split_coil_fingers", play(line(100.0, D::Finger, &twice(GROOVE, 2.0)), Model::SplitCoil, &[], 10.5), 1.3);
    both("b2_split_coil_pick", play(line(138.0, D::Down, &picked()), Model::SplitCoil, &[(P::FingerMix, 0.0), (P::PluckPosition, 0.14)], 7.8), 3.0);
    both("b3_twin_single_slap", play(line(104.0, D::Finger, &twice(SLAP, 2.0)), Model::TwinSingle, &[], 10.0), 1.2);
    both("b4_fretless_melody", play(line(72.0, D::Finger, FRETLESS), Model::TwinSingle, &[(P::Fretless, 1.0), (P::Pickup, 0.15), (P::PluckPosition, 0.12), (P::VibratoDepth, 28.0)], 17.5), 1.1);
    both("b5_active_five_strings", play(line(92.0, D::Finger, &twice(LOW, 2.0)), Model::Active, &[(P::StringCount, 5.0), (P::Treble, 0.2), (P::Bass, 0.1)], 11.5), 1.3);
    both("b6_split_coil_flats", play(line(112.0, D::Finger, &twice(SOUL, 2.0)), Model::SplitCoil, &[(P::Strings, 1.0), (P::Tone, 0.45), (P::StringDamping, 0.7)], 9.5), 1.5);
}
