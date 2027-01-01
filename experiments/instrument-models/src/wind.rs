//! Reeds, jets and lips on tubes. The air in the tube comes from `bore`; the flow through the player's end is solved with it in closed form.
use crate::same::Same;
use crate::{bore::*, violin::Half};
use plucked_string_core::math::Rng;
use std::f64::consts::TAU;

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Kind { Clarinet, AltoSax, TenorSax, Oboe, Bassoon, Flute, Piccolo, Recorder, Shakuhachi, PanFlute, Trumpet, Trombone, Horn, Tuba, Pipe, StoppedPipe }
use Kind::*;
#[derive(Copy, Clone, PartialEq)]
enum Way { Reed, Jet, Lips }

struct Plan {
    way: Way, cutoff: f64,
    /// Radius at the player's end and its growth per m; radius and length of the mouthpiece.
    r0: f64, grow: f64, mouth: (f64, f64),
    /// From this note on the second register is used, so many semitones above the first.
    second: f64, jump: f64,
    reed_hz: f64, reed_q: f64, zeta: f64, noise: f64, start: f64,
}
fn plan(k: Kind) -> Plan {
    let reed = Plan { way: Way::Reed, cutoff: 1500.0, r0: 0.0073, grow: 0.0, mouth: (0.0073, 0.0), second: 70.5, jump: 19.0, reed_hz: 2300.0, reed_q: 0.9, zeta: 0.40, noise: 0.02, start: 0.018 };
    let jet = Plan { way: Way::Jet, cutoff: 2600.0, r0: 0.0095, grow: 0.0, second: 73.5, jump: 12.0, zeta: 1.0, noise: 0.10, start: 0.03, ..reed };
    let lips = Plan { way: Way::Lips, cutoff: 1300.0, r0: 0.0058, noise: 0.01, zeta: 0.15, reed_q: 15.0, start: 0.022, ..reed };
    match k {
        Clarinet => reed,
        AltoSax => Plan { cutoff: 1350.0, r0: 0.0062, grow: 0.027, mouth: (0.0075, 0.052), second: 65.5, jump: 12.0, reed_hz: 1900.0, zeta: 0.55, noise: 0.03, ..reed },
        TenorSax => Plan { cutoff: 1000.0, r0: 0.0065, grow: 0.0265, mouth: (0.008, 0.055), second: 60.5, jump: 12.0, reed_hz: 1500.0, zeta: 0.55, noise: 0.04, ..reed },
        Oboe => Plan { cutoff: 1500.0, r0: 0.0021, grow: 0.0123, mouth: (0.0019, 0.060), second: 71.5, jump: 12.0, reed_hz: 3000.0, zeta: 0.95, noise: 0.01, ..reed },
        Bassoon => Plan { cutoff: 520.0, r0: 0.0027, grow: 0.0078, mouth: (0.0027, 0.115), second: 53.5, jump: 12.0, reed_hz: 1400.0, zeta: 0.8, noise: 0.012, ..reed },
        Flute => jet,
        Piccolo => Plan { cutoff: 4500.0, r0: 0.0055, second: 85.5, start: 0.02, ..jet },
        Recorder => Plan { cutoff: 2200.0, r0: 0.0065, second: 85.5, noise: 0.04, start: 0.018, ..jet },
        Shakuhachi => Plan { cutoff: 1900.0, r0: 0.0100, second: 73.5, noise: 0.24, start: 0.05, ..jet },
        PanFlute => Plan { cutoff: 1900.0, r0: 0.0070, second: 200.0, noise: 0.03, start: 0.03, ..jet },
        Pipe => Plan { cutoff: 9000.0, r0: 0.0, second: 200.0, noise: 0.016, start: 0.035, ..jet },
        StoppedPipe => Plan { cutoff: 9000.0, r0: 0.0, second: 200.0, noise: 0.03, start: 0.03, ..jet },
        Trumpet => lips,
        Trombone => Plan { cutoff: 800.0, r0: 0.0069, start: 0.03, ..lips },
        Horn => Plan { cutoff: 600.0, r0: 0.0054, start: 0.032, zeta: 0.13, ..lips },
        Tuba => Plan { cutoff: 420.0, r0: 0.0092, start: 0.034, ..lips },
    }
}

/// Tube fundamental with no valve pressed, or slide in; radius of the bell; part of the tube that flares.
fn horn(k: Kind) -> (f64, f64, f64) { match k { Trumpet => (116.54, 0.061, 0.42), Trombone => (58.27, 0.095, 0.35), Horn => (43.65, 0.15, 0.40), _ => (29.14, 0.19, 0.65) } }

