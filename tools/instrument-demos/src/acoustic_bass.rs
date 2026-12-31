//! Demos of the acoustic basses: dry as from the microphones, and in a small room for listening only.

use std::path::Path;

use acoustic_bass_core::profile::Model;
use acoustic_bass_core::{AcousticBassEngine, AcousticBassParamId as P};
use plucked_string_core::string_wg::{Articulation as A, PickDirection as D};

use crate::bass::{line, twice, Step};
use crate::{write_wav_stereo_16, Timeline, SAMPLE_RATE};

fn play(mut t: Timeline, model: Model, params: &[(P, f32)], sec: f32) -> [Vec<f32>; 2] {
    let mut e = Box::new(AcousticBassEngine::new(model));
    for (id, v) in params {
        e.set_param(*id, *v);
    }
    e.prepare(SAMPLE_RATE);
    let (l, r) = t.play(&mut *e, sec, AcousticBassEngine::handle_event, AcousticBassEngine::process_block);
    [l, r]
}

/// A stand-in for the room that follows in a real session: eight delays that feed each other, without the lows. No part of the instrument.
pub(crate) fn room(x: &[Vec<f32>; 2]) -> [Vec<f32>; 2] {
    const LENGTHS: [usize; 8] = [1031, 1327, 1523, 1801, 2053, 2311, 2647, 2939];
    let mut lines = LENGTHS.map(|n| vec![0.0f32; n]);
    let (mut damp, mut low) = ([0.0f32; 8], [0.0f32; 2]);
    let mut out = x.clone();
    for n in 0..x[0].len() {
        let send = [0, 1].map(|c| {
            low[c] += (x[c][n] - low[c]) * 0.02;
            x[c][n] - low[c]
        });
        let mut v = [0.0f32; 8];
        for i in 0..8 {
            damp[i] += (lines[i][n % LENGTHS[i]] - damp[i]) * 0.35;
            // 0.45 s until it is 60 dB down.
            v[i] = damp[i] * 10f32.powf(-3.0 * LENGTHS[i] as f32 / (0.45 * SAMPLE_RATE));
        }
        let mean = v.iter().sum::<f32>() * 0.25;
        for i in 0..8 {
            lines[i][n % LENGTHS[i]] = v[i] - mean + 0.35 * send[i % 2];
        }
        for c in 0..2 {
            out[c][n] += 0.30 * (v[c] - v[c + 2] + v[c + 4] - v[c + 6]);
        }
    }
    out
}

/// Roots, fifths and small runs of a folk song in G, let ring.
const FOLK: &[Step] = &[
    (0.0, 1.4, 4, 3.0, 0.75, A::Normal), (1.5, 0.45, 3, 2.0, 0.55, A::Normal), (2.0, 0.9, 2, 0.0, 0.65, A::Normal), (3.0, 0.45, 3, 5.0, 0.6, A::Normal), (3.5, 0.45, 3, 2.0, 0.55, A::Normal),
    (4.0, 1.4, 3, 3.0, 0.75, A::Normal), (5.5, 0.45, 2, 2.0, 0.55, A::Normal), (6.0, 0.9, 1, 0.0, 0.65, A::Normal), (7.0, 0.45, 2, 2.0, 0.6, A::Normal), (7.5, 0.45, 2, 0.0, 0.55, A::Normal),
    (8.0, 1.4, 4, 0.0, 0.8, A::Normal), (9.5, 0.45, 3, 2.0, 0.55, A::Normal), (10.0, 0.9, 2, 2.0, 0.65, A::Normal), (11.0, 0.45, 1, 0.0, 0.65, A::Normal), (11.5, 0.45, 2, 4.0, 0.55, A::Hammer),
    (12.0, 1.4, 2, 0.0, 0.75, A::Normal), (13.5, 0.45, 3, 5.0, 0.55, A::Normal), (14.0, 0.45, 3, 4.0, 0.6, A::Normal), (14.5, 0.45, 3, 2.0, 0.6, A::Normal), (15.0, 0.45, 3, 0.0, 0.65, A::Normal), (15.5, 0.45, 4, 2.0, 0.65, A::Normal),
    (16.0, 3.5, 4, 3.0, 0.75, A::Normal), (16.05, 3.4, 1, 4.0, 0.55, A::Normal),
];

