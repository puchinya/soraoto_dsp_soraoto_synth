//! Four winds at once, one in each lane, with exactly the bits that `Wind::next` gives for each of them. The state is brought together for a
//! block and given back after it. What happens once in a note, such as the work of the tongue, is left to `next`.
use super::*;
use core::borrow::BorrowMut;
use crate::{half::BLOCK, sine::Sine, tanh::Tanh};
use plucked_string_core::simd::F32x4 as V;

/// Samples of one wind.
pub type Block = [f32; BLOCK];
const NONE: u8 = u8::MAX;
/// As many as an organ has.
const MOST: usize = 24;

/// The next `n` samples, at most `BLOCK`, of the winds `who`, written to the same places of `out`. All blow in the same way.
pub fn play<W: BorrowMut<Wind>>(winds: &mut [W], who: &[u8], n: usize, out: &mut [Block]) {
    let n = n.min(BLOCK);
    let Some(way) = who.first().map(|i| winds[*i as usize].borrow().plan.way) else { return };
    let mut groups = [NONE; MOST];
    let mut count = 0;
    // Together are those whose tubes have about as many modes. In a few samples it is not worth it.
    if winds[who[0] as usize].borrow().kind.in_fours() && n >= 8 && who.len() <= MOST {
        for lanes in (0..=LANES).rev() { for i in who { let w: &Wind = winds[*i as usize].borrow(); if w.air.used == lanes && w.steady() { groups[count] = *i; count += 1; } } }
    }
    if count % 4 == 1 { count -= 1; groups[count] = NONE; }
    for i in who {
        if !groups[..count].contains(i) { let w: &mut Wind = winds[*i as usize].borrow_mut(); for o in &mut out[*i as usize][..n] { *o = w.next(); } w.settle(); }
    }
    for group in groups[..count].chunks(4) {
        let mut four: [Option<&mut Wind>; 4] = [None, None, None, None];
        for (i, w) in winds.iter_mut().enumerate() { if let Some(l) = group.iter().position(|g| *g as usize == i) { four[l] = Some(w.borrow_mut()); } }
        let steps = if winds_over(&four) { 2 * n } else { n };
        let mut x = [V::splat(0.0); 2 * BLOCK];
        if way == Way::Jet { jets(&mut four, &mut x[..steps]); } else { lips(&mut four, &mut x[..steps]); }
        let mut y = [V::splat(0.0); BLOCK];
        if steps > n {
            let [a, b, c, d] = &mut four;
            y = Half::four(&mut [a, b, c, d].map(|w| w.as_mut().map(|w| &mut w.half)), &x, n);
        } else { y[..n].copy_from_slice(&x[..n]); }
        let begins = four.iter().flatten().any(|w| w.begins);
        if !begins { heard(&mut four, &mut y[..n]); }
        for (i, y) in y[..n].iter().enumerate() { for (l, y) in y.to_array().into_iter().enumerate() { if let Some(w) = &mut four[l] { out[group[l] as usize][i] = if begins { w.heard(y) } else { y }; } } }
        for w in four.into_iter().flatten() {
            if w.air.coming.is_finite() { w.settle(); } else { w.air.hush(); }
        }
    }
}
/// See `Wind::heard`. None of them begins now.
fn heard(w: &mut Four, x: &mut [V]) {
    let rate = |w: &Wind| (if w.over { 0.5 * w.rate } else { w.rate }) as f32;
    let (level, most, two) = (of(w, |w| w.level), V::constant(0.002), V::constant(2.0));
    let (rising, k) = (of(w, |w| (w.f as f32 / (2.0 * rate(w))).min(0.002)), of(w, |w| 1.0 / (0.002 * rate(w))));
    let (mut now, mut gap, mut turn, mut was, mut before) = (of(w, |w| w.now_level), of(w, |w| w.gap[0]), of(w, |w| w.gap[1]), of(w, |w| w.was[0]), of(w, |w| w.was[1]));
    for x in x {
        now = now + (level - now) * now.less(level, rising, most);
        turn = turn - k * (two * turn + k * gap); gap = gap + turn;
        *x = *x * now + gap;
        (before, was) = (was, *x);
    }
    to(w, now, |w| &mut w.now_level); to(w, gap, |w| &mut w.gap[0]); to(w, turn, |w| &mut w.gap[1]); to(w, was, |w| &mut w.was[0]); to(w, before, |w| &mut w.was[1]);
}
fn winds_over(w: &Four) -> bool { w[0].as_ref().is_some_and(|w| w.over) }