/// The modes for one note and which of them carries it. The tube is as long as the note needs.
fn tube(k: Kind, midi: f64) -> (Vec<Mode>, usize) {
    let p = plan(k);
    let f = 440.0 * ((midi - 69.0) / 12.0).exp2_s();
    let end = End { cutoff_hz: p.cutoff };
    let fit = |shape: &dyn Fn(f64) -> Shape, first: f64, open: bool, n: usize, target: f64, top: f64| {
        let mut length = first;
        for _ in 0..4 {
            let m = modes(&shape(length), &end, open, target * 1.6, n + 1);
            let Some(m) = m.get(n) else { length *= 1.1; continue };
            length *= (m.hz / target).clamp(0.6, 1.6);
        }
        modes(&shape(length), &end, open, top, 24)
    };
    match p.way {
        Way::Reed => {
            // A clarinet goes on with the fifth partial above the twelfth, a saxophone with the third.
            let at = if midi < p.second { 0 } else if k == Clarinet && midi > 83.5 || k == AltoSax && midi > 77.5 { 2 } else { 1 };
            let low = f / ([0.0, p.jump, if k == Clarinet { 28.0 } else { 19.0 }][at] / 12.0f64).exp2_s();
            let shape = |l: f64| { let mut s = vec![]; if p.mouth.1 > 0.0 { s.push((p.mouth.1, p.mouth.0)); } if p.grow == 0.0 { s.push((l, p.r0)); } else { cone(&mut s, l, p.r0, p.r0 + l * p.grow); } s };
            let mut m = fit(&shape, if p.grow == 0.0 { C / (4.0 * low) } else { C / (2.0 * low) * 0.8 }, false, 0, low, 12000.0);
            if at > 0 { // The register holes spoil the modes below only, and the finger holes bring the next to its note.
                for m in &mut m[..at] { m.peak *= 0.12; m.q *= 0.3; } let r = f / m[at].hz; for m in &mut m { m.hz *= r; }
                (m, at)
            } else { (m, 0) }
        }
        Way::Jet => {
            let high = midi >= p.second;
            let low = if high { f / 2.0 } else { f };
            let r = if p.r0 > 0.0 { p.r0 } else { (0.033 * (131.0 / low).powf_s(0.75)).clamp(0.004, 0.08) };
            let closed = matches!(k, PanFlute | StoppedPipe);
            let mut m = if closed {
                // Shut at the far end: only odd partials.
                let q = 1.0 / (2.0 / 55.0 + 1.0 / 60.0);
                (0..24).map(|i| { let n = (2 * i + 1) as f64; let hz = low * n * (1.0 + 0.0008 * n * n).min(1.2); let q = q / (1.0 + 0.10 * n) / (1.0 + (hz * r / 45.0).powi(2)); Mode { hz, q, peak: q * 1.0, out: 1.0 } }).take_while(|m| m.hz < 14000.0).collect()
            } else { fit(&|l| vec![(l, r)], C / (2.0 * low), true, 0, low, 14000.0) };
            if !closed { // The hole at the lips weighs on the high modes.
                for m in &mut m { m.q = m.q.min(if k == Pipe { 26.0 } else { 60.0 }) / (1.0 + (m.hz * r / 45.0).powi(2)); m.peak = m.q * 1.0; }
            }
            if high {
                // A recorder opens its thumb hole for the upper register. A flute keeps the fingers of the lower one: only lips and breath are others.
                if k == Recorder { m[0].peak *= 0.04; m[0].q *= 0.2; }
                let r = f / m[1].hz; for m in &mut m { m.hz *= r; } (m, 1) } else { (m, 0) }
        }
        Way::Lips => {
            let (f0, bell, flare) = horn(k);
            // A double horn has a shorter side for high notes, and a tuba player takes the shorter tuba.
            let f0 = match k { Horn if midi > 52.0 => if midi > 56.0 { 87.3 } else { 58.27 }, Tuba if midi > 40.0 => 43.65, _ => f0 };
            let n = (1..=16).find(|n| f / *n as f64 <= f0 * 1.01).unwrap_or(16);
            let low = f / n as f64;
            let shape = |l: f64| {
                let mut s = vec![(0.006, 1.45 * p.r0), (0.005, 1.2 * p.r0), (0.004, 0.85 * p.r0), (0.02, 0.34 * p.r0 + 0.0004), (0.05, 0.75 * p.r0)];
                s.push((l * (1.0 - flare), p.r0));
                // A Bessel horn that opens towards the bell.
                let long = l * flare; let a = 0.022;
                // It starts as wide as the tube: a step there would throw the waves back and put the modes out of order.
                let bend = ((bell / p.r0).log2_s() / ((a + long) / a).log2_s()).max(0.72);
                for i in 0..70 { let left = long * (1.0 - (i as f64 + 0.5) / 70.0); s.push((long / 70.0, (bell * (a / (a + left)).powf_s(bend)).max(p.r0))); }
                s
            };
            let i = n.max(2) - 1;
            let mut m = fit(&shape, C / (2.0 * low), false, i, f * if n == 1 { 2.0 } else { 1.0 }, 6000.0);
            // Bring the mode that is played to its note, whatever the tube does.
            let at = if n == 1 { 0 } else { i };
            let r = f / m[at].hz; for m in &mut m { m.hz *= r; }
            (m, at)
        }
    }
}

/// Lips stand a little open at rest: the breath opens them further.
const LIPS: f32 = 0.2;

#[derive(Clone, Debug)]
pub struct Learnt { pub midi: i32, modes: Vec<Mode>, at: usize, /** When blown softly, in the middle and hard. */ ratio: [f64; 3], pub level: f32, lips: f32, low: f32, high: f32, /** How fast a lasting wave rises in the middle and hard, per second and unit of breath (lips). */ crest: [f32; 2], pub good: bool }

