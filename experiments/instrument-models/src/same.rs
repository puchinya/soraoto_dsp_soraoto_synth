//! Functions that give the same bits on every machine. Those of the standard library come from the system.
macro_rules! same { ($($name:ident: $of32:ident $of64:ident),*) => {
    /// The names have an `_s`, or the methods of the standard library would be taken.
    pub trait Same: Sized { $(fn $name(self) -> Self;)* fn powf_s(self, e: Self) -> Self; fn atan2_s(self, x: Self) -> Self; fn sin_cos_s(self) -> (Self, Self); }
    impl Same for f32 { $(#[inline] fn $name(self) -> f32 { libm::$of32(self) })* #[inline] fn powf_s(self, e: f32) -> f32 { libm::powf(self, e) } #[inline] fn atan2_s(self, x: f32) -> f32 { libm::atan2f(self, x) } #[inline] fn sin_cos_s(self) -> (f32, f32) { (libm::sinf(self), libm::cosf(self)) } }
    impl Same for f64 { $(#[inline] fn $name(self) -> f64 { libm::$of64(self) })* #[inline] fn powf_s(self, e: f64) -> f64 { libm::pow(self, e) } #[inline] fn atan2_s(self, x: f64) -> f64 { libm::atan2(self, x) } #[inline] fn sin_cos_s(self) -> (f64, f64) { (libm::sin(self), libm::cos(self)) } }
} }
same!(exp_s: expf exp, exp2_s: exp2f exp2, sin_s: sinf sin, cos_s: cosf cos, tanh_s: tanhf tanh, sinh_s: sinhf sinh, cosh_s: coshf cosh, ln_s: logf log, log2_s: log2f log2, atan_s: atanf atan);
