use instrument_models::{measure::*, violin::*};
fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    for (kind, notes) in [(Kind::Violin, vec![55., 60., 67., 74., 81., 88., 95., 100.]), (Kind::Viola, vec![48., 60., 72.]), (Kind::Cello, vec![36., 48., 60., 69.]), (Kind::Bass, vec![28., 40., 50.])] {
        if !format!("{kind:?}").starts_with(&only) { continue; }
        for n in notes { for vel in [0.2, 0.35, 0.6, 0.75, 1.0] {
            #[allow(unused_mut)] let mut v = Violin::of(kind, 48000.0, false); if let Some(x) = std::env::args().nth(2) { v.grip = x.parse().unwrap(); }
            v.note(1, n, vel);
            let mut slips = 0; let mut last = false; let mut x = vec![];
            for i in 0..60000 { x.push(v.next()[0]); if i > 24000 { let s = v.slipping(); if s && !last { slips += 1; } last = s; } }
            if vel == 0.2 { print!("\n{kind:?} {n:3} "); } print!("{:.2}/T {}", slips as f64 / 0.75 / (440.0 * ((n - 69.0) / 12.0f64).exp2()), cell(n, &x, 48000.0));
        } }
    }
}
