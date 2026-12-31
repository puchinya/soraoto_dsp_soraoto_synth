//! What the upright basses are made of. SI units. The resonances of the bodies and of the bridge are those that Askenfelt measured
//! (STL-QPSR 4/1982); the tensions of the steel strings are those of a common set at orchestra pitch.

use plucked_string_core::fretted_string::{FrettedStringSpec, Neck, NeckSurface};
use plucked_string_core::math::midi_to_hz;
use plucked_string_core::sound_box::SoundBox;

/// The fifth string is the low B.
pub const STRING_COUNT: usize = 5;
pub const STANDARD_TUNING: [f32; STRING_COUNT] = [43.0, 38.0, 33.0, 28.0, 23.0];
/// The board ends this many semitones above the nut.
pub const BOARD_END: i32 = 24;
pub const SCALE_M: f32 = 1.06;
/// The bridge turns about its foot on the treble side, which stands close to the sound post. The swing along the board works on it with
/// the height of the bridge (0.16 m) as its lever, the swing away from the board with the distance of the string from that foot (0.018 m
/// for the highest string, 0.028 m more for each lower one). This is the second for each metre of the first.
pub const LEAN: [f32; STRING_COUNT] = [0.11, 0.29, 0.46, 0.64, 0.80];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// A large carved bass: low resonances, a full bottom.
    Carved,
    /// A plywood bass: stiffer and drier, with more middle.
    Plywood,
}

impl Model {
    pub const ALL: [Self; 2] = [Self::Carved, Self::Plywood];

    pub fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 1) as usize]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StringSet {
    /// Steel windings around a rope of steel: rings long.
    Steel = 0,
    /// Plain gut for the high strings, wound gut for the low ones: a thump that fades early.
    Gut = 1,
}

// The seeds are chosen among 12,000 for a neck without holes and jumps in loudness from note to note.
const CARVED: SoundBox = SoundBox {
    top_hz: 91.0, top_q: 13.0, top_kg: 0.75, top_m2: 0.150, volume_m3: 0.112, hole_radius_m: 0.094, air_q: 14.0,
    plate_from_hz: 128.0, plate_step_hz: 17.0, plate_to_hz: 7000.0, plate_q: 26.0, plate_mobility: 0.0032,
    plate_m2: 0.20, bright_hz: 2600.0, bridge_hz: 660.0, bridge_q: 2.2, mics_m: [[0.60, 0.38], [0.52, 0.46]], seed: 0x0dbb_5646,
};

const PLYWOOD: SoundBox = SoundBox {
    top_hz: 105.0, top_q: 10.0, top_kg: 0.80, top_m2: 0.140, volume_m3: 0.100, hole_radius_m: 0.103, air_q: 12.0,
    plate_from_hz: 146.0, plate_step_hz: 21.0, plate_to_hz: 7000.0, plate_q: 20.0, plate_mobility: 0.0030,
    plate_m2: 0.19, bright_hz: 2800.0, bridge_hz: 760.0, bridge_q: 2.0, mics_m: [[0.60, 0.38], [0.52, 0.46]], seed: 0x0db6_6194,
};

pub fn sound_box(model: Model) -> &'static SoundBox {
    match model {
        Model::Carved => &CARVED,
        Model::Plywood => &PLYWOOD,
    }
}

/// Tension in N, bending stiffness `E I` in N m^2, stiffness against stretch `E A` in N, decay at high frequencies.
struct Gauge(f32, f32, f32, f32);

const STEEL: [Gauge; STRING_COUNT] = [
    Gauge(299.0, 6.0e-4, 4.5e4, 9.0e-7),
    Gauge(304.0, 8.0e-4, 5.0e4, 1.1e-6),
    Gauge(314.0, 1.1e-3, 5.5e4, 1.3e-6),
    Gauge(324.0, 1.5e-3, 6.0e4, 1.6e-6),
    Gauge(330.0, 2.1e-3, 6.5e4, 1.9e-6),
];
const GUT: [Gauge; STRING_COUNT] = [
    Gauge(230.0, 4.5e-3, 1.6e4, 5.0e-6),
    Gauge(225.0, 7.5e-3, 1.9e4, 6.0e-6),
    Gauge(235.0, 5.0e-3, 1.9e4, 7.0e-6),
    Gauge(245.0, 6.5e-3, 2.1e4, 8.0e-6),
    Gauge(250.0, 8.0e-3, 2.3e4, 9.0e-6),
];

/// What the player can change about the strings and the board.
#[derive(Copy, Clone, Debug)]
pub struct Setup {
    pub strings: StringSet,
    /// 1 is a normal set, more for an old one.
    pub damping: f32,
    pub stiffness: f32,
    /// 0 for high strings, 1 for low ones.
    pub growl: f32,
}

/// A string and the roughness of its winding. What the body takes from it is not in its decay.
pub fn string_spec(u: &Setup, s: usize) -> (FrettedStringSpec, f32) {
    let gut = u.strings == StringSet::Gut;
    let g = if gut { &GUT[s] } else { &STEEL[s] };
    let c = 2.0 * SCALE_M * midi_to_hz(STANDARD_TUNING[s]);
    // The low strings swing wider. Gut needs more room.
    let height = (1.4 - 0.8 * u.growl) * (1.0 + 0.10 * s as f32) * if gut { 1.3 } else { 1.0 };
    let spec = FrettedStringSpec {
        open_midi: STANDARD_TUNING[s],
        length_m: SCALE_M,
        mass_kg_per_m: g.0 / (c * c),
        // pi^2 E I / (T L^2)
        inharmonicity: u.stiffness * 9.8696 * g.1 / (g.0 * SCALE_M * SCALE_M),
        decay: (0.40 + 0.04 * s as f32 + if gut { 0.9 } else { 0.0 }) * u.damping,
        decay_hf: g.3 * u.damping,
        // The flesh of the finger is all that holds a stopped string.
        stopped_decay: 0.55,
        stopped_decay_hf: 1.2e-6,
        detune_cents: 0.7,
        turn_rate: 0.2,
        elasticity: g.2 / g.0,
        neck: Neck {
            surface: NeckSurface::Smooth(BOARD_END as u8),
            nut_height_m: 0.0009 * height,
            bridge_height_m: 0.0085 * height,
            stiffness: 4.0e5,
            loss: 0.05,
        },
    };
    (spec, if gut { 0.25 } else { 0.5 })
}
