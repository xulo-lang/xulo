//! The `Fs` namespace: the whole-file filesystem operations exposed to Xulo
//! programs. Every fallible operation reports its failure as a message string
//! (`Result<T, Error>` in the language); `exists` is a total predicate and
//! never fails. The host state comes from the `fs` capability; this module
//! holds the language-facing records and result mapping.

use xulo_port_api::{FileStat, Fs};

/// What `stat` reports about one path: its kind, size, modification time, and
/// permission bits (spec `modules/fs.md` Inspecting a file).
pub struct Stat {
    pub kind: String,
    pub size: u64,
    pub modified: u64,
    pub mode: u64,
}

impl From<FileStat> for Stat {
    fn from(stat: FileStat) -> Self {
        Self {
            kind: stat.kind,
            size: stat.size,
            modified: stat.modified,
            mode: stat.mode,
        }
    }
}

/// `Fs::read(path)`: the entire file as a string; a missing file, a
/// directory, or invalid UTF-8 is a failure.
pub fn read(port: &dyn Fs, path: &str) -> Result<String, String> {
    port.read(path).map_err(|error| error.message)
}

/// `Fs::write(path, content)`: create the file or truncate it to `content`;
/// missing parent directories are a failure.
pub fn write(port: &dyn Fs, path: &str, content: &str) -> Result<(), String> {
    port.write(path, content).map_err(|error| error.message)
}

/// `Fs::append(path, content)`: grow the file by `content`, creating it when
/// absent; never truncates.
pub fn append(port: &dyn Fs, path: &str, content: &str) -> Result<(), String> {
    port.append(path, content).map_err(|error| error.message)
}

/// `Fs::exists(path)`: whether a file or directory is there. A path that
/// cannot be probed (permission, invalid syntax) counts as absent, so the
/// predicate stays total.
pub fn exists(port: &dyn Fs, path: &str) -> bool {
    port.exists(path)
}

/// `Fs::create_new(path, contents)`: create a new file containing `contents`,
/// failing when anything already exists at `path`.
pub fn create_new(port: &dyn Fs, path: &str, contents: &str) -> Result<(), String> {
    port.create_new(path, contents)
        .map_err(|error| error.message)
}

/// `Fs::touch(path)`: create an empty file when absent; refresh an existing
/// entry's modification time, keeping every byte it held.
pub fn touch(port: &dyn Fs, path: &str) -> Result<(), String> {
    port.touch(path).map_err(|error| error.message)
}

/// `Fs::set_times(path, modified)`: stamp `path`'s modification time to
/// `modified` milliseconds since the Unix epoch; never creates.
pub fn set_times(port: &dyn Fs, path: &str, modified: u64) -> Result<(), String> {
    port.set_times(path, modified)
        .map_err(|error| error.message)
}

/// `Fs::set_mode(path, mode)`: set the entry's permission bits to the low 12
/// bits of a POSIX mode; the domain `0 …= 4095` is checked before the host.
pub fn set_mode(port: &dyn Fs, path: &str, mode: u64) -> Result<(), String> {
    port.set_mode(path, mode).map_err(|error| error.message)
}

/// `Fs::remove(path)`: delete one file; a directory path is a failure.
pub fn remove(port: &dyn Fs, path: &str) -> Result<(), String> {
    port.remove(path).map_err(|error| error.message)
}

/// `Fs::mkdir(path)`: create the directory, including missing parents.
pub fn mkdir(port: &dyn Fs, path: &str) -> Result<(), String> {
    port.mkdir(path).map_err(|error| error.message)
}

/// `Fs::realpath(path)`: the absolute, link-free path that names what `path`
/// names; a missing component or broken link is a failure.
pub fn realpath(port: &dyn Fs, path: &str) -> Result<String, String> {
    port.realpath(path).map_err(|error| error.message)
}

