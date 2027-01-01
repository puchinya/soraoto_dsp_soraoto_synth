//! Every slur up to an octave of a wind instrument, soft, in the middle and loud: how many notes are out of tune or not periodic, how many
//! sink, burst or click on the way (the limits are in `measure.rs`). Each instrument practises once, so many ways to slur are compared in one
//! run (`GRID="lead,long,glide,turn,quiet;..."` tries these, `SOME=90` takes that many slurs only): with the name of an instrument the way of the model, with `scan` too a search that prints the best.
use instrument_models::{measure::*, wind::*};
use pitch_check::{hz, judge};
use std::sync::atomic::{AtomicUsize, Ordering};
const R: f64 = 48000.0;
const SOFT_TO_LOUD: [f64; 3] = [0.3, 0.7, 0.95];
/// How a slur is played: see `Wind::slur`.
type How = [f32; 5];
#[derive(Default, Clone)]
struct Count { wrong: usize, dips: usize, bursts: usize, clicks: usize, worst: [f64; 3], which: Vec<String> }
fn db(x: f64) -> f64 { 20.0 * x.max(1e-12).log10() }
/// The level of each key when it is tongued, and whether it is right then: a note that is not is no fault of the slur.
fn tongued(learnt: &Wind, kind: Kind, low: i32, high: i32, v: f64) -> Vec<(f64, bool)> { (low..=high).map(|n| {
    let mut w = Wind::new(kind, R); w.table = learnt.table.clone(); w.note(n, v, false);
    let x: Vec<f32> = (0..28800).map(|_| w.next()).collect(); (db(rms(&x[14400..])), judge(&x[14400..], R, n as f64).fault.is_none()) }).collect() }
fn play(learnt: &Wind, kind: Kind, line: &[i32], how: How, low: i32, alone: &[Vec<(f64, bool)>; 3]) -> Count {
    let mut c = Count::default();
    // From a note that was slurred to, and from a tongued one.
    for from_tongued in [false, true] { for (v, alone) in SOFT_TO_LOUD.into_iter().zip(alone) {
        let mut w = Wind::new(kind, R); w.table = learnt.table.clone(); w.slur = how; let mut before: Vec<f32> = vec![];
        for (i, n) in line.iter().enumerate() {
            if i > 0 && from_tongued { w.off(); for _ in 0..4800 { w.next(); } w.note(line[i - 1], v, false); before = (0..28800).map(|_| w.next()).collect(); }
            w.note(*n, v, i > 0); let x: Vec<f32> = (0..28800).map(|_| w.next()).collect();
            if i > 0 {
                let m = line[i - 1]; let (a, b) = (alone[(m - low) as usize], alone[(*n - low) as usize]);
                let s = slurred(&before[14400..], &x, [a.0, b.0], hz(m.min(*n) as f64), R); let p = judge(&x[14400..], R, *n as f64);
                let wrong = b.1 && p.fault.is_some();
                c.wrong += wrong as usize; c.dips += (s.dip < DIP) as usize; c.bursts += (s.burst > BURST) as usize; c.clicks += (s.click > CLICK) as usize;
                c.worst = [c.worst[0].min(s.dip), c.worst[1].max(s.burst), c.worst[2].max(s.click)];
                if !wrong && (s.burst > BURST || s.dip < DIP) { c.which.push(format!("{m}-{n} at {v} {:+.0}dB", if s.dip < DIP { s.dip } else { s.burst })); }
                if s.click > CLICK { c.which.push(format!("{}{m}-{n} at {v} click x{:.0}", if from_tongued { "t" } else { "" }, s.click)); }
                if wrong { c.which.push(format!("{m}-{n} at {v} {:+.0}c/{:.2}", p.cents, p.periodic)); }
            }
            before = x;
        }
    } }
    c
}
fn main() { instrument_models::wind::remember();
    let scan = std::env::args().nth(1).as_deref() == Some("scan");
    let only = std::env::args().skip(1).find(|a| a != "scan");
    for (kind, low, high) in [(Kind::Trumpet, 54, 82), (Kind::Trombone, 40, 72), (Kind::Horn, 41, 77), (Kind::Tuba, 28, 58), (Kind::Clarinet, 50, 89), (Kind::Oboe, 58, 88), (Kind::Bassoon, 34, 72), (Kind::AltoSax, 49, 80), (Kind::TenorSax, 44, 75), (Kind::Flute, 60, 93), (Kind::Piccolo, 74, 103), (Kind::Recorder, 72, 96), (Kind::Shakuhachi, 62, 86), (Kind::PanFlute, 60, 91)] {
        if only.as_ref().is_some_and(|o| *o != format!("{kind:?}")) { continue; }
        let mut line = slur_line(low, high); if let Ok(n) = std::env::var("SOME") { let n: usize = n.parse().unwrap(); let at = line.len() / 3; line = line[at..at + n].to_vec(); } let mut w = Wind::new(kind, R); w.learn(&(low..=high).collect::<Vec<_>>());
        let alone = SOFT_TO_LOUD.map(|v| tongued(&w, kind, low, high, v));
        println!("{kind:?}: {} of {} notes are wrong when tongued", alone.iter().flatten().filter(|a| !a.1).count(), 3 * alone[0].len());
        let mut sets: Vec<How> = vec![w.slur];
        if let Ok(g) = std::env::var("GRID") { sets.clear(); let [_, _, glide, turn, quiet] = w.slur; for a in g.split(';') { let v: Vec<f32> = a.split(',').map(|x| x.parse().unwrap()).collect(); let g = |i: usize, d: f32| v.get(i).copied().unwrap_or(d); sets.push([v[0], v[1], g(2, glide), g(3, turn), g(4, quiet)]); } }
        if scan { let [lead, long, glide, turn, quiet] = w.slur; for k in [0.5, 2.0] { sets.extend([[lead * k, long, glide, turn, quiet], [lead, long * k, glide, turn, quiet], [lead, long, glide * k, turn, quiet], [lead, long, glide, turn * k, quiet], [lead, long, glide, turn, quiet * k]]); } }
        let next = AtomicUsize::new(0);
        let mut rows: Vec<_> = std::thread::scope(|s| (0..3).map(|_| s.spawn(|| { let mut o = vec![]; while let Some(t) = sets.get(next.fetch_add(1, Ordering::Relaxed)) { o.push((play(&w, kind, &line, *t, low, &alone), *t)); } o })).collect::<Vec<_>>().into_iter().flat_map(|j| j.join().unwrap()).collect());
        let faults = |c: &Count| 3 * c.wrong + c.dips + c.bursts + c.clicks;
        rows.sort_by_key(|r| faults(&r.0));
        for (c, t) in rows.iter().take(12) { println!("{kind:?}: {} wrong, {} dips, {} bursts, {} clicks in {} slurs, worst {:.0} dB, {:+.0} dB, x{:.0} <- {t:?} {}", c.wrong, c.dips, c.bursts, c.clicks, 6 * (line.len() - 1), c.worst[0], c.worst[1], c.worst[2], c.which[..c.which.len().min(8)].join(", ")); }
    }
}
