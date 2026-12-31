//! The load of the whole banjo in wasm. See `banjo-load.mjs`.
use banjo_core::{profile::*, BanjoEngine};
use plucked_string_core::{event::PlayEvent, string_wg::*};
use core::ptr::addr_of_mut;

static mut ENGINE: Option<Box<BanjoEngine>> = None;

#[no_mangle]
pub extern "C" fn banjo_setup(model: u32) {
    let e = Box::new(BanjoEngine::new(Model::from_index(model as i32)));
    unsafe { *addr_of_mut!(ENGINE) = Some(e) };
}

/// All strings at once, played again every half second. `way`: 0 strummed, 1 with vibrato, 2 slapped.
#[no_mangle]
pub extern "C" fn banjo_run(blocks: u32, way: u32) -> f32 {
    let e = unsafe { (*addr_of_mut!(ENGINE)).as_mut().unwrap() };
    let (mut l, mut r, mut sum) = ([0.0f32; 128], [0.0f32; 128], 0.0);
    let articulation = [Articulation::Normal, Articulation::Vibrato, Articulation::Slap][way as usize];
    for b in 0..blocks {
        if b % 188 == 0 {
            for (s, open) in e.model().tuning().iter().enumerate().take(e.string_count()) {
                e.handle_event(PlayEvent::NoteOn { event_id: s as u64 + 1, pitch_semitones: open + 3.0, velocity: 0.9, articulation,
                    string: Some(s as u8 + 1), fret: Some(3), pick_direction: PickDirection::Down, harmonic_node: 0 });
            }
        }
        e.process_block(&mut l, &mut r);
        sum += l[0];
    }
    sum
}

/// A new head tension for every block, as when it is automated.
#[no_mangle]
pub extern "C" fn banjo_retune(blocks: u32) {
    let e = unsafe { (*addr_of_mut!(ENGINE)).as_mut().unwrap() };
    let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
    for b in 0..blocks {
        e.set_param(banjo_core::BanjoParamId::HeadTension, 0.3 + 0.001 * (b % 400) as f32);
        e.process_block(&mut l, &mut r);
    }
}