impl Kind {
    /// Whether four of them can be calculated at once. A reed needs another way in each sample.
    pub fn in_fours(self) -> bool { plan(self).way != Way::Reed }
}
impl Wind {
    /// Nothing happens in the next samples that happens only once.
    fn steady(&self) -> bool { self.closing == 0 && self.next_note.is_none() && self.dying == 0 && self.sharing == 0 }
    /// What dies away for ever becomes nothing, before it is so small that a processor takes its time over it.
    fn settle(&mut self) { for x in [&mut self.tongue, &mut self.lead, &mut self.puff] { if x.abs() < 1e-20 { *x = 0.0; } } }
}

type Four<'a> = [Option<&'a mut Wind>; 4];
/// A number of each wind. Where there is none the lane does what the first does, and nobody listens.
#[inline(always)]
fn of(w: &Four, f: impl Fn(&Wind) -> f32) -> V { V::new(core::array::from_fn(|l| w[l].as_deref().or(w[0].as_deref()).map_or(0.0, &f))) }
#[inline(always)]
fn to(w: &mut Four, x: V, f: impl Fn(&mut Wind) -> &mut f32) { for (w, x) in w.iter_mut().flatten().zip(x.to_array()) { *f(w) = x; } }
#[inline(always)]
fn differ(a: V, b: V) -> bool { (a - b).abs().sum() != 0.0 }

