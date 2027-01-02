//! Winds that practise their notes, as a player does. This takes seconds for each note, so the product gets the results as a table, and only
//! the tools do it.
use crate::{kinds::{Kind::*, *}, same::Same, tube::tube, wind::{Learnt, Wind}};
use pitch_check::steady as pitch;
use plucked_string_core::math::Rng;
use std::{boxed::Box, format, ops::{Deref, DerefMut}, string::String, vec, vec::Vec};

fn cents(a: f64, b: f64) -> f64 { 1200.0 * (a / b).log2() }
fn rms(x: &[f32]) -> f64 { (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() }
fn new(kind: Kind, rate: f64) -> Box<Wind> { let mut w = crate::zeroed::<Wind>(); w.init(kind, rate); w }
fn shape(kind: Kind, midi: f64) -> ([Mode; MODES], usize) { let (m, at) = tube(kind, midi); (std::array::from_fn(|i| m.get(i).copied().unwrap_or_default()), at) }
/// Attacks of a reed that are tried for each way to blow, beyond those of every wind instrument.
const REEDS: u32 = 24;
/// Soft attacks of a reed. A setting that fails one time in eight got through 24 of them, by chance: there are hundreds of keys.
const SOFT: u64 = 144;
/// Notes of a reed that are held for three seconds. Each is judged four times on its way, which finds more than many notes judged at their end.
const HELD: u64 = 48;
/// Notes of a reed that begin bent: eight breaths for each of five strengths and four bends.
const BENT: u64 = 160;
/// Scoops of a reed: four breaths for each of three strengths, two bends and three times.
const SCOOP: u64 = 72;
/// The lowest and the highest key that a reed is made for.
fn bottom(kind: Kind) -> i32 { match kind { Clarinet => 50, AltoSax => 49, TenorSax => 44, Oboe => 58, _ => 34 } }
fn top(kind: Kind) -> i32 { match kind { Clarinet => 89, AltoSax => 80, TenorSax => 75, Oboe => 88, _ => 72 } }

/// A wind instrument with the notes that its player has practised.
pub struct Player { wind: Box<Wind>, rate: f64, pub table: Vec<Learnt> }
impl Deref for Player { type Target = Wind; fn deref(&self) -> &Wind { &self.wind } }
impl DerefMut for Player { fn deref_mut(&mut self) -> &mut Wind { &mut self.wind } }
impl Player {
    pub fn new(kind: Kind, rate: f64) -> Self { Self { wind: new(kind, rate), rate, table: vec![] } }
    /// Takes what is in the table of the product, and practises the rest.
    pub fn learn(&mut self, notes: &[i32]) {
        for n in notes { if !self.table.iter().any(|t| t.midi == *n) { if let Some(t) = crate::table::learnt(self.wind.kind(), *n as f64, self.rate).filter(|t| t.midi == *n) { self.table.push(t); } } }
        self.practise(notes);
    }
    /// Practises notes, as a player does: finds the strength of the lips and the range of the breath with which a note speaks at every
    /// loudness, and how much shorter the tube must be to be in tune.
    pub fn practise(&mut self, notes: &[i32]) {
        let missing: Vec<i32> = notes.iter().copied().filter(|n| !self.table.iter().any(|t| t.midi == *n)).collect();
        let kind = self.wind.kind(); let rate = if kind.plain() || self.wind.rate > self.rate { self.rate } else { 0.5 * self.rate };
        let known: Vec<Learnt> = { let all = KNOWN.lock().unwrap(); missing.iter().filter_map(|n| all.iter().find(|k| (k.0, k.1, k.2.midi) == (kind, rate.to_bits(), *n)).map(|k| k.2.clone())).collect() };
        let missing: Vec<i32> = missing.into_iter().filter(|n| !known.iter().any(|k| k.midi == *n)).collect();
        let found: Vec<Learnt> = {
            use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};
            // Some notes take far longer than others, so each thread takes the next one when it is done.
            let (next, found) = (AtomicUsize::new(0), Mutex::new(vec![]));
            let work = || while let Some(n) = missing.get(next.fetch_add(1, Ordering::Relaxed)) { let t = kept(kind, rate, *n); found.lock().unwrap().push(t); };
            if missing.len() == 1 { work() } else { std::thread::scope(|s| for _ in 0..missing.len().min(std::thread::available_parallelism().map_or(4, |n| n.get())) { s.spawn(work); }) }
            found.into_inner().unwrap()
        };
        let found = { KNOWN.lock().unwrap().extend(found.iter().map(|t| (kind, rate.to_bits(), t.clone()))); [known, found].concat() };
        // In the order they were asked for, whichever was done first.
        self.table.extend(notes.iter().filter_map(|n| found.iter().find(|t| t.midi == *n).cloned()));
    }
    pub fn note(&mut self, midi: i32, velocity: f64, legato: bool) { self.learn(&[midi]); let t = *self.table.iter().find(|t| t.midi == midi).unwrap(); self.wind.note(&t, velocity, legato); }
    pub fn info(&self) -> String { let t = self.wind.learnt(); format!("{} at {} ratio {:.3?} lips {:.2} breath {}-{}", if t.good { "good" } else { "POOR" }, t.at, t.ratio, t.lips, t.low, t.high) }
}
pub fn parse(s: &str) -> Kind { Kind::ALL.into_iter().find(|k| format!("{k:?}") == s).expect("no such instrument") }
fn practise(kind: Kind, rate: f64, midi: i32) -> Learnt {
    let mut t = learn_to_hit(kind, rate, midi);
    if plan(kind).way == Way::Lips {
        t.crest = [0.65, 0.95].map(|v| { let mut w = new(kind, rate); w.plain = true; w.note(&t, v, false);
        for _ in 0..(0.5 * rate) as usize { w.next(); } w.most = 0.0; for _ in 0..(0.2 * rate) as usize { w.next(); }
        w.most / w.target * w.rate as f32 });
    }
    t
}
/// The next so many seconds.
fn listen(w: &mut Wind, seconds: f64) -> Vec<f32> { (0..(seconds * w.rate / if w.rate > 64_000.0 { 2.0 } else { 1.0 }) as usize).map(|_| w.next()).collect() }
/// Bends a note from so many semitones to others, in a tenth of a second.
fn glide(w: &mut Wind, velocity: f64, from: f64, to: f64) { for i in 1..=75 { w.lead(velocity, ((from + (to - from) * i as f64 / 75.0) / 12.0).exp2_s(), 64); for _ in 0..64 { w.next(); } } }
fn learn_to_hit(kind: Kind, rate: f64, midi: i32) -> Learnt {
    let (modes, at) = shape(kind, midi as f64);
    let f = 440.0 * ((midi as f64 - 69.0) / 12.0).exp2_s();
    let first = Learnt { midi, modes, at, size: 1.0, ratio: [1.0; 3], level: 1.0, lips: 0.84, low: 0.0, high: 1.0, crest: [1.0; 2], good: false };
    let hear_from = |t: &Learnt, v: f64, seed: u32, astray: f64| {
        let mut w = new(kind, rate);
        w.plain = true; w.rng = Rng::new(seed as u64); w.astray = (astray / 12.0).exp2_s() as f32;
        w.note(t, v, false);
        let slow = plan(kind).way == Way::Lips || f < 200.0 || plan(kind).way == Way::Jet && !matches!(kind, Pipe | StoppedPipe);
        let from = (if plan(kind).way == Way::Reed { 0.25 } else if slow { 0.45 } else { 0.22 } * rate) as usize;
        let x: Vec<f32> = (0..(if slow { 0.9 } else { 0.42 } * rate) as usize).map(|_| w.next()).collect();
        let (p, sure) = pitch(&x[from..], rate, f);
        // A note must stay, and must not start with a blast.
        let half = &x[from..].split_at((x.len() - from) / 2);
        let level = rms(&x[from..]);
        let blast = x[..from].iter().fold(0.0f32, |m, x| m.max(x.abs())) as f64 / x[from..].iter().fold(1e-9f32, |m, x| m.max(x.abs())) as f64;
        let moves = (rms(half.1).max(1e-9) / rms(half.0).max(1e-9)).log2_s().abs();
        (p, sure, level, (moves - 0.15).max(0.0) * 200.0 + (blast - 1.8).max(0.0) * 50.0)
    };
    let hear = |t: &Learnt, v: f64, seed: u32| hear_from(t, v, seed, 0.0);
    let lips: &[f32] = if plan(kind).way == Way::Lips { &[0.84, 0.80, 0.88, 0.76, 0.92, 0.72, 0.96] } else if plan(kind).way == Way::Jet { &[0.94, 0.90, 0.98, 0.86, 1.02, 0.82] } else { &[1.0, 0.7, 0.5, 0.35, 0.22, 0.12, 0.85, 0.6, 0.42, 0.28, 0.17] };
    let organ = matches!(kind, Pipe | StoppedPipe);
    let mut best = (f64::MAX, first);
    // What the player can already do comes first. If it still meets every demand it stays as it is, and only the other keys take time.
    let known = crate::table::learnt(kind, midi as f64, rate).filter(|t| t.midi == midi && !FRESH.load(std::sync::atomic::Ordering::Relaxed));
    let ways = [(0.0, 1.0), (0.0, 0.7), (0.25, 1.0), (0.25, 0.7), (0.45, 0.8), (0.5, 1.3), (0.8, 1.6), (0.0, 0.4), (0.3, 0.5), (1.2, 2.0), (0.6, 0.95)].into_iter().flat_map(|(low, high)| lips.iter().map(move |lips| (Learnt { lips: *lips, low, high, ..first }, false)));
    for (mut t, known) in known.map(|t| (Learnt { good: false, ..t }, true)).into_iter().chain(ways) { {
        if !known { for _ in 0..5 {
            let (p, sure, level, _) = hear(&t, 0.6, 0x3e1d);
            t.level = (t.level * 0.12 / level.max(1e-5) as f32).clamp(1e-3, 60.0);
            if sure < 0.6 || cents(p, f).abs() > 300.0 { break; }
            t.ratio = [(t.ratio[1] * (f / p).clamp(0.94, 1.07)).clamp(if plan(kind).way == Way::Lips { 0.88 } else { 0.8 }, if plan(kind).way == Way::Lips { 1.06 } else { 1.25 }); 3];
            if (f / p).log2_s().abs() < 0.001 { break; }
        } }
        // The player bends soft and hard notes back to their pitch.
        if !organ && !known { for (i, v) in [(0, 0.2), (2, 1.0)] { let (p, sure, ..) = hear(&t, v, 0x3e1d); let off = f / p; if sure > 0.95 && cents(p, f).abs() < 60.0 { t.ratio[i] *= off; } } }
        let mut wrong = 0.0;
        for (v, seed) in [(0.2, 1), (0.6, 2), (0.6, 3), (1.0, 4), (0.4, 5), (0.8, 6), (0.7, 7), (0.9, 8), (1.15, 9), (1.15, 10), (1.15, 11)] {
            // A jet is blown harder than it ever will be, so that it keeps away from the jump to the octave.
            if organ && v != 0.6 || v > 1.0 && plan(kind).way != Way::Jet { continue; }
            // It can only get worse from here.
            if wrong >= best.0 { break; }
            let (p, sure, level, unsteady) = hear(&t, v, 0x77 * seed);
            let ideal = 0.12 * ((v - 0.6) * 2.0).exp2_s();
            wrong += unsteady + cents(p, f).abs().min(1000.0) + (cents(p, f).abs() - 6.0).max(0.0) * 40.0 + (0.97 - sure).max(0.0) * 600.0 + ((level.max(1e-5) / ideal).log2_s().abs() - 1.0).max(0.0) * 60.0;
        }
        // A note must end in time, and come back from a bend.
        if plan(kind).way == Way::Reed {
            // Let go right after a slur it has to end as soon as the sound checks ask.
            // Every key is made equally loud in the end, so the note itself, and not its neighbour with the settings of this one, says how loud a held note is.
            let held = { let mut w = new(kind, rate); w.plain = true; w.note(&t, 0.7, false); listen(&mut w, 0.3); rms(&listen(&mut w, 0.2)) };
            for after in [0.03, 0.06] {
                if wrong >= best.0 || midi + 2 > top(kind) { break; }
                let (modes, at) = shape(kind, (midi + 2) as f64); let mut w = new(kind, rate); w.plain = true;
                // From the neighbour as it is really played, if it is known.
                let before = crate::table::learnt(kind, (midi + 2) as f64, rate).filter(|n| n.midi == midi + 2).unwrap_or(Learnt { midi: midi + 2, modes, at, ..t });
                w.note(&before, 0.7, false); listen(&mut w, 0.5); w.note(&t, 0.7, true); listen(&mut w, after); w.off();
                listen(&mut w, 0.08); if rms(&listen(&mut w, 0.06)) > held * 0.094 { wrong += 200.0; }
            }
            for (v, by) in [(0.1, 2.0), (0.1, -2.0), (0.6, 2.0), (0.6, -2.0)] {
                if wrong >= best.0 { break; }
                let mut w = new(kind, rate); w.plain = true; w.note(&t, v, false); listen(&mut w, 0.3); glide(&mut w, v, 0.0, by); listen(&mut w, 0.1);
                // Within the range of the instrument it also has to arrive.
                let there = pitch_check::judge(&listen(&mut w, 0.25), rate, midi as f64 + by);
                if midi + by as i32 <= top(kind) && there.fault.is_some() { wrong += 200.0; }
                glide(&mut w, v, by, 0.0); listen(&mut w, 0.15);
                if pitch_check::judge(&listen(&mut w, 0.3), rate, midi as f64).fault.is_some() { wrong += 200.0; }
            }
        }
        // A reed starts in another register now and then, by the chance of its breath: only many attacks show how often.
        if plan(kind).way == Way::Reed { for i in 0..REEDS {
            if wrong >= best.0 { break; }
            let (p, sure, ..) = hear(&t, [0.3, 0.7, 0.95, 0.5][i as usize % 4], 0x77 * (12 + i));
            if sure < 0.9 || cents(p, f).abs() > 50.0 { wrong += 60.0; }
        } }
        // Lips can hold a note that also lets a neighbour sound: then a slur stays on the wrong one. Good lips come back from a wrong buzz.
        let mut strays = 0;
        if plan(kind).way == Way::Lips { for (i, v) in [0.3, 0.7, 0.95].into_iter().enumerate() { for (j, off) in [-1.0f64, 1.0, -2.0, 2.0, -4.0, 4.0].into_iter().enumerate() {
            if wrong >= best.0 { break; }
            let (p, sure, ..) = hear_from(&t, v, 0x77 * (40 + 6 * i + j) as u32, off);
            if sure < 0.9 || cents(p, f).abs() > 40.0 { wrong += 30.0; strays += 1; }
        } } }
        // A loud note can hold in two ways, one steady and one that wavers. Tongued it finds the steady one, so the player also slurs to it.
        let (ways, louds): (&[i32], &[f64]) = match plan(kind).way { Way::Lips => (&[-9, -5, 5, 8], &[0.95]),
            // A reed falls into another register on the way.
            Way::Reed => (&[1, -1, 10, -10, 12, -12, 2, -2, 4, -4, 7, -7, 11, 9], &[0.95, 0.3, 0.7]), Way::Jet if kind == Recorder => (&[9, 12, -12, 7, -7, 10, -10, 2, -2], &[0.95, 0.3, 0.7]), _ => (&[], &[]) };
        for (off, v) in ways.iter().flat_map(|o| louds.iter().map(move |v| (*o, *v))) {
            if wrong >= best.0 { break; }
            let (modes, at) = shape(kind, (midi + off) as f64);
            let mut w = new(kind, rate); let other = Learnt { midi: midi + off, modes, at, ..t };
            w.note(&other, v, false); for _ in 0..(0.35 * rate) as usize { w.next(); }
            w.note(&t, v, true); for _ in 0..(0.3 * rate) as usize { w.next(); }
            let x: Vec<f32> = (0..(0.25 * rate) as usize).map(|_| w.next()).collect();
            let (p, sure) = pitch(&x, rate, f);
            if sure < 0.97 || cents(p, f).abs() > 9.0 { wrong += 30.0; strays += 1; }
        }
        // Too little breath does not move a reed at all. The softest note must still speak, and not an octave
        // higher now and then, so the player finds a way with enough of it.
        if plan(kind).way == Way::Reed { for (v, seed) in [(0.3, 53)].into_iter().chain((60..60 + SOFT).map(|s| ([0.03, 0.1, 0.2][s as usize % 3], s))) {
            if wrong >= best.0 { break; }
            let mut w = new(kind, rate); w.plain = true; w.rng = Rng::new(0x77 * seed); w.note(&t, v, false);
            let x: Vec<f32> = (0..(0.7 * rate) as usize).map(|_| w.next()).collect(); let x = &x[(0.3 * rate) as usize..];
            // Judged moment by moment, as the sound checks do: it must not reach its pitch late either.
            if rms(x) < 0.12 * ((v - 0.6) * 2.0).exp2_s() / 2.5 || pitch_check::judge(x, rate, midi as f64).fault.is_some() { wrong += 200.0; }
        } }
        // A scoop rises to the note while the note still begins.
        if plan(kind).way == Way::Reed { for i in 0..SCOOP {
            if wrong >= best.0 { break; }
            let (v, by, rise) = ([0.4, 0.7, 0.9][i as usize % 3], [-5.0f64, -2.0][i as usize / 3 % 2], [0.05, 0.1, 0.3][i as usize / 6 % 3]); if midi + (by as i32) < bottom(kind) { continue; }
            let mut w = new(kind, rate); w.plain = true; w.rng = Rng::new(0x77 * (900 + i)); w.note(&t, v, false); let steps = (rise * rate / 64.0) as usize;
            for s in 0..=steps { w.lead(v, (by * (1.0 - s as f64 / steps as f64) / 12.0).exp2_s(), 64); for _ in 0..64 { w.next(); } }
            listen(&mut w, 0.4); if pitch_check::judge(&listen(&mut w, 0.3), rate, midi as f64).fault.is_some() { wrong += 200.0; }
        } }
        // A note may begin bent, from silence or soon after another one that did.
        if plan(kind).way == Way::Reed { for i in 0..BENT {
            if wrong >= best.0 { break; }
            let (v, by) = ([0.1, 0.3, 0.4, 0.5, 0.6][i as usize % 5], [-7.0f64, -5.0, -2.0, 2.0][i as usize / 5 % 4]); let to = midi + by as i32;
            let mut w = new(kind, rate); w.plain = true; w.rng = Rng::new(0x77 * (500 + i));
            for again in 0..=i / 20 % 2 {
                if again > 0 { w.off(); listen(&mut w, 0.2); }
                // The bend waits until the tongue has stopped the note before.
                w.note(&t, v, false); w.next(); while !w.lead(v, (by / 12.0).exp2_s(), 64) { w.next(); } listen(&mut w, 0.5);
                let there = pitch_check::judge(&listen(&mut w, 0.3), rate, midi as f64 + by); w.lead(v, 1.0, 64); listen(&mut w, 0.3);
                if to <= top(kind) && (to >= bottom(kind) || by >= -2.0) && there.fault.is_some() || pitch_check::judge(&listen(&mut w, 0.3), rate, midi as f64).fault.is_some() { wrong += 200.0; }
            }
        } }
        // A note that is held must stay what it is. This takes the longest, so it comes last, for those that can do all the rest.
        if plan(kind).way == Way::Reed {
            for i in 0..HELD {
                let v = [0.1, 0.3, 0.5, 0.7, 0.85, 1.0][i as usize % 6];
                if wrong >= best.0 { break; }
                let mut w = new(kind, rate); w.plain = true; w.rng = Rng::new(0x77 * (200 + i)); w.note(&t, v, false); listen(&mut w, 1.0);
                if (0..4).any(|_| pitch_check::judge(&listen(&mut w, 0.5), rate, midi as f64).fault.is_some()) { wrong += 200.0; }
            }
        }
        if wrong < best.0 { best = (wrong, t); }
        if best.0 < 90.0 && strays == 0 { best.1.good = true; return best.1; }
    } }
    best.1.good = best.0 < 170.0;
    best.1
}

