//! The violin family: four strings, a bow, a body that is solved together with them, and a player who keeps the bow where it speaks.
use crate::half::{inner_rate, Half, BLOCK};
use crate::same::Same;
use crate::strings::{hz, Hand, Spec, Strings};
use plucked_string_core::{math::Rng, simd::F32x4, sound_box::{BoxMode, SoundBoard, SoundBox}};
type V = F32x4;

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Kind { Violin, Viola, Cello, Bass }

struct Plan { open: [f64; 4], length: f64, tension: [f64; 4], decay_hf: [f64; 4], low: [[f32; 3]; 4], body: SoundBox, slow: f64, level: f32 }

/// Strings from the highest to the lowest. `low`: frequency, Q and mass of the air mode and of the first modes of the wood.
fn plan(kind: Kind) -> Plan {
    let violin = SoundBox {
        top_hz: 440.0, top_q: 30.0, top_kg: 0.1, top_m2: 0.014, volume_m3: 0.0019, hole_radius_m: 0.020, air_q: 18.0,
        plate_from_hz: 720.0, plate_step_hz: 90.0, plate_to_hz: 11000.0, plate_q: 32.0, plate_mobility: 0.05,
        plate_m2: 0.010, bright_hz: 3200.0, bridge_hz: 2500.0, bridge_q: 1.6, mics_m: [[0.8, 0.8], [0.9, 0.9]], seed: 0x71,
    };
    match kind {
        Kind::Violin => Plan { open: [76.0, 69.0, 62.0, 55.0], length: 0.325, tension: [74.0, 55.0, 46.0, 45.0], decay_hf: [2.5e-7, 5e-7, 7e-7, 9e-7],
            low: [[275.0, 16.0, 0.30], [405.0, 28.0, 0.55], [455.0, 30.0, 0.16], [545.0, 28.0, 0.15]], body: violin, slow: slow(kind), level: 1.0 },
        Kind::Viola => Plan { open: [69.0, 62.0, 55.0, 48.0], length: 0.375, tension: [68.0, 55.0, 50.0, 50.0], decay_hf: [5e-7, 7e-7, 9e-7, 1.2e-6],
            low: [[220.0, 15.0, 0.36], [330.0, 26.0, 0.65], [365.0, 28.0, 0.20], [440.0, 26.0, 0.18]], body: SoundBox { bridge_hz: 1900.0, bright_hz: 1900.0, seed: 0x72, ..violin.scaled(1.2) }, slow: slow(kind), level: 1.0 },
        Kind::Cello => Plan { open: [57.0, 50.0, 43.0, 36.0], length: 0.69, tension: [165.0, 135.0, 130.0, 130.0], decay_hf: [7e-7, 9e-7, 1.2e-6, 1.6e-6],
            low: [[98.0, 14.0, 0.75], [145.0, 24.0, 1.6], [176.0, 24.0, 0.60], [205.0, 22.0, 0.55]], body: SoundBox { bridge_hz: 1300.0, bright_hz: 1100.0, mics_m: [[1.2, 1.2], [1.3, 1.3]], seed: 0x73, ..violin.scaled(2.1) }, slow: slow(kind), level: 1.0 },
        Kind::Bass => Plan { open: [43.0, 38.0, 33.0, 28.0], length: 1.06, tension: [299.0, 304.0, 314.0, 324.0], decay_hf: [9e-7, 1.1e-6, 1.3e-6, 1.6e-6],
            low: [[60.0, 13.0, 1.6], [92.0, 18.0, 2.4], [108.0, 20.0, 1.3], [150.0, 20.0, 1.3]], body: SoundBox { bridge_hz: 700.0, bright_hz: 900.0, mics_m: [[1.6, 1.6], [1.7, 1.7]], seed: 0x74, ..violin.scaled(3.3) }, slow: slow(kind), level: 1.0 },
    }
}

fn slow(kind: Kind) -> f64 { match kind { Kind::Violin => 1.0, Kind::Viola => 1.25, Kind::Cello => 1.8, Kind::Bass => 2.6 } }
fn grip(kind: Kind) -> f64 { match kind { Kind::Bass => 1.65, Kind::Cello => 1.4, Kind::Viola => 1.25, Kind::Violin => 1.1 } }

/// How the bow is used from one note to the next.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Stroke { Detache, Legato, Staccato, Tremolo }

