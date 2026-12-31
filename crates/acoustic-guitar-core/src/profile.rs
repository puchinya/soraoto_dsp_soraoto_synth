use plucked_string_core::profile::{BridgeProfile, ExcitationProfile, StringProfile};

pub const STRING_COUNT: usize = 6;
pub const BODY_MODE_COUNT: usize = 24;

#[derive(Copy, Clone, Debug)]
pub struct BodyProfile {
    pub mode_freq_hz: [f32; BODY_MODE_COUNT],
    pub mode_q: [f32; BODY_MODE_COUNT],
    pub mode_gain: [f32; BODY_MODE_COUNT],
    pub mode_pan: [f32; BODY_MODE_COUNT],
    pub hole_mic_weight: [f32; BODY_MODE_COUNT],
    pub neck_mic_weight: [f32; BODY_MODE_COUNT],
}

#[derive(Copy, Clone, Debug)]
pub struct GuitarProfile {
    pub id: u32,
    pub strings: [StringProfile; STRING_COUNT],
    pub excitation: ExcitationProfile,
    pub bridge: BridgeProfile,
    pub body: BodyProfile,
}
