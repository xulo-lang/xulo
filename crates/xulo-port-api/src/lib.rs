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

/// How a child starts: through the platform shell (the `run`/`launch` form),
/// or as a program with its own argument vector (the `exec` form).
#[derive(Clone, Debug)]
pub enum CommandKind {
    Shell(String),
    Direct { program: String, args: Vec<String> },
}

/// One child's full specification: how to start it plus the optional stdin
/// string, working directory, environment overlay, and lifetime budget.
#[derive(Clone, Debug)]
pub struct CommandSpec {
    pub kind: CommandKind,
    pub input: Option<String>,
    pub cwd: Option<String>,
    pub envs: Vec<(String, String)>,
    pub timeout: Option<u64>,
}

impl CommandSpec {
    /// `Command::shell(cmd)`: the spec behind `run(cmd)`.
    pub fn shell(cmd: &str) -> Self {
        Self {
            kind: CommandKind::Shell(cmd.to_string()),
            input: None,
            cwd: None,
            envs: Vec::new(),
            timeout: None,
        }
    }

    /// `Command::direct(program, args)`: the spec behind `exec`.
    pub fn direct(program: &str, args: Vec<String>) -> Self {
        Self {
            kind: CommandKind::Direct {
                program: program.to_string(),
                args,
            },
            input: None,
            cwd: None,
            envs: Vec::new(),
            timeout: None,
        }
    }

    /// `Command::input(s)`: pipe `s` to the child's stdin and close it.
    pub fn input(mut self, s: &str) -> Self {
        self.input = Some(s.to_string());
        self
    }

    /// `Command::cwd(path)`: start the child in `path`.
    pub fn cwd(mut self, path: &str) -> Self {
        self.cwd = Some(path.to_string());
        self
    }

    /// `Command::env(name, value)`: overlay one variable.
    pub fn env(mut self, name: &str, value: &str) -> Self {
        self.envs.push((name.to_string(), value.to_string()));
        self
    }

    /// `Command::timeout(ms)`: budget the child's lifetime from its start.
    pub fn timeout(mut self, ms: u64) -> Self {
        self.timeout = Some(ms);
        self
    }

    /// The shorthand's omitted trailing input argument.
    pub fn apply_input(mut self, input: Option<&str>) -> Self {
        self.input = input.map(str::to_string);
        self
    }

    /// The shorthand's omitted trailing timeout argument.
    pub fn apply_timeout(mut self, timeout: Option<u64>) -> Self {
        self.timeout = timeout;
        self
    }

    /// The command's name for diagnostics.
    pub fn display(&self) -> String {
        match &self.kind {
            CommandKind::Shell(cmd) => cmd.clone(),
            CommandKind::Direct { program, .. } => program.clone(),
        }
    }

    /// `Command::run()`: start the child and capture both streams.
    pub fn run(&self, port: &dyn Process) -> PortResult<RunOutput> {
        port.run(self)
    }

    /// `Command::launch()`: start the child and keep its handle.
    pub fn launch(&self, port: &dyn Process) -> PortResult<LaunchResult> {
        port.launch(self)
    }
}

/// One capture record (`run`, `exec`, `Command::run`, `Child::wait`): both
/// streams decoded lossily plus the exit status (`-1` when a signal killed
/// the child, which has no code).
#[derive(Clone, Debug)]
pub struct RunOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: i64,
}

/// A launched child: the port-owned handle id and its process id.
#[derive(Clone, Copy, Debug)]
pub struct LaunchResult {
    pub id: u64,
    pub pid: u64,
}

/// The TCP socket capability (`std::net`). Sockets are opaque numeric
/// handles owned by the port: a foreign, closed, or never-opened handle is a
/// clean error, and `close` releases it.
pub trait Net {
    fn tcp_listen(&self, addr: &str) -> PortResult<i64>;
    fn tcp_accept(&self, listener: i64, timeout_ms: Option<u64>) -> PortResult<i64>;
    fn tcp_connect(&self, addr: &str, timeout_ms: Option<u64>) -> PortResult<i64>;
    /// Up to `max` bytes decoded lossily; `None` at end of stream.
    fn read(&self, handle: i64, max: usize, timeout_ms: Option<u64>)
        -> PortResult<Option<String>>;
    /// Up to `max` raw bytes; `None` at end of stream. `std::http` reads the
    /// wire byte-exactly through this (headers and framed bodies).
    fn read_bytes(
        &self,
        handle: i64,
        max: usize,
        timeout_ms: Option<u64>,
    ) -> PortResult<Option<Vec<u8>>>;
    /// Write every byte; returns the byte count.
    fn write(&self, handle: i64, text: &str, timeout_ms: Option<u64>) -> PortResult<i64>;
    fn shutdown(&self, handle: i64) -> PortResult<()>;
    fn shutdown_write(&self, handle: i64) -> PortResult<()>;
    fn close(&self, handle: i64) -> PortResult<()>;
    fn local_addr(&self, handle: i64) -> PortResult<String>;
    fn peer_addr(&self, handle: i64) -> PortResult<String>;
}

/// The process capability (`std::process`): process control and child
/// processes. Handles are port-owned ids whose lifetime is explicit
/// (`wait`/`kill`), never RAII across the language boundary.
pub trait Process {
    /// Terminate the current process with `code`; never returns.
    fn exit(&self, code: i32) -> !;
    /// The process's argument vector (`argv`), starting with the program.
    fn args(&self) -> Vec<String>;
    /// Run `spec` to completion and capture both streams.
    fn run(&self, spec: &CommandSpec) -> PortResult<RunOutput>;
    /// Start `spec` without waiting.
    fn launch(&self, spec: &CommandSpec) -> PortResult<LaunchResult>;
    /// Wait for a launched child, capturing both streams.
    fn wait(&self, child: u64) -> PortResult<RunOutput>;
    /// Forcefully terminate a launched child.
    fn kill(&self, child: u64) -> PortResult<()>;
    /// A launched child's process id; total, spent or not.
    fn pid(&self, child: u64) -> u64;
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
    process: Option<Rc<dyn Process>>,
    net: Option<Rc<dyn Net>>,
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

    /// Add the process capability.
    pub fn with_process(mut self, process: Rc<dyn Process>) -> Self {
        self.process = Some(process);
        self
    }

    /// Add the TCP socket capability.
    pub fn with_net(mut self, net: Rc<dyn Net>) -> Self {
        self.net = Some(net);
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

    /// The process capability, if this target supplies one.
    pub fn process(&self) -> Option<&dyn Process> {
        self.process.as_deref()
    }

    /// The TCP socket capability, if this target supplies one.
    pub fn net(&self) -> Option<&dyn Net> {
        self.net.as_deref()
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

    /// The process capability or the capability it is missing.
    pub fn require_process(&self) -> Result<&dyn Process, MissingCapability> {
        self.process()
            .ok_or(MissingCapability { capability: "process" })
    }

    /// The TCP socket capability or the capability it is missing.
    pub fn require_net(&self) -> Result<&dyn Net, MissingCapability> {
        self.net().ok_or(MissingCapability { capability: "net" })
    }
}
