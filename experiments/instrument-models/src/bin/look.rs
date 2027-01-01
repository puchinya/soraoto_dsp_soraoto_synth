//! Level and pitch every 50 ms along a slurred line, to look at one fault: `look Trumpet 78-77-79 0.3` (instrument, MIDI notes, velocity).
use instrument_models::{measure::*, wind::*};
fn main() { instrument_models::wind::remember();
    let a: Vec<String> = std::env::args().collect(); let k = parse(&a[1]); let r = 48000.0;
    let n: Vec<i32> = a[2].split('-').map(|x| x.parse().unwrap()).collect(); let v: f64 = a[3].parse().unwrap();
    let mut w = Wind::new(k, r); w.learn(&n);
    for (i, m) in n.iter().enumerate() { w.note(*m, v, i > 0); println!("{m}: {} level {:.3}", w.info(), w.table[i].level);
        let mut s = String::new(); for _ in 0..12 { let x: Vec<f32> = (0..2400).map(|_| w.next()).collect(); let p = pitch(&x, r, 440.0 * 2f64.powf((*m as f64 - 69.0) / 12.0)); s += &format!("{:.3}/{:.0} ", rms(&x), p.0); } println!("   {s}"); }
}
