//! The host TCP socket capability (`std::net`): opaque numeric handles over
//! one process-wide socket registry.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use xulo_port_api::{Net, PortError, PortResult};

/// The host TCP capability. Every instance shares the process-wide registry.
#[derive(Clone, Copy, Debug, Default)]
pub struct HostNet;

enum Socket {
    Listener(TcpListener),
    Stream(Arc<Mutex<TcpStream>>),
}

/// Handles are process-wide: a listener opened on one thread serves on
/// another (Rust tests and future host threads), exactly like child handles.
fn registry() -> &'static Mutex<HashMap<i64, Socket>> {
    static REGISTRY: OnceLock<Mutex<HashMap<i64, Socket>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);

fn fail(message: impl Into<String>) -> PortError {
    PortError::new(message)
}

fn lookup(handle: i64) -> PortResult<()> {
    if registry().lock().unwrap().contains_key(&handle) {
        Ok(())
    } else {
        Err(fail(format!("socket handle {handle} is not open")))
    }
}

fn register(socket: Socket) -> i64 {
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    registry().lock().unwrap().insert(handle, socket);
    handle
}

fn resolve(addr: &str) -> PortResult<Vec<std::net::SocketAddr>> {
    addr.to_socket_addrs()
        .map(|iter| iter.collect())
        .map_err(|e| fail(format!("cannot resolve `{addr}`: {e}")))
}

fn budget(timeout_ms: Option<u64>) -> Option<Duration> {
    timeout_ms.map(Duration::from_millis)
}

fn stream_of(handle: i64) -> PortResult<Arc<Mutex<TcpStream>>> {
    lookup(handle)?;
    match registry().lock().unwrap().get(&handle) {
        Some(Socket::Stream(s)) => Ok(Arc::clone(s)),
        Some(Socket::Listener(_)) => Err(fail(format!(
            "socket handle {handle} is a listener, not a stream"
        ))),
        None => Err(fail(format!("socket handle {handle} is not open"))),
    }
}

impl Net for HostNet {
    fn tcp_listen(&self, addr: &str) -> PortResult<i64> {
        let addrs = resolve(addr)?;
        let mut last = format!("cannot listen on `{addr}`");
        for candidate in addrs {
            match TcpListener::bind(candidate) {
                Ok(listener) => {
                    let _ = listener.set_nonblocking(false);
                    return Ok(register(Socket::Listener(listener)));
                }
                Err(e) => last = format!("cannot listen on `{addr}`: {e}"),
            }
        }
        Err(fail(last))
    }

