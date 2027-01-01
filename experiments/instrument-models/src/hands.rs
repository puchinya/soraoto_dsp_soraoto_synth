//! A body answers some notes more than others. A player hears that and plays the weak ones harder.
use crate::same::Same;
/// How much harder each key has to be played, from what the body gives back for one push at the bridge. `share`: how much of the
/// difference the player makes up for.
pub fn even(answer: &[f32], rate: f32, share: f32) -> Vec<f32> {
    // The force of a string on the bridge: partials that fall with their number.
    let level: Vec<f32> = (0..128).map(|key| {
        let f = 440.0 * ((key as f32 - 69.0) / 12.0).exp2_s();
        let power: f32 = (1..=8).map(|n| n as f32).filter(|n| n * f < 0.4 * rate).map(|n| {
            let (s, c) = (std::f32::consts::TAU * n * f / rate).sin_cos_s();
            let (mut re, mut im, mut a, mut b) = (0.0f32, 0.0f32, 1.0f32, 0.0f32);
            for x in answer { re += x * a; im += x * b; (a, b) = (a * c - b * s, a * s + b * c); }
            (re * re + im * im) / (n * n)
        }).sum();
        0.5 * power.max(1e-30).ln_s()
    }).collect();
    (0..128usize).map(|k| {
        let near = &level[k.saturating_sub(6)..(k + 7).min(128)];
        (share * (near.iter().sum::<f32>() / near.len() as f32 - level[k])).exp_s().clamp(0.5, 2.0)
    }).collect()
}
