//! Reeds, jets and lips on tubes. The air in the tube comes from `bore`; the flow through the player's end is solved with it in closed form.
use crate::{bore::*, half::{inner_rate, Half}, kinds::{Kind::*, *}, same::{Known, Same}, sine::sine};
use core::f64::consts::TAU;
use plucked_string_core::{math::Rng, simd::F32x4};

pub mod four;

/// Lips stand a little open at rest: the breath opens them further.
const LIPS: f32 = 0.2;
/// How loud the air that slips past the lips of a reed player is beside the sound of the tube.
const LEAK: f32 = 0.5;

/// How a note is played on one instrument: the tube, and what the player found by practice.
#[derive(Copy, Clone, Debug)]
pub struct Learnt {
    pub midi: i32, pub modes: [Mode; MODES], /** The mode that carries the note. */ pub at: usize,
    /// How much shorter the tube is, when blown softly, in the middle and hard.
    pub ratio: [f64; 3], pub level: f32, pub lips: f32, pub low: f32, pub high: f32,
    /// How fast a lasting wave rises in the middle and hard, per second and unit of breath (lips).
    pub crest: [f32; 2], pub good: bool,
    /// A note beyond those that were practised is played on an instrument of another size: the factor on all its frequencies.
    pub size: f64,
}

/// Numbers that stay the same for an instrument: how fast the filters behind the jet, at the walls and at the bell follow, and its front.
#[derive(Copy, Clone)]
struct Fixed { mouth: f32, wall: f32, bell: f32, above: f32, front: (f32, f32, f32), ahead: usize, away: f32 }

/// Lives in zeroed memory, because it is large for a small stack. `init` makes it ready.
pub struct Wind {
    kind: Kind, plan: Plan, pub rate: f64, air: Air, half: Half, pub rng: Rng,
    on: bool, pub target: f32, breath: f32, loud: f32, f: f64, age: u32,
    x: f32, v: f32, noise: [f32; 3], delay: [f32; 8192], pos: usize, last: [f32; 4],
    hp: [f32; 4], tongue: f32,
    over: bool, ratio: f64, /** What the player bends the note by. */ bend: f64, now: Learnt, given: [Mode; MODES],
    pub vibrato: f32, pub vibrato_hz: f32, /** How much of the breath turns into noise, as a factor of what is usual. The burst when the tongue lets go stays as it is. */ pub airy: f32, phase: f32, at: usize, lips: f32, force: f32, kick: f32, level: f32, now_level: f32,
    /// What changes at a note and must not jump: loudness, pitch of the player's end, samples in which the old modes die, the last sample and what is left of it.
    loud_now: f32, f_now: f32, dying: u32, was: [f32; 2], gap: [f32; 2], begins: bool,
    /// A jet: how steeply it goes from inside to outside when blown softly, how much more when blown hard, and how far it is set off the edge.
    pub edge: [f32; 3],
    /// What the player does in a slur (`probe_slur`): how strongly lips, tongue, throat or jet lead the air to the new note and for how long in s;
    /// in which time the lips take their new shape; in which time the tube gets its new length; and in which time the modes that do not carry
    /// the note die in another register, where the valve is half open or the throat does not fit them.
    pub slur: [f32; 5],
    /// Samples until the tongue has closed the reed, and how far the tongue lets it open.
    long: f32, long_now: f32, closing: u32, next_note: Option<(Learnt, f64)>, gate: f32, puff: f32, /** How far the reed swings in a sample, as an angle. */ reed: f32, pub plain: bool, due: f32, sent: f32, pub most: f32, calm: f32, ahead: [f32; 1024], crest: f32, crest_now: f32, falls: bool, wall: [f32; 3],
    /// What the steps need again and again.
    fixed: Fixed, known: [Known; 2],
    lead: f32, lips_now: f32, turn: f32, /** The bend that the note to come begins with. */ then: f64, /** How far the push that leads the attack is ahead, in turns, because the note was bent since. */ shift: f32, pub astray: f32, flow: f32, flow_now: f32, place: usize, was_hz: f64, order: [usize; 4 * LANES], sharing: u32, share: (usize, (f32, f32), (f32, f32), f32),
}

