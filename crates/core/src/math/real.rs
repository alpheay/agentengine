//! Every function whose result depends on a maths library.
//!
//! `sqrt`, `floor`, `ceil`, `round`, `%` and the four operations are exact on
//! every computer and may be used directly. Everything else must come from here,
//! so that a Mac and a Windows PC compute the same worlds.
//!
//! The functions of this module are those of [`portable`]. Apple's library, which the reference
//! uses on a Mac, cannot be matched bit for bit by portable code. With the feature
//! `system-math` a test can call `use_system_math` to put Apple's library behind
//! this same interface, and then compare everything else with the reference exactly.
//! Only `[dev-dependencies]` may enable that feature.
//!
//! A game that ran on another engine before may need [`platform`] to import what that one generated.
//! Inside [`with_platform`] the functions here lead to it, on that thread only, which
//! also suits a test that compares with Godot next to others that do not.
//!
//! The README has the measurements behind this choice.
pub use switched::*;

/// Inverse functions that clamp their argument to where they are defined, as the reference does.
macro_rules! clamped {
    ($($t:ident { $asin:ident = $a:expr, $acos:ident = $c:expr })+) => {$(
        pub fn $asin(x: $t) -> $t {
            use std::$t::consts::FRAC_PI_2;
            if x < -1.0 {
                -FRAC_PI_2
            } else if x > 1.0 {
                FRAC_PI_2
            } else {
                $a(x)
            }
        }
        pub fn $acos(x: $t) -> $t {
            if x < -1.0 {
                std::$t::consts::PI
            } else if x > 1.0 {
                0.0
            } else {
                $c(x)
            }
        }
    )+};
}

/// Pure Rust without fused multiplication, so the results are the same everywhere.
pub mod portable {
    pub use libm::{atan, atan2, cos, cosf, exp, fmod, fmodf, log, pow, sin, sinf, tan, tanh};

    /// Sine and cosine.
    #[inline]
    pub fn sincosf(x: f32) -> (f32, f32) {
        libm::sincosf(x)
    }

    // These come closer to Apple's `f32` functions when computed in `f64`. Not so
    // `sinf` and `cosf`, where Apple and `libm` use nearly the same formula.
    #[inline]
    pub fn atan2f(y: f32, x: f32) -> f32 {
        atan2(y as f64, x as f64) as f32
    }
    #[inline]
    pub fn expf(x: f32) -> f32 {
        exp(x as f64) as f32
    }
    #[inline]
    pub fn logf(x: f32) -> f32 {
        log(x as f64) as f32
    }
    #[inline]
    pub fn powf(x: f32, y: f32) -> f32 {
        pow(x as f64, y as f64) as f32
    }
    clamped! {
        f64 { asin = libm::asin, acos = libm::acos }
        f32 { asinf = (|x| libm::asin(x as f64) as f32), acosf = (|x| libm::acos(x as f64) as f32) }
    }
}

/// Every function of `portable`, with a choice at run time. Cargo may enable the
/// feature `system-math` for all crates of a test run, so the feature alone changes
/// no result.
mod switched {
    use super::{platform, portable};
    use std::cell::Cell;
    #[cfg(feature = "system-math")]
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    pub use portable::{fmod, fmodf};

    /// How many calls of `with_platform` run on all threads. As long as there are
    /// none, a function reads this one number and never asks its thread.
    static OPEN: AtomicUsize = AtomicUsize::new(0);
    #[cfg(feature = "system-math")]
    static SYSTEM: AtomicBool = AtomicBool::new(false);
    thread_local! {
        static HERE: Cell<bool> = const { Cell::new(false) };
    }

    #[inline]
    fn system() -> bool {
        #[cfg(feature = "system-math")]
        if SYSTEM.load(Relaxed) {
            return true;
        }
        OPEN.load(Relaxed) != 0 && HERE.get()
    }

    /// Runs `work` with the library of this computer behind every function of this
    /// module. **In a game only for importing from another engine**, to generate a world as
    /// that one did and compare. A test may use it to compare with a Godot golden while other
    /// tests of its program need the portable functions, which `use_system_math` would
    /// take from all of them. Other threads keep the portable functions, also those
    /// that `work` gives jobs to.
    pub fn with_platform<R>(work: impl FnOnce() -> R) -> R {
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                HERE.set(self.0);
                OPEN.fetch_sub(1, Relaxed);
            }
        }
        OPEN.fetch_add(1, Relaxed);
        let _restore = Restore(HERE.replace(true));
        work()
    }

    /// Switches this process to the library of the operating system. It equals the
    /// reference on a Mac only. Call it before anything is computed, in a test
    /// binary where every test wants it.
    #[cfg(feature = "system-math")]
    pub fn use_system_math() {
        SYSTEM.store(true, Relaxed);
    }

    macro_rules! switch {
        ($($name:ident($($x:ident: $t:ty),+) -> $out:ty;)+) => {$(
            #[inline]
            pub fn $name($($x: $t),+) -> $out {
                if system() { platform::$name($($x),+) } else { portable::$name($($x),+) }
            }
        )+};
    }
    switch! {
        sin(x: f64) -> f64;
        cos(x: f64) -> f64;
        tan(x: f64) -> f64;
        asin(x: f64) -> f64;
        acos(x: f64) -> f64;
        atan(x: f64) -> f64;
        atan2(y: f64, x: f64) -> f64;
        exp(x: f64) -> f64;
        log(x: f64) -> f64;
        pow(x: f64, y: f64) -> f64;
        tanh(x: f64) -> f64;
        sinf(x: f32) -> f32;
        cosf(x: f32) -> f32;
        sincosf(x: f32) -> (f32, f32);
        asinf(x: f32) -> f32;
        acosf(x: f32) -> f32;
        atan2f(y: f32, x: f32) -> f32;
        expf(x: f32) -> f32;
        logf(x: f32) -> f32;
        powf(x: f32, y: f32) -> f32;
    }
}