/// One mode of four tubes, see `Air`: gain, loss, stiffness, how much of it is heard, and its last and its coming pressure. They lie side by side,
/// because they are used together.
type Modes = [[V; 6]; MODES];
const Y1: usize = 4;
const AHEAD: usize = 5;
/// The air in four tubes.
struct Tubes {
    modes: Modes, step: [[V; 4]; MODES],
    /// Of the lanes, see `Air`; whether any of them still moves, and whether any did.
    left: [u32; 4], stride: [u32; 4], moves: bool, moved: bool,
    /// Samples from the last move of any lane to the next, and how many of them are left.
    gap: u32, next: u32, used: usize, steps: u32, coming: V, at_once: V, drive: V,
}
#[inline(always)]
fn gather(w: &Four, used: usize, mut put: impl FnMut(usize, V), f: impl Fn(&Air) -> &[[f32; 4]; LANES]) {
    for g in 0..used {
        let rows = core::array::from_fn(|l| w[l].as_deref().or(w[0].as_deref()).map_or(V::splat(0.0), |w| V::load(&f(&w.air)[g])));
        for (k, v) in V::turned(rows).into_iter().enumerate() { put(4 * g + k, v); }
    }
}
#[inline(always)]
fn spread(w: &mut Four, used: usize, get: impl Fn(usize) -> V, f: impl Fn(&mut Air) -> &mut [[f32; 4]; LANES]) {
    for g in 0..used {
        let rows = V::turned(core::array::from_fn(|k| get(4 * g + k)));
        for (w, row) in w.iter_mut().flatten().zip(rows) { f(&mut w.air)[g] = row.to_array(); }
    }
}
/// How many samples until one of the lanes moves.
fn soonest(left: &[u32; 4], stride: &[u32; 4]) -> u32 { left.iter().zip(stride).filter(|(n, _)| **n > 0).map(|(n, s)| (n - 1) % s + 1).min().unwrap_or(0) }
impl Tubes {
    fn new(w: &Four) -> Self {
        let used = w.iter().flatten().map(|w| w.air.used).max().unwrap_or(0).min(LANES);
        let left = core::array::from_fn(|l| w[l].as_ref().map_or(0, |w| w.air.left));
        let stride = core::array::from_fn(|l| w[l].as_ref().map_or(1, |w| w.air.stride.max(1)));
        let (moves, next, zero) = (left != [0; 4], soonest(&left, &stride), V::splat(0.0));
        let (mut m, mut step) = ([[zero; 6]; MODES], [[zero; 4]; MODES]);
        gather(w, used, |i, v| m[i][0] = v, |a| &a.gain); gather(w, used, |i, v| m[i][1] = v, |a| &a.loss);
        gather(w, used, |i, v| m[i][2] = v, |a| &a.stiff); gather(w, used, |i, v| m[i][3] = v, |a| &a.out);
        gather(w, used, |i, v| m[i][Y1] = v, |a| &a.y1); gather(w, used, |i, v| m[i][AHEAD] = v, |a| &a.ahead);
        if moves {
            let on = V::new(left.map(|n| if n > 0 { 1.0 } else { 0.0 }));
            for k in 0..4 { gather(w, used, |i, v| step[i][k] = V::splat(0.5).less(on, v, zero), |a| &a.step[k]); }
        }
        Self {
            modes: m, step, left, stride, moves, moved: moves, gap: next, next, used: 4 * used, steps: 0,
            coming: of(w, |w| w.air.coming), at_once: of(w, |w| w.air.at_once), drive: of(w, |w| w.air.drive),
        }
    }
    /// On the way to other modes.
    fn go_on(&mut self, w: &Four) {
        self.next -= 1;
        if self.next > 0 { return; }
        let (mut now, mut later, mut there) = ([0.0f32; 4], false, false);
        for l in 0..4 {
            if self.left[l] == 0 { continue; }
            self.left[l] -= self.gap;
            if self.left[l] % self.stride[l] == 0 { now[l] = 1.0; there |= self.left[l] == 0; } else { later = true; }
        }
        let (half, zero, on) = (V::splat(0.5), V::splat(0.0), V::new(now));
        for (m, s) in self.modes[..self.used].iter_mut().zip(&self.step) { for k in 0..4 { m[k] = m[k] + if later { half.less(on, s[k], zero) } else { s[k] }; } }
        if there {
            for l in 0..4 {
                if self.left[l] > 0 || now[l] == 0.0 { continue; }
                let Some(w) = &w[l] else { continue };
                for (i, (m, s)) in self.modes[..self.used].iter_mut().zip(&mut self.step).enumerate() { for k in 0..4 {
                    let (mut x, mut y) = (m[k].to_array(), s[k].to_array());
                    (x[l], y[l]) = (w.air.goal[k][i / 4][i % 4], 0.0);
                    (m[k], s[k]) = (V::new(x), V::new(y));
                } }
            }
            self.moves = self.left != [0; 4];
        }
        (self.gap, self.next) = { let n = soonest(&self.left, &self.stride); (n, n) };
        self.at_once = self.modes[..self.used].iter().fold(V::splat(0.0), |a, m| a + m[0]);
    }
    #[inline(always)]
    fn process<const FAR: bool>(&mut self, w: &Four, flow: V) -> (V, V) {
        if self.moves { self.go_on(w); }
        self.steps += 1;
        // Only the flow can go wrong, so it is enough to look at that, and at what is left after the block.
        let flow = flow.sanitize();
        let zero = V::splat(0.0);
        let (mut coming, mut here, mut out) = ([zero; 4], [zero; 4], [zero; 4]);
        let before = self.drive;
        for four in self.modes[..self.used.min(MODES)].as_chunks_mut::<4>().0 { for (k, m) in four.iter_mut().enumerate() {
            let [gain, loss, stiff, far, y1, ahead] = *m;
            let y = ahead.add_mul(gain, flow);
            let moved = y - y1;
            let ahead = y + (moved - loss * moved) - stiff * y - gain * before;
            here[k] = here[k] + y;
            if FAR { out[k] = out[k].add_mul(far, y); }
            coming[k] = coming[k] + ahead;
            (m[Y1], m[AHEAD]) = (y, ahead);
        } }
        // In the order in which the lanes of one tube are added up.
        let sum = |x: [V; 4]| (x[0] + x[1]) + (x[2] + x[3]);
        (self.coming, self.drive) = (sum(coming), flow);
        (sum(here), sum(out))
    }
    fn back(self, w: &mut Four) {
        let (used, m, gone) = (self.used / 4, &self.modes, self.gap - self.next);
        if self.moved {
            spread(w, used, |i| m[i][0], |a| &mut a.gain); spread(w, used, |i| m[i][1], |a| &mut a.loss);
            spread(w, used, |i| m[i][2], |a| &mut a.stiff); spread(w, used, |i| m[i][3], |a| &mut a.out);
        }
        spread(w, used, |i| m[i][Y1], |a| &mut a.y1); spread(w, used, |i| m[i][AHEAD], |a| &mut a.ahead);
        to(w, self.coming, |w| &mut w.air.coming); to(w, self.at_once, |w| &mut w.air.at_once); to(w, self.drive, |w| &mut w.air.drive);
        for (w, left) in w.iter_mut().flatten().zip(self.left) {
            let a = &mut w.air;
            // Only what came after the last change counts for the modes that are gone.
            if a.left == 0 && a.rests > 0 { a.rests = a.rests.saturating_sub(self.steps); if a.rests == 0 { a.used = a.soon; } }
            a.left = left.saturating_sub(gone);
        }
    }
}

