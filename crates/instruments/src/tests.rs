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

fn level(x: &[f32]) -> f32 { 10.0 * (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).max(1e-12).log10() }

/// Between 64 and 80 kHz, and at twice that, a rate can neither be halved nor doubled into the usual range.
#[test]
fn keeps_its_pitch_at_odd_rates() {
    let cases: Vec<_> = [PipeOrgan, Singer, Woodwind].into_iter().flat_map(|f| [32_000.0, 50_000.0, 65_000.0, 72_000.0, 79_000.0, 144_000.0].map(|r| (f, r))).collect();
    each(&cases, |&(f, r)| {
        let mut p = player(f, 0, r);
        p.note_on(1, 62.0, 0.7, 0);
        run(&mut p, (0.3 * r) as usize, 512);
        let n = (0.1 * r) as usize;
        let x = run(&mut p, 2 * n, 512);
        // The organ has a stop that sounds an octave lower.
        let lag = (r / 293.66 * if f == PipeOrgan { 2.0 } else { 1.0 }).round() as usize;
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        let (a, b) = (&x[..n], &x[lag..lag + n]);
        let like = dot(a, b) / (dot(a, a) * dot(b, b)).sqrt();
        assert!(like > 0.8, "{f:?} at {r}: {like}");
    });
}

#[test]
fn survives_impossible_notes() {
    each(&all(), |&(f, m)| {
        let mut p = player(f, m, RATE);
        for (i, pitch) in [1e9, -1e9, 1e30, f32::MIN, f32::NAN, f32::INFINITY].into_iter().enumerate() { p.note_on(i as u64, pitch, 0.7, 0); p.note_off(i as u64); }
        assert!(peak(&run(&mut p, 4800, 128)).is_finite());
        p.reset();
        p.note_on(1, key(f, m), f32::NAN, 0);
        p.note_on(2, key(f, m), 0.7, 0);
        let mut fresh = player(f, m, RATE);
        fresh.note_on(2, key(f, m), 0.7, 0);
        assert!(run(&mut p, 9600, 128) == run(&mut fresh, 9600, 128), "{f:?} {m}");
    });
}

/// What a new note adds to each of the first samples after it, and the peak of what sounded before.
fn added(f: Family, m: usize, notes: usize, volumes: [f32; 2]) -> (Vec<f32>, f32) {
    let play = |new: bool| {
        let mut p = player(f, m, RATE);
        let mut before = 0.0f32;
        for i in 0..notes { let id = i as u64; p.note_on(id, key(f, m) - 12.0 + i as f32, 0.7, 0); p.express(id, 4, volumes[0]); before = before.max(peak(&run(&mut p, if i + 1 == notes { 12_001 } else { 1_000 }, 128))); }
        if new { p.note_on(99, key(f, m) + 1.5, 0.02, 0); p.express(99, 4, volumes[1]); }
        (run(&mut p, 2_000, 128), before)
    };
    let ((with, before), (without, _)) = (play(true), play(false));
    ((0..4).chain(2_000..2_004).map(|i| with[i] - without[i]).collect(), before)
}

/// The volume of the new note must not change at once what sounds already. What the new note itself brings is taken away first: where every
/// note has a bar or a string of its own, that is as much louder as its volume.
#[test]
fn a_new_note_does_not_make_the_volume_jump() {
    each(&all(), |&(f, m)| for [from, to] in [[0.2, 1.0], [1.0, 0.2]] {
        let ((same, _), (other, before)) = (added(f, m, 1, [from, from]), added(f, m, 1, [from, to]));
        let own = if matches!(f, ChromaticPercussion | PluckedString) { to / from } else { 1.0 };
        let j = same.iter().zip(&other).map(|(s, o)| (o - s * own).abs()).fold(0.0, f32::max) / before;
        assert!(j < 0.15, "{f:?} {m} from {from} to {to}: {j}");
    });
}

#[test]
fn a_string_whose_place_is_needed_fades() {
    each(&(0..7).collect::<Vec<_>>(), |&m| { let (x, before) = added(PluckedString, m, 24, [1.0; 2]); let j = peak(&x) / before; assert!(j < 0.05, "{m}: {j}"); });
}

