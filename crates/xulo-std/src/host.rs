//! Host defaults for the AOT entry points (`crate::ffi`).
//!
//! The interpreter gets its capabilities per instance (D8); a compiled program
//! has no interpreter, so its `xulo_*` entry points use this host shim. It is
//! the only file in `xulo-std` that reaches the host port directly; the pure
//! modules and `math`/`time` take capability parameters instead.

use std::cell::RefCell;

use xulo_port_host::{HostClock, HostEntropy};

static CLOCK: HostClock = HostClock;

thread_local! {
    /// The compiled path's pseudo-random stream, seeded from host entropy on
    /// first use in this thread.
    static RNG: RefCell<crate::math::Rng> =
        RefCell::new(crate::math::Rng::from_entropy(&HostEntropy)
            .expect("the host port always supplies entropy"));
}

/// A pseudo-random `float` in `[0.0, 1.0)`.
pub fn random() -> f64 {
    RNG.with(|rng| rng.borrow_mut().next_f64())
}

/// A pseudo-random integer in `lo …= hi`.
pub fn random_int(lo: i64, hi: i64) -> i64 {
    RNG.with(|rng| rng.borrow_mut().next_int(lo, hi))
}

/// Milliseconds since the Unix epoch.
pub fn now_millis() -> i64 {
    crate::time::now_millis(&CLOCK)
}

/// Nanoseconds since the Unix epoch.
pub fn now_nanos() -> i64 {
    crate::time::now_nanos(&CLOCK)
}

/// Milliseconds on the host's monotonic clock.
pub fn monotonic_millis() -> i64 {
    crate::time::monotonic_millis(&CLOCK)
}

/// Nanoseconds on the host's monotonic clock.
pub fn monotonic_nanos() -> i64 {
    crate::time::monotonic_nanos(&CLOCK)
}
