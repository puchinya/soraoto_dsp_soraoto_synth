//! The noise audit of a rendered sound:
//!   1. Hard clipping (|x| >= 0.995)
//!   2. Saturation near the ceiling (|x| > 0.85)
//!   3. DC offset (|mean| > 0.001)
//!   4. Subsonic rumble (below 35 Hz, relative to the RMS)
//!   5. Aliasing and sizzle (above 10 kHz, relative to the RMS)
//!   6. Sharp clicks, left/right and side (third difference)
//!   7. Clicks in the sustain (third difference, and its peak over its RMS)
//!   8. Bursts of buzz or squeak (above 3 kHz)
//!   9. Lasting buzz in the sustain (second difference), phase, and the floor of the tail
//!  10. Steps: a moment in a held sound that is far sharper than everything 40 ms around it
//! Below each file it lists when a warning happens, how strong it is there, and, if the notes lie beside the file as JSON
//! ({"struck": false, "notes": [[start, length, midi], ...]}), which note it belongs to.
use std::{f64::consts::{FRAC_1_SQRT_2, TAU}, fmt::Write, path::Path};

/// Sharper than the median around it by this factor …
const STEP_TIMES: f64 = 20.0;
/// … and not smaller than this (third difference).
const STEP_LEAST: f64 = 0.02;

/// The notes of a file: start and length in seconds, MIDI number.
pub struct Score { pub struck: bool, pub notes: Vec<[f64; 3]> }

fn read_score(path: &Path) -> Result<Option<Score>, String> {
    let path = path.with_extension("json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let wrong = || format!("{}: not a score", path.display());
    let song: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let notes = song["notes"].as_array().ok_or_else(wrong)?.iter().map(|n| Some([n[0].as_f64()?, n[1].as_f64()?, n[2].as_f64()?])).collect::<Option<_>>().ok_or_else(wrong)?;
    Ok(Some(Score { struck: song["struck"].as_bool().unwrap_or(false), notes }))
}

/// The rate and the two channels of a WAV file of 16 bit; one channel stands for both.
fn read_wav(path: &Path) -> Result<(f64, Vec<f64>, Vec<f64>), String> {
    let d = std::fs::read(path).map_err(|e| e.to_string())?;
    if d.len() < 12 || &d[..4] != b"RIFF" || &d[8..12] != b"WAVE" { return Err("not a WAV file".into()); }
    let (mut at, mut form) = (12, None);
    while at + 8 <= d.len() {
        let size = u32::from_le_bytes(d[at + 4..at + 8].try_into().unwrap()) as usize;
        if at + 8 + size > d.len() { return Err("the file is cut off".into()); }
        let body = &d[at + 8..at + 8 + size];
        let u16_at = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]) as usize;
        match &d[at..at + 4] {
            b"fmt " if body.len() >= 16 => {
                if u16_at(0) != 1 || u16_at(14) != 16 || !(1..=2).contains(&u16_at(2)) { return Err("only 16 bit PCM with one or two channels".into()); }
                form = Some((u16_at(2), u32::from_le_bytes(body[4..8].try_into().unwrap()) as f64));
            }
            b"data" => {
                let (channels, rate) = form.ok_or("no format before the sound")?;
                let one = |c: usize| body.chunks_exact(2 * channels).map(|f| i16::from_le_bytes([f[2 * c], f[2 * c + 1]]) as f64 / 32768.0).collect::<Vec<_>>();
                return Ok((rate, one(0), one(channels - 1)));
            }
            _ => {}
        }
        at += 8 + size + size % 2;
    }
    Err("no sound in it".into())
}

/// A Butterworth filter of the second order.
struct Filter { b: [f64; 3], a: [f64; 2], x: [f64; 2], y: [f64; 2] }

