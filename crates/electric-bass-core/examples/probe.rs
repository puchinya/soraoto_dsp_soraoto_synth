//! Numbers of single notes: level, partials, octaves and decay. `cargo run --release -p electric-bass-core --example probe`
use electric_bass_core::{profile::*, *};
use plucked_string_core::{event::PlayEvent, math::midi_to_hz, string_wg::*};
use ElectricBassParamId as P;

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

/// How the partials of a fretless note go on: some should swell after the pluck, as the string grazes the board.
fn bloom() {
    for (string, fret, vel) in [(2u8, 7, 0.4f32), (2, 7, 0.7), (1, 9, 0.7), (3, 5, 0.7), (4, 5, 0.7)] {
        for fretless in [0.0, 1.0] {
            let mut e = Box::new(ElectricBassEngine::new(Model::TwinSingle));
            for (id, v) in [(P::Fretless, fretless), (P::Pickup, 0.2)] {
                e.set_param(id, v);
            }
            let pitch = STANDARD_TUNING[string as usize - 1] + fret as f32;
            e.handle_event(PlayEvent::NoteOn { event_id: 1, pitch_semitones: pitch, velocity: vel, articulation: Articulation::Normal,
                string: Some(string), fret: Some(fret), pick_direction: PickDirection::Finger, harmonic_node: 0 });
            let (mut l, mut r) = (vec![0.0; 80_000], vec![0.0; 80_000]);
            e.process_block(&mut l, &mut r);
            let f = midi_to_hz(pitch) as f64;
            println!("s{string} f{fret} v{vel} {}", if fretless > 0.0 { "fretless" } else { "fretted" });
            for (name, from, to) in [("h1-2", 1, 2), ("h3-6", 3, 6), ("h7-12", 7, 12), ("h13-24", 13, 24)] {
                let row: Vec<String> = [0.03f64, 0.1, 0.2, 0.35, 0.6, 1.0, 1.4].iter().map(|t| {
                    let at = (t * 48_000.0) as usize;
                    let x = &l[at..at + 4800];
                    let p: f64 = (from..=to).map(|n| {
                        let n = n as f64;
                        (0..9).map(|i| 10f64.powf(amp(x, n * f * (1.0 + 1.5e-5 * n * n * i as f64)) / 10.0)).fold(0.0, f64::max)
                    }).sum();
                    format!("{:>4.0}", 10.0 * p.log10())
                }).collect();
                println!("    {name:<7}{}", row.join(""));
            }
        }
    }
}

fn main() {
    if std::env::args().any(|a| a == "bloom") {
        return bloom();
    }
    let db = |x: f32| 20.0 * x.max(1e-9).log10();
    for (model, fretless, set) in [(Model::SplitCoil, 0.0, 0.0), (Model::SplitCoil, 0.0, 1.0), (Model::TwinSingle, 0.0, 0.0), (Model::TwinSingle, 1.0, 0.0), (Model::Active, 0.0, 0.0)] {
        println!("{model:?} fretless {fretless} flat {set}");
        for (string, fret, vel, art) in [
            (5u8, 0, 0.7f32, Articulation::Normal), (4, 0, 0.3, Articulation::Normal), (4, 0, 0.7, Articulation::Normal), (4, 0, 1.0, Articulation::Normal),
            (3, 7, 0.7, Articulation::Normal), (1, 0, 0.7, Articulation::Normal), (1, 12, 0.7, Articulation::Normal),
            (4, 0, 0.7, Articulation::Slap), (4, 0, 1.0, Articulation::Slap), (3, 5, 0.7, Articulation::Slap),
            (1, 5, 0.7, Articulation::Pop), (1, 5, 1.0, Articulation::Pop), (4, 3, 0.7, Articulation::PalmMute), (3, 5, 0.7, Articulation::DeadNote),
        ] {
            let mut e = Box::new(ElectricBassEngine::new(model));
            for (id, v) in [(P::Fretless, fretless), (P::Strings, set), (P::StringCount, 5.0)] {
                e.set_param(id, v);
            }
            let pitch = STANDARD_TUNING[string as usize - 1] + fret as f32;
            e.handle_event(PlayEvent::NoteOn { event_id: 1, pitch_semitones: pitch, velocity: vel, articulation: art, string: Some(string),
                fret: Some(fret), pick_direction: PickDirection::Finger, harmonic_node: 0 });
            let (mut l, mut r) = (vec![0.0; 3 * 48_000], vec![0.0; 3 * 48_000]);
            e.process_block(&mut l, &mut r);
            let f = midi_to_hz(pitch) as f64;
            let peak = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let first = l.iter().position(|v| v.abs() > 0.3 * peak).unwrap_or(0) as f32 / 48.0;
            let partials: Vec<String> = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 12.0, 20.0].iter()
                .map(|n| format!("{:.0}", (0..40).map(|i| amp(&l[4800..19_200], n * f * (1.0 + 4e-6 * n * n * i as f64))).fold(-200.0, f64::max))).collect();
            // Power in octaves from 30 Hz, over the first 0.15 s and from 0.5 s on.
            let octaves = |x: &[f32]| (0..9).map(|b| {
                let lo = 30.0 * 2f64.powi(b);
                let step = (lo / 12.0).max(6.0);
                let p: f64 = (0..).map(|i| lo + step * i as f64).take_while(|f| *f < 2.0 * lo).map(|f| 10f64.powf(amp(x, f) / 10.0)).sum::<f64>() * step / 6.0;
                format!("{:.0}", 10.0 * p.log10())
            }).collect::<Vec<_>>().join(" ");
            let t60 = |n: f64| 60.0 * 1.6 / (amp(&l[14_400..43_200], n * f) - amp(&l[91_200..120_000], n * f));
            println!("  s{string} f{fret:<2} v{vel} {:<9} peak {:>5.1} at {first:>4.1} ms | partials {} | octaves {} | later {} | T60 {:.0} {:.0} {:.0}",
                format!("{art:?}"), db(peak), partials.join(" "), octaves(&l[..7200]), octaves(&l[24_000..31_200]), t60(1.0), t60(3.0), t60(6.0));
        }
    }
}
