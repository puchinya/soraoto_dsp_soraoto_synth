//! Plays every slur of the five reeds up to an octave at 48 kHz and three strengths, each with so many different breaths (4 without an argument), and
//! lists those that miss their note at times: `cargo run --release --example reed_slurs 4`. About two minutes.
use instrument_models::wind::{Kind, Wind}; use std::sync::{Mutex, atomic::{AtomicUsize, Ordering}};
fn main() { let r = 48_000.0; let n: u64 = std::env::args().nth(1).map_or(4, |n| n.parse().expect("how often to play each slur")); use Kind::*; let mut jobs = vec![];
  for (k, lo, hi) in [(Clarinet, 50, 89), (AltoSax, 49, 80), (TenorSax, 44, 75), (Oboe, 58, 88), (Bassoon, 34, 72)] { for to in lo..=hi { for off in -12..=12 { let from = to + off; if off != 0 && from >= lo && from <= hi { jobs.push((k, from, to)); } } } }
  let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![])); let tries = AtomicUsize::new(0);
  std::thread::scope(|s| for _ in 0..8 { s.spawn(|| while let Some(&(k, from, to)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) { for v in [0.3, 0.7, 0.95] { let mut bad = vec![]; for seed in 0..n { tries.fetch_add(1, Ordering::Relaxed);
      let mut p = Wind::new(k, r); p.learn(&[from, to]); p.plain = true; p.rng = plucked_string_core::math::Rng::new(0x1234_5678_9abc * (seed + 1)); p.note(from, v, false); for _ in 0..14_400 + 611 * seed { p.next(); } p.note(to, v, true); let x: Vec<f32> = (0..24_000).map(|_| p.next()).collect();
      let j = pitch_check::judge(&x[9_600..], r, to as f64); if j.fault.is_some() && (j.periodic < 0.95 || j.cents.abs() > 30.0 || j.share < 0.8) { bad.push((seed, j.cents.round())); } }
      if !bad.is_empty() { out.lock().unwrap().push(format!("{k:?} {from}-{to} at {v}: {} of {n} {:?}", bad.len(), &bad[..bad.len().min(3)])); } } }); });
  let mut o = out.into_inner().unwrap(); o.sort(); println!("{} tries, {} slurs fail at times", tries.into_inner(), o.len()); for l in o { println!("{l}"); } }
