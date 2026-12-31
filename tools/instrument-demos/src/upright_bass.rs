//! Demos of the upright basses: dry as from the microphones, and in a small room for listening only.

use std::path::Path;

use plucked_string_core::string_wg::{Articulation as A, PickDirection as D};
use upright_bass_core::profile::Model;
use upright_bass_core::{UprightBassEngine, UprightBassParamId as P};

use crate::acoustic_bass::room;
use crate::bass::{line, Step};
use crate::{write_wav_stereo_16, Timeline, SAMPLE_RATE};

fn play(mut t: Timeline, model: Model, params: &[(P, f32)], sec: f32) -> [Vec<f32>; 2] {
    let mut e = Box::new(UprightBassEngine::new(model));
    for (id, v) in params {
        e.set_param(*id, *v);
    }
    e.prepare(SAMPLE_RATE);
    let (l, r) = t.play(&mut *e, sec, UprightBassEngine::handle_event, UprightBassEngine::process_block);
    [l, r]
}

/// A walk through a blues in F, with ghost notes on the last third of some beats.
const WALK: &[Step] = &[
    (0.0, 0.93, 4, 1.0, 0.72, A::Normal), (1.0, 0.93, 3, 0.0, 0.8, A::Normal), (2.0, 0.93, 3, 3.0, 0.7, A::Normal), (3.0, 0.93, 2, 0.0, 0.82, A::Normal), (3.67, 0.28, 2, 0.0, 0.45, A::DeadNote),
    (4.0, 0.93, 2, 3.0, 0.72, A::Normal), (5.0, 0.93, 2, 2.0, 0.8, A::Normal), (6.0, 0.93, 2, 0.0, 0.7, A::Normal), (6.67, 0.28, 2, 0.0, 0.45, A::DeadNote), (7.0, 0.93, 3, 4.0, 0.82, A::Normal),
    (8.0, 0.93, 3, 1.0, 0.72, A::Normal), (9.0, 0.93, 3, 5.0, 0.8, A::Normal), (10.0, 0.93, 2, 3.0, 0.7, A::Normal), (11.0, 0.93, 2, 5.0, 0.82, A::Normal), (11.67, 0.28, 2, 5.0, 0.45, A::DeadNote),
    (12.0, 0.93, 1, 0.0, 0.72, A::Normal), (13.0, 0.93, 2, 3.0, 0.8, A::Normal), (14.0, 0.93, 2, 0.0, 0.7, A::Normal), (14.67, 0.28, 2, 0.0, 0.45, A::DeadNote), (15.0, 0.93, 3, 4.0, 0.82, A::Normal),
    (16.0, 0.93, 3, 3.0, 0.72, A::Normal), (17.0, 0.93, 2, 2.0, 0.8, A::Normal), (18.0, 0.93, 1, 0.0, 0.7, A::Normal), (19.0, 0.93, 1, 2.0, 0.82, A::Normal), (19.67, 0.28, 1, 2.0, 0.45, A::DeadNote),
    (20.0, 0.93, 1, 3.0, 0.72, A::Normal), (21.0, 0.93, 1, 0.0, 0.8, A::Normal), (22.0, 0.93, 2, 3.0, 0.7, A::Normal), (22.67, 0.28, 2, 3.0, 0.45, A::DeadNote), (23.0, 0.93, 2, 1.0, 0.82, A::Normal),
    (24.0, 0.93, 2, 0.0, 0.72, A::Normal), (25.0, 0.93, 3, 3.0, 0.8, A::Normal), (26.0, 0.93, 3, 0.0, 0.7, A::Normal), (27.0, 0.93, 4, 3.0, 0.82, A::Normal), (27.67, 0.28, 4, 3.0, 0.45, A::DeadNote),
    (28.0, 0.93, 4, 1.0, 0.72, A::Normal), (29.0, 0.93, 3, 3.0, 0.8, A::Normal), (30.0, 0.93, 3, 0.0, 0.7, A::Normal), (30.67, 0.28, 3, 0.0, 0.45, A::DeadNote), (31.0, 0.93, 4, 0.0, 0.82, A::Normal),
    (32.0, 3.5, 4, 1.0, 0.8, A::Normal),
];

/// A slow melody with slides, vibrato and harmonics.
const BALLAD: &[Step] = &[
    (0.0, 2.8, 4, 3.0, 0.7, A::Normal), (3.0, 0.9, 2, 0.0, 0.55, A::Normal), (4.0, 2.8, 1, 2.0, 0.65, A::Vibrato), (7.0, 0.9, 1, 4.0, 0.55, A::Normal), (8.0, 2.8, 1, 5.0, 0.7, A::Vibrato),
    (11.0, 0.9, 1, 4.0, 0.5, A::Slide), (12.0, 2.5, 2, 7.0, 0.65, A::Vibrato), (14.6, 0.35, 2, 5.0, 0.5, A::Normal), (15.0, 0.9, 2, 4.0, 0.5, A::Normal), (16.0, 2.8, 3, 3.0, 0.7, A::Normal),
    (16.05, 2.7, 1, 9.0, 0.6, A::Slide), (19.0, 0.9, 1, 7.0, 0.55, A::Normal), (20.0, 1.9, 1, 12.0, 0.7, A::Vibrato), (22.0, 1.8, 1, 10.0, 0.6, A::Slide), (24.0, 3.8, 4, 3.0, 0.7, A::Normal),
    (24.6, 3.2, 2, 12.0, 0.6, A::Harmonic), (25.2, 2.6, 1, 12.0, 0.6, A::Harmonic),
];