fn practise(kind: Kind, rate: f64, midi: i32) -> Learnt {
    let mut t = learn_to_hit(kind, rate, midi);
    if plan(kind).way == Way::Lips {
        t.crest = [0.65, 0.95].map(|v| { let mut w = Wind::new(kind, rate); w.plain = true; w.table.push(t.clone()); w.note(midi, v, false);
        for _ in 0..(0.5 * rate) as usize { w.next(); } w.most = 0.0; for _ in 0..(0.2 * rate) as usize { w.next(); }
        w.most / w.target * w.rate as f32 });
    }
    t
}
fn learn_to_hit(kind: Kind, rate: f64, midi: i32) -> Learnt {
    let (modes, at) = tube(kind, midi as f64);
    let f = 440.0 * ((midi as f64 - 69.0) / 12.0).exp2_s();
    let first = Learnt { midi, modes, at, ratio: [1.0; 3], level: 1.0, lips: 0.84, low: 0.0, high: 1.0, crest: [1.0; 2], good: false };
    let hear_from = |t: &Learnt, v: f64, seed: u32, astray: f64| {
        let mut w = Wind::new(kind, rate);
        w.plain = true; w.rng = Rng::new(seed as u64); w.astray = (astray / 12.0).exp2_s() as f32;
        w.table.push(t.clone());
        w.note(midi, v, false);
        let slow = plan(kind).way == Way::Lips || f < 200.0 || plan(kind).way == Way::Jet && !matches!(kind, Pipe | StoppedPipe);
        let from = (if plan(kind).way == Way::Reed { 0.25 } else if slow { 0.45 } else { 0.22 } * rate) as usize;
        let x: Vec<f32> = (0..(if slow { 0.9 } else { 0.42 } * rate) as usize).map(|_| w.next()).collect();
        let (p, sure) = crate::measure::pitch(&x[from..], rate, f);
        // A note must stay, and must not start with a blast.
        let half = &x[from..].split_at((x.len() - from) / 2);
        let level = crate::measure::rms(&x[from..]);
        let blast = x[..from].iter().fold(0.0f32, |m, x| m.max(x.abs())) as f64 / x[from..].iter().fold(1e-9f32, |m, x| m.max(x.abs())) as f64;
        let moves = (crate::measure::rms(half.1).max(1e-9) / crate::measure::rms(half.0).max(1e-9)).log2_s().abs();
        (p, sure, level, (moves - 0.15).max(0.0) * 200.0 + (blast - 1.8).max(0.0) * 50.0)
    };
    let hear = |t: &Learnt, v: f64, seed: u32| hear_from(t, v, seed, 0.0);
    let lips: &[f32] = if plan(kind).way == Way::Lips { &[0.84, 0.80, 0.88, 0.76, 0.92, 0.72, 0.96] } else if plan(kind).way == Way::Jet { &[0.94, 0.90, 0.98, 0.86, 1.02, 0.82] } else { &[1.0, 0.7, 0.5, 0.35, 0.22, 0.12, 0.85, 0.6, 0.42, 0.28, 0.17] };
    let organ = matches!(kind, Pipe | StoppedPipe);
    let mut best = (f64::MAX, first.clone());
    for (low, high) in [(0.0, 1.0), (0.0, 0.7), (0.25, 1.0), (0.25, 0.7), (0.45, 0.8), (0.5, 1.3), (0.8, 1.6), (0.0, 0.4), (0.3, 0.5), (1.2, 2.0)] { for &lips in lips {
        let mut t = Learnt { lips, low, high, ..first.clone() };
        for _ in 0..5 {
            let (p, sure, level, _) = hear(&t, 0.6, 0x3e1d);
            t.level = (t.level * 0.12 / level.max(1e-5) as f32).clamp(1e-3, 60.0);
            if sure < 0.6 || crate::measure::cents(p, f).abs() > 300.0 { break; }
            t.ratio = [(t.ratio[1] * (f / p).clamp(0.94, 1.07)).clamp(if plan(kind).way == Way::Lips { 0.88 } else { 0.8 }, if plan(kind).way == Way::Lips { 1.06 } else { 1.25 }); 3];
            if (f / p).log2_s().abs() < 0.001 { break; }
        }
        // The player bends soft and hard notes back to their pitch.
        if !organ { for (i, v) in [(0, 0.2), (2, 1.0)] { let (p, sure, ..) = hear(&t, v, 0x3e1d); let off = f / p; if sure > 0.95 && crate::measure::cents(p, f).abs() < 60.0 { t.ratio[i] *= off; } } }
        let mut wrong = 0.0;
        for (v, seed) in [(0.2, 1), (0.6, 2), (0.6, 3), (1.0, 4), (0.4, 5), (0.8, 6), (0.7, 7), (0.9, 8), (1.15, 9), (1.15, 10), (1.15, 11)] {
            // A jet is blown harder than it ever will be, so that it keeps away from the jump to the octave.
            if organ && v != 0.6 || v > 1.0 && plan(kind).way != Way::Jet { continue; }
            // It can only get worse from here.
            if wrong >= best.0 { break; }
            let (p, sure, level, unsteady) = hear(&t, v, 0x77 * seed);
            let ideal = 0.12 * ((v - 0.6) * 2.0).exp2_s();
            wrong += unsteady + crate::measure::cents(p, f).abs().min(1000.0) + (crate::measure::cents(p, f).abs() - 6.0).max(0.0) * 40.0 + (0.97 - sure).max(0.0) * 600.0 + ((level.max(1e-5) / ideal).log2_s().abs() - 1.0).max(0.0) * 60.0;
        }
        // A reed starts in another register now and then, by the chance of its breath: only many attacks show how often.
        if plan(kind).way == Way::Reed { for i in 0..REEDS {
            if wrong >= best.0 { break; }
            let (p, sure, ..) = hear(&t, [0.3, 0.7, 0.95, 0.5][i as usize % 4], 0x77 * (12 + i));
            if sure < 0.9 || crate::measure::cents(p, f).abs() > 50.0 { wrong += 60.0; }
        } }
        // Lips can hold a note that also lets a neighbour sound: then a slur stays on the wrong one. Good lips come back from a wrong buzz.
        let mut strays = 0;
        if plan(kind).way == Way::Lips { for (i, v) in [0.3, 0.7, 0.95].into_iter().enumerate() { for (j, off) in [-1.0f64, 1.0, -2.0, 2.0, -4.0, 4.0].into_iter().enumerate() {
            if wrong >= best.0 { break; }
            let (p, sure, ..) = hear_from(&t, v, 0x77 * (40 + 6 * i + j) as u32, off);
            if sure < 0.9 || crate::measure::cents(p, f).abs() > 40.0 { wrong += 30.0; strays += 1; }
        } } }
        // A loud note can hold in two ways, one steady and one that wavers. Tongued it finds the steady one, so the player also slurs to it.
        let (ways, louds): (&[i32], &[f64]) = match plan(kind).way { Way::Lips => (&[-9, -5, 5, 8], &[0.95]),
            // A reed falls into another register on the way.
            Way::Reed => (&[1, -1, 10, -10, 12, -12, 2, -2, 4, -4, 7, -7, 11, 9], &[0.95, 0.3, 0.7]), Way::Jet if kind == Recorder => (&[9, 12, -12, 7, -7, 10, -10, 2, -2], &[0.95, 0.3, 0.7]), _ => (&[], &[]) };
        for (off, v) in ways.iter().flat_map(|o| louds.iter().map(move |v| (*o, *v))) {
            if wrong >= best.0 { break; }
            let (modes, at) = tube(kind, (midi + off) as f64);
            let mut w = Wind::new(kind, rate); w.table = vec![Learnt { midi: midi + off, modes, at, ..t.clone() }, t.clone()];
            w.note(midi + off, v, false); for _ in 0..(0.35 * rate) as usize { w.next(); }
            w.note(midi, v, true); for _ in 0..(0.3 * rate) as usize { w.next(); }
            let x: Vec<f32> = (0..(0.25 * rate) as usize).map(|_| w.next()).collect();
            let (p, sure) = crate::measure::pitch(&x, rate, f);
            if sure < 0.97 || crate::measure::cents(p, f).abs() > 9.0 { wrong += 30.0; strays += 1; }
        }
        if wrong < best.0 { best = (wrong, t); }
        if best.0 < 90.0 && strays == 0 { best.1.good = true; return best.1; }
    } }
    best.1.good = best.0 < 170.0;
    best.1
}

