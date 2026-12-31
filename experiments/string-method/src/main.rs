//! Compares the prototypes with a finite-difference string at a rate 8 times as high.
use string_method::{modal::Modal, waveguide::{Waveguide, STAGES}, *};
use std::f64::consts::PI;

const FS: f64 = 48_000.0;

/// The reference: an explicit scheme in double precision, with a contact force that is implicit in its own grid point.
fn reference(s: &StringSpec, play: Play, fret_count: usize, seconds: f64, over: usize) -> Vec<f32> {
    let fs = FS * over as f64;
    let k = 1.0 / fs;
    let c = s.c() / (1.0 + s.b).sqrt();
    let kappa2 = s.b * c * c * s.length * s.length / (PI * PI);
    let s1 = s.s1 * c * c / (4.0 * PI * PI);
    let a = c * c * k * k + 4.0 * s1 * k;
    let h = ((a + (a * a + 16.0 * kappa2 * k * k).sqrt()) / 2.0).sqrt() * 1.001;
    let n = (s.length / h).floor() as usize;
    let h = s.length / n as f64;
    let (mut u, mut u1, mut u2) = (vec![0.0f64; n + 1], vec![0.0; n + 1], vec![0.0; n + 1]);
    let fr: Vec<(usize, f64)> = frets(fret_count)[..fret_count].iter().map(|(x, c)| ((x * n as f64).round() as usize, *c)).collect();
    let (l2, m2, d2) = (c * c * k * k / (h * h), kappa2 * k * k / h.powi(4), 2.0 * s1 * k / (h * h));
    let den = 1.0 / (1.0 + s.s0 * k);
    let m = k * k / (s.mass_per_m * h) * den;
    let p = (PLUCK_AT * n as f64).round() as usize;
    let tension = s.mass_per_m * c * c;
    let mut out = Vec::new();
    for t in 0..(seconds * fs) as usize {
        for i in 1..n {
            let at = |v: &Vec<f64>, j: isize| if j < 0 { -v[(-j) as usize] } else if j as usize > n { -v[2 * n - j as usize] } else { v[j as usize] };
            let j = i as isize;
            let d4 = if i > 1 && i < n - 1 { u1[i - 2] - 4.0 * u1[i - 1] + 6.0 * u1[i] - 4.0 * u1[i + 1] + u1[i + 2] }
                else { at(&u1, j - 2) - 4.0 * at(&u1, j - 1) + 6.0 * u1[i] - 4.0 * at(&u1, j + 1) + at(&u1, j + 2) };
            let lap = u1[i - 1] - 2.0 * u1[i] + u1[i + 1];
            let lap2 = u2[i - 1] - 2.0 * u2[i] + u2[i + 1];
            u[i] = den * (2.0 * u1[i] - (1.0 - s.s0 * k) * u2[i] + l2 * lap - m2 * d4 + d2 * (lap - lap2));
        }
        u[p] += m * force(play, t as f64 * k);
        for &(i, clear) in &fr {
            // F = K * mean depth of the new and the old position, only while the string is below the fret
            let d_new = -(u[i] + clear);
            let d_old = -(u2[i] + clear);
            let q = 0.5 * m * FRET_STIFFNESS;
            let push = (q * (d_new + d_old) / (1.0 + q)).max(0.0);
            u[i] += push;
        }
        if t % over == 0 { out.push((tension * (u1[1] - u1[0]) / h) as f32); }
        std::mem::swap(&mut u1, &mut u2); // u2 <- now
        std::mem::swap(&mut u1, &mut u); // u1 <- next
    }
    out
}

fn drive(play: Play, len: usize) -> Vec<f32> { (0..len).map(|n| force(play, n as f64 / FS) as f32).collect() }
fn wave(s: &StringSpec, play: Play, fr: usize, sec: f64) -> Vec<f32> {
    let f = drive(play, (sec * FS) as usize / 128 * 128); let mut o = vec![0.0; f.len()];
    Waveguide::new(s, FS, fr).process(&f, &mut o); o
}
fn modal(s: &StringSpec, play: Play, fr: usize, sec: f64) -> Vec<f32> {
    let f = drive(play, (sec * FS) as usize / 128 * 128); let mut o = vec![0.0; f.len()];
    Modal::new(s, FS, fr, 8000.0).process(&f, &mut o); o
}

fn made(s: &StringSpec, play: Play, fr: usize, sec: f64) -> Vec<f32> {
    let f = drive(play, (sec * FS) as usize / 128 * 128); let mut o = vec![0.0; f.len()];
    play_product(&mut product(s, fr), s, &f, &mut o); o
}

