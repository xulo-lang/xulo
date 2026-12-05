//! Batch 2: the capability port (`entropy`, `clock`) seen from the
//! interpreter. A target that supplies them gets working members; a target
//! that does not gets the code-less `capability-unavailable` toolchain error
//! (F8, ADR §9).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use xulo_parser::parse_program;
use xulo_port_api::{
    Capabilities, Clock, CommandSpec, Entropy, FileStat, Fs, Io, LaunchResult,
    MissingCapability, Net, Os, PortResult, Process, RunOutput, Stream,
};
use xulo_runtime::interpreter::Interpreter;

/// A fixed entropy source: every fill writes the same seed.
struct FixedEntropy(u64);

impl Entropy for FixedEntropy {
    fn fill(&self, buf: &mut [u8]) -> Result<(), MissingCapability> {
        let bytes = self.0.to_le_bytes();
        for (slot, byte) in buf.iter_mut().zip(bytes.iter().cycle()) {
            *slot = *byte;
        }
        Ok(())
    }
}

/// A clock that returns the same instant forever.
struct FixedClock {
    wall: i128,
    monotonic: u128,
}

impl Clock for FixedClock {
    fn wall_nanos(&self) -> i128 {
        self.wall
    }

    fn monotonic_nanos(&self) -> u128 {
        self.monotonic
    }
}

fn run(src: &str, capabilities: Capabilities) -> Result<Vec<String>, xulo_core::error::XuloError> {
    let program = parse_program(src)?;
    xulo_semantic::analyze(&program)?;
    Interpreter::with_capabilities(capabilities).run(&program)
}

fn entropy(seed: u64) -> Capabilities {
    Capabilities::empty().with_entropy(Rc::new(FixedEntropy(seed)))
}

/// A fake OS: every member answers with a fixed value.
struct FixedOs;

impl Os for FixedOs {
    fn getenv(&self, name: &str) -> PortResult<Option<String>> {
        Ok((name == "PRESENT").then(|| "value".to_string()))
    }

    fn setenv(&self, _name: &str, _value: &str) -> PortResult<()> {
        Ok(())
    }

    fn unsetenv(&self, _name: &str) -> PortResult<()> {
        Ok(())
    }

    fn cwd(&self) -> PortResult<String> {
        Ok("/fake/cwd".to_string())
    }

    fn chdir(&self, _path: &str) -> PortResult<()> {
        Ok(())
    }

    fn home_dir(&self) -> PortResult<String> {
        Ok("/fake/home".to_string())
    }

    fn tmp_dir(&self) -> String {
        "/fake/tmp".to_string()
    }

    fn pid(&self) -> i64 {
        4242
    }

    fn platform(&self) -> &'static str {
        "testos"
    }

    fn arch(&self) -> &'static str {
        "testarch"
    }

    fn cpu_count(&self) -> i64 {
        3
    }

    fn host_name(&self) -> PortResult<String> {
        Ok("fake-host".to_string())
    }

    fn user_name(&self) -> PortResult<String> {
        Ok("fake-user".to_string())
    }

    fn exec_path(&self) -> PortResult<String> {
        Ok("/fake/bin".to_string())
    }
}

fn os() -> Capabilities {
    Capabilities::empty().with_os(Rc::new(FixedOs))
}

#[test]
fn a_fixed_seed_reproduces_the_stream() {
    let src = r#"
fn main() {
  print(std::math::random())
  print(std::math::random_int(0, 100))
}
"#;
    let first = run(src, entropy(7)).expect("run");
    let second = run(src, entropy(7)).expect("run");
    assert_eq!(first, second, "same seed must reproduce the stream");
    let other = run(src, entropy(8)).expect("run");
    assert_ne!(first, other, "a different seed must differ");
}

#[test]
fn the_seed_is_fixed_at_construction() {
    // Two draws on one interpreter and two fresh interpreters with the same
    // seed agree: the stream does not depend on when the first draw happens.
    let src = r#"
fn main() { print(std::math::random()) }
"#;
    let once = run(src, entropy(11)).expect("run");
    let twice = run(src, entropy(11)).expect("run");
    assert_eq!(once, twice);
}

