//! The `process` namespace (spec `std-spec/modules/process.md`): process-level
//! control (`exit`, `args`) and the child-process surface — the one-shot
//! captures `run`/`exec`, the kept handle `launch`, and the `Command`
//! specification both shorthands are built from.
//!
//! Failures stay data: a non-zero child exit is `Ok` with `code != 0`, and
//! only the documented classes reach `Err`. The host state comes from the
//! `process` capability; the language-facing data records are re-exported
//! from `xulo-port-api` and `ChildHandle` is a port-owned handle id.

use xulo_port_api::Process;

pub use xulo_port_api::{CommandKind, CommandSpec, RunOutput};

/// A running child behind its handle: the port-owned id and the process id.
/// The handle is spent once `wait` answers, `Ok` or `Err` alike, while `pid`
/// keeps answering (the id it was given is a fact).
#[derive(Debug)]
pub struct ChildHandle {
    id: u64,
    pid: u64,
}

impl From<xulo_port_api::LaunchResult> for ChildHandle {
    fn from(result: xulo_port_api::LaunchResult) -> Self {
        Self {
            id: result.id,
            pid: result.pid,
        }
    }
}

impl ChildHandle {
    /// `Child::pid()`: the child's process id — total, spent or not.
    pub fn pid(&self) -> u64 {
        self.pid
    }

    /// `Child::kill()`: deliver a forceful termination.
    pub fn kill(&mut self, port: &dyn Process) -> Result<(), String> {
        port.kill(self.id).map_err(|error| error.message)
    }

    /// `Child::wait()`: `run` delayed — block, capture both streams, apply the
    /// launch-time budget, and reap the child. Spent after this returns.
    pub fn wait(&mut self, port: &dyn Process) -> Result<RunOutput, String> {
        port.wait(self.id).map_err(|error| error.message)
    }
}

/// Terminate the current process with `code`; output is flushed first. Never
/// returns.
pub fn exit(port: &dyn Process, code: i32) -> ! {
    port.exit(code)
}

/// `std::process::args()`: the process's argument vector (`argv`), starting
/// with the program path.
pub fn args(port: &dyn Process) -> Vec<String> {
    port.args()
}

/// `std::process::run(cmd[, input[, timeout]])`: run `cmd` through the
/// platform shell to completion and capture both streams.
pub fn run(
    port: &dyn Process,
    cmd: &str,
    input: Option<&str>,
    timeout: Option<u64>,
) -> Result<RunOutput, String> {
    CommandSpec::shell(cmd)
        .apply_input(input)
        .apply_timeout(timeout)
        .run(port)
        .map_err(|error| error.message)
}

/// `std::process::exec(program, args[, input[, timeout]])`: run `program`
/// directly — no shell, `args` becomes the child's argv exactly as given.
pub fn exec(
    port: &dyn Process,
    program: &str,
    args: &[String],
    input: Option<&str>,
    timeout: Option<u64>,
) -> Result<RunOutput, String> {
    CommandSpec::direct(program, args.to_vec())
        .apply_input(input)
        .apply_timeout(timeout)
        .run(port)
        .map_err(|error| error.message)
}

/// `std::process::launch(cmd[, input[, timeout]])`: start `cmd` through the
/// shell without waiting, yielding the handle to collect or stop it later.
pub fn launch(
    port: &dyn Process,
    cmd: &str,
    input: Option<&str>,
    timeout: Option<u64>,
) -> Result<ChildHandle, String> {
    let result = CommandSpec::shell(cmd)
        .apply_input(input)
        .apply_timeout(timeout)
        .launch(port)
        .map_err(|error| error.message)?;
    Ok(ChildHandle {
        id: result.id,
        pid: result.pid,
    })
}

/// `Command::launch` as a free function: the full-form handle from a built
/// specification.
pub fn launch_spec(port: &dyn Process, spec: &CommandSpec) -> Result<ChildHandle, String> {
    let result = spec
        .launch(port)
        .map_err(|error| error.message)?;
    Ok(ChildHandle {
        id: result.id,
        pid: result.pid,
    })
}
