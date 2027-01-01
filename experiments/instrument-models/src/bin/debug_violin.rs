use instrument_models::violin::*;
fn main() {
    let mut v = Violin::of(Kind::Violin, 48000.0, false);
    v.note(1, 69.0, 0.6);
    for i in 0..48000 { let o = v.next(); if i % 4000 < 14 && i / 4000 % 3 == 1 { println!("{i} slip {:?} out {:?} {}", v.strings.slip, o, v.debug()); } }
}
