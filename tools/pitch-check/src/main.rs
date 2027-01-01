//! Checks the pitch of every note of rendered files: `cargo run --release -p pitch-check -- song.json ...`. Each JSON file names a WAV
//! file (16 bit) beside it and its notes in seconds: {"wav": "a.wav", "struck": false, "notes": [[start, length, midi], ...]}.
//! `struck` is for sounds that die away, `"rings": true` for those that nothing stops: of them only a note before all others is alone. In a
//! `"section": true` no note is one pitch: its players are judged one by one elsewhere.
//! Ends with 1 if a note fails. Notes that sound together with others are counted as not checked.
use pitch_check::{judge, judge_struck, rms};
use std::{fs, path::Path};
fn wav(path: &Path) -> (f64, Vec<f32>) {
    let d = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(d.len() > 44 && &d[..4] == b"RIFF" && &d[8..12] == b"WAVE", "{}: not a WAV file", path.display());
    let u16_at = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize; let u32_at = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize;
    let (mut at, mut form) = (12, (0, 0.0));
    while at + 8 <= d.len() {
        let (name, size) = (&d[at..at + 4], u32_at(at + 4)); let body = at + 8;
        if name == b"fmt " { assert!(u16_at(body) == 1 && u16_at(body + 14) == 16, "{}: only 16 bit PCM", path.display()); form = (u16_at(body + 2), u32_at(body + 4) as f64); }
        if name == b"data" { let end = (body + size).min(d.len()); return (form.1, d[body..end].chunks_exact(2 * form.0).map(|f| f.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).sum::<f32>() / form.0 as f32).collect()); }
        at = body + size + size % 2;
    }
    panic!("{}: no sound in it", path.display())
}
fn main() {
    let (mut failed, mut passed, mut skipped) = (0, 0, 0);
    for arg in std::env::args().skip(1) {
        let path = Path::new(&arg); let song: serde_json::Value = serde_json::from_str(&fs::read_to_string(path).unwrap_or_else(|e| panic!("{arg}: {e}"))).unwrap();
        let (rate, x) = wav(&path.with_file_name(song["wav"].as_str().expect("wav")));
        let notes: Vec<[f64; 3]> = song["notes"].as_array().expect("notes").iter().map(|n| std::array::from_fn(|i| n[i].as_f64().expect("a number"))).collect();
        let (mut bad, mut good, mut left) = (vec![], 0, 0);
        for (i, [at, long, midi]) in notes.iter().enumerate() {
            // Less than 80 ms or eight periods after the attack is a knock more than a pitch: not checked, and counted as such.
            // The start of a note is not judged: an attack has no pitch yet, and the room still holds the note before.
            let (from, to) = (at + (0.3 * long).min(0.15).max(0.06), at + long);
            if song["section"] == true || song["rings"] == true && notes.iter().enumerate().any(|(k, n)| k != i && n[0] < to) || notes.iter().enumerate().any(|(k, n)| k != i && n[0] < to - 1e-4 && n[0] + n[1] > at + 1e-4) || to - from < (8.0 / pitch_check::hz(*midi)).max(0.08) { left += 1; continue; }
            let part = &x[((from * rate) as usize).min(x.len())..((to * rate) as usize).min(x.len())];
            let v = if song["struck"] == true { judge_struck(&x[((at * rate) as usize).min(x.len())..((to * rate) as usize).min(x.len())], rate, *midi) } else { judge(part, rate, *midi) };
            match v.fault { None => good += 1, Some(f) => bad.push(format!("     {at:6.2}s note {midi:3}: {f} ({:+.0} cents, periodic {:.2}, {:.0}% of the note, {:.0} dB)", v.cents, v.periodic, 100.0 * v.share, 20.0 * rms(part).max(1e-9).log10())) }
        }
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        println!("{} {name}: {good} right, {} wrong, {left} not checked", if !bad.is_empty() { "FAIL" } else if good == 0 { "NOT RUN" } else { "PASS" }, bad.len());
        for b in &bad { println!("{b}"); }
        (failed, passed, skipped) = (failed + bad.len(), passed + good, skipped + left);
    }
    println!("{passed} right, {failed} wrong, {skipped} not checked");
    if failed > 0 || passed == 0 { std::process::exit(1); }
}