/// What all winds do: breath, vibrato, and how the new note takes over from the old one.
struct Player {
    dt: V, age: V, rising: V, breath_to: V, phase: V, hz: V, deep: V, breath: V, loud: V, loud_now: V, f: V, f_now: V, glide: V, lead: V, lead_on: V, puff: V, tongue: V, tongue_on: V,
    noise: [V; 3], sway: V, sways: bool, hiss: V,
    /// The numbers of a step, made once.
    one: V, c: [V; 6], sine: Sine,
}
impl Player {
    fn new(w: &Four, lips: bool) -> Self {
        let dt = of(w, |w| 1.0 / w.rate as f32).to_array()[0];
        Self {
            dt: V::splat(dt), age: of(w, |w| w.age as f32),
            rising: of(w, |w| (dt / if w.on { w.plan.start as f32 * (1.3 - 0.7 * w.loud) } else { 0.022 }).min(1.0)), breath_to: of(w, |w| if w.on { w.target } else { 0.0 }),
            phase: of(w, |w| w.phase), hz: of(w, |w| w.vibrato_hz * dt), deep: of(w, |w| w.vibrato), breath: of(w, |w| w.breath), loud: of(w, |w| w.loud), loud_now: of(w, |w| w.loud_now),
            f: of(w, |w| w.f as f32), f_now: of(w, |w| w.f_now), glide: of(w, |w| dt / w.slur[2]), lead: of(w, |w| w.lead), lead_on: of(w, |w| 1.0 - dt / w.slur[1]),
            puff: of(w, |w| w.puff), tongue: of(w, |w| w.tongue), tongue_on: V::splat(1.0 - dt / if lips { 0.045 } else { 0.018 }),
            noise: core::array::from_fn(|i| of(w, |w| w.noise[i])), sway: V::splat(0.0), sways: w.iter().flatten().any(|w| w.vibrato != 0.0), hiss: V::splat(0.0),
            one: V::constant(1.0), c: [0.10, dt / 0.004, 1.0 - dt / 0.03, 0.25, 0.03, 0.0004].map(V::constant), sine: Sine::new(),
        }
    }
    #[inline(always)]
    fn step(&mut self, w: &mut Four) {
        let (one, zero) = (self.one, V::splat(0.0));
        self.age = self.age + one;
        self.phase = self.phase + self.hz; self.phase = one.less(self.phase, self.phase - one, self.phase);
        if self.sways {
            let t = self.age * self.dt;
            let deep = self.deep * ((t - V::splat(0.25)) / V::splat(0.4)).max(zero).min(one);
            self.sway = zero.less(deep, deep * self.sine.of(self.phase), zero);
        }
        self.breath = self.breath + (self.breath_to * (one + self.sway * self.c[0]) - self.breath) * self.rising;
        self.loud_now = self.loud_now + (self.loud - self.loud_now) * self.c[1];
        self.f_now = self.f_now + (self.f - self.f_now) * self.glide;
        self.lead = self.lead * self.lead_on; self.puff = self.puff * self.c[2];
        let mut white = [0.0; 4]; for (w, x) in w.iter_mut().flatten().zip(&mut white) { *x = w.rng.next_bipolar(); } let white = V::new(white);
        let [a, b, c] = self.noise;
        let a = a + (white - a) * self.c[3]; let b = b + (a - b) * self.c[4]; let c = c + (white - c) * self.c[5];
        (self.noise, self.hiss) = ([a, b, c], a - b);
        self.tongue = self.tongue * self.tongue_on;
    }
    fn back(self, w: &mut Four, steps: usize) {
        for w in w.iter_mut().flatten() {
            w.age = w.age.saturating_add(steps as u32);
            let dt = 1.0 / w.rate as f32; for _ in 0..steps { w.gate = (w.gate + dt / 0.006).min(1.0); if w.gate == 1.0 { break; } }
        }
        to(w, self.phase, |w| &mut w.phase); to(w, self.breath, |w| &mut w.breath); to(w, self.loud_now, |w| &mut w.loud_now); to(w, self.f_now, |w| &mut w.f_now);
        to(w, self.lead, |w| &mut w.lead); to(w, self.puff, |w| &mut w.puff); to(w, self.tongue, |w| &mut w.tongue);
        for (i, x) in self.noise.into_iter().enumerate() { to(w, x, |w| &mut w.noise[i]); }
    }
}

