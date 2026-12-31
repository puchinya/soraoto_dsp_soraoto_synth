//! The load of the whole electric guitar in wasm. See `electric-load.mjs`.
use electric_guitar_core::{profile::*, ElectricGuitarEngine, ElectricGuitarParamId as P};
use plucked_string_core::{event::PlayEvent, string_wg::*};
use core::ptr::addr_of_mut;

static mut ENGINE: Option<Box<ElectricGuitarEngine>> = None;

#[no_mangle]
pub extern "C" fn electric_setup(model: u32, pickup: f32) {
    let mut e = Box::new(ElectricGuitarEngine::new(Model::from_index(model as i32)));
    e.set_param(P::Pickup, pickup);
    unsafe { *addr_of_mut!(ENGINE) = Some(e) };
}

/// Six notes, plucked again every half second. `vibrato`: 1 lets all of them swing.
#[no_mangle]
pub extern "C" fn electric_run(blocks: u32, vibrato: u32) -> f32 {
    let e = unsafe { (*addr_of_mut!(ENGINE)).as_mut().unwrap() };
    let (mut l, mut r, mut sum) = ([0.0f32; 128], [0.0f32; 128], 0.0);
    for b in 0..blocks {
        if b % 188 == 0 {
            for (s, fret) in [0, 0, 1, 2, 2, 0].into_iter().enumerate() {
                e.handle_event(PlayEvent::NoteOn { event_id: s as u64 + 1, pitch_semitones: STANDARD_TUNING[s] + fret as f32, velocity: 0.9,
                    articulation: if vibrato == 1 { Articulation::Vibrato } else { Articulation::Normal }, string: Some(s as u8 + 1),
                    fret: Some(fret), pick_direction: PickDirection::Down, harmonic_node: 0 });
            }
        }
        e.process_block(&mut l, &mut r);
        sum += l[0];
    }
    sum
}
