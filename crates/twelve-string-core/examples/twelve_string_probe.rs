//! Numbers of single notes: level, partials, octaves and decay. `cargo run --release -p twelve-string-core --example twelve_string_probe`
use twelve_string_core::{profile::*, *};
use plucked_string_core::{event::PlayEvent, math::midi_to_hz, string_wg::*};
use TwelveStringParamId as P;

fn amp(x: &[f32], f: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, v) in x.iter().enumerate() {
        let win = 1.0 - (std::f64::consts::TAU * n as f64 / x.len() as f64).cos();
        let (s, c) = (std::f64::consts::TAU * f * n as f64 / 48_000.0).sin_cos();
        re += win * *v as f64 * c;
        im += win * *v as f64 * s;
    }
    20.0 * (2.0 * (re * re + im * im).sqrt() / x.len() as f64 + 1e-9).log10()
}

fn main() {
    for m in Model::ALL {
        println!("{m:?} {:?}", sound_box(m).air_and_top());
    }
    let db = |x: f32| 20.0 * x.max(1e-9).log10();
    for (model, set, pickup) in [(Model::Dreadnought, 0.0, 0.0), (Model::Jumbo, 0.0, 0.0), (Model::Auditorium, 0.0, 0.0), (Model::Dreadnought, 1.0, 0.0), (Model::Dreadnought, 0.0, 1.0)] {
        println!("{model:?} strings {set} pickup {pickup}");
        for (string, fret, vel, art) in [
            (3u8, 0, 0.3f32, Articulation::Normal), (3, 0, 0.7, Articulation::Normal), (3, 0, 1.0, Articulation::Normal), (6, 0, 0.7, Articulation::Normal),
            (6, 3, 0.7, Articulation::Normal), (5, 0, 0.7, Articulation::Normal), (5, 3, 0.7, Articulation::Normal), (4, 0, 0.7, Articulation::Normal),
            (2, 1, 0.7, Articulation::Normal), (1, 0, 0.7, Articulation::Normal), (1, 5, 0.7, Articulation::Normal), (1, 12, 0.7, Articulation::Normal),
            (4, 0, 0.7, Articulation::Slap), (4, 0, 0.7, Articulation::DeadNote), (4, 0, 0.7, Articulation::PalmMute),
        ] {
            let mut e = Box::new(TwelveStringEngine::new(model));
            for (id, v) in [(P::Pickup, pickup), (P::Strings, set)] {
                e.set_param(id, v);
            }
            let pitch = STANDARD_TUNING[string as usize - 1] + fret as f32;
            e.handle_event(PlayEvent::NoteOn { event_id: 1, pitch_semitones: pitch, velocity: vel, articulation: art, string: Some(string),
                fret: Some(fret), pick_direction: PickDirection::Down, harmonic_node: 0 });
            let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
            e.process_block(&mut l, &mut r);
            let f = midi_to_hz(pitch) as f64;
            let peak = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let first = l.iter().position(|v| v.abs() > 0.3 * peak).unwrap_or(0) as f32 / 48.0;
            let partials: Vec<String> = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 12.0, 20.0].iter()
                .map(|n| format!("{:.0}", (0..40).map(|i| amp(&l[4800..19_200], n * f * (1.0 + 2e-5 * n * n * i as f64))).fold(-200.0, f64::max))).collect();
            // Power in octaves, over the first 0.15 s and from 0.5 s on.
            let octaves = |x: &[f32]| (0..8).map(|b| {
                let w = std::f64::consts::TAU * 90.0 * 2f64.powi(b) / 48_000.0;
                let alpha = w.sin() / 2.8;
                let mut z = [[0.0f64; 2]; 2];
                let p: f64 = x.iter().map(|v| {
                    let mut v = *v as f64;
                    for z in &mut z {
                        let y = (alpha * v + z[0]) / (1.0 + alpha);
                        *z = [z[1] + 2.0 * w.cos() * y, -alpha * v - (1.0 - alpha) * y];
                        v = y;
                    }
                    v * v
                }).sum();
                format!("{:.0}", 10.0 * (p / x.len() as f64 + 1e-15).log10())
            }).collect::<Vec<_>>().join(" ");
            let near = |x: &[f32], n: f64| (0..40).map(|i| amp(x, n * f * (1.0 + 2e-5 * n * n * i as f64))).fold(-200.0, f64::max);
            let t60 = |n: f64| 60.0 * 0.4 / (near(&l[4800..14_400], n) - near(&l[24_000..33_600], n));
            println!("  s{string} f{fret:<2} v{vel} {:<9} peak {:>5.1} at {first:>4.1} ms | partials {} | octaves {} | later {} | T60 {:.1} {:.1} {:.1}",
                format!("{art:?}"), db(peak), partials.join(" "), octaves(&l[..7200]), octaves(&l[24_000..31_200]), t60(1.0), t60(3.0), t60(6.0));
        }
    }
}
