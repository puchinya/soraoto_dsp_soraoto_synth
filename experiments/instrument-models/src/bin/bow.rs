//! Level every 10 ms through a bowed slur, with the bow: `bow Violin 95-93 0.3`.
use instrument_models::{measure::*, violin::*};
fn main() {
    let a: Vec<String> = std::env::args().collect(); let r = 48000.0;
    let k = match a[1].as_str() { "Viola" => Kind::Viola, "Cello" => Kind::Cello, "Bass" => Kind::Bass, _ => Kind::Violin };
    let n: Vec<i32> = a[2].split('-').map(|x| x.parse().unwrap()).collect(); let v: f64 = a[3].parse().unwrap();
    let alone = |m: i32| { let mut w = Violin::of(k, r, false); w.note(1, m as f64, v); let x: Vec<f32> = (0..48000).map(|_| w.next()[0]).collect(); 20.0 * rms(&x[28800..]).log10() };
    let top = alone(n[0]).max(alone(n[1]));
    println!("{}->{} at {v}: alone {:.1} {:.1} dB", n[0], n[1], alone(n[0]), alone(n[1]));
    let mut w = Violin::of(k, r, false); w.note(1, n[0] as f64, v); for _ in 0..38400 { w.next(); }
    w.play(1, n[1] as f64, v, Stroke::Legato);
    for i in 0..20 { let x: Vec<f32> = (0..480).map(|_| w.next()[0]).collect(); println!("{:3}ms {:+5.1}dB {}", i * 10, 20.0 * rms(&x).log10() - top, w.debug()); }
}
