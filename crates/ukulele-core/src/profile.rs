//! What the ukuleles are made of. SI units. The strings follow from their thickness and material, the bodies from their sizes and from
//! what was measured on the bridge of one.

use plucked_string_core::fretted_string::{FrettedStringSpec, Neck, NeckSurface};
use plucked_string_core::math::{midi_to_hz, sqrt_f32, PI, TWO_PI};
use plucked_string_core::sound_box::SoundBox;

pub const STRING_COUNT: usize = 4;
/// A, E, C and the G above the C. The fourth string is not the lowest.
pub const STANDARD_TUNING: [f32; STRING_COUNT] = [69.0, 64.0, 60.0, 67.0];
/// The fourth string an octave lower.
pub const LOW_G: f32 = 55.0;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// The smallest: short, bright and light.
    Soprano,
    Concert,
    /// The largest that is still tuned to G C E A: fuller and longer.
    Tenor,
}

impl Model {
    pub const ALL: [Self; 3] = [Self::Soprano, Self::Concert, Self::Tenor];

    pub fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 2) as usize]
    }

    pub fn scale_m(self) -> f32 {
        [0.345, 0.380, 0.432][self as usize]
    }

    pub fn frets(self) -> i32 {
        [15, 18, 19][self as usize]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StringSet {
    /// Clear nylon: round and warm.
    Nylon = 0,
    /// Heavier and so thinner: brighter and longer.
    Fluorocarbon = 1,
}

// Mean mobility and spacing of the plate modes as Elie and others measured them on a ukulele (Forum Acusticum 2011). The highest modes
// stand for more than one. The resonances of the top lie between two notes, so that no note dies at once.
const SOPRANO: SoundBox = SoundBox {
    top_hz: 413.0, top_q: 15.0, top_kg: 0.026, top_m2: 0.0092, volume_m3: 0.00160, hole_radius_m: 0.0215, air_q: 20.0,
    plate_from_hz: 640.0, plate_step_hz: 72.0, plate_to_hz: 11_000.0, plate_q: 34.0, plate_mobility: 0.0110,
    plate_m2: 0.0340, bright_hz: 5000.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.40, 0.24], [0.36, 0.30]], seed: 0x0e1e_4064,
};

const CONCERT: SoundBox = SoundBox {
    top_hz: 340.5, top_q: 15.0, top_kg: 0.033, top_m2: 0.0122, volume_m3: 0.00215, hole_radius_m: 0.0250, air_q: 20.0,
    plate_from_hz: 540.0, plate_step_hz: 64.0, plate_to_hz: 10_500.0, plate_q: 35.0, plate_mobility: 0.0100,
    plate_m2: 0.0450, bright_hz: 4700.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.42, 0.25], [0.38, 0.31]], seed: 0x0e1e_400b,
};

const TENOR: SoundBox = SoundBox {
    top_hz: 299.5, top_q: 15.0, top_kg: 0.044, top_m2: 0.0165, volume_m3: 0.00330, hole_radius_m: 0.0285, air_q: 20.0,
    plate_from_hz: 450.0, plate_step_hz: 56.0, plate_to_hz: 10_000.0, plate_q: 36.0, plate_mobility: 0.0090,
    plate_m2: 0.0600, bright_hz: 4400.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.45, 0.26], [0.40, 0.33]], seed: 0x0e1e_418f,
};

pub fn sound_box(model: Model) -> &'static SoundBox {
    match model {
        Model::Soprano => &SOPRANO,
        Model::Concert => &CONCERT,
        Model::Tenor => &TENOR,
    }
}

/// Diameters in m. The last one is the low G.
const NYLON: [f32; STRING_COUNT + 1] = [0.00071, 0.00082, 0.00103, 0.00072, 0.00080];
const FLUOROCARBON: [f32; STRING_COUNT + 1] = [0.00053, 0.00065, 0.00081, 0.00058, 0.00098];

/// Mass in kg/m^3, the real part of Young's modulus without tension and what each Pa of tension adds, and its imaginary part.
struct Material {
    density: f32,
    young: f32,
    young_rise: f32,
    young_loss: f32,
}

