//! From the shape of a tube to its modes. Only the build script and the tools do this: it takes some ms for each note.
//!
//! The input impedance comes from the transfer matrices of short cylinders with viscous and thermal losses. Every peak becomes one mode.
use crate::{kinds::{Kind::*, *}, same::Same};
use std::f64::consts::{PI, TAU};

pub const C: f64 = 346.0;
pub const RHO: f64 = 1.18;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Cx(pub f64, pub f64);
impl std::ops::Add for Cx { type Output = Cx; fn add(self, o: Cx) -> Cx { Cx(self.0 + o.0, self.1 + o.1) } }
impl std::ops::Mul for Cx { type Output = Cx; fn mul(self, o: Cx) -> Cx { Cx(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0) } }
impl std::ops::Div for Cx { type Output = Cx; fn div(self, o: Cx) -> Cx { let d = o.0 * o.0 + o.1 * o.1; Cx((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d) } }
impl Cx { pub fn abs(self) -> f64 { (self.0 * self.0 + self.1 * self.1).sqrt() } }

/// Pieces of the tube from the player to the open end: length and radius in m.
pub type Shape = Vec<(f64, f64)>;

pub struct End {
    /// Above this frequency the open holes or the bell let the waves out instead of sending them back.
    pub cutoff_hz: f64,
}

/// Pressure over flow at the entrance, and flow at the far end for a pressure of one at the entrance. In units of the entrance's
/// characteristic impedance.
pub fn impedance(shape: &Shape, end: &End, f: f64) -> (Cx, Cx) {
    let w = TAU * f;
    let zc = |r: f64| RHO * C / (PI * r * r);
    let last = shape.last().unwrap().1;
    let x = f / end.cutoff_hz;
    // An open end: a little mass, and sound that leaves.
    let mass = w / C * 0.61 * last / (1.0 + x * x);
    let mut p = Cx(zc(last) * x.powi(4) / (1.0 + x.powi(4)), zc(last) * mass);
    let mut u = Cx(1.0, 0.0);
    for (length, r) in shape.iter().rev() {
        let loss = 3.0e-5 * f.sqrt() / r;
        let g = Cx(loss * length, (w / C + loss) * length);
        let (sh, ch) = ((g.0).sinh_s(), (g.0).cosh_s());
        let (s, c) = g.1.sin_cos_s();
        let (cosh, sinh) = (Cx(ch * c, sh * s), Cx(sh * c, ch * s));
        let z = zc(*r);
        (p, u) = (cosh * p + sinh * Cx(z, 0.0) * u, sinh * Cx(1.0 / z, 0.0) * p + cosh * u);
    }
    let z0 = zc(shape[0].1);
    (p / u * Cx(1.0 / z0, 0.0), Cx(z0, 0.0) / p)
}

/// The peaks of the impedance (or of its inverse, for a tube that is open at the player's end too).
pub fn modes(shape: &Shape, end: &End, open: bool, top: f64, count: usize) -> Vec<Mode> {
    let value = |f: f64| { let z = impedance(shape, end, f).0; if open { Cx(1.0, 0.0) / z } else { z } };
    let length: f64 = shape.iter().map(|s| s.0).sum();
    let step = (C / length / 80.0).clamp(1.0, 12.0);
    let mut out = vec![];
    let (mut a, mut b) = (value(step).abs(), value(2.0 * step).abs());
    let mut f = 3.0 * step;
    while f < top && out.len() < count {
        let c = value(f).abs();
        if b > a && b >= c {
            // Golden section, then the width from the slope of the phase.
            let (mut lo, mut hi) = (f - 2.0 * step, f);
            for _ in 0..28 { let (m, n) = (lo + 0.382 * (hi - lo), lo + 0.618 * (hi - lo)); if value(m).abs() > value(n).abs() { hi = n } else { lo = m } }
            let hz = 0.5 * (lo + hi);
            let peak = value(hz);
            let d = hz * 1e-3;
            let phase = |v: Cx| v.1.atan2_s(v.0);
            let slope = (phase(value(hz - d)) - phase(value(hz + d))) / (2.0 * d);
            let flow = impedance(shape, end, hz).1;
            // The sign of the far end against this one.
            let sign = if out.len() % 2 == 0 { 1.0 } else { -1.0 };
            out.push(Mode { hz, q: (0.5 * hz * slope).clamp(1.5, 400.0), peak: peak.0.max(0.0), out: sign * flow.abs() });
        }
        (a, b) = (b, c);
        f += step;
    }
    out
}

/// A cone in short steps.
pub fn cone(shape: &mut Shape, length: f64, from: f64, to: f64) {
    let n = ((length / 0.01).ceil() as usize).max(1);
    for i in 0..n { let t = (i as f64 + 0.5) / n as f64; shape.push((length / n as f64, from + (to - from) * t)); }
}

/// The modes for one note and which of them carries it. The tube is as long as the note needs.
pub fn tube(k: Kind, midi: f64) -> (Vec<Mode>, usize) {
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
            // A clarinet goes on with the fifth partial above the twelfth, a saxophone with the third, and an oboe too, from C#6 up.
            let at = if midi < p.second { 0 } else if k == Clarinet && midi > 83.5 || k == AltoSax && midi > 77.5 || k == Oboe && midi > 84.5 { 2 } else { 1 };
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
