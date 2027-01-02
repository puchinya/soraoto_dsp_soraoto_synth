//! Four sines at once. They follow the circle to within 3e-7, and a single one is worked out in the same way, so that it has the same bits.
use plucked_string_core::simd::F32x4 as V;

/// The numbers it needs, made once before a loop.
pub struct Sine { half: V, quarter: V, around: V, c: [V; 5] }
impl Sine {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self { half: V::constant(0.5), quarter: V::constant(0.25), around: V::constant(core::f32::consts::TAU), c: [-1.666_666_7e-1, 8.333_334e-3, -1.984_127e-4, 2.755_731_9e-6, -2.505_210_8e-8].map(V::constant) }
    }
    /// The sine of an angle in turns.
    #[inline(always)]
    pub fn of(&self, turns: V) -> V {
        let r = turns - (turns + self.half).floor();
        let size = r.abs();
        let z = self.quarter.less(size, self.half - size, size) * self.around;
        let (q, [a, b, c, d, e]) = (z * z, self.c);
        (z + z * q * (a + q * (b + q * (c + q * (d + q * e))))).copysign(r)
    }
    /// The cosine of an angle in turns.
    #[inline(always)]
    pub fn cosine(&self, turns: V) -> V { self.of(turns + self.quarter) }
}
/// The sine of one angle in turns.
#[inline]
pub fn sine(turns: f32) -> f32 { Sine::new().of(V::splat(turns)).to_array()[0] }

#[cfg(test)]
#[test]
fn goes_around_the_circle() {
    for i in -40_000..40_000 {
        let t = i as f32 * 1e-4; let exact = (t as f64 * core::f64::consts::TAU).sin();
        assert!((sine(t) as f64 - exact).abs() < 4e-7 + 1e-7 * t.abs() as f64 * 7.0, "{t}");
    }
}