#[derive(Copy, Clone, Default)]
struct Bow { /** It goes over to another string, and leaves this one faster than a bow that is lifted. */ crosses: bool, id: u64, wanted: f64, midi: f64, speed: f64, press: f64, target: f64, loud: f64, age: f64, on: bool, lifted: f64, turn: f64, dir: f64, tune: f64, ear: f64, heard: f64, count: u32, held: bool, used: bool, fresh: f64, left_s: f64, vib: f64, /** Where the finger is in its vibrato, in turns. */ rolls: f64, stroke: u8 }

pub struct Violin {
    pub strings: Strings,
    kind: Kind,
    body: SoundBoard<16>,
    /// A section: half of the players sit on the left and half on the right, each half with its bodies.
    stage: Stage,
    section: bool,
    rate: f64,
    hand: Hand,
    bows: [Bow; 4],
    pass: f32,
    air: [[f32; 2]; 2],
    /// How much faster the bow goes for each key, as the body needs it. Empty for a section, whose bodies even out.
    even: Option<&'static [f32; 128]>,
    clock: u32,
    /// Samples from one look at the hands to the next. A section blurs them anyway.
    every: u32,
    rng: Rng,
    wander: [f64; 4],
    speed: V, speed_step: V, press: V, press_step: V,
    noise: V,
    /// Samples since each string let go, 1 where a bow lies on it, and when it turns (`listen`).
    since: V, bowed: V, edge: [V; 2],
    half: Half,
    /// The rate of the output, and whether the strings run at twice that.
    out: f64,
    over: bool,
    /// Of each string, in kg/s.
    impedance: [f32; 4],
    /// 0..1: how hard the player presses, and how close to the bridge; vibrato in cents and Hz.
    pub pressure: f64,
    pub place: f64,
    pub vibrato: f64,
    pub vibrato_hz: f64,
    pub grip: f64,
    /// Tremolo: how suddenly the bow turns, how much of its force stays on the string while it does, the force between the turns, the
    /// speed of the bow and its distance from the bridge, the last three against those of a long note.
    pub shake: [f64; 5],
    // Measurement of the pitch by the player's own ear: samples between two slips.
    pub slips: [u32; 4],
    level: f32,
    /// A section that takes up other instruments: the note that waits until the old ones have faded, and how much of them is left.
    swap: Option<(u64, f64, f64, Stroke)>,
    fade: f32,
    /// Hears one player of a section, for the measurements.
    pub only: Option<usize>,
}

const CONTROL: u32 = 32;

