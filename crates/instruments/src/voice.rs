//! Four singers side by side: vocal folds that open and close, and the tube from there to the lips in short pieces of their own width.
//! The air through the folds is solved with the pressure that the tube sends back, so vowels and voice act on each other.
use crate::same::{Known, Same};
use crate::sine::Sine; use plucked_string_core::{math::Rng, simd::F32x4 as V}; use core::f32::consts::TAU;
/// Widths in cm2 from the folds to the lips, close to what magnetic resonance images of a singer show for a, o, u, i, e.
const SHAPES: [[f32; 16]; 5] = [
    [0.40, 0.25, 0.32, 1.00, 0.65, 0.27, 0.29, 0.42, 1.10, 2.10, 2.85, 4.10, 6.10, 6.00, 4.40, 4.80],
    [0.35, 0.30, 0.45, 1.20, 1.00, 0.60, 0.50, 0.70, 1.20, 2.60, 4.20, 5.60, 6.20, 4.80, 2.40, 1.70],
    [0.40, 0.35, 0.60, 2.60, 2.60, 4.20, 5.30, 4.30, 3.40, 2.90, 1.60, 0.60, 0.65, 2.30, 3.60, 0.60],
    [0.33, 0.35, 0.80, 2.80, 4.20, 5.20, 5.40, 4.60, 3.20, 1.60, 0.70, 0.28, 0.20, 0.25, 0.90, 1.60],
    [0.35, 0.30, 0.60, 2.00, 2.60, 2.90, 3.00, 2.60, 2.10, 1.60, 1.30, 1.40, 1.80, 2.30, 2.80, 3.00],
];
/// Enough for a low voice at 96 kHz.
const MOST: usize = 96;
/// At this rate the losses of one sample were set.
const SET_AT: f32 = 96000.0;
pub struct Singers { /** The logarithms of `SHAPES`. */ shapes: [[f32; 16]; 5], rate: f32, /** What is left after one sample at the folds and in the tube, and how quickly the lips, the hiss and the sound outside follow. */ rub: [f32; 2], quick: [f32; 4], /** One singer alone, for checks. */ pub only: Option<usize>, n: usize, right: [V; MOST], left: [V; MOST], k: [V; MOST], k_to: [V; MOST], area0: V, /** Where it glides to. */ area0_to: V, /** Where each singer is in the vibrato, in turns. */ rolls: V, lip: V, last: [V; 2], phase: [f32; 4], tune: [f32; 4], wander: [f32; 4], hz: f32, hz_to: f32, on: bool, breath: f32, loud: f32, t: f32, rng: [Rng; 4], /** Samples from one look at the slow changes to the next, and how loud a grain of noise is at this rate. */ every: u32, grain: f32, /** 1 for each singer. */ sings: V, sine: Sine, vowel: f32, clock: u32, pub vibrato: f32, deep: f32, count: usize, pan: [V; 2], noise: V, noise2: V, nose: [V; 2], air: [[f32; 3]; 2], pub breathy: f32, size: [f32; 4], flow: V, folds: Known }
impl Singers {
    pub fn new(out_rate: f32, high: bool, count: usize) -> Self {
        let z = V::splat(0.0); let rate = out_rate;
        // A tube of 14.6 cm or 17.4 cm, one sample for each piece.
        let n = ((if high { 0.146 } else { 0.174 }) / 352.0 * rate).round() as usize;
        let mut r = Rng::new(0x51_9e5);
        let pan = [0.75, -0.7, 0.3, -0.3]; let g = 0.5 / (count as f32).sqrt();
        let side = |s: f32| V::new([0, 1, 2, 3].map(|i| if i < count { g * (1.0 + if count > 1 { s * pan[i] } else { 0.0 }) } else { 0.0 }));
        let time = SET_AT / rate; let keep = |k: f32| k.powf_s(time); let quick = |k: f32| 1.0 - (1.0 - k).powf_s(time);
        // The lips hold the wave back by 1.5 samples of 96 kHz, and what they let out is proportional to that: this time has to stay, not the pole.
        Self { rate, shapes: SHAPES.map(|s| s.map(|x| x.ln_s())), rub: [0.985, keep(0.9985)], quick: [1.0 / (1.0 + 1.5 / time), quick(0.45), quick(0.08), keep(0.985)], only: None, n: n.min(MOST), right: [z; MOST], left: [z; MOST], k: [z; MOST], k_to: [z; MOST], area0: V::splat(0.4), area0_to: V::splat(0.4), rolls: z, lip: z, last: [z; 2], phase: [0.0, 0.31, 0.62, 0.83], tune: [0, 1, 2, 3].map(|i| if count > 1 { [4.0, -6.0, 9.0, -10.0][i] } else { 0.0 }), wander: [0.0; 4], hz: 0.0, hz_to: 220.0, on: false, breath: 0.0, loud: 0.5, t: 0.0, rng: [1, 2, 3, 4].map(|i| Rng::new(0x77 * i)), every: ((32.0 / time).round() as u32).max(1), grain: (1.0 / time).sqrt(), sings: V::new([0, 1, 2, 3].map(|i| if i < count { 1.0 } else { 0.0 })), sine: Sine::new(), vowel: 0.0, clock: 0, vibrato: 0.5, deep: 0.0, count, pan: [side(1.0), side(-1.0)], noise: z, noise2: z, nose: [z; 2], air: [[0.0; 3]; 2], breathy: 0.15, size: [0; 4].map(|_| if count > 1 { 0.12 * r.next_bipolar() } else { 0.0 }), flow: z, folds: Known::NOTHING }
    }
    /// `vowel`: 0 a, 1 o, 2 u, 3 i, 4 e, and between them.
    pub fn note(&mut self, midi: f32, vel: f32, vowel: f32, legato: bool) {
        self.hz_to = 440.0 * ((midi - 69.0) / 12.0).exp2_s(); if !legato || self.hz == 0.0 { self.hz = self.hz_to * 0.985; self.t = 0.0; self.rolls = V::splat(0.0); }
        self.t = self.t.min(0.3);
        self.loud = vel; self.vowel = vowel; self.on = true; self.shape(vowel, self.clock == 0);
    }
    /// The voice slides to another pitch.
    pub fn bend(&mut self, midi: f32) { self.hz_to = 440.0 * ((midi - 69.0) / 12.0).exp2_s(); }
    /// Another strength and vowel while a note lasts.
    pub fn swell(&mut self, vel: f32, vowel: f32) { self.loud = vel; if vowel != self.vowel { self.vowel = vowel; self.shape(vowel, false); } }
    pub fn hold(&mut self) { self.on = true; }
    pub fn off(&mut self) { self.on = false; }
    fn shape(&mut self, vowel: f32, now: bool) {
        let v = vowel.clamp(0.0, 4.0); let a = (v as usize).min(3); let t = v - a as f32;
        let area = |x: f32, l: usize| { let i = (x * 15.0).min(14.99); let (j, f) = (i as usize, i.fract()); let at = |j: usize| self.shapes[a][j] * (1.0 - t) + self.shapes[a + 1][j] * t;
            let mut s = at(j) + (at(j + 1) - at(j)) * f; s += self.size[l] * (x * 7.0 + l as f32 * 2.0).sin_s();
            // High notes with an open mouth: the first resonance follows the voice up.
            let open = ((self.hz_to - 380.0) / 500.0).clamp(0.0, 1.0); if x > 0.55 { s += open * 1.3 * (x - 0.55) / 0.45; }
            s.exp_s() };
        let mut p: [f32; 4] = core::array::from_fn(|l| area(0.0, l)); let area0 = V::new(p); let mut to = [V::splat(0.0); MOST];
        for (i, k) in to.iter_mut().enumerate().take(self.n - 1) { let q: [f32; 4] = core::array::from_fn(|l| area((i + 1) as f32 / (self.n - 1) as f32, l)); *k = (V::new(p) - V::new(q)) / (V::new(p) + V::new(q)); p = q; }
        self.area0_to = area0; self.k_to[..self.n - 1].copy_from_slice(&to[..self.n - 1]); if now { self.k = self.k_to; self.area0 = area0; }
    }
    fn step(&mut self) -> [f32; 2] {
        let dt = 1.0 / self.rate; self.t += dt;
        if self.clock % self.every == 0 { for i in 0..self.n { self.k[i] = self.k[i] + (self.k_to[i] - self.k[i]) * V::splat(0.012); } self.area0 = self.area0 + (self.area0_to - self.area0) * V::splat(0.012); self.hz += (self.hz_to - self.hz) * 0.018;
            for l in 0..4 { self.wander[l] += (self.rng[l].next_bipolar() - self.wander[l]) * 0.004; } }
        self.clock = self.clock.wrapping_add(1).max(1);
        let goal = if self.on { 0.35 + 0.9 * self.loud } else { 0.0 };
        self.breath += (goal - self.breath) * dt / if self.on { 0.045 } else { 0.06 };
        // The folds: open for a part of the period, longer in a soft voice, and shut faster than they open.
        let quotient = 0.72 - 0.26 * self.loud;
        // It comes late in a note, and hardly in a short one.
        self.deep += (self.vibrato * ((self.t - 0.35) / 0.6).clamp(0.0, 1.0) - self.deep) * dt / 0.03; let deep = self.deep;
        let (one, half) = (V::splat(1.0), V::splat(0.5));
        let rolls = self.rolls + V::new([5.3, 5.53, 5.76, 5.99]) * V::splat(dt); self.rolls = rolls.less(one, rolls, rolls - one);
        let sway = if deep == 0.0 { V::splat(0.0) } else { V::splat(deep * 45.0) * self.sine.of(self.rolls + V::new([0.0, 0.21, 0.42, 0.63])) };
        let cents = sway + V::load(&self.tune) + V::splat(160.0) * V::load(&self.wander);
        let phase = V::load(&self.phase) + V::splat(self.hz * dt) * (one + cents * V::splat(5.78e-4)); let phase = phase.less(one, phase, phase - one); self.phase = phase.to_array();
        // Opening in a slow swing, and closing in the quarter of a quicker one.
        const PEAK: f32 = 0.62;
        let wide = |phase: V| {
            let x = phase * V::splat(1.0 / quotient); let shuts = x.less(V::splat(PEAK), V::splat(0.0), one);
            let turns = x.less(V::splat(PEAK), x * V::splat(0.5 / PEAK), (x - V::splat(PEAK)) * V::splat(0.25 / (1.0 - PEAK)));
            let c = self.sine.cosine(turns); let area = half.less(shuts, c, half - half * c);
            x.less(one, area, V::splat(0.0)) * self.sings
        };
        let area = wide(phase);
        let white = V::new(core::array::from_fn(|l| if l < self.count { self.rng[l].next_bipolar() } else { 0.0 })) * V::splat(self.grain);
        let leak = 0.012 + 0.09 * self.breathy;
        // In cm2 and units of the pressure of a strong breath.
        let open = area * V::splat((0.11 + 0.05 * self.loud) * (self.breath / 0.3).min(1.0)) + V::splat(leak * 0.12);
        let back = self.left[0] * V::splat(self.rub[0]);
        // p = 2 back + z u, u = open * c * sqrt(breath - p)
        let z = V::splat(0.62) / self.area0; let b = z * open * V::splat(9.0); let e = V::splat(self.breath) - back * V::splat(2.0);
        let s = ((b * b + e.abs() * V::splat(4.0)).sqrt() - b) * V::splat(0.5);
        let flow = open * V::splat(9.0) * s * V::splat(1.0).copysign(e);
        // The folds do not close all at once along their length: a soft voice is rounder.
        let loud = self.loud; let round = self.folds.get([loud, 0.0], || 1.0 - (-TAU * (700.0 + 1500.0 * loud) * dt).exp_s());
        self.flow = self.flow + (flow - self.flow) * V::splat(round); let flow = self.flow;
        // Where the air is fast it hisses, most while the folds are open.
        self.noise = self.noise + (white - self.noise) * V::splat(self.quick[1]); self.noise2 = self.noise2 + (self.noise - self.noise2) * V::splat(self.quick[2]);
        let hiss = (self.noise - self.noise2) * (flow + V::splat(0.02 * self.breath)) * V::splat((0.0004 + 0.009 * self.breathy) * (self.breath * self.breath).min(1.0));
        let first = back + z * (flow + hiss);
        // The tube: every joint sends a part back.
        let n = self.n.clamp(1, MOST); let keep = V::splat(self.rub[1]);
        let mut carry = first;
        let at_lips = self.right[n - 1];
        for i in 0..n - 1 { let (r, l) = (self.right[i], self.left[i + 1]); let w = self.k[i] * (r - l); self.right[i] = carry; carry = (r + w) * keep; self.left[i] = (l + w) * keep; }
        self.right[n - 1] = carry;
        // The lips let high sound out and send the rest back upside down.
        self.lip = self.lip + (at_lips - self.lip) * V::splat(self.quick[0]); let echo = self.lip * V::splat(-0.965); self.left[n - 1] = echo;
        let out = at_lips + echo; let sound = out - self.last[0] * V::splat(self.quick[3]); self.last[0] = out;
        // A step from one sample to the next is larger where they are farther apart.
        // Warmth that the chest and the throat add.
        self.nose[0] = self.nose[0] + (flow - self.nose[0]) * V::splat(TAU * 260.0 * dt); self.nose[1] = self.nose[1] + (self.nose[0] - self.nose[1]) * V::splat(TAU * 60.0 * dt);
        let sound = sound * V::splat(1.6 / (SET_AT * dt)) + (self.nose[0] - self.nose[1]) * V::splat(0.012);
        // At the end the folds come to rest and the air with them.
        if let Some(who) = self.only { let x = sound.to_array()[who]; return [x; 2]; }
        let g = 25.0 * (0.4 + 0.6 * self.loud) * (self.breath / 0.3).min(1.0); let out = [(sound * self.pan[0]).sum() * g, (sound * self.pan[1]).sum() * g];
        // Cheeks, lips and the air in front of them swallow what is above the singer's formant.
        let (k, time) = (TAU * 2500.0 / SET_AT * (0.3 + 0.7 * (self.breath / 0.4).min(1.0)), SET_AT * dt); let k = k * time * (1.0 - 0.5 * (time - 1.0) * k);
        for (a, x) in self.air.iter_mut().zip(out) { a[0] += (x - a[0]) * k; a[1] += (a[0] - a[1]) * k; a[2] += (a[1] - a[2]) * TAU * 25.0 * dt; }
        [self.air[0][1] - self.air[0][2], self.air[1][1] - self.air[1][2]]
    }
    /// How far singer `who` stands off the note, in cents.
    pub fn off_by(&self, who: usize) -> f32 { self.tune[who] }
    pub fn next(&mut self) -> [f32; 2] { self.step() }
    #[cfg(feature = "practice")]
    /// Peaks of the tube alone, for a check of the vowel.
    pub fn formants(&mut self, vowel: f32) -> std::vec::Vec<i32> {
        self.shape(vowel, true); let z = V::splat(0.0); (self.right, self.left) = ([z; MOST], [z; MOST]); self.lip = z; self.last = [z; 2]; let n = self.n; let mut x = std::vec![]; let keep = V::splat(self.rub[1]);
        for i in 0..(0.1 * self.rate) as usize { let first = self.left[0] * V::splat(0.985) + V::splat(if i == 0 { 1.0 } else { 0.0 }); let at = self.right[n - 1]; let mut c = first; for i in 0..n - 1 { let (r, l) = (self.right[i], self.left[i + 1]); let w = self.k[i] * (r - l); self.right[i] = c; c = (r + w) * keep; self.left[i] = (l + w) * keep; } self.right[n - 1] = c; self.lip = self.lip + (at - self.lip) * V::splat(self.quick[0]); self.left[n - 1] = self.lip * V::splat(-0.965); x.push((at + self.left[n - 1]).to_array()[0]); }
        let mag: std::vec::Vec<f32> = (0..400).map(|k| { let f = k as f32 * 12.5; let (mut a, mut b) = (0.0, 0.0); for (i, v) in x.iter().enumerate() { let w = TAU * f * i as f32 / self.rate; a += v * w.cos_s(); b += v * w.sin_s(); } a.hypot(b) }).collect();
        (1..399).filter(|i| mag[*i] > mag[i - 1] && mag[*i] >= mag[i + 1]).map(|i| (i as f32 * 12.5) as i32).collect()
    }
}