impl Filter {
    fn new(rate: f64, hz: f64, high: bool) -> Self {
        let w = TAU * hz / rate;
        let (a, c) = (w.sin() / (2.0 * FRAC_1_SQRT_2), w.cos());
        let (outer, middle) = if high { ((1.0 + c) * 0.5, -(1.0 + c)) } else { ((1.0 - c) * 0.5, 1.0 - c) };
        let a0 = 1.0 + a;
        Self { b: [outer / a0, middle / a0, outer / a0], a: [-2.0 * c / a0, (1.0 - a) / a0], x: [0.0; 2], y: [0.0; 2] }
    }

    fn next(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

fn db(x: f64) -> f64 { 20.0 * x.max(1e-12).log10() }

fn third(x: &[f64], i: usize) -> f64 { (x[i] - 3.0 * x[i - 1] + 3.0 * x[i - 2] - x[i - 3]).abs() }

/// Six significant digits without zeros at the end.
fn short(x: f64) -> String {
    let digits = (5 - x.abs().log10().floor() as i32).max(0) as usize;
    let text = format!("{x:.digits$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

/// Time, third difference and how many times the median around it, of single sharp moments in blocks of 5 ms.
fn steps(l: &[f64], r: &[f64], rate: f64) -> Vec<[f64; 3]> {
    let size = ((rate * 0.005) as usize).max(1);
    let mut d3 = vec![0.0f64; l.len() / size + 1];
    for x in [l, r] { for i in 3..x.len() { d3[i / size] = d3[i / size].max(third(x, i)); } }
    let mut found = vec![];
    for b in 8..d3.len().saturating_sub(9) {
        if d3[b] < STEP_LEAST || d3[b - 3..b + 4].iter().any(|v| *v > d3[b]) { continue; }
        let mut near = [&d3[b - 8..b - 1], &d3[b + 2..b + 9]].concat();
        near.sort_by(f64::total_cmp);
        let times = d3[b] / near[near.len() / 2].max(1e-6);
        if times > STEP_TIMES { found.push([(b * size) as f64 / rate, d3[b], times]); }
    }
    found
}

/// What happens in the score at the time `t`, and the same with its note.
fn place(score: Option<&Score>, t: f64) -> (&'static str, String) {
    let notes = score.map_or(&[][..], |s| &s.notes);
    let events = notes.iter().flat_map(|[a, d, m]| [(*a, true, *m), (a + d, false, *m)]).filter(|e| e.0 <= t + 0.005);
    let Some((at, start, midi)) = events.max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.total_cmp(&b.2))) else { return ("no note", String::new()) };
    let after = 1000.0 * (t - at);
    let what = match (after > 40.0, start) {
        (true, true) => "in the note",
        (true, false) => "after the end",
        (false, false) => "at the release",
        (false, true) if notes.iter().any(|[a, d, _]| (a + d - at).abs() < 0.002) => "at a slur or a change of note",
        (false, true) => "at the attack",
    };
    (what, format!("{what}, {after:+.0} ms from the {} of note {midi}", if start { "start" } else { "end" }))
}

/// The third of an octave with the most power after a rise of 18 dB per octave, which is what the third difference hears.
fn strongest_band(x: &[f64], rate: f64, t: f64) -> f64 {
    let from = ((t * rate) as usize).saturating_sub(256).min(x.len().saturating_sub(1024));
    let part: Vec<f64> = x[from..].iter().take(1024).enumerate().map(|(i, v)| v * (0.5 - 0.5 * (TAU * i as f64 / 1024.0).cos())).collect();
    let (mut best, mut f) = ((0.0, 0.0), 125.0f64);
    while f < 12000f64.min(0.45 * rate) {
        let power: f64 = [0.93, 1.0, 1.07].iter().map(|k| {
            let c = 2.0 * (TAU * f * k / rate).cos();
            let (p, q) = part.iter().fold((0.0, 0.0), |(p, q), v| (v + c * p - q, p));
            p * p + q * q - c * p * q
        }).sum::<f64>() * (f / 1000.0).powi(6);
        if power >= best.0 { best = (power, f); }
        f *= 2f64.powf(1.0 / 3.0);
    }
    best.1
}

/// One block of 15 ms.
#[derive(Clone, Default)]
struct Block { peak: f64, rms: f64, d3: f64, side: f64, above_3k: f64, above_10k: f64 }

/// One block of a note that dies away.
struct Held { time: f64, d3: f64, bright: f64, crest: f64, rough: f64 }

struct Cause { what: &'static str, worst: f64, long: f64, count: usize, part: f64 }

/// Whether the file is free of warnings, and the text about it.
pub fn audit_file(path: &Path) -> Result<(bool, String), String> {
    let (rate, l, r) = read_wav(path)?;
    let score = read_score(path)?;
    Ok(audit(&path.file_name().unwrap_or_default().to_string_lossy(), rate, &l, &r, score.as_ref()))
}

/// Whether the sound is free of warnings, and the text about it.
pub fn audit(name: &str, rate: f64, l: &[f64], r: &[f64], score: Option<&Score>) -> (bool, String) {
    let n = l.len();
    let whole = n.max(1) as f64;
    let size = ((rate * 0.015) as usize).max(1);
    let mut blocks = vec![Block::default(); n / size];
    let mono: Vec<f64> = l.iter().zip(r).map(|(a, b)| 0.5 * (a + b)).collect();
    let side: Vec<f64> = l.iter().zip(r).map(|(a, b)| 0.5 * (a - b)).collect();
    let (mut low, mut mid, mut high) = (Filter::new(rate, 35.0, false), Filter::new(rate, 3000.0, true), Filter::new(rate, 10000.0, true));
    let (mut clipped, mut near_top, mut peak, mut peak_3k) = (0, 0, 0.0f64, 0.0f64);
    let (mut sub, mut top, mut max_d3, mut max_side) = (0.0, 0.0, 0.0f64, 0.0f64);
    for i in 0..n {
        let loud = l[i].abs().max(r[i].abs());
        peak = peak.max(loud);
        clipped += (loud >= 0.995) as usize;
        near_top += (loud > 0.85) as usize;
        sub += low.next(mono[i]).powi(2);
        let (y3, y10) = (mid.next(mono[i]), high.next(mono[i]));
        peak_3k = peak_3k.max(y3.abs());
        top += y10 * y10;
        let (d3, ds) = if i >= 3 { (third(l, i).max(third(r, i)), third(&side, i)) } else { (0.0, 0.0) };
        max_d3 = max_d3.max(d3);
        max_side = max_side.max(ds);
        if let Some(b) = blocks.get_mut(i / size) {
            b.peak = b.peak.max(loud);
            b.d3 = b.d3.max(d3);
            b.side = b.side.max(ds);
            b.above_3k += y3 * y3;
            b.above_10k += y10 * y10;
            b.rms += mono[i] * mono[i];
        }
    }
    for b in &mut blocks { b.rms = (b.rms / size as f64).sqrt(); }

    // The blocks in which a note dies away.
    let mut held = vec![];
    for i in 5..blocks.len().saturating_sub(2) {
        let b = &blocks[i];
        if b.rms <= 0.006 || !(0..3).all(|k| blocks[i - k].rms < blocks[i - k - 1].rms) || blocks[i + 1].rms > b.rms * 1.15 { continue; }
        let (from, to) = (i * size, (i + 1) * size);
        let (mut d2, mut d3, mut all) = (0.0, 0.0, 0.0);
        for k in from + 2..to {
            d2 += (mono[k] - 2.0 * mono[k - 1] + mono[k - 2]).powi(2);
            all += mono[k] * mono[k];
            d3 += 0.5 * (third(l, k).powi(2) + third(r, k).powi(2));
        }
        let d3 = (d3 / (to - from - 2).max(1) as f64).sqrt();
        held.push(Held {
            time: from as f64 / rate, d3: b.d3, bright: (b.above_3k / size as f64).sqrt() / b.rms.max(1e-12),
            crest: if b.d3 > (peak * 0.0035).max(0.0012) { b.d3 / d3.max(1e-9) } else { 0.0 }, rough: (d2 / all.max(1e-12)).sqrt(),
        });
    }
    let most = |f: fn(&Held) -> f64| held.iter().map(f).fold(0.0, f64::max);
    let (held_d3, held_crest, held_bright) = (most(|h| h.d3), most(|h| h.crest), most(|h| h.bright));
    let mut rough: Vec<f64> = held.iter().map(|h| h.rough).collect();
    rough.sort_by(f64::total_cmp);
    let rough_at = |part: f64| rough.get((rough.len() as f64 * part) as usize).copied().unwrap_or(0.0);
    let (rough_mid, rough_95) = (rough_at(0.5), rough_at(0.95));

    let power = |x: &[f64]| x.iter().map(|v| v * v).sum::<f64>();
    let tail = n - n.min((rate * 0.4) as usize);
    let tail_db = db(((power(&l[tail..]) + power(&r[tail..])) / (2 * (n - tail)).max(1) as f64).sqrt());
    let (power_l, power_r) = (power(l), power(r));
    let rms_mono = (power(&mono) / whole).sqrt().max(1e-12);
    let same = l.iter().zip(r).map(|(a, b)| a * b).sum::<f64>() / (power_l * power_r).sqrt().max(1e-12);
    let dc = (l.iter().sum::<f64>() / whole).abs().max((r.iter().sum::<f64>() / whole).abs());
    let sub_db = 20.0 * ((sub / whole).sqrt().max(1e-12) / rms_mono).log10();
    let top_db = 20.0 * ((top / whole).sqrt().max(1e-12) / rms_mono).log10();

    let (mut issues, mut when, mut causes) = (vec![], vec![], vec![]);
    let sounding = blocks.iter().filter(|b| b.rms > 0.006).count().max(1);
    // The three strongest moments over the limit, at least 50 ms apart.
    let mut tell = |what: &'static str, rows: Vec<(f64, f64)>, limit: f64| {
        let mut over: Vec<(f64, f64)> = rows.into_iter().filter(|x| x.1 > limit).collect();
        let times: Vec<f64> = over.iter().map(|x| x.0).collect();
        over.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.total_cmp(&b.0)));
        let Some(&(worst, _)) = over.first() else { return };
        // The stretch around the worst moment, with gaps of up to 50 ms.
        let last = times.iter().fold(worst, |last, t| if worst < *t && *t <= last + 0.05 { *t } else { last });
        let first = times.iter().rev().fold(worst, |first, t| if first - 0.05 <= *t && *t < worst { *t } else { first });
        causes.push(Cause { what, worst, long: last - first + size as f64 / rate, count: over.len(), part: 100.0 * over.len() as f64 / sounding as f64 });
        let mut kept: Vec<f64> = vec![];
        for (t, v) in over {
            if kept.len() < 3 && kept.iter().all(|k| (t - k).abs() >= 0.05) {
                kept.push(t);
                when.push((what, t, format!("{v:.3} (limit {})", short(limit))));
            }
        }
    };
    let blockwise = |f: &dyn Fn(&Block) -> f64| blocks.iter().enumerate().map(|(i, b)| ((i * size) as f64 / rate, f(b))).collect::<Vec<_>>();
    let holding = |f: fn(&Held) -> f64| held.iter().map(|h| (h.time, f(h))).collect::<Vec<_>>();
    if clipped > 0 {
        issues.push(format!("CLIP({clipped})"));
        tell("CLIP", blockwise(&|b| b.peak), 0.9949);
    }
    if near_top > 0 {
        issues.push(format!("SAT_KNEE({near_top})"));
        tell("SAT_KNEE", blockwise(&|b| b.peak), 0.85);
    }
    if dc > 0.001 { issues.push(format!("DC({dc:.4})")); }
    if sub_db > -20.0 { issues.push(format!("SUB35({sub_db:+.1}dB)")); }
    if top_db > -26.0 {
        issues.push(format!("HI10K({top_db:+.1}dB)"));
        tell("HI10K", blockwise(&|b| (b.above_10k / size as f64).sqrt() / rms_mono), 10f64.powf(-26.0 / 20.0));
    }
    if max_d3 > 0.085 || max_side > 0.075 {
        issues.push(format!("ATK_D3(lr={max_d3:.4},s={max_side:.4})"));
        tell("ATK_D3", blockwise(&|b| b.d3), 0.085);
        tell("ATK_D3 side", blockwise(&|b| b.side), 0.075);
    }
    if held_d3 > 0.045 || held_crest > 11.5 {
        issues.push(format!("SUS_CLICK(d3={held_d3:.4},crest={held_crest:.1})"));
        tell("SUS_CLICK d3", holding(|h| h.d3), 0.045);
        tell("SUS_CLICK crest", holding(|h| h.crest), 11.5);
    }
    if peak_3k > 0.24 || held_bright > 0.42 {
        issues.push(format!("HF_BURST(pk={peak_3k:.3},sus={held_bright:.2})"));
        tell("HF_BURST sus", holding(|h| h.bright), 0.42);
    }
    if rough_mid > 0.055 || rough_95 > 0.085 {
        issues.push(format!("SUS_BUZZ(med={rough_mid:.3},p95={rough_95:.3})"));
        tell("SUS_BUZZ", holding(|h| h.rough), 0.085);
    }
    if same < 0.20 { issues.push(format!("PHASE({same:.2})")); }
    if tail_db > -42.0 { issues.push(format!("TAIL({tail_db:+.1}dB)")); }
    // The attack of a plucked or struck sound is a step by itself.
    let attack = |t: f64| score.is_some_and(|s| s.struck && s.notes.iter().any(|a| (-0.005..0.04).contains(&(t - a[0]))));
    let mut sharp: Vec<[f64; 3]> = steps(l, r, rate).into_iter().filter(|s| !attack(s[0])).collect();
    sharp.sort_by(|a, b| b[2].total_cmp(&a[2]));
    if let Some(worst) = sharp.first() {
        issues.push(format!("STEP({})", sharp.len()));
        causes.push(Cause { what: "STEP", worst: worst[0], long: 0.005, count: sharp.len(), part: 100.0 * 0.005 * sharp.len() as f64 / (n as f64 / rate) });
        for [t, v, times] in sharp.iter().take(5) { when.push(("STEP", *t, format!("{v:.3}, {times:.0} times what is around it (limit {})", short(STEP_TIMES)))); }
    }

