//! What all fretted instruments have in common, for a host that plays any of them.
use crate::event::PlayEvent;

/// The most strings, or pairs of strings, of an instrument.
pub const MOST_STRINGS: usize = 6;

/// Where the notes are. String 1 is the first; those beyond `count` do not exist.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Fretboard {
    pub count: usize,
    /// With the capo.
    pub open: [f32; MOST_STRINGS],
    /// The highest fret above the capo that a chord may use.
    pub frets: [i32; MOST_STRINGS],
}

impl Fretboard {
    pub fn new(open: &[f32], frets: impl Fn(usize) -> i32) -> Self {
        let count = open.len().min(MOST_STRINGS);
        let mut board = Self { count, open: [0.0; MOST_STRINGS], frets: [0; MOST_STRINGS] };
        for (s, pitch) in open[..count].iter().enumerate() {
            (board.open[s], board.frets[s]) = (*pitch, frets(s));
        }
        board
    }
}

pub trait Instrument {
    /// Sets a parameter by its number, from 1. Unknown ones are ignored.
    fn set(&mut self, id: u32, value: f32);
    /// Lowest, highest and first value of a parameter.
    fn range(id: u32) -> Option<(f32, f32, f32)>
    where
        Self: Sized;
    fn prepare(&mut self, sample_rate: f32);
    fn reset(&mut self);
    fn handle_event(&mut self, event: PlayEvent);
    fn process_block(&mut self, left: &mut [f32], right: &mut [f32]);
    fn is_sounding(&self) -> bool;
    fn fretboard(&self) -> Fretboard;
    /// The string, from 0, on which this note sounds.
    fn string_of(&self, event_id: u64) -> Option<usize>;
    /// The pluck position is that of the parameter again, after a `Timbre` or `ControllerPickPosition`.
    fn free_pick_position(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fretboard_has_only_its_own_strings() {
        let board = Fretboard::new(&[69.0, 64.0, 60.0, 67.0], |s| 12 + s as i32);
        assert_eq!((board.count, board.open[3], board.frets[3], board.frets[4]), (4, 67.0, 15, 0));
    }
}
