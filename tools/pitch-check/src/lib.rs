//! At which pitch is a note heard, and is it the one that was asked for? The samples are judged with sums, products, quotients, roots
//! and the functions of `libm`, which give the same bits on every machine, and without chance, so a file gets the same answer every time.

/// How far from the note a sound may be, in cents.
pub const CENTS: f64 = 10.0;
/// How much alike one period and the next have to be: 1 is a perfect tone, 0 is noise.
pub const PERIODIC: f64 = 0.95;
/// Part of the note that has to be at the right pitch.
pub const SHARE: f64 = 0.8;
/// A sound that repeats sooner than the note has to this degree is heard higher: the partials that do not fit the shorter period
/// have less than a twentieth of the power.
const SOONER: f64 = 0.9;

pub fn hz(midi: f64) -> f64 { 440.0 * libm::exp2((midi - 69.0) / 12.0) }
pub fn cents(a: f64, b: f64) -> f64 { 1200.0 * libm::log2(a / b) }
pub fn rms(x: &[f32]) -> f64 { (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() }

/// How much `x` is like itself after each lag from `lo` to `hi`, from -1 to 1. Eight lags at a time, each summed in the same order as alone.
fn alike(x: &[f64], lo: usize, hi: usize) -> Vec<f64> {
    const LANES: usize = 8;
    let mut power = Vec::with_capacity(x.len()); let mut sum = 1e-30;
    for v in x { sum += v * v; power.push(sum); }
    let mut out = Vec::with_capacity(hi - lo + LANES);
    for lag in (lo..=hi).step_by(LANES) {
        let (mut ab, mut bb) = ([0.0; LANES], [1e-30; LANES]);
        let common = (x.len() + 1).saturating_sub(lag + LANES);
        for (a, b) in x[..common].iter().zip(x[lag.min(x.len())..].windows(LANES)) {
            let b: &[f64; LANES] = b.try_into().unwrap();
            for l in 0..LANES { ab[l] += a * b[l]; bb[l] += b[l] * b[l]; }
        }
        for l in 0..LANES.min(hi + 1 - lag) {
            let lag = lag + l;
            for i in common..x.len() - lag { ab[l] += x[i] * x[i + lag]; bb[l] += x[i + lag] * x[i + lag]; }
            out.push(ab[l] / f64::sqrt(power[x.len() - lag - 1] * bb[l]));
        }
    }
    out
}
/// The lag between `from` and `to` at which `x` is most like itself, between the samples too.
fn best(x: &[f64], from: f64, to: f64) -> (f64, f64) {
    let (lo, hi) = ((from as usize).max(2), (to as usize + 1).min(x.len().saturating_sub(8)));
    if hi <= lo { return (from, 0.0); }
    let v: Vec<f64> = alike(x, lo, hi);
    let i = (0..v.len()).fold(0, |m, i| if v[i] > v[m] { i } else { m });
    let (mut d, mut top) = (0.0, v[i]);
    if i > 0 && i + 1 < v.len() {
        let bend = v[i - 1] - 2.0 * v[i] + v[i + 1];
        if bend < -1e-15 { d = 0.5 * (v[i - 1] - v[i + 1]) / bend; top = (v[i] - 0.25 * (v[i - 1] - v[i + 1]) * d).min(1.0); }
    }
    (lo as f64 + i as f64 + d, top)
}
/// The period that is heard where `x` repeats after `period`: a half or a third of it if the sound repeats then already.
fn heard(x: &[f64], period: f64, like: f64) -> f64 {
    for k in [2.0, 3.0] {
        let p = period / k;
        if p < 4.0 { continue; }
        let (q, c) = best(x, p / 1.02, p * 1.02);
        if c > 0.5 && c > SOONER * like { return q; }
    }
    period
}

/// Pitch in Hz of a steady sound that should be at `f`, and how periodic it is over 0.12 s. For single notes without vibrato.
pub fn steady(x: &[f32], rate: f64, f: f64) -> (f64, f64) {
    let n = x.len().min((rate * 0.5) as usize);
    let x: Vec<f64> = x[..n].iter().map(|v| *v as f64).collect();
    let (first, like) = best(&x, rate / f / 1.09, rate / f * 1.09);
    // Many periods, so that a cent is more than a sample.
    let periods = (0.12 * f).round().max(1.0);
    let (mut p, mut sure, mut k) = (first, like, 1.0);
    while k < periods {
        k = (2.0 * k).min(periods);
        let wide = 1.0 + 0.2 / k;
        let (lag, c) = best(&x, p * k / wide, p * k * wide);
        // A sound that repeats only after two or three periods is not periodic at `f`, however well it repeats then.
        (p, sure) = (lag / k, c.min(like));
    }
    (rate / heard(&x, p, like), sure)
}

#[derive(Clone, Debug)]
pub struct Verdict {
    /// Median distance from the note, how periodic the median moment is, part of the note at the right pitch.
    pub cents: f64, pub periodic: f64, pub share: f64,
    pub fault: Option<&'static str>,
}
/// Judges one note as it stands in a piece, with its vibrato. `x` is the part in which nothing else sounds.
pub fn judge(x: &[f32], rate: f64, midi: f64) -> Verdict {
    let f = hz(midi);
    let period = rate / f;
    let level = rms(x);
    let none = |fault| Verdict { cents: 0.0, periodic: 0.0, share: 0.0, fault: Some(fault) };
    if !level.is_finite() { return none("not finite"); }
    if level < 3e-4 { return none("silent"); }
    // Short enough to follow a vibrato, long enough to compare three periods.
    let frame = (5.0 * period).max(0.02 * rate) as usize;
    if x.len() < frame { return none("too short to judge"); }
    let mut all = vec![];
    for at in (0..=x.len() - frame).step_by(frame / 2) {
        let part = &x[at..at + frame];
        if rms(part) < 0.1 * level { continue; }
        let part: Vec<f64> = part.iter().map(|v| *v as f64).collect();
        // Four semitones to each side: a wrong note is found as well.
        let (p, like) = best(&part, period / 1.26, period * 1.26);
        all.push((cents(rate / heard(&part, p, like), f), like));
    }
    let middle = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] };
    let share = all.iter().filter(|(c, _)| c.abs() < 60.0).count() as f64 / all.len() as f64;
    let c = middle(&mut all.iter().map(|a| a.0).collect());
    let periodic = middle(&mut all.iter().map(|a| a.1).collect());
    let fault = if c > 600.0 { Some("heard higher: an octave or a twelfth") } else if periodic < PERIODIC { Some("not periodic") } else if c.abs() > CENTS { Some("out of tune") } else if share < SHARE { Some("leaves its pitch") } else { None };
    Verdict { cents: c, periodic, share, fault }
}

