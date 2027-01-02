//! Full physical models of the instruments that the synthesizer only sketches today. `examples/audition.rs` plays them next to today's sounds,
//! `load.mjs` measures their load as WebAssembly, the programs in `src/bin` measure pitch, onset and level.
pub mod measure;
pub use soraoto_synth_instruments::{Family, Player, bars, free, half, hands, plucked, same, strings, violin, voice};
/// The winds with players who practise, for instruments and notes that are not in the table of the product yet.
pub mod wind { pub use soraoto_synth_instruments::{kinds::*, practise::{parse, remember, FRESH, Player as Wind}, wind::{four, Learnt, Wind as Alone}}; }

use core::ptr::{addr_of, addr_of_mut};
use soraoto_synth_acoustic_guitar::{AcousticGuitar, PARAMS};
enum One { Bowed(Box<violin::Violin>), Wind(wind::Wind), Reeds(free::Reeds), Bar(bars::Bar), Plucked(Box<plucked::Plucked>), Sung(voice::Singers), Guitar(Box<AcousticGuitar>, [[f32; 128]; 2], usize, Option<u32>), Product(Box<Player>, [[f32; 128]; 2], usize, Option<([f32; 4], u32)>) }
static mut ONE: Option<Box<One>> = None;

/// One voice that holds a note, for `load.mjs`.
#[no_mangle]
pub extern "C" fn setup(which: u32) {
    let r = 48_000.0;
    let bowed = |section| { let mut v = violin::Violin::new(r, section); v.play(1, 69.0, 0.7, violin::Stroke::Detache); One::Bowed(v) };
    let wind = |k, n| { let mut w = wind::Wind::new(k, r); w.note(n, 0.7, false); One::Wind(w) };
    let one = match which {
        0 => bowed(false), 1 => bowed(true),
        2 => wind(wind::Kind::Clarinet, 58), 3 => wind(wind::Kind::Flute, 69), 4 => wind(wind::Kind::Trumpet, 62), 5 => wind(wind::Kind::Pipe, 60),
        6 => { let mut v = free::Reeds::new(r as f32, false); v.note(60.0, 0.7, [(0.0, 1.0); 4]); One::Reeds(v) }
        7 => { let mut b = bars::Bar::new(bars::Kind::Vibraphone, r as f32); b.note(65.0, 0.7); One::Bar(b) }
        8 => { let mut p = plucked::Plucked::new(plucked::Kind::Harp, r as f32); p.note(1, 60.0, 0.7); One::Plucked(p) }
        9 => { let mut p = plucked::Plucked::new(plucked::Kind::Harp, r as f32); for i in 0..6 { p.note(i, 48.0 + 5.0 * i as f32, 0.7); } One::Plucked(p) }
        10 => { let mut p = plucked::Plucked::new(plucked::Kind::Sitar, r as f32); p.note(1, 61.0, 0.7); One::Plucked(p) }
        // The acoustic guitar of the plugin with six strings and the settings that `give` was told, to compare with.
        12 | 99 => {
            let mut g = soraoto_synth_instruments::zeroed::<AcousticGuitar>(); g.init(r as f32); g.set(unsafe { &*addr_of!(GIVEN) });
            for (i, pitch) in [40.0, 47.0, 52.0, 56.0, 59.0, 64.0].into_iter().enumerate() { g.note_on(i as u64 + 1, pitch, 0.7, 0, 0); }
            One::Guitar(g, [[0.0; 128]; 2], 128, (which == 99).then_some(0))
        }
        13 => wind(wind::Kind::Trombone, 50),
        // In the middle of a slur, for `same.mjs`.
        14 | 15 => { let (kind, from, to) = if which == 14 { (wind::Kind::Horn, 50, 55) } else { (wind::Kind::Clarinet, 58, 65) }; let mut w = wind::Wind::new(kind, r); w.note(from, 0.7, false); for _ in 0..9600 { w.next(); } w.note(to, 0.7, true); One::Wind(w) }
        // An instrument of the product with a chord of six keys, as the plugin plays it: all models, family after family. From 200 on all
        // expressions of all notes and all settings keep moving.
        100.. => {
            let (mut n, mut f) = (which as usize % 100, 0); while n >= Family::ALL[f].models() { n -= Family::ALL[f].models(); f += 1; }
            let family = Family::ALL[f]; let mut settings = [n as f32, 0.5, 0.5, 0.5]; if family == Family::PipeOrgan { settings = [1.0, 0.6, 0.3, 0.9]; }
            let mut p = soraoto_synth_instruments::zeroed::<Player>(); p.select(family, &settings, r as f32);
            let low = match (family, n) { (Family::SoloStrings, 3) | (Family::OrchestralBrass, 3) => 31.0, (Family::SoloStrings, 2) | (Family::Woodwind, 2) | (Family::OrchestralBrass, 1 | 2) => 43.0, (Family::Woodwind, 6 | 7) | (Family::ChromaticPercussion, 3) => 74.0, _ => 55.0 };
            for (i, step) in [0.0, 4.0, 7.0, 12.0, 16.0, 19.0].into_iter().enumerate() { p.note_on(i as u64 + 1, low + step, 0.7, 0); }
            One::Product(p, [[0.0; 128]; 2], 128, (which >= 200).then_some((settings, 0)))
        }
        _ => { let mut s = voice::Singers::new(r as f32, true, 4); s.note(60.0, 0.7, 0.0, false); One::Sung(s) }
    };
    unsafe { *addr_of_mut!(ONE) = Some(Box::new(one)) };
}

