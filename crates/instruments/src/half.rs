//! From twice the rate of the output down to it.
use crate::same::Same;
use plucked_string_core::simd::F32x4 as V;
/// The most samples of the output that are made at once.
pub const BLOCK: usize = 32;

/// From twice the rate: a half-band filter.
/// The models were tuned at this rate, give or take a tenth: twice that of the output, or that of the output where it is fine enough.
pub fn inner_rate(out_rate: f64) -> f64 { if out_rate < 64_000.0 { 2.0 * out_rate } else { out_rate } }

pub struct Half { ring: [[f32; 2]; 64], pos: usize, taps: [f32; 16] }
impl Half {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let mut taps = [0.0; 16];
        for (i, t) in taps.iter_mut().enumerate() {
            let n = (2 * i + 1) as f64;
            let w = 0.42 + 0.5 * (core::f64::consts::PI * n / 32.0).cos_s() + 0.08 * (2.0 * core::f64::consts::PI * n / 32.0).cos_s();
            *t = ((core::f64::consts::PI * n / 2.0).sin_s() / (core::f64::consts::PI * n) * w) as f32;
        }
        let sum: f32 = 0.5 + 2.0 * taps.iter().sum::<f32>();
        Self { ring: [[0.0; 2]; 64], pos: 0, taps: taps.map(|t| t / sum) }
    }
    /// As `next`, for many samples at once and with the same bits. `x` has twice as many as `out`, at most 2 * `BLOCK`.
    pub fn block<const C: usize>(&mut self, x: &[[f32; C]], out: &mut [[f32; C]]) {
        let (n, half, taps) = (out.len().min(BLOCK), V::splat(0.5), self.taps.map(V::splat));
        debug_assert!(x.len() == 2 * n);
        for c in 0..C {
            // Every second sample from 31 pairs before the first, and between them those that are heard as they are.
            let (mut odd, mut mid) = ([0.0f32; BLOCK + 32], [0.0f32; BLOCK + 16]);
            for (i, o) in odd[..31].iter_mut().enumerate() { *o = self.ring[self.pos.wrapping_sub(61 - 2 * i) & 63][c.min(1)]; }
            for (i, m) in mid[..15].iter_mut().enumerate() { *m = self.ring[self.pos.wrapping_sub(30 - 2 * i) & 63][c.min(1)]; }
            for i in 0..n { mid[15 + i] = x[2 * i][c]; odd[31 + i] = x[2 * i + 1][c]; }
            for at in (0..n).step_by(4) {
                let four = |from: &[f32]| from.first_chunk::<4>().map_or(V::splat(0.0), V::load);
                let mut y = half * four(&mid[at..]);
                let (Some(late), Some(soon)) = (odd[at + 16..].first_chunk::<19>(), odd[at..].first_chunk::<19>()) else { break };
                for (i, t) in taps.iter().enumerate() { y = y + *t * (four(&late[i..]) + four(&soon[15 - i..])); }
                let y = y.to_array();
                for (o, y) in out[at..n].iter_mut().zip(y) { o[c] = y; }
            }
        }
        for s in &x[..2 * n] { self.ring[self.pos & 63] = [s[0], s[C - 1]]; self.pos = self.pos.wrapping_add(1); }
    }
    /// As `next` for four sounds at once, each with its own past. `x` has the samples of `n` of the output.
    pub fn four(halves: &mut [Option<&mut Half>; 4], x: &[V; 2 * BLOCK], n: usize) -> [V; BLOCK] {
        let (zero, n) = (V::splat(0.0), n.min(BLOCK));
        let (mut odd, mut mid, mut out) = ([zero; BLOCK + 32], [zero; BLOCK + 16], [zero; BLOCK]);
        let past = |back: usize| V::new(core::array::from_fn(|l| halves[l].as_ref().map_or(0.0, |h| h.ring[h.pos.wrapping_sub(back) & 63][0])));
        for (i, o) in odd[..31].iter_mut().enumerate() { *o = past(61 - 2 * i); }
        for (i, m) in mid[..15].iter_mut().enumerate() { *m = past(30 - 2 * i); }
        for i in 0..n { mid[15 + i] = x[2 * i]; odd[31 + i] = x[2 * i + 1]; }
        let taps = halves.iter().flatten().next().map_or([0.0; 16], |h| h.taps).map(V::splat);
        for (i, o) in out[..n].iter_mut().enumerate() {
            let Some(near) = odd[i..].first_chunk::<32>() else { break };
            let mut y = V::splat(0.5) * mid[i];
            for k in 0..16 { y = y + taps[k] * (near[16 + k] + near[15 - k]); }
            *o = y;
        }
        for x in &x[..2 * n] { for (h, x) in halves.iter_mut().zip(x.to_array()) { if let Some(h) = h { h.ring[h.pos & 63] = [x; 2]; h.pos = h.pos.wrapping_add(1); } } }
        out
    }
    #[inline]
    pub fn next(&mut self, a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
        self.ring[self.pos & 63] = a;
        self.ring[(self.pos + 1) & 63] = b;
        self.pos = self.pos.wrapping_add(2);
        let at = |d: usize| self.ring[self.pos.wrapping_sub(1 + d) & 63];
        let mid = at(31);
        let mut out = [0.5 * mid[0], 0.5 * mid[1]];
        for (i, t) in self.taps.iter().enumerate() {
            let (x, y) = (at(31 - (2 * i + 1)), at(31 + 2 * i + 1));
            out[0] += t * (x[0] + y[0]);
            out[1] += t * (x[1] + y[1]);
        }
        out
    }
    /// The other way: two samples at twice the rate for each.
    fn double(&mut self, x: [f32; 2]) -> [[f32; 2]; 2] {
        self.ring[self.pos & 63] = x;
        self.pos = self.pos.wrapping_add(1);
        let at = |d: usize| self.ring[self.pos.wrapping_sub(1 + d) & 63];
        let mut odd = [0.0; 2];
        for (i, t) in self.taps.iter().enumerate() { let (x, y) = (at(15 - i), at(16 + i)); for c in 0..2 { odd[c] += 2.0 * t * (x[c] + y[c]); } }
        [at(16), odd]
    }
}

