//! What every instrument has to pass before anyone listens to it, over its whole range: `cargo run --release --example check -- [name ...]`.
//! The noise of the rendered files is for `tools/analyze_samples.py`.
#[path = "audition.rs"] #[allow(dead_code)] mod audition;
use audition::{make, Note, Phrase, ALL};
use instrument_models::{measure::{rms, slur_line}, violin::Stroke, voice::Singers};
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
const LONG: f64 = 1.0; const REST: f64 = 2.0;
fn phrase(name: &str, keys: &[(i32, f64)]) -> Phrase {
    let stroke = if name == "tremolo_strings" { Stroke::Tremolo } else { Stroke::Detache };
    keys.iter().enumerate().map(|(i, (midi, vel))| Note { at: i as f64 * (LONG + REST), long: LONG, midi: *midi, vel: *vel, stroke }).collect()
}
fn part(player: &mut dyn audition::Player, seconds: f64, rate: f64) -> Vec<f32> { (0..(seconds * rate) as usize).map(|_| { let x = player.next(); 0.5 * (x[0] + x[1]) }).collect() }
/// Plays notes one after the other, each alone, and gives each with the time after its release.
fn play(player: &mut dyn audition::Player, phrase: &Phrase, rest: f64, rate: f64) -> Vec<(Vec<f32>, Vec<f32>)> {
    phrase.iter().enumerate().map(|(i, n)| { player.on(i as u64, n); let on = part(player, LONG, rate); player.off(i as u64); (on, part(player, rest, rate)) }).collect()
}
fn notes(name: &str, keys: &[(i32, f64)], rate: f64) -> Vec<(Vec<f32>, Vec<f32>)> { let (phrase, mut player) = make(name, Some(&phrase(name, keys)), rate); play(&mut *player, &phrase, REST, rate) }
/// Slurs over every interval up to an octave, soft, in the middle and loud. No slur may sink further than `DIP` within 150 ms, nor end
/// softer than that, and the note it leads to must be in tune. The level to compare with is that of the same notes played alone: `alone` for a
/// key and a velocity.
fn slurs(name: &str, low: i32, high: i32, alone: impl Fn(i32, f64) -> f64) -> Vec<String> {
    const R: f64 = 48000.0; const EACH: f64 = 0.6;
    let at = |t: f64| (t * R) as usize; let keys = slur_line(low, high, 49); let mut bad = vec![];
    for vel in [0.3, 0.7, 0.95] {
        let p: Phrase = keys.iter().enumerate().map(|(i, k)| Note { at: i as f64 * EACH, long: EACH, midi: *k, vel, stroke: if i > 0 { Stroke::Legato } else { Stroke::Detache } }).collect();
        let (p, mut player) = make(name, Some(&p), R);
        for (i, n) in p.iter().enumerate() {
            player.on(i as u64, n); if i > 0 { player.off(i as u64 - 1); } let x = part(&mut *player, EACH, R); if i == 0 { continue; }
            // Two periods at least, or the wave itself would count as a dip.
            let w = at(0.01f64.max(2.0 / pitch_check::hz(keys[i].min(keys[i - 1]) as f64)));
            let least = (0..at(0.15)).step_by(w / 2).map(|t| rms(&x[t..t + w])).fold(f64::MAX, f64::min);
            let (dip, end) = (db(least) - alone(keys[i - 1], vel).min(alone(keys[i], vel)), db(rms(&x[at(0.3)..])) - alone(keys[i], vel)); let v = judge(&x[at(0.3)..], R, keys[i] as f64);
            let mut why = vec![]; if dip < DIP { why.push(format!("dips {dip:.0}dB")); } if end < DIP { why.push(format!("ends {end:.0}dB")); } if v.fault.is_some() { why.push(format!("{:+.0}c/{:.2}", v.cents, v.periodic)); }
            if !why.is_empty() { bad.push(format!("{}-{} at {vel} {}", keys[i - 1], keys[i], why.join(" "))); }
        }
    }
    bad
}
/// A slur may fall so far for a moment, in dB. Deeper is heard as a gap.
const DIP: f64 = -10.0;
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
    // What dies away is judged from its attack on, by its lowest partial.
    let tune = |k: f64, x: &[f32], rate: f64| { let y = &x[(0.3 * rate) as usize..]; let v = if struck { judge_struck(x, rate, k) } else { judge(y, rate, k) }; v.fault.map(|_| format!("{:+.0}c/{:.2}/{:.0}%", v.cents, v.periodic, 100.0 * v.share)) };
    // Every key, each time alone. Sections, choirs, organs and accordions are many pitches at once, so each of their players, pipes,
    // reeds and singers plays alone.
    let every = |loud: &[f64], step: usize| -> Vec<(i32, f64)> { loud.iter().flat_map(|v| (low..=high).step_by(step).map(|k| (k, *v))).collect() };
    let many = ["strings_wide", "tremolo_strings", "brass_pop", "choir_aah", "church_organ", "accordion"].contains(&name);
    let mut judged = 0; let mut alone: Vec<(i32, f64, f64)> = vec![];
    if many {
        let keys = every(if touch { &[0.3, 0.7, 0.9] } else { &[0.7] }, if name == "brass_pop" || name == "church_organ" { 1 } else { 3 });
        let mut parts = audition::parts(name, &(low..=high).collect::<Vec<_>>(), 48000.0); let p = phrase(name, &keys);
        let bad = std::thread::scope(|s| { let jobs: Vec<_> = parts.drain(..).map(|(who, off, player)| { let (p, tune) = (&p, &tune); s.spawn(move || { let mut player = player; play(&mut *player, p, 0.3, 48000.0).iter().zip(p).filter_map(|((a, _), n)| tune(n.midi as f64 + off, a, 48000.0).map(|t| format!("{who} {} {t} at {}", n.midi, n.vel))).collect::<Vec<_>>() }) }).collect(); judged += jobs.len() * keys.len(); jobs.into_iter().flat_map(|j| j.join().unwrap()).collect() });
        out.push(("in tune, each alone", bad));
    } else {
        let keys = every(&[0.3, 0.7, 0.9], 1); judged += keys.len(); let (p, mut player) = make(name, Some(&phrase(name, &keys)), 48000.0);
        // What nothing stops would still sound under the next note, so each note gets its own instrument.
        let heard = if audition::rings(name) { p.iter().flat_map(|n| play(&mut *make(name, Some(&vec![n.clone()]), 48000.0).1, &vec![n.clone()], 0.0, 48000.0)).collect() } else { play(&mut *player, &p, if struck { REST } else { 0.3 }, 48000.0) };
        alone = keys.iter().zip(&heard).map(|(k, (a, _))| (k.0, k.1, db(rms(&a[14400..])))).collect();
        out.push(("in tune", keys.iter().zip(&heard).filter_map(|(k, (a, _))| tune(k.0 as f64, a, 48000.0).map(|t| format!("{} {t} at {}", k.0, k.1))).collect()));
        out.push(("in tune at 44.1 and 96 kHz", [44100.0, 96000.0].into_iter().flat_map(|r| { let k: Vec<_> = [low + 3, middle, high - 3].map(|k| (k, 0.7)).to_vec(); judged += 3; let x = notes(name, &k, r); k.iter().zip(&x).filter_map(|(k, (a, _))| tune(k.0 as f64, a, r).map(|t| format!("{} {t}@{:.0}", k.0, r / 1000.0))).collect::<Vec<_>>() }).collect()));
    }
    out.push(("the pitch of any note", if judged == 0 { vec!["NOT RUN".into()] } else { vec![] }));
    if matches!(audition::ALL.iter().find(|a| a.0 == name).unwrap().1, "擦弦" | "リード" | "フルート属" | "金管") && !many || name == "vocal_ah" { out.push(("slurs", slurs(name, low, high, |k, v| alone.iter().filter(|a| a.0 == k).min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs())).unwrap().2))); }
    // The tube of a voice must be as long at every rate, or the vowel is another.
    if ["vocal_ah", "choir_aah"].contains(&name) { let f = |r: f32| Singers::new(r, true, 1).formants(0.0); let at = f(48000.0);
        out.push(("the same vowel at 44.1 and 96 kHz", [44100.0, 88200.0, 96000.0].into_iter().filter_map(|r| { let v = f(r); (0..3).any(|i| (v[i] as f64 / at[i] as f64 - 1.0).abs() > 0.05).then(|| format!("{:?} not {:?}@{r}", &v[..3], &at[..3])) }).collect())); }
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
