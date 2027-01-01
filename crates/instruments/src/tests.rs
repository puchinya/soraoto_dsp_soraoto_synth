use crate::{Family, Family::*, Player};
use std::{alloc::{alloc_zeroed, Layout}, boxed::Box, thread, vec, vec::Vec};

const RATE: f32 = 48_000.0;
/// The settings as they come, with the instrument in the first one.
fn settings(f: Family, model: usize) -> Vec<f32> {
    let m = model as f32;
    match f { PipeOrgan => vec![1.0, 0.6, 0.3, 0.9], PluckedString => vec![m], ChromaticPercussion => vec![m, 5.2], Singer => vec![m, 0.0, 1.0], _ => vec![m, 1.0] }
}
fn player(f: Family, model: usize, rate: f32) -> Box<Player> {
    // SAFETY: the player lives in zeroed memory.
    let mut p = unsafe { Box::from_raw(alloc_zeroed(Layout::new::<Player>()).cast::<Player>()) };
    p.select(f, &settings(f, model), rate);
    p
}
fn run(p: &mut Player, frames: usize, block: usize) -> Vec<f32> {
    let (mut l, mut r) = (vec![1.0; frames], vec![1.0; frames]);
    for (l, r) in l.chunks_mut(block).zip(r.chunks_mut(block)) { p.process(l, r); }
    l.extend(r);
    l
}
fn peak(x: &[f32]) -> f32 { x.iter().fold(0.0, |m, x| if x.is_finite() { x.abs().max(m) } else { f32::INFINITY }) }
fn all() -> Vec<(Family, usize)> { Family::ALL.into_iter().flat_map(|f| (0..f.models()).map(move |m| (f, m))).collect() }
/// The cases at the same time.
fn each<T: Sync>(cases: &[T], test: impl Fn(&T) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    thread::scope(|s| for _ in 0..thread::available_parallelism().map_or(4, |n| n.get()) { s.spawn(|| while let Some(c) = cases.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { test(c) }); });
}
/// In the middle of what the instrument is made for.
fn key(f: Family, model: usize) -> f32 {
    match f { SoloStrings => [67.0, 60.0, 48.0, 36.0][model], Woodwind => [62.0, 70.0, 48.0, 62.0, 55.0, 72.0, 84.0, 79.0, 69.0, 72.0][model], OrchestralBrass => [65.0, 53.0, 58.0, 41.0, 62.0][model], ChromaticPercussion => 79.0, _ => 60.0 }
}

#[test]
fn every_instrument_sounds_and_ends_in_silence() {
    each(&all(), |&(f, m)| {
        let mut p = player(f, m, RATE);
        assert!(p.silent());
        p.note_on(1, key(f, m), 0.7, 0);
        let on = peak(&run(&mut p, 24_000, 128));
        assert!((1e-3..8.0).contains(&on), "{f:?} {m}: {on}");
        p.note_off(1);
        let seconds = (0..25).find(|_| { run(&mut p, 48_000, 128); p.silent() });
        assert!(seconds.is_some() && peak(&run(&mut p, 512, 128)) == 0.0, "{f:?} {m} does not end");
    });
}

#[test]
fn every_key_sounds() {
    let cases: Vec<_> = all().into_iter().flat_map(|(f, m)| [0.0, 21.0, 33.5, 48.0, 64.0, 81.0, 96.0, 110.0, 127.0].map(move |k| (f, m, k))).collect();
    each(&cases, |&(f, m, k)| {
        let mut p = player(f, m, RATE);
        p.note_on(1, k, 0.7, 0);
        let on = peak(&run(&mut p, 24_000, 128));
        assert!((1e-4..12.0).contains(&on), "{f:?} {m} key {k}: {on}");
    });
}

/// A phrase with slurs, chords, bends, swells and the pedal, in blocks of any size.
fn phrase(p: &mut Player, f: Family, m: usize, block: usize) -> Vec<f32> {
    let k = key(f, m);
    let mut out = vec![];
    for (i, step) in [0.0, 2.0, 4.0, 5.0].into_iter().enumerate() {
        let id = i as u64;
        p.note_on(id, k + step, 0.4 + 0.15 * i as f32, if i == 3 { 18 } else { 0 });
        out.extend(run(p, 3001, block));
        if id > 0 { p.note_off(id - 1); }
        p.express(id, 1, 0.5); p.express(id, 2, 0.6); p.express(id, 4, 0.7);
        out.extend(run(p, 2999, block));
    }
    p.note_off(3);
    p.set(&settings(f, m), true);
    for i in 0..4 { p.note_on(10 + i, k + 4.0 * i as f32, 0.6, 0); }
    out.extend(run(p, 4000, block));
    for i in 0..4 { p.note_off(10 + i); }
    out.extend(run(p, 2000, block));
    p.set(&settings(f, m), false);
    out.extend(run(p, 6000, block));
    out
}

#[test]
fn plays_the_same_after_a_reset_and_in_any_blocks() {
    each(&all(), |&(f, m)| {
        let mut p = player(f, m, RATE);
        // Left and right of each stretch stand one after the other, so the lengths have to be the same, not the blocks.
        let first = phrase(&mut p, f, m, 128);
        assert!(peak(&first) < 12.0, "{f:?} {m}: {}", peak(&first));
        p.reset();
        assert!(p.silent() && first == phrase(&mut p, f, m, 128), "{f:?} {m} after a reset");
        p.reset();
        assert!(first == phrase(&mut p, f, m, 37), "{f:?} {m} in other blocks");
    });
}