/// From 40 kHz to 100 kHz the models run at the rate of the output. Any other is halved or doubled until it lies there.
pub struct Resample { rate: f32, up: usize, down: usize, stages: [Half; 6], buffer: [[f32; 2]; 64], at: usize, idle: u32 }
impl Resample {
    /// `slow`: for models that are as good at a lower rate: it is halved above 64 kHz, if it does not fall below 40 kHz.
    pub fn init(&mut self, out_rate: f32, slow: bool) {
        let most = if slow { 64_000.0 } else { 100_000.0 };
        (self.rate, self.up, self.down) = (out_rate, 0, 0);
        while self.rate > most && self.rate >= 80_000.0 && self.up < 6 { self.rate *= 0.5; self.up += 1; }
        while self.rate < 40_000.0 && self.down < 6 { self.rate *= 2.0; self.down += 1; }
        for s in &mut self.stages { *s = Half::new(); }
        self.buffer = [[0.0; 2]; 64];
        (self.at, self.idle) = (if self.up > 0 { 1 << self.up } else { 0 }, u32::MAX);
    }
    /// The rate at which the models run.
    pub fn rate(&self) -> f32 { self.rate }
    pub fn same(&self) -> bool { self.up == 0 && self.down == 0 }
    /// Nothing is on its way any more.
    pub fn still(&self) -> bool { self.same() || self.idle > 1024 }
    /// How many samples of the models the next `n` of the output need.
    pub fn needs(&self, n: usize) -> usize { if self.up > 0 { let size = 1 << self.up; (n + self.at).saturating_sub(size).div_ceil(size) } else { (n << self.down) - self.at } }
    /// It needs another sample of the models before the next one of the output.
    pub fn wants(&self) -> bool { if self.up > 0 { self.at == 1 << self.up } else { self.at < 1 << self.down } }
    pub fn push(&mut self, x: [f32; 2]) {
        self.idle = if x == [0.0; 2] { self.idle.saturating_add(1) } else { 0 };
        if self.up == 0 { self.buffer[self.at] = x; self.at += 1; return; }
        self.buffer[0] = x;
        for s in 0..self.up { for i in (0..1 << s).rev() { self.buffer[2 * i] = self.buffer[i]; } for i in 0..1 << s { let [a, b] = self.stages[s].double(self.buffer[2 * i]); (self.buffer[2 * i], self.buffer[2 * i + 1]) = (a, b); } }
        self.at = 0;
    }
    pub fn pull(&mut self) -> [f32; 2] {
        if self.up > 0 { self.at += 1; return self.buffer[self.at - 1]; }
        for s in 0..self.down { for i in 0..1 << (self.down - 1 - s) { self.buffer[i] = self.stages[s].next(self.buffer[2 * i], self.buffer[2 * i + 1]); } }
        self.at = 0;
        self.buffer[0]
    }
}