/// Driving eighths with a pick, each bar opened by a slide or a run.
fn driving() -> Vec<Step> {
    let mut v = Vec::new();
    for (bar, (string, fret)) in [(3u8, 0.0), (4, 3.0), (2, 0.0), (4, 0.0)].into_iter().enumerate() {
        for n in 0..8 {
            let at = bar as f32 * 4.0 + n as f32 * 0.5;
            let (string, fret) = match n { 6 => (3, [2.0, 2.0, 5.0, 2.0][bar]), 7 => (3, [3.0, 0.0, 2.0, 4.0][bar]), _ => (string, fret) };
            v.push((at, 0.46, string, fret, if n % 4 == 0 { 0.88 } else { 0.66 }, if n % 4 == 3 { A::PalmMute } else { A::Normal }));
        }
    }
    v
}

/// Thumb and pops as in an unplugged session.
const UNPLUGGED: &[Step] = &[
    (0.0, 0.7, 4, 0.0, 0.85, A::Slap), (0.75, 0.2, 2, 2.0, 0.6, A::Pop), (1.0, 0.2, 4, 0.0, 0.45, A::DeadNote), (1.5, 0.2, 4, 3.0, 0.8, A::Slap), (1.75, 0.6, 3, 0.0, 0.8, A::Slap),
    (2.5, 0.2, 1, 0.0, 0.65, A::Pop), (2.75, 0.2, 1, 2.0, 0.6, A::Hammer), (3.0, 0.2, 3, 0.0, 0.45, A::DeadNote), (3.25, 0.2, 3, 2.0, 0.8, A::Slap), (3.5, 0.45, 2, 2.0, 0.65, A::Pop),
    (4.0, 0.7, 3, 3.0, 0.85, A::Slap), (4.75, 0.2, 1, 5.0, 0.65, A::Pop), (5.0, 0.2, 3, 3.0, 0.45, A::DeadNote), (5.5, 0.4, 3, 3.0, 0.8, A::Slap), (6.0, 0.7, 2, 0.0, 0.8, A::Slap),
    (6.75, 0.2, 1, 2.0, 0.65, A::Pop), (7.0, 0.2, 2, 0.0, 0.45, A::DeadNote), (7.25, 0.2, 4, 2.0, 0.8, A::Slap), (7.5, 0.45, 1, 0.0, 0.65, A::Pop),
];

/// Tenths and a melody high on the neck, with harmonics at the end.
const SOLO: &[Step] = &[
    (0.0, 1.9, 4, 3.0, 0.7, A::Normal), (0.05, 1.8, 1, 4.0, 0.6, A::Normal), (2.0, 0.95, 1, 7.0, 0.65, A::Vibrato), (3.0, 0.9, 1, 5.0, 0.6, A::Normal),
    (4.0, 1.9, 3, 3.0, 0.7, A::Normal), (4.05, 1.8, 1, 9.0, 0.6, A::Slide), (6.0, 0.95, 1, 7.0, 0.65, A::Normal), (7.0, 0.9, 1, 5.0, 0.6, A::Pull),
    (8.0, 1.9, 4, 0.0, 0.7, A::Normal), (8.05, 1.8, 1, 0.0, 0.6, A::Normal), (10.0, 0.95, 2, 5.0, 0.65, A::Normal), (11.0, 0.9, 2, 7.0, 0.65, A::Slide),
    (12.0, 1.9, 2, 0.0, 0.7, A::Normal), (12.05, 0.9, 1, 11.0, 0.65, A::Normal), (13.0, 0.9, 1, 12.0, 0.65, A::Hammer), (14.0, 1.8, 1, 14.0, 0.7, A::Vibrato),
    (16.0, 3.8, 4, 3.0, 0.65, A::Normal), (16.5, 3.4, 2, 12.0, 0.7, A::Harmonic), (17.0, 3.0, 1, 12.0, 0.7, A::Harmonic), (17.5, 2.6, 1, 7.0, 0.7, A::Harmonic),
];

