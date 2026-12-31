//! The banjos: heads, pots and bridges, strings, necks and tunings.

use plucked_string_core::drum_head::DrumHead;
use plucked_string_core::fretted_string::{FrettedStringSpec, Neck, NeckSurface};
use plucked_string_core::math::{exp2_f32, midi_to_hz, sqrt_f32, PI, TWO_PI};

/// The most strings a model has. The fifth one of a five-string banjo is short and lies beside the fourth, though it is higher than all.
pub const STRING_COUNT: usize = 5;
pub const LAST_CAPO: i32 = 7;
/// D4, B3, G3, D3 and the short G4: an open G chord.
pub const OPEN_G: [f32; STRING_COUNT] = [62.0, 59.0, 55.0, 50.0, 67.0];
/// A4, D4, G3, C3 on the tenor, which has no fifth string.
pub const TENOR_TUNING: [f32; STRING_COUNT] = [69.0, 62.0, 55.0, 48.0, 67.0];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// Five strings and a back that throws the sound to the front: loud and brilliant, for bluegrass.
    Resonator = 0,
    /// Five strings, a wide head with less tension and no back: warm and round, for old songs.
    OpenBack = 1,
    /// Four strings in fifths on a short neck, played with a pick: for early jazz.
    Tenor = 2,
}

impl Model {
    pub const ALL: [Self; 3] = [Self::Resonator, Self::OpenBack, Self::Tenor];

