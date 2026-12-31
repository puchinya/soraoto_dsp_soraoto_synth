use super::*;
use crate::hand::shape;
use plucked_string_core::{instrument::Fretboard, strum::StrumParams};

const RATE: f32 = 48000.0;

fn zeroed() -> Box<Fretted> {
    // SAFETY: that is what `Zeroed` promises.
    unsafe { Box::<Fretted>::new_zeroed().assume_init() }
}

fn with(kind: Kind) -> Box<Fretted> {
    let mut x = zeroed();
    x.select(kind, RATE);
    let first: Vec<f32> = (2..=kind.params() as u32).map(|id| kind.range(id).unwrap().2).collect();
    x.set(&first, StrumParams::default_const(), false);
    x
}

fn run(x: &mut Fretted, frames: usize) -> Vec<f32> {
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    for (l, r) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
        x.process(l, r);
    }
    assert!(l.iter().chain(&r).all(|v| v.is_finite()));
    l
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn zeroed_memory_is_silent() {
    let mut x = zeroed();
    x.note_off(1, 0.5);
    x.reset();
    assert!(x.silent() && peak(&run(&mut x, 256)) == 0.0);
}

#[test]
fn the_numbers_of_the_parameters_are_right() {
    for kind in Kind::ALL {
        assert!(kind.params() <= MOST_PARAMS && kind.range(kind.params() as u32).is_some(), "{kind:?}");
        assert!(kind.range(kind.params() as u32 + 1).is_none(), "{kind:?}");
    }
}

#[test]
fn every_instrument_sounds_ends_and_repeats() {
    let mut x = zeroed();
    for kind in Kind::ALL {
        // In the place where the one before was.
        x.select(kind, RATE);
        let first: Vec<f32> = (2..=kind.params() as u32).map(|id| kind.range(id).unwrap().2).collect();
        x.set(&first, StrumParams::default_const(), false);
        let play = |x: &mut Fretted| {
            x.note_on(1, 60.0, 0.8, 0, 0);
            assert!(!x.silent());
            let sound = run(x, 9600);
            x.note_off(1, 0.5);
            assert!((0..15).any(|_| { run(x, 48000); x.silent() }), "{kind:?} does not end");
            sound
        };
        let one = play(&mut x);
        assert!((0.01..1.0).contains(&peak(&one)), "{kind:?}: {}", peak(&one));
        x.reset();
        assert!(one == play(&mut x), "{kind:?}");
    }
}

#[test]
fn a_chord_is_a_stroke_in_the_direction_it_is_written() {
    let chord = [48.0, 52.0, 55.0, 60.0, 64.0];
    let start = |notes: &[f32]| {
        let mut x = with(Kind::ElectricGuitar);
        for (i, n) in notes.iter().enumerate() {
            x.note_on(i as u64 + 1, *n, 0.8, 0, 0);
        }
        // Long before the last string is met.
        x.process(&mut [0.0; 32], &mut [0.0; 32]);
        let lowest = 1 + notes.iter().position(|n| *n == 48.0).unwrap() as u64;
        let at_once = x.with(|x, _| x.string_of(lowest).is_some()).unwrap();
        let waits = !x.hand.idle();
        run(&mut x, 9600);
        (at_once, waits, x.hand.idle())
    };
    assert_eq!(start(&chord), (true, true, true));
    assert_eq!(start(&[64.0, 60.0, 55.0, 52.0, 48.0]), (false, true, true));
}

#[test]
fn a_bass_plays_its_notes_together() {
    let mut x = with(Kind::ElectricBass);
    [28.0, 35.0, 40.0].iter().enumerate().for_each(|(i, n)| x.note_on(i as u64 + 1, *n, 0.8, 0, 0));
    x.process(&mut [0.0; 32], &mut [0.0; 32]);
    assert!(x.hand.idle());
}

#[test]
fn chords_get_the_shapes_that_hands_know() {
    let guitar = Fretboard::new(&[64.0, 59.0, 55.0, 50.0, 45.0, 40.0], |_| 22);
    // C major, open.
    assert_eq!(shape(&guitar, &[64.0, 60.0, 55.0, 52.0, 48.0]).map(|s| [s[0], s[1], s[2], s[3], s[4]]), Some([0, 1, 2, 3, 4]));
    // The same on a ukulele, whose fourth string is higher than the two before it: 0003.
    let ukulele = Fretboard::new(&[69.0, 64.0, 60.0, 67.0], |_| 18);
    assert_eq!(shape(&ukulele, &[72.0, 67.0, 64.0, 60.0]).map(|s| [s[0], s[1], s[2], s[3]]), Some([0, 3, 1, 2]));
    // Two notes too close for two strings.
    assert_eq!(shape(&ukulele, &[62.0, 61.0, 60.0]), None);
}

#[test]
fn a_hammer_stays_on_the_string() {
    let mut x = with(Kind::ElectricGuitar);
    x.note_on(1, 57.0, 0.8, 0, 0);
    run(&mut x, 4800);
    let string = x.with(|x, _| x.string_of(1)).unwrap();
    x.note_on(2, 59.0, 0.8, 2, 0);
    run(&mut x, 480);
    assert!(string.is_some() && x.with(|x, _| x.string_of(2)).unwrap() == string);
}

#[test]
fn a_note_off_reaches_a_note_that_waits() {
    let mut x = with(Kind::Ukulele);
    [60.0, 64.0, 67.0, 72.0].iter().enumerate().for_each(|(i, n)| x.note_on(i as u64 + 1, *n, 0.8, 0, 0));
    (1..5).for_each(|id| x.note_off(id, 0.5));
    assert!((0..10).any(|_| { run(&mut x, 48000); x.silent() }));
}

#[test]
fn slapping_changes_plain_notes_of_the_bass() {
    let play = |slap| {
        let mut x = with(Kind::ElectricBass);
        x.set(&[], StrumParams::default_const(), slap);
        x.note_on(1, 28.0, 0.8, 0, 0);
        run(&mut x, 9600)
    };
    assert!(play(true) != play(false));
}

#[test]
fn a_timbre_counts_for_its_note_only() {
    let play = |timbre: bool| {
        let mut x = with(Kind::Banjo);
        x.note_on(1, 62.0, 0.8, 0, 0);
        if timbre {
            x.express(1, 3, 1.0);
        }
        let first = run(&mut x, 48000);
        x.with(|x, _| x.reset());
        x.note_on(2, 62.0, 0.8, 0, 0);
        (first, peak(&run(&mut x, 9600)))
    };
    let (a, b) = (play(false), play(true));
    assert!(a.0 != b.0 && (a.1 - b.1).abs() < 0.2 * a.1, "{} {}", a.1, b.1);
}