const NYLON_IS: Material = Material { density: 1070.0, young: 4.5e9, young_rise: 39.0, young_loss: 0.25e9 };
const FLUOROCARBON_IS: Material = Material { density: 1830.0, young: 3.2e9, young_rise: 41.0, young_loss: 0.18e9 };
/// The low G of the nylon set is wound with metal, which makes it this many times as heavy.
const WOUND: f32 = 2.7;

/// What the player can change about the strings and the neck.
#[derive(Copy, Clone, Debug)]
pub struct Setup {
    pub model: Model,
    pub strings: StringSet,
    pub low_g: bool,
    /// 1 is a normal set, more for an old one.
    pub damping: f32,
    pub stiffness: f32,
    /// 0 for high strings, 1 for low ones.
    pub buzz: f32,
}

/// Decay in 1/s at a frequency, by the air around the string and by its bending: Woodhouse and Lynch-Aird, Acta Acustica 105 (2019).
/// What the body takes is not in it, as the body is solved with the strings.
fn string_decay(freq_hz: f32, diameter_m: f32, density: f32, tension: f32, speed: f32, young_loss: f32) -> f32 {
    let m = 0.25 * diameter_m * sqrt_f32(TWO_PI * freq_hz / 1.5e-5);
    let air = (1000.0 * diameter_m + 0.2) * 1.2 / density * (2.828_427 * m + 1.0) / (m * m);
    let wave = TWO_PI * freq_hz / speed;
    let d2 = diameter_m * diameter_m;
    let bending = young_loss * PI / 64.0 * d2 * d2 * wave * wave / tension;
    PI * freq_hz * (air + bending)
}

/// A string and the roughness of its surface.
pub fn string_spec(u: &Setup, s: usize) -> (FrettedStringSpec, f32) {
    let (material, set) = match u.strings {
        StringSet::Nylon => (&NYLON_IS, &NYLON),
        StringSet::Fluorocarbon => (&FLUOROCARBON_IS, &FLUOROCARBON),
    };
    let low = s == 3 && u.low_g;
    let wound = low && u.strings == StringSet::Nylon;
    let open_midi = if low { LOW_G } else { STANDARD_TUNING[s] };
    let d = set[if low { STRING_COUNT } else { s }];
    let density = material.density * if wound { WOUND } else { 1.0 };
    let (length_m, area) = (u.model.scale_m(), 0.25 * PI * d * d);
    let speed = 2.0 * length_m * midi_to_hz(open_midi);
    let mass = density * area;
    let tension = mass * speed * speed;
    let stress = tension / area;
    let young = material.young + material.young_rise * stress;
    // Under a winding only a core bends, of about two thirds of the thickness.
    let bends = if wound { 0.2 } else { 1.0 };
    let decay_at = |f: f32| string_decay(f, d, density, tension, speed, bends * material.young_loss);
    // The string takes `decay + decay_hf f^2`: right at the open note and where the highs end.
    let (f0, high) = (midi_to_hz(open_midi), 4500.0);
    let decay_hf = (decay_at(high) - decay_at(f0)) / (high * high - f0 * f0);
    let height = 1.25 - 0.5 * u.buzz;
    let spec = FrettedStringSpec {
        open_midi,
        length_m,
        mass_kg_per_m: mass,
        // pi^3 E d^4 / (64 T L^2)
        inharmonicity: u.stiffness * bends * 31.006 * young * d * d * d * d / (64.0 * tension * length_m * length_m),
        decay: (decay_at(f0) - decay_hf * f0 * f0) * u.damping,
        decay_hf: decay_hf * u.damping,
        // Soft strings under a soft finger.
        stopped_decay: 0.7,
        stopped_decay_hf: 6.0e-8,
        detune_cents: 0.5,
        turn_rate: 1.2,
        elasticity: young / stress,
        neck: Neck {
            surface: NeckSurface::Frets(u.model.frets() as u8),
            nut_height_m: 0.00055 * height,
            bridge_height_m: 0.0046 * height,
            // Of nylon, which gives way where it meets a fret.
            stiffness: 8.0e4,
            loss: 0.15,
        },
    };
    (spec, if wound { 1.0 } else { 0.08 })
}