    let (peak_db, rms_db) = (db(peak), db(((power_l + power_r) / (2.0 * whole)).sqrt()));
    let status = if issues.is_empty() { "OK".to_string() } else { format!("WARN: {}", issues.join(", ")) };
    let mut text = format!(
        "{name:<32} dur={:5.1}s pk={peak_db:+5.1}dB rms={rms_db:+5.1}dB tail={tail_db:+5.1}dB corr={same:+.2} | sat85={near_top:2} sub={sub_db:+5.1} >10k={top_db:+5.1} \
         d3={max_d3:.4}(s={max_side:.4}) sus_d2={rough_mid:.3}(p95={rough_95:.3}) hf3={peak_3k:.3} crest={held_crest:4.1} | {status}\n",
        n as f64 / rate
    );
    for c in causes {
        let kind = if c.count > 20 && c.long < 0.25 { format!("comes back {} times: in the sound itself", c.count) }
            else if c.long < 0.05 { "single click".into() } else if c.long < 0.25 { "burst".into() } else { "goes on: the sound itself is too bright or rough".into() };
        writeln!(text, "    => {}: {kind} ({:.0} ms, {:.0}% of all sound), worst {}, mostly near {:.0} Hz", c.what, 1000.0 * c.long, c.part, place(score, c.worst).0, strongest_band(&mono, rate, c.worst)).unwrap();
    }
    for (what, t, much) in when {
        let note = place(score, t).1;
        writeln!(text, "    {what:<16} {t:7.3} s: {much}{}{note}", if note.is_empty() { "" } else { ", " }).unwrap();
    }
    (issues.is_empty(), text)
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: usize = 48000;

