//! Slurs of the brass over their whole range, in a quick line: how many notes are out of tune or not periodic, how many sink by more than
//! 10 dB on the way, and the deepest dip. Each instrument practises once, so many ways to slur are compared in one run: without an argument
//! the one of the model, with `scan` a search that prints the best for each instrument.
use instrument_models::{measure::rms, wind::*};
use pitch_check::judge;
use std::sync::atomic::{AtomicUsize, Ordering};
const R: f64 = 48000.0;
/// Notes at 0.24 s each, up and down between the two keys.
fn line(low: i32, high: i32) -> Vec<i32> { let mut v = vec![low]; for step in [2, 5, -3, 2, -1].into_iter().cycle() { let k = v[v.len() - 1] + step; if k > high { break; } v.push(k); } v }
/// Wrong notes, gaps, the deepest dip.
fn play(learnt: &Wind, kind: Kind, notes: &[i32], slur: [f32; 4]) -> (usize, usize, f64) {
    let mut w = Wind::new(kind, R); w.table = learnt.table.clone(); w.slur = slur;
    let (mut wrong, mut gaps, mut deepest, mut was) = (0, 0, 0.0f64, 0.0);
    for (i, n) in notes.iter().enumerate() {
        w.note(*n, 0.7, i > 0); let x: Vec<f32> = (0..11520).map(|_| w.next()).collect(); let end = rms(&x[7200..]);
        if i > 0 {
            if judge(&x[3456..], R, *n as f64).fault.is_some() { wrong += 1; }
            let w = (2.0 * R / pitch_check::hz(notes[i - 1].min(*n) as f64)).max(480.0) as usize;
            let dip = 20.0 * ((0..7200).step_by(w / 2).map(|a| rms(&x[a..a + w])).fold(f64::MAX, f64::min) / end.min(was)).log10();
            if dip < -10.0 { gaps += 1; } deepest = deepest.min(dip);
        }
        was = end;
    }
    (wrong, gaps, deepest)
}
fn main() {
    let scan = std::env::args().nth(1).as_deref() == Some("scan");
    for (kind, low, high) in [(Kind::Trumpet, 54, 82), (Kind::Trombone, 40, 72), (Kind::Horn, 41, 77), (Kind::Tuba, 28, 58)] {
        let notes = line(low, high); let mut w = Wind::new(kind, R); let mut keys = notes.clone(); keys.sort(); keys.dedup(); w.learn(&keys);
        let mut sets = vec![w.slur];
        if scan { for long in [2.5, 4.0, 6.0, 9.0] { for lips in [0.0, 0.3, 0.6, 1.0] { for breath in [0.008, 0.02, f32::INFINITY] { for die in [0.002, 0.004, 0.008, 0.015] { sets.push([long, lips, breath, die]); } } } } }
        let next = AtomicUsize::new(0);
        let mut rows: Vec<_> = std::thread::scope(|s| (0..6).map(|_| s.spawn(|| { let mut o = vec![]; while let Some(t) = sets.get(next.fetch_add(1, Ordering::Relaxed)) { o.push((play(&w, kind, &notes, *t), *t)); } o })).collect::<Vec<_>>().into_iter().flat_map(|h| h.join().unwrap()).collect());
        rows.sort_by(|a, b| (a.0.0 + a.0.1).cmp(&(b.0.0 + b.0.1)).then(b.0.2.total_cmp(&a.0.2)));
        for ((wrong, gaps, deepest), t) in rows.iter().take(5) { println!("{kind:?}: {wrong} wrong and {gaps} gaps in {} slurs, deepest {deepest:.0} dB <- {t:?}", notes.len() - 1); }
    }
}