impl Violin {
    #[cfg(feature = "practice")]
    pub fn new(out_rate: f64, section: bool) -> std::boxed::Box<Self> { Self::of(Kind::Violin, out_rate, section) }
    #[cfg(feature = "practice")]
    pub fn of(kind: Kind, out_rate: f64, section: bool) -> std::boxed::Box<Self> { let mut v = crate::zeroed::<Self>(); v.init(kind, out_rate, section); v }
    /// Makes the instrument, whatever was here before.
    pub fn init(&mut self, kind: Kind, out_rate: f64, section: bool) {
        // SAFETY: numbers, flags, arrays of them, vectors, and enums and options whose zeros are values.
        unsafe { core::ptr::write_bytes(self as *mut Self, 0, 1) };
        let p = plan(kind);
        let rate = inner_rate(out_rate);
        let spec = Self::specs(kind, if section { Some(1) } else { None });
        let mut modes = [[BoxMode::default(); 4]; 16];
        p.body.modes(modes.as_flattened_mut());
        for (i, [f, q, kg]) in p.low.into_iter().enumerate() {
            let m = &mut modes.as_flattened_mut()[i];
            let heard = [0.85, -0.25, 1.0, 0.95][i] * 0.014 * (275.0 / p.low[0][0]).powi(2).powf_s(0.9) / p.body.mics_m[0][0];
            *m = BoxMode { freq_hz: f, q, mass_kg: kg, heard_m: [heard, heard] };
        }
        // A few modes stand for the many of a real plate, so each is as wide as those it stands for: they run into each other.
        let m = modes.as_flattened_mut(); let f: [f32; 64] = core::array::from_fn(|i| m[i].freq_hz);
        // The bodies of cello and bass are kept as they were: wider modes cost them the hold of the low notes.
        if matches!(kind, Kind::Violin | Kind::Viola) { for i in 4..m.len() { let (a, b) = (i.saturating_sub(3).max(4), (i + 3).min(f.len() - 1)); let step = (f[b] - f[a]).abs() / (b - a) as f32; m[i].q = m[i].q.min(f[i] / step.max(1.0)); } }
        self.body.tune_modes(&modes, rate as f32);
        self.impedance = spec.map(|s| s.impedance() as f32);
        self.strings.init(spec, rate);
        self.hand = Hand { midi: spec.map(|s| s.open_midi), beta: [0.12; 4], touch: [0.0; 4], touch_hf: [0.0; 4] };
        for b in &mut self.bows { b.dir = 1.0; }
        (self.out, self.over) = (out_rate, rate > out_rate);
        (self.kind, self.section, self.rate, self.every, self.rng) = (kind, section, rate, if section { 4 * CONTROL } else { CONTROL }, Rng::new(0x5eed));
        (self.half, self.pressure, self.vibrato_hz, self.grip, self.shake) = (Half::new(), 0.5, 5.6, grip(kind), [16.0, 0.3, 1.4, 3.0, 2.2]);
        (self.level, self.fade, self.only, self.swap) = (p.level, 1.0, None, None);
        self.pass = 1.0 - (-core::f32::consts::TAU * 1.1 * p.body.bridge_hz / rate as f32).exp_s();
        self.even = if section { None } else { crate::hands::bowed(kind) };
        self.stage.init();
        if section { self.seat(0, 1.0); self.stage.tune(kind, out_rate as f32); }
        for l in 0..4 { self.bows[l].midi = self.hand.midi[l]; }
        self.strings.control(&self.hand);
    }

    /// The four strings of one instrument, or the same string of four.
    fn specs(kind: Kind, one: Option<usize>) -> [Spec; 4] {
        let p = plan(kind);
        core::array::from_fn(|s| {
            let i = one.unwrap_or(s);
            Spec { open_midi: p.open[i], length_m: p.length, tension_n: p.tension[i], decay: 3.2 / p.slow + if one.is_some() { 3.0 } else { 0.0 }, decay_hf: p.decay_hf[i] }
        })
    }

    /// Which desk of the section this is: other players on other chairs, who do not move together with those of another desk.
    /// `width`: how far apart its halves sit, 0 all in one place, 1 as wide as the stage.
    pub fn seat(&mut self, desk: u32, width: f64) {
        self.rng = Rng::new(0x5eed_u32.wrapping_add(desk.wrapping_mul(0x9e37_79b9)) as _);
        // Evenly over the stage in any number of desks.
        let out = |n: u32| 0.35 + 0.65 * (n as f64 * 0.618_034 + 0.3).fract();
        self.stage.sit([-out(desk) * width, out(desk + 3) * width], self.out);
    }

    /// The instrument and the string that suit a note of a section.
    fn suits(midi: f64) -> (Kind, [Spec; 4]) {
        let kind = if midi < 43.0 { Kind::Bass } else if midi < 53.0 { Kind::Cello } else if midi < 60.0 { Kind::Viola } else { Kind::Violin };
        let string = (0..4).find(|s| midi >= plan(kind).open[*s] + 0.5).unwrap_or(3);
        (kind, Self::specs(kind, Some(string)))
    }
    /// Takes up other instruments, or another string of the same. Nothing may sound any more.
    fn take_up(&mut self, (kind, spec): (Kind, [Spec; 4])) {
        self.stage.tune(kind, self.out as f32);
        (self.kind, self.grip) = (kind, grip(kind));
        self.strings.restring(spec);
        for b in &mut self.bows { *b = Bow { dir: b.dir, ..Default::default() }; }
        (self.speed, self.press, self.half) = (V::splat(0.0), V::splat(0.0), Half::new());
    }

    pub fn note(&mut self, id: u64, midi: f64, velocity: f64) { self.play(id, midi, velocity, Stroke::Detache) }

