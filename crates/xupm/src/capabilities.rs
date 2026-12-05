//! The `--profile` capability gate (stdlib layering decision, F8).
//!
//! A profile names the capabilities a target supplies. Host supplies every
//! capability; hostless supplies none, so only the pure modules and the pure
//! members of `std::math` remain available. The check runs before the normal
//! build by loading and checking the package with the profile's capability set;
//! an unavailable module or member is a toolchain error, not a language
//! diagnostic.

use std::path::Path;

use xulo_core::error::XuloError;
use xulo_semantic::Capabilities;

/// A build target's capability profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Every host capability: the default.
    Host,
    /// Pure modules only.
    Hostless,
}

impl Profile {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "host" => Some(Self::Host),
            "hostless" => Some(Self::Hostless),
            _ => None,
        }
    }

    pub fn capabilities(self) -> Capabilities {
        match self {
            Self::Host => Capabilities::host(),
            Self::Hostless => Capabilities::empty(),
        }
    }
}

/// Check the package loadable from `entry` against `profile`. Returns the
/// first error from that capability-aware check: an unavailable module or
/// member is a toolchain error, and a face member excluded by the profile is
/// reported as the ordinary unknown name the reduced face produces.
pub fn check(entry: &Path, profile: Profile) -> Option<XuloError> {
    xulo_compiler::module::check_with_capabilities(entry, profile.capabilities()).err()
}
