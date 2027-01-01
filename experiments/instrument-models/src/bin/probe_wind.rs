use instrument_models::{measure::*, wind::*};
fn main() { let a: Vec<String> = std::env::args().collect(); let k = parse(&a[1]);
    let ns: Vec<i32> = a[2].split(',').map(|n| n.parse().unwrap()).collect(); let mut w = Wind::new(k, 48000.0); w.learn(&ns);
    for n in a[2].split(',').map(|n| n.parse::<i32>().unwrap()) { print!("{n:4} "); let mut info = String::new();
        for v in [0.2, 0.6, 1.0] { w.note(n, v, false); info = w.info();
            let x: Vec<f32> = (0..36000).map(|_| w.next()).collect(); print!("{}", cell(n as f64, &x, 48000.0)); w.off(); for _ in 0..7000 { w.next(); } } println!(" {}", info); } }
