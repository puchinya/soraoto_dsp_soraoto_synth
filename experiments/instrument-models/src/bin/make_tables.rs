//! Lets the players of all winds practise every note of their range, and writes what they found for the product, with the answers of the bodies:
//! `cargo run --release --bin make_tables` (from the folder of the prototypes). What was practised before is taken from `target/practice`.
use instrument_models::{hands::even, plucked::{self, Plucked}, violin::{self, Violin}, wind::{Kind, Wind}};
use std::{fmt::Write, fs};
const PRODUCT: &str = "../../crates/instruments";
/// The keys of each instrument, in the brass section and the organ too.
fn keys(k: Kind) -> std::ops::RangeInclusive<i32> {
    use Kind::*;
    match k { Clarinet => 50..=89, AltoSax => 49..=80, TenorSax => 44..=75, Oboe => 58..=88, Bassoon => 34..=72, Flute => 60..=93, Piccolo => 74..=103, Recorder => 72..=96, Shakuhachi => 62..=86, PanFlute => 60..=91,
        Trumpet => 52..=82, Trombone => 40..=72, Horn => 41..=77, Tuba => 28..=58, Pipe => 36..=115, StoppedPipe => 24..=79 }
}
/// Without names all winds practise. With names only these do, and the others keep what is in the table. A note whose way to play it still meets every
/// demand keeps it, so that only the others take time and no sound changes without need. With `--fresh` all are looked for again.
fn main() {
    let (wanted, kept): (Vec<String>, String) = (std::env::args().skip(1).filter(|a| a != "--fresh").collect(), fs::read_to_string(format!("{PRODUCT}/winds.txt")).unwrap_or_default());
    if std::env::args().any(|a| a == "--fresh") { instrument_models::wind::FRESH.store(true, std::sync::atomic::Ordering::Relaxed); } else { instrument_models::wind::remember(); }
    let rate = 48_000.0;
    let table = |name: &str, rows: Vec<[f32; 128]>| format!("pub static {name}: [[f32; 128]; {}] = {rows:?};\n", rows.len());
    let bowed = [violin::Kind::Violin, violin::Kind::Viola, violin::Kind::Cello, violin::Kind::Bass].map(|k| { let mut v = Violin::of(k, rate, false); let x: Vec<f32> = (0..(0.15 * v.rate()) as usize).map(|i| { let y = v.tap_once(if i == 0 { 1.0 } else { 0.0 }); y[0] + y[1] }).collect(); even(&x, v.rate() as f32, 0.6) });
    use plucked::Kind as P;
    let strings = [P::Harp, P::Harpsichord, P::Koto, P::Shamisen, P::Sitar, P::Clavinet, P::Pizzicato].map(|k| {
        let of = |deep| even(&Plucked::tap(k, deep, rate as f32), rate as f32, 0.6);
        let mut keys = of(false); if k == P::Pizzicato { keys[..55].copy_from_slice(&of(true)[..55]); } keys
    });
    fs::write(format!("{PRODUCT}/src/generated_even.rs"), format!("// Written by `make_tables` in experiments/instrument-models. Do not edit by hand.\n{}{}", table("BOWED", bowed.to_vec()), table("PLUCKED", strings.to_vec()))).unwrap();
    // All notes of all instruments in one queue: otherwise every core waits for the hardest note of each instrument.
    let jobs: Vec<(Kind, f64, i32)> = Kind::ALL.into_iter().filter(|k| wanted.is_empty() || wanted.contains(&format!("{k:?}"))).flat_map(|k| keys(k).flat_map(move |n| [44_100.0, 48_000.0].map(|r| (k, r, n)))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) { s.spawn(|| while let Some(&(k, r, n)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { Wind::new(k, r).practise(&[n]); }); });
    let mut out = String::from("# Written by `cargo run --release --bin make_tables` in experiments/instrument-models. Do not edit by hand.\n# Instrument, rate of the model, key, and as bits: how much shorter the tube is (soft, middle, hard), level, lips, least and most breath, steepness (middle, hard), what a bend of two semitones adds (down and up softly, down and up in the middle).\n");
    for k in Kind::ALL { for (rate, inner) in [44_100.0, 48_000.0].into_iter().zip(k.rates()) {
        if !wanted.is_empty() && !wanted.contains(&format!("{k:?}")) { for l in kept.lines().filter(|l| l.starts_with(&format!("{k:?} {inner} "))) { out += l; out += "\n"; } continue; }
        let mut w = Wind::new(k, rate); w.practise(&keys(k).collect::<Vec<_>>());
        for t in &w.table {
            write!(out, "{k:?} {inner} {}", t.midi).unwrap(); for x in t.ratio { write!(out, " {:x}", x.to_bits()).unwrap(); } for x in [t.level, t.lips, t.low, t.high, t.crest[0], t.crest[1], t.bent[0], t.bent[1], t.bent[2], t.bent[3]] { write!(out, " {:x}", x.to_bits()).unwrap(); } out.push('\n');
            if !t.good { println!("{k:?} at {rate} Hz does not speak well: {}", t.midi); }
        }
        println!("{k:?} at {rate} Hz: {} notes", w.table.len());
        fs::write("target/winds.txt", &out).unwrap();
    } }
    fs::write(format!("{PRODUCT}/winds.txt"), out).unwrap();
}
