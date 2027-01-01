//! Loudness and the partials of brass at three velocities, in dB against the first one: loud notes have to be the brighter ones.
use instrument_models::{measure::rms, wind::*};
fn main() { instrument_models::wind::remember(); let r = 48000.0; for (k, m) in [(Kind::Trumpet, 65), (Kind::Trumpet, 77), (Kind::Trombone, 53), (Kind::Horn, 57), (Kind::Tuba, 36)] { for v in [0.3, 0.7, 0.95] {
    let mut w = Wind::new(k, r); w.note(m, v, false); let x: Vec<f32> = (0..72000).map(|_| w.next()).collect(); let x = &x[24000..]; let f = 440.0 * 2f64.powf((m as f64 - 69.0) / 12.0);
    let amp = |f: f64| { let (mut a, mut b) = (0.0, 0.0); for (i, s) in x.iter().enumerate() { let h = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / x.len() as f64).cos(); let p = std::f64::consts::TAU * f * i as f64 / r; a += h * *s as f64 * p.cos(); b += h * *s as f64 * p.sin(); } (a * a + b * b).sqrt() };
    let one = amp(f); let h: Vec<f64> = (1..=24).map(|n| amp(f * n as f64)).collect(); let c = h.iter().enumerate().map(|(i, a)| (i + 1) as f64 * a * a).sum::<f64>() / h.iter().map(|a| a * a).sum::<f64>();
    println!("{k:?} {m} v{v}: rms {:.3} centre {:.1}: {}", rms(x), c, h.iter().take(14).map(|a| format!("{:.0}", 20.0 * (a / one).log10())).collect::<Vec<_>>().join(" ")); } } }
