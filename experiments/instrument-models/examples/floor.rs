//! Sound between the partials of a tremolo, against the strongest partial, as the mean of twelve chords: one chord alone varies by 3 dB.
//! Three bands, and the share of left and right that is alike in the upper two. `cargo run --release --example floor -- [name]`
#[path = "audition.rs"] #[allow(dead_code)] mod audition;
use audition::{make, Note, Phrase};
use instrument_models::violin::Stroke;
const N: usize = 32768;
fn fft(a: &mut [(f64, f64)]) {
    let n = a.len(); let bits = n.trailing_zeros();
    for i in 0..n { let j = i.reverse_bits() >> (usize::BITS - bits); if i < j { a.swap(i, j); } }
    let mut len = 2;
    while len <= n { let step = -std::f64::consts::TAU / len as f64; for k in 0..len / 2 { let (s, c) = (step * k as f64).sin_cos(); for s0 in (0..n).step_by(len) { let (x, y) = (a[s0 + k], a[s0 + k + len / 2]); let y = (y.0 * c - y.1 * s, y.0 * s + y.1 * c); a[s0 + k] = (x.0 + y.0, x.1 + y.1); a[s0 + k + len / 2] = (x.0 - y.0, x.1 - y.1); } } len *= 2; }
}
fn main() {
    let name = std::env::args().nth(1).unwrap_or("tremolo_strings".into()); let stroke = if name == "tremolo_strings" { Stroke::Tremolo } else { Stroke::Detache };
    let chords = [[55, 62, 67, 71], [57, 60, 64, 72], [53, 60, 65, 69], [55, 59, 62, 67]];
    let p: Phrase = (0..12).flat_map(|i| chords[i % 4].map(|midi| Note { at: 1.5 * i as f64, long: 1.3, midi, vel: 0.7, stroke })).collect();
    let (p, mut player) = make(&name, Some(&p), 48000.0);
    let (mut floor, mut alike) = ([0.0; 3], [[0.0; 3]; 2]);
    for c in 0..12 {
        for k in 0..4 { player.on((4 * c + k) as u64, &p[4 * c + k]); }
        let x: Vec<[f32; 2]> = (0..62400).map(|_| player.next()).collect(); for k in 0..4 { player.off((4 * c + k) as u64); } for _ in 0..9600 { player.next(); }
        // Left in the real part, right in the imaginary one.
        let mut a: Vec<_> = x[24000..24000 + N].iter().enumerate().map(|(i, x)| { let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / N as f64).cos(); (x[0] as f64 * w, x[1] as f64 * w) }).collect(); fft(&mut a);
        let side = |k: usize| { let (p, q) = (a[k], a[N - k]); ((0.5 * (p.0 + q.0), 0.5 * (p.1 - q.1)), (0.5 * (p.1 + q.1), 0.5 * (q.0 - p.0))) };
        let level: Vec<f64> = (1..N / 2).map(|k| { let (l, _) = side(k); 10.0 * (l.0 * l.0 + l.1 * l.1 + 1e-20).log10() }).collect(); let top = level.iter().copied().fold(-999.0, f64::max);
        for (f, (lo, hi)) in floor.iter_mut().zip([(200, 1000), (1000, 3000), (3000, 8000)]) { let mut v = level[lo * N / 48000..hi * N / 48000].to_vec(); v.sort_by(f64::total_cmp); *f += (v[v.len() / 3] - top) / 12.0; }
        for (s, (lo, hi)) in alike.iter_mut().zip([(1500, 5000), (5000, 16000)]) { for k in lo * N / 48000..hi * N / 48000 { let (l, r) = side(k); s[0] += l.0 * r.0 + l.1 * r.1; s[1] += l.0 * l.0 + l.1 * l.1; s[2] += r.0 * r.0 + r.1 * r.1; } }
    }
    println!("{name}: between the partials {:.1} {:.1} {:.1} dB, left and right alike {:.2} {:.2}", floor[0], floor[1], floor[2], alike[0][0] / (alike[0][1] * alike[0][2]).sqrt(), alike[1][0] / (alike[1][1] * alike[1][2]).sqrt());
}
