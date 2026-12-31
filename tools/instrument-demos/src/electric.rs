//! Demos of the electric guitars: dry as from the jack, and through a small amplifier for listening only.

use std::path::Path;

use electric_guitar_core::profile::Model;
use electric_guitar_core::{ElectricGuitarEngine, ElectricGuitarParamId as P};
use plucked_string_core::event::PlayEvent;
use plucked_string_core::math::Rng;
use plucked_string_core::string_wg::{Articulation as A, PickDirection as D};
use plucked_string_core::strum::{StrumParams, StrumStroke};

use crate::{write_wav_stereo_16, Timeline, SAMPLE_RATE};

type Voicing = [Option<i32>; 6];

const fn chord(v: [i32; 6]) -> Voicing {
    let mut out = [None; 6];
    let mut i = 0;
    while i < 6 {
        if v[i] >= 0 {
            out[i] = Some(v[i]);
        }
        i += 1;
    }
    out
}

fn play(mut t: Timeline, model: Model, params: &[(P, f32)], sec: f32) -> Vec<f32> {
    let mut e = Box::new(ElectricGuitarEngine::new(model));
    for (id, v) in params {
        e.set_param(*id, *v);
    }
    e.prepare(SAMPLE_RATE);
    t.play(&mut *e, sec, ElectricGuitarEngine::handle_event, ElectricGuitarEngine::process_block).0
}

/// A stand-in for the amplifier that follows in a real session: input stage, two stages of drive at four times the rate, and the
/// roll-off of a closed cabinet. It is no part of the instrument.
pub(crate) fn amp(x: &[f32], drive: f32, low_cut_hz: f32) -> Vec<f32> {
    let sr = SAMPLE_RATE;
    let pole = |f: f32, rate: f32| 1.0 - (-std::f32::consts::TAU * f / rate).exp();
    let (mut low, mut last, mut mid, mut dc) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut down = [0.0f32; 4];
    let mut cab = [0.0f32; 4];
    let mut body = [0.0f32; 2];
    let mut out: Vec<f32> = x
        .iter()
        .map(|v| {
            low += (v - low) * pole(low_cut_hz, sr);
            let v = v - low;
            for i in 1..=4 {
                let up = last + (v - last) * i as f32 / 4.0;
                let a = (up * drive + 0.12).tanh();
                mid += (a - mid) * pole(7000.0, 4.0 * sr);
                let mut y = (mid * (1.0 + 0.25 * drive).min(4.0)).tanh();
                for d in &mut down {
                    *d += (y - *d) * pole(14_000.0, 4.0 * sr);
                    y = *d;
                }
            }
            last = v;
            dc += (down[3] - dc) * pole(25.0, sr);
            let mut y = down[3] - dc;
            for c in &mut cab {
                *c += (y - *c) * pole(6500.0, sr);
                y = *c;
            }
            // Presence of the loudspeaker near 2.5 kHz, and its resonance.
            body[0] += (y - body[0]) * pole(1800.0, sr);
            body[1] += (y - body[1]) * pole(110.0, sr);
            y + 0.8 * (y - body[0]) + 0.3 * body[1]
        })
        .collect();
    let peak = out.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
    out.iter_mut().for_each(|v| *v *= 0.7 / peak);
    out
}

pub(crate) fn save(dir: &Path, name: &str, parts: &[Vec<f32>]) {
    let x: Vec<f32> = parts.concat();
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    write_wav_stereo_16(&dir.join(name), &x, &x).expect("write wav");
    println!("  {name}: {:.1} s, peak {:.1} dBFS", x.len() as f32 / SAMPLE_RATE, 20.0 * peak.log10());
}

