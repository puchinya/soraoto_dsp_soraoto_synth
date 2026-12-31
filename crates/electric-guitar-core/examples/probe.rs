//! Numbers of single notes: level, spectrum of the partials and decay. `cargo run --release -p electric-guitar-core --example probe`
use electric_guitar_core::{profile::*, *};
use plucked_string_core::{event::PlayEvent, math::midi_to_hz, string_wg::*};
use ElectricGuitarParamId as P;

/// All strings, strummed as hard as possible twice: the highest peak must stay under the ceiling.
fn strum(model: Model, set: f32, pickup: f32) -> f32 {
    let mut e = Box::new(ElectricGuitarEngine::new(model));
    e.set_param(P::Strings, set);
    e.set_param(P::Pickup, pickup);
    let mut peak = 0.0f32;
    for hit in 0..2 {
        for (s, fret) in [0, 0, 1, 2, 2, 0].into_iter().enumerate().rev() {
            e.handle_event(PlayEvent::NoteOn { event_id: s as u64 + 1, pitch_semitones: STANDARD_TUNING[s] + fret as f32, velocity: 1.0,
                articulation: Articulation::Normal, string: Some(s as u8 + 1), fret: Some(fret),
                pick_direction: if hit == 0 { PickDirection::Down } else { PickDirection::Up }, harmonic_node: 0 });
            let n = if s == 0 { 20_000 } else { 240 };
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            e.process_block(&mut l, &mut r);
            peak = l.iter().fold(peak, |m, v| m.max(v.abs()));
        }
    }
    20.0 * peak.log10()
}

fn main() {
    for (model, set) in [(Model::TripleSingle, 0.0), (Model::TwinSingle, 0.0), (Model::Humbucker, 0.0), (Model::Hollow, 1.0)] {
        println!("STRUM {model:?}: neck {:.1} dB, bridge {:.1} dB", strum(model, set, 1.0), strum(model, set, 0.0));
    }
    let amp = |x: &[f32], f: f64| {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, v) in x.iter().enumerate() {
            let win = 1.0 - (std::f64::consts::TAU * n as f64 / x.len() as f64).cos();
            let w = std::f64::consts::TAU * f * n as f64 / 48_000.0;
            re += win * *v as f64 * w.cos();
            im += win * *v as f64 * w.sin();
        }
        20.0 * (2.0 * (re * re + im * im).sqrt() / x.len() as f64 + 1e-9).log10()
    };
    for (model, set) in [(Model::TripleSingle, 0.0), (Model::TwinSingle, 0.0), (Model::Humbucker, 0.0), (Model::Hollow, 1.0)] {
        for pickup in [1.0, 0.0] {
            for (string, fret, vel) in [(6u8, 0, 0.4f32), (6, 0, 0.9), (4, 5, 0.6), (1, 0, 0.6), (1, 12, 0.6)] {
                let mut e = Box::new(ElectricGuitarEngine::new(model));
                e.set_param(P::Strings, set);
                e.set_param(P::Pickup, pickup);
                let pitch = STANDARD_TUNING[string as usize - 1] + fret as f32;
                e.handle_event(PlayEvent::NoteOn { event_id: 1, pitch_semitones: pitch, velocity: vel, articulation: Articulation::Normal,
                    string: Some(string), fret: Some(fret), pick_direction: PickDirection::Down, harmonic_node: 0 });
                let (mut l, mut r) = (vec![0.0; 4 * 48_000], vec![0.0; 4 * 48_000]);
                e.process_block(&mut l, &mut r);
                let f = midi_to_hz(pitch) as f64;
                let peak = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                let partials: Vec<String> = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0, 20.0, 30.0].iter().filter(|n| *n * f < 9000.0)
                    .map(|n| {
                        // Stiffness moves partials: take the loudest near the place.
                        let best = (0..110).map(|i| amp(&l[4800..14_400], n * f * (1.0 + 1.6e-6 * n * n * i as f64))).fold(-200.0, f64::max);
                        format!("{best:.0}")
                    }).collect();
                // Power in octaves from 90 Hz, over the first 0.2 s.
                let bands: Vec<String> = (0..7).map(|b| {
                    let (lo, hi) = (90.0 * 2f64.powi(b), 180.0 * 2f64.powi(b));
                    let p: f64 = (0..).map(|i| lo + 5.0 * i as f64).take_while(|f| *f < hi).map(|f| 10f64.powf(amp(&l[..9600], f) / 10.0)).sum();
                    format!("{:.0}", 10.0 * p.log10())
                }).collect();
                let t60 = |n: f64| { let (a, b) = (amp(&l[9600..28_800], n * f), amp(&l[96_000..115_200], n * f)); 60.0 * 1.8 / (a - b) };
                println!("{model:?} pickup {pickup} s{string} f{fret} v{vel}: peak {:.1} dB | partials {} | octaves {} | T60 h1 {:.1} h2 {:.1} h5 {:.1} s",
                    20.0 * peak.log10(), partials.join(" "), bands.join(" "), t60(1.0), t60(2.0), t60(5.0));
            }
        }
    }
}
