//! Accordion and harmonica: a tongue of brass that swings through its slot and cuts the air behind it into puffs.
use crate::violin::Half; use plucked_string_core::{math::Rng, simd::F32x4 as V};
use std::f32::consts::TAU;
/// Four reeds, one in each lane, over one chamber each.
pub struct Reeds { rate: f32, w: V, x: V, v: V, p: V, breath: f32, on: bool, half: Half, rng: Rng, last: V, tone: [f32; 4], size: V, level: f32, loud: f32, t: f32, mouth: f32, pub bend: f32, base: [f32; 4], pub tremble: f32, phase: f32 }
impl Reeds {
    /// `reeds`: semitones from the note and how loud each is.
    pub fn new(out_rate: f32, mouth: bool) -> Self { let z = V::splat(0.0); Self { rate: 2.0 * out_rate, w: z, x: z, v: z, p: z, breath: 0.0, on: false, half: Half::new(), rng: Rng::new(0xacc0), last: z, tone: [0.0; 4], size: z, level: 0.0, loud: 0.5, t: 0.0, mouth: if mouth { 1.0 } else { 0.0 }, bend: 0.0, base: [0.0; 4], tremble: 0.0, phase: 0.0 } }
    pub fn note(&mut self, midi: f32, velocity: f32, reeds: [(f32, f32); 4]) {
        self.base = reeds.map(|r| 440.0 * ((midi + r.0 - 69.0) / 12.0).exp2());
        self.size = V::new(reeds.map(|r| r.1)); self.loud = velocity; self.on = true; self.t = 0.0;
        // A push on the tongue from the air that comes first.
        self.v = self.v + V::splat(0.35);
        self.level = 1.0;
    }
    pub fn off(&mut self) { self.on = false; }
    fn step(&mut self) -> f32 {
        let dt = 1.0 / self.rate; self.t += dt;
        self.phase = (self.phase + 5.4 * dt).fract();
        let goal = if self.on { 0.45 + 0.9 * self.loud } else { 0.0 } * (1.0 + self.tremble * (TAU * self.phase).sin());
        self.breath += (goal - self.breath) * dt / if self.on { 0.012 } else { 0.025 };
        let bend = (self.bend / 12.0).exp2();
        self.w = V::new(self.base.map(|f| TAU * f * bend * dt));
        let one = V::splat(1.0);
        // The slot is open on both sides of the tongue: the air gets the more room the further it is from the plate.
        let away = self.x - V::splat(0.10);
        let open = V::splat(0.02) + away.abs() - V::splat(0.12) + (away.abs() - V::splat(0.12)).abs() * V::splat(0.9);
        let open = (open + open.abs()) * V::splat(0.5);
        let gap = V::splat(self.breath) - self.p;
        let root = V::new(gap.abs().to_array().map(|g| g.sqrt()));
        let sign = V::new(gap.to_array().map(|g| g.signum()));
        let flow = open * root * sign;
        // The small room behind the tongue takes the air up and lets it go. Its lag feeds the swing.
        let room = V::splat(0.9) * self.w;
        self.p = self.p + room * (flow * V::splat(1.5) - self.p);
        let drive = (V::splat(self.breath) - self.p) * V::splat(0.55);
        // More swing, more loss: the air around the tongue.
        let loss = V::splat(0.012) + self.x * self.x * V::splat(0.05);
        // The part of the pressure that is in step with the speed keeps it going.
        let push = drive * V::splat(0.12) + self.v * V::splat(0.05 * self.breath.min(1.4)) - self.x - self.v * loss;
        self.v = (self.v + self.w * push).sanitize(); self.x = (self.x + self.w * self.v).sanitize();
        let puff = flow * self.size;
        let out = (puff - self.last).sum(); self.last = puff;
        // The sound of a flow is its change.
        let k = [1.0 - (-TAU * 5200.0 * dt).exp(), 1.0 - (-TAU * 140.0 * dt).exp()];
        let x = out * 1.5 / (0.02 + TAU * self.base[0] * dt * 2.0) * 0.4;
        self.tone[0] += (x - self.tone[0]) * k[0]; self.tone[1] += (self.tone[0] - self.tone[1]) * k[1];
        let y = self.tone[0] - self.tone[1];
        // The hands around a harmonica
        let f = 900.0 + 700.0 * self.tremble * (TAU * self.phase).sin();
        let g = TAU * f * dt; self.tone[2] += g * self.tone[3]; let band = y - self.tone[2] - self.tone[3] * 0.6; self.tone[3] += g * band;
        let hiss = self.rng.next_bipolar() * self.breath * 0.004;
        let _ = one; y * (1.0 - 0.4 * self.mouth) + self.tone[3] * self.mouth * 0.8 + hiss
    }
    pub fn next(&mut self) -> f32 { let (a, b) = (self.step(), self.step()); self.half.next([a; 2], [b; 2])[0] * 0.25 }
}