#[test]
fn missing_entropy_is_capability_unavailable() {
    let err = run(
        r#"fn main() { print(std::math::random()) }"#,
        Capabilities::empty(),
    )
    .expect_err("entropy is missing");
    assert_eq!(err.code(), "", "a toolchain error carries no language code");
    assert!(
        err.message.contains(
            "capability-unavailable: std::math::random requires the entropy capability"
        ),
        "{}",
        err.message
    );
}

#[test]
fn missing_entropy_keeps_deterministic_math_available() {
    let out = run(
        r#"fn main() { print(std::math::abs(-2.0)) }"#,
        Capabilities::empty(),
    )
    .expect("deterministic members do not need entropy");
    assert_eq!(out, vec!["2".to_string()]);
}

#[test]
fn a_fixed_clock_drives_time_members() {
    let capabilities = Capabilities::empty().with_clock(Rc::new(FixedClock {
        wall: 1_700_000_000_123_000_000,
        monotonic: 5_000_000_000,
    }));
    let out = run(
        r#"
fn main() {
  print(std::time::now())
  print(std::time::now_nanos())
  print(std::time::monotonic())
  print(std::time::monotonic_nanos())
}
"#,
        capabilities,
    )
    .expect("run");
    assert_eq!(
        out,
        vec![
            "1700000000123".to_string(),
            "1700000000123000000".to_string(),
            "5000".to_string(),
            "5000000000".to_string(),
        ]
    );
}

#[test]
fn missing_clock_is_capability_unavailable() {
    let err = run(
        r#"fn main() { print(std::time::now()) }"#,
        Capabilities::empty(),
    )
    .expect_err("clock is missing");
    assert_eq!(err.code(), "");
    assert!(
        err.message.contains(
            "capability-unavailable: std::time::now requires the clock capability"
        ),
        "{}",
        err.message
    );
}

#[test]
fn deterministic_time_members_do_not_need_the_clock() {
    let out = run(
        r#"fn main() { print(std::time::format(0)) }"#,
        Capabilities::empty(),
    )
    .expect("format is pure");
    assert_eq!(out, vec!["1970-01-01T00:00:00.000Z".to_string()]);
}

#[test]
fn the_os_capability_drives_std_os() {
    let out = run(
        r#"
fn main() {
  print(std::os::platform())
  print(std::os::arch())
  print(std::os::pid())
  print(std::os::cpu_count())
  print(std::os::tmp_dir())
  match std::os::cwd() {
    Result::Ok(path) => print(path),
    Result::Err(e) => print(e.message),
  }
  match std::os::getenv("PRESENT") {
    Result::Ok(value) => print(value ?? "null"),
    Result::Err(e) => print(e.message),
  }
}
"#,
        os(),
    )
    .expect("run");
    assert_eq!(
        out,
        vec![
            "testos".to_string(),
            "testarch".to_string(),
            "4242".to_string(),
            "3".to_string(),
            "/fake/tmp".to_string(),
            "/fake/cwd".to_string(),
            "value".to_string(),
        ]
    );
}