/// Forgets what is in the table of the product, and looks for the best way to play every note again.
pub static FRESH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// What was practised in this run, so that the checks do not practise it again for each player.
static KNOWN: std::sync::Mutex<Vec<(Kind, u64, Learnt)>> = std::sync::Mutex::new(vec![]);

/// Where `remember` keeps what was practised.
static KEPT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// From here on what is practised is kept in `target/practice` for the next run, so that a check does not practise all notes again. The
/// folder is named after all sources that practice depends on: any change of them starts a new one. Only for the tools.
pub fn remember() {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    [include_str!("../winds.txt"), include_str!("wind.rs"), include_str!("bore.rs"), include_str!("practise.rs"), include_str!("kinds.rs"), include_str!("tube.rs"), include_str!("same.rs"), include_str!("half.rs"),
        include_str!("sine.rs"), include_str!("tanh.rs"), include_str!("wind/four.rs"),
        include_str!("../../plucked-string-core/src/math.rs"), include_str!("../../plucked-string-core/src/simd.rs"),
        include_str!("../../../tools/pitch-check/src/lib.rs"), include_str!("../../../Cargo.lock").split("name = \"libm\"").nth(1).and_then(|s| s.split("[[").next()).unwrap_or("")].hash(&mut h);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/practice/{:016x}", h.finish()));
    if std::fs::create_dir_all(&dir).is_ok() { let _ = KEPT.set(dir); }
}

