//! Host defaults for the AOT entry points (`crate::ffi`).
//!
//! The interpreter gets its capabilities per instance (D8); a compiled program
//! has no interpreter, so its `xulo_*` entry points use this host registry. The
//! runtime installs the port providers once per process before the generated
//! entry runs (`xulo_init_host`); this file never names a host implementation,
//! so `xulo-std` depends only on the capability interfaces.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

use xulo_port_api::{Clock, Entropy};

/// Constructors for the process-wide host port. Function pointers keep the
/// registry `Send + Sync` without requiring the port types themselves to be.
#[derive(Clone, Copy)]
pub struct HostPorts {
    pub clock: fn() -> Rc<dyn Clock>,
    pub entropy: fn() -> Rc<dyn Entropy>,
}

static PORTS: OnceLock<HostPorts> = OnceLock::new();

/// Install the process host port. Called once by the runtime's
/// `xulo_init_host` before a compiled program runs; later calls are ignored.
pub fn install_ports(clock: fn() -> Rc<dyn Clock>, entropy: fn() -> Rc<dyn Entropy>) {
    let _ = PORTS.set(HostPorts { clock, entropy });
}

fn ports() -> &'static HostPorts {
    PORTS.get().unwrap_or_else(|| {
        panic!("xulo_init_host must run before std::time/std::math in a compiled program")
    })
}

thread_local! {
    static CLOCK: RefCell<Option<Rc<dyn Clock>>> = const { RefCell::new(None) };
    static ENTROPY: RefCell<Option<Rc<dyn Entropy>>> = const { RefCell::new(None) };
    /// The compiled path's pseudo-random stream, seeded from host entropy on
    /// first use in this thread.
    static RNG: RefCell<Option<crate::math::Rng>> = const { RefCell::new(None) };
}

fn clock() -> Rc<dyn Clock> {
    CLOCK.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| (ports().clock)())
            .clone()
    })
}

fn entropy() -> Rc<dyn Entropy> {
    ENTROPY.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| (ports().entropy)())
            .clone()
    })
}

/// A pseudo-random `float` in `[0.0, 1.0)`.
pub fn random() -> f64 {
    RNG.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let entropy = entropy();
            *slot = Some(
                crate::math::Rng::from_entropy(&*entropy)
                    .expect("the host port always supplies entropy"),
            );
        }
        slot.as_mut().expect("RNG was initialized").next_f64()
    })
}

/// A pseudo-random integer in `lo …= hi`.
pub fn random_int(lo: i64, hi: i64) -> i64 {
    RNG.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let entropy = entropy();
            *slot = Some(
                crate::math::Rng::from_entropy(&*entropy)
                    .expect("the host port always supplies entropy"),
            );
        }
        slot.as_mut().expect("RNG was initialized").next_int(lo, hi)
    })
}

/// Milliseconds since the Unix epoch.
pub fn now_millis() -> i64 {
    let clock = clock();
    crate::time::now_millis(&*clock)
}

/// Nanoseconds since the Unix epoch.
pub fn now_nanos() -> i64 {
    let clock = clock();
    crate::time::now_nanos(&*clock)
}

/// Milliseconds on the host's monotonic clock.
pub fn monotonic_millis() -> i64 {
    let clock = clock();
    crate::time::monotonic_millis(&*clock)
}

/// Nanoseconds on the host's monotonic clock.
pub fn monotonic_nanos() -> i64 {
    let clock = clock();
    crate::time::monotonic_nanos(&*clock)
}