#[test]
fn a_slur_back_finds_the_volume_and_the_bend_again() {
    for f in [SoloStrings, Woodwind, OrchestralBrass, Singer] {
        let mut p = player(f, 0, RATE);
        let mut off = settings(f, 0); off[if f == Singer { 2 } else { 1 }] = 0.0; p.set(&off, false);
        let k = key(f, 0);
        p.note_on(1, k, 0.6, 0);
        p.express(1, 4, 0.25); p.express(1, 1, 0.5);
        // The period, near the one that the key has.
        let near = (RATE / (440.0 * ((k + 0.5 - 69.0) / 12.0).exp2())) as usize;
        let measure = |p: &mut Player| {
            run(p, 24_000, 128);
            let x = run(p, 12_000, 128)[..12_000].to_vec();
            let like = |lag: usize| x[..11_000].iter().zip(&x[lag..]).map(|(a, b)| (a * b) as f64).sum::<f64>();
            let lag = (near * 4 / 5..=near * 5 / 4).max_by(|a, b| like(*a).total_cmp(&like(*b))).unwrap();
            (level(&x), lag as i32)
        };
        let before = measure(&mut p);
        p.note_on(2, k + 4.0, 0.6, 0);
        run(&mut p, 12_000, 128);
        // It also hears what is asked of it while another note sounds.
        p.express(1, 1, 0.5);
        p.note_off(2);
        let after = measure(&mut p);
        assert!((before.0 - after.0).abs() < 2.0 && (before.1 - after.1).abs() <= 1, "{f:?}: {before:?} {after:?}");
    }
}

#[test]
fn a_harpsichord_is_as_loud_at_any_velocity() {
    let play = |v: f32| { let mut p = player(PluckedString, 1, RATE); p.note_on(1, 60.0, v, 0); run(&mut p, 24_000, 128) };
    assert!(play(0.2) == play(1.0));
}

/// The two strings of a harpsichord key and the three players of a pizzicato stay apart when an expression comes.
#[test]
fn an_expression_leaves_the_tuning_of_the_strings() {
    for m in [1, 6] {
        let play = |ask: bool| { let mut p = player(PluckedString, m, RATE); p.note_on(1, 60.0, 0.7, 0); if ask { p.express(1, 2, 0.5); } run(&mut p, 24_000, 128) };
        let (a, b) = (play(false), play(true));
        let off: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a - b).collect();
        assert!(level(&off) < level(&a) - 40.0, "{m}: {}", level(&off) - level(&a));
    }
}

/// A note takes the place of one that still fades, is let go before it begins, and a slur goes on from it.
#[test]
fn a_note_is_whole_after_a_stolen_seat() {
    for (f, m) in [(FreeReed, 0), (Singer, 1)] {
        let end = |p: &mut Player| { run(p, 24_000, 128); level(&run(p, 12_000, 128)) };
        let mut p = player(f, m, RATE);
        for i in 0..8 { p.note_on(i, 50.0 + i as f32, 0.7, 0); }
        run(&mut p, 9_600, 128);
        p.note_on(20, 62.0, 0.7, 0);
        run(&mut p, 100, 50);
        p.note_off(20);
        p.note_on(21, 64.0, 0.7, crate::player::LEGATO);
        for i in 0..8 { p.note_off(i); }
        let mut fresh = player(f, m, RATE);
        fresh.note_on(21, 64.0, 0.7, 0);
        let (a, b) = (end(&mut p), end(&mut fresh));
        assert!((a - b).abs() < 1.0, "{f:?}: {a} {b}");
    }
}

/// Neither on the same key, nor after a slur.
#[test]
fn a_bend_stays_with_its_note() {
    each(&all(), |&(f, m)| for slur in [false, true] {
        if f == ChromaticPercussion { return; }
        let k = key(f, m);
        let end = |bent: bool| {
            let mut p = player(f, m, RATE);
            let mut off = settings(f, m); if let Some(v) = off.get_mut(if f == Singer { 2 } else { 1 }) { if f != PipeOrgan { *v = 0.0; } } p.set(&off, false);
            p.note_on(1, k, 0.7, 0);
            if bent { p.express(1, 1, 2.0); }
            run(&mut p, 24_000, 128);
            if !slur { p.note_off(1); run(&mut p, 2_400, 128); }
            p.note_on(2, k, 0.7, if slur { crate::player::LEGATO } else { 0 });
            p.note_off(1);
            run(&mut p, 24_000, 128);
            run(&mut p, 12_000, 128)[..12_000].to_vec()
        };
        // How much of the pitch asked for is there, and of that a whole tone higher.
        let part = |x: &[f32], semi: f32| {
            (1..=6).map(|h| { let turn = std::f64::consts::TAU * h as f64 * 440.0 * ((k as f64 + semi as f64 - 69.0) / 12.0).exp2() / RATE as f64;
                let (a, b) = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, x)| { let w = 0.5 - 0.5 * (i as f64 / 12_000.0 * std::f64::consts::TAU).cos(); (a + w * *x as f64 * (turn * i as f64).cos(), b + w * *x as f64 * (turn * i as f64).sin()) }); a * a + b * b }).sum::<f64>()
        };
        let x = end(true);
        assert!(part(&x, 0.0) > 4.0 * part(&x, 2.0), "{f:?} {m} slur {slur}: {} {}", part(&x, 0.0), part(&x, 2.0));
    });
}

