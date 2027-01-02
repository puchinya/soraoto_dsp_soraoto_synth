//! The air in a tube: the modes that a reed, lips or a jet feel at its end, each a resonator with one pole pair, so that the tube can be solved
//! in the same sample as what drives it.
use crate::same::Same;
use plucked_string_core::simd::F32x4;
use core::f64::consts::PI;
pub use crate::kinds::{Mode, LANES, MODES};

/// Up to 24 modes. `coming` is their sum without a new flow, `at_once` what one unit of flow adds in the same sample.
#[derive(Clone)]
pub struct Air {
    pub(crate) gain: [[f32; 4]; LANES],
    /// What a mode loses, 1 - r², and its stiffness, 1 - 2r cos w + r². The usual factors 2r cos w and -r² lie so close to 2 and -1 for a low
    /// mode that f32 cannot take the small steps of a slur: one moves, the other does not, and the mode blows up.
    pub(crate) loss: [[f32; 4]; LANES], pub(crate) stiff: [[f32; 4]; LANES], pub(crate) out: [[f32; 4]; LANES],
    pub(crate) y1: [[f32; 4]; LANES], pub(crate) ahead: [[f32; 4]; LANES], pub(crate) step: [[[f32; 4]; LANES]; 4], pub(crate) goal: [[[f32; 4]; LANES]; 4], /** Of each mode as the note gave it: angle of half a step, loss, and peak. */ pub(crate) out_to: [[f32; 4]; LANES], pub(crate) base: [[[f32; 4]; LANES]; 3], /** It moves once in so many samples. */ pub(crate) stride: u32, pub(crate) left: u32,
    pub coming: f32, pub at_once: f32, pub(crate) drive: f32,
    /// Lanes in which something rings, and those that have a mode after the last change. What is beyond them costs nothing. A mode that is gone
    /// takes `rests` steps to forget what rang in it.
    pub(crate) used: usize, pub(crate) soon: usize, pub(crate) rests: u32,
}

impl Air {
    pub fn new() -> Self {
        let (z, one) = ([[0.0; 4]; LANES], [[1.0; 4]; LANES]);
        Self { gain: z, loss: one, stiff: one, out: z, y1: z, ahead: z, step: [z; 4], goal: [z; 4], out_to: z, base: [z; 3], stride: 1, left: 0, coming: 0.0, at_once: 0.0, drive: 0.0, used: 0, soon: 0, rests: 0 }
    }
    /// On the way to other modes.
    pub fn moves(&self) -> bool { self.left > 0 }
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
            self.base[0][l][k] = (PI * m.hz / rate) as f32;
            self.base[1][l][k] = if m.hz > 0.0 { (0.5 * PI * m.hz / (m.q * rate)) as f32 } else { 0.0 };
            self.out_to[l][k] = m.out as f32;
            self.base[2][l][k] = if m.hz > 0.0 { m.peak as f32 } else { 0.0 };
            if m.hz <= 0.0 || hz > 0.45 * rate { continue; }
            let x = 0.5 * PI * hz / (m.q * rate);
            let r = (1.0 - x) / (1.0 + x);
            to[0][l][k] = (0.5 * (1.0 - r * r) * m.peak) as f32;
            let (gone, half) = (2.0 * x / (1.0 + x), (PI * hz / rate).sin_s());
            to[1][l][k] = (gone * (1.0 + r)) as f32;
            to[2][l][k] = (gone * gone + 4.0 * r * half * half) as f32;
            to[3][l][k] = m.out as f32;
        }
        self.soon = (0..LANES).rev().find(|l| to[0][*l] != [0.0; 4]).map_or(0, |l| l + 1);
        (self.used, self.rests) = (self.used.max(self.soon), 3);
        if samples == 0 {
            (self.gain, self.loss, self.stiff, self.out) = (to[0], to[1], to[2], to[3]);
            (self.left, self.goal) = (0, to);
        } else {
            for (n, now) in [&self.gain, &self.loss, &self.stiff, &self.out].into_iter().enumerate() {
                for l in 0..LANES { for k in 0..4 { self.step[n][l][k] = (to[n][l][k] - now[l][k]) / samples as f32; } }
            }
            (self.left, self.goal, self.stride) = (samples, to, 1);
        }
        self.at_once = self.gain.as_flattened().iter().sum();
    }
    /// Moves all modes of the note to another `ratio` within `samples`, a multiple of 4. It costs little, because a bend asks for it again and again:
    /// four modes at a time, and the filters move once in four samples.
    pub fn bend(&mut self, ratio: f32, samples: u32) {
        let v = F32x4::splat; let (one, by, part) = (v(1.0), v(ratio), v(4.0 / samples as f32));
        // Only the modes of this note. Lanes that still rest from the one before are left at a time that depends on the blocks.
        let n = self.soon.min(LANES);
        // These lanes may be computed all the same, and must not go on with an earlier change.
        for step in &mut self.step { step[n..].fill([0.0; 4]); }
        for l in 0..n {
            let [angle, x, peak] = [0, 1, 2].map(|i| F32x4::load(&self.base[i][l]));
            let (angle, x) = (angle * by, x * by);
            let under = one + x; let (r, gone) = ((one - x) / under, v(2.0) * x / under);
            let y = angle * angle;
            let half = angle * (one + y * (v(-1.0 / 6.0) + y * (v(1.0 / 120.0) + y * (v(-1.0 / 5040.0) + y * (v(1.0 / 362_880.0) + y * v(-1.0 / 39_916_800.0))))));
            let loss = gone * (one + r);
            let to = [v(0.5) * loss * peak, loss, gone * gone + v(4.0) * r * half * half, F32x4::load(&self.out_to[l])];
            // A mode that is not there, or too high to be one, forgets everything at once.
            let high = v(0.45 * core::f32::consts::PI); let there = |a, b| v(0.0).less(angle, high.less(angle, b, a), b);
            let to = [there(to[0], v(0.0)), there(to[1], one), there(to[2], one), there(to[3], v(0.0))];
            for (n, (to, now)) in to.into_iter().zip([&self.gain, &self.loss, &self.stiff, &self.out]).enumerate() {
                (self.step[n][l], self.goal[n][l]) = (((to - F32x4::load(&now[l])) * part).to_array(), to.to_array());
            }
        }
        (self.left, self.stride) = (samples, 4);
    }
    /// Takes the flow that was found with `coming` and `at_once`; returns the pressure here and what leaves at the far end.
    #[inline(always)]
    pub fn process(&mut self, flow: f32) -> (f32, f32) {
        if self.left > 0 {
            self.left -= 1;
            if self.left % self.stride == 0 { for l in 0..self.used.min(LANES) { for k in 0..4 {
                self.gain[l][k] += self.step[0][l][k]; self.loss[l][k] += self.step[1][l][k];
                self.stiff[l][k] += self.step[2][l][k]; self.out[l][k] += self.step[3][l][k];
            } }
            // The sum of many small steps is not the goal, and a pole this close to the circle must not be off.
            if self.left == 0 { [self.gain, self.loss, self.stiff, self.out] = self.goal; }
            self.at_once = self.gain.as_flattened().iter().sum(); }
        } else if self.rests > 0 { self.rests -= 1; if self.rests == 0 { self.used = self.soon; } }
        let (now, before) = (F32x4::splat(flow), F32x4::splat(self.drive));
        let zero = F32x4::splat(0.0);
        let (mut coming, mut here, mut out) = (zero, zero, zero);
        for l in 0..self.used.min(LANES) {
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
