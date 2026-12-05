//! The host platform port: the Windows/Linux/macOS capability implementations.
//!
//! Not a `std` module and not a user package (ADR §4.7). The interpreter
//! installs [`capabilities`] through `Interpreter::new`; AOT entry points use
//! the same implementation through `xulo-std`'s host shim.

use std::io::Read;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use xulo_port_api::{Capabilities, Clock, Entropy, MissingCapability};

/// The host wall clock and monotonic baseline.
#[derive(Clone, Copy, Debug, Default)]
pub struct HostClock;

impl Clock for HostClock {
    fn wall_nanos(&self) -> i128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as i128)
            .unwrap_or(0)
    }

    fn monotonic_nanos(&self) -> u128 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_nanos()
    }
}

/// The host entropy source.
#[derive(Clone, Copy, Debug, Default)]
pub struct HostEntropy;

impl Entropy for HostEntropy {
    fn fill(&self, buf: &mut [u8]) -> Result<(), MissingCapability> {
        if let Ok(mut file) = std::fs::File::open("/dev/urandom")
            && file.read_exact(buf).is_ok()
        {
            return Ok(());
        }
        // Last resort: the wall clock, the process id, and the address of the
        // buffer (unpredictable enough to be non-repeating).
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        let local = buf.as_ptr() as usize as u64;
        let mut word = nanos ^ (u64::from(std::process::id()) << 32) ^ local.rotate_left(17);
        for slot in buf.iter_mut() {
            word = word
                .wrapping_add(0x9E37_79B9_7F4A_7C15)
                .rotate_left(7);
            let byte = (word >> 24) as u8;
            *slot = byte;
        }
        Ok(())
    }
}

/// The host clock source.
pub fn clock() -> Rc<dyn Clock> {
    Rc::new(HostClock)
}

/// The host entropy source.
pub fn entropy() -> Rc<dyn Entropy> {
    Rc::new(HostEntropy)
}

/// Every capability the host supplies.
pub fn capabilities() -> Capabilities {
    Capabilities::empty()
        .with_clock(clock())
        .with_entropy(entropy())
}
