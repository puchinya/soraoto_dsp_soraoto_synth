//! Strings that are fretted and picked together, such as the pairs of a mandolin or of a twelve-string guitar.
//!
//! Every string is a whole [`StringPlayer`]. They stand on the same bridge, so the instrument must give all of them the speed that the
//! force of all of them causes. The rest follows from that: strings that swing together lose their energy to the body quickly, and
//! strings that swing against each other hardly at all. Hence the beats and the decay in two stages (Weinreich 1977, Woodhouse 2022).

use crate::event::PlayEvent;
use crate::fretted_string::FrettedStringSpec;
use crate::math::{clamp, Rng};
use crate::player::{Hands, Note, StringPlayer};
use crate::string_wg::{Articulation, PickDirection};

/// How the hand meets the strings of a course.
#[derive(Copy, Clone, Debug, Default)]
pub struct Stroke {
    /// Samples from one string to the next.
    pub gap: f32,
    /// Part of its speed that the pick keeps from one string to the next.
    pub keep: f32,
    /// Plucks the held note again, down and up in turn, after this many samples: 0 for no tremolo.
    pub again: f32,
    /// The hand stops the strings after this many samples: 0 for not at all.
    pub stop: f32,
}

#[derive(Clone)]
pub struct Course<const LEN: usize, const N: usize> {
    /// A downstroke meets the first one first.
    pub players: [StringPlayer<LEN>; N],
    /// What each string sounds above the pitch of the note, in semitones.
    pub offset: [f32; N],
    /// How hard the hand meets each string, as a part of the velocity.
    pub level: [f32; N],
    note: Note,
    stroke: Stroke,
    /// Samples until a string is met, the stroke comes back and the hand stops the strings: 0 for not.
    wait: [u32; N],
    again: u32,
    stop: u32,
    /// Samples until the first of these, so that a sample costs one comparison, and how many it was at first.
    next: u32,
    span: u32,
    /// Of the first stroke. Those of a tremolo lie around it.
    velocity: f32,
    repeated: bool,
}

const SILENCE: Note = Note {
    event_id: 0, pitch: 0.0, stop: 0.0, velocity: 0.0, articulation: Articulation::Normal, direction: PickDirection::Down, harmonic_node: 0,
};

impl<const LEN: usize, const N: usize> Course<LEN, N> {
    pub fn new(spec: FrettedStringSpec, roughness: f32) -> Self {
        Self {
            players: core::array::from_fn(|_| StringPlayer::new(spec, roughness)),
            offset: [0.0; N],
            level: [1.0; N],
            note: SILENCE,
            stroke: Stroke { gap: 0.0, keep: 0.0, again: 0.0, stop: 0.0 },
            wait: [0; N],
            again: 0,
            stop: 0,
            next: 0,
            span: 0,
            velocity: 0.0,
            repeated: false,
        }
    }

    /// Makes a course at `at`, where nothing has to be yet, without a copy of it on the stack.
    ///
    /// # Safety
    /// `at` must be valid for writes and aligned.
    pub unsafe fn init_at(at: *mut Self, spec: FrettedStringSpec, roughness: f32) {
        // What is not written below starts at zero, as in `new`.
        at.write_bytes(0, 1);
        for i in 0..N {
            StringPlayer::init_at(&raw mut (*at).players[i], spec, roughness);
        }
        (&raw mut (*at).level).write([1.0; N]);
        (&raw mut (*at).note).write(SILENCE);
    }

    pub fn reset(&mut self) {
        for p in &mut self.players {
            p.reset();
        }
        self.note = SILENCE;
        (self.wait, self.again, self.stop, self.next, self.span) = ([0; N], 0, 0, 0, 0);
        (self.velocity, self.repeated) = (0.0, false);
    }

    pub fn event_id(&self) -> u64 {
        self.note.event_id
    }

    pub fn is_awake(&self) -> bool {
        self.next > 0 || self.players.iter().any(|p| p.string.is_awake())
    }

    pub fn is_busy(&self) -> bool {
        self.next > 0 || self.players.iter().any(|p| p.is_busy())
    }

    /// What the strings together set against the motion of the bridge.
    pub fn impedance(&self) -> f32 {
        self.players.iter().map(|p| p.string.impedance()).sum()
    }

    pub fn start(&mut self, n: &Note, stroke: Stroke, h: &Hands, rng: &mut Rng) {
        (self.note, self.stroke, self.velocity, self.repeated) = (*n, stroke, n.velocity, false);
        (self.again, self.stop) = (0, stroke.stop as u32);
        let legato = matches!(n.articulation, Articulation::Hammer | Articulation::Pull | Articulation::Slide | Articulation::Gliss);
        // A finger that frets or stops them is on all strings at once.
        let together = n.articulation == Articulation::Mute || (legato && self.players.iter().any(|p| p.string.is_awake()));
        self.meet(if together { 0.0 } else { stroke.gap }, h, rng);
        if stroke.again > 0.0 {
            self.again = Self::uneven(stroke.again, rng);
        }
        self.look_ahead();
    }