/// What was practised in this run, so that the checks do not practise it again for each player.
#[cfg(not(target_arch = "wasm32"))]
static KNOWN: std::sync::Mutex<Vec<(Kind, u64, Learnt)>> = std::sync::Mutex::new(vec![]);

/// Where `remember` keeps what was practised.
#[cfg(not(target_arch = "wasm32"))]
static KEPT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// From here on what is practised is kept in `target/practice` for the next run, so that a check does not practise all notes again. The
/// folder is named after all sources that practice depends on: any change of them starts a new one. Only for the tools.
#[cfg(not(target_arch = "wasm32"))]
pub fn remember() {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    [include_str!("wind.rs"), include_str!("bore.rs"), include_str!("measure.rs"), include_str!("same.rs"), include_str!("violin.rs"),
        include_str!("../../../crates/plucked-string-core/src/math.rs"), include_str!("../../../crates/plucked-string-core/src/simd.rs"),
        include_str!("../../../tools/pitch-check/src/lib.rs"), include_str!("../Cargo.lock")].hash(&mut h);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/practice/{:016x}", h.finish()));
    if std::fs::create_dir_all(&dir).is_ok() { let _ = KEPT.set(dir); }
}

/// [`practise`], or what an earlier run found.
#[cfg(not(target_arch = "wasm32"))]
fn kept(kind: Kind, rate: f64, midi: i32) -> Learnt {
    let Some(dir) = KEPT.get() else { return practise(kind, rate, midi) };
    let file = dir.join(format!("{kind:?}-{rate}-{midi}"));
    // All numbers as their bits, and a last word that shows that the file is whole.
    if let Ok(text) = std::fs::read_to_string(&file) {
        let n: Vec<u64> = text.split_whitespace().filter_map(|w| u64::from_str_radix(w, 16).ok()).collect();
        if let [a, b, c, level, lips, low, high, middle, hard, good, WHOLE] = n[..] {
            let (modes, at) = tube(kind, midi as f64); let f = |x: u64| f32::from_bits(x as u32);
            return Learnt { midi, modes, at, ratio: [a, b, c].map(f64::from_bits), level: f(level), lips: f(lips), low: f(low), high: f(high), crest: [f(middle), f(hard)], good: good == 1 };
        }
    }
    let t = practise(kind, rate, midi);
    let n = [t.ratio[0].to_bits(), t.ratio[1].to_bits(), t.ratio[2].to_bits(), t.level.to_bits() as u64, t.lips.to_bits() as u64, t.low.to_bits() as u64, t.high.to_bits() as u64, t.crest[0].to_bits() as u64, t.crest[1].to_bits() as u64, t.good as u64, WHOLE];
    // Another program may read or write the same note now, so the file appears only when it is whole.
    let new = dir.join(format!("{kind:?}-{rate}-{midi}.{}.{:?}", std::process::id(), std::thread::current().id()));
    if std::fs::write(&new, n.map(|n| format!("{n:x}")).join(" ")).is_ok() { let _ = std::fs::rename(&new, &file); }
    t
}
#[cfg(not(target_arch = "wasm32"))]
const WHOLE: u64 = 0xe4d;

pub struct Wind {
    kind: Kind, plan: Plan, rate: f64, air: Air, half: Half, rng: Rng,
    on: bool, target: f32, breath: f32, loud: f32, f: f64, age: u32,
    x: f32, v: f32, noise: [f32; 3], delay: Box<[f32; 8192]>, pos: usize, last: [f32; 4],
    hp: [f32; 4], tongue: f32,
    ratio: f64, pub table: Vec<Learnt>, now: usize,
    pub vibrato: f32, pub vibrato_hz: f32, phase: f32, at: usize, lips: f32, force: f32, kick: f32, level: f32, now_level: f32,
    /// What changes at a note and must not jump: loudness, pitch of the player's end, samples in which the old modes die, the last sample and what is left of it.
    loud_now: f32, f_now: f32, dying: u32, was: [f32; 2], gap: [f32; 2], begins: bool,
    /// A jet: how steeply it goes from inside to outside when blown softly, how much more when blown hard, and how far it is set off the edge.
    pub edge: [f32; 3],
    /// What the player does in a slur (`probe_slur`): how strongly lips, tongue, throat or jet lead the air to the new note and for how long in s;
    /// in which time the lips take their new shape; in which time the tube gets its new length; and in which time the modes that do not carry
    /// the note die in another register, where the valve is half open or the throat does not fit them.
    pub slur: [f32; 5],
    /// Samples until the tongue has closed the reed, and how far the tongue lets it open.
    long: f32, long_now: f32, closing: u32, next_note: Option<(i32, f64)>, gate: f32, puff: f32, plain: bool, due: f32, sent: f32, most: f32, calm: f32, ahead: [f32; 1024], crest: f32, crest_now: f32, falls: bool, wall: [f32; 3],
    lead: f32, lips_now: f32, turn: f32, astray: f32, flow: f32, flow_now: f32, place: usize, was_hz: f64, order: [usize; 4 * LANES], sharing: u32, share: (usize, (f32, f32), (f32, f32), f32),
}

impl Wind {
    pub fn new(kind: Kind, out_rate: f64) -> Self {
        Self { kind, plan: plan(kind), rate: 2.0 * out_rate, air: Air::new(), half: Half::new(), rng: Rng::new(0x3e1d), on: false, target: 0.0, breath: 0.0, loud: 0.0, f: 440.0, age: 0,
            x: 0.0, v: 0.0, noise: [0.0; 3], delay: Box::new([0.0; 8192]), pos: 0, last: [0.0; 4], hp: [0.0; 4], tongue: 0.0, ratio: 1.0, table: vec![], now: 0, vibrato: 0.0, vibrato_hz: 5.2, phase: 0.0, at: 0, lips: 0.84, force: 0.5, kick: 0.0, level: 1.0, now_level: 1.0, loud_now: 0.0, f_now: 440.0, dying: 0, was: [0.0; 2], gap: [0.0; 2], begins: false, slur: way_to_slur(kind), long: 1.0, long_now: 1.0, closing: 0, next_note: None, gate: 0.0, puff: 0.0, plain: false, due: (2.0 * AWAY * out_rate) as f32, sent: 0.0, most: 0.0, calm: 1.0, ahead: [0.0; 1024], crest: 1.0, crest_now: 1.0, falls: false, wall: [0.0; 3], lead: 0.0, lips_now: 0.84, turn: 0.0, astray: 1.0, flow: 0.0, flow_now: 0.0, place: 0, was_hz: 440.0, order: [0; 4 * LANES], sharing: 0, share: (0, (1.0, 0.0), (1.0, 0.0), 0.0), edge: [1.2, 2.0, 0.3] }
    }

