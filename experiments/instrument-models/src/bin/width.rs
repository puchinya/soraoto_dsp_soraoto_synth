//! How wide and how clean a sound is: `cargo run --release --bin width -- a.wav b.wav`. For each band the likeness of left and right (1: mono),
//! its level, and how far the sound between the partials of the first chord lies under the strongest partial.
fn fft(a: &mut [(f64, f64)]) {
    let n = a.len(); let bits = n.trailing_zeros();
    for i in 0..n { let j = i.reverse_bits() >> (usize::BITS - bits); if i < j { a.swap(i, j); } }
    let mut len = 2;
    while len <= n { let step = -std::f64::consts::TAU / len as f64; for s in (0..n).step_by(len) { for k in 0..len / 2 { let (c, d) = ((step * k as f64).cos(), (step * k as f64).sin()); let (x, y) = (a[s + k], a[s + k + len / 2]); let y = (y.0 * c - y.1 * d, y.0 * d + y.1 * c); a[s + k] = (x.0 + y.0, x.1 + y.1); a[s + k + len / 2] = (x.0 - y.0, x.1 - y.1); } } len *= 2; }
}
fn main() {
    for path in std::env::args().skip(1) {
        let d = std::fs::read(&path).unwrap();
        // Left in the real part, right in the imaginary one.
        let s: Vec<(f64, f64)> = d[44..].chunks_exact(4).map(|c| { let v = |i: usize| i16::from_le_bytes([c[i], c[i + 1]]) as f64 / 32768.0; (v(0), v(2)) }).collect();
        const N: usize = 16384; const BANDS: [(f64, f64); 4] = [(100.0, 400.0), (400.0, 1500.0), (1500.0, 5000.0), (5000.0, 16000.0)];
        let mut sum = [[0.0; 3]; 4]; let hz = 48000.0 / N as f64;
        for start in (0..s.len() - N).step_by(N / 2) {
            let mut a: Vec<_> = (0..N).map(|i| { let w = (std::f64::consts::PI * i as f64 / N as f64).sin(); (s[start + i].0 * w, s[start + i].1 * w) }).collect(); fft(&mut a);
            for (b, (lo, hi)) in BANDS.iter().enumerate() { for k in (lo / hz) as usize..(hi / hz) as usize { let (p, q) = (a[k], a[N - k]); let (l, r) = ((0.5 * (p.0 + q.0), 0.5 * (p.1 - q.1)), (0.5 * (p.1 + q.1), 0.5 * (q.0 - p.0))); sum[b][0] += l.0 * r.0 + l.1 * r.1; sum[b][1] += l.0 * l.0 + l.1 * l.1; sum[b][2] += r.0 * r.0 + r.1 * r.1; } }
        }
        let all: f64 = sum.iter().map(|s| s[1] + s[2]).sum(); let mut line = format!("{:32}", path.rsplit('/').next().unwrap());
        for s in sum { line += &format!(" {:+.2} {:+4.0}dB |", s[0] / (s[1] * s[2]).sqrt(), 10.0 * ((s[1] + s[2]) / all).log10()); }
        let mut a: Vec<_> = (0..32768).map(|i| { let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / 32768.0).cos(); (s[28800 + i].0 * w, 0.0) }).collect(); fft(&mut a);
        let level: Vec<f64> = a[..16384].iter().map(|x| 10.0 * (x.0 * x.0 + x.1 * x.1 + 1e-20).log10()).collect(); let top = level.iter().copied().fold(-999.0, f64::max);
        line += " floor"; for (lo, hi) in [(200, 1000), (1000, 3000), (3000, 8000)] { let mut v = level[lo * 32768 / 48000..hi * 32768 / 48000].to_vec(); v.sort_by(f64::total_cmp); line += &format!(" {:.0}", v[v.len() / 3] - top); }
        println!("{line}");
    }
}
