//! Every player of a section alone: does each of them play a clean note?
use instrument_models::{measure::*, violin::*};
fn main() {
    for n in [36.0, 48.0, 55.0, 59.0, 62.0, 64.0, 67.0, 71.0, 76.0, 84.0] { print!("\n{n:3}"); for vel in [0.45, 0.75, 0.95] { for who in 0..4 {
        let mut v = Violin::new(48000.0, true); v.only = Some(who);
        v.note(1, n, vel); let x: Vec<f32> = (0..72000).map(|_| v.next()[0]).collect();
        let f = 440.0 * ((n - 69.0) / 12.0f64).exp2(); let (p, sure) = pitch(&x[36000..], 48000.0, f); print!(" {:+4.0}c {sure:.2}{}", cents(p, f), if sure > 0.9 { " " } else { "!" });
    } print!(" |"); } }
    println!();
}
