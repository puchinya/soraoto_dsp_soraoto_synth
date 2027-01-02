//! Accordion and harmonica: a tongue of brass that swings through its slot and cuts the air behind it into puffs.
use crate::same::{Known, Same};
use crate::half::{inner_rate, Half}; use plucked_string_core::{math::Rng, simd::F32x4 as V};
use core::f32::consts::TAU;
/// How far the tongue stands off its plate at rest, the half width of the slot it dips through, and how much the air moves it.
const SET: f32 = 0.06; const SLOT: f32 = 0.05; const PRESS: f32 = 0.12;
/// Four reeds, one in each lane, over one chamber each.
pub struct Reeds { over: bool, rate: f32, w: V, x: V, v: V, p: V, breath: f32, on: bool, half: Half, rng: Rng, last: V, tone: [f32; 5], size: V, level: f32, loud: f32, t: f32, mouth: f32, pub bend: f32, follow: [f32; 2], bent: Known, base: [f32; 4], pub tremble: f32, phase: f32 }
impl Reeds {
    /// `reeds`: semitones from the note and how loud each is.
    pub fn new(out_rate: f32, mouth: bool) -> Self { let z = V::splat(0.0); let rate = inner_rate(out_rate as f64) as f32; Self { over: rate > out_rate, rate, w: z, x: z, v: z, p: z, breath: 0.0, on: false, half: Half::new(), rng: Rng::new(0xacc0), last: z, tone: [0.0; 5], size: z, level: 0.0, loud: 0.5, t: 0.0, mouth: if mouth { 1.0 } else { 0.0 }, bend: 0.0, follow: [1.0 - (-TAU * if mouth { 2700.0 } else { 2000.0 } * (1.0 / rate)).exp_s(), 1.0 - (-TAU * 140.0 * (1.0 / rate)).exp_s()], bent: Known::NOTHING, base: [0.0; 4], tremble: 0.0, phase: 0.0 } }
    pub fn note(&mut self, midi: f32, velocity: f32, reeds: [(f32, f32); 4]) {
        self.base = reeds.map(|r| 440.0 * ((midi + r.0 - 69.0) / 12.0).exp2_s());
        self.size = V::new(reeds.map(|r| r.1)); self.loud = velocity; self.on = true; self.t = 0.0;
        // A push on the tongue from the air that comes first.
        self.v = self.v + V::splat(0.35);
        self.level = 1.0;
    }
    pub fn swell(&mut self, velocity: f32) { self.loud = velocity; }
    pub fn hold(&mut self) { self.on = true; }
    pub fn off(&mut self) { self.on = false; }
    fn step(&mut self) -> f32 {
        let dt = 1.0 / self.rate; self.t += dt;
        self.phase = (self.phase + 5.4 * dt).fract();
        let by = self.bend; let bend = self.bent.get([by, 0.0], || (by / 12.0).exp2_s());
        let swing = if self.tremble == 0.0 { 0.0 } else { (TAU * self.phase).sin_s() };
        let goal = if self.on { 0.45 + 0.9 * self.loud } else { 0.0 } * (1.0 + self.tremble * swing);
        self.breath += (goal - self.breath) * dt / if self.on { 0.012 } else { 0.025 };
        // The air holds the tongue a little more stiffly: 15 cents at any pitch.
        self.w = V::new(self.base.map(|f| TAU * f * 0.9911 * bend * dt));
        // The slot is open on both sides of the tongue: the air gets the more room the further it is from the plate.
        let away = (self.x + V::splat(SET)).abs() - V::splat(SLOT);
        let open = V::splat(0.02) + away + away.abs() * V::splat(0.9);
        let open = (open + open.abs()) * V::splat(0.5);
        // The small room behind the tongue takes the air up and lets it go. Its lag feeds the swing.
        let room = V::splat(0.9) * self.w;
        // The flow belongs to the difference that it leaves behind. With that from before it would throw too much air over whenever the two sides are
        // nearly even, back and forth for ever at a high rate.
        let (gap, give) = (V::splat(self.breath) - (self.p - room * self.p), room * open * V::splat(1.5));
        let root = V::new((give * give + gap.abs() * V::splat(4.0)).to_array().map(|g| g.sqrt())) - give;
        let sign = V::new(gap.to_array().map(|g| g.signum()));
        let flow = open * root * sign * V::splat(0.5);
        self.p = self.p + room * (flow * V::splat(1.5) - self.p);
        let drive = (V::splat(self.breath) - self.p) * V::splat(0.55);
        // More swing, more loss: the air around the tongue.
        let loss = V::splat(0.012) + self.x * self.x * V::splat(0.05);
        let push = drive * V::splat(PRESS) - self.x - self.v * loss;
        self.v = (self.v + self.w * push).sanitize(); self.x = (self.x + self.w * self.v).sanitize();
        let puff = flow * self.size;
        let out = (puff - self.last).sum(); self.last = puff;
        // The sound of a flow is its change.
        let k = self.follow;
        let hiss = self.rng.next_bipolar() * self.breath * 0.004;
        let x = hiss + out * 1.5 / (0.02 + TAU * self.base[0] * dt * 2.0) * 0.4;
        self.tone[0] += (x - self.tone[0]) * k[0]; self.tone[4] += (self.tone[0] - self.tone[4]) * k[0]; self.tone[1] += (self.tone[4] - self.tone[1]) * k[1];
        let y = self.tone[4] - self.tone[1];
        // The hands around a harmonica
        let f = 900.0 + 700.0 * self.tremble * swing;
        let g = TAU * f * dt; self.tone[2] += g * self.tone[3]; let band = y - self.tone[2] - self.tone[3] * 0.6; self.tone[3] += g * band;
        y * (1.0 - 0.4 * self.mouth) + self.tone[3] * self.mouth * 0.8
    }
    pub fn next(&mut self) -> f32 { 0.25 * if self.over { let (a, b) = (self.step(), self.step()); self.half.next([a; 2], [b; 2])[0] } else { self.step() } }
}
