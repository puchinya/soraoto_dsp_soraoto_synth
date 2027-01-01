//! What every instrument has to pass before anyone listens to it, over its whole range: `cargo run --release --example check -- [name ...]`.
//! The noise of the rendered files is for `tools/analyze_samples.py`.
#[path = "audition.rs"] #[allow(dead_code)] mod audition;
use audition::{make, Note, Phrase, ALL};
use instrument_models::{measure::rms, violin::Stroke};
use pitch_check::{judge, judge_struck};
use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};

/// Lowest and highest key, whether the touch makes it louder, and whether it falls silent after the release.
fn range(name: &str) -> (i32, i32, bool, bool) {
    match name {
        "violin" => (55, 96, true, true), "viola" => (48, 84, true, true), "cello" => (36, 76, true, true), "contrabass" => (28, 60, true, true),
        "strings_wide" | "tremolo_strings" => (36, 91, true, true), "pizzicato_strings" => (36, 84, true, true),
        "clarinet" => (50, 89, true, true), "oboe" => (58, 88, true, true), "bassoon" => (34, 72, true, true), "alto_sax" => (49, 80, true, true), "tenor_sax" => (44, 75, true, true),
        "concert_flute" => (60, 93, true, true), "piccolo" => (74, 103, true, true), "recorder" => (72, 96, true, true), "shakuhachi" => (62, 86, true, true), "pan_flute" => (60, 91, true, true),
        "trumpet" => (54, 82, true, true), "trombone" => (40, 72, true, true), "french_horn" => (41, 77, true, true), "tuba" => (28, 58, true, true), "brass_pop" => (52, 79, true, true),
        "accordion" => (53, 89, true, true), "harmonica" => (60, 91, true, true), "church_organ" => (36, 91, false, true),
        "harp_glass" => (36, 91, true, false), "harpsichord" => (36, 84, false, true), "koto" => (43, 81, true, false), "shamisen" => (48, 79, true, false), "sitar" => (45, 77, true, false), "clavinet" => (36, 84, true, true),
        "ep_keys" => (36, 91, true, true), "celesta" => (60, 103, true, true), "kalimba" => (53, 84, true, false), "music_box" => (65, 96, true, false),
        "marimba" => (45, 91, true, false), "xylophone" => (65, 103, true, false), "vibraphone" => (53, 89, true, true), "glockenspiel" => (79, 103, true, false),
        "vocal_ah" => (45, 79, true, true), "choir_aah" => (40, 79, true, true), _ => panic!("{name}"),
    }
}
/// Plays notes one after the other, each alone, and gives each with the two seconds after its release.
fn notes(name: &str, keys: &[(i32, f64)], rate: f64) -> Vec<(Vec<f32>, Vec<f32>)> {
    const LONG: f64 = 1.0; const REST: f64 = 2.0;
    let stroke = if name == "tremolo_strings" { Stroke::Tremolo } else { Stroke::Detache };
    let phrase: Phrase = keys.iter().enumerate().map(|(i, (midi, vel))| Note { at: i as f64 * (LONG + REST), long: LONG, midi: *midi, vel: *vel, stroke }).collect();
    let (phrase, mut player) = make(name, Some(&phrase), rate);
    phrase.iter().enumerate().map(|(i, n)| {
        let part = |player: &mut dyn audition::Player, seconds: f64| -> Vec<f32> { (0..(seconds * rate) as usize).map(|_| { let x = player.next(); 0.5 * (x[0] + x[1]) }).collect() };
        player.on(i as u64, n); let on = part(&mut *player, LONG); player.off(i as u64); (on, part(&mut *player, REST))
    }).collect()
}
fn db(x: f64) -> f64 { 20.0 * x.max(1e-12).log10() }
fn check(name: &str) -> Vec<(&'static str, Vec<String>)> {
    let (low, high, touch, damped) = range(name); let middle = (low + high) / 2;
    let keys: Vec<_> = (low..=high).step_by(3).map(|k| (k, 0.7)).collect(); let all = notes(name, &keys, 48000.0);
    let struck = audition::dies_away(name);
    let mut out = vec![];
    out.push(("finite", keys.iter().zip(&all).filter(|(_, (a, b))| a.iter().chain(b).any(|x| !x.is_finite())).map(|(k, _)| k.0.to_string()).collect()));
    let level: Vec<f64> = all.iter().map(|(a, _)| db(rms(a))).collect();
    // A key that lies far under those on both sides, or does not sound at all.
    out.push(("speaks", keys.iter().zip(&level).filter(|(_, l)| **l < -70.0).map(|(k, _)| k.0.to_string()).collect()));
    out.push(("even", (1..keys.len().max(2) - 1).filter_map(|i| { let d = 0.5 * (level[i - 1] + level[i + 1]) - level[i]; (d.abs() > 6.0).then(|| format!("{} {:+.0}dB ({:.0} {:.0} {:.0})", keys[i].0, -d, level[i - 1], level[i], level[i + 1])) }).collect()));
    // Sections, choirs, organs and trembling reeds are many pitches at once.
    let alone = !["strings_wide", "tremolo_strings", "brass_pop", "choir_aah", "church_organ", "accordion"].contains(&name);
    // What dies away is judged from its attack on, by its lowest partial.
    let tune = |k: i32, x: &[f32], rate: f64| { let y = &x[(0.3 * rate) as usize..]; let v = if struck { judge_struck(x, rate, k as f64) } else { judge(y, rate, k as f64) }; v.fault.map(|_| format!("{k} {:+.0}c/{:.2}/{:.0}%", v.cents, v.periodic, 100.0 * v.share)) };
    if alone { out.push(("in tune", keys.iter().zip(&all).filter_map(|(k, (a, _))| tune(k.0, a, 48000.0)).collect()));
        // Every key of what is struck or plucked, soft and hard. A wind or a bow is corrected by its player for each loudness.
        let more: Vec<_> = if struck { (low..=high).flat_map(|k| [(k, 0.3), (k, 0.9)]).collect() } else { (low + 1..=high).step_by(6).flat_map(|k| [(k, 0.3), (k, 0.9)]).collect() };
        out.push(("in tune soft and hard", more.iter().zip(&notes(name, &more, 48000.0)).filter_map(|(k, (a, _))| tune(k.0, a, 48000.0).map(|t| format!("{t} at {}", k.1))).collect()));
        out.push(("in tune at 44.1 and 96 kHz", [44100.0, 96000.0].into_iter().flat_map(|r| { let k: Vec<_> = [low + 3, middle, high - 3].map(|k| (k, 0.7)).to_vec(); let x = notes(name, &k, r); k.iter().zip(&x).filter_map(|(k, (a, _))| tune(k.0, a, r).map(|t| format!("{t}@{:.0}", r / 1000.0))).collect::<Vec<_>>() }).collect())); }
    if touch { let v: Vec<_> = [0.15, 0.4, 0.7, 1.0].map(|v| (middle, v)).to_vec(); let l: Vec<f64> = notes(name, &v, 48000.0).iter().map(|(a, _)| db(rms(a))).collect();
        out.push(("louder with velocity", if l.windows(2).all(|w| w[1] > w[0]) { vec![] } else { vec![l.iter().map(|l| format!("{l:.0}")).collect::<Vec<_>>().join("/")] })); }
    if damped { out.push(("silent after the release", keys.iter().zip(&all).filter_map(|(k, (a, b))| { let d = db(rms(&b[b.len() * 3 / 4..])) - db(rms(a)); (d > -50.0).then(|| format!("{} {d:.0}dB", k.0)) }).collect())); }
    // The release itself: no step in the samples that is far sharper than all the sound before it.
    out.push(("releases without a click", keys.iter().zip(&all).filter_map(|(k, (a, b))| { let jump = |x: &[f32]| x.windows(5).fold(0.0f32, |m, x| m.max((x[4] - 4.0 * x[3] + 6.0 * x[2] - 4.0 * x[1] + x[0]).abs())); let t: Vec<f32> = a[a.len() - 4..].iter().chain(&b[..9600]).copied().collect(); let (before, after) = (jump(&a[a.len() / 2..]), jump(&t)); (after > 3.0 * before && db(after as f64) > db(rms(a)) - 40.0).then(|| format!("{} x{:.0}", k.0, after / before)) }).collect()));
    out
}
fn main() {
    // Vibrato would hide the pitch. Nothing else runs yet that could read this.
    unsafe { std::env::set_var("PLAIN", "1") };
    let want: Vec<String> = std::env::args().skip(1).collect(); let names: Vec<&str> = ALL.iter().map(|a| a.0).filter(|n| want.is_empty() || want.iter().any(|w| w == n)).collect();
    let (next, rows) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|s| for _ in 0..5 { s.spawn(|| while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) { let r = check(name); rows.lock().unwrap().push((*name, r)); }); });
    let mut rows = rows.into_inner().unwrap(); rows.sort(); let mut failed = 0;
    for (name, r) in &rows { let bad: Vec<String> = r.iter().filter(|(_, b)| !b.is_empty()).map(|(w, b)| format!("{w}: {}", b.join(", "))).collect(); if bad.is_empty() { println!("PASS {name}"); } else { failed += 1; println!("FAIL {name}\n     {}", bad.join("\n     ")); } }
    println!("{} of {} pass", rows.len() - failed, rows.len()); if failed > 0 { std::process::exit(1); }
}