    pub fn play(&mut self, id: u64, midi: f64, velocity: f64, stroke: Stroke) {
        if self.section {
            let to = Self::suits(midi);
            if self.kind != to.0 || self.strings.spec[0].open_midi != to.1[0].open_midi {
                // What still rings fades first. A note that is high enough stays on the string that is being bowed.
                let here = self.strings.spec[0].open_midi;
                let stays = stroke == Stroke::Legato && self.bows[0].on && midi >= here && midi <= here + 12.0;
                if !stays {
                    if !self.stage.still() { self.swap = Some((id, midi, velocity, stroke)); return; }
                    self.take_up(to);
                }
            }
            self.swap = None;
        }
        let lanes = if self.section { 0..4 } else { let s = self.string_for(id, midi, stroke); s..s + 1 };
        for l in lanes {
            let legato = stroke == Stroke::Legato;
            // A slur to another string keeps the bow moving.
            let from = self.bows.iter().position(|b| b.on && b.id == id && legato);
            let carried = from.map(|f| (self.bows[f].speed, self.bows[f].dir, self.bows[f].vib, self.bows[f].press));
            for (i, b) in self.bows.iter_mut().enumerate() {
                if b.id == id && i != l && !self.section { b.on = false; b.crosses = from.is_some(); }
            }
            let spread = if self.section { self.rng.next_bipolar() as f64 } else { 0.0 };
            let b = &mut self.bows[l];
            let same = b.on && legato;
            b.dir = match carried { Some((_, d, ..)) => d, None => -b.dir };
            if !same {
                b.ear = 2.0 + 0.024 * hz(midi);
                b.age = if carried.is_some() { 0.05 } else { -0.012 * (1.0 + spread) * if self.section { 1.0 } else { 0.0 } };
                b.rolls = self.vibrato_hz * b.age;
                b.speed = carried.map_or(b.speed * 0.5, |(s, ..)| 0.35 * s);
                b.vib = carried.map_or(0.0, |c| c.2);
                if let Some(c) = carried { b.press = b.press.max(0.48 * c.3); }
                b.midi = midi;
            }
            b.fresh = 0.0;
            if self.section && !same { b.turn = 0.5 * self.rng.next_bipolar() as f64; }
            b.id = id; b.used = true; b.crosses = false; b.wanted = midi; b.loud = velocity.clamp(0.02, 1.0); b.on = true; b.lifted = 0.0; b.stroke = stroke as u8;
            b.left_s = if stroke == Stroke::Staccato { 0.09 * slow(self.kind).sqrt() } else { 1e9 };
            b.tune = if self.section { 7.0 * self.rng.next_bipolar() as f64 } else { 0.0 };
        }
    }

    #[cfg(feature = "practice")]
    pub fn rate(&self) -> f64 { self.rate }
    /// The body of a solo instrument alone, without the strings.
    #[cfg(feature = "practice")]
    pub fn tap_once(&mut self, force: f32) -> [f32; 2] { self.body.process(force, 0.0).1 }
    /// The body alone.
    pub fn tap(&mut self, force: f32) -> [f32; 2] { if self.section { self.stage.process([force; 2]) } else { self.body.process(force, 0.0).1 } }

    pub fn slipping(&self) -> bool { (0..4).any(|l| self.bows[l].press > 0.0 && self.strings.slip[l].abs() > 0.03) }
    #[cfg(feature = "practice")]
    pub fn debug(&self) -> std::string::String { std::format!("speed {:?} press {:?} beta {:?} midi {:?}", self.speed.to_array(), self.press.to_array(), self.hand.beta, self.hand.midi) }

    fn string_for(&self, id: u64, midi: f64, stroke: Stroke) -> usize {
        let open = |s: usize| self.strings.spec[s].open_midi;
        if stroke == Stroke::Legato {
            // Stay on the string if the hand can.
            if let Some(s) = self.bows.iter().position(|b| b.on && b.id == id) {
                if midi >= open(s) - 0.01 && midi <= open(s) + 7.0 { return s; }
            }
        }
        // A stopped string sings and can be shaken; the open one is taken only where there is no other.
        let lowest = (0..4).map(open).fold(f64::MAX, f64::min);
        let fits = |s: &usize| midi >= open(*s) + if open(*s) > lowest + 0.1 { 0.5 } else { -0.01 };
        (0..4).filter(fits).find(|s| !self.bows[*s].on || self.bows[*s].id == id).or((0..4).find(fits)).unwrap_or(3)
    }

