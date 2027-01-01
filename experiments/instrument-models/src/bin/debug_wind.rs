//! `debug_wind Kind from to`: two notes after each other on fresh players, the second one in detail.
use instrument_models::{measure::*, wind::*};
fn main() { let a: Vec<String> = std::env::args().collect(); let k = parse(&a[1]); let ns: Vec<i32> = a[2..].iter().map(|x| x.parse().unwrap()).collect(); let mut w = Wind::new(k, 48000.0); w.learn(&ns);
    for n in ns { for v in [0.6, 0.65, 0.75, 0.95] { let mut p = Wind::new(k, 48000.0); p.table = w.table.clone(); p.note(n, v, false); print!("{n} v{v} {} rms per 0.1 s:", p.info()); let x: Vec<f32> = (0..96000).map(|_| p.next()).collect(); for c in x.chunks(9600) { print!(" {:.2}/{:.1}", rms(c), c.iter().fold(0.0f32, |m, x| m.max(x.abs()))); } println!(); } } }