    fn uneven(samples: f32, rng: &mut Rng) -> u32 {
        (samples * (1.0 + 0.05 * rng.next_bipolar())) as u32 + 1
    }

    /// The pick reaches the first string now, and the others in turn.
    fn meet(&mut self, gap: f32, h: &Hands, rng: &mut Rng) {
        for i in 0..N {
            let place = if self.note.direction == PickDirection::Up { N - 1 - i } else { i };
            self.wait[i] = (gap * place as f32) as u32;
            if self.wait[i] == 0 {
                self.play(i, place, h, rng);
            }
        }
    }

    fn play(&mut self, string: usize, place: usize, h: &Hands, rng: &mut Rng) {
        let mut n = self.note;
        n.pitch += self.offset[string];
        n.velocity *= self.level[string];
        for _ in 0..place {
            n.velocity *= self.stroke.keep;
        }
        if self.repeated {
            self.players[string].pluck_again(&n, h, rng);
        } else {
            self.players[string].start(&n, h, rng);
        }
    }

    fn look_ahead(&mut self) {
        self.next = self.wait.iter().chain([&self.again, &self.stop]).copied().filter(|t| *t > 0).min().unwrap_or(0);
        self.span = self.next;
    }

    /// Takes the samples that have passed off everything that is still to come.
    fn settle(&mut self) {
        let passed = self.span - self.next;
        for t in self.wait.iter_mut().chain([&mut self.again, &mut self.stop]) {
            *t = t.saturating_sub(passed);
        }
        self.span = self.next;
    }

    #[cold]
    fn moment(&mut self, h: &Hands, rng: &mut Rng) {
        let (before, stop, again) = (self.wait, self.stop, self.again);
        self.settle();
        for i in 0..N {
            if before[i] > 0 && self.wait[i] == 0 {
                self.play(i, if self.note.direction == PickDirection::Up { N - 1 - i } else { i }, h, rng);
            }
        }
        if stop > 0 && self.stop == 0 {
            self.stop_hard();
        }
        if again > 0 && self.again == 0 {
            self.repeated = true;
            let down = self.note.direction == PickDirection::Up;
            self.note.direction = if down { PickDirection::Down } else { PickDirection::Up };
            // No two strokes are the same, and the way up is lighter.
            self.note.velocity = clamp(self.velocity * if down { 1.0 } else { 0.9 } * (1.0 + 0.08 * rng.next_bipolar()), 0.02, 1.0);
            self.again = Self::uneven(self.stroke.again, rng);
            self.meet(self.stroke.gap, h, rng);
        }
        self.look_ahead();
    }

    pub fn release(&mut self, velocity: f32, h: &Hands) {
        self.settle();
        (self.wait, self.again) = ([0; N], 0);
        self.look_ahead();
        for p in &mut self.players {
            p.release(velocity, h);
        }
    }

    pub fn stop_hard(&mut self) {
        (self.wait, self.again, self.stop, self.next) = ([0; N], 0, 0, 0);
        for p in &mut self.players {
            p.stop_hard();
        }
    }

    pub fn express(&mut self, e: &PlayEvent) {
        for p in &mut self.players {
            p.express(e);
        }
    }

    /// Moves the strings on by one sample. Returns their force on the bridge together. Follow it with [`move_bridge`](Self::move_bridge).
    #[inline]
    pub fn tick(&mut self, h: &Hands, rng: &mut Rng) -> [f32; 2] {
        if self.next > 0 {
            self.next -= 1;
            if self.next == 0 {
                self.moment(h, rng);
            }
        }
        let mut force = [0.0; 2];
        for p in &mut self.players {
            let f = p.tick([0.0; 2], h, rng);
            force[0] += f[0];
            force[1] += f[1];
        }
        force
    }

