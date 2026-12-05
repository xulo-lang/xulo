//! The host process capability (`std::process`): process control plus child
//! processes behind port-owned handle ids.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{
    Child as StdChild, ChildStderr, ChildStdin, ChildStdout, Command as StdCommand, ExitStatus,
    Stdio,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use xulo_port_api::{
    CommandKind, CommandSpec, LaunchResult, PortError, PortResult, Process, RunOutput,
};

/// Per-stream capture bound for `run`/`exec`/`Child::wait`: a command that
/// produces more than this fails with an `Err` instead of growing the host
/// process without limit.
const MAX_CAPTURE_BYTES: usize = 1 << 24;

/// The host process capability. All instances share one handle registry, so
/// the AOT entry points (which construct a fresh `HostProcess` per call) see
/// the same children as the interpreter.
#[derive(Clone, Copy, Debug, Default)]
pub struct HostProcess;

struct ChildState {
    child: Arc<Mutex<StdChild>>,
    stdout: Option<ChildStdout>,
    stderr: Option<ChildStderr>,
    /// A status `kill`'s `try_wait` already observed.
    status: Option<ExitStatus>,
    started: Instant,
    timeout: Option<u64>,
    spent: bool,
    pid: u32,
    display: String,
}

fn children() -> &'static Mutex<HashMap<u64, ChildState>> {
    static CHILDREN: OnceLock<Mutex<HashMap<u64, ChildState>>> = OnceLock::new();
    CHILDREN.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[cfg(windows)]
fn shell_command(line: &str) -> StdCommand {
    let mut c = StdCommand::new("cmd");
    c.arg("/C").arg(line);
    c
}

#[cfg(not(windows))]
fn shell_command(line: &str) -> StdCommand {
    let mut c = StdCommand::new("sh");
    c.arg("-c").arg(line);
    c
}