    fn tcp_accept(&self, listener: i64, timeout_ms: Option<u64>) -> PortResult<i64> {
        lookup(listener)?;
        let taken = registry().lock().unwrap().remove(&listener);
        let Some(socket) = taken else {
            return Err(fail(format!("socket handle {listener} is not open")));
        };
        let l = match socket {
            Socket::Listener(l) => l,
            other => {
                registry().lock().unwrap().insert(listener, other);
                return Err(fail(format!(
                    "socket handle {listener} is a stream, not a listener"
                )));
            }
        };
        // A budget is polled through a non-blocking accept loop: the listener
        // has no accept-with-timeout of its own. The listener is put back in
        // either case, so a timed-out accept leaves it usable for the next try.
        let accepted = match budget(timeout_ms) {
            None => l.accept().map_err(|e| fail(format!("accept failed: {e}"))),
            Some(limit) => {
                let _ = l.set_nonblocking(true);
                let deadline = Instant::now() + limit;
                let mut result = Err(fail(format!("accept timed out after {timeout_ms:?} ms")));
                loop {
                    match l.accept() {
                        Ok(pair) => {
                            result = Ok(pair);
                            break;
                        }
                        Err(e)
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            if Instant::now() >= deadline {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Err(e) => {
                            result = Err(fail(format!("accept failed: {e}")));
                            break;
                        }
                    }
                }
                let _ = l.set_nonblocking(false);
                result
            }
        };
        registry().lock().unwrap().insert(listener, Socket::Listener(l));
        match accepted {
            Ok((stream, _peer)) => {
                let _ = stream.set_nonblocking(false);
                Ok(register(Socket::Stream(Arc::new(Mutex::new(stream)))))
            }
            Err(e) => Err(e),
        }
    }

    fn tcp_connect(&self, addr: &str, timeout_ms: Option<u64>) -> PortResult<i64> {
        let addrs = resolve(addr)?;
        let mut last = format!("cannot connect to `{addr}`");
        for candidate in addrs {
            let connected = match budget(timeout_ms) {
                None => TcpStream::connect(candidate),
                Some(limit) => TcpStream::connect_timeout(&candidate, limit),
            };
            match connected {
                Ok(stream) => {
                    let _ = stream.set_nonblocking(false);
                    return Ok(register(Socket::Stream(Arc::new(Mutex::new(stream)))));
                }
                Err(e) => last = format!("cannot connect to `{addr}`: {e}"),
            }
        }
        Err(fail(last))
    }

    fn read(
        &self,
        handle: i64,
        max: usize,
        timeout_ms: Option<u64>,
    ) -> PortResult<Option<String>> {
        Ok(self
            .read_bytes(handle, max, timeout_ms)?
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
    }

    fn read_bytes(
        &self,
        handle: i64,
        max: usize,
        timeout_ms: Option<u64>,
    ) -> PortResult<Option<Vec<u8>>> {
        let stream = stream_of(handle)?;
        let mut s = stream.lock().unwrap();
        let applied = s.set_read_timeout(budget(timeout_ms));
        let mut buf = vec![0u8; max];
        let out = match s.read(&mut buf) {
            Ok(0) => Ok(None),
            Ok(n) => {
                buf.truncate(n);
                Ok(Some(buf))
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Err(fail(format!("read timed out after {timeout_ms:?} ms")))
            }
            Err(e) => Err(fail(format!("read failed: {e}"))),
        };
        // The budget is a property of the call: clear it so the next read
        // without an argument waits without limit again.
        if applied.is_ok() {
            let _ = s.set_read_timeout(None);
        }
        out
    }

    fn write(&self, handle: i64, text: &str, timeout_ms: Option<u64>) -> PortResult<i64> {
        let stream = stream_of(handle)?;
        let mut s = stream.lock().unwrap();
        let applied = s.set_write_timeout(budget(timeout_ms));
        let out = match s.write_all(text.as_bytes()) {
            Ok(()) => Ok(text.len() as i64),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Err(fail(format!("write timed out after {timeout_ms:?} ms")))
            }
            Err(e) => Err(fail(format!("write failed: {e}"))),
        };
        if applied.is_ok() {
            let _ = s.set_write_timeout(None);
        }
        out
    }

    fn shutdown(&self, handle: i64) -> PortResult<()> {
        let stream = stream_of(handle)?;
        match stream.lock().unwrap().shutdown(Shutdown::Both) {
            Ok(()) => Ok(()),
            Err(e) => Err(fail(format!("shutdown failed: {e}"))),
        }
    }

    fn shutdown_write(&self, handle: i64) -> PortResult<()> {
        let stream = stream_of(handle)?;
        match stream.lock().unwrap().shutdown(Shutdown::Write) {
            Ok(()) => Ok(()),
            Err(e) => Err(fail(format!("shutdown failed: {e}"))),
        }
    }

    fn close(&self, handle: i64) -> PortResult<()> {
        lookup(handle)?;
        registry().lock().unwrap().remove(&handle);
        Ok(())
    }

    fn local_addr(&self, handle: i64) -> PortResult<String> {
        lookup(handle)?;
        match registry().lock().unwrap().get(&handle) {
            Some(Socket::Listener(l)) => l
                .local_addr()
                .map(|a| a.to_string())
                .map_err(|e| fail(format!("local_addr failed: {e}"))),
            Some(Socket::Stream(s)) => s
                .lock()
                .unwrap()
                .local_addr()
                .map(|a| a.to_string())
                .map_err(|e| fail(format!("local_addr failed: {e}"))),
            None => Err(fail(format!("socket handle {handle} is not open"))),
        }
    }

    fn peer_addr(&self, handle: i64) -> PortResult<String> {
        let stream = stream_of(handle)?;
        stream
            .lock()
            .unwrap()
            .peer_addr()
            .map(|a| a.to_string())
            .map_err(|e| fail(format!("peer_addr failed: {e}")))
    }
}
