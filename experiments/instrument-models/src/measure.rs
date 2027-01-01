//! What a listener would check first: is it there, is it in tune, how fast does it speak.
/// The one measurement of pitch for the models, the probes and the files.
pub use pitch_check::steady as pitch;
pub fn cents(a: f64, b: f64) -> f64 { 1200.0 * (a / b).log2() }
pub fn rms(x: &[f32]) -> f64 { (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() }
/// Centre of the spectrum in Hz, from the slope of the signal.
pub fn bright(x: &[f32], rate: f64) -> f64 { let d: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect(); rms(&d) / rms(x).max(1e-20) * rate / std::f64::consts::TAU }
/// Seconds until the level reaches half of what it becomes.
pub fn onset(x: &[f32], rate: f64) -> f64 { let w = (rate * 0.01) as usize; let end = rms(&x[x.len() / 2..]); x.chunks(w).position(|c| rms(c) > 0.5 * end).unwrap_or(999) as f64 * 0.01 }
pub fn row(name: &str, midi: f64, vel: f64, x: &[f32], rate: f64) {
    let f = 440.0 * ((midi - 69.0) / 12.0).exp2();
    let s = &x[(rate * 0.5) as usize..];
    let (p, c) = pitch(s, rate, f);
    println!("{name:>10} {midi:5.0} v{vel:.1}  {:+6.1}c  periodic {c:.3}  rms {:.4}  bright {:5.0}  onset {:.2}  peak {:.3}", cents(p, f), rms(s), bright(s, rate), onset(x, rate), x.iter().fold(0.0f32, |a, b| a.max(b.abs())));
}
/// One cell of a table: cents, how periodic, level, brightness.
pub fn cell(midi: f64, x: &[f32], rate: f64) -> String {
    let f = 440.0 * ((midi - 69.0) / 12.0).exp2();
    let s = &x[(rate * 0.45) as usize..];
    let (p, c) = pitch(s, rate, f);
    let r = rms(s);
    if r < 1e-3 { return "   silent                    ".into(); }
    format!("{:+5.0}c {} {:6.3} {:5.0}Hz {:3.0}ms |", cents(p, f), if c > 0.97 { "ok " } else { "BAD" }, r, bright(s, rate), onset(x, rate) * 1000.0)
}