/// Slow and low, with the fifth string.
const LOW: &[Step] = &[
    (0.0, 1.9, 5, 0.0, 0.8, A::Normal), (2.0, 0.9, 4, 2.0, 0.65, A::Normal), (3.0, 0.9, 3, 2.0, 0.6, A::Normal), (4.0, 1.4, 5, 3.0, 0.8, A::Normal), (5.5, 0.45, 5, 5.0, 0.65, A::Normal),
    (6.0, 0.9, 3, 0.0, 0.65, A::Normal), (7.0, 0.9, 5, 5.0, 0.65, A::Slide), (8.0, 1.4, 4, 0.0, 0.8, A::Normal), (9.5, 0.45, 4, 2.0, 0.6, A::Hammer), (10.0, 0.9, 2, 2.0, 0.65, A::Normal),
    (11.0, 0.9, 5, 2.0, 0.7, A::Normal), (12.0, 3.0, 5, 0.0, 0.8, A::Normal), (12.05, 2.9, 2, 4.0, 0.55, A::Normal),
];

/// A walk in F on tape strings.
const WALK: &[Step] = &[
    (0.0, 0.9, 4, 1.0, 0.75, A::Normal), (1.0, 0.9, 3, 0.0, 0.68, A::Normal), (2.0, 0.9, 3, 3.0, 0.72, A::Normal), (3.0, 0.9, 2, 0.0, 0.68, A::Normal),
    (4.0, 0.9, 3, 1.0, 0.75, A::Normal), (5.0, 0.9, 2, 0.0, 0.68, A::Normal), (6.0, 0.9, 2, 3.0, 0.72, A::Normal), (6.67, 0.3, 2, 3.0, 0.4, A::DeadNote), (7.0, 0.9, 2, 2.0, 0.68, A::Normal),
    (8.0, 0.9, 1, 0.0, 0.75, A::Normal), (9.0, 0.9, 2, 3.0, 0.68, A::Normal), (10.0, 0.9, 2, 0.0, 0.72, A::Normal), (11.0, 0.9, 3, 1.0, 0.68, A::Normal),
    (12.0, 0.9, 3, 3.0, 0.75, A::Normal), (13.0, 0.9, 2, 2.0, 0.68, A::Normal), (13.67, 0.3, 2, 2.0, 0.4, A::DeadNote), (14.0, 0.9, 1, 3.0, 0.72, A::Normal), (15.0, 0.9, 4, 0.0, 0.7, A::Normal),
    (16.0, 2.5, 4, 1.0, 0.78, A::Normal),
];

pub(crate) fn render_all(dir: &Path) {
    println!("Rendering acoustic basses...");
    let both = |name: &str, x: [Vec<f32>; 2]| {
        for (kind, [l, r]) in [("room", room(&x)), ("dry", x)] {
            let name = format!("{name}_{kind}.wav");
            let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
            write_wav_stereo_16(&dir.join(&name), &l, &r).expect("write wav");
            println!("  {name}: {:.1} s, peak {:.1} dBFS", l.len() as f32 / SAMPLE_RATE, 20.0 * peak.log10());
        }
    };
    both("a1_jumbo_fingers", play(line(92.0, D::Finger, FOLK), Model::Jumbo, &[], 14.5));
    both("a2_jumbo_pick", play(line(126.0, D::Down, &twice(&driving(), 4.0)), Model::Jumbo, &[(P::FingerMix, 0.0), (P::PluckPosition, 0.15)], 16.5));
    both("a3_slim_slap", play(line(96.0, D::Finger, &twice(UNPLUGGED, 2.0)), Model::Slim, &[], 11.5));
    both("a4_slim_solo", play(line(76.0, D::Finger, SOLO), Model::Slim, &[(P::PluckPosition, 0.16), (P::Pickup, 0.0)], 17.0));
    both("a5_jumbo_five_strings_pickup", play(line(72.0, D::Finger, LOW), Model::Jumbo, &[(P::StringCount, 5.0), (P::Pickup, 0.5)], 14.5));
    both("a6_jumbo_tape", play(line(120.0, D::Finger, WALK), Model::Jumbo, &[(P::Strings, 1.0)], 10.5));
}