    /// The finger that holds a note moves, for a bend.
    pub fn bend(&mut self, id: u64, midi: f64) { for b in &mut self.bows { if b.on && b.id == id { b.wanted = midi; } } }
    /// Another strength while a note lasts.
    pub fn swell(&mut self, id: u64, velocity: f64) { for b in &mut self.bows { if b.on && b.id == id { b.loud = velocity.clamp(0.02, 1.0); } } }
    /// A note that was let go in this moment is held after all, because a slur goes on from it.
    pub fn hold(&mut self, id: u64) { for b in &mut self.bows { if b.id == id && b.used { b.on = true; } } }
    /// The notes that the four strings can take: below the lowest of them there is none.
    pub fn range(kind: Kind) -> (f32, f32) { let open = plan(kind).open; let of = |f: fn(f64, f64) -> f64| open.into_iter().reduce(f).unwrap_or(0.0) as f32; (of(f64::min), of(f64::max) + 30.0) }
    pub fn off(&mut self, id: u64) {
        if self.swap.is_some_and(|s| s.0 == id) { self.swap = None; }
        for b in &mut self.bows { if b.id == id { b.on = false; } }
    }

    fn control(&mut self) {
        let dt = self.every as f64 / self.rate;
        let slow = slow(self.kind);
        // When nothing is played the hand lies on the strings.
        let quiet = self.bows.iter().all(|b| !b.on);
        for l in 0..4 {
            let drift = self.rng.next_bipolar() as f64;
            self.wander[l] += (drift - self.wander[l]) * dt * 25.0;
            let b = &mut self.bows[l];
            let spec = self.strings.spec[l];
            b.age += dt;
            let playing = b.on && b.age >= 0.0 && b.age < b.left_s;
            // Quiet notes are played over the fingerboard, loud ones near the bridge, all with a faster bow the louder they are.
            let loud = b.loud;
            let tremolo = b.stroke == Stroke::Tremolo as u8;
            let above = ((b.midi - spec.open_midi) / 12.0).exp2_s();
            let beta = ((0.155 - 0.05 * loud) * (1.35 - 0.7 * self.place)).clamp(0.04, 0.3) * above.powf_s(0.25);
            // The hair goes as far over the fingerboard as 27% of the open string, which is more of a stopped one.
            let beta = if tremolo { (beta * self.shake[4]).min(0.27 * above) } else { beta };
            let mut speed = 0.055 * (loud * if self.kind == Kind::Bass { 1.95 } else { 2.35 } * (1.0 - 0.2 * ((b.midi - spec.open_midi - 3.0) / 6.0).clamp(0.0, 1.0))).exp_s() * (1.0 - 0.55 * ((b.midi - spec.open_midi - 9.0) / 14.0).clamp(0.0, 1.0)) * (1.0 + 0.06 * self.wander[l] * 4.0);
            if let Some(more) = self.even.and_then(|e| e.get((b.wanted + 0.5) as usize)) { speed *= *more as f64; }
            let steady = speed;
            if tremolo {
                // Six times there and back in a second, and no two players together.
                b.turn += dt * (5.6 + 0.31 * l as f64) * (1.0 + 0.6 * self.wander[l]);
                speed *= self.shake[3] * (self.shake[0] * (core::f64::consts::TAU * b.turn).sin_s()).tanh_s();
            }
            // Between the least force that holds a period together and the most that lets the string go (Schelleng 1973).
            let z = spec.impedance();
            let force = z * if tremolo { steady } else { speed.abs() }.max(0.05) / beta * self.grip * (0.8 + 0.4 * self.pressure) * (1.0 - 0.3 * ((b.midi - spec.open_midi - 5.0) / 14.0).clamp(0.0, 1.0) * (0.4 + 0.6 * loud)) * (1.0 + 0.05 * self.wander[l] * 4.0);
            if playing {
                // An even start: the bow bites, then gains speed over a few periods.
                let f0 = hz(b.midi);
                let rise = (5.0 / f0).max(0.018 * slow * (1.4 - 0.8 * loud));
                let want = b.dir * speed;
                let step = speed.abs().max(0.05) / rise * dt * if tremolo { 3.0 } else if b.stroke == Stroke::Staccato as u8 { 1.6 } else { 1.0 };
                // Slurred to a note that needs a slower bow, it slows down in some 15 ms, or the new note would begin with an accent.
                let step = if b.stroke == Stroke::Legato as u8 && !tremolo && b.speed * b.dir > speed { step.max((b.speed.abs() - speed) * dt / 0.004) } else { step };
                b.speed += (want - b.speed).clamp(-step, step);
                let share = (b.speed.abs() / speed.abs().max(1e-3)).min(1.0);
                b.target = force * (0.35 + 0.65 * share);
                if tremolo { b.target = force * self.shake[2] * (self.shake[1] + (1.0 - self.shake[1]) * (b.speed.abs() / steady).min(1.0)); }
                b.press += (b.target - b.press) * (dt / 0.006).min(1.0);
                b.lifted = 0.0;
            } else {
                b.lifted += dt;
                b.press -= b.press * (dt / if b.crosses { 0.009 } else { 0.018 }).min(1.0);
                if b.press < 1e-4 { b.press = 0.0; b.speed = 0.0; }
            }
            // The left hand. A finger falls onto the string or leaves it, it does not slide there: what lies between the notes is hardly heard.
            b.midi += (b.wanted - b.midi) * (dt / 0.002).min(1.0);
            // A short note in a slur is hardly shaken.
            b.fresh += dt;
            b.vib = if !b.on { b.vib } else if b.fresh < 0.15 { b.vib - (dt / 0.08).min((b.vib - 0.4).max(0.0)) + if b.vib < 0.4 { dt / 0.35 } else { 0.0 } } else { (b.vib + dt / 0.35).min(1.0) };
            let hz_v = self.vibrato_hz * (1.0 + if self.section { 0.09 * (l as f64 - 1.5) } else { 0.0 }) * (1.0 + 0.1 * self.wander[l]);
            b.rolls = (b.rolls + hz_v * dt).fract();
            let deep = self.vibrato * (b.vib * 1.6 - 0.6).max(0.0);
            let sway = (core::f64::consts::TAU * (b.rolls + 0.27 * l as f64 * self.section as u8 as f64)).sin_s();
            // The finger rolls below the note.
            let cents = deep * (sway - 0.35) + b.tune + 5.0 * self.wander[l];
            // The friction holds the string a little longer in each period. The player hears that and corrects it.
            // Where a tremolo turns back, the period says nothing about the finger.
            if b.count > 0 && b.on && !(tremolo && b.speed.abs() < 0.8 * speed.abs()) {
                let wrong = 1200.0 * (b.heard / b.count as f64 * hz(self.hand.midi[l]) / self.rate).log2_s() - b.ear;
                if wrong.abs() < 90.0 { b.ear += (wrong.clamp(-10.0, 90.0)) * (dt / 0.06).min(1.0); }
            }
            (b.heard, b.count) = (0.0, 0);
            // Measured: with the quick light bow the string sounds 4 cents above the finger.
            let cents = cents + b.ear - if tremolo { 4.0 } else { 0.0 };
            let stopped = b.wanted > spec.open_midi + 0.2;
            let held = b.on || !stopped || b.lifted < 0.25;
            self.hand.beta[l] = beta;
            self.hand.midi[l] = if !b.used || !held { spec.open_midi } else { b.midi + cents / 100.0 };
            self.hand.touch[l] = if b.used && stopped { if b.on { 5.0 } else { 9.0 } } else if b.used && !b.on { 7.0 } else if quiet { 4.0 } else { 0.0 };
            self.hand.touch_hf[l] = if b.used && stopped { 5e-7 * slow } else { 0.0 };
        }
        self.strings.control(&self.hand);
        self.listen();
        let part = V::splat(1.0 / self.every as f32);
        let to = |f: &dyn Fn(&Bow) -> f64| V::new(core::array::from_fn(|l| f(&self.bows[l]) as f32));
        self.speed_step = (to(&|b| b.speed) - self.speed) * part;
        self.press_step = (to(&|b| b.press) - self.press) * part;
    }