fn spawn(spec: &CommandSpec) -> PortResult<StdChild> {
    let display = spec.display();
    let mut cmd = match &spec.kind {
        CommandKind::Shell(line) => shell_command(line),
        CommandKind::Direct { program, args } => {
            let mut c = StdCommand::new(program);
            c.args(args);
            c
        }
    };
    cmd.stdin(if spec.input.is_some() {
        Stdio::piped()
    } else {
        Stdio::inherit()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    if let Some(dir) = &spec.cwd {
        cmd.current_dir(dir);
    }
    for (name, value) in &spec.envs {
        cmd.env(name, value);
    }
    cmd.spawn()
        .map_err(|e| PortError::new(format!("cannot run `{display}`: {e}")))
}

fn read_capped<R: Read>(mut src: R) -> (Vec<u8>, bool) {
    let mut buf = Vec::new();
    let mut limited = (&mut src).take(MAX_CAPTURE_BYTES as u64 + 1);
    let _ = limited.read_to_end(&mut buf);
    let over = buf.len() > MAX_CAPTURE_BYTES;
    if over {
        buf.truncate(MAX_CAPTURE_BYTES);
    }
    (buf, over)
}

fn drain<R: Read + Send + 'static>(
    pipe: R,
    child: Arc<Mutex<StdChild>>,
) -> std::thread::JoinHandle<(Vec<u8>, bool)> {
    std::thread::spawn(move || {
        let (buf, over) = read_capped(pipe);
        if over {
            let _ = child.lock().unwrap().kill();
        }
        (buf, over)
    })
}

fn write_stdin(mut pipe: ChildStdin, data: Vec<u8>) {
    drop(std::thread::spawn(move || {
        let _ = pipe.write_all(&data);
        drop(pipe); // EOF: `cat`-style children stop at the end of input
    }));
}

fn join_stream(
    handle: std::thread::JoinHandle<(Vec<u8>, bool)>,
    which: &str,
    display: &str,
) -> PortResult<(Vec<u8>, bool)> {
    handle
        .join()
        .map_err(|_| PortError::new(format!("{which} reader of `{display}` panicked")))
}

fn wait_until(
    child: &Arc<Mutex<StdChild>>,
    deadline: Option<Instant>,
    budget: Option<u64>,
    display: &str,
) -> PortResult<ExitStatus> {
    loop {
        let exited = child
            .lock()
            .unwrap()
            .try_wait()
            .map_err(|e| PortError::new(format!("cannot wait for `{display}`: {e}")))?;
        if let Some(status) = exited {
            return Ok(status);
        }
        if let Some(dl) = deadline
            && Instant::now() >= dl
        {
            let mut guard = child.lock().unwrap();
            let _ = guard.kill();
            let _ = guard.wait();
            return Err(PortError::new(format!(
                "`{display}` timed out after {} ms",
                budget.unwrap_or_default()
            )));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn capture(spec: &CommandSpec) -> PortResult<RunOutput> {
    let display = spec.display();
    let mut child = spawn(spec)?;
    let out_pipe = child.stdout.take().expect("stdout is piped");
    let err_pipe = child.stderr.take().expect("stderr is piped");
    let stdin_pipe = child.stdin.take();
    if let Some(data) = &spec.input {
        let pipe = stdin_pipe.expect("stdin is piped when input is set");
        write_stdin(pipe, data.clone().into_bytes());
    }
    let child = Arc::new(Mutex::new(child));
    let out_h = drain(out_pipe, Arc::clone(&child));
    let err_h = drain(err_pipe, Arc::clone(&child));
    let deadline = spec
        .timeout
        .map(|ms| Instant::now() + Duration::from_millis(ms));
    let status = wait_until(&child, deadline, spec.timeout, &display);
    let (out_bytes, out_over) = join_stream(out_h, "stdout", &display)?;
    let (err_bytes, err_over) = join_stream(err_h, "stderr", &display)?;
    let status = status?;
    if out_over || err_over {
        return Err(PortError::new(format!(
            "`{display}` output exceeds {MAX_CAPTURE_BYTES} bytes per stream"
        )));
    }
    Ok(RunOutput {
        stdout: String::from_utf8_lossy(&out_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&err_bytes).into_owned(),
        code: status.code().map(i64::from).unwrap_or(-1),
    })
}

impl Process for HostProcess {
    fn exit(&self, code: i32) -> ! {
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
        std::process::exit(code)
    }

    fn args(&self) -> Vec<String> {
        std::env::args().collect()
    }

    fn run(&self, spec: &CommandSpec) -> PortResult<RunOutput> {
        capture(spec)
    }

    fn launch(&self, spec: &CommandSpec) -> PortResult<LaunchResult> {
        let display = spec.display();
        let mut child = spawn(spec)?;
        let pid = child.id();
        let out_pipe = child.stdout.take().expect("stdout is piped");
        let err_pipe = child.stderr.take().expect("stderr is piped");
        if let Some(data) = &spec.input {
            let pipe = child
                .stdin
                .take()
                .expect("stdin is piped when input is set");
            write_stdin(pipe, data.clone().into_bytes());
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        children().lock().unwrap().insert(
            id,
            ChildState {
                child: Arc::new(Mutex::new(child)),
                stdout: Some(out_pipe),
                stderr: Some(err_pipe),
                status: None,
                started: Instant::now(),
                timeout: spec.timeout,
                spent: false,
                pid,
                display,
            },
        );
        Ok(LaunchResult {
            id,
            pid: u64::from(pid),
        })
    }

    fn wait(&self, child: u64) -> PortResult<RunOutput> {
        let mut map = children().lock().unwrap();
        let state = map
            .get_mut(&child)
            .ok_or_else(|| PortError::new(format!("unknown child handle {child}")))?;
        if state.spent {
            return Err(PortError::new(format!(
                "`{}` child handle is spent",
                state.display
            )));
        }
        state.spent = true;
        let display = state.display.clone();
        let out_pipe = state.stdout.take().expect("pipes are taken once");
        let err_pipe = state.stderr.take().expect("pipes are taken once");
        let out_h = drain(out_pipe, Arc::clone(&state.child));
        let err_h = drain(err_pipe, Arc::clone(&state.child));
        let status = match state.status.take() {
            Some(status) => Ok(status),
            None => {
                let deadline = state
                    .timeout
                    .map(|ms| state.started + Duration::from_millis(ms));
                wait_until(&state.child, deadline, state.timeout, &display)
            }
        };
        let (out_bytes, out_over) = join_stream(out_h, "stdout", &display)?;
        let (err_bytes, err_over) = join_stream(err_h, "stderr", &display)?;
        let status = status?;
        if out_over || err_over {
            return Err(PortError::new(format!(
                "`{display}` output exceeds {MAX_CAPTURE_BYTES} bytes per stream"
            )));
        }
        Ok(RunOutput {
            stdout: String::from_utf8_lossy(&out_bytes).into_owned(),
            stderr: String::from_utf8_lossy(&err_bytes).into_owned(),
            code: status.code().map(i64::from).unwrap_or(-1),
        })
    }

    fn kill(&self, child: u64) -> PortResult<()> {
        let mut map = children().lock().unwrap();
        let state = map
            .get_mut(&child)
            .ok_or_else(|| PortError::new(format!("unknown child handle {child}")))?;
        if state.spent {
            return Err(PortError::new(format!(
                "`{}` child handle is spent",
                state.display
            )));
        }
        let display = state.display.clone();
        let handle = Arc::clone(&state.child);
        let mut guard = handle.lock().unwrap();
        match guard.try_wait() {
            Ok(Some(status)) => {
                drop(guard);
                state.status = Some(status);
                return Err(PortError::new(format!(
                    "`{display}` child has already exited"
                )));
            }
            Ok(None) => {}
            Err(e) => {
                return Err(PortError::new(format!("cannot kill `{display}`: {e}")));
            }
        }
        guard
            .kill()
            .map_err(|e| PortError::new(format!("cannot kill `{display}`: {e}")))
    }

    fn pid(&self, child: u64) -> u64 {
        children()
            .lock()
            .unwrap()
            .get(&child)
            .map(|state| u64::from(state.pid))
            .unwrap_or(0)
    }
}