#[no_mangle]
pub extern "C" fn run(blocks: u32) -> f32 {
    let mut sum = 0.0;
    for _ in 0..blocks * 128 { sum += next(); }
    sum
}

/// The next step of a player who never rests: bend, pressure and volume of six notes.
fn express(t: u32, mut to: impl FnMut(u64, u32, f32)) {
    for id in 1..=6 { to(id, 1, 0.5 * swing(t, 5.0 + 0.1 * id as f32)); to(id, 2, 0.5 + 0.4 * swing(t, 3.0)); to(id, 4, 0.8 + 0.2 * swing(t, 2.0)); }
}
fn swing(t: u32, hz: f32) -> f32 { (t as f32 * 128.0 / 48_000.0 * hz * std::f32::consts::TAU).sin() }

static mut GIVEN: [f32; PARAMS] = [0.0; PARAMS];
/// Setting `i` of the guitar, before it is set up.
#[no_mangle]
pub extern "C" fn give(i: usize, value: f32) { unsafe { (*addr_of_mut!(GIVEN))[i] = value; } }

fn next() -> f32 {
    let one = unsafe { (*addr_of_mut!(ONE)).as_mut().unwrap() };
    match &mut **one { One::Bowed(v) => v.next()[0], One::Wind(v) => v.next(), One::Reeds(v) => v.next(), One::Bar(v) => v.next(), One::Plucked(v) => v.next()[0], One::Sung(v) => v.next()[0],
        One::Product(p, out, at, moving) => { if *at == 128 { if let Some((settings, t)) = moving {
                *t += 1; express(*t, |id, what, x| p.express(id, what, x));
                // The first setting is the instrument.
                let mut now = *settings; for s in &mut now[1..] { *s *= 1.0 + 0.3 * swing(*t, 1.0); } p.set(&now, false);
            } let [l, r] = out; p.process(l, r); *at = 0; } *at += 1; out[0][*at - 1] + out[1][*at - 1] }
        One::Guitar(g, out, at, moving) => { if *at == 128 { if let Some(t) = moving { *t += 1; express(*t, |id, what, x| g.express(id, what, x)); } let [l, r] = out; g.process(l, r); *at = 0; } *at += 1; out[0][*at - 1] } }
}

/// A number that differs if any bit of the next samples does, for `same.mjs`.
#[no_mangle]
pub extern "C" fn bits(blocks: u32) -> u32 {
    (0..blocks * 128).fold(0x811c_9dc5, |h, _| (h ^ next().to_bits()).wrapping_mul(0x0100_0193))
}
