//! Writes the tubes of the winds, from their shapes, and what was practised on them (`winds.txt`) as Rust.
#[path = "src/kinds.rs"]
#[allow(dead_code)]
mod kinds;
#[path = "src/same.rs"]
mod same;
#[path = "src/tube.rs"]
mod tube;
use std::{env, fmt::Write, fs, path::Path};

fn main() {
    for f in ["winds.txt", "src/kinds.rs", "src/same.rs", "src/tube.rs"] { println!("cargo:rerun-if-changed={f}"); }
    // Instrument, rate, key, and the numbers as their bits.
    let text = fs::read_to_string("winds.txt").expect("winds.txt");
    let rows: Vec<(&str, u32, i32, Vec<u64>)> = text.lines().filter(|l| !l.starts_with('#')).map(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        (w[0], w[1].parse().unwrap(), w[2].parse().unwrap(), w[3..].iter().map(|x| u64::from_str_radix(x, 16).unwrap()).collect())
    }).collect();
    let (mut ranges, mut tubes, mut skills, mut from) = (String::new(), String::new(), [String::new(), String::new()], 0);
    for kind in kinds::Kind::ALL {
        let (name, rates) = (format!("{kind:?}"), kind.rates());
        let keys = |rate: u32| { let mut k: Vec<i32> = rows.iter().filter(|r| r.0 == name && r.1 == rate).map(|r| r.2).collect(); k.sort(); k };
        let notes = keys(rates[0]);
        assert!(notes == keys(rates[1]) && notes.windows(2).all(|w| w[1] == w[0] + 1), "{name}: a key is missing or there twice");
        writeln!(ranges, "({}, {from}, {}),", notes.first().unwrap_or(&0), notes.len()).unwrap();
        from += notes.len();
        for midi in notes {
            let (modes, at) = tube::tube(kind, midi as f64);
            let all: Vec<[f64; 4]> = (0..kinds::MODES).map(|i| modes.get(i).map_or([0.0; 4], |m| [m.hz, m.q, m.peak, m.out])).collect();
            writeln!(tubes, "Tube {{ at: {at}, modes: {all:?} }},").unwrap();
            for (out, rate) in skills.iter_mut().zip(rates) {
                let n = &rows.iter().find(|r| (r.0, r.1, r.2) == (&name, rate, midi)).unwrap().3;
                let (d, f) = (|i: usize| f64::from_bits(n[i]), |i: usize| f32::from_bits(n[i] as u32));
                writeln!(out, "Skill {{ ratio: {:?}, level: {:?}, lips: {:?}, low: {:?}, high: {:?}, crest: {:?}, bent: {:?} }},", [d(0), d(1), d(2)], f(3), f(4), f(5), f(6), [f(7), f(8)], [f(9), f(10), f(11), f(12)]).unwrap();
            }
        }
    }
    let [a, b] = skills;
    let out = format!("/// The lowest key of each instrument, where its keys begin, and how many there are.\nstatic RANGES: [(i32, usize, usize); {}] = [\n{ranges}];\nstatic TUBES: [Tube; {from}] = [\n{tubes}];\n/// For each of `Kind::rates`.\nstatic SKILLS: [[Skill; {from}]; 2] = [[\n{a}], [\n{b}]];\n", kinds::Kind::ALL.len());
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("winds.rs"), out).unwrap();
}