    /// At some strings the hair lets go or takes hold again.
    fn turned(&mut self, turns: V) {
        let mut since = self.since.to_array();
        for ((b, turns), since) in self.bows.iter_mut().zip(turns.to_array()).zip(&mut since) {
            if turns <= 0.0 || b.press <= 0.0 { continue; }
            if b.held {
                let ratio = *since as f64 * hz(b.midi) / self.rate;
                if ratio > 0.6 { if ratio < 1.5 { b.heard += *since as f64; b.count += 1; } *since = 0.0; }
            }
            b.held = !b.held;
        }
        self.since = V::new(since);
        self.listen();
    }
    /// What `step` compares the slip with: a string that is held lets go above 0.03 m/s, and one that slides is taken again below 0.01 m/s.
    fn listen(&mut self) {
        let of = |f: &dyn Fn(&Bow) -> f32| V::new(core::array::from_fn(|l| if self.bows[l].press > 0.0 { f(&self.bows[l]) } else { 0.0 }));
        (self.bowed, self.edge) = (of(&|_| 1.0), [of(&|b| if b.held { 1.0 } else { -1.0 }), of(&|b| if b.held { 0.03 } else { -0.01 })]);
    }

    #[inline]
    fn step(&mut self) -> [f32; 2] {
        if self.clock % self.every == 0 { self.control(); }
        self.clock = self.clock.wrapping_add(1);
        self.speed = self.speed + self.speed_step;
        self.press = self.press + self.press_step;
        // Grains of rosin
        let white = V::new(core::array::from_fn(|_| self.rng.next_bipolar()));
        self.noise = self.noise + (white - self.noise) * V::splat(0.35);
        let rough = V::splat(1.0) + self.noise * V::splat(0.16);
        let (force, arriving) = self.strings.tick(self.speed, self.press, rough);
        self.since = self.since + self.bowed;
        let turns = V::load(&self.strings.slip).abs() * self.edge[0] - self.edge[1];
        if V::splat(0.0).less(turns, self.bowed, V::splat(0.0)).sum() > 0.0 { self.turned(turns); }
        let force = match self.only { Some(who) => V::new(core::array::from_fn(|l| if l == who { force.to_array()[l] } else { 0.0 })), None => force };
        if self.section {
            // No body pushes back on the strings here, so the bodies can wait for the lower rate.
            let f = force.to_array();
            self.strings.turn(arriving, V::splat(0.0));
            return [0.55 * (f[0] + f[1]), 0.55 * (f[2] + f[3])];
        }
        // The bridge rocks: a string away from the bowed one moves with only a part of it.
        let share: [f32; 4] = core::array::from_fn(|l| if self.bows[l].press > 0.0 || self.bows[l].on { 1.0 } else { 0.35 });
        let z = (0..4).map(|l| share[l] * share[l] * self.impedance[l]).sum();
        let share = V::new(share);
        let (bridge, out) = self.body.process((force * share).sum(), z);
        self.strings.turn(arriving, V::splat(bridge) * share);
        // Far above its resonance the mass of the bridge lets nothing through any more.
        for (a, x) in self.air.iter_mut().zip(out) { a[0] += (x - a[0]) * self.pass; a[1] += (a[0] - a[1]) * self.pass; }
        [self.air[0][1], self.air[1][1]]
    }

