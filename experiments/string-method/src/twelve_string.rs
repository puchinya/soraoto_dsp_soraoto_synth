//! The load of the whole twelve-string guitar in wasm. See `twelve-string-load.mjs`.
use twelve_string_core::{profile::*, TwelveStringEngine, TwelveStringParamId as P};
use plucked_string_core::{event::PlayEvent, string_wg::*};
use core::ptr::addr_of_mut;

static mut ENGINE: Option<Box<TwelveStringEngine>> = None;

#[no_mangle]
pub extern "C" fn twelve_string_setup(model: u32) {
    let mut e = Box::new(TwelveStringEngine::new(Model::from_index(model as i32)));
    // Two strings that differ, as they are played.
    e.set_param(P::CourseDetune, 3.0);
    unsafe { *addr_of_mut!(ENGINE) = Some(e) };
}

/// Twelve strings at once, played again every half second. `way`: 0 strummed, 1 with vibrato, 2 slapped.
#[no_mangle]
pub extern "C" fn twelve_string_run(blocks: u32, way: u32) -> f32 {
    let e = unsafe { (*addr_of_mut!(ENGINE)).as_mut().unwrap() };
    let (mut l, mut r, mut sum) = ([0.0f32; 128], [0.0f32; 128], 0.0);
    let articulation = [Articulation::Normal, Articulation::Vibrato, Articulation::Slap][way as usize];
    for b in 0..blocks {
        if b % 188 == 0 {
            for (s, open) in STANDARD_TUNING.into_iter().enumerate() {
                e.handle_event(PlayEvent::NoteOn { event_id: s as u64 + 1, pitch_semitones: open + 3.0, velocity: 0.9, articulation,
                    string: Some(s as u8 + 1), fret: Some(3), pick_direction: PickDirection::Down, harmonic_node: 0 });
            }
        }
        e.process_block(&mut l, &mut r);
        sum += l[0];
    }
    sum
}
