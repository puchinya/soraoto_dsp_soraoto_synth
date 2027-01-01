//! What a newton at the bridge becomes at the listener, by third octaves, for each size of body.
use instrument_models::violin::*;
fn main() {
    print!("{:8}", "Hz"); let fs: Vec<f64> = (0..20).map(|i| 125.0 * (i as f64 / 3.0).exp2()).collect(); for f in &fs { print!("{f:6.0}"); } println!();
    for section in [false, true] { let rate = if section { 48000.0 } else { 96000.0 }; println!("{}", if section { "Section" } else { "One player" }); for kind in [Kind::Violin, Kind::Viola, Kind::Cello, Kind::Bass] { print!("{:8}", format!("{kind:?}")); for f in &fs {
        // The mean over the third octave.
        let mut e = 0.0; for k in 0..12 { let f = f * ((k as f64 / 12.0 - 0.5) / 3.0).exp2(); let mut v = Violin::of(kind, 48000.0, section); let mut s = 0.0; for i in 0..19200 { let y = v.tap((std::f64::consts::TAU * f * i as f64 / rate).sin() as f32); if i >= 9600 { s += (y[0] * y[0] + y[1] * y[1]) as f64; } } e += s / 9600.0; }
        print!("{:6.0}", 10.0 * (e / 12.0).log10()); } println!(); } }
}
