//! Bars that are struck: tines, plates and wood. A mallet with a mass presses its felt, wood or rubber into the bar and is thrown back; the
//! modes of the bar are solved with it at four times the rate.
use crate::same::Same;
use plucked_string_core::{math::Rng, simd::F32x4 as V};
use core::f32::consts::{PI, TAU};
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Kind { Marimba, Xylophone, Vibraphone, Glockenspiel, Celesta, MusicBox, Kalimba, ElectricPiano }
use Kind::*;
struct Plan { ratios: [f32; 8], /** T60 in s of the lowest mode at middle C, how it falls with the note, and with the mode. */ t60: f32, fall: f32, mode_fall: f32, mass: f32, stiff: f32, bar_kg: f32, at: f32, tube: f32, knock: f32, room: f32 }
fn plan(k: Kind) -> Plan {
    // A free bar has 1 : 2.756 : 5.404 : 8.933; an arch cut under it tunes the second mode. A clamped tongue has 1 : 6.267 : 17.55.
    let free = [1.0, 2.756, 5.404, 8.933, 13.34, 18.64, 24.8, 31.9];
    let tongue = [1.0, 6.267, 17.55, 34.39, 5.4, 9.1, 0.0, 0.0];
    match k {
        Marimba => Plan { ratios: [1.0, 3.95, 9.24, 16.3, 24.2, 33.5, 2.6, 6.1], t60: 1.7, fall: 0.95, mode_fall: 1.0, mass: 0.030, stiff: 1.6e5, bar_kg: 0.35, at: 0.46, tube: 1.0, knock: 0.25, room: 0.3 },
        Xylophone => Plan { ratios: [1.0, 3.0, 6.3, 10.8, 16.5, 23.4, 2.2, 5.1], t60: 0.75, fall: 0.8, mode_fall: 0.6, mass: 0.022, stiff: 6.0e6, bar_kg: 0.16, at: 0.40, tube: 0.7, knock: 0.5, room: 0.3 },
        Vibraphone => Plan { ratios: [1.0, 4.0, 10.2, 17.5, 26.0, 35.0, 2.9, 6.8], t60: 9.0, fall: 0.6, mode_fall: 1.1, mass: 0.028, stiff: 4.0e5, bar_kg: 0.30, at: 0.44, tube: 0.9, knock: 0.08, room: 0.2 },
        Glockenspiel => Plan { ratios: free, t60: 10.0, fall: 0.45, mode_fall: 0.55, mass: 0.012, stiff: 1.5e6, bar_kg: 0.09, at: 0.36, tube: 0.0, knock: 0.15, room: 0.1 },
        Celesta => Plan { ratios: free, t60: 3.4, fall: 0.6, mode_fall: 0.9, mass: 0.008, stiff: 6.0e5, bar_kg: 0.10, at: 0.42, tube: 0.8, knock: 0.25, room: 0.5 },
        MusicBox => Plan { ratios: tongue, t60: 4.0, fall: 0.7, mode_fall: 0.6, mass: 0.0, stiff: 0.0, bar_kg: 0.01, at: 0.96, tube: 0.0, knock: 0.35, room: 0.8 },
        Kalimba => Plan { ratios: [1.0, 5.6, 14.7, 27.0, 2.9, 8.7, 0.0, 0.0], t60: 1.6, fall: 0.7, mode_fall: 0.8, mass: 0.0, stiff: 0.0, bar_kg: 0.01, at: 0.93, tube: 0.0, knock: 0.6, room: 1.0 },
        ElectricPiano => Plan { ratios: [1.0, 7.1, 19.8, 38.0, 1.0013, 3.2, 0.0, 0.0], t60: 11.0, fall: 0.75, mode_fall: 1.2, mass: 0.016, stiff: 1.6e5, bar_kg: 0.05, at: 0.55, tube: 0.0, knock: 0.12, room: 0.0 },
    }
}
pub struct Bar { kind: Kind, rate: f32, y: [V; 2], v: [V; 2], c: [V; 2], s: [V; 2], k_in: [V; 2], w: [V; 2], place: [V; 2], damp: V, damp_to: V, hammer: (f32, f32), mass: f32, stiff: f32, touching: u32, tube: [f32; 2], room: [[f32; 2]; 3], knock: f32, rng: Rng, pub fan_hz: f32, /** How hard the mallet or hammer is, as a factor of what is usual. Heard from the next stroke on. */ pub hard: f32, fan: f32, /** How much the fan shuts the tube: it takes some time to start and to come to rest open. Below 0 before the first sound. */ fanned: f32, f: f32, gain: f32, loud: f32, flux: f32, pull: u32, pulled: u32, /** How far the tip of a tine swings past the magnet, and how loud that is at its pitch. */ coil: [f32; 2], /** What `plan` says of the tube, the knock and the room. */ tube_part: f32, room_part: f32 }
impl Bar {
    pub fn new(kind: Kind, rate: f32) -> Self { let z = [V::splat(0.0); 2]; Self { kind, rate, y: z, v: z, c: z, s: z, k_in: z, w: z, place: z, damp: V::splat(1.0), damp_to: V::splat(1.0), hammer: (0.0, 0.0), mass: 0.0, stiff: 0.0, touching: 0, tube: [0.0; 2], room: [[0.0; 2]; 3], knock: 0.0, rng: Rng::new(0xba5), fan_hz: 0.0, hard: 1.0, fanned: -1.0, fan: if kind == ElectricPiano { 1.0 / (1.0 + 0.42 * 0.42) } else { 0.0 }, f: 440.0, gain: 0.0, loud: 0.0, flux: 0.0, pull: 0, pulled: 0, coil: [1.0; 2], tube_part: 0.0, room_part: 0.0 } }
    pub fn note(&mut self, midi: f32, vel: f32) {
        let p = plan(self.kind); let f = 440.0 * ((midi - 69.0) / 12.0).exp2_s(); let dt = 1.0 / (4.0 * self.rate);
        self.f = f; self.loud = vel; (self.tube_part, self.room_part, self.coil) = (p.tube, p.room, [(f / 262.0).powf_s(0.55), TAU * f.powf_s(0.9)]);
        let t = p.t60 * (262.0 / f).powf_s(p.fall);
        let mut place = [0.0f32; 8]; let (mut c, mut s, mut kin, mut w) = ([0.0f32; 8], [0.0f32; 8], [0.0f32; 8], [0.0f32; 8]);
        let kg = p.bar_kg * (262.0 / f).sqrt();
        for i in 0..8 {
            let r = p.ratios[i]; let hz = r * f;
            if r == 0.0 || hz > 0.45 * self.rate { continue; }
            let t = if (r - 1.0).abs() < 0.01 { t } else { (t / r.powf_s(p.mode_fall)).min(t) } * if i >= 4 && p.ratios[i] < p.ratios[3] && !matches!(self.kind, Glockenspiel | Celesta) { 0.35 } else { 1.0 };
            let d = (-6.91 * dt / t).exp_s(); let a = TAU * hz * dt;
            // Shape of a bending bar where it is struck.
            let shape = if i == 0 { 1.0 } else { ((i as f32 + 1.0) * PI * p.at).cos_s().abs().max(0.12) } * if r < p.ratios[3] && i >= 4 && self.kind != Glockenspiel && self.kind != Celesta { 0.3 } else { 1.0 };
            c[i] = d * a.cos_s(); s[i] = d * a.sin_s(); kin[i] = shape / kg; w[i] = shape; place[i] = shape / (TAU * hz);
        }
        let four = |x: &[f32; 8]| [V::new([x[0], x[1], x[2], x[3]]), V::new([x[4], x[5], x[6], x[7]])];
        (self.c, self.s, self.k_in, self.w) = (four(&c), four(&s), four(&kin), four(&w));
        self.place = four(&place); (self.damp, self.damp_to) = (V::splat(1.0), V::splat(1.0));
        let small = (262.0 / f).powf_s(0.35);
        self.mass = p.mass * small; self.stiff = p.stiff * self.hard * (f / 262.0).powf_s(0.8);
        let speed = 0.35 + 3.2 * vel.powf_s(1.5);
        if p.mass > 0.0 { let bar = (self.place[0] * self.y[0]).sum() + (self.place[1] * self.y[1]).sum(); self.hammer = (bar - 1e-6, speed); self.touching = 1; }
        else { // Pulled aside by a finger or a pin, and let go.
            self.pull = (0.004 * 4.0 * self.rate) as u32; self.pulled = self.pull; }
        self.gain = kg * f.sqrt() * 0.05 / (p.mass.max(0.004) * 6.0);
        self.knock = p.knock * vel * vel.sqrt();
    }
    pub fn off(&mut self) { let short = match self.kind { Marimba | Xylophone | Glockenspiel | MusicBox | Kalimba => return, Vibraphone => 0.35, _ => 0.16 }; self.damp_to = V::splat((-6.91 / (4.0 * self.rate) / short).exp_s()); }
    pub fn next(&mut self) -> f32 {
        let dt = 1.0 / (4.0 * self.rate);
        let mut hit = 0.0;
        // A damper of felt comes to rest in a few ms.
        self.damp = self.damp + (self.damp_to - self.damp) * V::splat((250.0 / self.rate).min(1.0));
        for _ in 0..4 {
            let mut force = 0.0;
            if self.touching > 0 {
                let bar = (self.place[0] * self.y[0]).sum() + (self.place[1] * self.y[1]).sum();
                let depth = self.hammer.0 - bar;
                if depth > 0.0 { let bv = (self.w[0] * self.v[0]).sum() + (self.w[1] * self.v[1]).sum();
                    // Felt and yarn get harder as they are pressed.
                    force = (self.stiff * depth * (1.0 + (depth * 900.0).min(6.0)) * (1.0 + 0.0004 * (self.hammer.1 - bv).clamp(-900.0, 900.0))).max(0.0); self.touching = 2; }
                else if self.touching == 2 && self.hammer.1 < 0.0 { self.touching = 0; }
                self.hammer.1 -= force / self.mass * dt; self.hammer.0 += self.hammer.1 * dt;
            }
            if self.pull > 0 { self.pull -= 1; let t = 1.0 - self.pull as f32 / self.pulled as f32; force = 0.4 * (0.25 + self.loud) * (0.5 - 0.5 * (PI * t).cos_s()) * (self.f / 262.0).sqrt(); }
            // Speed, and place times its angular frequency, turn as a pair.
            for b in 0..2 { let (q, v) = (self.y[b], self.v[b] + self.k_in[b] * V::splat(force * dt)); let nq = q * self.c[b] + v * self.s[b]; let nv = v * self.c[b] - q * self.s[b]; self.y[b] = nq * self.damp; self.v[b] = nv * self.damp; }
            hit += force;
        }
        // What is heard is the speed of the wood or metal, weighed by how well each mode moves the air.
        let radiate = [V::new([1.0, 1.3, 1.1, 0.9]), V::new([0.3, 0.25, 0.4, 0.3])];
        let speed = (self.v[0] * self.w[0] * radiate[0]).sum() + (self.v[1] * self.w[1] * radiate[1]).sum();
        let grain = self.rng.next_bipolar();
        self.flux += (hit * 0.25 * (0.6 + 0.4 * grain) - self.flux) * 0.25;
        let knock = self.flux * self.knock * 0.0025 / (1.0 + self.stiff * 1e-6);
        if self.kind == ElectricPiano {
            // The tip swings past a magnet: the flux through the coil is a bell curve, and its change is the sound.
            let q = (self.y[0] * self.place[0] * V::new([1.0, 0.13, 0.05, 0.02])).sum() + (self.y[1] * self.place[1] * V::new([0.35, 0.2, 0.0, 0.0])).sum();
            let u = 0.42 + q * 900.0 * self.coil[0];
            let flux = 1.0 / (1.0 + u * u); let out = (flux - self.fan) * self.rate / self.coil[1]; self.fan = flux;
            return out * 0.45 + knock * 0.3;
        }
        let x = speed * self.gain;
        // The tube under the bar, tuned to it, takes part of its sound and throws it out; a fan opens and shuts it.
        let g = TAU * self.f / self.rate; let q = 0.05;
        self.tube[0] += g * self.tube[1]; let band = x * q * 2.0 - self.tube[0] - self.tube[1] * q; self.tube[1] += g * band;
        self.fan = (self.fan + self.fan_hz / self.rate).fract();
        let to = if self.fan_hz > 0.0 { 1.0 } else { 0.0 };
        if self.fanned != to { let way = to - self.fanned; self.fanned = if self.fanned < 0.0 || way.abs() < 1e-3 { to } else { self.fanned + way * 20.0 / self.rate }; }
        let turn = if self.fanned == 0.0 { 1.0 } else { 0.55 + 0.45 * (TAU * self.fan).cos_s() };
        let open = if self.fanned == 1.0 { turn } else { 1.0 - self.fanned * (1.0 - turn) };
        let mut y = x * (0.6 - 0.15 * self.tube_part) + self.tube[1] * self.tube_part * 0.6 * open + knock;
        for (i, (hz, q, a)) in [(230.0, 5.0, 0.5), (610.0, 7.0, 0.35), (1450.0, 6.0, 0.25)].into_iter().enumerate() { let g = TAU * hz / self.rate; let r = &mut self.room[i]; r[0] += g * r[1]; let b = x + knock * 4.0 - r[0] - r[1] / q; r[1] += g * b; y += r[1] * a * self.room_part / q; }
        y
    }
}
