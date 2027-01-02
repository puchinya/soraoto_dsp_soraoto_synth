//! Plays the same phrase with the sound of the plugin today and with the new model, both at the same loudness, and writes them with a page to
//! listen to them side by side: `cargo run --release --example audition -- [name ...]` -> `../../samples_out/physical/index.html`.
use instrument_models::{bars, bars::Bar, free::Reeds, plucked, plucked::Plucked, violin, violin::{Stroke, Violin}, voice::Singers, wind, wind::Wind};
use soraoto_plugin_sdk::{testing::Rig, Event, Plugin};
use soraoto_synth::SoraotoSynth;
use std::{fs, io::Write, sync::{Mutex, atomic::{AtomicUsize, Ordering}}, time::Instant};
const RATE: usize = 48000;
const DIR: &str = "../../samples_out/physical";

#[derive(Copy, Clone)]
pub struct Note { pub at: f64, pub long: f64, pub midi: i32, pub vel: f64, pub stroke: Stroke }
pub type Phrase = Vec<Note>;

/// A soft long note, single notes, a slurred run, short ones, and a loud long note.
fn sung(root: i32) -> Phrase {
    let mut p = vec![]; let mut t = 0.1;
    let mut add = |step: i32, long: f64, gap: f64, vel: f64, stroke| { p.push(Note { at: t, long, midi: root + step, vel, stroke }); t += long + gap; };
    use Stroke::*;
    add(0, 1.3, 0.12, 0.35, Detache);
    for s in [2, 4, 5, 7] { add(s, 0.34, 0.05, 0.6, Detache); }
    add(9, 0.45, 0.0, 0.65, Detache); for s in [7, 5, 4, 2, 4] { add(s, 0.24, 0.0, 0.65, Legato); } add(7, 0.7, 0.15, 0.7, Legato);
    for s in [7, 7, 9] { add(s, 0.12, 0.12, 0.75, Staccato); }
    add(12, 2.0, 0.0, 0.95, Detache);
    p
}
/// An arpeggio that rings, the same note from soft to hard, and a chord.
fn struck(root: i32, chord: &[i32]) -> Phrase {
    let mut p = vec![]; let mut t = 0.1; let s = Stroke::Detache;
    for (i, k) in [0, 4, 7, 12, 16, 19, 24, 19, 16, 12].into_iter().enumerate() { p.push(Note { at: t, long: 2.2 - 0.1 * i as f64, midi: root + k, vel: 0.55, stroke: s }); t += 0.2; }
    t += 0.7; for v in [0.2, 0.45, 0.7, 1.0] { p.push(Note { at: t, long: 0.4, midi: root + 7, vel: v, stroke: s }); t += 0.45; }
    t += 0.2; for (i, k) in chord.iter().enumerate() { p.push(Note { at: t + 0.012 * i as f64, long: 2.2, midi: root + k, vel: 0.75, stroke: s }); }
    p
}
/// Chords that are held, then a short run on top.
fn held(root: i32, stroke: Stroke) -> Phrase {
    let mut p = vec![]; let mut t = 0.1;
    for (c, v) in [([0, 7, 12, 16], 0.45), ([5, 9, 12, 17], 0.6), ([7, 11, 14, 17], 0.75), ([0, 7, 12, 16], 0.95)] { for k in c { p.push(Note { at: t, long: 1.45, midi: root + k, vel: v, stroke }); } t += 1.55; }
    p
}

pub trait Player: Send { fn on(&mut self, id: u64, n: &Note); fn off(&mut self, id: u64); fn next(&mut self) -> [f32; 2];
    /// The wind, if it is a single one whose kind can be calculated four at a time.
    fn wind(&mut self) -> Option<&mut Wind> { None } }
