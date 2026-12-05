//! The `net` namespace: TCP sockets over IPv4/IPv6. Sockets are opaque
//! numeric handles owned by the `net` capability: a foreign, closed, or
//! never-opened handle is a clean `Err`, never a crash. v1 is synchronous and
//! blocking; a `timeout` budget is how a program bounds the freeze.

use xulo_port_api::Net;

/// Reads and writes are capped so a garbage length cannot allocate
/// arbitrarily (16 MiB of text per read is far past any framed message this
/// v1 targets).
pub const MAX_IO_BYTES: usize = 1 << 24;

/// `std::net::tcp_listen(addr)`: create and bind a listener on `addr` —
/// returns the listener handle. Port `0` asks the OS for an ephemeral port.
pub fn tcp_listen(port: &dyn Net, addr: &str) -> Result<i64, String> {
    port.tcp_listen(addr).map_err(|error| error.message)
}

/// `std::net::tcp_accept(listener)`: block until a client connects, then
/// return the new stream's handle.
pub fn tcp_accept(
    port: &dyn Net,
    listener: i64,
    timeout_ms: Option<u64>,
) -> Result<i64, String> {
    port.tcp_accept(listener, timeout_ms)
        .map_err(|error| error.message)
}

/// `std::net::tcp_connect(addr)`: block until the connection completes (or
/// fails) — returns the stream's handle.
pub fn tcp_connect(
    port: &dyn Net,
    addr: &str,
    timeout_ms: Option<u64>,
) -> Result<i64, String> {
    port.tcp_connect(addr, timeout_ms)
        .map_err(|error| error.message)
}

/// `std::net::sock_read(handle, max)`: block for up to `max` bytes of input.
/// `Ok(null)` is end-of-stream; `Ok(text)` may be shorter than `max`.
pub fn sock_read(
    port: &dyn Net,
    handle: i64,
    max: usize,
    timeout_ms: Option<u64>,
) -> Result<Option<String>, String> {
    // Argument domain first (same order as the FFI boundary): a zero or
    // oversized length is reported as itself, whatever the handle names.
    if max == 0 || max > MAX_IO_BYTES {
        return Err(format!(
            "read size must be between 1 and {MAX_IO_BYTES}, found {max}"
        ));
    }
    port.read(handle, max, timeout_ms)
        .map_err(|error| error.message)
}

/// `std::net::sock_write(handle, text)`: block until every byte of `text` is
/// handed to the kernel — returns the byte count (UTF-8 length).
pub fn sock_write(
    port: &dyn Net,
    handle: i64,
    text: &str,
    timeout_ms: Option<u64>,
) -> Result<i64, String> {
    port.write(handle, text, timeout_ms)
        .map_err(|error| error.message)
}

/// `std::net::sock_shutdown(handle)`: half-close both directions so the peer
/// sees EOF while the handle stays open for `sock_close`.
pub fn sock_shutdown(port: &dyn Net, handle: i64) -> Result<(), String> {
    port.shutdown(handle).map_err(|error| error.message)
}

/// `std::net::sock_shutdown_write(handle)`: close only the writing half.
pub fn sock_shutdown_write(port: &dyn Net, handle: i64) -> Result<(), String> {
    port.shutdown_write(handle)
        .map_err(|error| error.message)
}

/// `std::net::sock_close(handle)`: drop the socket from the registry.
pub fn sock_close(port: &dyn Net, handle: i64) -> Result<(), String> {
    port.close(handle).map_err(|error| error.message)
}

/// `std::net::sock_local_addr(handle)`: the bound address as `"ip:port"`.
pub fn sock_local_addr(port: &dyn Net, handle: i64) -> Result<String, String> {
    port.local_addr(handle).map_err(|error| error.message)
}

/// `std::net::sock_peer_addr(handle)`: the remote address of a connected
/// stream; a listener has no peer, so it is an `Err`.
pub fn sock_peer_addr(port: &dyn Net, handle: i64) -> Result<String, String> {
    port.peer_addr(handle).map_err(|error| error.message)
}