/// See `Way::Jet` in `Wind::step`.
fn jets(w: &mut Four, out: &mut [V]) {
    let (mut p, mut air) = (Player::new(w, false), Tubes::new(w));
    let (one, half, zero, dt, tau) = (V::constant(1.0), V::constant(0.5), V::splat(0.0), p.dt, V::splat(-TAU as f32));
    let airy = of(w, |w| w.airy);
    let (ratio, rate, lips, force, kick, noise) = (of(w, |w| w.ratio as f32), of(w, |w| w.rate as f32), of(w, |w| w.lips), of(w, |w| w.force), of(w, |w| w.kick), of(w, |w| w.plan.noise as f32));
    let (strong, slow, mouth) = (V::splat(0.75) + V::splat(0.35) * force, V::splat(1.6) + V::splat(1.6) * force, of(w, |w| w.fixed.mouth));
    let (steep, off) = (of(w, |w| w.edge[0]) + of(w, |w| w.edge[1]) * force, of(w, |w| w.edge[2]));
    let [mut l1, mut l2] = [1, 2].map(|i| of(w, |w| w.last[i])); let [mut h2, mut h3] = [2, 3].map(|i| of(w, |w| w.hp[i]));
    let (mut seen, mut quick, mut late, mut across) = ([V::splat(f32::NAN); 2], V::splat(0.0), V::splat(0.0), V::splat(0.0));
    let (c0_03, c20_0, c2_0, ctau, c0_9, c0_2, c0_84, c8000_0, c4_0, c6_0, c0_8, c1_6, c1_5, c3_0, c0_35, c0_65) = (V::constant(0.03), V::constant(20.0), V::constant(2.0), V::constant(TAU as f32), V::constant(0.9), V::constant(0.2), V::constant(0.84), V::constant(8000.0), V::constant(4.0), V::constant(6.0), V::constant(0.8), V::constant(1.6), V::constant(1.5), V::constant(3.0), V::constant(0.35), V::constant(0.65));
    let tanh = Tanh::new();
    // The jet follows what the tube did some samples ago. So as many samples of it can be worked out before the tube, and neither waits for the other.
    const AHEAD: usize = 16;
    let (mut jet, mut blown, mut heard, mut ready) = ([zero; AHEAD], [zero; AHEAD], [zero; AHEAD], 0);
    let mut tube = |w: &mut Four, out: &mut [V], jet: &[V; AHEAD], blown: &[V; AHEAD], heard: &[V; AHEAD]| {
        for (i, o) in out.iter_mut().enumerate().take(AHEAD) {
            let c = air.coming;
            let (here, far) = air.process::<true>(w, kick * (jet[i] - half * c * c.abs().min(c3_0).min(c2_0 / (kick * air.at_once))));
            for (w, x) in w.iter_mut().flatten().zip(here.to_array()) { w.delay[w.pos & 8191] = x; w.pos = w.pos.wrapping_add(1); }
            h2 = h2 + (far + blown[i] - h2) * mouth; h3 = h3 + (h2 - h3) * mouth;
            *o = h3 * heard[i];
        }
    };
    for i in 0..out.len() {
        p.step(w);
        let pitch = p.f_now * ratio;
        let blow = p.breath * (one + p.puff) * strong * (one + c0_03 * p.noise[2] * c20_0);
        let corner = pitch * slow;
        if differ(corner, seen[0]) || differ(p.f_now, seen[1]) {
            seen = [corner, p.f_now];
            across = half / pitch * rate;
            quick = one - V::new((tau * corner * dt).to_array().map(|x| x.exp_s()));
            late = c2_0 * V::new((pitch / corner).to_array().map(|x| x.atan_s())) / (ctau * p.f_now * ratio) * rate;
        }
        let lag = (across / (c0_9 + c0_2 * blow) * lips / c0_84).max(c2_0).min(c8000_0);
        let lag = (lag - late).max(c2_0);
        let whole = lag.floor();
        let soon = V::splat((i - ready + 1) as f32);
        if i - ready == AHEAD || whole.less(soon, one, zero).sum() > 0.0 { tube(w, &mut out[ready..i], &jet, &blown, &heard); ready = i; }
        let k = (i - ready) % AHEAD;
        let (mut a, mut b) = ([0.0; 4], [0.0; 4]);
        for ((w, d), (a, b)) in w.iter().flatten().zip(whole.to_array()).zip(a.iter_mut().zip(&mut b)) { let at = w.pos.wrapping_add(k).wrapping_sub(d as usize); (*a, *b) = (w.delay[at & 8191], w.delay[at.wrapping_sub(1) & 8191]); }
        let (a, b) = (V::new(a), V::new(b));
        let eta = a + (b - a) * (lag - whole);
        let eta = eta + noise * p.hiss * (c4_0 * airy.min(one) + c6_0 * p.tongue);
        l1 = l1 + (eta - l1) * quick; l2 = l2 + (l1 - l2) * quick;
        let drive = steep + c0_8 * p.tongue + p.lead;
        jet[k] = c1_5 * (zero - tanh.of(drive * l2 * c1_6 + off) * blow);
        blown[k] = p.hiss * (noise * airy) * blow * half; heard[k] = c0_35 + c0_65 * p.loud_now;
    }
    tube(w, &mut out[ready..], &jet, &blown, &heard);
    to(w, l1, |w| &mut w.last[1]); to(w, l2, |w| &mut w.last[2]); to(w, h2, |w| &mut w.hp[2]); to(w, h3, |w| &mut w.hp[3]);
    air.back(w); p.back(w, out.len());
}

