//! The air in a tube: from its shape to the modes that a reed, lips or a jet feel at its end.
//!
//! The input impedance comes from the transfer matrices of short cylinders with viscous and thermal losses. Every peak becomes one
//! mode, a resonator with one pole pair, so that the tube can be solved in the same sample as what drives it.
use crate::same::Same;
use plucked_string_core::simd::F32x4;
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

#[derive(Copy, Clone, Debug, Default)]
pub struct Mode { pub hz: f64, pub q: f64, pub peak: f64, pub out: f64 }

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

pub const LANES: usize = 6;

/// Up to 24 modes. `coming` is their sum without a new flow, `at_once` what one unit of flow adds in the same sample.
#[derive(Clone)]
pub struct Air {
    gain: [[f32; 4]; LANES],
    /// What a mode loses, 1 - r², and its stiffness, 1 - 2r cos w + r². The usual factors 2r cos w and -r² lie so close to 2 and -1 for a low
    /// mode that f32 cannot take the small steps of a slur: one moves, the other does not, and the mode blows up.
    loss: [[f32; 4]; LANES], stiff: [[f32; 4]; LANES], out: [[f32; 4]; LANES],
    y1: [[f32; 4]; LANES], ahead: [[f32; 4]; LANES], step: [[[f32; 4]; LANES]; 4], goal: [[[f32; 4]; LANES]; 4], left: u32,
    pub coming: f32, pub at_once: f32, drive: f32,
}

impl Air {
    pub fn new() -> Self {
        let (z, one) = ([[0.0; 4]; LANES], [[1.0; 4]; LANES]);
        Self { gain: z, loss: one, stiff: one, out: z, y1: z, ahead: z, step: [z; 4], goal: [z; 4], left: 0, coming: 0.0, at_once: 0.0, drive: 0.0 }
    }
    pub fn hush(&mut self) { let z = [[0.0; 4]; LANES]; (self.y1, self.ahead, self.coming, self.drive) = (z, z, 0.0, 0.0); }
    /// Lets all modes but `but` die within a few ms, so that this one can take over.
    pub fn quieten(&mut self, but: usize, keep: f32) {
        let k = F32x4::splat(keep);
        for l in 0..LANES { for s in [&mut self.y1[l], &mut self.ahead[l]] {
            let stays = s[but % 4]; *s = (F32x4::load(s) * k).to_array(); if l == but / 4 { s[but % 4] = stays; }
        } }
        self.coming = self.ahead.as_flattened().iter().sum();
    }
    /// Gives mode `to` the part `share` of what rings in mode `from`, at its own pitch. Of both, sine and cosine of the step in a sample.
    #[inline]
    pub fn share(&mut self, from: usize, (s, c): (f32, f32), to: usize, (s2, c2): (f32, f32), share: f32) {
        let (y, next) = (self.y1[from / 4][from % 4], self.ahead[from / 4][from % 4]);
        let (u, p) = (share * y, share * (y * c - next) / s);
        let more = u * c2 - p * s2;
        self.y1[to / 4][to % 4] += u; self.ahead[to / 4][to % 4] += more; self.coming += more;
    }
    /// Moves to these modes within `samples`; `ratio` shifts all of them.
    pub fn tune(&mut self, modes: &[Mode], ratio: f64, rate: f64, samples: u32) {
        // A mode that is not there forgets everything at once: both are 1.
        let mut to = [[[0.0f32; 4]; LANES], [[1.0; 4]; LANES], [[1.0; 4]; LANES], [[0.0; 4]; LANES]];
        for i in 0..4 * LANES {
            let (l, k) = (i / 4, i % 4);
            let m = modes.get(i).copied().unwrap_or_default();
            let hz = m.hz * ratio;
            if m.hz <= 0.0 || hz > 0.45 * rate { continue; }
            let x = 0.5 * PI * hz / (m.q * rate);
            let r = (1.0 - x) / (1.0 + x);
            to[0][l][k] = (0.5 * (1.0 - r * r) * m.peak) as f32;
            let (gone, half) = (2.0 * x / (1.0 + x), (PI * hz / rate).sin_s());
            to[1][l][k] = (gone * (1.0 + r)) as f32;
            to[2][l][k] = (gone * gone + 4.0 * r * half * half) as f32;
            to[3][l][k] = m.out as f32;
        }
        if samples == 0 {
            (self.gain, self.loss, self.stiff, self.out) = (to[0], to[1], to[2], to[3]);
            self.left = 0;
        } else {
            for (n, now) in [&self.gain, &self.loss, &self.stiff, &self.out].into_iter().enumerate() {
                for l in 0..LANES { for k in 0..4 { self.step[n][l][k] = (to[n][l][k] - now[l][k]) / samples as f32; } }
            }
            (self.left, self.goal) = (samples, to);
        }
        self.at_once = self.gain.as_flattened().iter().sum();
    }
    /// Takes the flow that was found with `coming` and `at_once`; returns the pressure here and what leaves at the far end.
    #[inline(always)]
    pub fn process(&mut self, flow: f32) -> (f32, f32) {
        if self.left > 0 {
            self.left -= 1;
            for l in 0..LANES { for k in 0..4 {
                self.gain[l][k] += self.step[0][l][k]; self.loss[l][k] += self.step[1][l][k];
                self.stiff[l][k] += self.step[2][l][k]; self.out[l][k] += self.step[3][l][k];
            } }
            // The sum of many small steps is not the goal, and a pole this close to the circle must not be off.
            if self.left == 0 { [self.gain, self.loss, self.stiff, self.out] = self.goal; }
            self.at_once = self.gain.as_flattened().iter().sum();
        }
        let (now, before) = (F32x4::splat(flow), F32x4::splat(self.drive));
        let zero = F32x4::splat(0.0);
        let (mut coming, mut here, mut out) = (zero, zero, zero);
        for l in 0..LANES {
            let g = F32x4::load(&self.gain[l]);
            let y = F32x4::load(&self.ahead[l]).add_mul(g, now).sanitize();
            let moved = y - F32x4::load(&self.y1[l]);
            let ahead = y + (moved - F32x4::load(&self.loss[l]) * moved) - F32x4::load(&self.stiff[l]) * y - g * before;
            here = here + y;
            out = out.add_mul(F32x4::load(&self.out[l]), y);
            coming = coming + ahead;
            self.y1[l] = y.to_array();
            self.ahead[l] = ahead.to_array();
        }
        self.coming = coming.sum();
        self.drive = flow;
        (here.sum(), out.sum())
    }
}

/// A cone in short steps.
pub fn cone(shape: &mut Shape, length: f64, from: f64, to: f64) {
    let n = ((length / 0.01).ceil() as usize).max(1);
    for i in 0..n { let t = (i as f64 + 0.5) / n as f64; shape.push((length / n as f64, from + (to - from) * t)); }
}
