//! Harp, harpsichord, koto, shamisen, sitar, clavinet and pizzicato: strings and bodies of `plucked-string-core` with their own sizes.
use crate::same::Same;
use plucked_string_core::{fretted_string::*, sound_box::*};
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Kind { Harp, Harpsichord, Koto, Shamisen, Sitar, Clavinet, Pizzicato }
use Kind::*;
const LEN: usize = 4096;
#[derive(Copy, Clone)]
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
        Shamisen => Plan { length: |m| (0.63 * (-(m - 50.0).max(0.0) / 12.0).exp2_s()).max(0.12), tension: 75.0, bend: 6.0e-4, decay: 2.5, hf: 2.2e-6, at: 0.09, pull_n: 5.0, let_go_ms: [0.36, 0.22], release: 9.0, neck: graze(0.0060, 5.0e4),
            body: SoundBox { top_hz: 330.0, top_q: 4.0, top_kg: 0.035, top_m2: 0.030, volume_m3: 0.0035, hole_radius_m: 0.012, air_q: 8.0, plate_from_hz: 520.0, plate_step_hz: 130.0, plate_q: 9.0, plate_mobility: 0.025, plate_m2: 0.018, bright_hz: 2600.0, seed: 0x45, ..board }, stretch: 120.0, bite: 0.10 },
        Sitar => Plan { length: |m| (0.89 * (-(m - 49.0).max(0.0) / 12.0).exp2_s()).max(0.2), tension: 62.0, bend: 6.0e-5, decay: 0.75, hf: 2.0e-7, at: 0.10, pull_n: 1.0, let_go_ms: [0.70, 0.45], release: 1.2, neck: graze(0.0030, 3.0e4), body: SoundBox { top_hz: 190.0, top_kg: 0.22, plate_q: 26.0, bright_hz: 3400.0, seed: 0x46, ..board }, stretch: 40.0, bite: 0.0 },
        Clavinet => Plan { length: |m| (0.60 * (-(m - 41.0) / 20.0).exp2_s()).clamp(0.09, 0.65), tension: 65.0, bend: 0.6e-4, decay: 1.1, hf: 3.0e-7, at: 0.03, pull_n: 9.0, let_go_ms: [0.40, 0.12], release: 40.0, neck: none, body: SoundBox { plate_mobility: 0.0006, top_kg: 6.0, seed: 0x47, ..board }, stretch: 60.0, bite: 0.0 },
        Pizzicato => Plan { length: |m| 0.33 * (-(within(m - 55.0, 7.0)) / 12.0).exp2_s() * if m < 55.0 { 2.0 } else { 1.0 }, tension: 52.0, bend: 1.2e-4, decay: 5.0, hf: 2.5e-6, at: 0.26, pull_n: 3.4, let_go_ms: [1.0, 0.35], release: 14.0, neck: none,
            body: SoundBox { top_hz: 440.0, top_q: 10.0, top_kg: 0.16, top_m2: 0.014, volume_m3: 0.0019, hole_radius_m: 0.020, air_q: 16.0, plate_from_hz: 720.0, plate_step_hz: 90.0, plate_to_hz: 11000.0, plate_q: 16.0, plate_mobility: 0.035, plate_m2: 0.010, bright_hz: 3000.0, bridge_hz: 2500.0, bridge_q: 1.6, seed: 0x71, ..board }, stretch: 30.0, bite: 0.0 },
    }
}
/// The strings that can sound at once.
const MOST: usize = 24;
struct Voice { string: FrettedString<LEN>, midi: f32, id: u64, clock: u32, at_m: f32, pull: f32, hold: u32, go: u32, detune: f32, impedance: f32, knock: f32, /** How firmly the damper lies on the string, and will. */ mute: [f32; 2] }
/// Lives in zeroed memory, because it is large for a small stack. `init` makes it ready.
pub struct Plucked { kind: Kind, rate: f32, plan: Option<Plan>, voices: [Voice; MOST], /** Which of them sound, in the order in which they began. */ order: [u8; MOST], count: usize, body: SoundBoard<20>, /** Strings for each key, in semitones from it. Of pizzicato each is a player of the section. */ pub ranks: [f32; 3], pub rank_count: usize, wire: f32, seed: u32, clock: u32, even: Option<&'static [f32; 128]>, quick: f32 }
impl Plucked {
    #[cfg(feature = "practice")]
    pub fn new(kind: Kind, rate: f32) -> std::boxed::Box<Self> { let mut p = crate::zeroed::<Self>(); p.init(kind, rate); p }
    /// Makes the instrument, whatever was here before.
    pub fn init(&mut self, kind: Kind, rate: f32) {
        // SAFETY: numbers, flags, arrays of them, and enums and options that are written below.
        unsafe { core::ptr::write_bytes(self as *mut Self, 0, 1) };
        let p = plan(kind); self.body.tune(&p.body, rate); (self.kind, self.rate, self.plan, self.rank_count, self.seed) = (kind, rate, Some(p), 1, 1);
        if kind == Pizzicato { (self.ranks, self.rank_count) = ([0.0, 0.05, -0.04], 3); }
        self.even = crate::hands::plucked(kind); self.quick = 1.0 - (-2.0 * core::f32::consts::PI * 4800.0 / rate).exp_s();
    }
    /// The answer of the body to one push, for the table of `hands`.
    #[cfg(feature = "practice")]
    pub fn tap(kind: Kind, rate: f32) -> std::vec::Vec<f32> { let mut body = SoundBoard::<20>::new(); body.tune(&plan(kind).body, rate); (0..(0.15 * rate) as usize).map(|i| { let y = body.process(if i == 0 { 1.0 } else { 0.0 }, 0.0).1; y[0] + y[1] }).collect() }
    pub fn note(&mut self, id: u64, midi: f32, vel: f32) { for r in 0..self.rank_count { self.one(id, midi + self.ranks[r], vel, r); } }
    fn one(&mut self, id: u64, midi: f32, vel: f32, rank: usize) {
        let Some(p) = self.plan else { return }; let length = (p.length)(midi); let f = 440.0 * ((midi - 69.0) / 12.0).exp2_s(); let c = 2.0 * length * f;
        // A string that would be too heavy or light gets another tension, as in a real set.
        let tension = p.tension * (length / (p.length)(60.0)).powf_s(0.35);
        let spec = FrettedStringSpec { open_midi: midi, length_m: length, mass_kg_per_m: tension / (c * c), inharmonicity: 9.8696 * p.bend * (length / (p.length)(60.0)).powi(2).min(1.0) / (tension * length * length), decay: p.decay * (f / 262.0).powf_s(0.45), decay_hf: p.hf, stopped_decay: 0.0, stopped_decay_hf: 0.0, detune_cents: 0.6, turn_rate: 0.8, elasticity: p.stretch, neck: p.neck };
        // Where a string for this key sounds already it is plucked again. Else another is put on, and if none is free the one that began first goes.
        let known = self.order[..self.count].iter().position(|i| self.voices[*i as usize].midi == midi);
        let slot = match known { Some(at) => self.order[at], None => { if self.count == MOST { self.drop_at(0); } let free = (0..MOST as u8).find(|i| !self.order[..self.count].contains(i)).unwrap_or(0);
            let string = &mut self.voices[free as usize].string; string.refit(spec); string.prepare(self.rate); string.note(midi, 0.0); self.order[self.count] = free; self.count += 1; free } };
        let v = &mut self.voices[slot as usize]; let impedance = v.string.impedance();
        let soft = p.let_go_ms[0] + (p.let_go_ms[1] - p.let_go_ms[0]) * vel;
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let place = 1.0 + 0.08 * (self.seed >> 16) as f32 / 65536.0;
        // A section does not let go in the same moment.
        let late = if self.kind == Pizzicato { [0.0, 0.006, 0.013][rank] } else { 0.0 };
        // Nearer to the end than half a step of the string nothing would be plucked: the push and its echo fall on the same place.
        let at = (p.at * place * length).max(0.55 * c / self.rate);
        (v.id, v.midi, v.clock, v.at_m, v.pull, v.hold, v.go, v.detune, v.impedance, v.knock) = (id, midi, 0, at, self.even.map_or(1.0, |e| e[(midi + 0.5).clamp(0.0, 127.0) as usize]) * p.pull_n * (0.12 + 0.88 * vel * vel) * (length / (p.length)(60.0)).powf_s(0.5).min(1.6), ((0.005 + late) * self.rate) as u32, (soft * 1e-3 * self.rate).max(2.0) as u32, 0.0, impedance, p.bite * vel);
        // The damper leaves the string a moment before it is plucked. All at once would be a step in the wave that still runs. Nor does it take
        // more from high partials than from low ones: such a loss also delays the wave, and would squeeze it when the damper leaves.
        v.mute[1] = 0.0; if known.is_none() { v.mute[0] = 0.0; v.string.set_mute(0.0, 0.0); }
    }
    fn drop_at(&mut self, at: usize) { self.order.copy_within(at + 1..self.count, at); self.count -= 1; }
    pub fn silent(&self) -> bool { self.count == 0 && self.body.is_still() }
    pub fn off(&mut self, id: u64) { let r = self.plan.map_or(0.0, |p| p.release); for v in &mut self.voices { if v.id == id { v.mute[1] = r; } } }
    pub fn bend(&mut self, id: u64, midi: f32) { for v in &mut self.voices { if v.id == id { v.string.set_pitch(midi + v.detune); } } }
    pub fn next(&mut self) -> [f32; 2] {
        let mut force = 0.0; let mut z = 0.0; let mut wire = 0.0;
        for i in 0..self.count { let v = &mut self.voices[self.order[i] as usize];
            let t = v.clock; v.clock += 1;
            if t % 4 == 0 && v.mute[0] != v.mute[1] { let d = v.mute[1] - v.mute[0]; v.mute[0] = if d.abs() < 1e-3 * v.mute[1].max(1.0) { v.mute[1] } else { v.mute[0] + d * (4.0 * if d < 0.0 { 1000.0 } else { 60.0 } / self.rate) }; v.string.set_mute(v.mute[0], 0.0); }
            let f = if t < v.hold { let x = t as f32 / v.hold as f32; v.pull * x * x * (3.0 - 2.0 * x) } else if t < v.hold + v.go { let x = (t - v.hold) as f32 / v.go as f32; v.pull * (0.5 + 0.5 * (core::f32::consts::PI * x).cos_s()) } else { 0.0 };
            // A plectrum that goes on into the skin or the wood behind the string.
            let after = t.saturating_sub(v.hold) as f32 / self.rate; let hit = if t >= v.hold && after < 0.0025 { v.knock * (after * 1256.6).sin_s().max(0.0) * 6.0 } else { 0.0 };
            let b = v.string.tick(&Push { force: [f * 0.8, f * 0.6], distance_m: v.at_m, ..Default::default() });
            force += b[0] + 0.25 * b[1] + hit; z += v.impedance * 1.0625;
            if self.kind == Clavinet { let l = v.string.spec().length_m; wire += v.string.speed_at(0.16 * l)[0] - 0.7 * v.string.speed_at(0.30 * l)[0]; }
        }
        let (speed, out) = self.body.process(force, z);
        for i in 0..self.count { self.voices[self.order[i] as usize].string.move_bridge([speed, 0.25 * speed]); }
        self.clock = self.clock.wrapping_add(1);
        if self.clock % 1024 == 0 { let most = self.rate as u32 / 10; let mut i = 0; while i < self.count { let v = &self.voices[self.order[i] as usize]; if v.clock < most || v.string.is_awake() { i += 1; } else { self.drop_at(i); } } }
        if self.kind == Clavinet { self.wire += (wire * 0.1 - self.wire) * self.quick; return [self.wire; 2]; }
        out
    }
}
/// The rest of a division, never negative.
fn within(x: f32, of: f32) -> f32 { let r = x % of; if r < 0.0 { r + of } else { r } }