/// See `Way::Lips` in `Wind::step`.
fn lips(w: &mut Four, out: &mut [V]) {
    let (mut p, mut air) = (Player::new(w, true), Tubes::new(w));
    let (one, half, zero, dt) = (V::constant(1.0), V::constant(0.5), V::splat(0.0), p.dt);
    let (ratio, noise, q, rate) = (of(w, |w| w.ratio as f32), of(w, |w| w.plan.noise as f32), of(w, |w| w.plan.reed_q as f32), of(w, |w| w.rate as f32));
    let (lips, flow, crest, long) = (of(w, |w| w.lips), of(w, |w| w.flow), of(w, |w| w.crest), of(w, |w| w.long));
    let (mut lips_now, mut flow_now, mut crest_now, mut long_now) = (of(w, |w| w.lips_now), of(w, |w| w.flow_now), of(w, |w| w.crest_now), of(w, |w| w.long_now));
    let (mut x, mut v, mut turn, mut most, mut calm, mut due, mut sent) = (of(w, |w| w.x), of(w, |w| w.v), of(w, |w| w.turn), of(w, |w| w.most), of(w, |w| w.calm), of(w, |w| w.due), of(w, |w| w.sent));
    let (front, limit, wall_k, bell, above, away) = (of(w, |w| if w.plain { 0.0 } else { w.fixed.front.0 }), of(w, |w| w.fixed.front.1), of(w, |w| w.fixed.wall), of(w, |w| w.fixed.bell), of(w, |w| w.fixed.above), of(w, |w| w.fixed.away));
    let may = of(w, |w| if w.kind == Trombone { 0.82 } else { 0.85 });
    let mut wall: [V; 3] = core::array::from_fn(|i| of(w, |w| w.wall[i])); let [mut h0, mut h1] = [0, 1].map(|i| of(w, |w| w.hp[i]));
    let (astray, shift, faint) = (of(w, |w| w.astray), of(w, |w| w.shift), V::constant(1e-7));
    let (longer, fades, calms) = (dt / V::splat(0.012), one - dt / V::splat(0.1), dt / V::splat(0.0004));
    // As loud as it will be, or on the way there, see `swelling`.
    let steady = of(w, |w| (1.8 * (w.loud - 0.95)).exp2_s());
    let (mut seen, mut pressure) = (V::splat(f32::NAN), zero);
    let (c0_3, clips, c4_0, ctau, c0_004, c0_02, c0_9, cmlips, c0_4, c0_92, c1em9, c2_2, c2_0, c0_6) = (V::constant(0.3), V::constant(LIPS), V::constant(4.0), V::constant(TAU as f32), V::constant(0.004), V::constant(0.02), V::constant(0.9), V::constant(-LIPS), V::constant(0.4), V::constant(0.92), V::constant(1e-9), V::constant(2.2), V::constant(2.0), V::constant(0.6));
    // In three passes, so that none waits for another: what the player does, the lips on the tube, and the way to the bell.
    let none = [zero; 2 * BLOCK];
    let (mut blows, mut gives, mut swings, mut leads, mut tongues, mut loud, mut steepest, mut mays, mut waves) = (none, none, none, none, none, none, none, none, none);
    let n = out.len().min(2 * BLOCK);
    for i in 0..n {
        p.step(w);
        lips_now = lips_now + (lips - lips_now) * p.glide; crest_now = crest_now + (crest - crest_now) * p.glide; flow_now = flow_now + (flow - flow_now) * p.glide;
        long_now = long_now + (long - long_now) * longer;
        turn = turn + p.f_now * ratio * dt; turn = turn - turn.floor();
        let pm = p.breath * (one + noise * p.hiss + p.noise[2] * half);
        (blows[i], gives[i]) = (pm, flow_now);
        swings[i] = ctau * p.f_now * ratio * lips_now * (one + p.sway * c0_004 - c0_02 * p.tongue) * dt;
        if faint.less(p.lead, one, zero).sum() > 0.0 { leads[i] = p.lead.less(faint, zero, p.lead * pm * p.sine.of(turn)); }
        if faint.less(p.tongue, one, zero).sum() > 0.0 { tongues[i] = p.tongue.less(faint, zero, p.tongue * c0_9 * pm * p.sine.of(p.age * dt * astray * p.f * ratio + shift)); }
        if differ(p.loud_now, seen) { seen = p.loud_now; pressure = zero.less((seen - p.loud).abs(), swelling(seen), steady); }
        loud[i] = pressure;
        steepest[i] = (front * long_now * pressure).min(limit * c2_2 / p.breath.max(one));
        mays[i] = may * crest_now * p.breath * dt;
    }
    for i in 0..n {
        let flow_now = gives[i];
        let a = air.at_once + c0_3;
        let open = (clips + x).max(zero);
        let e = blows[i] - air.coming;
        let b = a * flow_now * open;
        let s = half * ((b * b + c4_0 * e.abs()).sqrt() - b);
        let sign = one.copysign(e);
        let air_flow = flow_now * open * s * sign;
        let delta = s * s * sign;
        let (here, _) = air.process::<false>(w, air_flow);
        let push = delta - x - v / q + leads[i] + tongues[i];
        v = v + swings[i] * push; x = x + swings[i] * v;
        (x, v) = (x.less(cmlips, cmlips + (x - cmlips) * c0_4, x), x.less(cmlips, v * c0_92, v));
        waves[i] = half * (here + air_flow);
    }
    // The two lines are read and written tube by tube: a tube is one stretch of memory.
    let mut before = of(w, |w| w.ahead[w.pos.wrapping_sub(1) & 1023]);
    let mut pasts = [[0.0f32; 4]; 2 * BLOCK];
    for (l, w) in w.iter_mut().enumerate() {
        let Some(w) = w else { continue };
        let pos = w.pos;
        for (i, (x, past)) in waves.iter().zip(&mut pasts).enumerate().take(n) {
            let at = pos.wrapping_add(i);
            w.ahead[at & 1023] = x.to_array()[l]; past[l] = w.ahead[at.wrapping_sub(w.fixed.ahead) & 1023];
        }
    }
    // When each wave arrives, and when the one before it did. See `Wind::send`: nearly always one sample is written.
    let mut way = [[[0.0f32; 4]; 7]; 2 * BLOCK];
    for (i, way) in way.iter_mut().enumerate().take(n) {
        let wave = waves[i];
        let rise = wave - before; before = wave; let wave = V::load(&pasts[i]);
        most = (most * fades).max(rise);
        calm = calm + ((mays[i] / most.max(c1em9)).min(one) - calm) * calms;
        let steep = steepest[i] * calm * rate;
        let last = due - one; due = (away - wave * steep).max(c2_0).min(c2_0 * away);
        let per = (wave - sent) / (due - last); let (first, whole) = (last.floor(), due.floor());
        *way = [last, due, sent, wave, first, zero.less(due - last, whole - first, V::splat(9.0)), sent + per * (first + one - last)].map(V::to_array);
        sent = wave;
    }
    let mut heard = [[0.0f32; 4]; 2 * BLOCK];
    for (l, w) in w.iter_mut().enumerate() {
        let Some(w) = w else { continue };
        for (way, y) in way.iter().zip(&mut heard).take(n) {
            let [last, due, sent, wave, first, many, value] = way.map(|x| x[l]);
            y[l] = if many <= 1.0 && !w.falls {
                if many == 1.0 { w.delay[w.pos.wrapping_add(first as usize + 1) & 8191] = value; }
                let y = w.delay[w.pos & 8191]; w.pos = w.pos.wrapping_add(1); y
            } else { w.send(last, due, sent, wave) };
        }
    }
    for (i, o) in out.iter_mut().enumerate().take(n) {
        let mut y = V::load(&heard[i]);
        for w in &mut wall { *w = *w + (y - *w) * wall_k; y = *w; }
        h0 = h0 + (y - h0) * bell;
        h1 = h1 + (y - h0 - h1) * above;
        *o = h1 * c0_6 * loud[i];
    }
    to(w, lips_now, |w| &mut w.lips_now); to(w, flow_now, |w| &mut w.flow_now); to(w, crest_now, |w| &mut w.crest_now); to(w, long_now, |w| &mut w.long_now);
    to(w, x, |w| &mut w.x); to(w, v, |w| &mut w.v); to(w, turn, |w| &mut w.turn); to(w, most, |w| &mut w.most); to(w, calm, |w| &mut w.calm); to(w, due, |w| &mut w.due); to(w, sent, |w| &mut w.sent);
    for (i, x) in wall.into_iter().enumerate() { to(w, x, |w| &mut w.wall[i]); } to(w, h0, |w| &mut w.hp[0]); to(w, h1, |w| &mut w.hp[1]);
    air.back(w); p.back(w, out.len());
}
