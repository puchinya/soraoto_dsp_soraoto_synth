//! The electric guitar, the basses, the ukulele and their relatives, played from notes: one of them at a time, in one place in memory.
//! Three or more notes that start together are a stroke of the hand over the strings.
#![cfg_attr(not(test), no_std)]

mod hand;

use acoustic_bass_core::AcousticBassEngine;
use banjo_core::BanjoEngine;
use core::mem::{size_of, MaybeUninit};
use electric_bass_core::ElectricBassEngine;
use electric_guitar_core::ElectricGuitarEngine;
pub use hand::Hand;
use mandolin_core::MandolinEngine;
use plucked_string_core::instrument::Instrument;
pub use plucked_string_core::strum::StrumParams;
use soraoto_dsp::Zeroed;
use twelve_string_core::TwelveStringEngine;
use ukulele_core::UkuleleEngine;
use upright_bass_core::UprightBassEngine;

/// The most parameters of one instrument.
pub const MOST_PARAMS: usize = 25;
/// Number of the volume of an instrument. The synthesizer has one of its own.
pub const VOLUME: u32 = 1;

#[derive(Copy, Clone, Debug, PartialEq)]
#[repr(u8)]
pub enum Kind {
    ElectricGuitar,
    ElectricBass,
    AcousticBass,
    UprightBass,
    Ukulele,
    Mandolin,
    TwelveString,
    Banjo,
}

const fn larger(a: usize, b: usize) -> usize {
    if a > b { a } else { b }
}

macro_rules! instruments {
    ($($kind:ident $module:ident $engine:ident $params:literal $strummed:literal),* $(,)?) => {
        const PLACE: usize = { let most = 0; $(let most = larger(most, size_of::<$engine>());)* most };

        impl Kind {
            pub const ALL: [Self; 8] = [$(Self::$kind),*];
            /// How many parameters it has. Their numbers start at 1.
            pub const fn params(self) -> usize {
                match self { $(Self::$kind => $params),* }
            }
            /// Whether a chord is a stroke.
            pub const fn strummed(self) -> bool {
                match self { $(Self::$kind => $strummed),* }
            }
            /// Lowest, highest and first value of a parameter.
            pub fn range(self, id: u32) -> Option<(f32, f32, f32)> {
                match self { $(Self::$kind => <$engine as Instrument>::range(id)),* }
            }
        }

        impl Place {
            /// # Safety
            /// `build` has to have made this kind here.
            unsafe fn instrument(&mut self, kind: Kind) -> &mut dyn Instrument {
                match kind { $(Kind::$kind => &mut *self.0.as_mut_ptr().cast::<$engine>()),* }
            }
            fn build(&mut self, kind: Kind) {
                match kind { $(Kind::$kind => {
                    const { assert!(core::mem::align_of::<$engine>() <= core::mem::align_of::<Place>()) };
                    // SAFETY: the place is large enough and aligned for each engine, and none of them needs `Drop`.
                    let slot = unsafe { &mut *self.0.as_mut_ptr().cast::<MaybeUninit<$engine>>() };
                    let first = <$engine as Instrument>::range(2).map_or(0.0, |r| r.2);
                    $engine::init(slot, $module::profile::Model::from_index(first as i32));
                }),* }
            }
        }
    };
}

instruments! {
    ElectricGuitar electric_guitar_core ElectricGuitarEngine 22 true,
    ElectricBass electric_bass_core ElectricBassEngine 25 false,
    AcousticBass acoustic_bass_core AcousticBassEngine 22 false,
    UprightBass upright_bass_core UprightBassEngine 20 false,
    Ukulele ukulele_core UkuleleEngine 20 true,
    Mandolin mandolin_core MandolinEngine 23 true,
    TwelveString twelve_string_core TwelveStringEngine 25 true,
    Banjo banjo_core BanjoEngine 23 true,
}

#[repr(C, align(16))]
struct Place([MaybeUninit<u8>; PLACE]);