    #[inline]
    pub fn move_bridge(&mut self, speed: [f32; 2]) {
        for p in &mut self.players {
            p.string.move_bridge(speed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fretted_string::{Neck, NeckSurface};
    use crate::math::midi_to_hz;

    const SR: f32 = 48_000.0;
    const HANDS: Hands = Hands {
        force_n: 2.0, pluck_m: 0.05, longest_pull_s: 0.004, slap_m: 0.15, slap_pulls: false, slap_speed: 2.0, pop_n: 4.0, pick_hardness: 0.6,
        pick_noise: 0.0, finger_mix: 0.0, fingertip: 1.0, palm_mute: 0.7, palm_mute_always: 0.0, let_ring: 0.0, vibrato_hz: 5.0,
        vibrato_cents: 20.0, tuning_drift_cents: 0.0, squeak: 0.0, idle_mute: 1.0,
    };

    fn pair() -> Box<Course<2048, 2>> {
        let c = 2.0 * 0.35 * midi_to_hz(69.0);
        let mut p = Box::new(Course::new(FrettedStringSpec {
            open_midi: 69.0, length_m: 0.35, mass_kg_per_m: 85.0 / (c * c), inharmonicity: 1.0e-4, decay: 0.3, decay_hf: 1.0e-7,
            stopped_decay: 0.3, stopped_decay_hf: 0.0, detune_cents: 0.0, turn_rate: 0.0, elasticity: 0.0,
            neck: Neck { surface: NeckSurface::Frets(20), nut_height_m: 0.0005, bridge_height_m: 0.0040, stiffness: 1.0e6, loss: 0.05 },
        }, 0.0));
        for p in &mut p.players {
            p.prepare(SR);
        }
        p
    }

    fn note(velocity: f32) -> Note {
        Note { event_id: 1, pitch: 69.0, stop: 0.0, velocity, articulation: Articulation::Normal, direction: PickDirection::Down, harmonic_node: 0 }
    }

    /// The bridge gives way like a damper of this mobility.
    fn run(c: &mut Course<2048, 2>, mobility: f32, sec: f32) -> Vec<f32> {
        let mut rng = Rng::new(1);
        let z = c.impedance();
        (0..(sec * SR) as usize).map(|_| {
            let f = c.tick(&HANDS, &mut rng)[0];
            let speed = mobility * f / (1.0 + mobility * z);
            c.move_bridge([speed, 0.0]);
            f - z * speed
        }).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    const PLAIN: Stroke = Stroke { gap: 0.0, keep: 1.0, again: 0.0, stop: 0.0 };

    #[test]
    fn two_equal_strings_decay_faster_than_two_that_disagree() {
        let left = |offset: f32| {
            let mut c = pair();
            c.offset = [0.5 * offset, -0.5 * offset];
            c.start(&note(0.3), PLAIN, &HANDS, &mut Rng::new(2));
            let x = run(&mut c, 0.02, 2.0);
            rms(&x[72_000..]) / rms(&x[..4800])
        };
        // 3 cents: what is left swings against each other, and sounds on softly.
        let (same, apart) = (left(0.0), left(0.03));
        assert!(apart > 3.0 * same, "{same} {apart}");
    }

    #[test]
    fn a_stroke_meets_one_string_after_the_other() {
        for (direction, first) in [(PickDirection::Down, 0), (PickDirection::Up, 1)] {
            let mut c = pair();
            c.start(&Note { direction, ..note(0.6) }, Stroke { gap: 80.0, ..PLAIN }, &HANDS, &mut Rng::new(2));
            run(&mut c, 0.0, 70.0 / SR);
            assert!(c.players[first].is_busy() && !c.players[1 - first].is_busy());
            run(&mut c, 0.0, 20.0 / SR);
            assert!(c.players[1 - first].is_busy());
        }
    }

    #[test]
    fn a_tremolo_goes_on_until_it_is_released() {
        let mut c = pair();
        c.start(&note(0.6), Stroke { gap: 60.0, keep: 0.9, again: 3600.0, stop: 0.0 }, &HANDS, &mut Rng::new(2));
        let x = run(&mut c, 0.02, 3.0);
        assert!(rms(&x[120_000..]) > 0.5 * rms(&x[..24_000]) && rms(&x[120_000..]) < 2.0 * rms(&x[..24_000]));
        c.release(0.5, &HANDS);
        run(&mut c, 0.02, 1.5);
        assert!(!c.is_awake());
    }

    #[test]
    fn the_hand_stops_a_chop() {
        let mut c = pair();
        c.start(&note(0.8), Stroke { gap: 60.0, keep: 0.9, again: 0.0, stop: 2400.0 }, &HANDS, &mut Rng::new(2));
        let x = run(&mut c, 0.02, 0.4);
        assert!(rms(&x[7200..]) < 0.02 * rms(&x[..2400]), "{} {}", rms(&x[7200..]), rms(&x[..2400]));
    }

    /// Without losses in the bridge the strings pass energy to and fro, but none is made.
    #[test]
    fn a_springy_bridge_makes_no_energy() {
        let mut c = pair();
        c.offset = [0.02, -0.02];
        c.start(&note(1.0), PLAIN, &HANDS, &mut Rng::new(2));
        let mut rng = Rng::new(1);
        let (z, mut speed, mut place, mut loud) = (c.impedance(), 0.0f32, 0.0f32, vec![]);
        for _ in 0..(4.0 * SR) as usize {
            // A mass on a spring, 700 Hz, solved with the strings.
            let f = c.tick(&HANDS, &mut rng)[0];
            let (m, k, h) = (0.05f32, 0.05 * 4400.0f32 * 4400.0, 1.0 / SR);
            speed = (speed + h / m * (f - k * place)) / (1.0 + h / m * z + h * h * k / m);
            place += h * speed;
            c.move_bridge([speed, 0.0]);
            loud.push(f);
        }
        assert!(rms(&loud[144_000..]) < 1.05 * rms(&loud[2400..50_400]));
    }
}
