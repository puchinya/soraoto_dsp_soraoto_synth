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
/// One line in which every slur up to an octave between two keys comes exactly once, up and down.
pub fn slur_line(low: i32, high: i32) -> Vec<i32> {
    // As many slurs lead to a key as away from it, so the walk always closes, and what is left over is put in where it passes.
    let mut left: Vec<Vec<i32>> = (low..=high).map(|a| (low..=high).filter(|b| a != *b && (a - b).abs() <= 12).collect()).collect();
    let (mut way, mut line) = (vec![low], vec![]);
    while let Some(k) = way.last() { match left[(k - low) as usize].pop() { Some(to) => way.push(to), None => line.push(way.pop().unwrap()) } }
    line.reverse(); line
}
/// What a slur does, in dB against the same two notes played alone.
pub struct Slurred { /** The lowest level within 150 ms, against the softer. */ pub dip: f64, /** The highest, against the louder. */ pub burst: f64, /** The level after 0.3 s, against the second. */ pub end: f64,
    /** The sharpest step within 250 ms, in times the sharpest of the steady sound. */ pub click: f64 }
/// The sharpest step: the greatest third difference.
pub fn step(x: &[f32]) -> f64 { x.windows(4).fold(0.0f32, |m, x| m.max((x[3] - 3.0 * x[2] + 3.0 * x[1] - x[0]).abs())) as f64 }
/// `before`: the end of the first note, `x`: the second from the slur on, `alone`: levels of the two, `lower`: pitch of the lower one in Hz.
pub fn slurred(before: &[f32], x: &[f32], alone: [f64; 2], lower: f64, rate: f64) -> Slurred {
    let at = |t: f64| (t * rate) as usize; let db = |x: f64| 20.0 * x.max(1e-12).log10();
    // Two periods at least, or the wave itself would count as a dip.
    let w = at(0.01f64.max(2.0 / lower));
    let (least, most) = (0..at(0.15)).step_by(w / 2).map(|t| rms(&x[t..t + w])).fold((f64::MAX, 0.0f64), |m, l| (m.0.min(l), m.1.max(l)));
    let steady = step(before).max(step(&x[at(0.3)..]));
    let first: Vec<f32> = before[before.len() - 3..].iter().chain(&x[..at(0.25)]).copied().collect(); let sharp = step(&first);
    // What lies 40 dB under the sound is not heard as a click.
    Slurred { dip: db(least) - alone[0].min(alone[1]), burst: db(most) - alone[0].max(alone[1]), end: db(rms(&x[at(0.3)..])) - alone[1], click: if db(sharp) > alone[0].max(alone[1]) - 40.0 { sharp / steady.max(1e-9) } else { 0.0 } }
}
/// Limits of a slur: a deeper dip is heard as a gap, a higher burst as an accent, a sharper step as a click.
pub const DIP: f64 = -10.0;
pub const BURST: f64 = 6.0;
pub const CLICK: f64 = 5.0;
/// The part of a note of `hz` from the sixth partial up, in dB.
pub fn high_part(x: &[f32], hz: f64, rate: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    let size = |f: f64| { let (mut a, mut b) = (0.0, 0.0); for (i, s) in x.iter().enumerate() { let h = 0.5 - 0.5 * (tau * i as f64 / x.len() as f64).cos(); let p = tau * f * i as f64 / rate; a += h * *s as f64 * p.cos(); b += h * *s as f64 * p.sin(); } a * a + b * b };
    let p: Vec<f64> = (1..=24).map(|n| n as f64 * hz).take_while(|f| *f < 20000.0).map(size).collect();
    10.0 * (p[5..].iter().sum::<f64>() / p.iter().sum::<f64>()).log10()
}
