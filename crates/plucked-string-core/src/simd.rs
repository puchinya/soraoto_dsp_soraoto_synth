//! Four `f32` that are computed at once. One way of writing for all targets: wasm uses `simd128`, others an array that the compiler
//! turns into its own vectors. Every operation is one IEEE operation per lane, so the results are the same everywhere.

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod imp {
    use core::arch::wasm32::*;

    #[derive(Copy, Clone)]
    pub struct F32x4(v128);

    impl F32x4 {
        #[inline(always)]
        pub fn new(v: [f32; 4]) -> Self { Self(f32x4(v[0], v[1], v[2], v[3])) }
        #[inline(always)]
        pub fn splat(v: f32) -> Self { Self(f32x4_splat(v)) }
        #[inline(always)]
        pub fn load(v: &[f32; 4]) -> Self {
            // SAFETY: the reference covers 16 readable bytes; the load needs no alignment.
            Self(unsafe { v128_load(v.as_ptr() as *const v128) })
        }
        #[inline(always)]
        pub fn to_array(self) -> [f32; 4] {
            let mut out = [0.0; 4];
            // SAFETY: the array covers 16 writable bytes; the store needs no alignment.
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, self.0) };
            out
        }
        #[inline(always)]
        pub fn abs(self) -> Self { Self(f32x4_abs(self.0)) }
        /// `[self[0], self[1], other[0], other[1]]`
        #[inline(always)]
        pub fn low_halves(self, other: Self) -> Self { Self(i32x4_shuffle::<0, 1, 4, 5>(self.0, other.0)) }
        /// `[self[2], self[3], other[2], other[3]]`
        #[inline(always)]
        pub fn high_halves(self, other: Self) -> Self { Self(i32x4_shuffle::<2, 3, 6, 7>(self.0, other.0)) }
        /// `(self[0] + self[1]) + (self[2] + self[3])`
        #[inline(always)]
        pub fn sum(self) -> f32 {
            let v = f32x4_add(self.0, i32x4_shuffle::<1, 0, 3, 2>(self.0, self.0));
            f32x4_extract_lane::<0>(v) + f32x4_extract_lane::<2>(v)
        }
        /// The sums of both, as [`sum`](Self::sum) gives them, in the first two lanes; 0 in the others.
        #[inline(always)]
        pub fn sums(self, o: Self) -> Self {
            let v = f32x4_add(i32x4_shuffle::<0, 2, 4, 6>(self.0, o.0), i32x4_shuffle::<1, 3, 5, 7>(self.0, o.0));
            let zero = f32x4_splat(0.0);
            Self(f32x4_add(i32x4_shuffle::<0, 2, 4, 5>(v, zero), i32x4_shuffle::<1, 3, 4, 5>(v, zero)))
        }
        /// The first two lanes.
        #[inline(always)]
        pub fn first_two(self) -> [f32; 2] { [f32x4_extract_lane::<0>(self.0), f32x4_extract_lane::<1>(self.0)] }
        /// `self + b * c`, rounded twice.
        #[inline(always)]
        pub fn add_mul(self, b: Self, c: Self) -> Self { Self(f32x4_add(self.0, f32x4_mul(b.0, c.0))) }
        /// 0 in the lanes that are infinite or not a number, like [`crate::math::sanitize`].
        #[inline(always)]
        pub fn sanitize(self) -> Self {
            Self(v128_and(self.0, f32x4_le(f32x4_abs(self.0), f32x4_splat(f32::MAX))))
        }
    }
    impl core::ops::Add for F32x4 { type Output = Self; #[inline(always)] fn add(self, o: Self) -> Self { Self(f32x4_add(self.0, o.0)) } }
    impl core::ops::Sub for F32x4 { type Output = Self; #[inline(always)] fn sub(self, o: Self) -> Self { Self(f32x4_sub(self.0, o.0)) } }
    impl core::ops::Mul for F32x4 { type Output = Self; #[inline(always)] fn mul(self, o: Self) -> Self { Self(f32x4_mul(self.0, o.0)) } }
    impl core::ops::Div for F32x4 { type Output = Self; #[inline(always)] fn div(self, o: Self) -> Self { Self(f32x4_div(self.0, o.0)) } }
}

#[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
mod imp {
    #[derive(Copy, Clone)]
    #[repr(align(16))]
    pub struct F32x4([f32; 4]);

    impl F32x4 {
        #[inline(always)]
        fn zip(self, o: Self, f: impl Fn(f32, f32) -> f32) -> Self {
            let (a, b) = (self.0, o.0);
            Self([f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])])
        }
        #[inline(always)]
        pub fn new(v: [f32; 4]) -> Self { Self(v) }
        #[inline(always)]
        pub fn splat(v: f32) -> Self { Self([v; 4]) }
        #[inline(always)]
        pub fn load(v: &[f32; 4]) -> Self { Self(*v) }
        #[inline(always)]
        pub fn to_array(self) -> [f32; 4] { self.0 }
        #[inline(always)]
        pub fn abs(self) -> Self { Self(self.0.map(crate::math::abs_f32)) }
        /// `[self[0], self[1], other[0], other[1]]`
        #[inline(always)]
        pub fn low_halves(self, o: Self) -> Self { Self([self.0[0], self.0[1], o.0[0], o.0[1]]) }
        /// `[self[2], self[3], other[2], other[3]]`
        #[inline(always)]
        pub fn high_halves(self, o: Self) -> Self { Self([self.0[2], self.0[3], o.0[2], o.0[3]]) }
        /// `(self[0] + self[1]) + (self[2] + self[3])`
        #[inline(always)]
        pub fn sum(self) -> f32 { (self.0[0] + self.0[1]) + (self.0[2] + self.0[3]) }
        /// The sums of both, as [`sum`](Self::sum) gives them, in the first two lanes; 0 in the others.
        #[inline(always)]
        pub fn sums(self, o: Self) -> Self { Self([self.sum(), o.sum(), 0.0, 0.0]) }
        /// The first two lanes.
        #[inline(always)]
        pub fn first_two(self) -> [f32; 2] { [self.0[0], self.0[1]] }
        /// `self + b * c`, rounded twice.
        #[inline(always)]
        pub fn add_mul(self, b: Self, c: Self) -> Self { self + b * c }
        /// 0 in the lanes that are infinite or not a number, like [`crate::math::sanitize`].
        #[inline(always)]
        pub fn sanitize(self) -> Self {
            Self(self.0.map(crate::math::sanitize))
        }
    }
    impl core::ops::Add for F32x4 { type Output = Self; #[inline(always)] fn add(self, o: Self) -> Self { self.zip(o, |a, b| a + b) } }
    impl core::ops::Sub for F32x4 { type Output = Self; #[inline(always)] fn sub(self, o: Self) -> Self { self.zip(o, |a, b| a - b) } }
    impl core::ops::Mul for F32x4 { type Output = Self; #[inline(always)] fn mul(self, o: Self) -> Self { self.zip(o, |a, b| a * b) } }
    impl core::ops::Div for F32x4 { type Output = Self; #[inline(always)] fn div(self, o: Self) -> Self { self.zip(o, |a, b| a / b) } }
}

pub use imp::F32x4;