/// Power per band (third octaves from 40 Hz to 8 kHz) of a window.
fn bands(x: &[f32]) -> Vec<f64> {
    let n = x.len().next_power_of_two();
    let mut re: Vec<f64> = (0..n).map(|i| if i < x.len() { x[i] as f64 * (0.5 - 0.5 * (2.0 * PI * i as f64 / x.len() as f64).cos()) } else { 0.0 }).collect();
    let mut im = vec![0.0; n];
    let bits = n.trailing_zeros();
    for i in 0..n { let j = i.reverse_bits() >> (usize::BITS - bits); if j > i { re.swap(i, j); } }
    let mut len = 2;
    while len <= n {
        for start in (0..n).step_by(len) { for i in 0..len / 2 {
            let (sn, cs) = (-2.0 * PI * i as f64 / len as f64).sin_cos();
            let (a, b) = (start + i, start + i + len / 2);
            let (r, m) = (re[b] * cs - im[b] * sn, re[b] * sn + im[b] * cs);
            re[b] = re[a] - r; im[b] = im[a] - m; re[a] += r; im[a] += m;
        } }
        len *= 2;
    }
    (0..24).map(|b| {
        let (lo, hi) = (35.6 * 2f64.powf(b as f64 / 3.0), 35.6 * 2f64.powf((b + 1) as f64 / 3.0));
        (0..n / 2).filter(|i| { let f = *i as f64 * FS / n as f64; f >= lo && f < hi }).map(|i| re[i] * re[i] + im[i] * im[i]).sum::<f64>()
    }).collect()
}
/// RMS difference in dB of the bands that are within 60 dB of the loudest, for three parts of the note, and the bias above 1 kHz.
fn distance(x: &[f32], r: &[f32]) -> String {
    let mut s = String::new();
    for (a, b) in [(0.0, 0.1), (0.1, 0.4), (0.4, 1.4)] {
        let w = (a * FS) as usize..(b * FS) as usize;
        let (x, r) = (bands(&x[w.clone()]), bands(&r[w]));
        let top = r.iter().cloned().fold(0.0, f64::max);
        let d: Vec<(usize, f64)> = (0..24).filter(|i| r[*i] > top * 1e-6).map(|i| (i, 10.0 * (x[i].max(1e-30) / r[i]).log10())).collect();
        let rms = (d.iter().map(|d| d.1 * d.1).sum::<f64>() / d.len() as f64).sqrt();
        let hi: Vec<f64> = d.iter().filter(|d| d.0 >= 15).map(|d| d.1).collect();
        s += &format!("{rms:5.1} ({:+5.1}) ", hi.iter().sum::<f64>() / hi.len().max(1) as f64);
    }
    s
}