/// Lives in zeroed memory, because it is too large for a stack. `select` makes it ready.
pub struct Fretted {
    place: Place,
    kind: Kind,
    /// The place has this kind. A flag, because zeroed memory must say no.
    ready: bool,
    sample_rate: f32,
    /// Something was played that has not died away, in the strings or in the body.
    sounds: bool,
    /// What each parameter was set to last. NaN is equal to nothing.
    given: [f32; MOST_PARAMS],
    hand: Hand,
}

// SAFETY: numbers, flags, arrays and options of them, and enums that all have a value 0. Until it is ready nothing looks into the place.
unsafe impl Zeroed for Fretted {}

impl Fretted {
    /// Takes this instrument into the hand. It is silent afterwards and waits for `set`.
    pub fn select(&mut self, kind: Kind, sample_rate: f32) {
        if self.ready && self.kind == kind && self.sample_rate == sample_rate {
            return self.reset();
        }
        self.place.build(kind);
        (self.kind, self.ready, self.sample_rate, self.given) = (kind, true, sample_rate, [f32::NAN; MOST_PARAMS]);
        let bpm = self.hand.bpm;
        self.sounds = false;
        self.hand = Hand::new(sample_rate);
        self.hand.bpm = if bpm > 0.0 { bpm } else { 120.0 };
        // SAFETY: it was built above.
        unsafe { self.place.instrument(kind) }.prepare(sample_rate);
    }

    fn with<T>(&mut self, f: impl FnOnce(&mut dyn Instrument, &mut Hand) -> T) -> Option<T> {
        // SAFETY: when it is ready, `kind` is what `select` built.
        self.ready.then(|| f(unsafe { self.place.instrument(self.kind) }, &mut self.hand))
    }

    pub fn reset(&mut self) {
        self.sounds = false;
        self.with(|x, hand| {
            x.reset();
            hand.reset();
        });
    }

    /// The parameters from number 2 on, in order. Costs next to nothing when they stayed the same.
    pub fn set(&mut self, values: &[f32], strum: StrumParams, slap: bool) {
        for (i, value) in values.iter().enumerate().take(MOST_PARAMS) {
            if self.given[i] != *value {
                self.given[i] = *value;
                self.with(|x, _| x.set(VOLUME + 1 + i as u32, *value));
            }
        }
        (self.hand.strum, self.hand.strummed, self.hand.slap) = (strum, self.kind.strummed(), slap);
    }

    pub fn tempo(&mut self, bpm: f32) {
        self.hand.bpm = bpm;
    }

    /// `articulation` is a number of the list in the descriptor, 0 or 1 for a plain note. `length` is in frames, 0 when
    /// nobody knows it.
    pub fn note_on(&mut self, id: u64, pitch: f32, velocity: f32, articulation: u32, length: u32) {
        self.sounds = self.ready;
        self.hand.note_on(id, pitch, velocity, articulation, length);
    }

    pub fn note_off(&mut self, id: u64, velocity: f32) {
        self.with(|x, hand| hand.note_off(x, id, velocity));
    }

    /// `expression`: 1 pitch in semitones, 2 pressure, 3 timbre, 4 volume, which only counts at the start of a note.
    pub fn express(&mut self, id: u64, expression: u32, value: f32) {
        self.with(|x, hand| hand.express(x, id, expression, value));
    }

    pub fn silent(&self) -> bool {
        !self.sounds
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.sounds {
            left.fill(0.0);
            right.fill(0.0);
            return;
        }
        let strings = self.with(|x, hand| {
            hand.process(x, left, right);
            !hand.idle() || x.is_sounding()
        });
        // The body rings a little longer than the strings. Below -120 dB nobody hears it.
        self.sounds = strings == Some(true) || left.iter().chain(&*right).any(|x| x.abs() > 1e-6);
    }
}

#[cfg(test)]
mod tests;