#[test]
fn sounds_at_every_rate() {
    let cases: Vec<_> = Family::ALL.into_iter().flat_map(|f| [8_000.0, 22_050.0, 44_100.0, 88_200.0, 96_000.0, 192_000.0, 1_536_000.0].map(|r| (f, r))).collect();
    each(&cases, |&(f, r)| {
        let level = |r: f32| { let mut p = player(f, 0, r); p.note_on(1, 62.0, 0.7, 0); let x = run(&mut p, (0.4 * r) as usize, 512); let n = x.len() as f32; (x.iter().map(|x| x * x).sum::<f32>() / n).sqrt() };
        let (a, b) = (level(r), level(RATE));
        assert!((0.4..2.5).contains(&(a / b)), "{f:?} at {r}: {a}, {b}");
    });
}

/// The engine gives a plugin 64 KB of stack.
#[test]
fn needs_little_stack() {
    for (f, m) in all() {
        thread::Builder::new().stack_size(64 * 1024).spawn(move || { let mut p = player(f, m, RATE); p.note_on(1, 60.0, 0.7, 0); p.note_on(2, 64.0, 0.7, 0); let (mut l, mut r) = ([0.0; 128], [0.0; 128]); for _ in 0..40 { p.process(&mut l, &mut r); } }).unwrap().join().unwrap();
    }
}

#[test]
fn a_held_soloist_slurs_and_goes_back() {
    for (f, m) in [(SoloStrings, 0), (Woodwind, 0), (OrchestralBrass, 0), (Singer, 0)] {
        let mut p = player(f, m, RATE);
        let k = key(f, m);
        let pitch = |p: &mut Player| { run(p, 12_000, 128); let x = run(p, 12_000, 128); let x = &x[..12_000]; let n = x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count(); let lag = (60..400).max_by(|a, b| { let c = |lag: usize| x[..11_000].iter().zip(&x[lag..]).map(|(a, b)| (a * b) as f64).sum::<f64>(); c(*a).total_cmp(&c(*b)) }).unwrap(); let _ = n; 69.0 + 12.0 * (RATE / lag as f32 / 440.0).log2() };
        let near = |a: f32, b: f32| ((a - b + 126.0) % 12.0 - 6.0).abs() < 0.6;
        p.note_on(1, k, 0.6, 0);
        let a = pitch(&mut p); p.note_on(2, k + 5.0, 0.6, 0);
        let b = pitch(&mut p); p.note_off(2);
        let c = pitch(&mut p); p.note_off(1);
        assert!(near(a, k) && near(b, k + 5.0) && near(c, k), "{f:?}: {k} {a} {b} {c}");
        run(&mut p, 96_000, 128);
        assert!(p.silent(), "{f:?} hangs");
    }
}

#[test]
fn a_pedal_holds_what_was_let_go() {
    let mut p = player(FreeReed, 0, RATE);
    p.set(&settings(FreeReed, 0), true);
    p.note_on(1, 60.0, 0.7, 0);
    run(&mut p, 9600, 128);
    p.note_off(1);
    assert!(peak(&run(&mut p, 48_000, 128)[40_000..48_000]) > 0.01);
    p.set(&settings(FreeReed, 0), false);
    run(&mut p, 48_000, 128);
    assert!(p.silent());
}

/// Four winds side by side give the bits of each alone, through attacks, slurs, bends, swells and the end.
#[test]
fn four_winds_are_as_one() {
    use crate::{kinds::Kind, table::learnt, wind::{four, Wind}};
    let cases: Vec<(f64, [Kind; 3], i32)> = [44_100.0, 96_000.0].into_iter().flat_map(|r| [
        (r, [Kind::Flute, Kind::Piccolo, Kind::Shakuhachi], 76), (r, [Kind::Pipe, Kind::StoppedPipe, Kind::Pipe], 60), (r, [Kind::Trumpet, Kind::Trombone, Kind::Horn], 60), (r, [Kind::Tuba, Kind::Trumpet, Kind::Tuba], 50), (r, [Kind::PanFlute, Kind::Recorder, Kind::Flute], 79)]).collect();
    each(&cases, |&(rate, kinds, key)| {
        let make = || -> Vec<Wind> { (0..7).map(|i| { let mut w = crate::zeroed::<Wind>(); w.init(kinds[i % 3], rate); w.rng = plucked_string_core::math::Rng::new(77 + i as u64); w.vibrato = [0.0, 0.5][i / 2 % 2]; *w }).collect() };
        let (mut alone, mut side) = (make(), make());
        let who: Vec<u8> = vec![5, 0, 1, 2, 3, 6, 4];
        let mut out = vec![[0.0f32; 32]; 7];
        let mut loudest = 0.0f32;
        for block in 0..1500 {
            for all in [&mut alone, &mut side] { for (i, w) in all.iter_mut().enumerate() {
                let n = |step: i32| learnt(w.kind(), (key + i as i32 + step) as f64, rate).unwrap();
                match block { 2 => w.note(&n(0), 0.3 + 0.1 * i as f64, false), 400 => w.note(&n(2), 0.8, true), 600 => w.note(&n(-3), 0.9, i % 2 == 0), 700..=800 => { w.lead(0.4 + 0.005 * (block - 700) as f64, 1.0 + 1e-4 * (block - 700) as f64, 32); } 1000 => w.off(), _ => {} }
            } }
            let n = [32, 9, 32, 20, 5][block % 5];
            four::play(&mut side, &who, n, &mut out);
            for (i, w) in alone.iter_mut().enumerate() { for (k, y) in out[i][..n].iter().enumerate() {
                let x = w.next(); loudest = loudest.max(x.abs());
                assert_eq!(x.to_bits(), y.to_bits(), "{:?} {rate} block {block} sample {k}: {x} {y}", kinds[i % 3]);
            } }
        }
        assert!(loudest > 0.01);
    });
}