fn main() {
    let strings = [("bass E", StringSpec::BASS_E), ("bass G", StringSpec::BASS_G), ("guitar E", StringSpec::GUITAR_E)];
    println!("== partials of A: error in cents, and T60 against the wanted one");
    for (name, s) in &strings {
        let w = Waveguide::new(s, FS, 0);
        let lag = |f: f64| { let w0 = 2.0 * PI * f / FS; let (a, l) = (w.ap as f64, w.lp as f64);
            w0 * w.delay + STAGES as f64 * (w0 - 2.0 * (a * w0.sin()).atan2(1.0 + a * w0.cos())) + (l * w0.sin()).atan2(1.0 - l * w0.cos()) };
        print!("{name:9} ap {:.3} lp {:.3} delay {:.1}:", w.ap, w.lp, w.delay);
        for m in [1usize, 2, 5, 10, 20, 40, 60] {
            let f = s.partial(m); if f > 6000.0 { break; }
            let (mut lo, mut hi) = (f * 0.7, f * 1.4);
            for _ in 0..60 { let c = 0.5 * (lo + hi); if lag(c) < 2.0 * PI * m as f64 { lo = c } else { hi = c } }
            let w0 = 2.0 * PI * f / FS; let l = w.lp as f64;
            let g = w.g as f64 * (1.0 - l) / (1.0 - 2.0 * l * w0.cos() + l * l).sqrt();
            print!("  {m}:{:+.1}c {:.2}x", 1200.0 * (lo / f).log2(), s.sigma(f) / (-g.ln() * s.f0));
        }
        println!();
    }
    println!("== A, energy without losses under hard contact (20 frets)");
    for (name, s) in &strings {
        let mut w = Waveguide::new(s, FS, 20).lossless();
        let len = (0.02 * FS) as usize / 128 * 128;
        let f: Vec<f32> = drive(Play::Hard, len).iter().map(|v| v * 10.0).collect();
        let mut o = vec![0.0; 4096];
        w.process(&f, &mut o[..len]);
        let e0 = w.energy(); let (mut top, mut last) = (e0, e0); let zero = vec![0.0f32; 4096];
        for _ in 0..(120.0 * FS / 4096.0) as usize { w.process(&zero, &mut o); last = w.energy(); top = top.max(last); }
        println!("{name:9} start {e0:.4} J, highest {:+.4}%, after 120 s {:+.3}%, contacts {}", 100.0 * (top / e0 - 1.0), 100.0 * (last / e0 - 1.0), w.contacts);
    }
    println!("== bounded: slaps every 0.1 s at 20 times the force; highest force at the bridge in N in each tenth of the time");
    let mut f = drive(Play::Slap, 4800); for v in &mut f { *v *= 20.0; }
    std::thread::scope(|t| for (name, s) in &strings {
        let f = &f;
        t.spawn(move || {
        let mut o = vec![0.0f32; 4800];
        let (mut a, mut b) = (Waveguide::new(s, FS, 20), Modal::new(s, FS, 20, 8000.0));
        let (mut pa, mut pb) = ([0.0f32; 10], [0.0f32; 10]);
        for i in 0..3000 {
            a.process(f, &mut o); for v in &o { pa[i / 300] = if v.is_finite() { pa[i / 300].max(v.abs()) } else { f32::INFINITY }; }
            if i < 100 { b.process(f, &mut o); for v in &o { pb[i / 10] = if v.is_finite() { pb[i / 10].max(v.abs()) } else { f32::INFINITY }; } }
        }
        println!("{name:9} A (300 s) {pa:.0?}\n          B (10 s) {pb:.0?}");
        });
    });
    println!("== difference from the reference in dB: rms over third octaves (mean above 1.1 kHz) for 0-0.1, 0.1-0.4, 0.4-1.4 s");
    let jobs: Vec<_> = strings.iter().flat_map(|(n, s)| [("soft", Play::Soft), ("hard", Play::Hard), ("slap", Play::Slap)].map(|p| (*n, *s, p))).collect();
    let rows: Vec<String> = std::thread::scope(|t| {
        let h: Vec<_> = jobs.iter().map(|(n, s, (pn, p))| t.spawn(move || {
            let r = reference(s, *p, 20, 1.5, 8);
            let coarse = reference(s, *p, 20, 1.5, 4);
            let (a, b, c) = (wave(s, *p, 20, 1.5), modal(s, *p, 20, 1.5), made(s, *p, 20, 1.5));
            for (m, x) in [("ref", &r), ("a", &a), ("b", &b), ("product", &c)] { save(&format!("{}_{pn}_{m}.wav", n.replace(' ', "_")), x, &r); }
            format!("{n:9} {pn}  A {}  B {}  product {}  reference at half the rate {}", distance(&a, &r), distance(&b, &r), distance(&c, &r), distance(&coarse, &r))
        })).collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for r in rows { println!("{r}"); }
}

/// 16-bit mono, scaled by the peak of the reference, only when a folder is given.
fn save(name: &str, x: &[f32], r: &[f32]) {
    let Some(dir) = std::env::args().nth(1) else { return };
    let peak = r.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    let mut d = Vec::new();
    let n = x.len() as u32 * 2;
    d.extend(b"RIFF"); d.extend((36 + n).to_le_bytes()); d.extend(b"WAVEfmt "); d.extend(16u32.to_le_bytes());
    d.extend(1u16.to_le_bytes()); d.extend(1u16.to_le_bytes()); d.extend(48000u32.to_le_bytes()); d.extend(96000u32.to_le_bytes());
    d.extend(2u16.to_le_bytes()); d.extend(16u16.to_le_bytes()); d.extend(b"data"); d.extend(n.to_le_bytes());
    for v in x { d.extend(((v / peak * 0.7).clamp(-1.0, 1.0) * 32767.0).round().to_le_bytes_i16()); }
    std::fs::write(std::path::Path::new(&dir).join(name), d).unwrap();
}
trait I16 { fn to_le_bytes_i16(self) -> [u8; 2]; }
impl I16 for f32 { fn to_le_bytes_i16(self) -> [u8; 2] { (self as i16).to_le_bytes() } }
