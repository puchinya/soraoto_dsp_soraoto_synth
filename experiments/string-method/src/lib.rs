//! Prototypes that compare ways to compute a string which hits its frets. Values are in SI units.
//! Kept as the record of a decision; the product does not use this code.
pub mod acoustic_bass;
mod ukulele;
mod mandolin;
mod banjo;
mod twelve_string;
mod upright_bass;
pub mod bass;
pub mod electric;
pub mod modal;
pub mod waveguide;

pub const MAX_FRETS: usize = 24;

#[derive(Clone, Copy)]
pub struct StringSpec {
    pub f0: f64,
    pub length: f64,
    pub mass_per_m: f64,
    /// Inharmonicity: f_m = m f0 sqrt(1 + B m^2)
    pub b: f64,
    /// Decay rate in 1/s: s0 + s1 f^2
    pub s0: f64,
    pub s1: f64,
}

impl StringSpec {
    pub const BASS_E: Self = Self { f0: 41.203, length: 0.864, mass_per_m: 0.0354, b: 5.0e-5, s0: 0.86, s1: 6.7e-7 };
    pub const BASS_G: Self = Self { f0: 97.999, length: 0.864, mass_per_m: 0.0067, b: 3.0e-5, s0: 1.0, s1: 5.0e-7 };
    pub const GUITAR_E: Self = Self { f0: 82.407, length: 0.648, mass_per_m: 0.0068, b: 6.0e-5, s0: 1.2, s1: 6.0e-7 };
    pub fn c(&self) -> f64 { 2.0 * self.length * self.f0 }
    pub fn partial(&self, m: usize) -> f64 {
        let m = m as f64;
        m * self.f0 * ((1.0 + self.b * m * m) / (1.0 + self.b)).sqrt()
    }
    pub fn sigma(&self, f: f64) -> f64 { self.s0 + self.s1 * f * f }
}

/// Distance of the frets from the bridge as a part of the length, and their clearance in metres.
pub fn frets(count: usize) -> [(f64, f64); MAX_FRETS] {
    let mut out = [(0.0, 0.0); MAX_FRETS];
    for (k, o) in out.iter_mut().enumerate().take(count) {
        let from_bridge = 2f64.powf(-((k + 1) as f64) / 12.0);
        *o = (from_bridge, 0.0004 + 0.0020 * (1.0 - from_bridge));
    }
    out
}

pub const FRET_STIFFNESS: f64 = 1.0e6;

#[derive(Clone, Copy)]
pub enum Play { Soft, Hard, Slap }

/// Force of the finger in newtons at time `t`.
pub fn force(play: Play, t: f64) -> f64 {
    let ramp = |rise: f64, fall: f64| {
        if t < rise { 0.5 - 0.5 * (std::f64::consts::PI * t / rise).cos() }
        else if t < rise + fall { 0.5 + 0.5 * (std::f64::consts::PI * (t - rise) / fall).cos() }
        else { 0.0 }
    };
    match play {
        Play::Soft => 0.35 * ramp(0.008, 0.0004),
        Play::Hard => 9.0 * ramp(0.008, 0.0004),
        Play::Slap => -40.0 * ramp(0.0015, 0.0015),
    }
}
pub const PLUCK_AT: f64 = 0.16;