    /// Practises notes, as a player does: finds the strength of the lips and the range of the breath with which a note speaks at every
    /// loudness, and how much shorter the tube must be to be in tune. In a product this is a table made in advance.
    pub fn learn(&mut self, notes: &[i32]) {
        let missing: Vec<i32> = notes.iter().copied().filter(|n| !self.table.iter().any(|t| t.midi == *n)).collect();
        let (kind, rate) = (self.kind, self.rate / 2.0);
        #[cfg(target_arch = "wasm32")]
        let found: Vec<Learnt> = missing.iter().map(|n| practise(kind, rate, *n)).collect();
        #[cfg(not(target_arch = "wasm32"))]
        let known: Vec<Learnt> = { let all = KNOWN.lock().unwrap(); missing.iter().filter_map(|n| all.iter().find(|k| (k.0, k.1, k.2.midi) == (kind, rate.to_bits(), *n)).map(|k| k.2.clone())).collect() };
        #[cfg(not(target_arch = "wasm32"))]
        let missing: Vec<i32> = missing.into_iter().filter(|n| !known.iter().any(|k| k.midi == *n)).collect();
        #[cfg(not(target_arch = "wasm32"))]
        let found: Vec<Learnt> = {
            use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};
            // Some notes take far longer than others, so each thread takes the next one when it is done.
            let (next, found) = (AtomicUsize::new(0), Mutex::new(vec![]));
            let work = || while let Some(n) = missing.get(next.fetch_add(1, Ordering::Relaxed)) { let t = kept(kind, rate, *n); found.lock().unwrap().push(t); };
            if missing.len() == 1 { work() } else { std::thread::scope(|s| for _ in 0..missing.len().min(std::thread::available_parallelism().map_or(4, |n| n.get())) { s.spawn(work); }) }
            found.into_inner().unwrap()
        };
        #[cfg(not(target_arch = "wasm32"))]
        let found = { KNOWN.lock().unwrap().extend(found.iter().map(|t| (kind, rate.to_bits(), t.clone()))); [known, found].concat() };
        // In the order they were asked for, whichever was done first.
        self.table.extend(notes.iter().filter_map(|n| found.iter().find(|t| t.midi == *n).cloned()));
    }

    pub fn note(&mut self, midi: i32, velocity: f64, legato: bool) {
        self.learn(&[midi]);
        // What still sounds is first stopped by the tongue, which takes a moment. Then the tube changes and the new note begins.
        let stops = self.next_note.is_some() || !(legato && self.on) && self.breath > 1e-6 && self.plan.way != Way::Jet;
        if stops { if self.next_note.is_none() { self.closing = (TONGUE * self.rate as f32) as u32; } self.next_note = Some((midi, velocity)); self.on = true; return; }
        self.start(midi, velocity, legato);
    }
    fn start(&mut self, midi: i32, velocity: f64, legato: bool) {
        self.now = self.table.iter().position(|t| t.midi == midi).unwrap();
        let slur = legato && self.on;
        // In a reed's tube the note before rings on while the tongue holds the reed.
        let sounds = self.plan.way == Way::Reed && !slur && self.breath > 1e-6;
        let was = self.at;
        let Learnt { modes, at, ratio, level, lips, low, high, crest, .. } = &self.table[self.now]; self.crest = crest[0] + (crest[1] - crest[0]) * ((velocity as f32 - 0.65) / 0.3).clamp(0.0, 1.0);
        self.lips = *lips;
        let velocity = if matches!(self.kind, Pipe | StoppedPipe) { 0.6 } else { velocity };
        let force = low + (high - low) * velocity as f32;
        // The soft lip on a reed takes high sound away, so the modes above the note answer less and it does not jump up.
        let soft = |i: usize| if self.plan.way == Way::Reed && i > *at { *lips as f64 } else { 1.0 };
        let modes: Vec<Mode> = modes.iter().enumerate().map(|(i, m)| Mode { peak: m.peak * soft(i), out: m.out.signum() * m.out.abs().min(3.0) * (m.hz / 1000.0) / (1.0 + (m.hz / self.plan.cutoff).powi(2)).sqrt(), ..*m }).collect();
        // The higher the note, the smaller the part of the lips that swings.
        let middle = match self.kind { Trumpet => 66.0, Trombone => 54.0, Horn => 57.0, _ => 42.0 };
        self.flow = (self.plan.zeta * (-0.8 * (midi as f64 - middle) / 12.0).exp2_s()) as f32;
        self.f = modes[*at].hz; self.kick = 1.0 / modes[*at].peak as f32;
        let soft = (0.6 - velocity) / 0.4; self.ratio = ratio[1] + if soft > 0.0 { (ratio[0] - ratio[1]) * soft } else { (ratio[1] - ratio[2]) * soft };
        self.level = *level;
        // Another register, or a reed tongued anew while its tube rings: what rang beside the note dies away.
        if slur && was != *at || sounds { self.dying = ((1.5 / self.f).max(0.012) * self.rate) as u32; }
        // Within a register the holes of a flute open and close one after the other, so the tube grows or shrinks and a mode stays what it is. From one
        // register to the other nearly all change at once, and the wave goes over into the mode that is most like it, the nearest in pitch: from
        // C♯5 to D5 the first mode becomes the second one of a tube that is twice as long.
        if !slur { self.order = std::array::from_fn(|i| i); self.sharing = 0; }
        else if was != *at && self.plan.way == Way::Jet {
            let rings = self.was_hz; let old = self.place; let off = |m: &Mode| (m.hz / rings).log2_s().abs();
            let near = (0..modes.len()).min_by(|a, b| off(&modes[*a]).total_cmp(&off(&modes[*b]))).unwrap();
            let other = self.order.iter().position(|m| *m == near).unwrap(); self.order.swap(old, other);
            if near != *at {
                // The two waves have something in common along the shorter tube, unless one is as long as the other.
                let (a, b) = (rings, modes[*at].hz); let (long, longer) = ((was + 1) as f64 / a, (*at + 1) as f64 / b); let l = long.min(longer);
                let wave = |k: f64| if k.abs() < 1e-6 { l } else { (k * l).sin_s() / k };
                let share = (wave(0.5 * TAU * (a - b)) + wave(0.5 * TAU * (a + b))) / longer;
                let turn = |hz: f64| { let (s, c) = (TAU * hz * self.ratio / self.rate).sin_cos_s(); (s as f32, c as f32) };
                // The fingers need a millisecond for the last bit of their way, in which a hole closes.
                self.sharing = (0.001 * self.rate) as u32; self.share = (old, turn(a), turn(b), share as f32 / self.sharing as f32);
            }
        }
        self.was_hz = modes[*at].hz;
        // Valves and slide make the tube longer, and a wave has more way to grow steep on.
        if self.plan.way == Way::Lips { self.long = (horn(self.kind).0 * (*at + 1) as f64 / self.f) as f32; }
        let place = self.order.iter().position(|m| m == at).unwrap();
        let modes: Vec<Mode> = self.order.iter().map(|m| modes.get(*m).copied().unwrap_or_default()).collect();
        self.air.tune(&modes, self.ratio, self.rate, if slur { (self.slur[3] as f64 * self.rate) as u32 } else if self.on || sounds { (0.004 * self.rate) as u32 } else { 0 });
        (self.at, self.place) = (*at, place);
        self.loud = velocity as f32;
        let v = force; self.force = v;
        self.target = match self.plan.way { Way::Reed => 0.50 + 0.28 * v, Way::Jet => 1.0, Way::Lips => 1.0 + 1.3 * v * v.sqrt() };
        self.lead = if slur { self.slur[0] } else { 0.0 }; // Free lips open for a moment when the note goes over into another register, and wider for the lower one, which takes more air.
        self.puff = if !slur || was == self.at || matches!(self.kind, Recorder | PanFlute) { 0.0 } else if was > self.at { 2.0 } else { 1.0 };
        // The push of a lip that swings above its own pitch is opposite to where it stands.
        if slur { self.turn = (-self.x).atan2_s(-self.v) / TAU as f32; }
        if self.plan.way == Way::Reed { if slur { self.age = 0; } else { self.attack(); } }
        else {
            self.age = 0; self.tongue = if slur { 0.0 } else { 1.0 };
            if !slur { self.breath = 0.0; self.half = Half::new(); self.hp = [0.0; 4]; self.air.hush(); self.delay.iter_mut().for_each(|x| *x = 0.0); self.last = Default::default(); (self.x, self.v) = (0.0, 0.0); self.dying = 0; (self.due, self.sent, self.wall, self.ahead, self.most, self.calm) = ((AWAY * self.rate) as f32, 0.0, [0.0; 3], [0.0; 1024], 0.0, 1.0); }
        }
        if !slur { if !sounds { self.begins = true; self.loud_now = self.loud; } self.f_now = self.f as f32; (self.lips_now, self.flow_now, self.crest_now, self.long_now) = (self.lips, self.flow, self.crest, self.long); }
        self.on = true;
    }
    /// A note let go before the tongue has made way for it still begins, and ends at once.
    pub fn off(&mut self) { self.on = false; }
    /// The tongue leaves the reed.
    fn attack(&mut self) { self.age = 0; self.tongue = 1.0; self.breath *= 0.25; self.gate = 0.0; }

    #[inline]
    fn step(&mut self) -> f32 {
        let dt = 1.0 / self.rate as f32;
        if self.closing > 0 { self.closing -= 1; self.gate = (self.gate - dt / TONGUE).max(0.0); if self.closing == 0 { if let Some((midi, velocity)) = self.next_note.take() { let held = self.on; self.start(midi, velocity, false); self.on = held; } } } else { self.gate = (self.gate + dt / 0.006).min(1.0); }
        let p = &self.plan;
        self.age = self.age.saturating_add(1);
        let t = self.age as f32 * dt;
        let rise = if self.on { p.start as f32 * (1.3 - 0.7 * self.loud) } else { 0.022 };
        self.phase += self.vibrato_hz * dt; if self.phase > 1.0 { self.phase -= 1.0; }
        let sway = self.vibrato * ((t - 0.25) / 0.4).clamp(0.0, 1.0) * (self.phase * TAU as f32).sin_s();
        let goal = if self.on { self.target * (1.0 + sway * 0.10) } else { 0.0 };
        self.breath += (goal - self.breath) * (dt / rise).min(1.0);
        let glide = dt / self.slur[2]; self.loud_now += (self.loud - self.loud_now) * dt / 0.004; self.f_now += (self.f as f32 - self.f_now) * glide; self.lips_now += (self.lips - self.lips_now) * glide; self.crest_now += (self.crest - self.crest_now) * glide; self.long_now += (self.long - self.long_now) * dt / 0.012; self.flow_now += (self.flow - self.flow_now) * glide;
        self.lead *= 1.0 - dt / self.slur[1]; self.puff *= 1.0 - dt / 0.03; self.turn += self.f_now * self.ratio as f32 * dt; self.turn -= self.turn.floor();
        if self.dying > 0 { self.dying -= 1; self.air.quieten(self.place, 1.0 - dt / self.slur[4]); }
        if self.sharing > 0 { self.sharing -= 1; let (from, a, b, part) = self.share; self.air.share(from, a, self.place, b, part); }
        let white = self.rng.next_bipolar();
        self.noise[0] += (white - self.noise[0]) * 0.25;
        self.noise[1] += (self.noise[0] - self.noise[1]) * 0.03;
        let hiss = self.noise[0] - self.noise[1];
        self.noise[2] += (white - self.noise[2]) * 0.0004;
        self.tongue *= 1.0 - dt / if p.way == Way::Lips { 0.045 } else { 0.018 };
        match p.way {
            Way::Reed => {
                let gamma = self.breath * (1.0 + p.noise as f32 * hiss * (1.0 + 4.0 * self.tongue) + self.noise[2] * 0.6);
                // A push at the pitch of the note leads the attack, or it would start in another register now and then.
                let gamma = gamma + (0.8 * self.tongue + self.lead) * self.breath * (t * (self.f * self.ratio * TAU) as f32).sin_s();
                let a = self.air.at_once + 0.3;
                // The tongue lies on the reed at first.
                let open = (1.0 + self.x).max(0.0);
                let zeta = p.zeta as f32 * (0.8 + 0.4 * self.force) * if self.closing > 0 { self.gate * self.gate * (3.0 - 2.0 * self.gate) } else { self.gate };
                let e = gamma - self.air.coming;
                let b = a * zeta * open;
                let s = 0.5 * ((b * b + 4.0 * e.abs()).sqrt() - b);
                let delta = s * s * e.signum();
                let flow = zeta * open * s * e.signum();
                let (_, out) = self.air.process(flow);
                let w = (TAU * p.reed_hz) as f32 * dt;
                let push = -delta - self.x - self.v / p.reed_q as f32;
                self.v += w * push; self.x += w * self.v;
                // Against the mouthpiece it stops.
                if self.x < -1.05 { self.x = -1.05; self.v *= -0.1; }
                out * (0.25 + 0.75 * self.loud_now)
            }
            Way::Jet => {
                let blow = self.breath * (1.0 + self.puff) * (0.75 + 0.35 * self.force) * (1.0 + 0.03 * self.noise[2] * 20.0);
                // The jet takes half a period across the mouth and then blows outside where it went in, so it feeds the lowest mode and
                // works against the second. Blown harder it is there sooner.
                let lag = (0.5 / (self.f_now * self.ratio as f32) * self.rate as f32 / (0.9 + 0.2 * blow) * self.lips / 0.84).clamp(2.0, 8000.0);
                // It cannot follow quick turns, and that lag is part of its travel.
                let corner = self.f_now * self.ratio as f32 * (1.6 + 1.6 * self.force);
                let k = 1.0 - (-TAU as f32 * corner * dt).exp_s();
                let late = 2.0 * (self.f_now * self.ratio as f32 / corner).atan_s() / (TAU as f32 * self.f_now * self.ratio as f32) * self.rate as f32;
                let lag = (lag - late).max(2.0);
                let whole = lag as usize; let part = lag - whole as f32;
                let at = |d: usize| self.delay[self.pos.wrapping_sub(d) & 8191];
                let eta = at(whole) + (at(whole + 1) - at(whole)) * part;
                let eta = eta + p.noise as f32 * hiss * (4.0 + 6.0 * self.tongue);
                self.last[1] += (eta - self.last[1]) * k; self.last[2] += (self.last[1] - self.last[2]) * k; let eta = self.last[2];
                let [soft, hard, off] = self.edge;
                let drive = soft + hard * self.force + 0.8 * self.tongue + self.lead;
                let jet = (drive * eta * 1.6 + off).tanh_s() * blow;
                // The jet pushes the air in the mouth hole back and forth.
                let push = -jet;
                let c = self.air.coming;
                let v = self.air.process(self.kick * (1.5 * push - 0.5 * c * c.abs().min(3.0)));
                self.delay[self.pos & 8191] = v.0; self.pos = self.pos.wrapping_add(1);
                // The air swallows and scatters what is far above the cutoff of the holes.
                let k = 1.0 - (-TAU as f32 * 2.0 * p.cutoff.min(4500.0) as f32 * dt).exp_s();
                self.hp[2] += (v.1 + hiss * p.noise as f32 * blow * 0.5 - self.hp[2]) * k; self.hp[3] += (self.hp[2] - self.hp[3]) * k;
                self.hp[3] * (0.35 + 0.65 * self.loud_now)
            }
            Way::Lips => {
                let pm = self.breath * (1.0 + p.noise as f32 * hiss + self.noise[2] * 0.5);
                let a = self.air.at_once + 0.3;
                let open = (LIPS + self.x).max(0.0);
                let zeta = self.flow_now;
                let e = pm - self.air.coming;
                let b = a * zeta * open;
                let s = 0.5 * ((b * b + 4.0 * e.abs()).sqrt() - b);
                let flow = zeta * open * s * e.signum();
                let delta = s * s * e.signum();
                let (here, _) = self.air.process(flow);
                // Lips that the breath blows open; they buzz a little below the note.
                let w = TAU as f32 * self.f_now * self.ratio as f32 * self.lips_now * (1.0 + sway * 0.004 - 0.02 * self.tongue) * dt;
                let push = delta - self.x - self.v / p.reed_q as f32;
                // The player buzzes the note before the tube answers.
                let push = push + self.lead * pm * (self.turn * TAU as f32).sin_s();
                let push = push + self.tongue * 0.9 * pm * (t * self.astray * self.f as f32 * self.ratio as f32 * TAU as f32).sin_s();
                self.v += w * push; self.x += w * self.v;
                let shut = -LIPS; if self.x < shut { self.x = shut + (self.x - shut) * 0.4; self.v *= 0.92; }
                // Who blows louder holds the lips tighter too. So they swing as they do in a soft note, and only the pressure is higher: all above is in
                // units of the pressure that shuts the lips.
                let pressure = (1.8 * (self.loud_now - 0.95)).exp2_s();
                // The wave that runs down the tube. Its crests are faster than its troughs, so a loud wave arrives with a steep front, which is what makes
                // loud brass bright. A front takes in what it overtakes. The wave is known 2 ms before it is sent, so that what follows can look ahead.
                let wave = 0.5 * (here + flow);
                let (steep, most, wall) = front(self.kind);
                // While one note goes over into the next the two waves pile up for a moment. The front gets no steeper than in a lasting note.
                let rise = wave - self.ahead[self.pos.wrapping_sub(1) & 1023]; self.ahead[self.pos & 1023] = wave; let wave = self.ahead[self.pos.wrapping_sub((AHEAD * self.rate) as usize) & 1023];
                self.most = (self.most * (1.0 - dt / 0.1)).max(rise); let may = if self.kind == Trombone { 0.82 } else { 0.85 } * self.crest_now * self.breath * dt;
                self.calm += ((may / self.most.max(1e-9)).min(1.0) - self.calm) * dt / 0.0004;
                // It grows with the pressure and with the way the wave runs. Once it has become a shock it only loses height.
                let steep = if self.plain { 0.0 } else { (steep * self.long_now * pressure).min(most * 2.2 / self.breath.max(1.0)) * self.calm * self.rate as f32 };
                let away = (AWAY * self.rate) as f32; let last = self.due - 1.0; self.due = (away - wave * steep).clamp(2.0, 2.0 * away);
                if self.due > last {
                    let per = (wave - self.sent) / (self.due - last);
                    let mut at = last.floor() + 1.0;
                    if self.falls { let i = self.pos.wrapping_add(at as usize); let (old, new) = (self.delay[i.wrapping_sub(1) & 8191], self.sent + per * (at - last)); self.delay[i & 8191] = new + (old - new) * (last - last.floor()); at += 1.0; }
                    while at <= self.due { self.delay[self.pos.wrapping_add(at as usize) & 8191] = self.sent + per * (at - last); at += 1.0; }
                }
                self.falls = self.due <= last || self.falls && self.due.floor() == last.floor();
                self.sent = wave;
                let mut y = self.delay[self.pos & 8191];
                let k = 1.0 - (-TAU as f32 * wall * dt).exp_s();
                for w in &mut self.wall { *w += (y - *w) * k; y = *w; }
                self.pos = self.pos.wrapping_add(1);
                // The bell lets the high part out.
                let k = 1.0 - (-TAU as f32 * p.cutoff as f32 * dt).exp_s();
                self.hp[0] += (y - self.hp[0]) * k;
                let high = y - self.hp[0];
                self.hp[1] += (high - self.hp[1]) * (1.0 - (-TAU as f32 * 9000.0 * dt).exp_s());
                // Stopped by the tongue, the sound dies away smoothly.
                let held = if self.closing > 0 { 0.5 - 0.5 * (0.5 * TAU as f32 * self.closing as f32 / (TONGUE * self.rate as f32)).cos_s() } else { 1.0 };
                self.hp[1] * 0.6 * pressure * held
            }
        }
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        let (a, b) = (self.step(), self.step());
        // A note that needs more breath gets it only as the louder one before it fades, over some periods.
        let slow = if self.level > self.now_level { (self.f as f32 / (2.0 * 0.5 * self.rate as f32)).min(0.002) } else { 0.002 };
        self.now_level += (self.level - self.now_level) * slow;
        let y = self.half.next([a, a], [b, b])[0] * self.now_level;
        // What still rang when a new note began goes on as it was moving and comes to rest within some ms.
        if self.begins { self.begins = false; let turn = self.was[0] - self.was[1]; self.gap = [self.was[0] + turn - y, turn]; }
        else { let k = 2.0 / (0.002 * self.rate as f32); self.gap[1] -= k * (2.0 * self.gap[1] + k * self.gap[0]); self.gap[0] += self.gap[1]; }
        let y = y + self.gap[0]; self.was = [y, self.was[0]];
        y
    }
    pub fn info(&self) -> String { let t = &self.table[self.now]; format!("{} at {} ratio {:.3?} lips {:.2} breath {}-{}", if t.good { "good" } else { "POOR" }, t.at, t.ratio, t.lips, t.low, t.high) }
}
pub fn parse(s: &str) -> Kind { [Clarinet, AltoSax, TenorSax, Oboe, Bassoon, Flute, Piccolo, Recorder, Shakuhachi, PanFlute, Trumpet, Trombone, Horn, Tuba, Pipe, StoppedPipe].into_iter().find(|k| format!("{k:?}") == s).expect("no such instrument") }
/// Attacks of a reed that are tried for each way to blow, beyond those of every wind instrument.
const REEDS: u32 = 24;
/// The time in which the tongue stops a note, in s.
const TONGUE: f32 = 0.002;
/// What `probe_slur scan` found best, see `Wind::slur`.
fn way_to_slur(k: Kind) -> [f32; 5] {
    match (plan(k).way, k) {
        (_, Trombone) => [0.35, 0.04, 0.002, 0.006, 0.004],
        (_, Trumpet) => [0.33, 0.025, 0.003, 0.006, 0.0034],
        (_, Tuba) => [0.4, 0.08, 0.003, 0.006, 0.004],
        (Way::Lips, _) => [0.4, 0.03, 0.003, 0.006, 0.004],
        (_, Clarinet) => [0.96, 0.03, 0.004, 0.004, 0.016],
        (_, TenorSax) => [0.5, 0.04, 0.004, 0.0036, 0.02],
        (_, Bassoon) => [0.5, 0.06, 0.004, 0.0036, 0.008],
        (_, AltoSax) => [0.6, 0.04, 0.004, 0.006, 0.006],
        (Way::Reed, _) => [0.5, 0.04, 0.004, 0.0036, 0.02],
        // The mouthpiece of a recorder is fixed, so its player has only the breath. With free lips the jet can be made to swing much more.
        (_, Recorder) => [12.0, 0.05, 0.001, 0.003, 0.02],
        (_, PanFlute) => [2.0, 0.05, 0.004, 0.006, 1.0],
        _ => [25.0, 0.05, 0.001, 0.006, 0.02],
    }
}

/// How long a wave without pressure takes through the tube, and how long before it is sent it is known, in s: together the 7 ms by which brass sounds late.
const AWAY: f64 = 0.005;
const AHEAD: f64 = 0.002;
/// How much earlier the crest of a loud wave arrives at the bell of the open tube, in s per unit of pressure; how much at most in the loudest note; and above which pitch
/// the wall takes sound away, in Hz.
fn front(k: Kind) -> (f32, f32, f32) { match k { Trumpet => (1.42e-3, 1.58e-3, 2400.0), Trombone => (3.8e-3, 3.6e-3, 900.0), Horn => (5.1e-3, 4.0e-3, 1400.0), _ => (7.5e-3, 2.9e-3, 1450.0) } }
