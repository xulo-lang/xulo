//! The platform-port capability interfaces (ADR §4.3, §4.7).
//!
//! The kernel declares these interfaces; a port provides the implementations.
//! `std` and the interpreter depend on this crate only — never on a host
//! implementation — so a future hostless port can supply a different set.

use std::rc::Rc;

/// The clock capability (`std::time` and `std::http`'s `Date` header).
pub trait Clock {
    /// Nanoseconds since the Unix epoch.
    fn wall_nanos(&self) -> i128;
    /// Nanoseconds since the port's monotonic origin; never runs backwards.
    fn monotonic_nanos(&self) -> u128;
}

/// The entropy capability (`std::math::random`/`random_int`).
pub trait Entropy {
    /// Fill `buf` from the entropy source.
    fn fill(&self, buf: &mut [u8]) -> Result<(), MissingCapability>;
}

/// A capability the target does not provide (F8, `capability-unavailable`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingCapability {
    /// The capability name (`entropy`, `clock`, …).
    pub capability: &'static str,
}

/// The capabilities one target supplies.
///
/// Held per interpreter instance (D8): tests inject a fixed source, and
/// sub-interpreters share the parent's `Rc`. AOT programs register the host
/// set once at startup through [`crate::Capabilities`] defaults in the port.
#[derive(Clone, Default)]
pub struct Capabilities {
    clock: Option<Rc<dyn Clock>>,
    entropy: Option<Rc<dyn Entropy>>,
}

impl Capabilities {
    /// A target that supplies nothing.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Add a clock source.
    pub fn with_clock(mut self, clock: Rc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Add an entropy source.
    pub fn with_entropy(mut self, entropy: Rc<dyn Entropy>) -> Self {
        self.entropy = Some(entropy);
        self
    }

    /// The clock source, if this target supplies one.
    pub fn clock(&self) -> Option<&dyn Clock> {
        self.clock.as_deref()
    }

    /// The entropy source, if this target supplies one.
    pub fn entropy(&self) -> Option<&dyn Entropy> {
        self.entropy.as_deref()
    }

    /// The clock source or the capability it is missing.
    pub fn require_clock(&self) -> Result<&dyn Clock, MissingCapability> {
        self.clock().ok_or(MissingCapability {
            capability: "clock",
        })
    }

    /// The entropy source or the capability it is missing.
    pub fn require_entropy(&self) -> Result<&dyn Entropy, MissingCapability> {
        self.entropy().ok_or(MissingCapability {
            capability: "entropy",
        })
    }
}
