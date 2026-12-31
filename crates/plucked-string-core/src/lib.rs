//! The physical models that plucked string instruments share. Values and impulse responses of a certain instrument belong to
//! the crate of that instrument.
#![cfg_attr(not(test), no_std)]

pub mod allocator;
pub mod body_convolver;
pub mod body_modes;
pub mod bridge;
pub mod course;
pub mod drum_head;
pub mod dynamics;
pub mod event;
pub mod fretted_string;
pub mod instrument;
pub mod math;
pub mod pickup;
pub mod pickup_set;
pub mod player;
pub mod profile;
pub mod simd;
pub mod sound_box;
pub mod string_wg;
pub mod strum;