/// Every key with any bend that may come.
#[test]
fn no_bend_makes_the_sound_run_away() {
    let cases: Vec<_> = all().into_iter().flat_map(|(f, m)| [12.0, 40.0, 64.0, 76.0, 88.0, 94.0, 100.0, 112.0].map(move |k| (f, m, k))).collect();
    each(&cases, |&(f, m, k)| for bend in [-48.0, -24.0, -7.0, 7.0, 12.0, 24.0, 36.0, 48.0] {
        let mut p = player(f, m, RATE);
        p.note_on(1, k, 0.9, 0);
        run(&mut p, 2_400, 128);
        p.express(1, 1, bend);
        let on = peak(&run(&mut p, 24_000, 128));
        assert!(on < 20.0, "{f:?} {m} key {k} bend {bend}: {on}");
    });
}

/// Notes, slurs, bends and swells in any order and as wild as they may come.
#[test]
fn nothing_played_makes_the_sound_run_away() {
    let cases: Vec<_> = all().into_iter().flat_map(|(f, m)| (0..4).map(move |seed| (f, m, seed))).collect();
    each(&cases, |&(f, m, seed)| {
        let mut r = plucked_string_core::math::Rng::new(1000 + seed);
        let mut any = |low: f32, high: f32| low + (high - low) * (0.5 + 0.5 * r.next_bipolar());
        let (mut p, mut id) = (player(f, m, RATE), 0u64);
        for step in 0..400 {
            if any(0.0, 1.0) < 0.3 { id += 1; p.note_on(id, any(24.0, 112.0).floor(), any(0.0, 1.0), if any(0.0, 1.0) < 0.3 { crate::player::LEGATO } else { 0 }); }
            if any(0.0, 1.0) < 0.2 { p.note_off(id.saturating_sub(any(0.0, 3.0) as u64)); }
            for (what, low, high) in [(1, -48.0, 48.0), (2, 0.0, 1.0), (4, 0.0, 1.0)] { if any(0.0, 1.0) < 0.3 { p.express(id.saturating_sub(any(0.0, 3.0) as u64), what, any(low, high)); } }
            let on = peak(&run(&mut p, 240, 128));
            assert!(on < 40.0, "{f:?} {m} seed {seed} step {step}: {on}");
        }
    });
}

/// As many as the specification says: one more, and the first is gone.
#[test]
fn plucked_strings_hold_as_many_notes_as_they_should() {
    for (m, most) in [(0, 24), (1, 12), (2, 24), (6, 8)] {
        // What is left of the first note after the others. It is made silent and not left out, which would change how the others are plucked.
        let first = |others: usize| {
            let play = |volume: f32| {
                let mut p = player(PluckedString, m, RATE);
                p.note_on(0, 41.0, 0.7, 0);
                p.express(0, 4, volume);
                for i in 1..=others { run(&mut p, 128, 128); p.note_on(i as u64, 60.0 + i as f32, 0.7, 0); }
                // The body rings on for a while after the string is gone.
                run(&mut p, 4_800, 128);
                run(&mut p, 4_800, 128)
            };
            let off: Vec<f32> = play(1.0).iter().zip(&play(0.0)).map(|(a, b)| a - b).collect();
            level(&off)
        };
        let (kept, gone) = (first(most - 1), first(most));
        assert!(kept > gone + 20.0, "{m}: {kept} {gone}");
    }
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
                match block { 2 => w.note(&n(0), 0.3 + 0.1 * i as f64, false), 400 => w.note(&n(2), 0.8, true), 600 => w.note(&n(-3), 0.9, i % 2 == 0), 700..=800 => { w.lead(0.4 + 0.005 * (block - 700) as f64, 1.0 + 1e-4 * (block - 700) as f64, 32); } 850 => w.note(&n(if i % 2 == 0 { 14 } else { -9 }), 0.7, true), 851..=990 => { w.lead(0.7, 1.0 + 0.03 * (0.1 * block as f64 + i as f64).sin(), 32); } 1000 => w.off(), _ => {} }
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
