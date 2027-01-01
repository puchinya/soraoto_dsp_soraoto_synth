//! Functions that give the same bits on every machine. Those of the standard library come from the system.
macro_rules! same { ($($name:ident: $of32:ident $of64:ident),*) => {
    /// The names have an `_s`, or the methods of the standard library would be taken. Those without one are exact everywhere, and `core` has none.
    #[allow(dead_code)]
    pub trait Same: Sized {
        $(fn $name(self) -> Self;)* fn powf_s(self, e: Self) -> Self; fn atan2_s(self, x: Self) -> Self; fn sin_cos_s(self) -> (Self, Self);
        fn sqrt(self) -> Self; fn floor(self) -> Self; fn ceil(self) -> Self; fn round(self) -> Self; fn fract(self) -> Self; fn powi(self, n: i32) -> Self;
    }
    impl Same for f32 { $(#[inline] fn $name(self) -> f32 { libm::$of32(self) })* #[inline] fn powf_s(self, e: f32) -> f32 { libm::powf(self, e) } #[inline] fn atan2_s(self, x: f32) -> f32 { libm::atan2f(self, x) } #[inline] fn sin_cos_s(self) -> (f32, f32) { (libm::sinf(self), libm::cosf(self)) }
        #[inline(always)] fn sqrt(self) -> f32 { exact::sqrt32(self) } #[inline(always)] fn floor(self) -> f32 { exact::floor32(self) } #[inline] fn ceil(self) -> f32 { -exact::floor32(-self) } #[inline] fn round(self) -> f32 { libm::roundf(self) } #[inline(always)] fn fract(self) -> f32 { self - libm::truncf(self) } #[inline(always)] fn powi(self, n: i32) -> f32 { if n == 4 { let x = self * self; x * x } else { debug_assert!(n == 2); self * self } } }
    impl Same for f64 { $(#[inline] fn $name(self) -> f64 { libm::$of64(self) })* #[inline] fn powf_s(self, e: f64) -> f64 { libm::pow(self, e) } #[inline] fn atan2_s(self, x: f64) -> f64 { libm::atan2(self, x) } #[inline] fn sin_cos_s(self) -> (f64, f64) { (libm::sin(self), libm::cos(self)) }
        #[inline(always)] fn sqrt(self) -> f64 { exact::sqrt64(self) } #[inline(always)] fn floor(self) -> f64 { exact::floor64(self) } #[inline] fn ceil(self) -> f64 { -exact::floor64(-self) } #[inline] fn round(self) -> f64 { libm::round(self) } #[inline(always)] fn fract(self) -> f64 { self - libm::trunc(self) } #[inline(always)] fn powi(self, n: i32) -> f64 { if n == 4 { let x = self * self; x * x } else { debug_assert!(n == 2); self * self } } }
} }
same!(exp_s: expf exp, exp2_s: exp2f exp2, sin_s: sinf sin, cos_s: cosf cos, tanh_s: tanhf tanh, sinh_s: sinhf sinh, cosh_s: coshf cosh, ln_s: logf log, log2_s: log2f log2, atan_s: atanf atan);

/// One instruction each where there is one.
#[cfg(target_arch = "wasm32")]
mod exact {
    use core::arch::wasm32::*;
    #[inline(always)] pub fn sqrt32(x: f32) -> f32 { f32x4_extract_lane::<0>(f32x4_sqrt(f32x4_splat(x))) }
    #[inline(always)] pub fn sqrt64(x: f64) -> f64 { f64x2_extract_lane::<0>(f64x2_sqrt(f64x2_splat(x))) }
    #[inline(always)] pub fn floor32(x: f32) -> f32 { f32x4_extract_lane::<0>(f32x4_floor(f32x4_splat(x))) }
    #[inline(always)] pub fn floor64(x: f64) -> f64 { f64x2_extract_lane::<0>(f64x2_floor(f64x2_splat(x))) }
}
#[cfg(not(target_arch = "wasm32"))]
mod exact {
    #[inline(always)] pub fn sqrt32(x: f32) -> f32 { libm::sqrtf(x) }
    #[inline(always)] pub fn sqrt64(x: f64) -> f64 { libm::sqrt(x) }
    #[inline(always)] pub fn floor32(x: f32) -> f32 { libm::floorf(x) }
    #[inline(always)] pub fn floor64(x: f64) -> f64 { libm::floor(x) }
}

/// A value that is worked out again only when what it depends on has changed.
#[allow(dead_code)]
#[derive(Copy, Clone)]
pub struct Known { of: [f32; 2], is: f32 }
#[allow(dead_code)]
impl Known {
    pub const NOTHING: Self = Self { of: [f32::NAN; 2], is: 0.0 };
    #[inline(always)]
    pub fn get(&mut self, of: [f32; 2], f: impl FnOnce() -> f32) -> f32 { if self.of != of { (self.of, self.is) = (of, f()); } self.is }
}
