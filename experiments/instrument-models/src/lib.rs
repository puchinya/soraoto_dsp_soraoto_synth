//! Full physical models of the instruments that the synthesizer only sketches today. `examples/audition.rs` plays them next to today's sounds,
//! `load.mjs` measures their load as WebAssembly, the programs in `src/bin` measure pitch, onset and level.
pub mod bars;
pub mod bore;
pub mod free;
pub mod measure;
pub mod plucked;
pub mod strings;
pub mod violin;
pub mod voice;
pub mod wind;

use core::ptr::addr_of_mut;
enum One { Bowed(violin::Violin), Wind(wind::Wind), Reeds(free::Reeds), Bar(bars::Bar), Plucked(plucked::Plucked), Sung(voice::Singers) }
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
        _ => { let mut s = voice::Singers::new(r as f32, true, 4); s.note(60.0, 0.7, 0.0, false); One::Sung(s) }
    };
    unsafe { *addr_of_mut!(ONE) = Some(Box::new(one)) };
}

#[no_mangle]
pub extern "C" fn run(blocks: u32) -> f32 {
    let one = unsafe { (*addr_of_mut!(ONE)).as_mut().unwrap() };
    let mut sum = 0.0;
    for _ in 0..blocks * 128 {
        sum += match &mut **one { One::Bowed(v) => v.next()[0], One::Wind(v) => v.next(), One::Reeds(v) => v.next(), One::Bar(v) => v.next(), One::Plucked(v) => v.next()[0], One::Sung(v) => v.next()[0] };
    }
    sum
}
