//! The host platform port: the Windows/Linux/macOS capability implementations.
//!
//! Not a `std` module and not a user package (ADR §4.7). The interpreter
//! installs [`capabilities`] through `Interpreter::new`; AOT entry points use
//! the same implementation through `xulo-std`'s host shim.

use std::env;
use std::io::Read;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use xulo_port_api::{Capabilities, Clock, Entropy, MissingCapability, Os, PortError, PortResult};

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

/// The host OS capability: environment, working directory, and identity.
#[derive(Clone, Copy, Debug, Default)]
pub struct HostOs;

impl Os for HostOs {
    fn getenv(&self, name: &str) -> PortResult<Option<String>> {
        match env::var(name) {
            Ok(value) => Ok(Some(value)),
            Err(env::VarError::NotPresent) => Ok(None),
            Err(env::VarError::NotUnicode(_)) => Err(PortError::new(format!(
                "cannot read environment variable '{name}': value is not valid UTF-8"
            ))),
        }
    }

    fn setenv(&self, name: &str, value: &str) -> PortResult<()> {
        // SAFETY: `xulo-std` validates the name/value before calling the port
        // (non-empty, no `=`, no NUL); tasks are cooperative green threads on
        // one OS thread, so no concurrent reader can see a torn environment.
        unsafe { env::set_var(name, value) };
        Ok(())
    }

    fn unsetenv(&self, name: &str) -> PortResult<()> {
        // SAFETY: the name is validated by `xulo-std`; tasks share one OS
        // thread (spec `concurrency.md`).
        unsafe { env::remove_var(name) };
        Ok(())
    }

    fn cwd(&self) -> PortResult<String> {
        env::current_dir()
            .map(|path| path.to_string_lossy().into_owned())
            .map_err(|e| PortError::new(format!("cannot get current directory: {e}")))
    }

    fn chdir(&self, path: &str) -> PortResult<()> {
        env::set_current_dir(path)
            .map_err(|e| PortError::new(format!("cannot change directory to '{path}': {e}")))
    }

    fn home_dir(&self) -> PortResult<String> {
        let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        match env::var_os(var) {
            Some(value) if !value.is_empty() => Ok(value.to_string_lossy().into_owned()),
            _ => Err(PortError::new(format!(
                "cannot determine the home directory: `{var}` is not set"
            ))),
        }
    }

    fn tmp_dir(&self) -> String {
        #[cfg(not(windows))]
        if let Some(value) = env::var_os("TMPDIR").filter(|value| !value.is_empty()) {
            return value.to_string_lossy().into_owned();
        }
        env::temp_dir().to_string_lossy().into_owned()
    }

    fn pid(&self) -> i64 {
        i64::from(std::process::id())
    }

    fn platform(&self) -> &'static str {
        env::consts::OS
    }

    fn arch(&self) -> &'static str {
        env::consts::ARCH
    }

    fn cpu_count(&self) -> i64 {
        std::thread::available_parallelism()
            .map(|n| n.get() as i64)
            .unwrap_or(1)
            .max(1)
    }

    fn host_name(&self) -> PortResult<String> {
        #[cfg(windows)]
        {
            match env::var_os("COMPUTERNAME") {
                Some(value) if !value.is_empty() => Ok(value.to_string_lossy().into_owned()),
                _ => Err(PortError::new("cannot determine the host name")),
            }
        }
        #[cfg(not(windows))]
        {
            unix_host_name().ok_or_else(|| PortError::new("cannot determine the host name"))
        }
    }

    fn user_name(&self) -> PortResult<String> {
        let var = if cfg!(windows) { "USERNAME" } else { "USER" };
        match env::var_os(var) {
            Some(value) if !value.is_empty() => Ok(value.to_string_lossy().into_owned()),
            _ => Err(PortError::new(format!(
                "cannot determine the user name: `{var}` is not set"
            ))),
        }
    }

    fn exec_path(&self) -> PortResult<String> {
        let exe = env::current_exe()
            .map_err(|e| PortError::new(format!("cannot determine the executable path: {e}")))?;
        Ok(std::fs::canonicalize(&exe)
            .unwrap_or(exe)
            .to_string_lossy()
            .into_owned())
    }
}

#[cfg(not(windows))]
fn unix_host_name() -> Option<String> {
    // Linux keeps it in /etc/hostname; macOS usually has no such file, so
    // fall back to the hostname command and then the environment.
    if let Ok(name) = std::fs::read_to_string("/etc/hostname") {
        let name = name.trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    if let Ok(out) = std::process::Command::new("hostname").output()
        && out.status.success()
    {
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !name.is_empty() {
            return Some(name);
        }
    }
    env::var("HOSTNAME").ok().filter(|name| !name.is_empty())
}

/// The host clock source.
pub fn clock() -> Rc<dyn Clock> {
    Rc::new(HostClock)
}

/// The host entropy source.
pub fn entropy() -> Rc<dyn Entropy> {
    Rc::new(HostEntropy)
}

/// The host OS capability.
pub fn os() -> Rc<dyn Os> {
    Rc::new(HostOs)
}

/// Every capability the host supplies.
pub fn capabilities() -> Capabilities {
    Capabilities::empty()
        .with_clock(clock())
        .with_entropy(entropy())
        .with_os(os())
}