impl Wind {
    /// Makes a silent instrument, whatever was here before.
    pub fn init(&mut self, kind: Kind, out_rate: f64) {
        // SAFETY: numbers, flags, arrays of them, an enum and options whose zeros are values.
        unsafe { core::ptr::write_bytes(self as *mut Self, 0, 1) };
        (self.kind, self.plan, self.over, self.rate) = (kind, plan(kind), out_rate < 64_000.0 && !kind.plain(), if kind.plain() { out_rate } else { inner_rate(out_rate) });
        let dt = 1.0 / self.rate as f32; let follow = |hz: f32| 1.0 - (-TAU as f32 * hz * dt).exp_s(); let p = &self.plan;
        self.fixed = Fixed { mouth: 1.0 - (-TAU as f32 * 2.0 * p.cutoff.min(4500.0) as f32 * dt).exp_s(), wall: follow(front(kind).2), bell: follow(p.cutoff as f32), above: follow(9000.0), front: front(kind), ahead: (AHEAD * self.rate) as usize, away: (AWAY * self.rate) as f32 };
        self.known = [Known::NOTHING; 2];
        self.air = Air::new(); self.half = Half::new(); self.rng = Rng::new(0x3e1d); self.next_note = None;
        (self.f, self.f_now, self.was_hz, self.ratio, self.bend) = (440.0, 440.0, 440.0, 1.0, 1.0);
        self.airy = 1.0;
        (self.vibrato_hz, self.lips, self.lips_now, self.force, self.level, self.now_level) = (5.2, 0.84, 0.84, 0.5, 1.0, 1.0);
        (self.edge, self.slur) = ([1.2, 2.0, 0.3], way_to_slur(kind));
        (self.long, self.long_now, self.calm, self.crest, self.crest_now, self.astray) = (1.0, 1.0, 1.0, 1.0, 1.0, 1.0);
        self.due = (AWAY * self.rate) as f32; self.share = (0, (1.0, 0.0), (1.0, 0.0), 0.0);
    }