    pub fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 2) as usize]
    }

    pub fn string_count(self) -> usize {
        if self == Self::Tenor { 4 } else { 5 }
    }

    pub fn tuning(self) -> &'static [f32; STRING_COUNT] {
        if self == Self::Tenor { &TENOR_TUNING } else { &OPEN_G }
    }

    /// Free length of the long strings in m.
    pub fn scale_m(self) -> f32 {
        if self == Self::Tenor { 0.584 } else { 0.670 }
    }

    /// Frets of a string. The fifth one begins at the fifth fret.
    pub fn frets(self, s: usize) -> i32 {
        match (self, s) {
            (Self::Tenor, _) => 19,
            (_, 4) => 17,
            _ => 22,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StringSet {
    Steel = 0,
    /// Nylon, as gut was used once: soft and short.
    Nylon = 1,
}

// Head, bridge and the springs of the strings of the first one: the Deering banjo that Woodhouse, Politzer and Mansour measured (Acta
// Acustica 5, 16 (2021), table 1 and figure 11). The pots, their openings and the other two are estimates.
const RESONATOR: DrumHead = DrumHead {
    diameter_m: 0.268, kg_per_m2: 0.30, tension_n_per_m: 5330.0, from_edge_m: 0.085, foot_m: 0.006, loss: 0.004,
    volume_m3: 0.0056, vent_m2: 0.010, vent_m: 0.05, top_kg: 0.0011, feet_kg: 0.0004, bridge_hz: 3500.0, bridge_loss: 0.36, mute_kg: 0.0,
    strings_n_per_m: 20_000.0, resistance: 1.0, mic_m: 0.45, front: 0.55, seed: 0xba_098a,
};

const OPEN_BACK: DrumHead = DrumHead {
    diameter_m: 0.292, kg_per_m2: 0.34, tension_n_per_m: 4300.0, from_edge_m: 0.100, foot_m: 0.007, loss: 0.012,
    volume_m3: 0.0050, vent_m2: 0.018, vent_m: 0.06, top_kg: 0.0012, feet_kg: 0.0005, bridge_hz: 3000.0, bridge_loss: 0.45, mute_kg: 0.0,
    strings_n_per_m: 14_000.0, resistance: 1.7, mic_m: 0.45, front: 0.30, seed: 0xba_05a3,
};

const TENOR: DrumHead = DrumHead {
    diameter_m: 0.268, kg_per_m2: 0.30, tension_n_per_m: 5000.0, from_edge_m: 0.080, foot_m: 0.006, loss: 0.005,
    volume_m3: 0.0052, vent_m2: 0.010, vent_m: 0.05, top_kg: 0.0010, feet_kg: 0.0004, bridge_hz: 3700.0, bridge_loss: 0.36, mute_kg: 0.0,
    strings_n_per_m: 18_000.0, resistance: 1.0, mic_m: 0.45, front: 0.50, seed: 0xba_05ed,
};

pub fn drum_head(model: Model) -> &'static DrumHead {
    match model {
        Model::Resonator => &RESONATOR,
        Model::OpenBack => &OPEN_BACK,
        Model::Tenor => &TENOR,
    }
}

/// Diameter of the steel wire or core in m, tension in newtons at the open note, and the losses by friction, by bending and by the air.
struct Gauge(f32, f32, f32, f32, f32);

// The losses of new steel strings of nearly the same thickness: Woodhouse and others, Acta Acustica 98 (2012), table I (b).
const fn plain(diameter_m: f32, tension: f32) -> Gauge {
    Gauge(diameter_m, tension, 7.0e-5, 0.007, 2.5)
}
const fn wound(core_m: f32, tension: f32) -> Gauge {
    Gauge(core_m, tension, 11.0e-5, 0.011, 1.3)
}

// The five-string set: the same paper on the banjo, table 1. The core of the fourth string and the tenor set are estimates.
const STEEL_5: [Gauge; STRING_COUNT] = [plain(2.5e-4, 60.7), plain(2.8e-4, 51.9), plain(3.3e-4, 45.7), wound(2.8e-4, 56.5), plain(2.4e-4, 54.5)];
const STEEL_4: [Gauge; STRING_COUNT] = [plain(2.3e-4, 86.0), plain(3.3e-4, 79.0), wound(3.0e-4, 74.0), wound(3.8e-4, 72.0), plain(2.4e-4, 54.5)];

// Nylon, a little lighter than what would pull as hard as the steel. The lowest one is wound with metal.
const NYLON_5: [f32; STRING_COUNT] = [6.1e-4, 6.9e-4, 8.1e-4, 7.4e-4, 5.9e-4];
const NYLON_4: [f32; STRING_COUNT] = [5.6e-4, 7.4e-4, 9.6e-4, 8.4e-4, 5.9e-4];

/// What the player can change about the strings and the neck.
#[derive(Copy, Clone, Debug)]
pub struct Setup {
    pub model: Model,
    pub strings: StringSet,
    pub capo: i32,
    /// 1 is a normal set, more for an old one.
    pub damping: f32,
    pub stiffness: f32,
    /// 0 for high strings, 1 for low ones.
    pub buzz: f32,
}

/// A string and the roughness of its surface.
pub fn string_spec(u: &Setup, s: usize) -> (FrettedStringSpec, f32) {
    let tenor = u.model == Model::Tenor;
    let nut_midi = u.model.tuning()[s];
    // The fifth string begins at the fifth fret.
    let long_m = u.model.scale_m() * if s == 4 { 0.749_154 } else { 1.0 };
    let speed = 2.0 * long_m * midi_to_hz(nut_midi);
    let is_wound = s == 3 || (tenor && s == 2 && u.strings == StringSet::Steel);
    let open_midi = nut_midi + u.capo as f32;
    let length_m = long_m * exp2_f32(-u.capo as f32 / 12.0);
    let f0 = midi_to_hz(open_midi);
    // Tension, bending stiffness, what each strain adds to the tension, and the decay in 1/s at the open note and where the highs end.
    let (tension, stiff, elasticity, high, decays) = match u.strings {
        StringSet::Steel => {
            let g = &if tenor { STEEL_4 } else { STEEL_5 }[s];
            const STEEL: f32 = 2.0e11;
            let core2 = g.0 * g.0;
            let stiff = STEEL * PI * core2 * core2 / 64.0;
            // Woodhouse and others (2012), equation 4.
            let decay_at = |f: f32| {
                let k = TWO_PI * f / speed;
                let bend = stiff * k * k;
                PI * f * (g.1 * (g.2 + g.4 / (TWO_PI * f)) + bend * g.3) / (g.1 + bend)
            };
            (g.1, stiff, STEEL * 0.25 * PI * core2 / g.1, 7000.0, [decay_at(f0), decay_at(7000.0)])
        }
        StringSet::Nylon => {
            let d = if tenor { NYLON_4 } else { NYLON_5 }[s];
            let density = 1070.0 * if is_wound { 2.7 } else { 1.0 };
            let area = 0.25 * PI * d * d;
            let tension = density * area * speed * speed;
            let young = 4.5e9 + 39.0 * tension / area;
            // Under a winding only a core bends, of about two thirds of the thickness.
            let second = if is_wound { 0.2 } else { 1.0 } * PI / 64.0 * d * d * d * d;
            // Air and bending: Woodhouse and Lynch-Aird, Acta Acustica 105 (2019).
            let decay_at = |f: f32| {
                let m = 0.25 * d * sqrt_f32(TWO_PI * f / 1.5e-5);
                let air = (1000.0 * d + 0.2) * 1.2 / density * (2.828_427 * m + 1.0) / (m * m);
                let k = TWO_PI * f / speed;
                PI * f * (air + 0.25e9 * second * k * k / tension)
            };
            (tension, young * second, young * area / tension, 4500.0, [decay_at(f0), decay_at(4500.0)])
        }
    };
    let steel = u.strings == StringSet::Steel;
    // The string takes `decay + decay_hf f^2`.
    let decay_hf = (decays[1] - decays[0]) / (high * high - f0 * f0);
    let height = 1.25 - 0.5 * u.buzz;
    let spec = FrettedStringSpec {
        open_midi,
        length_m,
        mass_kg_per_m: tension / (speed * speed),
        inharmonicity: u.stiffness * PI * PI * stiff / (tension * length_m * length_m),
        decay: (decays[0] - decay_hf * f0 * f0) * u.damping,
        decay_hf: decay_hf * u.damping,
        stopped_decay: if steel { 0.5 } else { 0.7 },
        stopped_decay_hf: if steel { 1.0e-8 } else { 5.0e-8 },
        detune_cents: 0.4,
        turn_rate: 1.1,
        elasticity,
        neck: Neck {
            surface: NeckSurface::Frets((u.model.frets(s) - u.capo) as u8),
            nut_height_m: if u.capo > 0 { 0.00030 } else { 0.00045 } * height,
            // The low strings swing wider.
            bridge_height_m: 0.0048 * height * (1.0 + 0.08 * (s % 4) as f32) * sqrt_f32(length_m / 0.670),
            stiffness: if steel { 1.0e6 } else { 8.0e4 },
            loss: if steel { 0.08 } else { 0.15 },
        },
    };
    (spec, if is_wound { 1.0 } else if steel { 0.05 } else { 0.08 })
}