    /// As `next`, for many samples at once, at most `BLOCK`, and with the same bits.
    pub fn block(&mut self, out: &mut [[f32; 2]]) {
        // While a section changes its instruments every sample counts.
        if !self.over || self.swap.is_some() || self.fade < 1.0 { for o in out { *o = self.next(); } return; }
        let mut x = [[0.0; 2]; 2 * BLOCK];
        let n = out.len().min(BLOCK);
        for x in &mut x[..2 * n] { *x = self.step(); }
        self.half.block(&x[..2 * n], &mut out[..n]);
        for o in &mut out[..n] { let x = if self.section { self.stage.process(*o) } else { *o }; *o = x.map(|x| x * self.level * self.fade); }
    }
    #[inline]
    pub fn next(&mut self) -> [f32; 2] {
        let x = if self.over { let (a, b) = (self.step(), self.step()); self.half.next(a, b) } else { self.step() };
        let x = if self.section { self.stage.process(x) } else { x };
        if self.swap.is_some() || self.fade < 1.0 {
            let step = 1.0 / (0.006 * self.out as f32);
            self.fade = if self.swap.is_some() { self.fade - step } else { (self.fade + step).min(1.0) };
            if self.fade <= 0.0 { if let Some((id, midi, velocity, stroke)) = self.swap.take() {
                self.stage.hush();
                self.take_up(Self::suits(midi));
                self.fade = 1.0;
                self.play(id, midi, velocity, stroke);
                return [0.0; 2];
            } }
        }
        x.map(|x| x * self.level * self.fade)
    }
}