    pub fn note(&mut self, learnt: &Learnt, velocity: f64, legato: bool) {
        // What still sounds is first stopped by the tongue, which takes a moment. Then the tube changes and the new note begins.
        let stops = self.next_note.is_some() || !(legato && self.on) && self.breath > 1e-6;
        if stops { if self.next_note.is_none() { self.closing = (TONGUE * self.rate as f32) as u32; } self.next_note = Some((*learnt, velocity)); self.then = 1.0; self.on = true; return; }
        self.now = *learnt; self.bend = 1.0; self.start(velocity, legato);
    }
    /// What changes with the strength of the breath.
    fn blow(&mut self, velocity: f64) {
        let Learnt { ratio, low, high, crest, size, .. } = &self.now; self.crest = crest[0] + (crest[1] - crest[0]) * ((velocity as f32 - 0.65) / 0.3).clamp(0.0, 1.0);
        let velocity = if matches!(self.kind, Pipe | StoppedPipe) { 0.6 } else { velocity };
        self.loud = velocity as f32;
        // A reed and a jet sound only from some breath on. Notes softer than that get quieter, with the breath kept just above it.
        let velocity = if self.plan.way == Way::Lips { velocity } else { velocity.max(0.1) };
        // A breath of more than the reed can bear shuts it for good, unless the tube already swings. On a larger instrument, or bent down, that takes longer than
        // the breath takes to come, so there the player stays below, fully so from two semitones on.
        let lower = (size * self.bend) as f32;
        let high = if self.plan.way == Way::Reed && lower < 1.0 { high - (high - SHUTS).max(0.0) * ((1.0 - lower) / 0.109).min(1.0) } else { *high };
        let force = low + (high - low) * velocity as f32;
        let soft = (0.6 - velocity) / 0.4; self.ratio = (ratio[1] + if soft > 0.0 { (ratio[0] - ratio[1]) * soft } else { (ratio[1] - ratio[2]) * soft }) * size;
        self.ratio *= self.bend;
        // To bend a note the player presses the reed more or less with the lips, and its own pitch moves with that of the tube. An instrument of another
        // size has a reed of that size. Faster than this the sum of its steps would not follow it.
        self.reed = ((TAU * self.plan.reed_hz) as f32 * (1.0 / self.rate as f32) * (size * self.bend) as f32).min(0.5);
        let v = force; self.force = v;
        self.target = match self.plan.way { Way::Reed => 0.50 + 0.28 * v, Way::Jet => 1.0, Way::Lips => 1.0 + 1.3 * v * v.sqrt() };
    }
    /// While a note lasts: another breath, and a bend by a factor, reached after so many samples of the output. False while the tube still changes.
    pub fn lead(&mut self, velocity: f64, bend: f64, samples: u32) -> bool {
        if !self.on { return true; }
        // The lips are set for the note to come before it begins.
        if self.next_note.is_some() { self.then = bend; return false; }
        if self.air.moves() { return false; }
        let was = self.ratio; self.bend = bend; self.blow(velocity);
        // The tube gets no longer than f32 can follow. Near 3 Hz the force that brings its lowest mode back in a sample is less than the last digit
        // of the pressure, which then stays where it is and keeps the lips swinging after the breath has stopped.
        let low = self.rate / 20_000.0 / self.now.modes[0].hz;
        if self.ratio < low { self.ratio = low.min(self.ratio / bend); }
        if self.ratio != was {
            self.air.bend(self.ratio as f32, samples << self.over as u32);
            // The push that leads the attack goes on from where it is. Or else, while the pitch rises, it would push too fast, into another mode.
            self.shift += (self.age as f64 / self.rate * self.f * (was - self.ratio) * self.astray as f64) as f32; self.shift -= self.shift.floor();
        }
        true
    }
    /// A note that was let go in this moment is held after all, because a slur goes on from it.
    pub fn hold(&mut self) { self.on = true; }
    pub fn kind(&self) -> Kind { self.kind }
    pub fn learnt(&self) -> &Learnt { &self.now }
    pub fn sounds(&self) -> bool { self.on || self.breath > 1e-6 }
    fn start(&mut self, velocity: f64, legato: bool) {
        let slur = legato && self.on;
        // In the tube of a reed or a flute the note before rings on while the tongue holds the breath back.
        let sounds = self.plan.way != Way::Lips && !slur && self.breath > 1e-6;
        let was = self.at;
        self.blow(velocity);
        let Learnt { modes, at, level, lips, midi, .. } = &self.now;
        self.lips = *lips;
        // The soft lip on a reed takes high sound away, so the modes above the note answer less and it does not jump up.
        let soft = |i: usize| if self.plan.way == Way::Reed && i > *at { *lips as f64 } else { 1.0 };
        let count = modes.iter().take_while(|m| m.hz > 0.0).count();
        let modes: [Mode; MODES] = core::array::from_fn(|i| { let m = &modes[i]; Mode { peak: m.peak * soft(i), out: m.out.signum() * m.out.abs().min(3.0) * (m.hz / 1000.0) / (1.0 + (m.hz / self.plan.cutoff).powi(2)).sqrt(), ..*m } });
        // The higher the note, the smaller the part of the lips that swings.
        let middle = match self.kind { Trumpet => 66.0, Trombone => 54.0, Horn => 57.0, _ => 42.0 };
        self.flow = (self.plan.zeta * (-0.8 * (*midi as f64 - middle) / 12.0).exp2_s()) as f32;
        self.f = modes[*at].hz; self.kick = 1.0 / modes[*at].peak as f32;
        self.level = *level;
        // Another register, or a reed tongued anew while its tube rings: what rang beside the note dies away.
        if slur && was != *at || sounds { self.dying = ((1.5 / self.f).max(0.012) * self.rate) as u32; }
        // Within a register the holes of a flute open and close one after the other, so the tube grows or shrinks and a mode stays what it is. From one
        // register to the other nearly all change at once, and the wave goes over into the mode that is most like it, the nearest in pitch: from
        // C♯5 to D5 the first mode becomes the second one of a tube that is twice as long.
        if !slur { self.order = core::array::from_fn(|i| i); self.sharing = 0; }
        else if was != *at && self.plan.way == Way::Jet {
            let rings = self.was_hz; let old = self.place; let off = |m: &Mode| (m.hz / rings).log2_s().abs();
            let near = (0..count).min_by(|a, b| off(&modes[*a]).total_cmp(&off(&modes[*b]))).unwrap();
            let other = self.order.iter().position(|m| *m == near).unwrap(); self.order.swap(old, other);
            if near != *at {
                // The two waves have something in common along the shorter tube, unless one is as long as the other.
                let (a, b) = (rings, modes[*at].hz); let (long, longer) = ((was + 1) as f64 / a, (*at + 1) as f64 / b); let l = long.min(longer);
                let wave = |k: f64| if k.abs() < 1e-6 { l } else { (k * l).sin_s() / k };
                let share = (wave(0.5 * TAU * (a - b)) + wave(0.5 * TAU * (a + b))) / longer;
                let turn = |hz: f64| { let (s, c) = (TAU * hz * self.ratio / self.rate).sin_cos_s(); (s as f32, c as f32) };
                // The fingers need a millisecond for the last bit of their way, in which a hole closes.
                self.sharing = (0.001 * self.rate) as u32; self.share = (old, turn(a), turn(b), share as f32 / self.sharing as f32);
            }
        }
        self.was_hz = modes[*at].hz;
        // Valves and slide make the tube longer, and a wave has more way to grow steep on.
        if self.plan.way == Way::Lips { self.long = (horn(self.kind).0 * (*at + 1) as f64 / self.f) as f32; }
        let place = self.order.iter().position(|m| m == at).unwrap();
        self.given = self.order.map(|m| modes[m]);
        self.air.tune(&self.given, self.ratio, self.rate, if slur { (self.slur[3] as f64 * self.rate) as u32 } else if self.on || sounds { (0.004 * self.rate) as u32 } else { 0 });
        (self.at, self.place) = (*at, place);
        self.lead = if slur { self.slur[0] } else { 0.0 }; // Free lips open for a moment when the note goes over into another register, and wider for the lower one, which takes more air.
        self.puff = if !slur || was == self.at || matches!(self.kind, Recorder | PanFlute) { 0.0 } else if was > self.at { 2.0 } else { 1.0 };
        // The push of a lip that swings above its own pitch is opposite to where it stands.
        if slur { self.turn = (-self.x).atan2_s(-self.v) / TAU as f32; }
        if self.plan.way == Way::Reed { if slur { self.age = 0; } else { self.attack(); } }
        else {
            self.age = 0; self.tongue = if slur { 0.0 } else { 1.0 };
            if sounds { self.breath = 0.0; }
            else if !slur { self.breath = 0.0; self.half = Half::new(); self.hp = [0.0; 4]; self.air.hush(); self.delay.fill(0.0); self.last = Default::default(); (self.x, self.v) = (0.0, 0.0); self.dying = 0; (self.due, self.sent, self.wall, self.ahead, self.most, self.calm) = ((AWAY * self.rate) as f32, 0.0, [0.0; 3], [0.0; 1024], 0.0, 1.0); }
        }
        if !slur { if !sounds { self.begins = true; self.loud_now = self.loud; } self.f_now = self.f as f32; (self.lips_now, self.flow_now, self.crest_now, self.long_now) = (self.lips, self.flow, self.crest, self.long); }
        self.on = true; self.shift = 0.0;
    }
    /// A note let go before the tongue has made way for it still begins, and ends at once.
    pub fn off(&mut self) { self.on = false; }
    /// The tongue leaves the reed.
    fn attack(&mut self) { self.age = 0; self.tongue = 1.0; self.breath *= 0.25; self.gate = 0.0; }