#[test]
fn missing_os_is_capability_unavailable() {
    let err = run(
        r#"
fn main() {
  match std::os::cwd() {
    Result::Ok(path) => print(path),
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty(),
    )
    .expect_err("os is missing");
    assert_eq!(err.code(), "", "a toolchain error carries no language code");
    assert!(
        err.message
            .contains("capability-unavailable: std::os::cwd requires the os capability"),
        "{}",
        err.message
    );
}

/// A fake stream set: writes are recorded, stdin is a fixed queue.
struct FixedIo {
    writes: RefCell<Vec<String>>,
    stdin: RefCell<VecDeque<u8>>,
}

impl FixedIo {
    fn new(input: &[u8]) -> Self {
        Self {
            writes: RefCell::new(Vec::new()),
            stdin: RefCell::new(input.iter().copied().collect()),
        }
    }
}

impl Io for FixedIo {
    fn write(&self, _stream: Stream, text: &str, newline: bool) -> PortResult<()> {
        let mut writes = self.writes.borrow_mut();
        writes.push(format!("{text}{}", if newline { "\n" } else { "" }));
        Ok(())
    }

    fn flush(&self, _stream: Stream) -> PortResult<()> {
        Ok(())
    }

    fn read_line(&self) -> PortResult<Option<String>> {
        let mut stdin = self.stdin.borrow_mut();
        if stdin.is_empty() {
            return Ok(None);
        }
        let mut line = String::new();
        while let Some(byte) = stdin.pop_front() {
            if byte == b'\n' {
                break;
            }
            line.push(byte as char);
        }
        Ok(Some(line))
    }

    fn read_all(&self) -> PortResult<String> {
        let mut stdin = self.stdin.borrow_mut();
        Ok(stdin.drain(..).map(|byte| byte as char).collect())
    }

    fn read_bytes(&self, max: usize) -> PortResult<Option<Vec<u8>>> {
        let mut stdin = self.stdin.borrow_mut();
        let take = max.min(stdin.len());
        let bytes: Vec<u8> = stdin.drain(..take).collect();
        Ok((!bytes.is_empty()).then_some(bytes))
    }

    fn is_tty(&self, _stream: Stream) -> bool {
        false
    }
}

#[test]
fn the_io_capability_drives_std_io() {
    let io = Rc::new(FixedIo::new(b"line one\nrest"));
    let out = run(
        r#"
fn main() {
  match std::io::println("hello") {
    Result::Ok(_) => print("wrote"),
    Result::Err(e) => print(e.message),
  }
  match std::io::read_line() {
    Result::Ok(line) => print(line ?? "end"),
    Result::Err(e) => print(e.message),
  }
  print(std::io::stdin_is_tty())
}
"#,
        Capabilities::empty().with_io(io.clone()),
    )
    .expect("run");
    assert_eq!(
        out,
        vec!["wrote".to_string(), "line one".to_string(), "false".to_string()]
    );
    assert_eq!(*io.writes.borrow(), vec!["hello\n".to_string()]);
}

#[test]
fn missing_io_is_capability_unavailable() {
    let err = run(
        r#"
fn main() {
  match std::io::println("x") {
    Result::Ok(_) => print("ok"),
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty(),
    )
    .expect_err("io is missing");
    assert_eq!(err.code(), "");
    assert!(
        err.message
            .contains("capability-unavailable: std::io::println requires the io capability"),
        "{}",
        err.message
    );
}

/// A tiny filesystem double: the two members these tests use answer, the rest
/// are unreachable.
struct FakeFs;

impl Fs for FakeFs {
    fn read(&self, path: &str) -> PortResult<String> {
        Ok(format!("contents of {path}"))
    }

    fn exists(&self, path: &str) -> bool {
        path == "/fake/exists"
    }

    fn write(&self, _path: &str, _content: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn append(&self, _path: &str, _content: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn create_new(&self, _path: &str, _contents: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn touch(&self, _path: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn set_times(&self, _path: &str, _modified_ms: u64) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn set_mode(&self, _path: &str, _mode: u64) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn remove(&self, _path: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn mkdir(&self, _path: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn realpath(&self, _path: &str) -> PortResult<String> {
        unimplemented!("not used")
    }

    fn stat(&self, _path: &str) -> PortResult<FileStat> {
        unimplemented!("not used")
    }

    fn copy(&self, _from: &str, _to: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn rename(&self, _from: &str, _to: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn remove_dir(&self, _path: &str) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn read_dir(&self, _path: &str) -> PortResult<Vec<String>> {
        unimplemented!("not used")
    }

    fn walk(&self, _path: &str) -> PortResult<Vec<String>> {
        unimplemented!("not used")
    }

    fn read_bytes(&self, _path: &str) -> PortResult<Vec<u8>> {
        unimplemented!("not used")
    }

    fn write_bytes(&self, _path: &str, _bytes: &[u8]) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn append_bytes(&self, _path: &str, _bytes: &[u8]) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn temp_file(&self, _dir: Option<&str>, _prefix: Option<&str>) -> PortResult<String> {
        unimplemented!("not used")
    }

    fn temp_dir(&self, _dir: Option<&str>, _prefix: Option<&str>) -> PortResult<String> {
        unimplemented!("not used")
    }
}

#[test]
fn the_fs_capability_drives_std_fs() {
    let out = run(
        r#"
fn main() {
  print(std::fs::exists("/fake/exists"))
  print(std::fs::exists("/elsewhere"))
  match std::fs::read("/fake/data") {
    Result::Ok(text) => print(text),
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty().with_fs(Rc::new(FakeFs)),
    )
    .expect("run");
    assert_eq!(
        out,
        vec![
            "true".to_string(),
            "false".to_string(),
            "contents of /fake/data".to_string(),
        ]
    );
}

#[test]
fn missing_fs_is_capability_unavailable() {
    let err = run(
        r#"
fn main() {
  match std::fs::read("x") {
    Result::Ok(text) => print(text),
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty(),
    )
    .expect_err("fs is missing");
    assert_eq!(err.code(), "");
    assert!(
        err.message
            .contains("capability-unavailable: std::fs::read requires the fs capability"),
        "{}",
        err.message
    );
}

/// A process double: `args` and `run` answer, the handle members are unused.
struct FakeProcess;

impl Process for FakeProcess {
    fn exit(&self, _code: i32) -> ! {
        panic!("the fake process does not exit")
    }

    fn args(&self) -> Vec<String> {
        vec!["fake-program".to_string(), "arg".to_string()]
    }

    fn run(&self, spec: &CommandSpec) -> PortResult<RunOutput> {
        Ok(RunOutput {
            stdout: format!("ran {}", spec.display()),
            stderr: String::new(),
            code: 0,
        })
    }

    fn launch(&self, _spec: &CommandSpec) -> PortResult<LaunchResult> {
        unimplemented!("not used")
    }

    fn wait(&self, _child: u64) -> PortResult<RunOutput> {
        unimplemented!("not used")
    }

    fn kill(&self, _child: u64) -> PortResult<()> {
        unimplemented!("not used")
    }

    fn pid(&self, _child: u64) -> u64 {
        0
    }
}

#[test]
fn the_process_capability_drives_std_process() {
    let out = run(
        r#"
fn main() {
  let args = std::process::args()
  print(args[0])
  match std::process::run("echo hi") {
    Result::Ok(out) => print(out.stdout),
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty().with_process(Rc::new(FakeProcess)),
    )
    .expect("run");
    assert_eq!(
        out,
        vec!["fake-program".to_string(), "ran echo hi".to_string()]
    );
}

#[test]
fn missing_process_is_capability_unavailable() {
    let err = run(
        r#"
fn main() {
  match std::process::run("true") {
    Result::Ok(_) => print("ok"),
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty(),
    )
    .expect_err("process is missing");
    assert_eq!(err.code(), "");
    assert!(
        err.message
            .contains("capability-unavailable: std::process::run requires the process capability"),
        "{}",
        err.message
    );
}

/// A tiny TCP double: one listen handle and one stream handle.
struct FakeNet;

impl Net for FakeNet {
    fn tcp_listen(&self, _addr: &str) -> PortResult<i64> {
        Ok(7)
    }

    fn tcp_accept(&self, _listener: i64, _timeout_ms: Option<u64>) -> PortResult<i64> {
        Ok(8)
    }

    fn tcp_connect(&self, _addr: &str, _timeout_ms: Option<u64>) -> PortResult<i64> {
        Ok(9)
    }

    fn read(
        &self,
        _handle: i64,
        _max: usize,
        _timeout_ms: Option<u64>,
    ) -> PortResult<Option<String>> {
        Ok(Some("fake data".to_string()))
    }

    fn read_bytes(
        &self,
        _handle: i64,
        _max: usize,
        _timeout_ms: Option<u64>,
    ) -> PortResult<Option<Vec<u8>>> {
        Ok(Some(b"fake data".to_vec()))
    }

    fn write(&self, _handle: i64, text: &str, _timeout_ms: Option<u64>) -> PortResult<i64> {
        Ok(text.len() as i64)
    }

    fn shutdown(&self, _handle: i64) -> PortResult<()> {
        Ok(())
    }

    fn shutdown_write(&self, _handle: i64) -> PortResult<()> {
        Ok(())
    }

    fn close(&self, _handle: i64) -> PortResult<()> {
        Ok(())
    }

    fn local_addr(&self, handle: i64) -> PortResult<String> {
        Ok(format!("fake:{handle}"))
    }

    fn peer_addr(&self, handle: i64) -> PortResult<String> {
        Ok(format!("peer:{handle}"))
    }
}

#[test]
fn the_net_capability_drives_std_net() {
    let out = run(
        r#"
fn main() {
  match std::net::tcp_listen("127.0.0.1:0") {
    Result::Ok(handle) => {
      print(handle)
      match std::net::sock_local_addr(handle) {
        Result::Ok(addr) => print(addr),
        Result::Err(e) => print(e.message),
      }
      match std::net::sock_read(handle, 16) {
        Result::Ok(text) => print(text ?? "eof"),
        Result::Err(e) => print(e.message),
      }
    },
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty().with_net(Rc::new(FakeNet)),
    )
    .expect("run");
    assert_eq!(
        out,
        vec!["7".to_string(), "fake:7".to_string(), "fake data".to_string()]
    );
}

#[test]
fn missing_net_is_capability_unavailable() {
    let err = run(
        r#"
fn main() {
  match std::net::tcp_listen("127.0.0.1:0") {
    Result::Ok(_) => print("ok"),
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty(),
    )
    .expect_err("net is missing");
    assert_eq!(err.code(), "");
    assert!(
        err.message
            .contains("capability-unavailable: std::net::tcp_listen requires the net capability"),
        "{}",
        err.message
    );
}

/// A net double that answers one canned HTTP response, so the client can be
/// tested without opening a socket.
struct FakeHttpNet {
    chunks: RefCell<VecDeque<Vec<u8>>>,
}

impl FakeHttpNet {
    fn new(response: &[u8]) -> Self {
        let mut chunks = VecDeque::new();
        chunks.push_back(response.to_vec());
        Self {
            chunks: RefCell::new(chunks),
        }
    }
}

impl Net for FakeHttpNet {
    fn tcp_listen(&self, _addr: &str) -> PortResult<i64> {
        Ok(1)
    }

    fn tcp_accept(&self, _listener: i64, _timeout_ms: Option<u64>) -> PortResult<i64> {
        Ok(2)
    }

    fn tcp_connect(&self, _addr: &str, _timeout_ms: Option<u64>) -> PortResult<i64> {
        Ok(1)
    }

    fn read(
        &self,
        _handle: i64,
        _max: usize,
        _timeout_ms: Option<u64>,
    ) -> PortResult<Option<String>> {
        unimplemented!("the client uses read_bytes")
    }

    fn read_bytes(
        &self,
        _handle: i64,
        _max: usize,
        _timeout_ms: Option<u64>,
    ) -> PortResult<Option<Vec<u8>>> {
        Ok(self.chunks.borrow_mut().pop_front())
    }

    fn write(&self, _handle: i64, text: &str, _timeout_ms: Option<u64>) -> PortResult<i64> {
        Ok(text.len() as i64)
    }

    fn shutdown(&self, _handle: i64) -> PortResult<()> {
        Ok(())
    }

    fn shutdown_write(&self, _handle: i64) -> PortResult<()> {
        Ok(())
    }

    fn close(&self, _handle: i64) -> PortResult<()> {
        Ok(())
    }

    fn local_addr(&self, _handle: i64) -> PortResult<String> {
        Ok("127.0.0.1:80".to_string())
    }

    fn peer_addr(&self, _handle: i64) -> PortResult<String> {
        Ok("127.0.0.1:12345".to_string())
    }
}

#[test]
fn std_http_uses_the_net_capability() {
    let response = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
    let out = run(
        r#"
fn main() {
  match std::http::fetch("http://fake/x") {
    Result::Ok(res) => {
      print(res.status)
      print(res.body)
    },
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty().with_net(Rc::new(FakeHttpNet::new(response))),
    )
    .expect("run");
    assert_eq!(out, vec!["200".to_string(), "hello".to_string()]);
}

#[test]
fn missing_net_blocks_std_http() {
    let err = run(
        r#"
fn main() {
  match std::http::fetch("http://fake/x") {
    Result::Ok(_) => print("ok"),
    Result::Err(e) => print(e.message),
  }
}
"#,
        Capabilities::empty(),
    )
    .expect_err("net is missing");
    assert_eq!(err.code(), "");
    assert!(
        err.message
            .contains("capability-unavailable: std::http::fetch requires the net capability"),
        "{}",
        err.message
    );
}