/// The string of the product with the values of `s`.
pub fn product(s: &StringSpec, fret_count: usize) -> Box<Product> {
    use plucked_string_core::fretted_string::*;
    let mut p = Box::new(FrettedString::new(FrettedStringSpec {
        open_midi: (69.0 + 12.0 * (s.f0 / 440.0).log2()) as f32, length_m: s.length as f32, mass_kg_per_m: s.mass_per_m as f32,
        inharmonicity: s.b as f32, decay: s.s0 as f32, decay_hf: s.s1 as f32, stopped_decay: 0.0, stopped_decay_hf: 0.0, detune_cents: 0.0, turn_rate: 0.0, elasticity: 0.0,
        neck: Neck { surface: if fret_count > 0 { NeckSurface::Frets(fret_count as u8) } else { NeckSurface::None }, nut_height_m: 0.0004,
            bridge_height_m: 0.0024, stiffness: FRET_STIFFNESS as f32, loss: 0.0 },
    }));
    p.prepare(48_000.0);
    p
}
pub type Product = plucked_string_core::fretted_string::FrettedString<2048>;
pub fn play_product(p: &mut Product, s: &StringSpec, force: &[f32], out: &mut [f32]) {
    use plucked_string_core::fretted_string::Push;
    for (f, o) in force.iter().zip(out) {
        *o = p.tick(&Push { force: [*f, 0.4 * *f], distance_m: (PLUCK_AT * s.length) as f32, ..Push::default() })[0];
        core::hint::black_box(p.speed_at(0.0864));
    }
}

// ---- load measurement in wasm ----
use core::ptr::addr_of_mut;
static mut WG: Vec<waveguide::Waveguide> = Vec::new();
static mut MD: Vec<modal::Modal> = Vec::new();
static mut PR: Vec<(Box<Product>, StringSpec)> = Vec::new();
static mut SINK: f32 = 0.0;

fn spec_of(i: u32) -> StringSpec {
    let e = StringSpec::BASS_E; let g = StringSpec::BASS_G; let x = i as f64 / 3.0;
    let l = |a: f64, b: f64| a * (b / a).powf(x);
    StringSpec { f0: l(e.f0, g.f0), length: e.length, mass_per_m: l(e.mass_per_m, g.mass_per_m), b: l(e.b, g.b), s0: l(e.s0, g.s0), s1: l(e.s1, g.s1) }
}

#[no_mangle]
pub extern "C" fn setup(strings: u32, fret_count: u32, max_hz: f32) {
    unsafe {
        let (wg, md) = (&mut *addr_of_mut!(WG), &mut *addr_of_mut!(MD));
        wg.clear(); md.clear(); (*addr_of_mut!(PR)).clear();
        for i in 0..strings {
            (*addr_of_mut!(PR)).push((product(&spec_of(i % 4), fret_count as usize), spec_of(i % 4)));
            wg.push(waveguide::Waveguide::new(&spec_of(i % 4), 48_000.0, fret_count as usize));
            md.push(modal::Modal::new(&spec_of(i % 4), 48_000.0, fret_count as usize, max_hz as f64));
        }
    }
}
/// Renders `frames`; plucks hard every half second so that the frets keep being hit. Returns samples in contact.
#[no_mangle]
pub extern "C" fn run(method: u32, frames: u32, hard: u32) -> u32 {
    let mut f = [0.0f32; 24_000];
    for (n, v) in f.iter_mut().enumerate() {
        *v = force(if hard != 0 { Play::Hard } else { Play::Soft }, n as f64 / 48_000.0) as f32;
    }
    let mut contacts = 0;
    unsafe {
        let mut out = [0.0f32; 128];
        let mut n = 0usize;
        while n < frames as usize {
            let at = n % 23_936;
            let fc = &f[at..at + 128];
            if method == 0 { for s in (*addr_of_mut!(WG)).iter_mut() { s.process(fc, &mut out); SINK += out[0]; } }
            else if method == 2 { for (p, s) in (*addr_of_mut!(PR)).iter_mut() { play_product(p, s, fc, &mut out); SINK += out[0]; } }
            else { for s in (*addr_of_mut!(MD)).iter_mut() { s.process(fc, &mut out); SINK += out[0]; } }
            n += 128;
        }
        for s in (*addr_of_mut!(WG)).iter() { if method == 0 { contacts += s.contacts } }
        for s in (*addr_of_mut!(MD)).iter() { if method != 0 { contacts += s.contacts } }
    }
    contacts
}
#[no_mangle]
pub extern "C" fn sink() -> f32 { unsafe { SINK } }
