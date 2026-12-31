//! All magnetic pickups of an instrument, from the speeds of its strings to the voltage at its jack.

use crate::fretted_string::FrettedString;
use crate::math::{exp2_f32, exp_f32, ln_f32, LN_2};
use crate::pickup::{CoilSpec, ControlSpec, PickupCircuit, PoleSpec, Poles};
use crate::simd::F32x4;

pub const MAX_PICKUPS: usize = 3;
/// Two for each pickup.
const MAX_COILS: usize = 2 * MAX_PICKUPS;

#[derive(Copy, Clone, Debug)]
pub struct PickupProfile {
    /// Middle of the pickup, from the bridge.
    pub distance_m: f32,
    /// Distance between the two coils of a humbucker, 0 for a single coil.
    pub coil_spacing_m: f32,
    /// How much farther from the bridge the half under the low strings (from the third on) sits than the half under the high ones.
    pub split_m: f32,
    pub pole: PoleSpec,
    pub coil: CoilSpec,
    pub gain: f32,
}

/// Flux of a string against that of a wound fourth of a guitar. A thick string holds more steel, but its field does not grow as fast
/// as its mass.
pub fn magnetism(mass_kg_per_m: f32) -> f32 {
    exp2_f32(0.4 * ln_f32(mass_kg_per_m / 0.00196) / LN_2)
}

/// `GROUPS`: the strings in groups of four lanes.
pub struct PickupSet<const GROUPS: usize> {
    pickups: &'static [PickupProfile],
    sample_rate: f32,
    poles: [[Poles; GROUPS]; MAX_PICKUPS],
    /// How strongly each string works on the pickups.
    magnetism: [[f32; 4]; GROUPS],
    /// Part of each pickup now, and where the switch takes it.
    mix: [f32; MAX_PICKUPS],
    mix_target: [f32; MAX_PICKUPS],
    follow: f32,
    circuit: PickupCircuit,
    /// The coils that are heard: their pickup, and their distances from the bridge under the high and the low strings.
    coils: [(usize, [f32; 2]); MAX_COILS],
    coil_count: usize,
    vy: [[[f32; 4]; GROUPS]; MAX_PICKUPS],
    vx: [[[f32; 4]; GROUPS]; MAX_PICKUPS],
}

impl<const GROUPS: usize> PickupSet<GROUPS> {
    pub const fn new() -> Self {
        Self {
            pickups: &[],
            sample_rate: 48_000.0,
            poles: [[Poles::new(); GROUPS]; MAX_PICKUPS],
            magnetism: [[0.0; 4]; GROUPS],
            mix: [0.0; MAX_PICKUPS],
            mix_target: [0.0; MAX_PICKUPS],
            follow: 0.0,
            circuit: PickupCircuit::new(),
            coils: [(0, [0.0; 2]); MAX_COILS],
            coil_count: 0,
            vy: [[[0.0; 4]; GROUPS]; MAX_PICKUPS],
            vx: [[[0.0; 4]; GROUPS]; MAX_PICKUPS],
        }
    }

    pub fn prepare(&mut self, pickups: &'static [PickupProfile], sample_rate: f32) {
        self.pickups = pickups;
        self.sample_rate = sample_rate;
        self.follow = 1.0 - exp_f32(-1.0 / (0.005 * sample_rate));
        for (poles, p) in self.poles.iter_mut().zip(pickups) {
            for group in poles {
                group.prepare(&p.pole, sample_rate);
            }
        }
    }

    pub fn set_string(&mut self, s: usize, mass_kg_per_m: f32) {
        self.magnetism[s / 4][s % 4] = magnetism(mass_kg_per_m);
    }

    /// Silent, with the switch where it was set last.
    pub fn reset(&mut self) {
        for p in self.poles.iter_mut().flatten() {
            p.reset();
        }
        self.circuit.reset();
        self.mix = self.mix_target;
    }

    /// The part of each pickup. The circuit must be wired again afterwards.
    pub fn switch(&mut self, mix: [f32; MAX_PICKUPS]) {
        self.mix_target = mix;
    }

    /// Wires the pickups that are on to the controls. `volume` and `tone`: 0 to 1, as the knobs stand.
    pub fn wire(&mut self, controls: &ControlSpec, volume: f32, tone: f32) {
        let mut on = self.pickups.iter().zip(self.mix_target).filter(|(_, m)| *m > 0.0).map(|(p, _)| p.coil);
        let Some(first) = on.next() else { return };
        let coil = on.fold(first, |a, b| a.beside(&b));
        // The ear hears a control that turns evenly in decibels: an audio taper.
        let taper = |v: f32| if v >= 1.0 { 1.0 } else { 0.35 * v + 0.65 * v * v * v };
        self.circuit.set(&coil, controls, taper(volume), taper(tone), self.sample_rate);
    }

    /// Finds the coils that are heard, or were a moment ago. Call it before each block.
    pub fn begin_block(&mut self) {
        self.coil_count = 0;
        for (i, p) in self.pickups.iter().enumerate() {
            if self.mix_target[i] == 0.0 && self.mix[i] < 1e-4 {
                self.mix[i] = 0.0;
                continue;
            }
            for side in if p.coil_spacing_m > 0.0 { &[-0.5f32, 0.5][..] } else { &[0.0][..] } {
                let middle = p.distance_m + side * p.coil_spacing_m;
                self.coils[self.coil_count] = (i, [middle - 0.5 * p.split_m, middle + 0.5 * p.split_m]);
                self.coil_count += 1;
            }
        }
    }

    /// Call it for each string that is awake, after its `tick`.
    #[inline(always)]
    pub fn listen<const LEN: usize>(&mut self, s: usize, string: &FrettedString<LEN>) {
        for (pickup, distance_m) in &self.coils[..self.coil_count] {
            let v = string.speed_at(distance_m[(s >= 2) as usize]);
            self.vy[*pickup][s / 4][s % 4] += v[0];
            self.vx[*pickup][s / 4][s % 4] += v[1];
        }
    }

    /// Voltage at the jack for this sample. `top_speed`: how fast the pickups move with the top of the body.
    #[inline(always)]
    pub fn process(&mut self, top_speed: f32) -> f32 {
        let mut voltage = 0.0;
        for (i, p) in self.pickups.iter().enumerate() {
            self.mix[i] += (self.mix_target[i] - self.mix[i]) * self.follow;
            if self.mix[i] < 1e-5 {
                continue;
            }
            // Coils of a humbucker add up; the place of the string over them is their mean.
            let coils = if p.coil_spacing_m > 0.0 { 2.0 } else { 1.0 };
            let mean = F32x4::splat(1.0 / coils);
            let top = F32x4::splat(top_speed);
            let mut sum = F32x4::splat(0.0);
            for g in 0..GROUPS {
                let (vy, vx) = (F32x4::load(&self.vy[i][g]) * mean - top, F32x4::load(&self.vx[i][g]) * mean);
                sum = sum + F32x4::load(&self.magnetism[g]) * self.poles[i][g].process(vy, vx);
            }
            voltage += self.mix[i] * p.gain * coils * sum.sum();
        }
        self.vy = [[[0.0; 4]; GROUPS]; MAX_PICKUPS];
        self.vx = [[[0.0; 4]; GROUPS]; MAX_PICKUPS];
        self.circuit.process(voltage)
    }
}

impl<const GROUPS: usize> Default for PickupSet<GROUPS> {
    fn default() -> Self {
        Self::new()
    }
}