/// Where a section sits: two groups of bodies, heard by two microphones that stand apart, so a group is louder and sooner in the nearer one.
pub struct Stage { boards: [SoundBoard<8>; 2], ring: [[f32; 4]; 1024], pos: usize, late: [usize; 4], gain: [f32; 4] }
impl Stage {
    fn init(&mut self) { (self.late, self.gain) = ([1; 4], [1.0; 4]); }
    /// `at`: -1 far left, 1 far right.
    fn sit(&mut self, at: [f64; 2], rate: f64) {
        for (g, at) in at.into_iter().enumerate() { for (ear, side) in [-1.0, 1.0].into_iter().enumerate() {
            self.gain[2 * g + ear] = 10f64.powf_s(0.25 * side * at) as f32;
            self.late[2 * g + ear] = (((0.0005 * (1.0 - side * at)) * rate) as usize + 1).min(1023);
        } }
    }
    /// Nothing sounds, as far as 16 bits can tell.
    fn still(&self) -> bool { self.ring.iter().all(|x| x.iter().all(|x| x.abs() < 1e-5)) }
    fn hush(&mut self) { for b in &mut self.boards { b.reset(); } self.ring.fill([0.0; 4]); }
    /// Many instruments heard from the hall: no single resonance stands out, only the outline that all of them share.
    fn tune(&mut self, kind: Kind, rate: f32) {
        let size = match kind { Kind::Violin => 1.0, Kind::Viola => 1.2, Kind::Cello => 2.1, Kind::Bass => 3.3 };
        for (g, board) in self.boards.iter_mut().enumerate() {
            let mut rng = Rng::new((0x91 + 16 * kind as u32 + g as u32) as _);
            let mut modes = [[BoxMode::default(); 4]; 8];
            for (i, m) in modes.as_flattened_mut().iter_mut().enumerate() {
                // From the air in the body up to the last of the plate, closer together where the ear is finer.
                let ratio = 1.125f32;
                let freq_hz = 235.0 / size * ratio.powf_s(i as f32 + 0.35 * rng.next_bipolar());
                let q = 9.0 + 3.0 * rng.next_bipolar();
                let level = 10f32.powf_s(outline(freq_hz * size) / 20.0) * (1.0 + 0.3 * rng.next_bipolar());
                // Every second mode moves the other way, or they would cancel between their resonances.
                let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
                let apart = 0.5 * (freq_hz / 800.0).min(1.0) * rng.next_bipolar();
                let heard = sign * level * 4.0 * core::f32::consts::PI / (1.2 * q);
                *m = BoxMode { freq_hz, q, mass_kg: 1.0, heard_m: [heard * (1.0 + apart), heard * (1.0 - apart)] };
            }
            board.tune_modes(&modes, rate);
        }
    }
    #[inline]
    fn process(&mut self, f: [f32; 2]) -> [f32; 2] {
        let (a, b) = (self.boards[0].heard(f[0]), self.boards[1].heard(f[1]));
        self.ring[self.pos & 1023] = [a[0], a[1], b[0], b[1]];
        let heard = |k: usize| self.ring[self.pos.wrapping_sub(self.late[k]) & 1023][k] * self.gain[k];
        let [l, r] = [heard(0) + heard(2), heard(1) + heard(3)];
        // A microphone in the middle holds the two sides together.
        let out = [l + 0.15 * r, r + 0.15 * l];
        self.pos = self.pos.wrapping_add(1);
        out
    }
}
/// Level in dB of what a violin radiates for the same force at its bridge.
fn outline(hz: f32) -> f32 {
    const AT: [(f32, f32); 9] = [(150.0, -30.0), (235.0, -12.0), (290.0, -7.0), (450.0, -4.0), (800.0, -6.0), (1300.0, -8.5), (2400.0, -5.0), (4000.0, -13.0), (10000.0, -32.0)];
    let i = AT.iter().rposition(|a| hz >= a.0).unwrap_or(0).min(AT.len() - 2);
    let t = (hz / AT[i].0).ln_s() / (AT[i + 1].0 / AT[i].0).ln_s();
    AT[i].1 + (AT[i + 1].1 - AT[i].1) * t
}
