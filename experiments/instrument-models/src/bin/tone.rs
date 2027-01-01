//! How bright brass is at five velocities: the part of the sound from the sixth partial up, in dB. `*`: darker than the softer one before it.
//! `tone` for all four, or `tone Trumpet`.
use instrument_models::{measure::{high_part, pitch, rms}, wind::*};
fn main() {
    instrument_models::wind::remember(); let (r, only) = (48000.0, std::env::args().nth(1));
    std::thread::scope(|s| { let jobs: Vec<_> = [(Kind::Trumpet, 54, 82), (Kind::Trombone, 40, 72), (Kind::Horn, 41, 77), (Kind::Tuba, 28, 58)].into_iter().filter(|(k, ..)| only.as_ref().is_none_or(|o| *o == format!("{k:?}"))).map(|(k, low, high)| s.spawn(move || {
        let (mut text, mut darker, mut gain, mut n) = (String::new(), 0, 0.0, 0);
        let mut w = Wind::new(k, r); w.learn(&(low..=high).collect::<Vec<_>>());
        for m in low..=high {
            let x: Vec<(f64, f64)> = [0.3, 0.5, 0.7, 0.8, 0.95].into_iter().map(|v| { let mut one = Wind::new(k, r); one.table = w.table.clone(); one.note(m, v, false);
                let x: Vec<f32> = (0..48000).map(|_| one.next()).collect(); (high_part(&x[24000..], pitch(&x[24000..], r, 440.0 * 2f64.powf((m as f64 - 69.0) / 12.0)).0, r), rms(&x[24000..]) as f64) }).collect();
            text += &format!("{m}:"); for (i, a) in x.iter().enumerate() { let d = i > 0 && a.0 < x[i - 1].0 - 1.0; darker += d as i32; text += &format!(" {:.1}{}", a.0, if d { "*" } else { "" }); } text += "  ";
            gain += x[4].0 - x[0].0; n += 1;
        }
        format!("{k:?}: {darker} darker, loud against soft {:+.1} dB\n  {text}", gain / n as f64) })).collect();
        for j in jobs { println!("{}", j.join().unwrap()); } });
}
