//! What the twelve-string guitars are made of. SI units. The strings follow from their thickness, from the tension that the maker gives
//! and from losses that were measured on steel strings; the bodies from their sizes and from measured resonances.

use plucked_string_core::fretted_string::{FrettedStringSpec, Neck, NeckSurface};
use plucked_string_core::math::{exp2_f32, midi_to_hz, sqrt_f32, PI};
use plucked_string_core::sound_box::SoundBox;

/// Pairs of strings: E, B, G, D, A, E.
pub const COURSE_COUNT: usize = 6;
pub const STANDARD_TUNING: [f32; COURSE_COUNT] = [64.0, 59.0, 55.0, 50.0, 45.0, 40.0];
/// How far the first string of a pair is above the second, in semitones. A downstroke meets the first one first.
pub const OCTAVE: [f32; COURSE_COUNT] = [0.0, 0.0, 12.0, 12.0, 12.0, 12.0];
pub const FRETS: i32 = 20;
pub const LAST_CAPO: i32 = 9;
pub const SCALE_M: f32 = 0.6477;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// Even and strong, for strumming.
    Dreadnought,
    /// The largest one: deep and broad.
    Jumbo,
    /// Smaller and with a waist: clear and quick, for the fingers.
    Auditorium,
}

impl Model {
    pub const ALL: [Self; 3] = [Self::Dreadnought, Self::Jumbo, Self::Auditorium];

    pub fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 2) as usize]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StringSet {
    /// Wound with phosphor bronze: brilliant.
    Bronze = 0,
    /// Silk between the core and the winding: soft, with less tension.
    Silk = 1,
}

// The lowest resonance of 18 steel-string guitars lies at 91 to 104 Hz and their mean mobility from 600 Hz to 2 kHz at -45 to -50 dB
// (Freour and others, ISMA 2014). The low two are moved between two notes, so that no note dies at once. The volumes are larger than
// the boxes, as their backs give way too.
const DREADNOUGHT: SoundBox = SoundBox {
    top_hz: 179.9, top_q: 20.0, top_kg: 0.125, top_m2: 0.047, volume_m3: 0.0237, hole_radius_m: 0.0508, air_q: 24.0,
    plate_from_hz: 235.0, plate_step_hz: 38.0, plate_to_hz: 11_000.0, plate_q: 40.0, plate_mobility: 0.0048,
    plate_m2: 0.125, bright_hz: 4300.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.45, 0.24], [0.40, 0.32]], seed: 0x12c0_1015,
};

const JUMBO: SoundBox = SoundBox {
    top_hz: 168.7, top_q: 19.0, top_kg: 0.140, top_m2: 0.053, volume_m3: 0.0269, hole_radius_m: 0.0520, air_q: 24.0,
    plate_from_hz: 220.0, plate_step_hz: 34.0, plate_to_hz: 10_500.0, plate_q: 40.0, plate_mobility: 0.0047,
    plate_m2: 0.140, bright_hz: 3900.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.45, 0.24], [0.40, 0.32]], seed: 0x12c0_1062,
};

const AUDITORIUM: SoundBox = SoundBox {
    top_hz: 204.2, top_q: 20.0, top_kg: 0.110, top_m2: 0.040, volume_m3: 0.0190, hole_radius_m: 0.0500, air_q: 24.0,
    plate_from_hz: 262.0, plate_step_hz: 43.0, plate_to_hz: 11_500.0, plate_q: 40.0, plate_mobility: 0.0052,
    plate_m2: 0.110, bright_hz: 4500.0, bridge_hz: 0.0, bridge_q: 1.0, mics_m: [[0.45, 0.24], [0.40, 0.32]], seed: 0x12c0_102a,
};

pub fn sound_box(model: Model) -> &'static SoundBox {
    match model {
        Model::Dreadnought => &DREADNOUGHT,
        Model::Jumbo => &JUMBO,
        Model::Auditorium => &AUDITORIUM,
    }
}

/// Diameter of the steel wire or core in m, tension in newtons at the open note, and the losses by friction, by bending and by the air.
struct Gauge(f32, f32, f32, f32, f32);