/// The maths library of this computer. **Only for importing from another engine.**
///
/// Godot, for one, generates worlds with these functions, and a last digit
/// can move a column of ground. Compute what the import needs once and store the
/// result. Anything else would differ between computers.
///
/// It equals Godot on an arm64 Mac. Elsewhere that is not verified.
pub mod platform {
    use std::hint::black_box;

    // The arguments are hidden from the compiler. It would replace `pow(x, 2.0)` by `x * x`, and
    // a sine next to a cosine by the function for both, which changes the last digit.
    macro_rules! methods {
        ($($t:ident { $($name:ident($($x:ident),+) = $method:ident),+ })+) => {$($(
            #[inline]
            pub fn $name($($x: $t),+) -> $t {
                $t::$method($(black_box($x)),+)
            }
        )+)+};
    }
    methods! {
        f64 {
            sin(x) = sin, cos(x) = cos, tan(x) = tan, atan(x) = atan, atan2(y, x) = atan2,
            exp(x) = exp, log(x) = ln, pow(x, y) = powf, tanh(x) = tanh
        }
        f32 {
            sinf(x) = sin, cosf(x) = cos, atan2f(y, x) = atan2,
            expf(x) = exp, logf(x) = ln, powf(x, y) = powf
        }
    }
    /// Sine and cosine, for what Godot computes from both: `rotated`, `from_angle`,
    /// and every rotation matrix. Apple has a separate function for the pair, with
    /// slightly different results than `sinf` and `cosf`. The compiler picks it when,
    /// as here, it sees both calls together, and it optimizes at least a little.
    #[inline(never)]
    pub fn sincosf(x: f32) -> (f32, f32) {
        x.sin_cos()
    }
    clamped! {
        f64 { asin = f64::asin, acos = f64::acos }
        f32 { asinf = f32::asin, acosf = f32::acos }
    }
}

#[inline]
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

/// The length of a way with these two sides. `f64::hypot` asks the library of the system, and each has its own.
#[inline]
pub fn hypot(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

#[cfg(test)]
mod tests {
    use super::{platform, portable, with_platform};
    use std::hint::black_box;

    /// Where the two libraries differ, a scope changes the result of its own thread and nothing
    /// stays behind, not even after a panic.
    #[test]
    fn scope_of_the_platform() {
        let differs = |x: &f64| platform::sin(*x).to_bits() != portable::sin(*x).to_bits();
        // Two libraries may agree everywhere on another computer.
        let Some(x) = (1..200_000).map(|i| i as f64 * 0.013_7).find(differs) else { return };
        let (own, ours) = (platform::sin(x), portable::sin(x));
        // Other tests of this process may have switched all threads.
        let usual = super::sin(x);
        let seen = with_platform(|| {
            with_platform(|| assert_eq!(super::sin(x), own));
            let other = std::thread::scope(|s| s.spawn(|| super::sin(x)).join().unwrap());
            (super::sin(x), other)
        });
        assert_eq!(seen, (own, usual));
        assert_eq!(super::sin(x), usual);
        let caught = std::panic::catch_unwind(|| with_platform(|| panic!("on purpose")));
        assert!(caught.is_err());
        assert_eq!(super::sin(x), usual);
        assert!(usual == ours || usual == own);
    }

    /// The compiler knows the functions of the system. It would turn `pow(x, 2.0)` into `x * x`
    /// and two calls with one argument into the function for the pair, each with other last digits
    /// than the calls that Godot's scripts make.
    #[test]
    fn known_arguments_change_no_digit() {
        for i in 1..20_000 {
            let x = i as f64 * 0.000_137_3;
            assert_eq!(platform::pow(x, 2.0).to_bits(), platform::pow(x, black_box(2.0)).to_bits(), "{x} ^ 2");
            assert_eq!(platform::pow(x, 0.5).to_bits(), platform::pow(x, black_box(0.5)).to_bits(), "{x} ^ 0.5");
            assert_eq!(platform::pow(2.0, x).to_bits(), platform::pow(black_box(2.0), x).to_bits(), "2 ^ {x}");
            let x = x as f32;
            let pair = (platform::sinf(x), platform::cosf(x));
            let single = (platform::sinf(black_box(x)), platform::cosf(black_box(x)));
            assert_eq!((pair.0.to_bits(), pair.1.to_bits()), (single.0.to_bits(), single.1.to_bits()), "{x}");
            assert_eq!(platform::powf(x, 2.0).to_bits(), platform::powf(x, black_box(2.0)).to_bits(), "{x} ^ 2");
        }
    }
}
