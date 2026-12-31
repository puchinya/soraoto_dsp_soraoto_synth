use acoustic_guitar_core::generated_body_irs::BODY_IR_STEEL_DREADNOUGHT;
use plucked_string_core::body_convolver::BodyConvolver;
use plucked_string_core::profile::BridgeProfile;

#[test]
fn test_fdn_room_has_no_short_feedback_comb_buzz() {
    let mut conv = BodyConvolver::new();
    let bridge = BridgeProfile {
        sympathetic_return: 0.004,
        direct_feed_gain: 0.36,
        body_drive_gain: 0.90,
        residual_lpf_hz: 6800.0,
        residual_gain: 0.42,
    };
    conv.configure(
        48_000.0,
        1,
        &BODY_IR_STEEL_DREADNOUGHT,
        &bridge,
        0.58,
        0.84,
        0.64,
        0.55,
        0.60,
        0.50,
        0.35,
        0.45,
    );
    // Feed a 1-sample impulse and verify tail beyond 90 ms decays smoothly with ZERO HF buzz
    let mut tail_d2_sq = 0.0f32;
    let mut tail_sq = 0.0f32;
    let mut prev1 = 0.0f32;
    let mut prev2 = 0.0f32;
    for n in 0..24_000 {
        let (yl, yr) = conv.process_sample(if n == 0 { 1.0 } else { 0.0 }, 0.0);
        let m = 0.5 * (yl + yr);
        if n >= 4800 && n < 19_200 {
            let d2 = m - 2.0 * prev1 + prev2;
            tail_d2_sq += d2 * d2;
            tail_sq += m * m;
        }
        prev2 = prev1;
        prev1 = m;
    }
    // Warm wooden room tail (>100ms) must have very low HF ratio (sqrt(d2^2/sig^2) < 0.08)
    let hf_ratio = (tail_d2_sq / (tail_sq + 1e-12)).sqrt();
    assert!(
        hf_ratio < 0.08,
        "FDN room tail has excessive HF buzz/comb energy: hf_ratio={}",
        hf_ratio
    );
}
