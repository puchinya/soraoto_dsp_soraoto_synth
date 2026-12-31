//! Events that the engines of all instruments take.

use crate::string_wg::{Articulation, PickDirection};

/// What a player does, the same for every instrument and independent of the plugin interface.
#[derive(Copy, Clone, Debug)]
pub enum PlayEvent {
    NoteOn {
        event_id: u64,
        pitch_semitones: f32,
        velocity: f32,
        articulation: Articulation,
        /// Optional explicit physical string (1 is the highest). `None` delegates to deterministic allocator.
        string: Option<u8>,
        /// Optional explicit relative fret (0..=24). `None` is derived from pitch and open string.
        fret: Option<i32>,
        pick_direction: PickDirection,
        harmonic_node: i32,
    },
    NoteOff {
        event_id: u64,
        release_velocity: f32,
    },
    PitchBend {
        event_id: u64,
        semitones: f32,
    },
    Pressure {
        event_id: u64,
        value: f32,
    },
    Timbre {
        event_id: u64,
        value: f32,
    },
    Brightness {
        event_id: u64,
        value: f32,
    },
    Vibrato {
        event_id: u64,
        depth_norm: f32,
    },
    ControllerPalmMute(f32),
    ControllerLetRing(f32),
    ControllerDamper(f32),
    ControllerPickPosition(f32),
}
