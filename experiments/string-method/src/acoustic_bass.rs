//! The load of the whole acoustic bass in wasm. See `acoustic-bass-load.mjs`.
use acoustic_bass_core::{profile::*, AcousticBassEngine, AcousticBassParamId as P};
use plucked_string_core::{event::PlayEvent, string_wg::*};
use core::ptr::addr_of_mut;

static mut ENGINE: Option<Box<AcousticBassEngine>> = None;

#[no_mangle]
pub extern "C" fn acoustic_bass_setup(model: u32) {
    let mut e = Box::new(AcousticBassEngine::new(Model::from_index(model as i32)));
    e.set_param(P::StringCount, 5.0);
    unsafe { *addr_of_mut!(ENGINE) = Some(e) };
}

/// Five strings at once, played again every half second. `way`: 0 plucked, 1 plucked with vibrato, 2 slapped.
#[no_mangle]
pub extern "C" fn acoustic_bass_run(blocks: u32, way: u32) -> f32 {
    let e = unsafe { (*addr_of_mut!(ENGINE)).as_mut().unwrap() };
    let (mut l, mut r, mut sum) = ([0.0f32; 128], [0.0f32; 128], 0.0);
    let articulation = [Articulation::Normal, Articulation::Vibrato, Articulation::Slap][way as usize];
    for b in 0..blocks {
        if b % 188 == 0 {
            for (s, open) in STANDARD_TUNING.into_iter().enumerate() {
                e.handle_event(PlayEvent::NoteOn { event_id: s as u64 + 1, pitch_semitones: open + 3.0, velocity: 0.9, articulation,
                    string: Some(s as u8 + 1), fret: Some(3), pick_direction: PickDirection::Finger, harmonic_node: 0 });
            }
        }
        e.process_block(&mut l, &mut r);
        sum += l[0];
    }
    sum
}
