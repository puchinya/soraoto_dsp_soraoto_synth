//! Tremolo of one player against a long note: how much of the time a period is like the one before it, how loud it is and how much of it
//! is the fundamental. Without an argument the bowing of the model, with `scan` a search.
use instrument_models::{measure::*, violin::*};
const R: f64 = 48000.0;
const NOTES: [f64; 5] = [48.0, 55.0, 62.0, 67.0, 74.0];
fn play(n: f64, vel: f64, who: usize, shake: Option<[f64; 5]>, stroke: Stroke) -> Vec<f32> {
    let mut v = Violin::new(R, true); if let Some(s) = shake { v.shake = s; } v.only = Some(who); v.play(1, n, vel, stroke);
    (0..62400).map(|_| v.next()[0]).skip(14400).collect()
}
fn hz(n: f64) -> f64 { 440.0 * ((n - 69.0) / 12.0).exp2() }
/// Level of the fundamental in windows of four periods.
fn first(x: &[f32], f: f64) -> f64 {
    let w = (4.0 * R / f) as usize;
    (x.chunks_exact(w).map(|w| { let (mut c, mut s) = (0.0, 0.0); for (i, x) in w.iter().enumerate() { let a = std::f64::consts::TAU * f * i as f64 / R; c += *x as f64 * a.cos(); s += *x as f64 * a.sin(); } 2.0 * (c * c + s * s) / (w.len() as f64).powi(2) }).sum::<f64>() / (x.len() / w) as f64).sqrt()
}
fn judge(shake: Option<[f64; 5]>, long: &[(f64, f64)]) -> (f64, String) {
    let (mut out, mut score, mut k) = (String::new(), 0.0, 0);
    for n in NOTES { let (mut part, mut level, mut low) = (vec![], 0.0, 0.0); for (vel, who) in [(0.45, 0), (0.95, 2)] {
        let x = play(n, vel, who, shake, Stroke::Tremolo); let p = (R / hz(n)) as usize; let all = rms(&x);
        for w in x.chunks_exact(4 * p) { if rms(w) < 0.25 * all { continue; }
            let like = (p - p / 30 - 1..=p + p / 30 + 1).map(|d| { let (a, b) = (&w[..2 * p], &w[d..d + 2 * p]); let dot: f64 = a.iter().zip(b).map(|(x, y)| (x * y) as f64).sum(); dot / (rms(a) * rms(b) * 2.0 * p as f64) }).fold(-1.0, f64::max); part.push(like); }
        level += 10.0 * (all / long[k].0).log10(); low += 10.0 * (first(&x, hz(n)) / long[k].1).log10(); k += 1;
    } let good = part.iter().filter(|x| **x > 0.9).count() as f64 / part.len() as f64; out += &format!(" {n}:{good:.2}/{level:+.0}/{low:+.0}"); score += (good + 0.03 * low.clamp(-20.0, -2.0)) / NOTES.len() as f64; }
    (score, out)
}
fn main() {
    let long: Vec<(f64, f64)> = NOTES.iter().flat_map(|n| [(0.45, 0), (0.95, 2)].map(|(vel, who)| { let x = play(*n, vel, who, None, Stroke::Detache); (rms(&x), first(&x, hz(*n))) })).collect();
    println!("note: share of clean periods / level in dB / level of the fundamental in dB, both against a long note");
    if std::env::args().nth(1).as_deref() != Some("scan") { let (s, o) = judge(None, &long); println!("{s:.3} {o}"); return; }
    let mut jobs = vec![]; for sharp in [4.0, 8.0, 16.0] { for keep in [0.5, 0.9] { for force in [0.3, 0.45, 0.6, 0.8] { for speed in [1.7, 2.3, 3.0] { for place in [1.3, 2.1] { jobs.push([sharp, keep, force, speed, place]); } } } } }
    let (jobs, long, next) = (&jobs, &long, &std::sync::atomic::AtomicUsize::new(0));
    let mut rows: Vec<_> = std::thread::scope(|s| { let h: Vec<_> = (0..5).map(|_| s.spawn(move || { let mut v = vec![]; while let Some(j) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { let (s, o) = judge(Some(*j), long); v.push((s, format!("{s:.3} {o} <- {j:?}"))); } v })).collect(); h.into_iter().flat_map(|h| h.join().unwrap()).collect() });
    rows.sort_by(|a, b| b.0.total_cmp(&a.0)); for r in rows.iter().take(22) { println!("{}", r.1); }
}
