//! Four hyperbolic tangents at once, with exactly the bits that `libm` gives for each: its steps, with every branch worked out and one chosen.
use plucked_string_core::simd::F32x4 as V;

/// The numbers it needs, made once before a loop.
pub struct Tanh { zero: V, half: V, one: V, two: V, three: V, six: V, high: V, low: V, often: V, near: V, once: V, q1: V, q2: V, quarter: V, far: V, middle: V, large: V, tiny: V, ten: V }
impl Tanh {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let (c, bits) = (V::constant, |b| V::constant(f32::from_bits(b)));
        Self {
            zero: c(0.0), half: c(0.5), one: c(1.0), two: c(2.0), three: c(3.0), six: c(6.0), high: c(6.931_381_2e-1), low: c(9.058_001e-6), often: c(1.442_695), near: bits(0x3eb1_7218), once: bits(0x3f85_1592),
            q1: c(-3.333_321_2e-2), q2: c(1.580_717e-3), quarter: c(-0.25), far: c(23.0), middle: bits(0x3e82_c578), large: bits(0x3f0c_9f54), tiny: c(1.5e-8), ten: c(10.0),
        }
    }
    /// e to the power of `y`, less 1. `y` is from -0.52 to 20.
    #[inline(always)]
    fn expm1(&self, y: V) -> V {
        let (zero, half, one) = (self.zero, self.half, self.one);
        let size = y.abs();
        // How often ln 2 goes into it.
        let whole = (self.often * y + half).floor();
        let k = self.near.less(size, size.less(self.once, one.copysign(y), whole), zero);
        let (hi, lo) = (y - k * self.high, k * self.low);
        let x = hi - lo;
        let c = (hi - x) - lo;
        let hfx = half * x;
        let hxs = x * hfx;
        let r1 = one + hxs * (self.q1 + hxs * self.q2);
        let t = self.three - r1 * hfx;
        let e = hxs * ((r1 - t) / (self.six - x * t));
        let near = x - (x * e - hxs);
        let e = x * (e - c) - c - hxs;
        let rest = x - e;
        let less = half * rest - half;
        let once = x.less(self.quarter, zero - self.two * (e - (x + half)), one + self.two * rest);
        let (power, part) = (k.pow2(), (zero - k).pow2());
        let more = k.less(self.far, (rest + (one - part)) * power, (x - (e + part) + one) * power);
        let y = k.less(self.two, once, more);
        let y = k.less(half, near, y);
        k.less(zero, less, y)
    }
    #[inline(always)]
    pub fn of(&self, x: V) -> V {
        let (one, two, size) = (self.one, self.two, x.abs());
        let twice = two * size;
        let t = self.expm1(self.middle.less(size, twice, self.zero - twice));
        // Large: 1 - 2 / (t + 2), in the middle t / (t + 2), small -t / (t + 2).
        let part = self.middle.less(size, self.large.less(size, two, t), self.zero - t) / (t + two);
        let y = self.large.less(size, one - part, part);
        // So small a number is its own tangent.
        let y = size.less(self.tiny, size, y);
        self.ten.less(size, one, y).copysign(x)
    }
}

#[cfg(test)]
#[test]
fn has_the_bits_of_libm() {
    // Every 97th number there is, both signs, in 4 parts.
    std::thread::scope(|s| for part in 0..4u32 { s.spawn(move || for i in (part * 0x1fe0_0000..(part + 1) * 0x1fe0_0000).step_by(97 * 4) {
        let x: [f32; 4] = core::array::from_fn(|l| f32::from_bits(i + 97 * l as u32 | (l as u32 & 1) << 31));
        let y = Tanh::new().of(V::new(x)).to_array();
        for l in 0..4 { assert_eq!(y[l].to_bits(), libm::tanhf(x[l]).to_bits(), "{}", x[l]); }
    }); });
}
