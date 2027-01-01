//! The wind instruments: their sizes, and the numbers of a tube. The build script uses this file too.
pub const LANES: usize = 6;
pub const MODES: usize = 4 * LANES;
#[derive(Copy, Clone, Debug, Default)]
pub struct Mode { pub hz: f64, pub q: f64, pub peak: f64, pub out: f64 }

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Kind { Clarinet, AltoSax, TenorSax, Oboe, Bassoon, Flute, Piccolo, Recorder, Shakuhachi, PanFlute, Trumpet, Trombone, Horn, Tuba, Pipe, StoppedPipe }
use Kind::*;
impl Kind { pub const ALL: [Self; 16] = [Clarinet, AltoSax, TenorSax, Oboe, Bassoon, Flute, Piccolo, Recorder, Shakuhachi, PanFlute, Trumpet, Trombone, Horn, Tuba, Pipe, StoppedPipe]; }
#[derive(Copy, Clone, PartialEq)]
pub enum Way { Reed, Jet, Lips }

#[derive(Copy, Clone)]
pub struct Plan {
    pub way: Way, pub cutoff: f64,
    /// Radius at the player's end and its growth per m; radius and length of the mouthpiece.
    pub r0: f64, pub grow: f64, pub mouth: (f64, f64),
    /// From this note on the second register is used, so many semitones above the first.
    pub second: f64, pub jump: f64,
    pub reed_hz: f64, pub reed_q: f64, pub zeta: f64, pub noise: f64, pub start: f64,
}
pub fn plan(k: Kind) -> Plan {
    let reed = Plan { way: Way::Reed, cutoff: 1500.0, r0: 0.0073, grow: 0.0, mouth: (0.0073, 0.0), second: 70.5, jump: 19.0, reed_hz: 2300.0, reed_q: 0.9, zeta: 0.40, noise: 0.02, start: 0.018 };
    let jet = Plan { way: Way::Jet, cutoff: 2600.0, r0: 0.0095, grow: 0.0, second: 73.5, jump: 12.0, zeta: 1.0, noise: 0.10, start: 0.03, ..reed };
    let lips = Plan { way: Way::Lips, cutoff: 1300.0, r0: 0.0058, noise: 0.01, zeta: 0.15, reed_q: 15.0, start: 0.022, ..reed };
    match k {
        Clarinet => reed,
        AltoSax => Plan { cutoff: 1350.0, r0: 0.0062, grow: 0.027, mouth: (0.0075, 0.052), second: 65.5, jump: 12.0, reed_hz: 1900.0, zeta: 0.55, noise: 0.03, ..reed },
        TenorSax => Plan { cutoff: 1000.0, r0: 0.0065, grow: 0.0265, mouth: (0.008, 0.055), second: 60.5, jump: 12.0, reed_hz: 1500.0, zeta: 0.55, noise: 0.04, ..reed },
        Oboe => Plan { cutoff: 1500.0, r0: 0.0021, grow: 0.0123, mouth: (0.0019, 0.060), second: 71.5, jump: 12.0, reed_hz: 3000.0, zeta: 0.95, noise: 0.01, ..reed },
        Bassoon => Plan { cutoff: 520.0, r0: 0.0027, grow: 0.0078, mouth: (0.0027, 0.115), second: 53.5, jump: 12.0, reed_hz: 1400.0, zeta: 0.8, noise: 0.012, ..reed },
        Flute => jet,
        Piccolo => Plan { cutoff: 4500.0, r0: 0.0055, second: 85.5, start: 0.02, ..jet },
        Recorder => Plan { cutoff: 2200.0, r0: 0.0065, second: 85.5, noise: 0.04, start: 0.018, ..jet },
        Shakuhachi => Plan { cutoff: 1900.0, r0: 0.0100, second: 73.5, noise: 0.24, start: 0.05, ..jet },
        PanFlute => Plan { cutoff: 1900.0, r0: 0.0070, second: 200.0, noise: 0.03, start: 0.03, ..jet },
        Pipe => Plan { cutoff: 9000.0, r0: 0.0, second: 200.0, noise: 0.016, start: 0.035, ..jet },
        StoppedPipe => Plan { cutoff: 9000.0, r0: 0.0, second: 200.0, noise: 0.03, start: 0.03, ..jet },
        Trumpet => lips,
        Trombone => Plan { cutoff: 800.0, r0: 0.0069, start: 0.03, ..lips },
        Horn => Plan { cutoff: 600.0, r0: 0.0054, start: 0.032, zeta: 0.13, ..lips },
        Tuba => Plan { cutoff: 420.0, r0: 0.0092, start: 0.034, ..lips },
    }
}

/// Tube fundamental with no valve pressed, or slide in; radius of the bell; part of the tube that flares.
impl Kind {
    /// A pipe of an organ sounds the same whether it is solved at the rate of the output or at twice that, and there are many of them.
    pub const fn plain(self) -> bool { matches!(self, Pipe | StoppedPipe) }
    /// The rates at which it runs for an output at 44.1 and 48 kHz. For these there are tables of what was practised.
    #[allow(dead_code)]
    pub const fn rates(self) -> [u32; 2] { if self.plain() { [44_100, 48_000] } else { [88_200, 96_000] } }
}
pub fn horn(k: Kind) -> (f64, f64, f64) { match k { Trumpet => (116.54, 0.061, 0.42), Trombone => (58.27, 0.095, 0.35), Horn => (43.65, 0.15, 0.40), _ => (29.14, 0.19, 0.65) } }
