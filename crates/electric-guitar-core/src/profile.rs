//! What the electric guitars are made of. SI units, from the usual sizes of strings, pickups and controls.

use plucked_string_core::body_modes::BodyMode;
use plucked_string_core::fretted_string::{FrettedStringSpec, Neck, NeckSurface};
use plucked_string_core::math::midi_to_hz;
use plucked_string_core::pickup::{CoilSpec, ControlSpec, PoleSpec};
use plucked_string_core::pickup_set::{PickupProfile, MAX_PICKUPS};

pub const STRING_COUNT: usize = 6;
pub const STANDARD_TUNING: [f32; STRING_COUNT] = [64.0, 59.0, 55.0, 50.0, 45.0, 40.0];
pub const FRETS: i32 = 22;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// Three single coils on a solid body with a long scale.
    TripleSingle,
    /// Two single coils on a solid body with a long scale; the one at the bridge has a steel plate and more turns.
    TwinSingle,
    /// Two humbuckers on a heavy solid body with a short scale.
    Humbucker,
    /// Two covered humbuckers on a hollow body.
    Hollow,
}

impl Model {
    pub const ALL: [Self; 4] = [Self::TripleSingle, Self::TwinSingle, Self::Humbucker, Self::Hollow];

    pub fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 3) as usize]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StringSet {
    /// Nickel-plated round windings, .010 to .046.
    NickelRound = 0,
    /// Flat windings with a wound third, .012 to .052: dark, and silent under sliding fingers.
    Flat = 1,
}

#[derive(Copy, Clone, Debug)]
pub struct ElectricGuitarProfile {
    pub scale_m: f32,
    pub pickups: &'static [PickupProfile],
    /// Positions of the switch, from the bridge to the neck: the part of each pickup.
    pub switch: &'static [[f32; MAX_PICKUPS]],
    pub controls: ControlSpec,
    pub modes: [BodyMode; 4],
    /// How much of the top's motion the pickups on it take part in.
    pub top_motion: f32,
    /// How much faster the strings fade than on a heavy solid body.
    pub decay: f32,
    /// Height of the strings over the frets at the nut and at the bridge.
    pub action_m: [f32; 2],
}

const SINGLE_POLE: PoleSpec = PoleSpec { gap_m: 0.0030, spread_m: 0.0038, offset_m: 0.0005 };
const HUMBUCKER_POLE: PoleSpec = PoleSpec { gap_m: 0.0032, spread_m: 0.0052, offset_m: 0.0005 };

const fn single(distance_m: f32, inductance_h: f32, resistance_ohm: f32, eddy_ohm: f32) -> PickupProfile {
    let coil = CoilSpec { inductance_h, resistance_ohm, capacitance_f: 110.0e-12, eddy_ohm };
    PickupProfile { distance_m, coil_spacing_m: 0.0, split_m: 0.0, pole: SINGLE_POLE, coil, gain: 1.0 }
}

const fn humbucker(distance_m: f32, inductance_h: f32, resistance_ohm: f32, eddy_ohm: f32) -> PickupProfile {
    let coil = CoilSpec { inductance_h, resistance_ohm, capacitance_f: 120.0e-12, eddy_ohm };
    PickupProfile { distance_m, coil_spacing_m: 0.018, split_m: 0.0, pole: HUMBUCKER_POLE, coil, gain: 0.72 }
}

const CONTROLS_250K: ControlSpec = ControlSpec { volume_ohm: 250.0e3, tone_ohm: 250.0e3, tone_cap_f: 22.0e-9, cable_f: 480.0e-12, input_ohm: 1.0e6 };
const CONTROLS_500K: ControlSpec = ControlSpec { volume_ohm: 500.0e3, tone_ohm: 500.0e3, tone_cap_f: 22.0e-9, cable_f: 480.0e-12, input_ohm: 1.0e6 };

const fn mode(freq_hz: f32, q: f32, mobility: f32) -> BodyMode {
    BodyMode { freq_hz, q, mobility }
}

const TRIPLE_SINGLE: ElectricGuitarProfile = ElectricGuitarProfile {
    scale_m: 0.648,
    pickups: &[
        // The pickup at the bridge is slanted; this is its middle.
        single(0.046, 2.6, 6.4e3, 1.1e6),
        single(0.098, 2.3, 5.9e3, 1.1e6),
        single(0.161, 2.3, 5.8e3, 1.1e6),
    ],
    switch: &[[1.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.0, 1.0, 0.0], [0.0, 0.5, 0.5], [0.0, 0.0, 1.0]],
    controls: CONTROLS_250K,
    modes: [mode(62.0, 14.0, 0.004), mode(195.0, 18.0, 0.005), mode(430.0, 20.0, 0.004), mode(1150.0, 9.0, 0.003)],
    top_motion: 0.0,
    decay: 1.05,
    action_m: [0.00045, 0.0033],
};