struct Bowed(Vec<(u64, Box<Violin>)>, bool);
impl Player for Bowed {
    // A line is one bow arm: a slur goes on with the bow that is on the string.
    fn on(&mut self, id: u64, n: &Note) { let i = if self.1 { (id % self.0.len() as u64) as usize } else { 0 }; self.0[i].0 = id; self.0[i].1.play(1, n.midi as f64, n.vel, n.stroke); }
    fn off(&mut self, id: u64) { for v in &mut self.0 { if v.0 == id { v.1.off(1); } } }
    fn next(&mut self) -> [f32; 2] { let mut o = [0.0; 2]; for v in &mut self.0 { let x = v.1.next(); o[0] += x[0]; o[1] += x[1]; } o }
}
/// One player for each note that sounds at once; `ranks` are pipes or players on the same key.
struct Blown { all: Vec<(u64, f32, Wind)>, ranks: Vec<(wind::Kind, i32, f32, f32)>, next: usize }
impl Player for Blown {
    fn on(&mut self, id: u64, n: &Note) { let players = self.all.len() / self.ranks.len(); if n.stroke == Stroke::Legato { self.next = (self.next + players - 1) % players; } for r in 0..self.ranks.len() { let i = self.next * self.ranks.len() + r; let step = self.ranks[r].1; self.all[i].0 = id; self.all[i].2.note(n.midi + step, n.vel, n.stroke == Stroke::Legato); } self.next = (self.next + 1) % (self.all.len() / self.ranks.len()); }
    fn wind(&mut self) -> Option<&mut Wind> { if self.all.len() == 1 && self.all[0].2.kind().in_fours() { Some(&mut self.all[0].2) } else { None } }
    fn off(&mut self, id: u64) { for w in &mut self.all { if w.0 == id { w.2.off(); } } }
    fn next(&mut self) -> [f32; 2] { let n = self.ranks.len(); let mut o = [0.0; 2]; for (i, w) in self.all.iter_mut().enumerate() { let (_, _, g, pan) = self.ranks[i % n]; let x = w.2.next() * g; o[0] += x * (1.0 - pan); o[1] += x * (1.0 + pan); } o }
}
struct Free(Vec<(u64, Reeds)>, [(f32, f32); 4], usize);
impl Player for Free {
    fn on(&mut self, id: u64, n: &Note) { let i = self.2; self.2 = (i + 1) % self.0.len(); self.0[i].0 = id; self.0[i].1.note(n.midi as f32, n.vel as f32, self.1); }
    fn off(&mut self, id: u64) { for v in &mut self.0 { if v.0 == id { v.1.off(); } } }
    fn next(&mut self) -> [f32; 2] { let x = self.0.iter_mut().map(|v| v.1.next()).sum(); [x; 2] }
}
struct Bars(Vec<(u64, Bar)>, usize);
impl Player for Bars {
    fn on(&mut self, id: u64, n: &Note) { let i = self.1; self.1 = (i + 1) % self.0.len(); self.0[i].0 = id; self.0[i].1.note(n.midi as f32, n.vel as f32); }
    fn off(&mut self, id: u64) { for v in &mut self.0 { if v.0 == id { v.1.off(); } } }
    fn next(&mut self) -> [f32; 2] { let x = self.0.iter_mut().map(|v| v.1.next()).sum(); [x; 2] }
}
impl Player for Box<Plucked> { fn on(&mut self, id: u64, n: &Note) { self.note(id, n.midi as f32, n.vel as f32); } fn off(&mut self, id: u64) { Plucked::off(self, id); } fn next(&mut self) -> [f32; 2] { Plucked::next(self) } }
struct Sung(Vec<(u64, Singers)>, f32, usize);
impl Player for Sung {
    fn on(&mut self, id: u64, n: &Note) { let i = self.2; self.2 = (i + 1) % self.0.len(); self.0[i].0 = id; self.0[i].1.note(n.midi as f32, n.vel as f32, self.1, n.stroke == Stroke::Legato); }
    fn off(&mut self, id: u64) { for v in &mut self.0 { if v.0 == id { v.1.off(); } } }
    fn next(&mut self) -> [f32; 2] { let mut o = [0.0; 2]; for v in &mut self.0 { let x = v.1.next(); o[0] += x[0]; o[1] += x[1]; } o }
}