    /// A held note of 220 Hz from 0.2 s to 1.8 s, changed sample by sample.
    fn listen(change: impl Fn(usize, f64, f64) -> f64) -> (bool, String) {
        let x: Vec<f64> = (0..RATE * 26 / 10).map(|i| {
            let t = i as f64 / RATE as f64;
            let shape = ((t - 0.2) / 0.05).clamp(0.0, 1.0) * ((1.85 - t) / 0.05).clamp(0.0, 1.0);
            let v = change(i, t, 0.2 * shape * ((TAU * 220.0 * t).sin() + 0.3 * (TAU * 440.0 * t).sin()));
            (32767.0 * v.clamp(-1.0, 1.0)).round() / 32768.0
        }).collect();
        audit("a.wav", RATE as f64, &x, &x, Some(&Score { struck: false, notes: vec![[0.2, 1.6, 57.0]] }))
    }

    fn finds(what: &[&str], change: impl Fn(usize, f64, f64) -> f64) {
        let (good, text) = listen(change);
        assert!(!good, "{text}");
        for w in what { assert!(text.contains(w), "{w}: {text}"); }
    }

    #[test]
    fn a_clean_note_is_ok() { let (good, text) = listen(|_, _, v| v); assert!(good && text.contains("OK"), "{text}"); }
    #[test]
    fn a_click_is_found_in_its_note() { finds(&["STEP ", " 1.000 s", "+800 ms from the start of note 57", "STEP: single click", "worst in the note"], |i, _, v| v + if i == RATE { 0.05 } else { 0.0 }); }
    #[test]
    fn clipping_is_found() { finds(&["CLIP ", " 0.495 s"], |_, t, v| if (0.5..0.501).contains(&t) { 1.0 } else { v }); }
    #[test]
    fn a_short_whistle_is_a_burst() { finds(&["HI10K ", "  1.2", "HI10K: burst"], |_, t, v| v + if (1.2..1.3).contains(&t) { 0.1 * (TAU * 14000.0 * t).sin() } else { 0.0 }); }
    #[test]
    fn a_lasting_whistle_goes_on() { finds(&["goes on"], |_, t, v| v + 0.1 * v / 0.26 * (TAU * 6000.0 * t).sin()); }
    #[test]
    fn a_click_at_the_release_is_named_so() { finds(&["worst at the release"], |i, _, v| v + if i == RATE * 18 / 10 + 48 { 0.1 } else { 0.0 }); }

    #[test]
    fn a_file_that_is_cut_off_is_not_a_clean_one() {
        let path = std::env::temp_dir().join(format!("noise-audit-cut-{}.wav", std::process::id()));
        // A whole second is promised, and half of it is there.
        let head = [&b"RIFF"[..], &96036u32.to_le_bytes(), b"WAVEfmt \x10\0\0\0\x01\0\x01\0", &48000u32.to_le_bytes(), &96000u32.to_le_bytes(), b"\x02\0\x10\0data", &96000u32.to_le_bytes()].concat();
        std::fs::write(&path, [head, vec![0; 48000]].concat()).unwrap();
        let read = read_wav(&path); std::fs::remove_file(&path).unwrap();
        assert!(read.is_err_and(|e| e.contains("cut off")));
    }
    #[test]
    fn a_broken_file_is_not_a_clean_one() {
        let path = std::env::temp_dir().join(format!("noise-audit-{}.wav", std::process::id()));
        std::fs::write(&path, b"RIFF").unwrap();
        let answer = audit_file(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(answer.is_err());
    }
}
