//! Harp, harpsichord, koto, shamisen, sitar, clavinet and pizzicato: strings and bodies of `plucked-string-core` with their own sizes.
use crate::same::Same;
use plucked_string_core::{fretted_string::*, sound_box::*};
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Kind { Harp, Harpsichord, Koto, Shamisen, Sitar, Clavinet, Pizzicato }
use Kind::*;
const LEN: usize = 4096;
struct Plan { length: fn(f32) -> f32, tension: f32, bend: f32, decay: f32, hf: f32, at: f32, pull_n: f32, let_go_ms: [f32; 2], release: f32, neck: Neck, body: SoundBox, stretch: f32, bite: f32 }
fn plan(k: Kind) -> Plan {
    let none = Neck { surface: NeckSurface::None, nut_height_m: 0.0, bridge_height_m: 0.0, stiffness: 1e5, loss: 0.0 };
    let board = SoundBox { top_hz: 130.0, top_q: 16.0, top_kg: 0.35, top_m2: 0.09, volume_m3: 0.04, hole_radius_m: 0.045, air_q: 14.0, plate_from_hz: 190.0, plate_step_hz: 30.0, plate_to_hz: 9000.0, plate_q: 34.0, plate_mobility: 0.010, plate_m2: 0.05, bright_hz: 2200.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[1.0, 1.0]; 2], seed: 0x41 };
    // A rounded bridge that the string rolls over, or an edge it just touches. The neck of the string model is turned around for that:
    // its close end plays the bridge.
    let graze = |rise: f32, stiff: f32| Neck { surface: NeckSurface::Smooth(4), nut_height_m: 0.00004, bridge_height_m: rise, stiffness: stiff, loss: 0.02 };
    match k {
        Harp => Plan { length: |m| (1.35 * (-(m - 36.0) / 17.0).exp2_s()).clamp(0.09, 1.4), tension: 210.0, bend: 1.2e-3, decay: 0.55, hf: 9.0e-7, at: 0.38, pull_n: 9.0, let_go_ms: [1.5, 0.45], release: 1.5, neck: none, body: SoundBox { top_hz: 165.0, top_q: 7.0, top_kg: 0.6, plate_q: 18.0, plate_mobility: 0.005, bright_hz: 1500.0, seed: 0x42, ..board }, stretch: 60.0, bite: 0.0 },
        Harpsichord => Plan { length: |m| (1.55 * (-(m - 36.0) / 13.5).exp2_s()).clamp(0.08, 1.6), tension: 55.0, bend: 5.0e-5, decay: 0.45, hf: 1.6e-7, at: 0.13, pull_n: 3.2, let_go_ms: [0.10, 0.06], release: 22.0, neck: none, body: SoundBox { top_hz: 95.0, top_kg: 0.5, plate_mobility: 0.012, plate_to_hz: 11000.0, bright_hz: 4000.0, seed: 0x43, ..board }, stretch: 45.0, bite: 0.4 },
        Koto => Plan { length: |m| (0.95 * (-(m - 50.0) / 20.0).exp2_s()).clamp(0.2, 1.2), tension: 170.0, bend: 1.5e-3, decay: 1.0, hf: 1.0e-6, at: 0.10, pull_n: 13.0, let_go_ms: [0.35, 0.12], release: 4.0, neck: none, body: SoundBox { top_hz: 145.0, top_kg: 0.9, plate_mobility: 0.004, volume_m3: 0.05, plate_q: 22.0, bright_hz: 2600.0, seed: 0x44, ..board }, stretch: 90.0, bite: 0.5 },
        Shamisen => Plan { length: |m| (0.63 * (-(m - 50.0).max(0.0) / 12.0).exp2_s()).max(0.12), tension: 75.0, bend: 6.0e-4, decay: 2.5, hf: 2.2e-6, at: 0.09, pull_n: 9.0, let_go_ms: [0.30, 0.16], release: 9.0, neck: graze(0.0060, 5.0e4),
            body: SoundBox { top_hz: 330.0, top_q: 4.0, top_kg: 0.035, top_m2: 0.030, volume_m3: 0.0035, hole_radius_m: 0.012, air_q: 8.0, plate_from_hz: 520.0, plate_step_hz: 130.0, plate_q: 9.0, plate_mobility: 0.025, plate_m2: 0.018, bright_hz: 2600.0, seed: 0x45, ..board }, stretch: 120.0, bite: 0.35 },
        Sitar => Plan { length: |m| (0.89 * (-(m - 49.0).max(0.0) / 12.0).exp2_s()).max(0.2), tension: 62.0, bend: 6.0e-5, decay: 0.75, hf: 2.0e-7, at: 0.10, pull_n: 3.6, let_go_ms: [0.22, 0.12], release: 1.2, neck: graze(0.0030, 6.0e4), body: SoundBox { top_hz: 190.0, top_kg: 0.22, plate_q: 26.0, bright_hz: 3400.0, seed: 0x46, ..board }, stretch: 40.0, bite: 0.3 },
        Clavinet => Plan { length: |m| (0.60 * (-(m - 41.0) / 20.0).exp2_s()).clamp(0.09, 0.65), tension: 65.0, bend: 0.6e-4, decay: 1.1, hf: 3.0e-7, at: 0.03, pull_n: 9.0, let_go_ms: [0.40, 0.12], release: 40.0, neck: none, body: SoundBox { plate_mobility: 0.0006, top_kg: 6.0, seed: 0x47, ..board }, stretch: 60.0, bite: 0.0 },
        Pizzicato => Plan { length: |m| 0.33 * (-((m - 55.0).rem_euclid(7.0)) / 12.0).exp2_s() * if m < 55.0 { 2.0 } else { 1.0 }, tension: 52.0, bend: 1.2e-4, decay: 5.0, hf: 2.5e-6, at: 0.26, pull_n: 3.4, let_go_ms: [1.0, 0.35], release: 14.0, neck: none,
            body: SoundBox { top_hz: 440.0, top_q: 10.0, top_kg: 0.16, top_m2: 0.014, volume_m3: 0.0019, hole_radius_m: 0.020, air_q: 16.0, plate_from_hz: 720.0, plate_step_hz: 90.0, plate_to_hz: 11000.0, plate_q: 16.0, plate_mobility: 0.035, plate_m2: 0.010, bright_hz: 3000.0, bridge_hz: 2500.0, bridge_q: 1.6, seed: 0x71, ..board }, stretch: 30.0, bite: 0.0 },
    }
}
struct Voice { string: Box<FrettedString<LEN>>, id: u64, clock: u32, at_m: f32, pull: f32, hold: u32, go: u32, detune: f32, impedance: f32, knock: f32, /** How firmly the damper lies on the string, and will. */ mute: [f32; 2] }
pub struct Plucked { kind: Kind, rate: f32, voices: Vec<Voice>, body: SoundBoard<20>, pub ranks: Vec<f32>, wire: f32, seed: u32, clock: u32, even: Vec<f32> }
impl Plucked {
    pub fn new(kind: Kind, rate: f32) -> Self { let mut body = SoundBoard::new(); body.tune(&plan(kind).body, rate);
        let x: Vec<f32> = (0..(0.15 * rate) as usize).map(|i| { let y = body.process(if i == 0 { 1.0 } else { 0.0 }, 0.0).1; y[0] + y[1] }).collect(); body.reset();
        // The sound of a clavinet does not come from its body.
        let even = if kind == Clavinet { vec![1.0; 128] } else { crate::hands::even(&x, rate, 0.6) };
        Self { kind, rate, voices: vec![], body, ranks: vec![0.0], wire: 0.0, seed: 1, clock: 0, even } }
    pub fn note(&mut self, id: u64, midi: f32, vel: f32) { for r in self.ranks.clone() { self.one(id, midi + r, vel); } }
    fn one(&mut self, id: u64, midi: f32, vel: f32) {
        let p = plan(self.kind); let length = (p.length)(midi); let f = 440.0 * ((midi - 69.0) / 12.0).exp2_s(); let c = 2.0 * length * f;
        // A string that would be too heavy or light gets another tension, as in a real set.
        let tension = p.tension * (length / (p.length)(60.0)).powf_s(0.35);
        let spec = FrettedStringSpec { open_midi: midi, length_m: length, mass_kg_per_m: tension / (c * c), inharmonicity: 9.8696 * p.bend * (length / (p.length)(60.0)).powi(2).min(1.0) / (tension * length * length), decay: p.decay * (f / 262.0).powf_s(0.45), decay_hf: p.hf, stopped_decay: 0.0, stopped_decay_hf: 0.0, detune_cents: 0.6, turn_rate: 0.8, elasticity: p.stretch, neck: p.neck };
        let mut string = Box::new(FrettedString::<LEN>::new(spec)); string.prepare(self.rate); string.note(midi, 0.0);
        let impedance = string.impedance();
        let soft = p.let_go_ms[0] + (p.let_go_ms[1] - p.let_go_ms[0]) * vel;
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let place = 1.0 + 0.08 * (self.seed >> 16) as f32 / 65536.0;
        self.voices.push(Voice { string, id, clock: 0, at_m: p.at * place * length, pull: self.even[(midi + 0.5).clamp(0.0, 127.0) as usize] * p.pull_n * (0.12 + 0.88 * vel * vel) * (length / (p.length)(60.0)).powf_s(0.5).min(1.6), hold: (0.005 * self.rate) as u32, go: (soft * 1e-3 * self.rate).max(2.0) as u32, detune: 0.0, impedance, knock: p.bite * vel, mute: [0.0; 2] });
        if self.voices.len() > 24 { self.voices.remove(0); }
    }
    pub fn off(&mut self, id: u64) { let r = plan(self.kind).release; for v in &mut self.voices { if v.id == id { v.mute[1] = r; } } }
    pub fn bend(&mut self, id: u64, midi: f32) { for v in &mut self.voices { if v.id == id { v.string.set_pitch(midi + v.detune); } } }
    pub fn next(&mut self) -> [f32; 2] {
        let mut force = 0.0; let mut z = 0.0; let mut wire = 0.0;
        for v in &mut self.voices {
            let t = v.clock; v.clock += 1;
            if t % 4 == 0 && v.mute[0] != v.mute[1] { let d = v.mute[1] - v.mute[0]; v.mute[0] = if d.abs() < 1e-3 * v.mute[1] { v.mute[1] } else { v.mute[0] + d * (4.0 * 60.0 / self.rate) }; v.string.set_mute(v.mute[0], v.mute[0] * 2e-7); }
            let f = if t < v.hold { let x = t as f32 / v.hold as f32; v.pull * x * x * (3.0 - 2.0 * x) } else if t < v.hold + v.go { let x = (t - v.hold) as f32 / v.go as f32; v.pull * (0.5 + 0.5 * (std::f32::consts::PI * x).cos_s()) } else { 0.0 };
            // A plectrum that goes on into the skin or the wood behind the string.
            let after = t.saturating_sub(v.hold) as f32 / self.rate; let hit = if t >= v.hold && after < 0.0025 { v.knock * (after * 1256.6).sin_s().max(0.0) * 6.0 } else { 0.0 };
            let b = v.string.tick(&Push { force: [f * 0.8, f * 0.6], distance_m: v.at_m, ..Default::default() });
            force += b[0] + 0.25 * b[1] + hit; z += v.impedance * 1.0625;
            if self.kind == Clavinet { let l = v.string.spec().length_m; wire += v.string.speed_at(0.16 * l)[0] - 0.7 * v.string.speed_at(0.30 * l)[0]; }
        }
        let (speed, out) = self.body.process(force, z);
        for v in &mut self.voices { v.string.move_bridge([speed, 0.25 * speed]); }
        self.clock = self.clock.wrapping_add(1);
        if self.clock % 1024 == 0 { let most = self.rate as u32 / 10; self.voices.retain(|v| v.clock < most || v.string.is_awake()); }
        if self.kind == Clavinet { let k = 1.0 - (-2.0 * std::f32::consts::PI * 4800.0 / self.rate).exp_s(); self.wire += (wire * 0.1 - self.wire) * k; return [self.wire; 2]; }
        out
    }
}