/// [`practise`], or what an earlier run found.
fn kept(kind: Kind, rate: f64, midi: i32) -> Learnt {
    let Some(dir) = KEPT.get() else { return practise(kind, rate, midi) };
    let file = dir.join(format!("{kind:?}-{rate}-{midi}"));
    // All numbers as their bits, and a last word that shows that the file is whole.
    if let Ok(text) = std::fs::read_to_string(&file) {
        let n: Vec<u64> = text.split_whitespace().filter_map(|w| u64::from_str_radix(w, 16).ok()).collect();
        if let [a, b, c, level, lips, low, high, middle, hard, good, WHOLE] = n[..] {
            let (modes, at) = shape(kind, midi as f64); let f = |x: u64| f32::from_bits(x as u32);
            return Learnt { midi, modes, at, size: 1.0, ratio: [a, b, c].map(f64::from_bits), level: f(level), lips: f(lips), low: f(low), high: f(high), crest: [f(middle), f(hard)], good: good == 1 };
        }
    }
    let t = practise(kind, rate, midi);
    let n = [t.ratio[0].to_bits(), t.ratio[1].to_bits(), t.ratio[2].to_bits(), t.level.to_bits() as u64, t.lips.to_bits() as u64, t.low.to_bits() as u64, t.high.to_bits() as u64, t.crest[0].to_bits() as u64, t.crest[1].to_bits() as u64, t.good as u64, WHOLE];
    // Another program may read or write the same note now, so the file appears only when it is whole.
    let new = dir.join(format!("{kind:?}-{rate}-{midi}.{}.{:?}", std::process::id(), std::thread::current().id()));
    if std::fs::write(&new, n.map(|n| format!("{n:x}")).join(" ")).is_ok() { let _ = std::fs::rename(&new, &file); }
    t
}
const WHOLE: u64 = 0xe4d;
