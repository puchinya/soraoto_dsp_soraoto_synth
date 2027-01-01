//! Slurs of the winds over their whole range, soft, in the middle and loud, in a quick line of small and wide steps: how many notes are out of tune or not periodic, how many sink by more than
//! 10 dB on the way, and the deepest dip. Each instrument practises once, so many ways to slur are compared in one run: without an argument
//! the one of the model, with `scan` a search that prints the best for each instrument.
use instrument_models::{measure::{rms, slur_line}, wind::*};
use pitch_check::judge;
use std::sync::atomic::{AtomicUsize, Ordering};
const R: f64 = 48000.0;
/// Wrong notes, gaps, the deepest dip. A note that is wrong even when it is tongued is not the slur's fault (`tongued`).
fn play(learnt: &Wind, kind: Kind, notes: &[i32], slur: Option<[f32; 3]>, velocity: f64, tongued: &[bool]) -> (usize, usize, f64) {
    let mut w = Wind::new(kind, R); w.table = learnt.table.clone(); w.slur = slur;
    let (mut wrong, mut gaps, mut deepest, mut was) = (0, 0, 0.0f64, 0.0);
    for (i, n) in notes.iter().enumerate() {
        w.note(*n, velocity, i > 0); let x: Vec<f32> = (0..17280).map(|_| w.next()).collect(); let end = rms(&x[10800..]);
        if i > 0 {
            if tongued[i] && judge(&x[7200..], R, *n as f64).fault.is_some() { wrong += 1; }
            let w = (2.0 * R / pitch_check::hz(notes[i - 1].min(*n) as f64)).max(480.0) as usize;
            let dip = 20.0 * ((0..7200).step_by(w / 2).map(|a| rms(&x[a..a + w])).fold(f64::MAX, f64::min) / end.max(was).max(1e-9)).log10();
            if dip < -10.0 { gaps += 1; } deepest = deepest.min(dip);
        }
        was = end;
    }
    (wrong, gaps, deepest)
}
const SOFT_TO_LOUD: [f64; 3] = [0.3, 0.7, 0.95];
/// Which notes are right when they are tongued, for each velocity.
fn tongued(learnt: &Wind, kind: Kind, notes: &[i32]) -> [Vec<bool>; 3] { SOFT_TO_LOUD.map(|v| notes.iter().map(|n| {
    let mut w = Wind::new(kind, R); w.table = learnt.table.clone(); w.note(*n, v, false);
    let x: Vec<f32> = (0..17280).map(|_| w.next()).collect(); judge(&x[7200..], R, *n as f64).fault.is_none() }).collect()) }
/// The same at three velocities.
fn all(learnt: &Wind, kind: Kind, notes: &[i32], slur: Option<[f32; 3]>, right: &[Vec<bool>; 3]) -> (usize, usize, f64) { SOFT_TO_LOUD.into_iter().zip(right).map(|(v, t)| play(learnt, kind, notes, slur, v, t)).fold((0, 0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1, a.2.min(b.2))) }
fn main() {
    let scan = std::env::args().nth(1).as_deref() == Some("scan");
    let only = std::env::args().skip(1).find(|a| a != "scan");
    for (kind, low, high) in [(Kind::Trumpet, 54, 82), (Kind::Trombone, 40, 72), (Kind::Horn, 41, 77), (Kind::Tuba, 28, 58), (Kind::Clarinet, 50, 89), (Kind::Oboe, 58, 88), (Kind::Bassoon, 34, 72), (Kind::AltoSax, 49, 80), (Kind::TenorSax, 44, 75), (Kind::Flute, 60, 93), (Kind::Piccolo, 74, 103), (Kind::Recorder, 72, 96), (Kind::Shakuhachi, 62, 86), (Kind::PanFlute, 60, 91)] {
        if only.as_ref().is_some_and(|o| *o != format!("{kind:?}")) { continue; }
        let notes = slur_line(low, high, 30); let mut w = Wind::new(kind, R); let mut keys = notes.clone(); keys.sort(); keys.dedup(); w.learn(&keys); let right = tongued(&w, kind, &notes);
        // Of two that are as good, the shorter overlap: a long one blurs quick lines.
        let length = |t: &Option<[f32; 3]>| t.map_or(0.0, |t| t[0] + t[1]);
        let mut sets = vec![w.slur];
        if scan { sets.push(None); for stay in [0.03, 0.06, 0.12, 0.18] { for fade in [0.03, 0.06] { for attack in [1.0, 1.5] { sets.push(Some([stay, fade, attack])); } } } }
        println!("{kind:?}: {} of {} notes are wrong when tongued", right.iter().flatten().filter(|r| !**r).count(), 3 * notes.len());
        for (v, t) in SOFT_TO_LOUD.iter().zip(&right) { let mut k: Vec<i32> = notes.iter().zip(t).filter(|n| !n.1).map(|n| *n.0).collect(); k.sort(); k.dedup(); if !k.is_empty() { println!("    at {v}: {k:?}"); } }
        let next = AtomicUsize::new(0);
        let mut rows: Vec<_> = std::thread::scope(|s| (0..6).map(|_| s.spawn(|| { let mut o = vec![]; while let Some(t) = sets.get(next.fetch_add(1, Ordering::Relaxed)) { o.push((all(&w, kind, &notes, *t, &right), *t)); } o })).collect::<Vec<_>>().into_iter().flat_map(|h| h.join().unwrap()).collect());
        rows.sort_by(|a, b| (3 * a.0.0 + a.0.1).cmp(&(3 * b.0.0 + b.0.1)).then(length(&a.1).total_cmp(&length(&b.1))));
        if let Some((n, _)) = rows.iter().find(|r| r.1.is_none()) { println!("{kind:?}: {} wrong and {} gaps, deepest {:.0} dB, by changing the tube", n.0, n.1, n.2); }
        for ((wrong, gaps, deepest), t) in rows.iter().take(6) { println!("{kind:?}: {wrong} wrong and {gaps} gaps in {} slurs, deepest {deepest:.0} dB <- {t:?}", 3 * (notes.len() - 1)); }
    }
}