/// `Fs::stat(path)`: what the path is — kind, size, modification time,
/// permission bits — following symlinks; anything that is not a file or a
/// directory is a failure.
pub fn stat(port: &dyn Fs, path: &str) -> Result<Stat, String> {
    port.stat(path)
        .map(Stat::from)
        .map_err(|error| error.message)
}

/// `Fs::copy(from, to)`: copy `from`'s bytes to `to`, replacing `to`'s
/// previous content; a copy onto its own source is a failure.
pub fn copy(port: &dyn Fs, from: &str, to: &str) -> Result<(), String> {
    port.copy(from, to).map_err(|error| error.message)
}

/// `Fs::rename(from, to)`: move `from` to `to`, replacing `to` when the two
/// agree in kind; a move onto the same path is a failure.
pub fn rename(port: &dyn Fs, from: &str, to: &str) -> Result<(), String> {
    port.rename(from, to).map_err(|error| error.message)
}

/// `Fs::remove_dir(path)`: delete the directory and everything in it.
pub fn remove_dir(port: &dyn Fs, path: &str) -> Result<(), String> {
    port.remove_dir(path).map_err(|error| error.message)
}

/// `Fs::read_dir(path)`: the bare names of everything in the directory, sorted
/// so the answer is stable across hosts.
pub fn read_dir(port: &dyn Fs, path: &str) -> Result<Vec<String>, String> {
    port.read_dir(path).map_err(|error| error.message)
}

/// `Fs::walk(path)`: the starting path and every path beneath it, the start
/// first and each directory before its contents; a symlink on the way down is
/// listed but never entered.
pub fn walk(port: &dyn Fs, path: &str) -> Result<Vec<String>, String> {
    port.walk(path).map_err(|error| error.message)
}

/// `Fs::read_bytes(path)`: the whole file as raw bytes, one element per byte;
/// any content is `Ok`, only path failures are `Err`.
pub fn read_bytes(port: &dyn Fs, path: &str) -> Result<Vec<u8>, String> {
    port.read_bytes(path).map_err(|error| error.message)
}

/// `Fs::write_bytes(path, bytes)`: create or truncate the file, then write the
/// bytes; no decoding in either direction.
pub fn write_bytes(port: &dyn Fs, path: &str, bytes: &[u8]) -> Result<(), String> {
    port.write_bytes(path, bytes)
        .map_err(|error| error.message)
}

/// `Fs::append_bytes(path, bytes)`: grow the file by the bytes, creating it
/// when absent; never truncates.
pub fn append_bytes(port: &dyn Fs, path: &str, bytes: &[u8]) -> Result<(), String> {
    port.append_bytes(path, bytes)
        .map_err(|error| error.message)
}

/// `Fs::temp_file(prefix)`: create a unique empty file in the host's temporary
/// directory and yield its path.
pub fn temp_file(port: &dyn Fs, prefix: Option<&str>) -> Result<String, String> {
    port.temp_file(None, prefix).map_err(|error| error.message)
}

/// `Fs::temp_dir(prefix)`: create a unique empty directory in the host's
/// temporary directory and yield its path.
pub fn temp_dir(port: &dyn Fs, prefix: Option<&str>) -> Result<String, String> {
    port.temp_dir(None, prefix).map_err(|error| error.message)
}

/// `Fs::temp_file_in(dir, prefix)`: create a unique empty file inside `dir`;
/// `dir` must already exist and be a directory.
pub fn temp_file_in(
    port: &dyn Fs,
    dir: &str,
    prefix: Option<&str>,
) -> Result<String, String> {
    port.temp_file(Some(dir), prefix)
        .map_err(|error| error.message)
}

/// `Fs::temp_dir_in(dir, prefix)`: create a unique empty directory inside `dir`.
pub fn temp_dir_in(
    port: &dyn Fs,
    dir: &str,
    prefix: Option<&str>,
) -> Result<String, String> {
    port.temp_dir(Some(dir), prefix)
        .map_err(|error| error.message)
}
