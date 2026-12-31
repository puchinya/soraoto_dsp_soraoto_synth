//! The load of the whole electric bass in wasm. See `bass-load.mjs`.
use electric_bass_core::{profile::*, ElectricBassEngine, ElectricBassParamId as P};
use plucked_string_core::{event::PlayEvent, string_wg::*};
use core::ptr::addr_of_mut;

static mut ENGINE: Option<Box<ElectricBassEngine>> = None;

#[no_mangle]
pub extern "C" fn bass_setup(model: u32, fretless: f32) {
    let mut e = Box::new(ElectricBassEngine::new(Model::from_index(model as i32)));
    e.set_param(P::StringCount, 5.0);
    e.set_param(P::Fretless, fretless);
    unsafe { *addr_of_mut!(ENGINE) = Some(e) };
}

/// Five strings at once, played again every half second. `way`: 0 plucked, 1 plucked with vibrato, 2 slapped.
#[no_mangle]
pub extern "C" fn bass_run(blocks: u32, way: u32) -> f32 {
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