/// The string snaps on the board on one and three, the palm answers.
const ROCKABILLY: &[Step] = &[
    (0.0, 0.6, 4, 0.0, 0.85, A::Slap), (0.67, 0.3, 4, 0.0, 0.55, A::Brush), (1.0, 0.3, 4, 0.0, 0.95, A::Brush), (1.67, 0.3, 4, 0.0, 0.6, A::Brush), (2.0, 0.6, 3, 2.0, 0.85, A::Slap),
    (2.67, 0.3, 3, 2.0, 0.55, A::Brush), (3.0, 0.3, 3, 2.0, 0.95, A::Brush), (3.67, 0.3, 3, 2.0, 0.6, A::Brush), (4.0, 0.6, 4, 0.0, 0.85, A::Slap), (4.67, 0.3, 4, 0.0, 0.55, A::Brush),
    (5.0, 0.3, 4, 0.0, 0.95, A::Brush), (5.67, 0.3, 4, 0.0, 0.6, A::Brush), (6.0, 0.6, 3, 2.0, 0.85, A::Slap), (6.67, 0.3, 3, 2.0, 0.55, A::Brush), (7.0, 0.3, 3, 2.0, 0.95, A::Brush),
    (7.67, 0.3, 3, 2.0, 0.6, A::Brush), (8.0, 0.6, 3, 0.0, 0.85, A::Slap), (8.67, 0.3, 3, 0.0, 0.55, A::Brush), (9.0, 0.3, 3, 0.0, 0.95, A::Brush), (9.67, 0.3, 3, 0.0, 0.6, A::Brush),
    (10.0, 0.6, 2, 2.0, 0.85, A::Slap), (10.67, 0.3, 2, 2.0, 0.55, A::Brush), (11.0, 0.3, 2, 2.0, 0.95, A::Brush), (11.67, 0.3, 2, 2.0, 0.6, A::Brush), (12.0, 0.6, 4, 0.0, 0.85, A::Slap),
    (12.67, 0.3, 4, 0.0, 0.55, A::Brush), (13.0, 0.3, 4, 0.0, 0.95, A::Brush), (13.67, 0.3, 4, 0.0, 0.6, A::Brush), (14.0, 0.6, 3, 2.0, 0.85, A::Slap), (14.67, 0.3, 3, 2.0, 0.55, A::Brush),
    (15.0, 0.3, 3, 2.0, 0.95, A::Brush), (15.67, 0.3, 3, 2.0, 0.6, A::Brush), (16.0, 0.6, 3, 2.0, 0.85, A::Slap), (16.67, 0.3, 3, 2.0, 0.55, A::Brush), (17.0, 0.3, 3, 2.0, 0.95, A::Brush),
    (17.67, 0.3, 3, 2.0, 0.6, A::Brush), (18.0, 0.6, 2, 4.0, 0.85, A::Slap), (18.67, 0.3, 2, 4.0, 0.55, A::Brush), (19.0, 0.3, 2, 4.0, 0.95, A::Brush), (19.67, 0.3, 2, 4.0, 0.6, A::Brush),
    (20.0, 0.6, 3, 0.0, 0.85, A::Slap), (20.67, 0.3, 3, 0.0, 0.55, A::Brush), (21.0, 0.3, 3, 0.0, 0.95, A::Brush), (21.67, 0.3, 3, 0.0, 0.6, A::Brush), (22.0, 0.6, 2, 2.0, 0.85, A::Slap),
    (22.67, 0.3, 2, 2.0, 0.55, A::Brush), (23.0, 0.3, 2, 2.0, 0.95, A::Brush), (23.67, 0.3, 2, 2.0, 0.6, A::Brush), (24.0, 0.6, 4, 0.0, 0.85, A::Slap), (24.67, 0.3, 4, 0.0, 0.55, A::Brush),
    (25.0, 0.3, 4, 0.0, 0.95, A::Brush), (25.67, 0.3, 4, 0.0, 0.6, A::Brush), (26.0, 0.6, 3, 2.0, 0.85, A::Slap), (26.67, 0.3, 3, 2.0, 0.55, A::Brush), (27.0, 0.3, 3, 2.0, 0.95, A::Brush),
    (27.67, 0.3, 3, 2.0, 0.6, A::Brush), (28.0, 0.6, 4, 0.0, 0.85, A::Slap), (28.67, 0.3, 4, 0.0, 0.55, A::Brush), (29.0, 0.3, 4, 0.0, 0.95, A::Brush), (29.67, 0.3, 4, 0.0, 0.6, A::Brush),
    (30.0, 0.6, 3, 2.0, 0.85, A::Slap), (30.67, 0.3, 3, 2.0, 0.55, A::Brush), (31.0, 0.3, 3, 2.0, 0.95, A::Brush), (31.67, 0.3, 3, 2.0, 0.6, A::Brush), (32.0, 2.0, 4, 0.0, 0.9, A::Slap),
];

