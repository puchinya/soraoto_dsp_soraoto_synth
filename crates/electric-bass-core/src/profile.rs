//! What the electric basses are made of. SI units, from the usual sizes of strings, pickups and controls.

use plucked_string_core::body_modes::BodyMode;
use plucked_string_core::fretted_string::{FrettedStringSpec, Neck, NeckSurface};
use plucked_string_core::math::midi_to_hz;
use plucked_string_core::pickup::{CoilSpec, ControlSpec, PoleSpec};
use plucked_string_core::pickup_set::PickupProfile;

/// The fifth string is the low B.
pub const STRING_COUNT: usize = 5;
pub const STANDARD_TUNING: [f32; STRING_COUNT] = [43.0, 38.0, 33.0, 28.0, 23.0];
pub const FRETS: i32 = 21;
/// A board without frets goes on for a while.
pub const SMOOTH_END: i32 = 24;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// One pickup in two halves: the one under the low strings sits nearer to the neck.
    SplitCoil,
    /// Two single coils that are blended.
    TwinSingle,
    /// One humbucker with large poles near the bridge, and a preamplifier in the bass.
    Active,
}

impl Model {
    pub const ALL: [Self; 3] = [Self::SplitCoil, Self::TwinSingle, Self::Active];

    pub fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 2) as usize]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StringSet {
    /// Round windings, .045 to .105 and .130.
    Round = 0,
    /// Flat windings: dark, and silent under sliding fingers.
    Flat = 1,
}

#[derive(Copy, Clone, Debug)]
pub struct ElectricBassProfile {
    pub scale_m: f32,
    /// From the bridge to the neck.
    pub pickups: &'static [PickupProfile],
    pub controls: ControlSpec,
    /// The preamplifier has controls for bass and treble.
    pub active: bool,
    pub modes: [BodyMode; 4],
    /// How much faster the strings fade than on the heaviest body.
    pub decay: f32,
    /// Height of the strings over the frets at the nut and, as the line goes on, at the bridge.
    pub action_m: [f32; 2],
}

const fn mode(freq_hz: f32, q: f32, mobility: f32) -> BodyMode {
    BodyMode { freq_hz, q, mobility }
}

/// Two poles for each string, with the string between them, make a wide field.
const PAIR: PoleSpec = PoleSpec { gap_m: 0.0042, spread_m: 0.0062, offset_m: 0.0008 };
const LARGE: PoleSpec = PoleSpec { gap_m: 0.0042, spread_m: 0.0070, offset_m: 0.0005 };

const fn coil(inductance_h: f32, resistance_ohm: f32, capacitance_f: f32, eddy_ohm: f32) -> CoilSpec {
    CoilSpec { inductance_h, resistance_ohm, capacitance_f, eddy_ohm }
}

const PASSIVE: ControlSpec = ControlSpec { volume_ohm: 250.0e3, tone_ohm: 250.0e3, tone_cap_f: 47.0e-9, cable_f: 480.0e-12, input_ohm: 1.0e6 };

const SPLIT_COIL: ElectricBassProfile = ElectricBassProfile {
    scale_m: 0.864,
    pickups: &[PickupProfile {
        distance_m: 0.136, coil_spacing_m: 0.0, split_m: 0.028, pole: PAIR, coil: coil(6.0, 10.8e3, 120.0e-12, 9.0e5), gain: 1.0,
    }],
    controls: PASSIVE,
    active: false,
    modes: [mode(48.0, 12.0, 0.0030), mode(125.0, 16.0, 0.0030), mode(290.0, 18.0, 0.0025), mode(760.0, 9.0, 0.0020)],
    decay: 1.0,
    action_m: [0.00055, 0.0042],
};

const TWIN_SINGLE: ElectricBassProfile = ElectricBassProfile {
    scale_m: 0.864,
    pickups: &[
        PickupProfile { distance_m: 0.062, coil_spacing_m: 0.0, split_m: 0.0, pole: PAIR, coil: coil(3.9, 7.9e3, 110.0e-12, 1.0e6), gain: 1.15 },
        PickupProfile { distance_m: 0.153, coil_spacing_m: 0.0, split_m: 0.0, pole: PAIR, coil: coil(3.6, 7.5e3, 110.0e-12, 1.0e6), gain: 1.0 },
    ],
    controls: PASSIVE,
    active: false,
    modes: [mode(52.0, 12.0, 0.0030), mode(140.0, 15.0, 0.0035), mode(330.0, 16.0, 0.0025), mode(900.0, 8.0, 0.0020)],
    decay: 1.0,
    action_m: [0.00055, 0.0042],
};