    /// Writes the wave from `old` to `new` where it arrives at the bell, between `last` and `due` samples from now, and gives what arrives there now.
    #[inline(always)]
    fn send(&mut self, last: f32, due: f32, old: f32, new: f32) -> f32 {
        if due > last {
            let per = (new - old) / (due - last);
            let mut at = last.floor() + 1.0;
            if self.falls { let i = self.pos.wrapping_add(at as usize); let (was, is) = (self.delay[i.wrapping_sub(1) & 8191], old + per * (at - last)); self.delay[i & 8191] = is + (was - is) * (last - last.floor()); at += 1.0; }
            while at <= due { self.delay[self.pos.wrapping_add(at as usize) & 8191] = old + per * (at - last); at += 1.0; }
        }
        self.falls = due <= last || self.falls && due.floor() == last.floor();
        let y = self.delay[self.pos & 8191];
        self.pos = self.pos.wrapping_add(1);
        y
    }

    #[inline]
    fn step(&mut self) -> f32 {
        let dt = 1.0 / self.rate as f32;
        if self.closing > 0 { self.closing -= 1; self.gate = (self.gate - dt / TONGUE).max(0.0); if self.closing == 0 { if let Some((learnt, velocity)) = self.next_note.take() { let held = self.on; self.now = learnt; self.bend = self.then; self.start(velocity, false); self.on = held; } } } else { self.gate = (self.gate + dt / 0.006).min(1.0); }
        let p = &self.plan;
        self.age = self.age.saturating_add(1);
        let t = self.age as f32 * dt;
        let rise = if self.on { p.start as f32 * (1.3 - 0.7 * self.loud) } else { 0.022 };
        self.phase += self.vibrato_hz * dt; if self.phase > 1.0 { self.phase -= 1.0; }
        let deep = self.vibrato * ((t - 0.25) / 0.4).clamp(0.0, 1.0); let sway = if deep == 0.0 { 0.0 } else { deep * sine(self.phase) };
        let goal = if self.on { self.target * (1.0 + sway * 0.10) } else { 0.0 };
        self.breath += (goal - self.breath) * (dt / rise).min(1.0);
        let glide = dt / self.slur[2]; self.loud_now += (self.loud - self.loud_now) * (dt / 0.004); self.f_now += (self.f as f32 - self.f_now) * glide; self.lips_now += (self.lips - self.lips_now) * glide; self.crest_now += (self.crest - self.crest_now) * glide; self.long_now += (self.long - self.long_now) * (dt / 0.012); self.flow_now += (self.flow - self.flow_now) * glide;
        self.lead *= 1.0 - dt / self.slur[1]; self.puff *= 1.0 - dt / 0.03; self.turn += self.f_now * self.ratio as f32 * dt; self.turn -= self.turn.floor();
        if self.dying > 0 { self.dying -= 1; self.air.quieten(self.place, 1.0 - dt / self.slur[4]); }
        if self.sharing > 0 { self.sharing -= 1; let (from, a, b, part) = self.share; self.air.share(from, a, self.place, b, part); }
        let white = self.rng.next_bipolar();
        self.noise[0] += (white - self.noise[0]) * 0.25;
        self.noise[1] += (self.noise[0] - self.noise[1]) * 0.03;
        let hiss = self.noise[0] - self.noise[1];
        self.noise[2] += (white - self.noise[2]) * 0.0004;
        self.tongue *= 1.0 - dt / if p.way == Way::Lips { 0.045 } else { 0.018 };
        match p.way {
            Way::Reed => {
                let gamma = self.breath * (1.0 + p.noise as f32 * hiss * (self.airy.min(1.0) + 4.0 * self.tongue) + self.noise[2] * 0.6);
                // A push at the pitch of the note leads the attack, or it would start in another register now and then.
                // So small a push would not change the number any more.
                let push = (0.8 * self.tongue + self.lead) * self.breath; let gamma = if push.abs() < 1e-8 * gamma.abs() { gamma } else { gamma + push * (t * (self.f * self.ratio * TAU) as f32 + TAU as f32 * self.shift).sin_s() };
                let a = self.air.at_once + 0.3;
                // The tongue lies on the reed at first.
                let open = (1.0 + self.x).max(0.0);
                let zeta = p.zeta as f32 * (0.8 + 0.4 * self.force) * if self.closing > 0 { self.gate * self.gate * (3.0 - 2.0 * self.gate) } else { self.gate };
                let e = gamma - self.air.coming;
                let b = a * zeta * open;
                let s = 0.5 * ((b * b + 4.0 * e.abs()).sqrt() - b);
                let delta = s * s * e.signum();
                let flow = zeta * open * s * e.signum();
                let (_, out) = self.air.process(flow);
                let w = self.reed;
                let push = -delta - self.x - self.v / p.reed_q as f32;
                self.v += w * push; self.x += w * self.v;
                // Against the mouthpiece it stops.
                if self.x < -1.05 { self.x = -1.05; self.v *= -0.1; }
                // Air that slips past the lips is heard outside and does not stir the tube.
                (out + p.noise as f32 * hiss * (self.airy - 1.0).max(0.0) * self.breath * LEAK) * (0.25 + 0.75 * self.loud_now)
            }
            Way::Jet => {
                let blow = self.breath * (1.0 + self.puff) * (0.75 + 0.35 * self.force) * (1.0 + 0.03 * self.noise[2] * 20.0) * self.held();
                // The jet takes half a period across the mouth and then blows outside where it went in, so it feeds the lowest mode and
                // works against the second. Blown harder it is there sooner.
                let lag = (0.5 / (self.f_now * self.ratio as f32) * self.rate as f32 / (0.9 + 0.2 * blow) * self.lips / 0.84).clamp(2.0, 8000.0);
                // It cannot follow quick turns, and that lag is part of its travel.
                let corner = self.f_now * self.ratio as f32 * (1.6 + 1.6 * self.force);
                let [quick, lags] = &mut self.known;
                let k = quick.get([corner, 0.0], || 1.0 - (-TAU as f32 * corner * dt).exp_s());
                let late = lags.get([corner, self.f_now], || 2.0 * (self.f_now * self.ratio as f32 / corner).atan_s() / (TAU as f32 * self.f_now * self.ratio as f32) * self.rate as f32);
                let lag = (lag - late).max(2.0);
                let whole = lag as usize; let part = lag - whole as f32;
                let at = |d: usize| self.delay[self.pos.wrapping_sub(d) & 8191];
                let eta = at(whole) + (at(whole + 1) - at(whole)) * part;
                let eta = eta + p.noise as f32 * hiss * (4.0 * self.airy.min(1.0) + 6.0 * self.tongue);
                self.last[1] += (eta - self.last[1]) * k; self.last[2] += (self.last[1] - self.last[2]) * k; let eta = self.last[2];
                let [soft, hard, off] = self.edge;
                let drive = soft + hard * self.force + 0.8 * self.tongue + self.lead;
                let jet = (drive * eta * 1.6 + off).tanh_s() * blow;
                // The jet pushes the air in the mouth hole back and forth.
                let push = -jet;
                let c = self.air.coming;
                // What it loses there, at most all of the pressure: more would throw the air back, harder each time, while a tube becomes a much smaller one.
                let most = 2.0 / (self.kick * self.air.at_once);
                let v = self.air.process(self.kick * (1.5 * push - 0.5 * c * c.abs().min(3.0).min(most)));
                self.delay[self.pos & 8191] = v.0; self.pos = self.pos.wrapping_add(1);
                // The air swallows and scatters what is far above the cutoff of the holes.
                let k = self.fixed.mouth;
                self.hp[2] += (v.1 + hiss * (p.noise as f32 * self.airy) * blow * 0.5 - self.hp[2]) * k; self.hp[3] += (self.hp[2] - self.hp[3]) * k;
                self.hp[3] * (0.35 + 0.65 * self.loud_now)
            }
            Way::Lips => {
                let pm = self.breath * (1.0 + p.noise as f32 * hiss + self.noise[2] * 0.5);
                let a = self.air.at_once + 0.3;
                let open = (LIPS + self.x).max(0.0);
                let zeta = self.flow_now;
                let e = pm - self.air.coming;
                let b = a * zeta * open;
                let s = 0.5 * ((b * b + 4.0 * e.abs()).sqrt() - b);
                let flow = zeta * open * s * e.signum();
                let delta = s * s * e.signum();
                let (here, _) = self.air.process(flow);
                // Lips that the breath blows open; they buzz a little below the note.
                let w = TAU as f32 * self.f_now * self.ratio as f32 * self.lips_now * (1.0 + sway * 0.004 - 0.02 * self.tongue) * dt;
                let push = delta - self.x - self.v / p.reed_q as f32;
                // The player buzzes the note before the tube answers.
                let push = if self.lead < 1e-7 { push } else { push + self.lead * pm * sine(self.turn) };
                let push = if self.tongue < 1e-7 { push } else { push + self.tongue * 0.9 * pm * sine(t * self.astray * self.f as f32 * self.ratio as f32 + self.shift) };
                self.v += w * push; self.x += w * self.v;
                let shut = -LIPS; if self.x < shut { self.x = shut + (self.x - shut) * 0.4; self.v *= 0.92; }
                // Who blows louder holds the lips tighter too. So they swing as they do in a soft note, and only the pressure is higher: all above is in
                // units of the pressure that shuts the lips.
                let loud = self.loud_now; let pressure = if loud == self.loud { self.known[0].get([loud, 0.0], || (1.8 * (loud - 0.95)).exp2_s()) } else { swelling(F32x4::splat(loud)).to_array()[0] };
                // The wave that runs down the tube. Its crests are faster than its troughs, so a loud wave arrives with a steep front, which is what makes
                // loud brass bright. A front takes in what it overtakes. The wave is known 2 ms before it is sent, so that what follows can look ahead.
                let wave = 0.5 * (here + flow);
                let (steep, most, _) = self.fixed.front;
                // While one note goes over into the next the two waves pile up for a moment. The front gets no steeper than in a lasting note.
                let rise = wave - self.ahead[self.pos.wrapping_sub(1) & 1023]; self.ahead[self.pos & 1023] = wave; let wave = self.ahead[self.pos.wrapping_sub(self.fixed.ahead) & 1023];
                self.most = (self.most * (1.0 - dt / 0.1)).max(rise); let may = if self.kind == Trombone { 0.82 } else { 0.85 } * self.crest_now * self.breath * dt;
                self.calm += ((may / self.most.max(1e-9)).min(1.0) - self.calm) * (dt / 0.0004);
                // It grows with the pressure and with the way the wave runs. Once it has become a shock it only loses height.
                let steep = if self.plain { 0.0 } else { (steep * self.long_now * pressure).min(most * 2.2 / self.breath.max(1.0)) * self.calm * self.rate as f32 };
                let away = self.fixed.away; let last = self.due - 1.0; self.due = (away - wave * steep).clamp(2.0, 2.0 * away);
                let mut y = self.send(last, self.due, self.sent, wave);
                self.sent = wave;
                let k = self.fixed.wall;
                for w in &mut self.wall { *w += (y - *w) * k; y = *w; }
                // The bell lets the high part out.
                let k = self.fixed.bell;
                self.hp[0] += (y - self.hp[0]) * k;
                let high = y - self.hp[0];
                self.hp[1] += (high - self.hp[1]) * self.fixed.above;
                self.hp[1] * 0.6 * pressure * self.held()
            }
        }
    }
    /// How much the tongue lets through while it stops a note: of the breath of a flute, of the sound of brass.
    #[inline(always)]
    fn held(&self) -> f32 { if self.closing > 0 { 0.5 - 0.5 * (0.5 * TAU as f32 * self.closing as f32 / (TONGUE * self.rate as f32)).cos_s() } else { 1.0 } }
    #[inline]
    pub fn next(&mut self) -> f32 {
        let x = if self.over { let (a, b) = (self.step(), self.step()); self.half.next([a, a], [b, b])[0] } else { self.step() };
        self.heard(x)
    }
    /// What becomes of a sample at the rate of the output.
    #[inline]
    fn heard(&mut self, x: f32) -> f32 {
        let out = if self.over { 0.5 * self.rate } else { self.rate };
        // A note that needs more breath gets it only as the louder one before it fades, over some periods.
        let slow = if self.level > self.now_level { (self.f as f32 / (2.0 * out as f32)).min(0.002) } else { 0.002 };
        self.now_level += (self.level - self.now_level) * slow;
        let y = x * self.now_level;
        // What still rang when a new note began goes on as it was moving and comes to rest within some ms.
        if self.begins { self.begins = false; let turn = self.was[0] - self.was[1]; self.gap = [self.was[0] + turn - y, turn]; }
        else { let k = 1.0 / (0.002 * out as f32); self.gap[1] -= k * (2.0 * self.gap[1] + k * self.gap[0]); self.gap[0] += self.gap[1]; }
        let y = y + self.gap[0]; self.was = [y, self.was[0]];
        y
    }
}
/// Two to the power of `1.8 * (loud - 0.95)`, to 1e-6, while the breath of brass swells.
#[inline(always)]
fn swelling(loud: F32x4) -> F32x4 {
    let (c, one) = (F32x4::splat, F32x4::splat(1.0));
    let x = (loud - c(0.95)) * c(0.9 * core::f32::consts::LN_2);
    let y = one + x * (one + x * (c(1.0 / 2.0) + x * (c(1.0 / 6.0) + x * (c(1.0 / 24.0) + x * (c(1.0 / 120.0) + x * (c(1.0 / 720.0) + x * c(1.0 / 5040.0)))))));
    y * y
}
/// The strength of the breath at which the pressure in the mouth of a reed player comes to 0.99 of what holds the reed shut.
const SHUTS: f32 = 1.75;
/// The time in which the tongue stops a note, in s.
const TONGUE: f32 = 0.002;
/// What `probe_slur scan` found best, see `Wind::slur`.
fn way_to_slur(k: Kind) -> [f32; 5] {
    match (plan(k).way, k) {
        (_, Trombone) => [0.35, 0.04, 0.002, 0.006, 0.004],
        (_, Trumpet) => [0.33, 0.025, 0.003, 0.006, 0.0034],
        (_, Tuba) => [0.4, 0.08, 0.003, 0.006, 0.004],
        (Way::Lips, _) => [0.4, 0.03, 0.003, 0.006, 0.004],
        (_, Clarinet) => [0.96, 0.03, 0.004, 0.004, 0.016],
        (_, TenorSax) => [0.5, 0.04, 0.004, 0.0036, 0.02],
        (_, Bassoon) => [0.5, 0.06, 0.004, 0.0036, 0.008],
        (_, AltoSax) => [0.6, 0.04, 0.004, 0.006, 0.006],
        (Way::Reed, _) => [0.5, 0.04, 0.004, 0.0036, 0.02],
        // The mouthpiece of a recorder is fixed, so its player has only the breath. With free lips the jet can be made to swing much more.
        (_, Recorder) => [12.0, 0.05, 0.001, 0.003, 0.02],
        (_, PanFlute) => [2.0, 0.05, 0.004, 0.006, 1.0],
        _ => [25.0, 0.05, 0.001, 0.006, 0.02],
    }
}

/// How long a wave without pressure takes through the tube, and how long before it is sent it is known, in s: together the 7 ms by which brass sounds late.
const AWAY: f64 = 0.005;
const AHEAD: f64 = 0.002;
/// How much earlier the crest of a loud wave arrives at the bell of the open tube, in s per unit of pressure; how much at most in the loudest note; and above which pitch
/// the wall takes sound away, in Hz.
fn front(k: Kind) -> (f32, f32, f32) { match k { Trumpet => (1.42e-3, 1.58e-3, 2400.0), Trombone => (3.8e-3, 3.6e-3, 900.0), Horn => (5.1e-3, 4.0e-3, 1400.0), _ => (7.5e-3, 2.9e-3, 1450.0) } }
