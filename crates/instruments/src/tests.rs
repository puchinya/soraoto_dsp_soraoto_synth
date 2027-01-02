use crate::{Family, Family::*, Player};
use std::{alloc::{alloc_zeroed, Layout}, boxed::Box, thread, vec, vec::Vec};

const RATE: f32 = 48_000.0;
/// The settings as they come, with the instrument in the first one.
fn settings(f: Family, model: usize) -> Vec<f32> {
    let m = model as f32;
    match f { PipeOrgan => vec![1.0, 0.6, 0.3, 0.9], PluckedString => vec![m], ChromaticPercussion => vec![m, 5.2, 1.0], Woodwind => vec![m, 1.0, 1.0], Singer => vec![m, 0.0, 1.0], _ => vec![m, 1.0] }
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

fn both(a: &mut Player, b: &mut Option<Box<Player>>, mut what: impl FnMut(&mut Player)) { what(a); if let Some(b) = b { what(b); } }

/// Notes, chords, slurs, short strokes, bends, swells, the pedal and the settings in any order and as wild as they may come, at every kind of
/// rate. Nothing runs away, and when all is let go nothing stays.
#[test]
fn nothing_played_runs_away_or_stays() {
    const RATES: [f32; 10] = [48_000.0, 44_100.0, 96_000.0, 16_000.0, 32_000.0, 72_000.0, 88_200.0, 192_000.0, 65_000.0, 79_000.0];
    let cases: Vec<_> = all().into_iter().enumerate().flat_map(|(i, (f, m))| (0..4).map(move |seed| (f, m, seed, RATES[(i + 3 * seed) % 10]))).collect();
    each(&cases, |&(f, m, seed, rate)| {
        let mut r = plucked_string_core::math::Rng::new(1000 + seed as u64);
        let mut any = |low: f32, high: f32| low + (high - low) * (0.5 + 0.5 * r.next_bipolar());
        let (mut p, mut id, mut now, mut pedal) = (player(f, m, rate), 0u64, settings(f, m), false);
        // Another that hears the same and is asked for other blocks.
        let mut other = Some(player(f, m, rate));
        for step in 0..240 {
            if any(0.0, 1.0) < 0.3 {
                let (low, how) = (any(24.0, 100.0).floor(), match any(0.0, 10.0) as u32 { 0..=2 => crate::player::LEGATO, 3 => crate::player::STACCATO, _ => 0 });
                for voice in 0..if any(0.0, 1.0) < 0.3 { 4 } else { 1 } { id += 1; let v = any(0.0, 1.0); both(&mut p, &mut other, |p| p.note_on(id, low + 4.0 * voice as f32, v, how)); }
            }
            if any(0.0, 1.0) < 0.2 { let i = id.saturating_sub(any(0.0, 6.0) as u64); both(&mut p, &mut other, |p| p.note_off(i)); }
            if any(0.0, 1.0) < 0.1 { pedal = !pedal; both(&mut p, &mut other, |p| p.set(&now, pedal)); }
            // The first setting of all but the organ is the instrument.
            if any(0.0, 1.0) < 0.1 { for s in &mut now[if f == PipeOrgan { 0 } else { 1 }..] { *s = if any(0.0, 1.0) < 0.3 { 0.0 } else { any(0.0, match f { Singer => 4.0, Woodwind => 10.0, ChromaticPercussion => 16.0, _ => 2.0 }) }; } both(&mut p, &mut other, |p| p.set(&now, pedal)); }
            for (what, low, high) in [(1, -48.0, 48.0), (2, 0.0, 1.0), (4, 0.0, 1.0)] { if any(0.0, 1.0) < 0.3 { let (i, x) = (id.saturating_sub(any(0.0, 6.0) as u64), any(low, high)); both(&mut p, &mut other, |p| p.express(i, what, x)); } }
            let n = (0.005 * rate) as usize;
            let x = run(&mut p, n, 128);
            if let Some(other) = &mut other { assert!(x == run(other, n, [7, 33, 100, 512][step % 4]), "{f:?} {m} at {rate}, step {step}: other blocks, another sound"); }
            let on = peak(&x);
            assert!(on < 40.0, "{f:?} {m} seed {seed} at {rate}, step {step}: {on}");
        }
        for i in 0..=id { p.note_off(i); }
        p.set(&now, false);
        // A low bar that nobody damps rings on by itself, but hardly to be heard.
        let seconds = (0..30).find(|_| { let on = peak(&run(&mut p, rate as usize, 512)); p.silent() || f == ChromaticPercussion && on < 1e-2 });
        assert!(seconds.is_some(), "{f:?} {m} seed {seed} at {rate} still sounds after 30 s");
    });
}

/// The pitch of every instrument at every kind of rate, by the limits of the sound checks. Sections and organs are many pitches at once; their
/// players are judged one by one in the sound checks.
#[test]
fn every_instrument_is_in_tune_at_every_rate() {
    let cases: Vec<_> = all().into_iter().filter(|(f, m)| !matches!((f, m), (StringSection | PipeOrgan | FreeReed, _) | (OrchestralBrass, 4) | (Singer, 1) | (PluckedString, 6)))
        .flat_map(|(f, m)| [32_000.0f32, 44_100.0, 50_000.0, 65_000.0, 72_000.0, 79_000.0, 96_000.0, 144_000.0, 176_400.0, 192_000.0].map(|r| (f, m, r))).collect();
    let off = std::sync::Mutex::new(vec![]);
    each(&cases, |&(f, m, r)| {
        let mut p = player(f, m, r);
        let mut still = settings(f, m); if f != ChromaticPercussion && f != PluckedString { still[if f == Singer { 2 } else { 1 }] = 0.0; p.set(&still, false); }
        let k = key(f, m);
        p.note_on(1, k, 0.7, 0);
        let (n, x) = (r as usize, run(&mut p, r as usize, 512));
        let v = if matches!(f, PluckedString | ChromaticPercussion) { pitch_check::judge_struck(&x[..n], r as f64, k as f64) } else { pitch_check::judge(&x[n * 2 / 5..n], r as f64, k as f64) };
        if v.fault.is_some() { off.lock().unwrap().push(format!("{f:?} {m} at {r}: {:+.1} cents, {:?}", v.cents, v.fault)); }
    });
    let off = off.into_inner().unwrap();
    assert!(off.is_empty(), "{off:#?}");
}

/// More breath beside the tone is only more air: the lowest notes, blown softly, keep their pitch.
#[test]
fn more_breath_does_not_bend_a_note() {
    // Both ends of the range: noise inside the tube throws the lowest notes into another register and blurs the highest ones.
    let cases: Vec<_> = WOODWINDS.into_iter().enumerate().flat_map(|(m, (low, high))| [low, low + 1, low + 12, high - 1, high].map(move |k| (m, k as f32))).collect();
    let off = std::sync::Mutex::new(vec![]);
    each(&cases, |&(m, k)| {
        let play = |airy| { let mut p = player(Woodwind, m, RATE); p.set(&[m as f32, 0.0, airy], false); p.note_on(1, k, 0.3, 0); let x = run(&mut p, 48_000, 128); pitch_check::judge(&x[19_200..48_000], RATE as f64, k as f64) };
        let (usual, airy) = (play(1.0), play(8.0));
        if usual.fault.is_some() || airy.fault.is_some() || (usual.cents - airy.cents).abs() > 5.0 { off.lock().unwrap().push(format!("{m} at {k}: {usual:?} and {airy:?}")); }
    });
    let off = off.into_inner().unwrap();
    assert!(off.is_empty(), "{off:#?}");
}

/// The keys that the presets recommend for the woodwinds, in the order of the models.
const WOODWINDS: [(i32, i32); 10] = [(50, 89), (58, 88), (34, 72), (49, 80), (44, 75), (60, 93), (74, 103), (72, 96), (62, 86), (60, 91)];
const BRASSES: [(i32, i32); 4] = [(54, 82), (40, 72), (41, 77), (28, 58)];

/// Every key of the winds with its range, at both rates and some strengths.
fn winds(strengths: &[f32]) -> Vec<(Family, usize, (i32, i32), i32, f32, f32)> {
    let all = WOODWINDS.into_iter().enumerate().map(|(m, r)| (Woodwind, m, r)).chain(BRASSES.into_iter().enumerate().map(|(m, r)| (OrchestralBrass, m, r)));
    all.flat_map(|(f, m, range)| (range.0..=range.1).flat_map(move |k| [44_100.0f32, 48_000.0].into_iter().flat_map(move |r| strengths.iter().map(move |v| (f, m, range, k, r, *v))))).collect()
}
fn plain(f: Family, m: usize, rate: f32) -> Box<Player> { let mut p = player(f, m, rate); p.set(&[m as f32, 0.0, 1.0][..settings(f, m).len()], false); p }

/// A note that is held does not turn into another one, not for a moment either.
#[test]
fn a_held_note_keeps_its_pitch() {
    let off = std::sync::Mutex::new(vec![]);
    each(&winds(&[0.1, 0.3, 0.5, 0.7, 1.0]), |&(f, m, _, k, r, v)| {
        let mut p = plain(f, m, r); p.note_on(1, k as f32, v, 0); let n = r as usize; let x = run(&mut p, 3 * n, 512);
        for half in 1..6 { let heard = pitch_check::judge(&x[n * half / 2..n * (half + 1) / 2], r as f64, k as f64); if heard.fault.is_some() { off.lock().unwrap().push(format!("{f:?} {m} key {k} at {r}, velocity {v}, from {} s: {heard:?}", half as f32 / 2.0)); } }
    });
    let mut off = off.into_inner().unwrap(); off.sort();
    assert!(off.is_empty(), "{off:#?}");
}

/// A bend by a semitone or a whole tone arrives where it should, and comes back.
#[test]
fn a_bend_arrives_and_comes_back() {
    let cases: Vec<_> = winds(&[0.1, 0.3, 0.6]).into_iter().flat_map(|c| [-2.0f32, -1.0, 1.0, 2.0].map(move |b| (c, b))).filter(|(c, b)| b.abs() > 1.0 || c.5 == 0.3).collect();
    let off = std::sync::Mutex::new(vec![]);
    each(&cases, |&((f, m, (low, high), k, r, v), by)| {
        let mut p = plain(f, m, r); p.note_on(1, k as f32, v, 0); let n = r as usize; run(&mut p, n * 3 / 10, 512);
        let mut glide = |from: f32, to: f32| { for i in 1..=10 { p.express(1, 1, from + (to - from) * i as f32 / 10.0); run(&mut p, n / 100, 512); } run(&mut p, n * 3 / 20, 512); let x = run(&mut p, n * 3 / 10, 512); pitch_check::judge(&x[..n * 3 / 10], r as f64, (k as f32 + to) as f64) };
        let (there, back) = (glide(0.0, by), glide(by, 0.0));
        if there.fault.is_some() && (low..=high).contains(&(k + by as i32)) { off.lock().unwrap().push(format!("{f:?} {m} key {k} at {r}, velocity {v}, by {by}: {there:?}")); }
        if back.fault.is_some() { off.lock().unwrap().push(format!("{f:?} {m} key {k} at {r}, velocity {v}, back from {by}: {back:?}")); }
    });
    let mut off = off.into_inner().unwrap(); off.sort();
    assert!(off.is_empty(), "{off:#?}");
}

/// Beyond the range that it is made for, a wind instrument becomes one of another size. There too a note sounds on at every strength, and a bend
/// moves it by as much as it should and leaves it as loud as it was.
#[test]
fn a_bend_moves_notes_beyond_the_range() {
    let cases: Vec<_> = winds(&[0.3, 0.6, 1.0]).into_iter().filter(|c| c.4 > 44_100.0 && c.3 == c.2.0).flat_map(|c| (c.2.0 - 12..c.2.0).chain(c.2.1 + 1..=c.2.1 + 5).flat_map(move |k| [-2.0f32, 2.0].map(move |by| (c, k, by)))).collect();
    let off = std::sync::Mutex::new(vec![]);
    each(&cases, |&((f, m, _, _, r, v), k, by)| {
        let mut p = plain(f, m, r); p.note_on(1, k as f32, v, 0); let n = r as usize; run(&mut p, n / 2, 512);
        let mut hear = |to: f32, wait: usize| { p.express(1, 1, to); run(&mut p, wait, 512); let x = run(&mut p, n / 2, 512); let x = &x[..n / 2]; (pitch_check::judge(x, r as f64, (k as f32 + to) as f64), pitch_check::rms(x)) };
        let ((was, loud), (is, loud_then)) = (hear(0.0, 0), hear(by, n * 3 / 10));
        let quieter = 20.0 * libm::log10(loud / loud_then.max(1e-9));
        if loud < 0.01 || was.periodic < pitch_check::PERIODIC || (is.cents - was.cents).abs() > pitch_check::CENTS || is.periodic < pitch_check::PERIODIC || is.share < pitch_check::SHARE || quieter > 10.0 { off.lock().unwrap().push(format!("{f:?} {m} key {k}, velocity {v}, by {by}: {was:?}, then {is:?}, {quieter:.1} dB quieter")); }
    });
    let mut off = off.into_inner().unwrap(); off.sort();
    assert!(off.is_empty(), "{off:#?}");
}

/// What is known to miss when a note begins bent from far below: the sound, the key, the bend, whether it is the way back, and how many cents it is off at
/// most. The evaluation tells it in words.
const FAR: &[(Family, usize, i32, f32, bool, f64)] = &[
    (OrchestralBrass, 0, 80, -12.0, false, 12.0),
    (OrchestralBrass, 0, 81, -12.0, false, 15.0),
    (OrchestralBrass, 0, 82, -12.0, false, 17.0),
    (OrchestralBrass, 0, 82, -12.0, true, 131.0),
    (Woodwind, 2, 57, -12.0, false, 1.0),
    (Woodwind, 5, 93, -12.0, false, 11.0),
    (Woodwind, 6, 101, -12.0, false, 12.0),
    (Woodwind, 6, 102, -12.0, false, 15.0),
    (Woodwind, 6, 103, -12.0, false, 12.0),
    (Woodwind, 7, 94, -12.0, false, 16.0),
    (Woodwind, 7, 95, -12.0, false, 19.0),
    (Woodwind, 7, 96, -12.0, false, 23.0),
    (Woodwind, 7, 96, -5.0, false, 12.0),
];
/// A note that begins bent, as in a scoop, speaks at the pitch of the bend, sounds on, and comes to its own pitch when the bend ends: three times with
/// another breath at the ends of the range, and twice on every key of the reeds. Nothing but `FAR` may miss, by no more than it says, and what does not
/// miss any more must leave that list.
#[test]
fn a_note_that_begins_bent_speaks() {
    let end = |c: &(Family, usize, (i32, i32), i32, f32, f32)| c.3 <= c.2.0 + 2 || c.3 >= c.2.1 - 2;
    let reed = |c: &(Family, usize, (i32, i32), i32, f32, f32)| c.0 == Woodwind && c.1 < 5;
    let cases: Vec<_> = winds(&[0.3, 0.4, 0.5, 1.0]).into_iter().filter(|c| if reed(c) { end(c) || c.5 < 0.9 } else { end(c) && c.5 != 0.4 && c.5 != 0.5 }).flat_map(|c| [-12.0f32, -7.0, -5.0, -2.0, 2.0].into_iter().filter(move |by| c.5 != 0.5 || *by == -7.0).filter(move |by| match *by { -7.0 => reed(&c), -12.0 => end(&c) || c.4 > 44_100.0 && c.5 < 0.35, _ => true }).map(move |by| (c, by))).collect();
    let (off, known) = (std::sync::Mutex::new(vec![]), std::sync::Mutex::new(vec![false; FAR.len()]));
    each(&cases, |&(c, by)| {
        let (f, m, _, k, r, v) = c; let mut p = plain(f, m, r); let n = r as usize;
        for again in 1..=if end(&c) { 3 } else { 2 } {
            p.note_on(again, k as f32, v, 0); p.express(again, 1, by); run(&mut p, n * 3 / 4, 512);
            for (to, back) in [(by, false), (0.0, true)] {
                let x = run(&mut p, n / 2, 512); let x = &x[..n / 2]; let (heard, loud) = (pitch_check::judge(x, r as f64, (k as f32 + to) as f64), pitch_check::rms(x));
                if heard.fault.is_some() || loud < 0.01 {
                    match FAR.iter().position(|a| (a.0, a.1, a.2, a.3, a.4) == (f, m, k, by, back)) {
                        Some(i) if loud >= 0.01 && heard.periodic >= pitch_check::PERIODIC && heard.cents.abs() <= FAR[i].5 => known.lock().unwrap()[i] = true,
                        _ => off.lock().unwrap().push(format!("{f:?} {m} key {k} at {r}, velocity {v}, time {again}, {} {by}: {loud:.4} {heard:?}", if back { "back from" } else { "begun at" })),
                    }
                }
                p.express(again, 1, 0.0); run(&mut p, n * 3 / 10, 512);
            }
            p.note_off(again); run(&mut p, n / 5, 512);
        }
    });
    let mut off = off.into_inner().unwrap(); off.sort();
    for (a, missed) in FAR.iter().zip(known.into_inner().unwrap()) { if !missed { off.push(format!("does not miss any more: {a:?}")); } }
    assert!(off.is_empty(), "{off:#?}");
}

/// A scoop: a note that begins below its pitch and rises to it at once, while it still begins to speak, comes to that pitch and to no other.
#[test]
fn a_scoop_arrives() {
    let cases: Vec<_> = winds(&[0.4, 0.7, 0.9]).into_iter().flat_map(|c| [-5.0f32, -2.0].into_iter().filter(move |by| c.3 as f32 + by >= c.2.0 as f32).flat_map(move |by| [0.05f32, 0.1, 0.3].map(move |rise| (c, by, rise)))).collect();
    let off = std::sync::Mutex::new(vec![]);
    each(&cases, |&((f, m, _, k, r, v), by, rise)| {
        let mut p = plain(f, m, r); p.note_on(1, k as f32, v, 0); let steps = (rise * r / 64.0) as usize;
        for i in 0..=steps { p.express(1, 1, by * (1.0 - i as f32 / steps as f32)); run(&mut p, 64, 64); }
        let n = r as usize; run(&mut p, n * 4 / 10, 512); let x = run(&mut p, n * 3 / 10, 512); let heard = pitch_check::judge(&x[..n * 3 / 10], r as f64, k as f64);
        if heard.fault.is_some() { off.lock().unwrap().push(format!("{f:?} {m} key {k} at {r}, velocity {v}, from {by} in {rise} s: {heard:?}")); }
    });
    let mut off = off.into_inner().unwrap(); off.sort();
    assert!(off.is_empty(), "{off:#?}");
}

/// The ends of `chromatic_percussion_hardness`.
const HARD: (f32, f32) = (0.6, 16.0);
/// With a setting at either end, the keys stay as even as the sound checks ask, and none gets lost.
#[test]
fn hardness_keeps_the_keys_even() {
    const RANGES: [(i32, i32); 8] = [(45, 91), (65, 103), (53, 89), (79, 103), (60, 103), (65, 96), (53, 84), (36, 91)];
    let cases: Vec<_> = (0..8).flat_map(|m| [HARD.0, 1.0, HARD.1].into_iter().flat_map(move |h| [0.3, 0.9].map(|v| (m, h, v)))).collect();
    let off = std::sync::Mutex::new(vec![]);
    each(&cases, |&(m, h, v)| {
        let levels: Vec<f32> = (RANGES[m].0..=RANGES[m].1).map(|k| { let mut p = player(ChromaticPercussion, m, RATE); p.set(&[m as f32, 0.0, h], false); p.note_on(1, k as f32, v, 0); level(&run(&mut p, 9_600, 512)[..9_600]) }).collect();
        let step = levels.windows(2).fold(0.0f32, |s, l| s.max((l[1] - l[0]).abs()));
        let mut sorted = levels.clone(); sorted.sort_by(f32::total_cmp); let usual = sorted[sorted.len() / 2];
        if sorted[0] < usual - 10.0 { off.lock().unwrap().push(format!("{m} with hardness {h} at {v}: a key at {:.0} dB, usually {usual:.0}", sorted[0])); }
        if step > 6.0 { off.lock().unwrap().push(format!("{m} with hardness {h} at {v}: a step of {step:.1} dB")); }
    });
    let off = off.into_inner().unwrap();
    assert!(off.is_empty(), "{off:#?}");
}

/// Every key of the range speaks at its pitch, from the softest breath to the strongest, and no soft one gets lost. Loud brass is uneven by nature:
/// high notes have less room to grow. The sound checks look at that.
#[test]
fn every_strength_of_breath_speaks() {
    let cases: Vec<_> = (0..14).flat_map(|i| [44_100.0f32, 48_000.0].into_iter().flat_map(move |r| [0.03, 0.1, 0.2, 0.3, 1.0].map(|v| (i, r, v)))).collect();
    let off = std::sync::Mutex::new(vec![]);
    each(&cases, |&(i, r, v)| {
        let (f, m, (low, high)) = if i < 10 { (Woodwind, i, WOODWINDS[i]) } else { (OrchestralBrass, i - 10, BRASSES[i - 10]) };
        let levels: Vec<f32> = (low..=high).map(|k| {
            let mut p = player(f, m, r); p.set(&[m as f32, 0.0, 1.0][..settings(f, m).len()], false); let n = r as usize;
            // The breath is another one each time, and a reed starts wrong now and then by its chance, above all softly.
            (0..if v == 0.1 || v == 0.2 { 4 } else { 1 }).map(|again| {
                p.note_on(again, k as f32, v, 0); let x = run(&mut p, n * 7 / 10, 512); p.note_off(again); run(&mut p, n / 4, 512); let x = &x[n * 2 / 5..n * 7 / 10];
                let heard = pitch_check::judge(x, r as f64, k as f64); if heard.fault.is_some() { off.lock().unwrap().push(format!("{f:?} {m} key {k} at {r}, velocity {v}, time {again}: {heard:?}")); }
                level(x)
            }).fold(f32::MAX, f32::min)
        }).collect();
        let mut sorted = levels.clone(); sorted.sort_by(f32::total_cmp); let usual = sorted[sorted.len() / 2];
        for (k, l) in (low..=high).zip(&levels) { if v < 0.5 && *l < usual - 10.0 { off.lock().unwrap().push(format!("{f:?} {m} key {k} at {r}, velocity {v}: {l:.0} dB, usually {usual:.0}")); } }
    });
    let mut off = off.into_inner().unwrap(); off.sort();
    assert!(off.is_empty(), "{off:#?}");
}

/// Back through four keys that were pressed one on top of the other.
#[test]
fn slurs_go_back_through_many_keys() {
    each(&[SoloStrings, Woodwind, OrchestralBrass, Singer], |&f| {
        let (k, steps) = (key(f, 0), [0.0, 4.0, 7.0, 2.0]);
        let mut p = player(f, 0, RATE);
        let mut still = settings(f, 0); still[if f == Singer { 2 } else { 1 }] = 0.0; p.set(&still, false);
        let pitch = |p: &mut Player, to: f32| { run(p, 9_600, 128); let x = run(p, 14_400, 128); pitch_check::judge(&x[..14_400], RATE as f64, (k + to) as f64) };
        for (i, s) in steps.iter().enumerate() { p.note_on(i as u64, k + s, 0.7, 0); let v = pitch(&mut p, *s); assert!(v.fault.is_none(), "{f:?} up to {s}: {:+.0} {:?}", v.cents, v.fault); }
        // The third is let go while it is covered, and must not come back.
        p.note_off(2);
        for (gone, back) in [(3, 1), (1, 0)] { p.note_off(gone); let v = pitch(&mut p, steps[back]); assert!(v.fault.is_none(), "{f:?} back to {}: {:+.0} {:?}", steps[back], v.cents, v.fault); }
        p.note_off(0);
        run(&mut p, 96_000, 512);
        assert!(p.silent(), "{f:?}");
    });
}

/// A reed whose bellows stand still comes to rest at every rate.
#[test]
fn reeds_come_to_rest_at_every_rate() {
    let cases: Vec<_> = [0, 1].into_iter().flat_map(|m| [44_100.0f32, 48_000.0, 65_000.0, 88_200.0, 96_000.0, 192_000.0].map(|r| (m, r))).collect();
    each(&cases, |&(m, rate)| for k in (36..=96).step_by(5) {
        let mut p = player(FreeReed, m, rate);
        p.note_on(1, k as f32, 0.9, 0);
        run(&mut p, (0.3 * rate) as usize, 512);
        p.note_off(1);
        run(&mut p, (2.0 * rate) as usize, 512);
        assert!(p.silent(), "{m} key {k} at {rate}");
    });
}

/// The largest edge: how far a sample lies off the curve through its neighbours.
fn edge(x: &[f32]) -> f32 { x.windows(5).fold(0.0f32, |m, x| m.max((x[4] - 4.0 * x[3] + 6.0 * x[2] - 4.0 * x[1] + x[0]).abs())) }

/// A stop, a vowel or a vibrato that is switched from one end to the other, and to nothing, while a note lasts: no edge that is
/// more than 5 times as sharp as those before or after. An edge 40 dB below the note is not heard.
#[test]
fn a_setting_does_not_click() {
    let cases: Vec<_> = all().into_iter().filter(|(f, _)| *f != PluckedString).flat_map(|(f, m)| {
        let way: &[(usize, f32)] = match f { PipeOrgan => &[(0, 1.0), (1, 1.0), (2, 1.0), (3, 1.0)], Singer => &[(1, 1.0), (1, 2.0), (1, 3.0), (1, 4.0), (2, 2.0)], ChromaticPercussion => &[(1, 10.0), (2, 16.0)], Woodwind => &[(1, 2.0), (2, 10.0)], _ => &[(1, 2.0)] };
        [44_100.0f32, 48_000.0, 96_000.0].into_iter().flat_map(move |rate| way.iter().flat_map(move |&(i, to)| [(0.0, to), (to, 0.0)].map(move |(a, b)| (f, m, rate, i, a, b))))
    }).collect();
    let wrong = std::sync::Mutex::new(vec![]);
    each(&cases, |&(f, m, rate, i, from, to)| {
        let mut now = settings(f, m); now[i] = from;
        let mut p = player(f, m, rate);
        p.set(&now, false);
        p.note_on(1, key(f, m), 0.7, 0);
        // Not at a full turn of the fan of a vibraphone, where nothing could be heard.
        let part = (0.235 * rate) as usize;
        let loud = peak(&run(&mut p, 3 * part, 128));
        // The left side without a gap, so that the very moment of the switch is in it.
        let mut x = run(&mut p, part, 128)[..part].to_vec();
        now[i] = to; p.set(&now, false);
        x.extend(&run(&mut p, 2 * part, 128)[..2 * part]);
        let (before, during, after) = (edge(&x[..part]), edge(&x[part - 4..2 * part]), edge(&x[2 * part..]));
        if during > 5.0 * before.max(after) && during > 0.01 * loud { wrong.lock().unwrap().push(format!("{f:?} {m} at {rate}, setting {i} from {from} to {to}: {:.1} times", during / before.max(after))); }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Level in dB, pitch in cents, how fast the pitch sways, and how deep the pitch and the level do, in a part of a note.
fn sways(x: &[f32], rate: f32, hz: f64) -> [f64; 5] {
    let step = (0.02 * rate) as usize;
    // The pitch of each part is how fast the lowest partial turns.
    let turn = |x: &[f32]| x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| { let (w, t) = (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / x.len() as f64).cos(), std::f64::consts::TAU * hz * i as f64 / rate as f64); (a + w * *v as f64 * t.cos(), b - w * *v as f64 * t.sin()) });
    let parts: Vec<_> = x.windows(3 * step).step_by(step).map(turn).collect();
    let on = std::f64::consts::TAU * hz * step as f64 / rate as f64;
    let cents: Vec<f64> = parts.windows(2).map(|p| { let d = p[1].1.atan2(p[1].0) - p[0].1.atan2(p[0].0) - on; let off = (d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI; 1200.0 * (1.0 + off / (std::f64::consts::TAU * hz * 0.02)).log2() }).collect();
    let loud: Vec<f64> = x.chunks_exact(step).map(|x| pitch_check::rms(x).max(1e-9).log10() * 20.0).collect();
    let mean = |y: &[f64]| y.iter().sum::<f64>() / y.len() as f64;
    let deep = |y: &[f64]| { let m = mean(y); (2.0 * y.iter().map(|v| (v - m).powi(2)).sum::<f64>() / y.len() as f64).sqrt() };
    let fast = |y: &[f64]| { let m = mean(y); (30..=90).map(|h| { let h = h as f64 * 0.1; let (a, b) = y.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| { let t = std::f64::consts::TAU * h * 0.02 * i as f64; (a + (v - m) * t.cos(), b + (v - m) * t.sin()) }); (a.hypot(b), h) }).fold((0.0, 0.0), |m, x| if x.0 > m.0 { x } else { m }).1 };
    [mean(&loud), mean(&cents), fast(&cents), deep(&cents), deep(&loud)]
}

/// Whether a note is `now` as it was at `first`. Less than 3 cents is no vibrato of the pitch and less than 0.1 dB none of the level, but
/// neither may come later where there was none.
fn stays(first: &[f64; 5], now: &[f64; 5], many: bool) -> bool {
    let like = |i: usize, least: f64| now[i] < 1.5 * first[i].max(least) && (first[i] < least || now[i] > first[i] / 1.5);
    (now[0] - first[0]).abs() < 1.5 && (many || (now[1] - first[1]).abs() < 5.0 && (first[3] < 3.0 || (now[2] - first[2]).abs() < 0.35) && like(3, 3.0) && like(4, 0.1))
}

#[test]
fn a_change_of_a_long_note_is_noticed() {
    let tone = |deep: f64, fast: f64, swell: f64| {
        let mut turn = 0.0f64;
        let x: Vec<f32> = (0..4 * RATE as usize).map(|i| { let s = (std::f64::consts::TAU * fast * i as f64 / RATE as f64).sin(); turn += 440.0 * (deep * s / 1200.0).exp2() / RATE as f64; (0.1 * (1.0 + swell * s) * (std::f64::consts::TAU * turn).sin()) as f32 }).collect();
        sways(&x, RATE, 440.0)
    };
    let (still, shaken) = (tone(0.0, 5.0, 0.0), tone(15.0, 5.5, 0.0));
    assert!(stays(&still, &still, false) && stays(&shaken, &shaken, false));
    for (what, first, now) in [("sways later", still, tone(40.0, 5.0, 0.0)), ("swells later", still, tone(0.0, 5.0, 0.05)), ("comes to rest", shaken, still), ("sways less", shaken, tone(8.0, 5.5, 0.0)), ("sways slower", shaken, tone(15.0, 4.9, 0.0))] {
        assert!(!stays(&first, &now, false), "{what}: {first:?} {now:?}");
    }
}

/// A note held for a minute is the same as after two seconds: its level, its pitch and its vibrato. Several players beat against each other
/// and have no single pitch, so of them only the level is looked at.
#[test]
fn a_long_note_stays_as_it_is() {
    let cases: Vec<_> = all().into_iter().filter(|(f, _)| !matches!(f, PluckedString | ChromaticPercussion)).collect();
    let wrong = std::sync::Mutex::new(vec![]);
    each(&cases, |&(f, m)| {
        let mut p = player(f, m, RATE);
        p.note_on(1, key(f, m), 0.7, 0);
        let (n, hz) = (RATE as usize, 440.0 * ((key(f, m) as f64 - 69.0) / 12.0).exp2());
        let mut after = |wait: usize| { run(&mut p, wait * n, 128); sways(&run(&mut p, 4 * n, 128)[..4 * n], RATE, hz) };
        let first = after(2);
        let many = matches!((f, m), (StringSection | PipeOrgan, _) | (FreeReed, 0) | (OrchestralBrass, 4) | (Singer, 1));
        for (at, now) in [(30, after(24)), (60, after(26))] {
            if !stays(&first, &now, many) { wrong.lock().unwrap().push(format!("{f:?} {m} after {at} s (dB, cents, Hz, cents, dB): {now:.2?}, at first {first:.2?}")); }
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A bend that never rests makes no sharper edges than the note has without it.
#[test]
fn a_bend_does_not_click() {
    each(&all(), |&(f, m)| {
        if f == ChromaticPercussion { return; }
        let sharp = |bent: bool| {
            let mut p = player(f, m, RATE);
            p.note_on(1, key(f, m), 0.7, 0);
            run(&mut p, 14_400, 128);
            let mut x = vec![];
            for i in 0..100 { if bent { p.express(1, 1, (i as f32 * 0.35).sin()); } x.extend(run(&mut p, 240, 128)[..240].to_vec()); }
            edge(&x)
        };
        let (bent, still) = (sharp(true), sharp(false));
        assert!(bent < 5.0 * still, "{f:?} {m}: {bent} {still}");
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
        let make = || -> Vec<Wind> { (0..7).map(|i| { let mut w = crate::zeroed::<Wind>(); w.init(kinds[i % 3], rate); w.rng = plucked_string_core::math::Rng::new(77 + i as u64); w.vibrato = [0.0, 0.5][i / 2 % 2]; w.airy = [1.0, 2.3, 7.0][i % 3]; *w }).collect() };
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
    // The same for notes, slurs, ends and bends in any order. The uppermost modes of a high note are beyond what the rate can hold, and a bend
    // downwards as soon as the tube has its new length must not bring them back in one way and not in the other.
    let mut cases = cases;
    cases.push((48_000.0, [Kind::Recorder, Kind::Shakuhachi, Kind::Flute], 76)); cases.push((65_000.0, [Kind::StoppedPipe, Kind::Shakuhachi, Kind::Recorder], 76));
    each(&cases, |&(rate, kinds, key)| for seed in 0..6 {
        let make = || -> Vec<Wind> { (0..8).map(|i| { let mut w = crate::zeroed::<Wind>(); w.init(kinds[i % 3], rate); w.rng = plucked_string_core::math::Rng::new(77 + i as u64); *w }).collect() };
        let (mut alone, mut side, mut r) = (make(), make(), plucked_string_core::math::Rng::new(seed));
        let mut any = |n: u32| r.next_u32() % n;
        let (who, mut out): (Vec<u8>, _) = ((0..8).collect(), vec![[0.0f32; 32]; 8]);
        for block in 0..1200 {
            for i in 0..8 {
                let (what, note, loud, slur) = (any(24), learnt(kinds[i % 3], if any(2) == 0 { key - 12 + any(25) as i32 } else { 100 + any(20) as i32 } as f64, rate).unwrap(), 0.2 + 0.1 * any(9) as f64, any(2) == 0);
                let by = 0.5 + 0.05 * any(13) as f64;
                for w in [&mut alone[i], &mut side[i]] { match what { 0 => w.note(&note, loud, slur), 1 => w.off(), 2..=8 => { w.lead(loud, by, 32); } _ => {} } }
            }
            let n = 1 + any(32) as usize;
            four::play(&mut side, &who, n, &mut out);
            for (i, w) in alone.iter_mut().enumerate() { for (k, y) in out[i][..n].iter().enumerate() { let x = w.next(); assert_eq!(x.to_bits(), y.to_bits(), "{:?} {rate} seed {seed} block {block} sample {k}: {x} {y}", kinds[i % 3]); } }
        }
    });
}
