//! B: a sum of modes with exact decay. All frets share one scalar auxiliary variable, so the contact needs one division.
use crate::*;

const M: usize = 256;

#[derive(Clone)]
pub struct Modal {
    pub modes: usize,
    q: [Box<[f32; M]>; 2],
    q1: [Box<[f32; M]>; 2],
    c1: Box<[f32; M]>,
    c2: Box<[f32; M]>,
    pluck: Box<[f32; M]>,
    bridge: Box<[f32; M]>,
    pickup: Box<[f32; M]>,
    r: Box<[f32; M]>,
    shape: Vec<[f32; M]>,
    clearance: [f32; MAX_FRETS],
    depth1: [f32; MAX_FRETS],
    psi: f32,
    drive: f32,
    pub contacts: u32,
}

#[inline(always)]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut s = [0.0f32; 8];
    for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) { for i in 0..8 { s[i] += a[i] * b[i]; } }
    s.iter().sum()
}

impl Modal {
    pub fn new(s: &StringSpec, fs: f64, fret_count: usize, max_hz: f64) -> Self {
        use std::f64::consts::PI;
        let z = || Box::new([0.0f32; M]);
        let mut modes = 0;
        while modes < M && s.partial(modes + 1) < max_hz { modes += 1; }
        let modes = (modes + 7) / 8 * 8;
        let mut me = Self {
            modes, q: [z(), z()], q1: [z(), z()], c1: z(), c2: z(), pluck: z(), bridge: z(), pickup: z(), r: z(),
            shape: vec![[0.0; M]; fret_count], clearance: [0.0; MAX_FRETS], depth1: [-1.0; MAX_FRETS], psi: 0.0,
            drive: (2.0 / (s.mass_per_m * s.length) / (fs * fs)) as f32, contacts: 0,
        };
        let fr = frets(fret_count);
        let tension = s.mass_per_m * s.c() * s.c();
        for i in 0..modes {
            let m = i + 1;
            let f = s.partial(m);
            let r = (-s.sigma(f) / fs).exp();
            me.c1[i] = (2.0 * r * (2.0 * PI * f / fs).cos()) as f32;
            me.c2[i] = (-r * r) as f32;
            let at = |x: f64| (m as f64 * PI * x).sin() as f32;
            me.pluck[i] = at(PLUCK_AT);
            me.pickup[i] = at(0.10);
            me.bridge[i] = (tension * m as f64 * PI / s.length) as f32;
            for k in 0..fret_count { me.shape[k][i] = at(fr[k].0); }
        }
        for k in 0..fret_count { me.clearance[k] = fr[k].1 as f32; }
        me
    }

    pub fn process(&mut self, force: &[f32], out: &mut [f32]) {
        let m = self.modes;
        let k = FRET_STIFFNESS as f32;
        for (f, o) in force.iter().zip(out.iter_mut()) {
            // Depth at the frets now, and the gradient of the shared variable.
            let mut depth = [0.0f32; MAX_FRETS];
            let mut sum = 0.0f32;
            for j in 0..self.shape.len() {
                depth[j] = -(dot(&self.shape[j][..m], &self.q[0][..m]) + self.clearance[j]);
                let d = depth[j].max(0.0);
                sum += d * d;
            }
            for p in 0..2 {
                let drive = f * self.drive * if p == 0 { 1.0 } else { 0.4 };
                let (q, q1) = (&mut self.q[p][..m], &mut self.q1[p][..m]);
                let (c1, c2, pl) = (&self.c1[..m], &self.c2[..m], &self.pluck[..m]);
                for i in 0..m {
                    let next = c1[i] * q[i] + c2[i] * q1[i] + drive * pl[i];
                    q1[i] = q[i];
                    q[i] = next;
                }
            }
            if sum > 0.0 {
                self.contacts += 1;
                let scale = k / (k * sum).sqrt();
                self.r[..m].fill(0.0);
                let mut g0 = 0.0f32;
                for j in 0..self.shape.len() {
                    if depth[j] <= 0.0 { continue; }
                    let g = scale * depth[j];
                    let sh = &self.shape[j][..m];
                    let next = -(dot(sh, &self.q[0][..m]) + self.clearance[j]);
                    g0 += g * (next - self.depth1[j]);
                    for (r, s) in self.r[..m].iter_mut().zip(sh) { *r += g * s; }
                }
                let s = self.drive * dot(&self.r[..m], &self.r[..m]);
                // Not cut at zero: that would break the balance of energy.
                let psi = (self.psi * (1.0 - 0.25 * s) + 0.5 * g0) / (1.0 + 0.25 * s);
                let push = 0.5 * (psi + self.psi) * self.drive;
                self.psi = psi;
                for (q, r) in self.q[0][..m].iter_mut().zip(&self.r[..m]) { *q += push * r; }
            } else {
                self.psi = 0.0;
            }
            self.depth1 = depth;
            *o = dot(&self.bridge[..m], &self.q[0][..m]);
            core::hint::black_box(dot(&self.pickup[..m], &self.q[0][..m]) + dot(&self.pickup[..m], &self.q[1][..m]));
        }
    }
}