pub type Made = (Phrase, Box<dyn Player>);
pub const ALL: [(&str, &str); 45] = [("violin", "擦弦"), ("viola", "擦弦"), ("cello", "擦弦"), ("contrabass", "擦弦"), ("strings_wide", "擦弦"), ("tremolo_strings", "擦弦"), ("clarinet", "リード"), ("oboe", "リード"), ("bassoon", "リード"), ("alto_sax", "リード"), ("tenor_sax", "リード"), ("sax_warm", "リード"), ("concert_flute", "フルート属"), ("flute_air", "フルート属"), ("piccolo", "フルート属"), ("recorder", "フルート属"), ("shakuhachi", "フルート属"), ("pan_flute", "フルート属"), ("trumpet", "金管"), ("trombone", "金管"), ("french_horn", "金管"), ("tuba", "金管"), ("brass_pop", "金管"), ("accordion", "フリーリード"), ("harmonica", "フリーリード"), ("church_organ", "オルガン"), ("harp_glass", "撥弦"), ("harpsichord", "撥弦"), ("koto", "撥弦"), ("shamisen", "撥弦"), ("sitar", "撥弦"), ("clavinet", "撥弦"), ("pizzicato_strings", "撥弦"), ("ep_keys", "クロマチックパーカッション・エレピ"), ("ep_bell", "クロマチックパーカッション・エレピ"), ("celesta", "クロマチックパーカッション・エレピ"), ("kalimba", "クロマチックパーカッション・エレピ"), ("music_box", "クロマチックパーカッション・エレピ"), ("marimba", "クロマチックパーカッション・エレピ"), ("xylophone", "クロマチックパーカッション・エレピ"), ("vibraphone", "クロマチックパーカッション・エレピ"), ("glockenspiel", "クロマチックパーカッション・エレピ"), ("vocal_ah", "声"), ("choir_aah", "声"), ("choir_ooh", "声")];
/// The player of a preset with the phrase it is heard in, or with another one.
pub fn make(name: &str, ask: Option<&Phrase>, r: f64) -> Made {
    let (sung, struck, held) = (|k| ask.cloned().unwrap_or_else(|| sung(k)), |k, c: &[i32]| ask.cloned().unwrap_or_else(|| struck(k, c)), |k, s| ask.cloned().unwrap_or_else(|| held(k, s)));
    let full: &[i32] = &[-12, 0, 4, 7, 12];
    let solo = |k, root, cents| -> Made { let mut v = Violin::of(k, r, false); v.vibrato = if plain() { 0.0 } else { cents }; (sung(root), Box::new(Bowed(vec![(0, v)], false))) };
    let many = |stroke, n: usize| -> Made { (held(55, stroke), Box::new(Bowed((0..n).map(|i| { let mut v = Violin::new(r, true); v.seat(i as u32, 1.0); v.vibrato = 14.0; (0, v) }).collect(), true))) };
    // As the presets set them.
    let airy = match name { "sax_warm" => 7.0, "flute_air" => 8.0, _ => 1.0 };
    let wind = |phrase: Phrase, ranks: &[(wind::Kind, i32, f32, f32)], n: usize, sway: f32| -> Made {
        // Every pipe of a kind learns its notes once.
        let learnt: Vec<Wind> = ranks.iter().map(|(k, step, ..)| { let mut w = Wind::new(*k, r); let mut notes: Vec<i32> = phrase.iter().map(|n| n.midi + step).collect(); notes.sort(); notes.dedup(); w.learn(&notes); for t in &w.table { if !t.good { println!("  {name}: {k:?} does not speak well: {}", t.midi); } } w }).collect();
        let all = (0..n * ranks.len()).map(|i| { let mut w = Wind::new(ranks[i % ranks.len()].0, r); w.table = learnt[i % ranks.len()].table.clone(); w.vibrato = if plain() { 0.0 } else { sway }; w.airy = airy; (0, 0.0, w) }).collect();
        (phrase, Box::new(Blown { all, ranks: ranks.to_vec(), next: 0 }))
    };
    let one = |k, root, sway| wind(sung(root), &[(k, 0, 1.0, 0.0)], 1, sway);
    let bar = |k, root, fan: f32| -> Made { (struck(root, full), Box::new(Bars((0..16).map(|_| { let mut b = Bar::new(k, r as f32); b.fan_hz = fan; b.hard = if name == "ep_bell" { 12.0 } else { 1.0 }; (0, b) }).collect(), 0))) };
    let pluck = |k, root, ranks: &[f32]| -> Made { let mut p = Plucked::new(k, r as f32); p.ranks[..ranks.len()].copy_from_slice(ranks); p.rank_count = ranks.len(); (struck(root, full), Box::new(p)) };
    let reeds = |phrase, mouth, tremble: f32, set| -> Made { (phrase, Box::new(Free((0..8).map(|_| { let mut v = Reeds::new(r as f32, mouth); v.tremble = if plain() { 0.0 } else { tremble }; (0, v) }).collect(), set, 0))) };
    use wind::Kind as W;
    match name {
        "violin" => solo(violin::Kind::Violin, 67, 18.0), "viola" => solo(violin::Kind::Viola, 60, 17.0), "cello" => solo(violin::Kind::Cello, 48, 16.0), "contrabass" => solo(violin::Kind::Bass, 33, 8.0),
        "strings_wide" => many(Stroke::Detache, 8), "tremolo_strings" => many(Stroke::Tremolo, 8),
        "clarinet" => one(W::Clarinet, 58, 0.0), "oboe" => one(W::Oboe, 67, 0.5), "bassoon" => one(W::Bassoon, 43, 0.2), "alto_sax" => one(W::AltoSax, 58, 0.5), "tenor_sax" => one(W::TenorSax, 50, 0.5), "sax_warm" => one(W::TenorSax, 50, 0.75),
        "concert_flute" => one(W::Flute, 67, 0.6), "flute_air" => one(W::Flute, 67, 0.48), "piccolo" => one(W::Piccolo, 79, 0.4), "recorder" => one(W::Recorder, 74, 0.2), "shakuhachi" => one(W::Shakuhachi, 62, 0.8), "pan_flute" => one(W::PanFlute, 67, 0.5),
        "trumpet" => one(W::Trumpet, 60, 0.3), "trombone" => one(W::Trombone, 48, 0.2), "french_horn" => one(W::Horn, 53, 0.0), "tuba" => one(W::Tuba, 34, 0.0),
        "brass_pop" => wind(held(58, Stroke::Detache), &[(W::Trumpet, 0, 0.8, -0.4), (W::Trombone, -12, 0.8, 0.4)], 5, 0.1),
        "accordion" => reeds(held(60, Stroke::Detache), false, 0.0, [(0.0, 1.0), (0.12, 0.8), (-0.10, 0.7), (-12.0, 0.6)]),
        "harmonica" => reeds(sung(67), true, 0.25, [(0.0, 1.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)]),
        "church_organ" => wind(held(55, Stroke::Detache), &[(W::Pipe, 0, 1.0, -0.2), (W::Pipe, 12, 0.6, 0.3), (W::Pipe, 24, 0.3, -0.3), (W::StoppedPipe, -12, 0.9, 0.1)], 6, 0.0),
        "harp_glass" => pluck(plucked::Kind::Harp, 55, &[0.0]), "harpsichord" => pluck(plucked::Kind::Harpsichord, 55, &[0.0, 0.02]), "koto" => pluck(plucked::Kind::Koto, 55, &[0.0]), "shamisen" => pluck(plucked::Kind::Shamisen, 52, &[0.0]), "sitar" => pluck(plucked::Kind::Sitar, 49, &[0.0]), "clavinet" => pluck(plucked::Kind::Clavinet, 48, &[0.0]), "pizzicato_strings" => pluck(plucked::Kind::Pizzicato, 60, &[0.0, 0.05, -0.04]),
        "ep_keys" | "ep_bell" => bar(bars::Kind::ElectricPiano, 52, 0.0), "celesta" => bar(bars::Kind::Celesta, 72, 0.0), "kalimba" => bar(bars::Kind::Kalimba, 60, 0.0), "music_box" => bar(bars::Kind::MusicBox, 72, 0.0), "marimba" => bar(bars::Kind::Marimba, 55, 0.0), "xylophone" => bar(bars::Kind::Xylophone, 72, 0.0), "vibraphone" => bar(bars::Kind::Vibraphone, 60, 5.2), "glockenspiel" => bar(bars::Kind::Glockenspiel, 79, 0.0),
        "vocal_ah" => (sung(60), Box::new(Sung(vec![(0, { let mut s = Singers::new(r as f32, true, 1); if plain() { s.vibrato = 0.0; } s })], 0.0, 0))),
        "choir_aah" | "choir_ooh" => (held(55, Stroke::Detache), Box::new(Sung((0..8).map(|_| { let mut s = Singers::new(r as f32, true, 4); s.vibrato = 0.4; (0, s) }).collect(), if name == "choir_ooh" { 2.0 } else { 0.0 }, 0))),
        _ => panic!("{name}"),
    }
}
/// The players, pipes, reeds or singers that sound together in a preset, each alone: name, how many semitones it stands off the key, player.
/// Only so can their pitch be judged.
pub fn parts(name: &str, keys: &[i32], r: f64) -> Vec<(String, f64, Box<dyn Player>)> {
    use wind::Kind as W;
    let blown = |k: W, step: i32| -> (String, f64, Box<dyn Player>) { let mut w = Wind::new(k, r); w.learn(&keys.iter().map(|k| k + step).collect::<Vec<_>>()); (format!("{k:?}{step:+}"), step as f64, Box::new(Blown { all: vec![(0, 0.0, w)], ranks: vec![(k, step, 1.0, 0.0)], next: 0 })) };
    match name {
        "strings_wide" | "tremolo_strings" => (0..4).map(|who| { let mut v = Violin::new(r, true); v.seat(0, 1.0); v.only = Some(who); v.vibrato = 0.0; (format!("player {who}"), 0.0, Box::new(Bowed(vec![(0, v)], false)) as Box<dyn Player>) }).collect(),
        "brass_pop" => vec![blown(W::Trumpet, 0), blown(W::Trombone, -12)],
        "church_organ" => vec![blown(W::Pipe, 0), blown(W::Pipe, 12), blown(W::Pipe, 24), blown(W::StoppedPipe, -12)],
        "accordion" => [0.0, 0.12, -0.10, -12.0].into_iter().enumerate().map(|(i, step)| (format!("reed {i}"), step as f64, Box::new(Free(vec![(0, Reeds::new(r as f32, false))], [(step, 1.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)], 0)) as Box<dyn Player>)).collect(),
        "pizzicato_strings" => Plucked::new(plucked::Kind::Pizzicato, r as f32).ranks.into_iter().enumerate().map(|(who, off)| { let mut p = Plucked::new(plucked::Kind::Pizzicato, r as f32); p.ranks[0] = off; p.rank_count = 1; (format!("player {who}"), off as f64, Box::new(p) as Box<dyn Player>) }).collect(),
        "choir_aah" | "choir_ooh" => (0..4).map(|who| { let mut s = Singers::new(r as f32, true, 4); s.vibrato = 0.0; s.only = Some(who); (format!("singer {who}"), s.off_by(who) as f64 / 100.0, Box::new(Sung(vec![(0, s)], if name == "choir_ooh" { 2.0 } else { 0.0 }, 0)) as Box<dyn Player>) }).collect(),
        _ => vec![],
    }
}
/// Sounds that die away: their pitch is that of the lowest partial.
pub fn dies_away(name: &str) -> bool { ALL.iter().any(|a| a.0 == name && matches!(a.1, "撥弦" | "クロマチックパーカッション・エレピ")) }
/// Sounds that go on after the release, so that later notes never sound alone.
pub fn rings(name: &str) -> bool { matches!(name, "harp_glass" | "koto" | "shamisen" | "sitar" | "kalimba" | "music_box" | "marimba" | "xylophone" | "vibraphone" | "glockenspiel") }
/// Starts and ends of the notes in the order of time.
fn events(p: &Phrase) -> (Vec<(usize, bool, usize)>, usize) { let mut e: Vec<_> = p.iter().enumerate().flat_map(|(i, n)| [((n.at * RATE as f64) as usize, true, i), (((n.at + n.long) * RATE as f64) as usize, false, i)]).collect(); // A slur begins before the note it leaves ends, every other note after that.
    e.sort_by_key(|e| (e.0, if !e.1 { 1 } else if p[e.2].stroke == Stroke::Legato { 0 } else { 2 })); let end = e.last().unwrap().0 + 3 * RATE / 2; (e, end) }
