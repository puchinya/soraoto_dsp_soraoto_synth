//! `cargo run --release -p noise-audit -- [--check] [file.wav ...]`: the noise audit of rendered WAV files (16 bit), without names all
//! of `samples_out`. With `--check` it ends with 1 on any warning. What it measures and its limits stand in `lib.rs`.
use std::{path::PathBuf, process::exit, sync::atomic::{AtomicUsize, Ordering}, sync::Mutex};

fn main() {
    let mut strict = false;
    let mut files: Vec<PathBuf> = std::env::args().skip(1).filter(|a| { strict |= a == "--check"; a != "--check" }).map(PathBuf::from).collect();
    if files.is_empty() {
        let folder = std::fs::read_dir("samples_out").unwrap_or_else(|e| { eprintln!("samples_out: {e}"); exit(2) });
        files = folder.map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
        files.sort();
    }
    let (next, answers) = (AtomicUsize::new(0), Mutex::new(vec![None; files.len()]));
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2).max(1)).min(files.len().max(1));
    std::thread::scope(|s| for _ in 0..cores { s.spawn(|| while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
        let at = files.iter().position(|f| std::ptr::eq(f, file)).unwrap();
        let answer = noise_audit::audit_file(file);
        answers.lock().unwrap()[at] = Some(answer);
    }); });
    let (mut clean, mut unread) = (true, false);
    for (file, answer) in files.iter().zip(answers.into_inner().unwrap()) {
        match answer.expect("every file is audited") {
            Ok((good, text)) => { clean &= good; print!("{text}"); }
            Err(why) => { unread = true; eprintln!("{}: {why}", file.display()); }
        }
    }
    exit(if unread { 2 } else if strict && !clean { 1 } else { 0 });
}