const ACTIVE: ElectricBassProfile = ElectricBassProfile {
    scale_m: 0.864,
    pickups: &[PickupProfile {
        distance_m: 0.104, coil_spacing_m: 0.020, split_m: 0.0, pole: LARGE, coil: coil(2.2, 3.6e3, 200.0e-12, 4.5e5), gain: 0.62,
    }],
    // The preamplifier sits right behind the coil, so no cable loads it.
    controls: ControlSpec { volume_ohm: 1.0e6, tone_ohm: 250.0e3, tone_cap_f: 22.0e-9, cable_f: 150.0e-12, input_ohm: 1.0e6 },
    active: true,
    modes: [mode(45.0, 14.0, 0.0025), mode(118.0, 18.0, 0.0025), mode(270.0, 20.0, 0.0020), mode(700.0, 10.0, 0.0015)],
    decay: 0.85,
    action_m: [0.00050, 0.0039],
};

pub fn profile(model: Model) -> &'static ElectricBassProfile {
    match model {
        Model::SplitCoil => &SPLIT_COIL,
        Model::TwinSingle => &TWIN_SINGLE,
        Model::Active => &ACTIVE,
    }
}

/// Mass in kg/m, diameter of the core in m, decay at high frequencies.
struct Gauge(f32, f32, f32);

// Mass and core of the G string are those that Issanchou et al. measured (JASA 143, 2018).
const ROUND: [Gauge; STRING_COUNT] = [
    Gauge(0.00669, 0.00043, 4.5e-7),
    Gauge(0.01420, 0.00048, 5.2e-7),
    Gauge(0.02370, 0.00053, 6.0e-7),
    Gauge(0.03850, 0.00058, 7.0e-7),
    Gauge(0.05900, 0.00062, 8.5e-7),
];
const FLAT: [Gauge; STRING_COUNT] = [
    Gauge(0.00740, 0.00046, 2.4e-6),
    Gauge(0.01560, 0.00051, 2.8e-6),
    Gauge(0.02600, 0.00056, 3.2e-6),
    Gauge(0.04150, 0.00061, 3.6e-6),
    Gauge(0.06300, 0.00065, 4.2e-6),
];

/// What the player can change about the strings and the neck.
#[derive(Copy, Clone, Debug)]
pub struct Setup {
    pub strings: StringSet,
    pub fretless: bool,
    /// 1 is a normal set, more for an old one.
    pub damping: f32,
    pub stiffness: f32,
    /// 0 for high strings, 1 for low ones.
    pub buzz: f32,
}

/// A string and the roughness of its winding.
pub fn string_spec(p: &ElectricBassProfile, u: &Setup, s: usize) -> (FrettedStringSpec, f32) {
    let flat = u.strings == StringSet::Flat;
    let g = if flat { &FLAT[s] } else { &ROUND[s] };
    let c = 2.0 * p.scale_m * midi_to_hz(STANDARD_TUNING[s]);
    let tension = g.0 * c * c;
    const STEEL: f32 = 2.0e11;
    let d2 = g.1 * g.1;
    // A board without frets is set lower, as nothing stands out of it.
    let height = (1.25 - 0.5 * u.buzz) * if u.fretless { 0.52 } else { 1.0 } * (1.0 + 0.06 * s as f32);
    let spec = FrettedStringSpec {
        open_midi: STANDARD_TUNING[s],
        length_m: p.scale_m,
        mass_kg_per_m: g.0,
        // pi^3 E d^4 / (64 T L^2) of the core; the windings add half of it again, as in the measured string.
        inharmonicity: u.stiffness * 1.5 * 31.006 * STEEL * d2 * d2 / (64.0 * tension * p.scale_m * p.scale_m),
        decay: (0.38 + 0.03 * s as f32) * p.decay * u.damping,
        decay_hf: g.2 * u.damping,
        // Flesh takes more than a fret.
        stopped_decay: if u.fretless { 0.45 } else { 0.25 },
        stopped_decay_hf: if u.fretless { 5.0e-7 } else { 0.0 },
        // Flesh gives way along the board but not into it, so the swing turns faster. Then the part along the board comes down on it
        // later, which keeps the middle partials alive: the singing tone of a fretless bass.
        detune_cents: if u.fretless { 0.7 } else { 0.35 },
        turn_rate: if u.fretless { 1.8 } else { 0.8 },
        elasticity: STEEL * 0.785_4 * d2 / tension,
        neck: Neck {
            surface: if u.fretless { NeckSurface::Smooth(SMOOTH_END as u8) } else { NeckSurface::Frets(FRETS as u8) },
            nut_height_m: p.action_m[0] * height,
            bridge_height_m: p.action_m[1] * height,
            stiffness: if u.fretless { 4.0e5 } else { 1.0e6 },
            loss: if u.fretless { 0.05 } else { 0.08 },
        },
    };
    (spec, if flat { 0.1 } else { 1.0 })
}
