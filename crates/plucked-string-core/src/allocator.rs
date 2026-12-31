/// Deterministic allocator for `N` strings (up to 32) in any tuning, also one that is not in the order of the pitch,
/// for when `string` is omitted (generic note / MIDI input).
/// Follows soraotoDSL §36 ascending priority:
/// 1. Feasible string with fret in [0, max_fret]
/// 2. Prefer inactive string over active string (avoid stealing ringing chord tones)
/// 3. Minimum absolute fret movement from last fret
/// 4. Minimum fret number
/// 5. Lowest string number (from 1)
#[derive(Copy, Clone, Debug)]
pub struct StringAllocator<const N: usize> {
    last_fret: [i32; N],
}

impl<const N: usize> StringAllocator<N> {
    pub const fn new() -> Self {
        Self {
            last_fret: [0; N],
        }
    }

    pub fn reset(&mut self) {
        self.last_fret = [0; N];
    }

    pub fn record_fret(&mut self, string_idx: usize, fret: i32) {
        if string_idx < N {
            self.last_fret[string_idx] = fret.clamp(0, 24);
        }
    }

    /// `open_midi`: the open pitch of string 1, string 2, ... including capo.
    /// `active_mask`: bit `s` is 1 if string `s` is currently sounding.
    /// Returns `(string_idx 0..N, fret 0..=max_fret)`.
    pub fn choose(
        &mut self,
        pitch_semitones: f32,
        open_midi: &[f32; N],
        active_mask: u32,
        max_fret: i32,
    ) -> (usize, i32) {
        let mut best: Option<(u8, i32, i32, usize, i32)> = None;
        for s in 0..N {
            let rel = pitch_semitones - open_midi[s];
            let fret = if rel >= 0.0 {
                (rel + 0.5) as i32
            } else {
                (rel - 0.5) as i32
            };
            if fret < 0 || fret > max_fret {
                continue;
            }
            let busy = if (active_mask & (1u32 << s)) != 0 { 1 } else { 0 };
            let move_cost = (fret - self.last_fret[s]).abs();
            let key = (busy, move_cost, fret, s, fret);
            let better = match best {
                None => true,
                Some(cur) => (key.0, key.1, key.2, key.3) < (cur.0, cur.1, cur.2, cur.3),
            };
            if better {
                best = Some(key);
            }
        }
        if let Some((_, _, _, s, fret)) = best {
            self.last_fret[s] = fret;
            return (s, fret);
        }
        // Out of standard fretboard range: clamp on the string with the highest or the lowest open pitch
        let (mut highest, mut lowest) = (0, 0);
        for s in 1..N {
            if open_midi[s] > open_midi[highest] {
                highest = s;
            }
            if open_midi[s] < open_midi[lowest] {
                lowest = s;
            }
        }
        if pitch_semitones >= open_midi[highest] {
            let fret = ((pitch_semitones - open_midi[highest]) as i32).clamp(0, max_fret);
            self.last_fret[highest] = fret;
            (highest, fret)
        } else {
            self.last_fret[lowest] = 0;
            (lowest, 0)
        }
    }

    /// Polyphonic fallback allocator (`string_mode = poly_fallback`):
    /// Prefers an idle fretboard-feasible string first; if all feasible strings are busy,
    /// allocates any currently idle string closest in open pitch to avoid voice stealing on
    /// dense keyboard/MIDI chords.
    pub fn choose_poly_fallback(
        &mut self,
        pitch_semitones: f32,
        open_midi: &[f32; N],
        active_mask: u32,
        max_fret: i32,
    ) -> (usize, i32) {
        let (s_strict, f_strict) = self.choose(pitch_semitones, open_midi, active_mask, max_fret);
        if (active_mask & (1u32 << s_strict)) == 0 {
            return (s_strict, f_strict);
        }
        // All feasible strings are busy -> pick the nearest inactive string to avoid cutting off active voices
        let mut best_idle: Option<(f32, usize, i32)> = None;
        for s in 0..N {
            if (active_mask & (1u32 << s)) != 0 {
                continue;
            }
            let rel = pitch_semitones - open_midi[s];
            let dist = if rel < 0.0 { -rel } else { rel };
            let fret = ((rel + 0.5) as i32).clamp(0, max_fret);
            let better = match best_idle {
                None => true,
                Some((d, _, _)) => dist < d,
            };
            if better {
                best_idle = Some((dist, s, fret));
            }
        }
        if let Some((_, s, fret)) = best_idle {
            self.last_fret[s] = fret;
            return (s, fret);
        }
        (s_strict, f_strict)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pitch in the range of the instrument lands on a string and a fret that give that pitch.
    fn all_pitches<const N: usize>(open: [f32; N], max_fret: i32) {
        let lowest = open.iter().cloned().fold(f32::MAX, f32::min) as i32;
        let highest = open.iter().cloned().fold(f32::MIN, f32::max) as i32;
        for poly in [false, true] {
            let mut a = StringAllocator::<N>::new();
            for p in lowest..=highest + max_fret {
                let (s, f) = if poly { a.choose_poly_fallback(p as f32, &open, 0, max_fret) } else { a.choose(p as f32, &open, 0, max_fret) };
                assert_eq!(open[s] + f as f32, p as f32, "string {s} fret {f}");
            }
            assert_eq!(a.choose((lowest - 5) as f32, &open, 0, max_fret).1, 0);
            assert_eq!(open[a.choose((lowest - 5) as f32, &open, 0, max_fret).0], lowest as f32);
            let (s, f) = a.choose((highest + max_fret + 5) as f32, &open, 0, max_fret);
            assert_eq!((open[s], f), (highest as f32, max_fret));
        }
    }

    #[test]
    fn any_tuning_plays_the_right_pitch() {
        all_pitches([43.0, 38.0, 33.0, 28.0], 24); // bass
        all_pitches([43.0, 38.0, 33.0, 28.0, 23.0], 24); // bass with a low B
        all_pitches([69.0, 64.0, 60.0, 67.0], 17); // ukulele, high G
        all_pitches([62.0, 59.0, 55.0, 50.0, 67.0], 22); // banjo, short fifth string
        all_pitches([76.0, 69.0, 62.0, 55.0], 20); // mandolin
    }

    #[test]
    fn a_chord_takes_a_string_for_each_note() {
        let open = [69.0, 64.0, 60.0, 67.0];
        let mut a = StringAllocator::<4>::new();
        let mut mask = 0u32;
        for p in [67.0, 60.0, 64.0, 72.0] {
            let (s, f) = a.choose(p, &open, mask, 12);
            assert_eq!(open[s] + f as f32, p);
            assert_eq!(mask & (1 << s), 0);
            mask |= 1 << s;
        }
    }
}