fn new(p: &Phrase, player: &mut dyn Player) -> [Vec<f32>; 2] {
    let (e, end) = events(p); let mut o = [vec![], vec![]]; let mut k = 0;
    for t in 0..end { while k < e.len() && e[k].0 <= t { let i = e[k].2; if e[k].1 { player.on(i as u64, &p[i]); } else { player.off(i as u64); } k += 1; } let x = player.next(); o[0].push(x[0]); o[1].push(x[1]); }
    o
}
fn old(p: &Phrase, preset: u32) -> [Vec<f32>; 2] {
    let mut rig: Rig<SoraotoSynth> = Rig::new(RATE as f32).preset(preset); let (e, end) = events(p); let mut o = [vec![], vec![]]; let mut t = 0;
    for (at, on, i) in e.into_iter().chain([(end, false, 9999)]) {
        if at > t { let nothing = [vec![0.0; at - t], vec![0.0; at - t]]; for (a, b) in o.iter_mut().zip(rig.run(&[(1, &nothing)], 2)) { a.extend(b); } t = at; }
        if i == 9999 { break; }
        if on { rig.plugin.event(Event::NoteOn { id: i as u64 + 1, pitch: p[i].midi as f32, velocity: p[i].vel as f32, channel: 0xffff, articulation: 0, length: 0 }); } else { rig.plugin.event(Event::NoteOff { id: i as u64 + 1, velocity: 0.0 }); }
    }
    o
}
fn filter(x: &[f32], [b0, b1, b2, a1, a2]: [f64; 5]) -> Vec<f32> { let (mut s1, mut s2) = (0.0, 0.0); x.iter().map(|x| { let x = *x as f64; let y = b0 * x + s1; (s1, s2) = (b1 * x - a1 * y + s2, b2 * x - a2 * y); y as f32 }).collect() }
/// Gated loudness after ITU-R BS.1770.
fn loudness(s: &[Vec<f32>; 2]) -> f64 {
    let p: Vec<Vec<f64>> = s.iter().map(|c| filter(&filter(c, [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585]), [1.0, -2.0, 1.0, -1.99004745483398, 0.99007225036621]).chunks(4800).map(|b| b.iter().map(|x| (*x as f64).powi(2)).sum()).collect()).collect();
    let b: Vec<f64> = (0..p[0].len().saturating_sub(4)).map(|i| p.iter().map(|c| c[i..i + 4].iter().sum::<f64>()).sum::<f64>() / 19200.0).collect();
    let mean = |over: f64| { let v: Vec<f64> = b.iter().copied().filter(|x| *x > over).collect(); v.iter().sum::<f64>() / v.len().max(1) as f64 };
    10.0 * mean(mean(1e-7 / 1.0) * 0.1).max(1e-12).log10() - 0.691
}
/// The same small hall for both.
fn hall(s: &mut [Vec<f32>; 2]) {
    let n = s[0].len(); let src: Vec<f32> = (0..n).map(|i| 0.5 * (s[0][i] + s[1][i])).collect();
    let len = [1423, 1777, 2137, 2399, 2741, 3083, 3491, 3907]; let mut lines: Vec<Vec<f32>> = len.iter().map(|l| vec![0.0; *l]).collect(); let mut low = [0.0f32; 8];
    for i in 0..n { let mut x = [0.0f32; 8]; for k in 0..8 { let v = lines[k][i % len[k]]; low[k] += (v - low[k]) * 0.42; x[k] = low[k] * (-6.91 * len[k] as f32 / (1.7 * RATE as f32)).exp(); } let sum: f32 = x.iter().sum::<f32>() * 0.25;
        for k in 0..8 { lines[k][i % len[k]] = src[i] + x[k] - sum; } s[0][i] += 0.10 * (x[0] - x[2] + x[4] - x[6]); s[1][i] += 0.10 * (x[1] - x[3] + x[5] - x[7]); }
}
fn write(name: &str, s: &[Vec<f32>; 2]) {
    let mut d = vec![]; for (l, r) in s[0].iter().zip(&s[1]) { for x in [l, r] { d.extend(((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); } }
    let mut f = fs::File::create(format!("{DIR}/{name}.wav")).unwrap(); let n = d.len() as u32;
    for b in [&b"RIFF"[..], &(36 + n).to_le_bytes(), b"WAVEfmt \x10\0\0\0\x01\0\x02\0", &(RATE as u32).to_le_bytes(), &(RATE as u32 * 4).to_le_bytes(), b"\x04\0\x10\0data", &n.to_le_bytes(), &d] { f.write_all(b).unwrap(); }
}
/// Without vibrato and files, to check the notes.
fn plain() -> bool { std::env::var("PLAIN").is_ok() }
fn r_() -> f64 { RATE as f64 }
fn main() { instrument_models::wind::remember();
    let want: Vec<String> = std::env::args().skip(1).collect(); fs::create_dir_all(DIR).unwrap();
    let presets: serde_json::Value = serde_json::from_str(include_str!("../../../metadata/presets.json")).unwrap();
    let jobs: Vec<_> = ALL.iter().filter(|a| want.is_empty() || want.iter().any(|w| w == a.0)).collect(); let next = AtomicUsize::new(0); let lines = Mutex::new(vec![]);
    std::thread::scope(|s| for _ in 0..5 { s.spawn(|| while let Some((name, _)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
        let (phrase, mut player) = make(name, None, r_()); let from = Instant::now(); let mut a = new(&phrase, &mut *player); let took = from.elapsed().as_secs_f64();
        let seconds = a[0].len() as f64 / RATE as f64; let bad = a.iter().flatten().filter(|x| !x.is_finite()).count();
        // The same phrase again on a second player: the same bits?
        let same = { let (p, mut player) = make(name, None, r_()); let b = new(&p, &mut *player); (0..2).all(|c| a[c].iter().zip(&b[c]).all(|(x, y)| x.to_bits() == y.to_bits())) };
        // Every note of a line, as it is heard in the phrase.
        let mut heard = String::new();
        if phrase.windows(2).all(|w| w[1].at >= w[0].at + w[0].long - 1e-6) { for n in &phrase { if n.long < 0.2 { continue; } let at = |t: f64| ((n.at + t) * r_()) as usize; let x = &a[0][at(0.0)..at(n.long)]; let peak = x.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            let y = &a[0][at((n.long * 0.3).min(0.4))..at(n.long)]; let f = 440.0 * ((n.midi as f64 - 69.0) / 12.0).exp2(); let (p, sure) = instrument_models::measure::pitch(y, r_(), f); let c = instrument_models::measure::cents(p, f);
            let ok = c.abs() < pitch_check::CENTS && sure > pitch_check::PERIODIC; heard += &format!(" {}{}{:+.0}c/{:.2}/{:.2}", if ok { "" } else { "!!" }, n.midi, c, instrument_models::measure::rms(y), peak); } }
        if plain() { lines.lock().unwrap().push(format!("{name} {}{heard}", if same { "" } else { "DIFFERENT BITS" })); continue; }
        // `NEW=1`: the files with the sound of today stay as they are.
        let only = std::env::var("NEW").is_ok();
        let mut o = if only { [vec![0.0; RATE], vec![0.0; RATE]] } else { old(&phrase, presets[*name]["id"].as_u64().unwrap() as u32) };
        let mut report = String::new();
        for (which, s) in [("new", &mut a), ("old", &mut o)] { if only && which == "old" { continue; } hall(s); let raw = loudness(s); let mut g = 10f64.powf((-23.0 - raw) / 20.0) as f32; let peak = s.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs())); let limited = g * peak > 0.97; if limited { g = 0.97 / peak; }
            s.iter_mut().flatten().for_each(|x| *x *= g); write(&format!("{name}_{which}"), s);
            let score: Vec<_> = phrase.iter().map(|n| (n.at, n.long, n.midi)).collect(); fs::write(format!("{DIR}/{name}_{which}.json"), serde_json::json!({ "wav": format!("{name}_{which}.wav"), "struck": dies_away(name), "rings": rings(name), "section": *name == "pizzicato_strings", "notes": score }).to_string()).unwrap(); report += &format!(" {which}: raw {raw:6.1} LUFS crest {:4.1} dB{} |", 20.0 * (peak as f64).log10() - raw, if limited { " peak-limited" } else { "" }); }
        lines.lock().unwrap().push(format!("{name:18} native load {:5.2}% {} not finite {bad} |{report}{}{heard}", 100.0 * took / seconds, if same { "same bits" } else { "DIFFERENT BITS" }, if heard.is_empty() { "" } else { "\n      " }));
    }); });
    let mut lines = lines.into_inner().unwrap(); lines.sort(); println!("{}", lines.join("\n"));
    if plain() { return; }
    let mut html = String::from("<!DOCTYPE html><html lang=ja><meta charset=utf-8><meta name=viewport content='width=device-width'><title>物理モデル試聴</title><style>:root{color-scheme:light dark}body{font:15px system-ui;max-width:900px;margin:32px auto;padding:0 16px}table{width:100%;border-collapse:collapse}td,th{padding:6px;text-align:left;border-bottom:1px solid #8884}audio{width:100%;min-width:180px;height:34px}</style><h1>物理モデル試聴</h1><p>左が現行、右が新モデル。同じフレーズ・同じ音量・同じ残響です。</p>");
    let mut group = ""; for (n, g) in ALL { if g != group { if group != "" { html += "</table>"; } html += &format!("<h2>{g}</h2><table><tr><th>プリセット<th>現行<th>新モデル</tr>"); group = g; } html += &format!("<tr><td>{n}<td><audio controls preload=none src='{n}_old.wav'></audio><td><audio controls preload=none src='{n}_new.wav'></audio></tr>"); }
    fs::write(format!("{DIR}/index.html"), html + "</table>").unwrap();
}
