//! A: velocity waves in one loop per polarisation. A point at distance p from the bridge (the middle of the loop) is passed twice, so a fret reads two
//! slots of the loop and adds its force to both. The contact is a one-sided spring solved in closed form with a discrete gradient:
//! what the string loses is exactly what the spring stores, at any stiffness.
use crate::*;

const LEN: usize = 4096;
const MASK: usize = LEN - 1;
const CHUNK: usize = 4;
pub const STAGES: usize = 6;

#[derive(Clone, Copy, Default)]
struct Fret { out: usize, back: usize, clearance: f32, u: f32 }

#[derive(Clone)]
pub struct Waveguide {
    y: Box<[f32; LEN]>,
    x: Box<[f32; LEN]>,
    n: usize,
    pub delay: f64,
    di: usize,
    lag: [f32; 4],
    pub g: f32,
    pub lp: f32,
    pub ap: f32,
    lp_s: [f32; 2],
    ap_s: [[f32; 2]; STAGES],
    frets: [Fret; MAX_FRETS],
    fret_count: usize,
    pluck: (usize, usize),
    pickup: (usize, usize),
    bridge: usize,
    half_admittance: f32,
    dt: f32,
    leak: f32,
    pub contacts: u32,
}

/// Phase lag of one allpass (a + z^-1) / (1 + a z^-1) and of the one-pole lowpass.
fn ap_lag(a: f64, w: f64) -> f64 { w - 2.0 * (a * w.sin()).atan2(1.0 + a * w.cos()) }
fn lp_lag(a: f64, w: f64) -> f64 { (a * w.sin()).atan2(1.0 - a * w.cos()) }

impl Waveguide {
    pub fn new(s: &StringSpec, fs: f64, fret_count: usize) -> Self {
        use std::f64::consts::PI;
        let w = |f: f64| 2.0 * PI * f / fs;
        // The loss: the gain of one round trip fits exp(-sigma / f0) at the fundamental and at 2.5 kHz.
        let want = |f: f64| (-s.sigma(f) / s.f0).exp();
        let mag = |a: f64, f: f64| (1.0 - a) / (1.0 - 2.0 * a * w(f).cos() + a * a).sqrt();
        let (mut lo, mut hi) = (0.0, 0.95);
        for _ in 0..50 {
            let a = 0.5 * (lo + hi);
            if mag(a, 2500.0) / mag(a, s.f0) > want(2500.0) / want(s.f0) { lo = a } else { hi = a }
        }
        let lp = 0.5 * (lo + hi);
        // The stiffness: the coefficient of the allpasses with the smallest error of the partials up to 4 kHz.
        let mut best = (f64::MAX, 0.0, 0.0);
        for i in 0..900 {
            let ap = -(i as f64) / 1000.0;
            let lag = |f: f64| STAGES as f64 * ap_lag(ap, w(f)) + lp_lag(lp, w(f));
            let delay = (2.0 * PI - lag(s.f0)) / w(s.f0);
            if delay < 8.0 { break; }
            let (mut e, mut m) = (0.0, 1);
            while s.partial(m) < 4000.0 {
                let f = s.partial(m);
                let err = (delay * w(f) + lag(f)) / (2.0 * PI * m as f64) - 1.0;
                e += err * err; m += 1;
            }
            if e < best.0 { best = (e, ap, delay); }
        }
        let (_, ap, delay) = best;
        let di = delay.floor() as usize - 1;
        let d = (delay - di as f64) as f32; // 1..2
        let lag = [
            -(d - 1.0) * (d - 2.0) * (d - 3.0) / 6.0,
            d * (d - 2.0) * (d - 3.0) / 2.0,
            -d * (d - 1.0) * (d - 3.0) / 2.0,
            d * (d - 1.0) * (d - 2.0) / 6.0,
        ];
        // The filters sit at the nut and the bridge is the middle of the loop. So the lag of the filters shortens the string at the
        // nut, and everything near the bridge (pluck, pickups, high frets) is at its true distance.
        let (middle, period) = (delay / 2.0, fs / s.f0);
        let tap = |part: f64| {
            let p = (part * period / 2.0).min(middle - 5.0);
            ((middle - p).round() as usize, (middle + p).round() as usize)
        };
        let mut fr = [Fret::default(); MAX_FRETS];
        for (f, (at, h)) in fr.iter_mut().zip(frets(fret_count)) {
            if h > 0.0 { let t = tap(at); *f = Fret { out: t.0, back: t.1, clearance: h as f32, u: 0.0 }; }
        }
        Self {
            y: Box::new([0.0; LEN]), x: Box::new([0.0; LEN]), n: 0, delay, di, lag,
            g: (want(s.f0) / mag(lp, s.f0)) as f32, lp: lp as f32, ap: ap as f32,
            lp_s: [0.0; 2], ap_s: [[0.0; 2]; STAGES], frets: fr, fret_count,
            pluck: tap(PLUCK_AT), pickup: tap(0.10), bridge: middle.round() as usize,
            half_admittance: (0.5 / (s.mass_per_m * s.c())) as f32, dt: (1.0 / fs) as f32,
            leak: (1.0 - 2.0 * PI * 1.0 / fs) as f32, contacts: 0,
        }
    }

    pub fn lossless(mut self) -> Self {
        self.g = 1.0; self.lp = 0.0; self.ap = 0.0; self.leak = 1.0;
        self.lag = [0.0, 1.0, 0.0, 0.0];
        self
    }