// Diameters and tensions: D'Addario EJ38, .010 to .047 in. Cores: from the bending stiffness that Woodhouse and others measured on
// strings of nearly the same thickness (Acta Acustica 98 (2012), Table I (b), new steel strings), as are the three losses.
const E1: Gauge = Gauge(2.54e-4, 72.2, 7.0e-5, 0.007, 2.5);
const B2: Gauge = Gauge(3.56e-4, 79.4, 6.0e-5, 0.011, 1.0);
const BRONZE: [[Gauge; 2]; COURSE_COUNT] = [
    [E1, E1],
    [B2, B2],
    [Gauge(2.03e-4, 65.3, 7.0e-5, 0.007, 2.5), Gauge(3.80e-4, 124.1, 11.0e-5, 0.018, 1.2)],
    [Gauge(3.05e-4, 82.5, 7.0e-5, 0.007, 2.0), Gauge(3.90e-4, 118.8, 9.0e-5, 0.011, 1.3)],
    [Gauge(4.57e-4, 104.1, 6.0e-5, 0.011, 1.0), Gauge(4.15e-4, 109.7, 11.0e-5, 0.004, 1.2)],
    [Gauge(3.85e-4, 119.7, 10.0e-5, 0.014, 1.2), Gauge(4.70e-4, 88.6, 5.0e-5, 0.003, 1.7)],
];

/// The strings with a winding.
pub fn is_wound(course: usize, string: usize) -> bool {
    course == 5 || (course >= 2 && string == 1)
}

/// What the player can change about the strings and the neck.
#[derive(Copy, Clone, Debug)]
pub struct Setup {
    pub strings: StringSet,
    /// Fret that the capo closes.
    pub capo: i32,
    /// 1 is a new set, more for an old one.
    pub damping: f32,
    pub stiffness: f32,
    /// 0 for high strings, 1 for low ones.
    pub buzz: f32,
}

/// One string of a pair and the roughness of its surface.
pub fn string_spec(u: &Setup, course: usize, string: usize) -> (FrettedStringSpec, f32) {
    let g = &BRONZE[course][string];
    let wound = is_wound(course, string);
    let silk = u.strings == StringSet::Silk && wound;
    // Silk takes the place of a part of the steel and of the bronze.
    let (core, tension) = if silk { (0.88 * g.0, 0.80 * g.1) } else { (g.0, g.1) };
    let (friction, bending) = if silk { (7.0 * g.2, 12.0 * g.3) } else { (g.2, g.3) };
    let raised = if string == 0 { OCTAVE[course] } else { 0.0 };
    let nut_midi = STANDARD_TUNING[course] + raised;
    let speed = 2.0 * SCALE_M * midi_to_hz(nut_midi);
    const STEEL: f32 = 2.0e11;
    let core2 = core * core;
    let stiff = STEEL * PI * core2 * core2 / 64.0;
    // Woodhouse and others (2012), equation 4, as a decay in 1/s.
    let decay_at = |f: f32| {
        let k = 2.0 * PI * f / speed;
        let bend = stiff * k * k;
        PI * f * (tension * (friction + g.4 / (2.0 * PI * f)) + bend * bending) / (tension + bend)
    };
    let open_midi = nut_midi + u.capo as f32;
    let length_m = SCALE_M * exp2_f32(-u.capo as f32 / 12.0);
    // The string takes `decay + decay_hf f^2`: right at the open note and where the highs end.
    let (f0, high) = (midi_to_hz(open_midi), 7000.0);
    let decay_hf = (decay_at(high) - decay_at(f0)) / (high * high - f0 * f0);
    let height = 1.25 - 0.5 * u.buzz;
    let spec = FrettedStringSpec {
        open_midi,
        length_m,
        mass_kg_per_m: tension / (speed * speed),
        inharmonicity: u.stiffness * PI * PI * stiff / (tension * length_m * length_m),
        decay: (decay_at(f0) - decay_hf * f0 * f0) * u.damping,
        decay_hf: decay_hf * u.damping,
        stopped_decay: 0.5,
        stopped_decay_hf: 1.0e-8,
        detune_cents: 0.4,
        turn_rate: 1.0,
        elasticity: STEEL * 0.25 * PI * core2 / tension,
        neck: Neck {
            surface: NeckSurface::Frets((FRETS - u.capo) as u8),
            nut_height_m: if u.capo > 0 { 0.00030 } else { 0.00045 } * height,
            bridge_height_m: 0.0044 * height * (1.0 + 0.05 * course as f32) * sqrt_f32(length_m / SCALE_M),
            stiffness: 1.0e6,
            loss: 0.08,
        },
    };
    (spec, if wound { if silk { 0.45 } else { 1.0 } } else { 0.05 })
}
