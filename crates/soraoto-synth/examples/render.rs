//! Plays presets natively, writes them to `samples_out/` and prints how loud they are.
//!
//! `cargo run --release -p soraoto-synth --example render -- [--quiet] [preset ...]`: all presets without a name.
//! `--quiet` writes no files.
use soraoto_plugin_sdk::{testing::Rig, Event, Plugin};
use soraoto_synth::SoraotoSynth;
use std::{fs, io::Write};

const RATE: usize = 48000;
const OUT: u32 = 2;
/// How loud every preset should be, in LUFS.
const TARGET: f64 = -27.0;
/// Names of the presets, in the order of the metadata.
const PRESETS: &str = include_str!("../../../metadata/presets.json");

const BASS: [&str; 14] = ["acid_bass", "acoustic_bass", "contrabass", "finger_bass", "fretless_bass", "picked_bass", "pluck_bass", "reese_bass", "round_bass", "slap_bass", "sub_bass", "synth_bass", "tuba", "upright_bass"];
const HIGH: [&str; 3] = ["glockenspiel", "piccolo", "xylophone"];

/// Four notes of a second each, a little apart: the same as the sound tests of soraotoDSL play.
fn notes(preset: &str) -> [f32; 4] {
    if BASS.contains(&preset) { [28.0, 33.0, 38.0, 43.0] } else if HIGH.contains(&preset) { [79.0, 84.0, 91.0, 96.0] } else { [55.0, 60.0, 67.0, 72.0] }
}

fn play(id: u32, notes: [f32; 4]) -> [Vec<f32>; 2] {
    let mut rig = Rig::<SoraotoSynth>::new(RATE as f32).preset(id);
    let mut out = [Vec::new(), Vec::new()];
    let mut run = |rig: &mut Rig<SoraotoSynth>, frames: usize| {
        let nothing = [vec![0.0; frames], vec![0.0; frames]];
        for (all, part) in out.iter_mut().zip(rig.run(&[(1, &nothing)], OUT)) {
            all.extend(part);
        }
    };
    for (i, pitch) in notes.into_iter().enumerate() {
        rig.plugin.event(Event::NoteOn { id: i as u64 + 1, pitch, velocity: 0.7, channel: 0xffff, articulation: 0, length: 0 });
        run(&mut rig, RATE);
        rig.plugin.event(Event::NoteOff { id: i as u64 + 1, velocity: 0.0 });
        run(&mut rig, RATE / 2);
    }
    out
}

/// One second-order filter over a whole sound.
fn filter(x: &[f64], [b0, b1, b2, a1, a2]: [f64; 5]) -> Vec<f64> {
    let (mut s1, mut s2) = (0.0, 0.0);
    x.iter().map(|x| {
        let y = b0 * x + s1;
        (s1, s2) = (b1 * x - a1 * y + s2, b2 * x - a2 * y);
        y
    }).collect()
}

/// Mean over the notes of the loudest 400 ms of each, after ITU-R BS.1770 at 48 kHz.
fn loudness(sound: &[Vec<f32>; 2]) -> f64 {
    const SHELF: [f64; 5] = [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585];
    const PASS: [f64; 5] = [1.0, -2.0, 1.0, -1.99004745483398, 0.99007225036621];
    let power: Vec<Vec<f64>> = sound.iter().map(|c| {
        let c: Vec<f64> = c.iter().map(|x| *x as f64).collect();
        filter(&filter(&c, SHELF), PASS).chunks(RATE / 10).map(|b| b.iter().map(|x| x * x).sum()).collect()
    }).collect();
    let block = |i: usize| power.iter().map(|c| c[i..i + 4].iter().sum::<f64>()).sum::<f64>() / (0.4 * RATE as f64);
    let note = |n: usize| 10.0 * (15 * n..15 * n + 12).filter(|i| i + 4 <= power[0].len()).map(block).fold(1e-12, f64::max).log10() - 0.691;
    (0..4).map(note).sum::<f64>() / 4.0
}

fn write(name: &str, sound: &[Vec<f32>; 2]) -> std::io::Result<()> {
    fs::create_dir_all("samples_out")?;
    let mut data = Vec::new();
    for (l, r) in sound[0].iter().zip(&sound[1]) {
        for x in [l, r] {
            data.extend(((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
    }
    let mut f = fs::File::create(format!("samples_out/{name}.wav"))?;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data.len() as u32).to_le_bytes())?;
    f.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
    f.write_all(&(RATE as u32).to_le_bytes())?;
    f.write_all(&(RATE as u32 * 4).to_le_bytes())?;
    f.write_all(b"\x04\0\x10\0data")?;
    f.write_all(&(data.len() as u32).to_le_bytes())?;
    f.write_all(&data)
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let quiet = args.iter().any(|a| a == "--quiet");
    let wanted: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let presets: serde_json::Map<String, serde_json::Value> = serde_json::from_str(PRESETS)?;
    for (name, preset) in &presets {
        if !wanted.is_empty() && !wanted.contains(&name) {
            continue;
        }
        let sound = play(preset["id"].as_u64().expect("id") as u32, notes(name));
        let peak = sound.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
        let loud = loudness(&sound);
        let mark = if (loud - TARGET).abs() > 1.5 { "  <- not as loud as the others" } else { "" };
        println!("{name:32} {loud:6.1} LUFS  peak {:6.1} dBFS{mark}", 20.0 * peak.max(1e-9).log10());
        if !quiet {
            write(name, &sound)?;
        }
    }
    Ok(())
}
