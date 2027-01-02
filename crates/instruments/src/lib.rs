//! Full physical models of the bowed strings, winds, plucked strings, free reeds, struck bars and voices, and the players who play them from notes.
//! Everything lives in zeroed memory that the caller gives, and nothing is allocated.
#![cfg_attr(not(any(test, feature = "practice")), no_std)]
// The models were tuned as they are written, with tools that read them in this form.
#![allow(clippy::many_single_char_names, clippy::too_many_arguments)]

mod player;
pub mod bars;
pub mod bore;
pub mod free;
pub mod half;
pub mod hands;
pub mod kinds;
pub mod plucked;
#[cfg(feature = "practice")]
pub mod practise;
pub mod same;
pub mod sine;
pub mod strings;
pub mod table;
pub mod tanh;
#[cfg(feature = "practice")]
pub mod tube;
pub mod violin;
pub mod voice;
pub mod wind;

pub use player::{Family, Player, MOST_PARAMS};

/// A model on the heap, for the tools. `init` has to make it ready.
#[cfg(any(test, feature = "practice"))]
pub fn zeroed<T>() -> std::boxed::Box<T> {
    // SAFETY: used only for the models of this crate, whose zeros are values.
    unsafe {
        let layout = std::alloc::Layout::new::<T>();
        let at = std::alloc::alloc_zeroed(layout);
        if at.is_null() { std::alloc::handle_alloc_error(layout) }
        std::boxed::Box::from_raw(at.cast())
    }
}

#[cfg(test)]
mod tests;