/// Chords as arpeggios and strums: E minor 9, C major 7, G, D.
fn clean() -> Timeline {
    let mut t = Timeline::new();
    let chords = [chord([0, 2, 0, 0, 0, 2]), chord([-1, 3, 2, 0, 0, 0]), chord([3, 2, 0, 0, 3, 3]), chord([-1, -1, 0, 2, 3, 2])];
    let beat = 60.0 / 92.0;
    for (bar, v) in chords.iter().enumerate() {
        let start = 0.1 + bar as f32 * 2.0 * beat;
        let strings: Vec<usize> = (0..6).filter(|i| v[*i].is_some()).collect();
        for n in 0..8 {
            let i = strings[[0, 2, 3, 1, 3, 2, 3, 1][n].min(strings.len() - 1)];
            t.note(start + n as f32 * beat / 4.0, Some(beat * 1.2), 6 - i as u8, v[i].unwrap(), 0.5 + 0.1 * ((n % 4 == 0) as u8 as f32), A::Normal, D::Down);
        }
    }
    let mut rng = Rng::new(7);
    let start = 0.1 + 8.0 * beat;
    for (bar, v) in chords.iter().enumerate() {
        for (at, down, vel) in [(0.0, true, 0.75), (0.75, false, 0.5), (1.0, true, 0.65), (1.5, false, 0.55)] {
            let stroke = StrumStroke::<6> {
                voicing: *v, down, velocity: vel, bpm: 92.0, duration_beats: 0.5, articulation: A::Normal, is_arp: false, is_fermata: false,
                soft_thumb: false,
            };
            t.strum_human(start + (bar as f32 * 2.0 + at) * beat, &StrumParams::default_const(), &stroke, &mut rng);
        }
    }
    t.damper(start + 8.0 * beat);
    t
}

/// Sixteenth notes with dead strokes, as in funk.
fn cutting() -> Timeline {
    let mut t = Timeline::new();
    let step = 60.0 / 104.0 / 4.0;
    let v = chord([-1, -1, 7, 7, 8, 7]);
    for bar in 0..2 {
        for (n, kind) in "X.xxX.xXx.xXX.xx".chars().enumerate() {
            let at = 0.1 + (bar * 16 + n) as f32 * step;
            let down = n % 2 == 0;
            match kind {
                'X' => {
                    t.strum(at, v, down, 0.75, 6.0, A::Staccato);
                    t.damper(at + step * 0.8);
                }
                'x' => t.strum(at, v, down, 0.45, 5.0, A::DeadNote),
                _ => {}
            }
        }
    }
    t
}

/// A riff with palm mutes and power chords.
fn riff() -> Timeline {
    let mut t = Timeline::new();
    let step = 60.0 / 126.0 / 2.0;
    for bar in 0..4 {
        let root = [0, 3, 5, 3][bar];
        for n in 0..8 {
            let at = 0.1 + (bar * 8 + n) as f32 * step;
            if n == 0 || n == 3 || n == 6 {
                for (string, fret) in [(6u8, root), (5, root + 2), (4, root + 2)] {
                    t.note(at + (6 - string) as f32 * 0.003, Some(step * if n == 6 { 1.9 } else { 0.95 }), string, fret, 0.85, A::Normal, D::Down);
                }
            } else if n != 7 {
                for (string, fret) in [(6u8, root), (5, root + 2)] {
                    t.note(at + (6 - string) as f32 * 0.003, Some(step * 0.9), string, fret, 0.7, A::PalmMute, D::Down);
                }
            }
        }
    }
    t
}

/// A line with bends, vibrato, slides, hammer-ons, pull-offs and a harmonic.
fn lead() -> Timeline {
    let mut t = Timeline::new();
    let b = 60.0 / 84.0;
    t.note(0.1, Some(b * 0.5), 3, 7, 0.7, A::Normal, D::Down);
    let bent = t.note(0.1 + b * 0.5, Some(b * 1.45), 2, 8, 0.85, A::Normal, D::Down);
    for i in 0..=20 {
        t.push_sec(0.1 + b * 0.65 + i as f32 * 0.008, PlayEvent::PitchBend { event_id: bent, semitones: 0.1 * i as f32 });
    }
    t.push_sec(0.1 + b * 1.1, PlayEvent::Vibrato { event_id: bent, depth_norm: 1.0 });
    let run = [
        (2.0, 1, 5, A::Normal, 0.5), (2.25, 1, 8, A::Hammer, 0.5), (2.5, 1, 5, A::Pull, 0.5), (2.75, 2, 8, A::Normal, 0.5),
        (3.0, 2, 5, A::Pull, 0.5), (3.25, 3, 7, A::Normal, 0.3), (3.5, 3, 9, A::Slide, 1.5), (5.0, 4, 7, A::Normal, 0.5),
        (5.5, 3, 5, A::Normal, 0.5), (6.0, 3, 7, A::Vibrato, 2.0),
    ];
    for (at, string, fret, art, len) in run {
        t.note(0.1 + at * b, Some(len * b * 0.98), string, fret, 0.75, art, D::Down);
    }
    for (i, string) in [4u8, 3, 2].into_iter().enumerate() {
        let id = t.alloc_id();
        let open = crate::OPEN_STD[string as usize - 1];
        t.push_sec(0.1 + (8.2 + 0.25 * i as f32) * b, PlayEvent::NoteOn {
            event_id: id, pitch_semitones: open, velocity: 0.8, articulation: A::Harmonic, string: Some(string), fret: Some(0),
            pick_direction: D::Down, harmonic_node: 12,
        });
    }
    t
}