    /// Energy in the loop and in the springs, in joules. Only for the lossless string, whose filters hold nothing but delay.
    pub fn energy(&self) -> f64 {
        let mut e = 0.0f64;
        for k in 1..=self.di + 1 { e += (self.y[self.n.wrapping_sub(k) & MASK] as f64).powi(2); }
        for s in &self.ap_s { e += (s[0] as f64).powi(2); }
        let spring: f64 = self.frets[..self.fret_count].iter().map(|f| {
            let d = (-(f.u + f.clearance)).max(0.0) as f64;
            0.5 * FRET_STIFFNESS * d * d
        }).sum();
        e * self.dt as f64 * 0.5 / self.half_admittance as f64 + spring
    }

    /// Force of a one-sided spring over one sample. `d0` is the depth before and `v` the velocity without the force.
    #[inline(always)]
    fn contact(d0: f32, v: f32, dt: f32, ha: f32) -> f32 {
        let k = FRET_STIFFNESS as f32;
        let free = -dt * v; // change of the depth without the force
        let c = 0.5 * dt * ha * k;
        if d0 >= 0.0 {
            let d = (free - 2.0 * c * d0) / (1.0 + c);
            if d0 + d >= 0.0 { return k * (d0 + 0.5 * d); }
            // leaves: d^2 - free d - c d0^2 = 0, the negative root
            let d = 0.5 * (free - (free * free + 4.0 * c * d0 * d0).sqrt());
            return if d < -1e-20 { -0.5 * k * d0 * d0 / d } else { 0.0 };
        }
        if d0 + free <= 0.0 { return 0.0; }
        // enters: (1 + c) d^2 + (2 c d0 - free) d + c d0^2 = 0, the larger root
        let b = 2.0 * c * d0 - free;
        let disc = (b * b - 4.0 * (1.0 + c) * c * d0 * d0).max(0.0);
        let d = 0.5 * (-b + disc.sqrt()) / (1.0 + c);
        let d1 = (d0 + d).max(0.0);
        if d > 1e-20 { 0.5 * k * d1 * d1 / d } else { 0.0 }
    }

    #[inline(always)]
    fn hit_frets(&mut self) {
        let (n, dt, ha) = (self.n, self.dt, self.half_admittance);
        for f in &mut self.frets[..self.fret_count] {
            let a = n.wrapping_sub(f.out) & MASK;
            let b = n.wrapping_sub(f.back) & MASK;
            if a + CHUNK <= LEN && b + CHUNK <= LEN {
                // Far from the string for the whole chunk: only follow its position.
                let (ya, yb) = (&self.y[a..a + CHUNK], &self.y[b..b + CHUNK]);
                let v = [ya[0] - yb[0], ya[1] - yb[1], ya[2] - yb[2], ya[3] - yb[3]];
                let reach = dt * (v[0].abs() + v[1].abs() + v[2].abs() + v[3].abs());
                if f.u - reach > -f.clearance {
                    f.u = f.u * self.leak + dt * (v[0] + v[1] + v[2] + v[3]);
                    continue;
                }
            }
            for i in 0..CHUNK {
                let (a, b) = ((a + i) & MASK, (b + i) & MASK);
                let v = self.y[a] - self.y[b];
                let force = Self::contact(-(f.u + f.clearance), v, dt, ha);
                let add = force * ha;
                self.y[a] += add;
                self.y[b] -= add;
                f.u += dt * (v + add);
                if force > 0.0 { self.contacts += 1; }
            }
        }
    }

    /// Writes the force at the bridge in newtons.
    pub fn process(&mut self, force: &[f32], out: &mut [f32]) {
        let z2 = 1.0 / self.half_admittance;
        for (fc, oc) in force.chunks_exact(CHUNK).zip(out.chunks_exact_mut(CHUNK)) {
            for (i, f) in fc.iter().enumerate() {
                let add = f * self.half_admittance;
                let (a, b) = ((self.n + i).wrapping_sub(self.pluck.0) & MASK, (self.n + i).wrapping_sub(self.pluck.1) & MASK);
                self.y[a] += add; self.y[b] -= add;
                self.x[a] += 0.4 * add; self.x[b] -= 0.4 * add;
            }
            self.hit_frets();
            for o in oc.iter_mut() {
                let r = self.n.wrapping_sub(self.di);
                let mut v = [0.0f32; 2];
                for (k, c) in self.lag.iter().enumerate() {
                    let i = r.wrapping_sub(k) & MASK;
                    v[0] += c * self.y[i];
                    v[1] += c * self.x[i];
                }
                for p in 0..2 {
                    self.lp_s[p] = (1.0 - self.lp) * v[p] + self.lp * self.lp_s[p];
                    v[p] = self.g * self.lp_s[p];
                }
                for s in &mut self.ap_s {
                    for p in 0..2 {
                        let y = self.ap * v[p] + s[p];
                        s[p] = v[p] - self.ap * y;
                        v[p] = y;
                    }
                }
                self.y[self.n & MASK] = v[0];
                self.x[self.n & MASK] = v[1];
                // The wave arrives with the sign of the slope at the bridge; the pickup reads the velocity at its place.
                *o = z2 * self.y[self.n.wrapping_sub(self.bridge) & MASK];
                let (a, b) = (self.n.wrapping_sub(self.pickup.0) & MASK, self.n.wrapping_sub(self.pickup.1) & MASK);
                core::hint::black_box(self.y[a] - self.y[b] + self.x[a] - self.x[b]);
                self.n = self.n.wrapping_add(1);
            }
        }
    }
}