const TWIN_SINGLE: ElectricGuitarProfile = ElectricGuitarProfile {
    scale_m: 0.648,
    pickups: &[single(0.036, 3.4, 7.2e3, 5.5e5), single(0.158, 2.0, 7.0e3, 3.2e5)],
    switch: &[[1.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.0, 1.0, 0.0]],
    controls: CONTROLS_250K,
    modes: [mode(70.0, 13.0, 0.004), mode(215.0, 16.0, 0.006), mode(510.0, 18.0, 0.005), mode(1400.0, 8.0, 0.004)],
    top_motion: 0.0,
    decay: 1.0,
    action_m: [0.00045, 0.0033],
};

const HUMBUCKER: ElectricGuitarProfile = ElectricGuitarProfile {
    scale_m: 0.628,
    pickups: &[humbucker(0.040, 4.6, 8.2e3, 3.4e5), humbucker(0.150, 4.2, 7.6e3, 3.0e5)],
    switch: &[[1.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.0, 1.0, 0.0]],
    controls: CONTROLS_500K,
    modes: [mode(55.0, 16.0, 0.003), mode(170.0, 20.0, 0.004), mode(380.0, 22.0, 0.003), mode(980.0, 10.0, 0.002)],
    top_motion: 0.0,
    decay: 0.85,
    action_m: [0.00045, 0.0031],
};

const HOLLOW: ElectricGuitarProfile = ElectricGuitarProfile {
    scale_m: 0.640,
    pickups: &[humbucker(0.045, 4.3, 7.8e3, 2.2e5), humbucker(0.155, 4.1, 7.5e3, 1.9e5)],
    switch: &[[1.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.0, 1.0, 0.0]],
    controls: CONTROLS_500K,
    // Air of the body, top and back, and two higher modes of the top under a floating bridge.
    modes: [mode(118.0, 12.0, 0.020), mode(208.0, 18.0, 0.032), mode(395.0, 16.0, 0.022), mode(720.0, 12.0, 0.016)],
    top_motion: 0.6,
    decay: 1.8,
    action_m: [0.00050, 0.0036],
};

pub fn profile(model: Model) -> &'static ElectricGuitarProfile {
    match model {
        Model::TripleSingle => &TRIPLE_SINGLE,
        Model::TwinSingle => &TWIN_SINGLE,
        Model::Humbucker => &HUMBUCKER,
        Model::Hollow => &HOLLOW,
    }
}

/// Mass in kg/m, diameter of the plain string or of the core in m, decay at high frequencies, roughness of the winding.
struct Gauge(f32, f32, f32, f32);

const ROUND: [Gauge; STRING_COUNT] = [
    Gauge(0.000401, 0.000254, 1.5e-7, 0.0),
    Gauge(0.000676, 0.000330, 1.9e-7, 0.0),
    Gauge(0.001156, 0.000432, 2.4e-7, 0.0),
    Gauge(0.001960, 0.000356, 4.0e-7, 0.8),
    Gauge(0.003610, 0.000406, 4.6e-7, 1.0),
    Gauge(0.005870, 0.000457, 5.2e-7, 1.0),
];
const FLAT: [Gauge; STRING_COUNT] = [
    Gauge(0.000577, 0.000305, 2.0e-7, 0.0),
    Gauge(0.001024, 0.000406, 2.8e-7, 0.0),
    Gauge(0.001750, 0.000380, 1.1e-6, 0.1),
    Gauge(0.003050, 0.000430, 1.3e-6, 0.1),
    Gauge(0.005050, 0.000470, 1.5e-6, 0.1),
    Gauge(0.007900, 0.000510, 1.7e-6, 0.1),
];

/// A string and the roughness of its winding. `damping`: 1 is a normal set, more for an old one. `buzz`: 0 for high strings, 1 for low.
pub fn string_spec(p: &ElectricGuitarProfile, set: StringSet, s: usize, damping: f32, stiffness: f32, buzz: f32) -> (FrettedStringSpec, f32) {
    let g = if set == StringSet::Flat { &FLAT[s] } else { &ROUND[s] };
    let c = 2.0 * p.scale_m * midi_to_hz(STANDARD_TUNING[s]);
    let tension = g.0 * c * c;
    const STEEL: f32 = 2.0e11;
    let d2 = g.1 * g.1;
    let height = 1.25 - 0.5 * buzz;
    let spec = FrettedStringSpec {
        open_midi: STANDARD_TUNING[s],
        length_m: p.scale_m,
        mass_kg_per_m: g.0,
        // pi^3 E d^4 / (64 T L^2)
        inharmonicity: stiffness * 31.006 * STEEL * d2 * d2 / (64.0 * tension * p.scale_m * p.scale_m),
        decay: (0.42 + 0.05 * s as f32) * p.decay * damping,
        decay_hf: g.2 * damping,
        stopped_decay: 0.25,
        stopped_decay_hf: 0.0,
        detune_cents: 0.35,
        turn_rate: 0.9,
        elasticity: STEEL * 0.785_4 * d2 / tension,
        neck: Neck {
            surface: NeckSurface::Frets(FRETS as u8),
            nut_height_m: p.action_m[0] * height,
            bridge_height_m: p.action_m[1] * height,
            stiffness: 1.0e6,
            loss: 0.08,
        },
    };
    (spec, g.3)
}
