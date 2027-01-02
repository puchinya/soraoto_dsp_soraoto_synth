//! What the players of the winds have practised, made ready by the build script: the tubes from their shapes, the rest from `winds.txt`.
use crate::{kinds::{Kind, Mode, MODES}, same::Same, wind::Learnt};

pub struct Tube { pub at: u8, pub modes: [[f64; 4]; MODES] }
pub struct Skill { pub ratio: [f64; 3], pub level: f32, pub lips: f32, pub low: f32, pub high: f32, pub crest: [f32; 2], pub bent: [f32; 4] }
include!(concat!(env!("OUT_DIR"), "/winds.rs"));

/// The note that an instrument plays, at the rate of the output. Beyond its range the player takes an instrument of another size and plays
/// its first or last note. None if nothing was practised on this one.
pub fn learnt(kind: Kind, pitch: f64, out_rate: f64) -> Option<Learnt> {
    let (low, from, count) = RANGES[kind as usize];
    if count == 0 { return None; }
    let midi = (pitch.round() as i32).clamp(low, low + count as i32 - 1);
    let i = from + (midi - low) as usize;
    let rate = if kind.plain() { out_rate } else { crate::half::inner_rate(out_rate) };
    // The table whose rate is the nearest.
    let at = if { let [a, b] = kind.rates().map(f64::from); (rate - a).abs() < (rate - b).abs() } { 0 } else { 1 };
    let (t, s) = (&TUBES[i], &SKILLS[at][i]);
    Some(Learnt { midi, modes: t.modes.map(|[hz, q, peak, out]| Mode { hz, q, peak, out }), at: t.at as usize, ratio: s.ratio, level: s.level, lips: s.lips, low: s.low, high: s.high, crest: s.crest, bent: s.bent, good: true, size: ((pitch - midi as f64) / 12.0).exp2_s() })
}