/// Roots and fifths of a bossa.
const BOSSA: &[Step] = &[
    (0.0, 1.4, 3, 5.0, 0.72, A::Normal), (1.5, 0.45, 2, 7.0, 0.55, A::Normal), (2.0, 1.4, 2, 7.0, 0.68, A::Normal), (3.5, 0.45, 3, 5.0, 0.55, A::Normal), (4.0, 1.4, 3, 5.0, 0.72, A::Normal),
    (5.5, 0.45, 2, 7.0, 0.55, A::Normal), (6.0, 1.4, 2, 7.0, 0.68, A::Normal), (7.5, 0.45, 3, 5.0, 0.55, A::Normal), (8.0, 1.4, 2, 0.0, 0.72, A::Normal), (9.5, 0.45, 1, 2.0, 0.55, A::Normal),
    (10.0, 1.4, 1, 2.0, 0.68, A::Normal), (11.5, 0.45, 2, 0.0, 0.55, A::Normal), (12.0, 1.4, 4, 3.0, 0.72, A::Normal), (13.5, 0.45, 3, 5.0, 0.55, A::Normal), (14.0, 1.4, 3, 5.0, 0.68, A::Normal),
    (15.5, 0.45, 4, 3.0, 0.55, A::Normal), (16.0, 1.4, 3, 3.0, 0.72, A::Normal), (17.5, 0.45, 2, 5.0, 0.55, A::Normal), (18.0, 1.4, 2, 5.0, 0.68, A::Normal), (19.5, 0.45, 3, 3.0, 0.55, A::Normal),
    (20.0, 1.4, 3, 3.0, 0.72, A::Normal), (21.5, 0.45, 2, 5.0, 0.55, A::Normal), (22.0, 1.4, 2, 5.0, 0.68, A::Normal), (23.5, 0.45, 3, 3.0, 0.55, A::Normal), (24.0, 1.4, 4, 2.0, 0.72, A::Normal),
    (25.5, 0.45, 3, 4.0, 0.55, A::Normal), (26.0, 1.4, 3, 4.0, 0.68, A::Normal), (27.5, 0.45, 4, 2.0, 0.55, A::Normal), (28.0, 1.4, 3, 2.0, 0.72, A::Normal), (29.5, 0.45, 2, 4.0, 0.55, A::Normal),
    (30.0, 1.4, 2, 4.0, 0.68, A::Normal), (31.5, 0.45, 3, 2.0, 0.55, A::Normal), (32.0, 3.0, 4, 0.0, 0.7, A::Normal),
];

/// Slow and low, with the fifth string.
const LOW: &[Step] = &[
    (0.0, 1.9, 5, 1.0, 0.8, A::Normal), (2.0, 0.9, 4, 3.0, 0.65, A::Normal), (3.0, 0.9, 3, 3.0, 0.65, A::Normal), (4.0, 1.9, 5, 0.0, 0.8, A::Normal), (6.0, 0.9, 4, 2.0, 0.65, A::Normal),
    (7.0, 0.9, 5, 3.0, 0.7, A::Slide), (8.0, 2.9, 4, 0.0, 0.8, A::Normal), (11.0, 0.9, 5, 3.0, 0.7, A::Normal), (12.0, 3.5, 5, 0.0, 0.85, A::Normal),
];

pub(crate) fn render_all(dir: &Path) {
    println!("Rendering upright basses...");
    let both = |name: &str, x: [Vec<f32>; 2]| {
        for (kind, [l, r]) in [("room", room(&x)), ("dry", x)] {
            let name = format!("{name}_{kind}.wav");
            let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
            write_wav_stereo_16(&dir.join(&name), &l, &r).expect("write wav");
            println!("  {name}: {:.1} s, peak {:.1} dBFS", l.len() as f32 / SAMPLE_RATE, 20.0 * peak.log10());
        }
    };
    both("u1_carved_walk", play(line(132.0, D::Finger, WALK), Model::Carved, &[], 17.5));
    both("u2_carved_ballad", play(line(66.0, D::Finger, BALLAD), Model::Carved, &[(P::Fingertip, 0.8), (P::Growl, 0.7)], 27.5));
    both("u3_plywood_gut_slap", play(line(176.0, D::Finger, ROCKABILLY), Model::Plywood, &[(P::Strings, 1.0)], 12.5));
    both("u4_plywood_bossa", play(line(126.0, D::Finger, BOSSA), Model::Plywood, &[], 17.5));
    both("u5_carved_five_strings", play(line(60.0, D::Finger, LOW), Model::Carved, &[(P::StringCount, 5.0)], 17.0));
    both("u6_carved_gut_walk", play(line(112.0, D::Finger, WALK), Model::Carved, &[(P::Strings, 1.0)], 20.5));
}