/// A lowest partial weaker than this part of the whole sound does not carry the note.
pub const LOWEST: f64 = 0.1;
/// One weaker than this does not settle it alone: the sound must not repeat after a half or a third of the period either.
pub const WEAK: f64 = 0.3;
/// Judges one note of something that is struck or plucked and dies away. The partials of bars and stiff strings are no multiples of the
/// lowest, so such a sound has no period; its pitch is that of the lowest partial. `x` begins with the attack.
pub fn judge_struck(x: &[f32], rate: f64, midi: f64) -> Verdict {
    let f = hz(midi);
    let none = |fault| Verdict { cents: 0.0, periodic: 0.0, share: 0.0, fault: Some(fault) };
    if x.iter().any(|v| !v.is_finite()) { return none("not finite"); }
    let x = &x[((0.01 * rate) as usize).min(x.len())..];
    let (block, least) = ((0.02 * rate) as usize, (8.0 * rate / f) as usize);
    if x.len() < least.max(block) { return none("too short to judge"); }
    // As long as it sounds, half a second at most.
    let first = rms(&x[..block]);
    if first < 3e-4 { return none("silent"); }
    let mut n = block;
    while n + block <= x.len().min((0.5 * rate) as usize) && rms(&x[n..n + block]) > 0.03 * first { n += block; }
    let n = n.max(least);
    let w = |i: usize| 0.5 - 0.5 * libm::cos(std::f64::consts::TAU * (i as f64 + 0.5) / n as f64);
    let y: Vec<f64> = x[..n].iter().enumerate().map(|(i, v)| *v as f64 * w(i)).collect();
    let whole = (y.iter().map(|v| v * v).sum::<f64>() / (0.375 * n as f64)).sqrt();
    // Two semitones to each side, in quarters of what this length can tell apart.
    let step = 0.25 * rate / n as f64; let side = (0.123 * f / step).ceil() as i64;
    let strong: Vec<f64> = (-side..=side).map(|k| {
        let turn = std::f64::consts::TAU * (f + k as f64 * step) / rate; let (s, c) = (libm::sin(turn), libm::cos(turn));
        let (mut re, mut im, mut a, mut b) = (0.0, 0.0, 1.0, 0.0);
        for v in &y { re += v * a; im += v * b; (a, b) = (a * c - b * s, a * s + b * c); }
        (re * re + im * im).sqrt() * 2.0 / (0.5 * n as f64) / std::f64::consts::SQRT_2
    }).collect();
    let i = (0..strong.len()).fold(0, |m, i| if strong[i] > strong[m] { i } else { m });
    let share = strong[i] / whole.max(1e-12);
    // A string whose lowest partial is weak is heard by the period of the others. An octave is found there too.
    if share < LOWEST { let v = judge(&x[..n], rate, midi); return if v.fault.is_some() { Verdict { fault: Some("its lowest partial is missing"), ..v } } else { v }; }
    if i == 0 || i + 1 == strong.len() { return Verdict { cents: 0.0, periodic: 0.0, share, fault: Some("its lowest partial is missing") }; }
    if share < WEAK { let v = judge(&x[..n], rate, midi); if v.cents > 600.0 && v.periodic > PERIODIC { return Verdict { share, ..v }; } }
    let l = |i: usize| libm::log2(strong[i].max(1e-30)); let (a, b, c) = (l(i - 1), l(i), l(i + 1));
    let at = f + (i as f64 - side as f64 + 0.5 * (a - c) / (a - 2.0 * b + c)) * step;
    let c = cents(at, f);
    Verdict { cents: c, periodic: 1.0, share, fault: if c.abs() > CENTS { Some("out of tune") } else { None } }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TAU: f64 = std::f64::consts::TAU;
    #[test]
    fn many_lags_at_once_are_as_each_alone() {
        let x: Vec<f64> = tone(311.0, &[(1.0, 0.3), (3.0, 0.1)], 20.0, 0.02)[..900].iter().map(|v| *v as f64).collect();
        for (lo, hi) in [(2, 2), (100, 111), (140, 892), (885, 892)] {
            for (lag, all) in (lo..=hi).zip(alike(&x, lo, hi)) {
                let (mut ab, mut aa, mut bb) = (0.0, 1e-30, 1e-30);
                for (a, b) in x.iter().zip(&x[lag..]) { ab += a * b; aa += a * a; bb += b * b; }
                assert_eq!(all.to_bits(), (ab / f64::sqrt(aa * bb)).to_bits(), "lag {lag}");
            }
        }
    }
    /// Partials (number, strength) at `f`, with a vibrato in cents and noise.
    fn tone(f: f64, partials: &[(f64, f64)], sway: f64, noise: f64) -> Vec<f32> {
        let (mut phase, mut seed) = (0.0, 1u32);
        (0..36000).map(|i| {
            phase += TAU * f / 48000.0 * (sway / 1200.0 * (TAU * 5.5 * i as f64 / 48000.0).sin()).exp2();
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (partials.iter().map(|(k, a)| a * (k * phase).sin()).sum::<f64>() * 0.2 + noise * 0.2 * (seed as f64 / 2147483648.0 - 1.0)) as f32
        }).collect()
    }
    const RICH: [(f64, f64); 5] = [(1.0, 0.4), (2.0, 1.0), (3.0, 0.5), (4.0, 0.3), (5.0, 0.2)];
    #[test]
    fn right_notes_pass() {
        for midi in [28.0, 45.0, 57.0, 69.0, 81.0, 93.0, 103.0] {
            // A sine, a rich tone, one without its fundamental, a tone of odd partials; with and without vibrato and some breath.
            for p in [&[(1.0, 1.0)][..], &RICH, &[(2.0, 1.0), (3.0, 0.8), (4.0, 0.5)], &[(1.0, 1.0), (3.0, 0.5), (5.0, 0.3)]] { for sway in [0.0, 18.0] { for noise in [0.0, 0.05] {
                let x = tone(hz(midi), p, sway, noise); let v = judge(&x, 48000.0, midi);
                assert!(v.fault.is_none(), "{midi} {p:?} {sway} {noise}: {v:?}");
                if sway == 0.0 { let (h, sure) = steady(&x, 48000.0, hz(midi)); assert!(cents(h, hz(midi)).abs() < 3.0 && sure > 0.95, "{midi} {p:?} {noise}: {h} {sure}"); }
            } } }
        }
    }
    #[test]
    fn a_partial_alone_is_heard_as_another_note() {
        for midi in [45.0, 57.0, 69.0, 81.0] { for (p, heard) in [(&[(2.0, 1.0)][..], 2.0), (&[(2.0, 1.0), (4.0, 0.5), (1.0, 0.03)], 2.0), (&[(3.0, 1.0), (1.0, 0.05)], 3.0)] {
            let x = tone(hz(midi), p, 0.0, 0.0);
            assert_eq!(judge(&x, 48000.0, midi).fault, Some("heard higher: an octave or a twelfth"), "{midi} {p:?}");
            assert!(cents(steady(&x, 48000.0, hz(midi)).0, heard * hz(midi)).abs() < 8.0, "{midi} {p:?}");
        } }
    }
    #[test]
    fn a_sound_that_repeats_only_later_is_not_periodic() {
        for midi in [45.0, 57.0, 69.0, 81.0] { for p in [&[(1.0, 1.0), (1.5, 0.8)][..], &[(1.0, 1.0), (0.5, 0.7)], &[(1.0, 1.0), (4.0 / 3.0, 0.8)]] {
            let x = tone(hz(midi), p, 0.0, 0.0);
            assert!(steady(&x, 48000.0, hz(midi)).1 < 0.9, "{midi} {p:?}");
            assert!(judge(&x, 48000.0, midi).fault.is_some(), "{midi} {p:?}");
        } }
    }
    #[test]
    fn wrong_notes_and_noise_fail() {
        for midi in [33.0, 57.0, 81.0] {
            for off in [-200.0, -100.0, -35.0, 35.0, 100.0, 200.0] { let x = tone(hz(midi + off / 100.0), &RICH, 0.0, 0.0); let v = judge(&x, 48000.0, midi); assert!(v.fault == Some("out of tune") && (v.cents - off).abs() < 5.0, "{midi} {off}: {v:?}"); }
            assert_eq!(judge(&tone(hz(midi), &[], 0.0, 1.0), 48000.0, midi).fault, Some("not periodic"));
            assert_eq!(judge(&tone(hz(midi), &[], 0.0, 0.0), 48000.0, midi).fault, Some("silent"));
            // Half of the note an octave higher.
            let (mut x, y) = (tone(hz(midi), &RICH, 0.0, 0.0), tone(2.0 * hz(midi), &RICH, 0.0, 0.0)); x[24000..].copy_from_slice(&y[24000..]);
            assert_eq!(judge(&x, 48000.0, midi).fault, Some("leaves its pitch"), "{midi}");
        }
    }
    #[test]
    fn struck_notes_are_judged_by_their_lowest_partial() {
        // A bar with its partials, decaying, each with its own time.
        let bar = |f: f64, parts: &[(f64, f64)]| -> Vec<f32> { (0..48000).map(|i| { let t = i as f64 / 48000.0; parts.iter().map(|(k, a)| a * (TAU * k * f * t).sin() * (-t * 4.0 * k).exp()).sum::<f64>() as f32 * 0.3 }).collect() };
        for midi in [36.0, 60.0, 84.0, 103.0] {
            let all = [(1.0, 0.5), (2.756, 1.0), (5.404, 0.5)];
            for off in [-50.0, -20.0, 0.0, 6.0, 20.0, 50.0] { let v = judge_struck(&bar(hz(midi + off / 100.0), &all), 48000.0, midi); assert!((v.cents - off).abs() < 2.0 && v.fault.is_none() == (off.abs() < 10.0), "{midi} {off}: {v:?}"); }
            assert!(judge_struck(&bar(hz(midi), &[(2.0, 1.0), (4.0, 0.5)]), 48000.0, midi).fault.is_some(), "{midi}");
            for low in [0.03, 0.12, 0.15] { for k in [2.0, 3.0] { let x: Vec<f32> = tone(hz(midi), &[(1.0, low), (k, 1.0)], 0.0, 0.0).iter().enumerate().map(|(i, v)| v * (-(i as f32) / 12000.0).exp()).collect(); let v = judge_struck(&x, 48000.0, midi); assert!(v.fault.is_some(), "{midi} {low} {k} {v:?}"); } }
            assert_eq!(judge_struck(&vec![0.0; 48000], 48000.0, midi).fault, Some("silent"));
        }
    }
    #[test]
    fn the_same_samples_get_the_same_answer() {
        let x = tone(220.0, &RICH, 18.0, 0.1); let bits = |v: Verdict| [v.cents.to_bits(), v.periodic.to_bits(), v.share.to_bits()];
        assert_eq!(bits(judge(&x, 48000.0, 57.0)), bits(judge(&x, 48000.0, 57.0)));
    }
}
