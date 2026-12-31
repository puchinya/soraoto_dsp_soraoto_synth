//! A song that is played again has to give the same bits. The second string of a pair is the hard case: the first one wakes it.
use mandolin_core::{profile::Model, MandolinEngine};
use plucked_string_core::{event::PlayEvent, string_wg::{Articulation, PickDirection}};

#[test]
fn the_same_notes_sound_the_same_after_a_reset() {
    let mut e = Box::new(MandolinEngine::new(Model::from_index(0)));
    e.prepare(48000.0);
    let mut play = || {
        e.handle_event(PlayEvent::NoteOn { event_id: 1, pitch_semitones: 60.0, velocity: 0.8, articulation: Articulation::Normal, string: None, fret: None, pick_direction: PickDirection::Auto, harmonic_node: 0 });
        let (mut l, mut r) = (vec![0.0; 9600], vec![0.0; 9600]);
        e.process_block(&mut l, &mut r);
        e.reset();
        l
    };
    assert!(play() == play());
}
