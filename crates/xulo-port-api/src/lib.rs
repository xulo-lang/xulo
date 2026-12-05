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

/// A platform-port failure. The message becomes the language `Error.message`
/// at the `xulo-std` boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortError {
    pub message: String,
}

impl PortError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for PortError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// A port operation's result.
pub type PortResult<T> = Result<T, PortError>;

/// A standard stream for the `io` capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Stdin,
    Stdout,
    Stderr,
}

/// The process-stream capability (`std::io`).
pub trait Io {
    /// Write `text` (plus a newline when `newline`) and flush.
    fn write(&self, stream: Stream, text: &str, newline: bool) -> PortResult<()>;
    /// Flush a stream's buffered output.
    fn flush(&self, stream: Stream) -> PortResult<()>;
    /// The next line without its terminator, or `None` at end of input.
    fn read_line(&self) -> PortResult<Option<String>>;
    /// Every remaining byte of stdin as a string.
    fn read_all(&self) -> PortResult<String>;
    /// Up to `max` raw bytes, or `None` at end of input. `xulo-std` decodes
    /// UTF-8 and keeps an incomplete trailing sequence for the next call.
    fn read_bytes(&self, max: usize) -> PortResult<Option<Vec<u8>>>;
    /// Whether a stream is a terminal.
    fn is_tty(&self, stream: Stream) -> bool;
}

/// What `std::fs::stat` reports about one path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStat {
    /// `"file"` or `"directory"`.
    pub kind: String,
    pub size: u64,
    /// Milliseconds since the Unix epoch (`0` when the host will not say).
    pub modified: u64,
    /// POSIX permission bits (the low 12 bits of the host's mode).
    pub mode: u64,
}

/// The filesystem capability (`std::fs`), whole-file operations plus
/// inspection, directories, and temporaries.
pub trait Fs {
    fn read(&self, path: &str) -> PortResult<String>;
    fn write(&self, path: &str, content: &str) -> PortResult<()>;
    fn append(&self, path: &str, content: &str) -> PortResult<()>;
    fn exists(&self, path: &str) -> bool;
    fn create_new(&self, path: &str, contents: &str) -> PortResult<()>;
    fn touch(&self, path: &str) -> PortResult<()>;
    fn set_times(&self, path: &str, modified_ms: u64) -> PortResult<()>;
    fn set_mode(&self, path: &str, mode: u64) -> PortResult<()>;
    fn remove(&self, path: &str) -> PortResult<()>;
    fn mkdir(&self, path: &str) -> PortResult<()>;
    fn realpath(&self, path: &str) -> PortResult<String>;
    fn stat(&self, path: &str) -> PortResult<FileStat>;
    fn copy(&self, from: &str, to: &str) -> PortResult<()>;
    fn rename(&self, from: &str, to: &str) -> PortResult<()>;
    fn remove_dir(&self, path: &str) -> PortResult<()>;
    fn read_dir(&self, path: &str) -> PortResult<Vec<String>>;
    fn walk(&self, path: &str) -> PortResult<Vec<String>>;
    fn read_bytes(&self, path: &str) -> PortResult<Vec<u8>>;
    fn write_bytes(&self, path: &str, bytes: &[u8]) -> PortResult<()>;
    fn append_bytes(&self, path: &str, bytes: &[u8]) -> PortResult<()>;
    /// A unique empty file: in `dir`, or in the host's temporary directory
    /// when `None`.
    fn temp_file(&self, dir: Option<&str>, prefix: Option<&str>) -> PortResult<String>;
    /// A unique empty directory: in `dir`, or the host's temporary directory.
    fn temp_dir(&self, dir: Option<&str>, prefix: Option<&str>) -> PortResult<String>;
}

/// The OS capability: environment, working directory, and host identity
/// (`std::os`). Its `tmp_dir`/`home_dir`/`chdir` members also need the
/// filesystem; the compile-time gate checks the `{os, fs}` pair.
pub trait Os {
    fn getenv(&self, name: &str) -> PortResult<Option<String>>;
    fn setenv(&self, name: &str, value: &str) -> PortResult<()>;
    fn unsetenv(&self, name: &str) -> PortResult<()>;
    fn cwd(&self) -> PortResult<String>;
    fn chdir(&self, path: &str) -> PortResult<()>;
    fn home_dir(&self) -> PortResult<String>;
    fn tmp_dir(&self) -> String;
    fn pid(&self) -> i64;
    fn platform(&self) -> &'static str;
    fn arch(&self) -> &'static str;
    fn cpu_count(&self) -> i64;
    fn host_name(&self) -> PortResult<String>;
    fn user_name(&self) -> PortResult<String>;
    fn exec_path(&self) -> PortResult<String>;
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
    os: Option<Rc<dyn Os>>,
    io: Option<Rc<dyn Io>>,
    fs: Option<Rc<dyn Fs>>,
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

    /// Add the OS capability.
    pub fn with_os(mut self, os: Rc<dyn Os>) -> Self {
        self.os = Some(os);
        self
    }

    /// Add the process-stream capability.
    pub fn with_io(mut self, io: Rc<dyn Io>) -> Self {
        self.io = Some(io);
        self
    }

    /// Add the filesystem capability.
    pub fn with_fs(mut self, fs: Rc<dyn Fs>) -> Self {
        self.fs = Some(fs);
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

    /// The OS capability, if this target supplies one.
    pub fn os(&self) -> Option<&dyn Os> {
        self.os.as_deref()
    }

    /// The process-stream capability, if this target supplies one.
    pub fn io(&self) -> Option<&dyn Io> {
        self.io.as_deref()
    }

    /// The filesystem capability, if this target supplies one.
    pub fn fs(&self) -> Option<&dyn Fs> {
        self.fs.as_deref()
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

    /// The OS capability or the capability it is missing.
    pub fn require_os(&self) -> Result<&dyn Os, MissingCapability> {
        self.os().ok_or(MissingCapability { capability: "os" })
    }

    /// The process-stream capability or the capability it is missing.
    pub fn require_io(&self) -> Result<&dyn Io, MissingCapability> {
        self.io().ok_or(MissingCapability { capability: "io" })
    }

    /// The filesystem capability or the capability it is missing.
    pub fn require_fs(&self) -> Result<&dyn Fs, MissingCapability> {
        self.fs().ok_or(MissingCapability { capability: "fs" })
    }
}
