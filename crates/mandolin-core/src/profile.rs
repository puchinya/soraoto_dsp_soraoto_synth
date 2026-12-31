//! What the mandolins are made of. SI units. The strings follow from their thickness and weight, the bodies from their sizes and from
//! resonances that were measured on mandolins.

use plucked_string_core::fretted_string::{FrettedStringSpec, Neck, NeckSurface};
use plucked_string_core::math::{midi_to_hz, sqrt_f32, PI, TWO_PI};
use plucked_string_core::sound_box::SoundBox;

/// Pairs of strings, tuned like a violin: E, A, D, G.
pub const COURSE_COUNT: usize = 4;
pub const STANDARD_TUNING: [f32; COURSE_COUNT] = [76.0, 69.0, 62.0, 55.0];
pub const FRETS: i32 = 20;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// The Neapolitan one with a back like half a pear and a light flat top: bright and quick.
    BowlBack,
    /// Carved top and back with an oval hole: round and long.
    OvalHole,
    /// Carved top and back with two f-holes, as in bluegrass: dry, loud in the middle.
    FHole,
}

impl Model {
    pub const ALL: [Self; 3] = [Self::BowlBack, Self::OvalHole, Self::FHole];

    pub fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 2) as usize]
    }

    pub fn scale_m(self) -> f32 {
        [0.334, 0.3525, 0.3525][self as usize]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StringSet {
    /// Wound with phosphor bronze: brilliant.
    Bronze = 0,
    /// Wound with a flat ribbon: smooth and darker, without squeaks.
    Flatwound = 1,
}

// The lowest two resonances are those of Cohen and Rossing (2003) for the carved mandolins and of Quintavalla and others (2022) for the
// bowlback, moved between two notes, so that no note dies at once. Mobility of the bowlback: Woodhouse (2022).
const BOWL_BACK: SoundBox = SoundBox {
    top_hz: 535.1, top_q: 16.0, top_kg: 0.047, top_m2: 0.0120, volume_m3: 0.0034, hole_radius_m: 0.0271, air_q: 22.0,
    plate_from_hz: 690.0, plate_step_hz: 105.0, plate_to_hz: 12_000.0, plate_q: 26.0, plate_mobility: 0.0270,
    plate_m2: 0.0230, bright_hz: 3400.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.42, 0.26], [0.38, 0.32]], seed: 0x3a2d_8033,
};

/// The tall bridge of a carved mandolin stands on two feet. It is taken for the broad rise around 3.5 kHz.
const OVAL_HOLE: SoundBox = SoundBox {
    top_hz: 476.2, top_q: 17.0, top_kg: 0.078, top_m2: 0.0140, volume_m3: 0.0031, hole_radius_m: 0.0278, air_q: 22.0,
    plate_from_hz: 590.0, plate_step_hz: 110.0, plate_to_hz: 11_500.0, plate_q: 30.0, plate_mobility: 0.0080,
    plate_m2: 0.0320, bright_hz: 2900.0, bridge_hz: 3500.0, bridge_q: 1.4, mics_m: [[0.42, 0.26], [0.38, 0.32]], seed: 0x3a2d_401e,
};

const F_HOLE: SoundBox = SoundBox {
    top_hz: 445.3, top_q: 17.0, top_kg: 0.080, top_m2: 0.0145, volume_m3: 0.0028, hole_radius_m: 0.0557, air_q: 20.0,
    plate_from_hz: 570.0, plate_step_hz: 115.0, plate_to_hz: 11_500.0, plate_q: 27.0, plate_mobility: 0.0085,
    plate_m2: 0.0330, bright_hz: 3000.0, bridge_hz: 3500.0, bridge_q: 1.4, mics_m: [[0.42, 0.30], [0.38, 0.34]], seed: 0x3a2d_401e,
};

pub fn sound_box(model: Model) -> &'static SoundBox {
    match model {
        Model::BowlBack => &BOWL_BACK,
        Model::OvalHole => &OVAL_HOLE,
        Model::FHole => &F_HOLE,
    }
}

/// Diameter and the part of it that is steel wire or core in m, mass in kg/m, and the loss by friction in the winding.
struct Gauge(f32, f32, f32, f32);

