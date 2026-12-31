//! What the acoustic basses are made of. SI units, from the usual sizes of strings and bodies.

use plucked_string_core::fretted_string::{FrettedStringSpec, Neck, NeckSurface};
use plucked_string_core::math::midi_to_hz;
use plucked_string_core::sound_box::SoundBox;

/// The fifth string is the low B.
pub const STRING_COUNT: usize = 5;
pub const STANDARD_TUNING: [f32; STRING_COUNT] = [43.0, 38.0, 33.0, 28.0, 23.0];
pub const FRETS: i32 = 20;
pub const SCALE_M: f32 = 0.864;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// A large and deep body with a spruce top.
    Jumbo,
    /// A thinner body with a cutaway and a stiffer top: less low end, more edge.
    Slim,
}

impl Model {
    pub const ALL: [Self; 2] = [Self::Jumbo, Self::Slim];

    pub fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 1) as usize]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StringSet {
    /// Phosphor bronze around steel, .045 to .100 and .130.
    Bronze = 0,
    /// Steel under black nylon tape: dark and soft, silent under sliding fingers.
    Tape = 1,
}

const JUMBO: SoundBox = SoundBox {
    top_hz: 138.0, top_q: 16.0, top_kg: 0.19, top_m2: 0.062, volume_m3: 0.0245, hole_radius_m: 0.051, air_q: 18.0,
    plate_from_hz: 205.0, plate_step_hz: 30.0, plate_to_hz: 9500.0, plate_q: 38.0, plate_mobility: 0.0075,
    plate_m2: 0.095, bright_hz: 3000.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.45, 0.22], [0.40, 0.30]], seed: 0x0ba5_5001,
};

const SLIM: SoundBox = SoundBox {
    top_hz: 172.0, top_q: 12.0, top_kg: 0.19, top_m2: 0.050, volume_m3: 0.0145, hole_radius_m: 0.047, air_q: 16.0,
    plate_from_hz: 262.0, plate_step_hz: 37.0, plate_to_hz: 10_000.0, plate_q: 34.0, plate_mobility: 0.0070,
    plate_m2: 0.080, bright_hz: 3400.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.45, 0.22], [0.40, 0.30]], seed: 0x0ba5_5102,
};

pub fn sound_box(model: Model) -> &'static SoundBox {
    match model {
        Model::Jumbo => &JUMBO,
        Model::Slim => &SLIM,
    }
}

/// Mass in kg/m, diameter of the core in m, decay at high frequencies.
struct Gauge(f32, f32, f32);

const BRONZE: [Gauge; STRING_COUNT] = [
    Gauge(0.00700, 0.00044, 8.0e-7),
    Gauge(0.01490, 0.00049, 9.0e-7),
    Gauge(0.02360, 0.00054, 1.05e-6),
    Gauge(0.03740, 0.00058, 1.25e-6),
    Gauge(0.06100, 0.00062, 1.5e-6),
];
const TAPE: [Gauge; STRING_COUNT] = [
    Gauge(0.00640, 0.00044, 1.0e-5),
    Gauge(0.01330, 0.00049, 1.1e-5),
    Gauge(0.02180, 0.00054, 1.25e-5),
    Gauge(0.03450, 0.00058, 1.4e-5),
    Gauge(0.05600, 0.00062, 1.6e-5),
];

/// What the player can change about the strings and the neck.
#[derive(Copy, Clone, Debug)]
pub struct Setup {
    pub strings: StringSet,
    /// 1 is a normal set, more for an old one.
    pub damping: f32,
    pub stiffness: f32,
    /// 0 for high strings, 1 for low ones.
    pub buzz: f32,
}

/// A string and the roughness of its winding. What the body takes from it is not in its decay.
pub fn string_spec(u: &Setup, s: usize) -> (FrettedStringSpec, f32) {
    let tape = u.strings == StringSet::Tape;
    let g = if tape { &TAPE[s] } else { &BRONZE[s] };
    let c = 2.0 * SCALE_M * midi_to_hz(STANDARD_TUNING[s]);
    let tension = g.0 * c * c;
    const STEEL: f32 = 2.0e11;
    let d2 = g.1 * g.1;
    // Higher than on an electric bass, as the strings must drive the top.
    let height = (1.25 - 0.5 * u.buzz) * (1.0 + 0.06 * s as f32);
    let spec = FrettedStringSpec {
        open_midi: STANDARD_TUNING[s],
        length_m: SCALE_M,
        mass_kg_per_m: g.0,
        // pi^3 E d^4 / (64 T L^2) of the core, and half of it again for the windings.
        inharmonicity: u.stiffness * 1.5 * 31.006 * STEEL * d2 * d2 / (64.0 * tension * SCALE_M * SCALE_M),
        decay: (0.42 + 0.03 * s as f32 + if tape { 0.35 } else { 0.0 }) * u.damping,
        decay_hf: g.2 * u.damping,
        stopped_decay: 0.30,
        stopped_decay_hf: 0.0,
        detune_cents: 0.35,
        turn_rate: 0.8,
        elasticity: STEEL * 0.785_4 * d2 / tension,
        neck: Neck {
            surface: NeckSurface::Frets(FRETS as u8),
            nut_height_m: 0.00065 * height,
            bridge_height_m: 0.0052 * height,
            stiffness: 1.0e6,
            loss: 0.08,
        },
    };
    (spec, if tape { 0.05 } else { 1.0 })
}
