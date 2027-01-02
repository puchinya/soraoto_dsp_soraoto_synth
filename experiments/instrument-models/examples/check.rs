//! What every instrument has to pass before anyone listens to it, over its whole range: `cargo run --release --example check -- [name ...]`.
//! The noise of the rendered files is for `tools/noise-audit`.
#[path = "audition.rs"] #[allow(dead_code)] mod audition;
use audition::{make, Note, Phrase, ALL};
use instrument_models::{measure::{high_part, pitch, rms, slur_line, slurred, step, BURST, CLICK, DIP}, violin::Stroke, voice::Singers, half::BLOCK, wind::{four, Alone as Wind}};
use pitch_check::{hz, judge, judge_struck};
use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};

/// Lowest and highest key, whether the touch makes it louder, and whether it falls silent after the release.
fn range(name: &str) -> (i32, i32, bool, bool) {
    match name {
        "violin" => (55, 96, true, true), "viola" => (48, 84, true, true), "cello" => (36, 76, true, true), "contrabass" => (28, 60, true, true),
        "strings_wide" | "tremolo_strings" => (36, 91, true, true), "pizzicato_strings" => (36, 84, true, true),
        "clarinet" => (50, 89, true, true), "oboe" => (58, 88, true, true), "bassoon" => (34, 72, true, true), "alto_sax" => (49, 80, true, true), "tenor_sax" | "sax_warm" => (44, 75, true, true),
        "concert_flute" | "flute_air" => (60, 93, true, true), "piccolo" => (74, 103, true, true), "recorder" => (72, 96, true, true), "shakuhachi" => (62, 86, true, true), "pan_flute" => (60, 91, true, true),
        "trumpet" => (54, 82, true, true), "trombone" => (40, 72, true, true), "french_horn" => (41, 77, true, true), "tuba" => (28, 58, true, true), "brass_pop" => (52, 79, true, true),
        "accordion" => (53, 89, true, true), "harmonica" => (60, 91, true, true), "church_organ" => (36, 91, false, true),
        "harp_glass" => (36, 91, true, false), "harpsichord" => (36, 84, false, true), "koto" => (43, 81, true, false), "shamisen" => (48, 79, true, false), "sitar" => (45, 77, true, false), "clavinet" => (36, 84, true, true),
        "ep_keys" | "ep_bell" => (36, 91, true, true), "celesta" => (60, 103, true, true), "kalimba" => (53, 84, true, false), "music_box" => (65, 96, true, false),
        "marimba" => (45, 91, true, false), "xylophone" => (65, 103, true, false), "vibraphone" => (53, 89, true, true), "glockenspiel" => (79, 103, true, false),
        "vocal_ah" => (45, 79, true, true), "choir_aah" | "choir_ooh" => (40, 79, true, true), _ => panic!("{name}"),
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
/// Every slur up to an octave, soft, in the middle and loud: no dip, burst or click on the way (the limits are in `measure.rs`), and the note
/// it leads to is in tune and as loud as alone. `alone`: the level of a key played alone at a velocity.
fn slurs(name: &str, low: i32, high: i32, alone: impl Fn(i32, f64) -> f64 + Sync) -> Vec<String> {
    let keys = slur_line(low, high);
    // Cut into pieces that run side by side. Each begins with a tongued note, and each slur belongs to one piece.
    let pieces: Vec<(f64, &[i32])> = [0.3, 0.7, 0.95].into_iter().flat_map(|v| (0..keys.len() - 1).step_by(PIECE).map(move |i| (v, i))).map(|(v, i)| (v, &keys[i..(i + PIECE + 1).min(keys.len())])).collect();
    let run = |jobs: &[(f64, &[i32])]| { let mut bad = vec![vec![]; jobs.len()];
        let (all, mut players): (Vec<Phrase>, Vec<_>) = jobs.iter().map(|(vel, keys)| make(name, Some(&keys.iter().enumerate().map(|(i, k)| Note { at: i as f64 * EACH, long: EACH, midi: *k, vel: *vel, stroke: if i > 0 { Stroke::Legato } else { Stroke::Detache } }).collect()), R)).unzip();
        let mut before = vec![vec![]; jobs.len()];
        for i in 0..all.iter().map(|p| p.len()).max().unwrap() {
            for (p, player) in all.iter().zip(&mut players) { if let Some(n) = p.get(i) { player.on(i as u64, n); if i > 0 { player.off(i as u64 - 1); } } }
            for (j, x) in parts(&mut players, EACH).into_iter().enumerate() { let (vel, keys) = jobs[j]; if i >= keys.len() { continue; }
                if i > 0 { bad[j].extend(slur_fault(&before[j], &x, keys[i - 1], keys[i], vel, &alone).map(|why| format!("{}-{} at {vel} {why}", keys[i - 1], keys[i]))); }
                before[j] = x[LATE..].to_vec();
            }
        }
        bad.concat() };
    // A note that was slurred to rings otherwise than a tongued one, so each slur also begins from a tongued note.
    let pairs: Vec<Vec<(i32, i32)>> = keys.windows(2).map(|k| (k[0], k[1])).collect::<Vec<_>>().chunks(PIECE).map(|c| c.to_vec()).collect();
    let pairs: Vec<(f64, &[(i32, i32)])> = [0.3, 0.7, 0.95].into_iter().flat_map(|v| pairs.iter().map(move |p| (v, &p[..]))).collect();
    let tongued = |jobs: &[(f64, &[(i32, i32)])]| { let mut bad = vec![vec![]; jobs.len()];
        let note = |midi, vel, stroke| Note { at: 0.0, long: EACH, midi, vel, stroke };
        let mut players: Vec<_> = jobs.iter().map(|(vel, _)| make(name, Some(&(low..=high).map(|k| note(k, *vel, Stroke::Detache)).collect()), R).1).collect();
        for i in 0..jobs.iter().map(|j| j.1.len()).max().unwrap() { let id = 2 * i as u64; let now = || jobs.iter().map(|(vel, pairs)| pairs.get(i).map(|(a, b)| (*a, *b, *vel)));
            for (n, p) in now().zip(&mut players) { if let Some((a, _, vel)) = n { p.on(id, &note(a, vel, Stroke::Detache)); } } let before = parts(&mut players, 0.45);
            for (n, p) in now().zip(&mut players) { if let Some((_, b, vel)) = n { p.on(id + 1, &note(b, vel, Stroke::Legato)); p.off(id); } } let x = parts(&mut players, EACH);
            for p in &mut players { p.off(id + 1); } parts(&mut players, 0.1);
            for (j, n) in now().enumerate() { if let Some((a, b, vel)) = n { bad[j].extend(slur_fault(&before[j][9600..], &x[j], a, b, vel, &alone).map(|why| format!("tongued {a}-{b} at {vel} {why}"))); } }
        }
        bad.concat() };
    // Four winds at a time take little longer than one. Anything else has a core of its own.
    let together = if make(name, Some(&vec![Note { at: 0.0, long: EACH, midi: low, vel: 0.7, stroke: Stroke::Detache }]), R).1.wind().is_some() { 4 } else { 1 };
    let pieces: Vec<_> = pieces.chunks(together).collect(); let pairs: Vec<_> = pairs.chunks(together).collect();
    let mut bad = side_by_side(&pieces, run); bad.extend(side_by_side(&pairs, tongued)); bad
}
/// The next part of several players, at most four. Single winds are calculated together, with the same bits as each alone.
fn parts(players: &mut [Box<dyn audition::Player>], seconds: f64) -> Vec<Vec<f32>> {
    if players.iter_mut().any(|p| p.wind().is_none()) { return players.iter_mut().map(|p| part(&mut **p, seconds, R)).collect(); }
    let mut winds: Vec<&mut Wind> = players.iter_mut().map(|p| &mut **p.wind().unwrap()).collect(); let who: Vec<u8> = (0..winds.len() as u8).collect();
    let n = (seconds * R) as usize; let mut all = vec![Vec::with_capacity(n); winds.len()]; let mut out = vec![[0.0; BLOCK]; winds.len()];
    for at in (0..n).step_by(BLOCK) { let n = BLOCK.min(n - at); four::play(&mut winds, &who, n, &mut out); for (a, o) in all.iter_mut().zip(&out) { a.extend_from_slice(&o[..n]); } }
    all
}
const R: f64 = 48000.0; const EACH: f64 = 0.6; const LATE: usize = 14400; const PIECE: usize = 100;
/// Runs the jobs on all cores and gives their answers in the order of the jobs.
fn side_by_side<J: Copy + Sync, T: Send>(jobs: &[J], run: impl Fn(J) -> Vec<T> + Sync) -> Vec<T> {
    let (next, done) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|s| for _ in 0..jobs.len().min(std::thread::available_parallelism().map_or(4, |n| n.get())) { s.spawn(|| while let Some(job) = { let i = next.fetch_add(1, Ordering::Relaxed); jobs.get(i).map(|j| (i, *j)) } { let r = run(job.1); done.lock().unwrap().push((job.0, r)); }); });
    let mut done = done.into_inner().unwrap(); done.sort_by_key(|d| d.0); done.into_iter().flat_map(|d| d.1).collect()
}
fn slur_fault(before: &[f32], x: &[f32], a: i32, b: i32, vel: f64, alone: &impl Fn(i32, f64) -> f64) -> Option<String> {
    let s = slurred(before, x, [alone(a, vel), alone(b, vel)], pitch_check::hz(a.min(b) as f64), R); let v = judge(&x[LATE..], R, b as f64);
                let why: Vec<String> = [(s.dip < DIP).then(|| format!("dips {:.0}dB", s.dip)), (s.burst > BURST).then(|| format!("bursts {:+.0}dB", s.burst)), (s.end < DIP).then(|| format!("ends {:.0}dB", s.end)), (s.click > CLICK).then(|| format!("clicks x{:.0}", s.click)), v.fault.map(|_| format!("{:+.0}c/{:.2}", v.cents, v.periodic))].into_iter().flatten().collect();
    (!why.is_empty()).then(|| why.join(" "))
}
/// A key let go right after a slur: 80 to 140 ms later nothing may sound that does not after a long note, neither the new note nor the one before.
fn slurs_released(name: &str, low: i32, high: i32) -> Vec<String> {
    let pairs: Vec<(i32, i32)> = (low..=high - 2).step_by(3).flat_map(|k| [(k, k + 2), (k + 2, k)]).collect();
    let note = |midi, stroke| Note { at: 0.0, long: 1.0, midi, vel: 0.7, stroke };
    let all: Phrase = (low..=high).map(|k| note(k, Stroke::Detache)).collect(); let (_, mut player) = make(name, Some(&all), R); let mut id = 0;
    pairs.iter().flat_map(|(a, b)| [0.03, 0.06].map(|t| (*a, *b, t))).filter_map(|(a, b, t)| {
        let mut left = |slur: bool| { id += 2; player.on(id, &note(a, Stroke::Detache)); let steady = part(&mut *player, 0.5, R);
            if slur { player.on(id + 1, &note(b, Stroke::Legato)); player.off(id); part(&mut *player, t, R); player.off(id + 1); } else { player.off(id); }
            let x = part(&mut *player, 0.6, R); db(rms(&x[3840..6720])) - db(rms(&steady[14400..])) };
        let (slurred, plain) = (left(true), left(false));
        (slurred > -20.0 && slurred > plain + 10.0).then(|| format!("{a}-{b} let go after {:.0}ms {slurred:+.0}dB ({plain:+.0}dB)", 1000.0 * t))
    }).collect()
}
/// The part of the sound from the sixth partial up, in dB, must grow by this much from soft to loud, in the mean of the notes, and no note may get
/// darker by more than this from one velocity to the next.
const BRIGHTER: f64 = 6.0; const DARKER: f64 = 1.0;
fn bright(name: &str, low: i32, high: i32) -> Vec<String> {
    let keys: Vec<i32> = (low..=high).collect(); let loud = [0.3, 0.5, 0.7, 0.8, 0.95];
    let all: Vec<(i32, Vec<f64>)> = side_by_side(&keys, |k| vec![(k, loud.iter().map(|vel| { let n = Note { at: 0.0, long: 1.0, midi: k, vel: *vel, stroke: Stroke::Detache }; let (_, mut p) = make(name, Some(&vec![n]), R); p.on(0, &n); let x = part(&mut *p, 1.0, R); let x = &x[24000..]; high_part(x, pitch(x, R, hz(k as f64)).0, R) }).collect())]);
    let mean = all.iter().map(|(_, x)| x[x.len() - 1] - x[0]).sum::<f64>() / all.len() as f64;
    let mut bad: Vec<String> = all.iter().flat_map(|(k, x)| (1..x.len()).filter(|i| x[*i] < x[i - 1] - DARKER).map(move |i| format!("{k} {:+.1}dB from {} to {}", x[i] - x[i - 1], loud[i - 1], loud[i]))).collect();
    if mean < BRIGHTER { bad.push(format!("only {mean:+.1}dB from soft to loud")); } bad
}
/// A key let go 1 ms after it was struck, while the note before still sounds: no click in the next 30 ms.
fn touched(name: &str, low: i32, high: i32) -> Vec<String> {
    let keys: Vec<i32> = (0..5).map(|i| low + (high - low) * i / 4).collect(); let note = |midi, vel| Note { at: 0.0, long: 0.5, midi, vel, stroke: Stroke::Detache };
    side_by_side(&[0.3, 0.7, 0.95], |vel| { let mut bad = vec![]; let (_, mut player) = make(name, Some(&keys.iter().map(|k| note(*k, vel)).collect()), R); let mut id = 0;
        let steady: Vec<f64> = keys.iter().map(|k| { id += 1; player.on(id, &note(*k, vel)); let x = part(&mut *player, 0.5, R); player.off(id); part(&mut *player, 0.5, R); step(&x[14400..]) }).collect();
        for (i, a) in keys.iter().enumerate() { for (j, b) in keys.iter().enumerate() { id += 2;
            player.on(id, &note(*a, vel)); let before = part(&mut *player, 0.5, R); player.off(id); player.on(id + 1, &note(*b, vel)); let mut x = part(&mut *player, 0.001, R); player.off(id + 1); x.extend(part(&mut *player, 0.03, R)); part(&mut *player, 0.5, R);
            let sharp = step(&[&before[before.len() - 3..], &x].concat()) / steady[i].max(steady[j]); if sharp > CLICK { bad.push(format!("{a}-{b} at {vel} x{sharp:.0}")); } } }
        bad })
}
/// Notes tongued or bowed anew while the one before still sounds or has just ended: no click in the first 30 ms.
fn repeated(name: &str, low: i32, high: i32) -> Vec<String> {
    let keys: Vec<i32> = (0..5).map(|i| low + (high - low) * i / 4).collect(); let jobs: Vec<(f64, f64)> = [0.3, 0.7, 0.95].into_iter().flat_map(|v| [0.0, 0.02, 0.05].map(|gap| (v, gap))).collect();
    side_by_side(&jobs, |(vel, gap)| { let mut bad = vec![]; let note = |midi| Note { at: 0.0, long: 0.5, midi, vel, stroke: Stroke::Detache };
        let (_, mut player) = make(name, Some(&keys.iter().map(|k| note(*k)).collect()), R); let mut id = 0;
        for a in &keys { for b in &keys { id += 2;
            player.on(id, &note(*a)); let before = part(&mut *player, 0.5, R); player.off(id); let rest = part(&mut *player, gap, R); player.on(id + 1, &note(*b)); let x = part(&mut *player, 0.5, R); player.off(id + 1); part(&mut *player, 0.3, R);
            let steady = step(&before[14400..]).max(step(&x[14400..])); let (first, after): (Vec<f32>, _) = ([&before[..], &rest].concat(), &x[..1440]);
            let sharp = step(&[&first[first.len() - 3..], after].concat()) / steady; if sharp > CLICK { bad.push(format!("{a}-{b} at {vel} after {:.0}ms x{sharp:.0}", 1000.0 * gap)); } } }
        bad })
}
fn db(x: f64) -> f64 { 20.0 * x.max(1e-12).log10() }
fn check(name: &str) -> Vec<(&'static str, Vec<String>)> {
    let (low, high, touch, damped) = range(name); let middle = (low + high) / 2;
    // A wind player practises all notes at once, which uses all cores.
    make(name, Some(&phrase(name, &(low..=high).map(|k| (k, 0.7)).collect::<Vec<_>>())), R);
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
    let many = ["strings_wide", "tremolo_strings", "brass_pop", "choir_aah", "choir_ooh", "church_organ", "accordion", "pizzicato_strings"].contains(&name);
    let slurred_ones = matches!(audition::ALL.iter().find(|a| a.0 == name).unwrap().1, "擦弦" | "リード" | "フルート属" | "金管") && !many || name == "vocal_ah";
    let mut judged = 0; let mut alone: Vec<(i32, f64, f64)> = vec![];
    if many {
        let keys = every(if touch { &[0.3, 0.7, 0.9] } else { &[0.7] }, if matches!(name, "brass_pop" | "church_organ" | "pizzicato_strings") { 1 } else { 3 });
        let mut parts = audition::parts(name, &(low..=high).collect::<Vec<_>>(), 48000.0); let p = phrase(name, &keys);
        let bad = std::thread::scope(|s| { let jobs: Vec<_> = parts.drain(..).map(|(who, off, player)| { let (p, tune) = (&p, &tune); s.spawn(move || { let mut player = player; play(&mut *player, p, 0.3, 48000.0).iter().zip(p).filter_map(|((a, _), n)| tune(n.midi as f64 + off, a, 48000.0).map(|t| format!("{who} {} {t} at {}", n.midi, n.vel))).collect::<Vec<_>>() }) }).collect(); judged += jobs.len() * keys.len(); jobs.into_iter().flat_map(|j| j.join().unwrap()).collect() });
        out.push(("in tune, each alone", bad));
        if name == "pizzicato_strings" {
            out.push(("in tune at 44.1 and 96 kHz", [44100.0, 96000.0].into_iter().flat_map(|r| { let p = phrase(name, &[low + 3, middle, high - 3].map(|k| (k, 0.7))); audition::parts(name, &[], r).into_iter().flat_map(|(who, off, mut player)| { judged += p.len(); play(&mut *player, &p, 0.3, r).iter().zip(&p).filter_map(|((a, _), n)| tune(n.midi as f64 + off, a, r).map(|t| format!("{who} {} {t}@{:.0}", n.midi, r / 1000.0))).collect::<Vec<_>>() }).collect::<Vec<_>>() }).collect()));
        }
    } else {
        let keys = every(&[0.3, 0.7, 0.9], 1); judged += keys.len(); let (p, mut player) = make(name, Some(&phrase(name, &keys)), 48000.0);
        // What nothing stops would still sound under the next note, so each note gets its own instrument.
        let heard = if audition::rings(name) { p.iter().flat_map(|n| play(&mut *make(name, Some(&vec![n.clone()]), 48000.0).1, &vec![n.clone()], 0.0, 48000.0)).collect() } else { play(&mut *player, &p, if struck { REST } else { 0.3 }, 48000.0) };
        alone = keys.iter().zip(&heard).map(|(k, (a, _))| (k.0, k.1, db(rms(&a[14400..])))).collect();
        // A slur is judged against notes as loud as itself, and its loudest are louder than those above.
        if slurred_ones { let keys = every(&[0.95], 1); alone.extend(keys.iter().zip(play(&mut *player, &phrase(name, &keys), 0.3, 48000.0)).map(|(k, (a, _))| (k.0, k.1, db(rms(&a[14400..]))))); }
        out.push(("in tune", keys.iter().zip(&heard).filter_map(|(k, (a, _))| tune(k.0 as f64, a, 48000.0).map(|t| format!("{} {t} at {}", k.0, k.1))).collect()));
        out.push(("in tune at 44.1 and 96 kHz", [44100.0, 96000.0].into_iter().flat_map(|r| { let k: Vec<_> = [low + 3, middle, high - 3].map(|k| (k, 0.7)).to_vec(); judged += 3; let x = notes(name, &k, r); k.iter().zip(&x).filter_map(|(k, (a, _))| tune(k.0 as f64, a, r).map(|t| format!("{} {t}@{:.0}", k.0, r / 1000.0))).collect::<Vec<_>>() }).collect()));
    }
    out.push(("the pitch of any note", if judged == 0 { vec!["NOT RUN".into()] } else { vec![] }));
    if slurred_ones { out.push(("slurs", slurs(name, low, high, |k, v| alone.iter().filter(|a| a.0 == k).min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs())).unwrap().2)));
        if matches!(name, "trumpet" | "trombone" | "french_horn" | "tuba") { out.push(("loud is brighter than soft", bright(name, low, high))); }
        out.push(("begins anew without a click", repeated(name, low, high)));
        out.push(("a key only touched does not click", touched(name, low, high)));
        out.push(("slurs let go at once", slurs_released(name, low, high))); }
    // The tube of a voice must be as long at every rate, or the vowel is another.
    if ["vocal_ah", "choir_aah", "choir_ooh"].contains(&name) { let f = |r: f32| Singers::new(r, true, 1).formants(if name == "choir_ooh" { 2.0 } else { 0.0 }); let at = f(48000.0);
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
    instrument_models::wind::remember();
    let want: Vec<String> = std::env::args().skip(1).collect(); let names: Vec<&str> = ALL.iter().map(|a| a.0).filter(|n| want.is_empty() || want.iter().any(|w| w == n)).collect();
    let (next, rows) = (AtomicUsize::new(0), Mutex::new(vec![]));
    // Each sound already uses all cores for its slurs; a second and third fill the gaps.
    std::thread::scope(|s| for _ in 0..3 { s.spawn(|| while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) { let r = check(name); rows.lock().unwrap().push((*name, r)); }); });
    let mut rows = rows.into_inner().unwrap(); rows.sort(); let mut failed = 0;
    for (name, r) in &rows { let bad: Vec<String> = r.iter().filter(|(_, b)| !b.is_empty()).map(|(w, b)| format!("{w}: {}", b.join(", "))).collect(); if bad.is_empty() { println!("PASS {name}"); } else { failed += 1; println!("FAIL {name}\n     {}", bad.join("\n     ")); } }
    println!("{} of {} pass", rows.len() - failed, rows.len()); if failed > 0 { std::process::exit(1); }
}