/// Medium set, .011 .015 .026 .040 in. The masses of the wound ones follow from the tension that the maker gives.
const BRONZE: [Gauge; COURSE_COUNT] = [
    Gauge(0.000279, 0.000279, 4.81e-4, 2.0e-5),
    Gauge(0.000381, 0.000381, 8.95e-4, 2.0e-5),
    Gauge(0.000660, 0.000330, 2.45e-3, 2.2e-4),
    Gauge(0.001016, 0.000400, 5.77e-3, 2.8e-4),
];
const FLATWOUND: [Gauge; COURSE_COUNT] = [
    Gauge(0.000279, 0.000279, 4.81e-4, 2.0e-5),
    Gauge(0.000381, 0.000381, 8.95e-4, 2.0e-5),
    Gauge(0.000580, 0.000340, 2.10e-3, 7.0e-4),
    Gauge(0.000860, 0.000420, 4.75e-3, 9.0e-4),
];
/// A bowlback carries lighter strings.
const LIGHT: f32 = 0.90;

/// What the player can change about the strings and the neck.
#[derive(Copy, Clone, Debug)]
pub struct Setup {
    pub model: Model,
    pub strings: StringSet,
    /// 1 is a normal set, more for an old one.
    pub damping: f32,
    pub stiffness: f32,
    /// 0 for high strings, 1 for low ones.
    pub buzz: f32,
}

/// Decay in 1/s at a frequency, by the air around the string (Woodhouse and Lynch-Aird, Acta Acustica 105 (2019)) and by friction in it.
/// What the body takes is not in it, as the body is solved with the strings.
fn string_decay(freq_hz: f32, diameter_m: f32, density: f32, friction: f32) -> f32 {
    let m = 0.25 * diameter_m * sqrt_f32(TWO_PI * freq_hz / 1.5e-5);
    let air = (1000.0 * diameter_m + 0.2) * 1.2 / density * (2.828_427 * m + 1.0) / (m * m);
    PI * freq_hz * (air + friction)
}

/// One string of a course and the roughness of its surface.
pub fn string_spec(u: &Setup, s: usize) -> (FrettedStringSpec, f32) {
    let flat = u.strings == StringSet::Flatwound;
    let g = if flat { &FLATWOUND[s] } else { &BRONZE[s] };
    let thin = if u.model == Model::BowlBack { LIGHT } else { 1.0 };
    let (d, core, mass) = (g.0 * thin, g.1 * thin, g.2 * thin * thin);
    let (open_midi, length_m) = (STANDARD_TUNING[s], u.model.scale_m());
    let speed = 2.0 * length_m * midi_to_hz(open_midi);
    let tension = mass * speed * speed;
    const STEEL: f32 = 2.0e11;
    let core2 = core * core;
    let wound = s >= 2;
    let decay_at = |f: f32| string_decay(f, d, mass / (0.25 * PI * d * d), g.3);
    // The string takes `decay + decay_hf f^2`: right at the open note and where the highs end.
    let (f0, high) = (midi_to_hz(open_midi), 7000.0);
    let decay_hf = (decay_at(high) - decay_at(f0)) / (high * high - f0 * f0);
    let height = 1.25 - 0.5 * u.buzz;
    let spec = FrettedStringSpec {
        open_midi,
        length_m,
        mass_kg_per_m: mass,
        // pi^3 E d^4 / (64 T L^2) of the core, and a part of it again for the winding.
        inharmonicity: u.stiffness * if wound { 1.4 } else { 1.0 } * 31.006 * STEEL * core2 * core2 / (64.0 * tension * length_m * length_m),
        decay: (decay_at(f0) - decay_hf * f0 * f0) * u.damping,
        decay_hf: decay_hf * u.damping,
        stopped_decay: 0.6,
        stopped_decay_hf: 1.0e-8,
        detune_cents: 0.4,
        turn_rate: 1.0,
        elasticity: STEEL * 0.25 * PI * core2 / tension,
        neck: Neck {
            surface: NeckSurface::Frets(FRETS as u8),
            nut_height_m: 0.00040 * height,
            bridge_height_m: 0.0036 * height * (1.0 + 0.08 * s as f32),
            stiffness: 1.0e6,
            loss: 0.08,
        },
    };
    (spec, if wound && !flat { 1.0 } else { 0.05 })
}
