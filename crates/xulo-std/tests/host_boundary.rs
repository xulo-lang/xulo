//! Batch 2 boundary: pure modules take capability parameters instead of
//! reaching the host, and only the AOT shim (`src/host.rs`) depends on the
//! host platform port.

use std::path::{Path, PathBuf};

fn source(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

fn source_files() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    std::fs::read_dir(&dir)
        .expect("src directory")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "rs").then_some(path)
        })
        .collect()
}

#[test]
fn pure_modules_do_not_reach_the_host() {
    for file in [
        "math.rs", "time.rs", "json.rs", "regex.rs", "fmt.rs", "path.rs", "format.rs",
    ] {
        let text = source(file);
        for needle in [
            "std::fs::",
            "std::time::SystemTime",
            "std::time::Instant",
            "std::process::",
            "std::env::",
            "std::thread",
            "std::net::",
            "std::io::",
            "std::os::",
            "std::sync::",
            "xulo_port_host",
        ] {
            assert!(
                !text.contains(needle),
                "{file} must not reference `{needle}`; take a capability parameter instead"
            );
        }
    }
}

#[test]
fn only_the_host_shim_depends_on_the_host_port() {
    for path in source_files() {
        let name = path.file_name().and_then(|name| name.to_str()).unwrap();
        if name == "host.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read source");
        assert!(
            !text.contains("xulo_port_host"),
            "{name} must not reach the host port; only `host.rs` (the AOT shim) may"
        );
    }
}

#[test]
fn migrated_host_modules_use_only_the_port() {
    // Add each module here as batch 4c moves it behind a capability trait.
    let os = source("os.rs");
    for needle in [
        "std::env::",
        "std::fs::",
        "std::process::",
        "std::thread",
        "xulo_port_host",
    ] {
        assert!(
            !os.contains(needle),
            "os.rs must not reference `{needle}`; it goes through the `os` capability"
        );
    }
    let io = source("io.rs");
    for needle in [
        "std::io::stdin(",
        "std::io::stdout(",
        "std::io::stderr(",
        "xulo_port_host",
    ] {
        assert!(
            !io.contains(needle),
            "io.rs must not reference `{needle}`; it goes through the `io` capability"
        );
    }
    let fs = source("fs.rs");
    for needle in [
        "std::fs::",
        "std::env::",
        "std::process::",
        "SystemTime",
        "xulo_port_host",
    ] {
        assert!(
            !fs.contains(needle),
            "fs.rs must not reference `{needle}`; it goes through the `fs` capability"
        );
    }
    let process = source("process.rs");
    for needle in [
        "std::process::Command",
        "std::process::exit(",
        "std::process::Child",
        "std::thread",
        "Instant",
        "xulo_port_host",
    ] {
        assert!(
            !process.contains(needle),
            "process.rs must not reference `{needle}`; it goes through the `process` capability"
        );
    }
    let net = source("net.rs");
    for needle in [
        "TcpListener",
        "TcpStream",
        "ToSocketAddrs",
        "std::thread",
        "xulo_port_host",
    ] {
        assert!(
            !net.contains(needle),
            "net.rs must not reference `{needle}`; it goes through the `net` capability"
        );
    }
    let http = source("http.rs");
    for needle in [
        "TcpListener",
        "TcpStream",
        "ToSocketAddrs",
        "SocketAddr",
        "xulo_port_host",
    ] {
        assert!(
            !http.contains(needle),
            "http.rs must not reference `{needle}`; it goes through the `net` capability"
        );
    }
}

#[test]
fn std_never_depends_on_the_runtime() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let text = std::fs::read_to_string(manifest).expect("read Cargo.toml");
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            continue;
        }
        if section == "[dependencies]" && trimmed.starts_with("xulo-runtime") {
            panic!("`xulo-std` must not depend on `xulo-runtime` (ADR §4.3 rule 1)");
        }
    }
}