/// Two-five-one with soft chords and a line.
fn jazz() -> Timeline {
    let mut t = Timeline::new();
    let b = 60.0 / 116.0;
    let bars = [chord([-1, 5, 3, 5, 6, -1]), chord([3, -1, 3, 4, 3, -1]), chord([-1, 3, 2, 4, 3, -1]), chord([-1, 3, 2, 4, 3, -1])];
    for (bar, v) in bars.iter().enumerate() {
        for (at, vel) in [(0.0, 0.5), (1.5, 0.4)] {
            t.strum(0.1 + (bar as f32 * 4.0 + at) * b, *v, true, vel, 14.0, A::Normal);
        }
        t.damper(0.1 + (bar as f32 * 4.0 + 3.6) * b);
    }
    let start = 0.1 + 16.0 * b;
    let line = [(3, 7), (2, 6), (1, 5), (1, 8), (2, 8), (2, 6), (3, 7), (3, 5), (4, 7), (4, 5), (3, 4), (3, 7), (2, 5), (3, 5), (4, 5)];
    for (i, (string, fret)) in line.into_iter().enumerate() {
        let swing = if i % 2 == 1 { 0.12 } else { 0.0 };
        let len = if i + 1 == line.len() { 2.5 } else { 0.48 };
        t.note(start + (i as f32 * 0.5 + swing) * b, Some(len * b), string, fret, 0.55 + 0.1 * (i % 2) as f32, A::Normal, D::Down);
    }
    t
}

pub(crate) fn render_all(dir: &Path) {
    println!("Rendering electric guitars...");
    let triple = Model::TripleSingle;
    // All positions of the switch, one after the other.
    let positions: Vec<_> = [1.0, 0.75, 0.5, 0.25, 0.0].iter().map(|p| play(clean(), triple, &[(P::Pickup, *p)], 11.5)).collect();
    save(dir, "e1_triple_single_clean_dry.wav", &positions[..1]);
    save(dir, "e1_triple_single_clean_amp.wav", &[amp(&positions[0], 1.6, 50.0)]);
    save(dir, "e1_triple_single_pickups_amp.wav", &positions.iter().map(|x| amp(&x[..(5.3 * SAMPLE_RATE) as usize], 1.6, 50.0)).collect::<Vec<_>>());
    let cut = play(cutting(), triple, &[(P::Pickup, 0.75)], 5.0);
    save(dir, "e2_triple_single_cutting_dry.wav", &[cut.clone()]);
    save(dir, "e2_triple_single_cutting_amp.wav", &[amp(&cut, 1.8, 50.0)]);
    let twin = play(clean(), Model::TwinSingle, &[(P::Pickup, 0.0)], 11.5);
    save(dir, "e3_twin_single_clean_dry.wav", &[twin.clone()]);
    save(dir, "e3_twin_single_crunch_amp.wav", &[amp(&twin, 5.0, 50.0)]);
    let heavy = play(riff(), Model::Humbucker, &[(P::Pickup, 0.0), (P::PickHardness, 0.8)], 8.5);
    save(dir, "e4_humbucker_riff_dry.wav", &[heavy.clone()]);
    save(dir, "e4_humbucker_riff_amp.wav", &[amp(&heavy, 45.0, 130.0)]);
    let solo = play(lead(), Model::Humbucker, &[(P::Pickup, 1.0), (P::Tone, 0.8)], 9.5);
    save(dir, "e5_humbucker_lead_dry.wav", &[solo.clone()]);
    save(dir, "e5_humbucker_lead_amp.wav", &[amp(&solo, 30.0, 130.0)]);
    let hollow = play(jazz(), Model::Hollow, &[(P::Strings, 1.0), (P::Tone, 0.55), (P::PickPosition, 0.2), (P::PickHardness, 0.35)], 15.0);
    save(dir, "e6_hollow_jazz_dry.wav", &[hollow.clone()]);
    save(dir, "e6_hollow_jazz_amp.wav", &[amp(&hollow, 1.2, 50.0)]);
}
