//! The bits of the voices of `load.mjs` on this machine, for `same.mjs`. The guitar of the plugin is not one of them.
fn main() { for i in (0..12).chain(13..16).chain(100..141) { instrument_models::setup(i); println!("{}", instrument_models::bits(375)); } }
