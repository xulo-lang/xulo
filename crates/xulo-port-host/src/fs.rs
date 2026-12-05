//! The host filesystem capability (`std::fs`).

use std::fs as std_fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use xulo_port_api::{FileStat, Fs, PortError, PortResult};

/// The host filesystem.
#[derive(Clone, Copy, Debug, Default)]
pub struct HostFs;

fn fail(op: &str, path: &str, err: std::io::Error) -> PortError {
    PortError::new(format!("cannot {op} '{path}': {err}"))
}

fn set_modified(path: &str, when: SystemTime) -> PortResult<()> {
    // Windows refuses `SetFileTime` on a handle opened for reading only, so
    // open for write without truncating; Unix accepts the same handle.
    let file = std_fs::OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| fail("set times", path, e))?;
    file.set_modified(when)
        .map_err(|e| fail("set times", path, e))
}

fn ms_to_system_time(ms: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(ms)
}

fn system_time_to_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn set_permissions_mode(perms: &mut std_fs::Permissions, mode: u64) {
    perms.set_mode(mode as u32);
}

#[cfg(windows)]
fn set_permissions_mode(perms: &mut std_fs::Permissions, mode: u64) {
    // Windows has no POSIX mode bits; map the owner write bit to the
    // read-only attribute and ignore the rest.
    perms.set_readonly(mode & 0o200 == 0);
}

#[cfg(not(any(unix, windows)))]
fn set_permissions_mode(_perms: &mut std_fs::Permissions, _mode: u64) {}

#[cfg(unix)]
fn stat_mode(meta: &std_fs::Metadata) -> u64 {
    (meta.permissions().mode() as u64) & 0o7777
}

#[cfg(windows)]
fn stat_mode(meta: &std_fs::Metadata) -> u64 {
    let writable = !meta.permissions().readonly();
    match (meta.is_dir(), writable) {
        (true, true) => 0o777,
        (true, false) => 0o555,
        (false, true) => 0o666,
        (false, false) => 0o444,
    }
}

#[cfg(not(any(unix, windows)))]
fn stat_mode(_meta: &std_fs::Metadata) -> u64 {
    0
}

fn file_name_of(entry: &std_fs::DirEntry) -> String {
    entry.file_name().to_string_lossy().into_owned()
}

fn walk_into(dir: &Path, out: &mut Vec<String>) -> PortResult<()> {
    let dir_str = dir.to_string_lossy();
    let entries = std_fs::read_dir(dir).map_err(|e| fail("walk", &dir_str, e))?;
    let mut children: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| fail("walk", &dir_str, e))?;
        let child = dir.join(entry.file_name());
        let meta =
            std_fs::symlink_metadata(&child).map_err(|e| fail("walk", &dir_str, e))?;
        // A symlink's path is listed but never descended into, so a link
        // cycle cannot loop and a link out of the tree cannot widen the walk.
        if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
            children.push(child.clone());
        }
        out.push(child.to_string_lossy().into_owned());
    }
    children.sort();
    for child in children {
        walk_into(&child, out)?;
    }
    Ok(())
}

fn unique_path(dir: &Path, prefix: &str, is_dir: bool) -> PortResult<String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..u32::MAX {
        let name = format!("{prefix}{}_{nanos}_{attempt}", std::process::id());
        let candidate = dir.join(name);
        let created = if is_dir {
            std_fs::create_dir(&candidate)
        } else {
            std_fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
                .map(|_| ())
        };
        match created {
            Ok(()) => return Ok(candidate.to_string_lossy().into_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(fail(
                    "create temporary",
                    &candidate.to_string_lossy(),
                    e,
                ));
            }
        }
    }
    Err(PortError::new(
        "cannot create temporary entry: too many collisions".to_string(),
    ))
}

impl Fs for HostFs {
    fn read(&self, path: &str) -> PortResult<String> {
        std_fs::read_to_string(path).map_err(|e| fail("read", path, e))
    }

    fn write(&self, path: &str, content: &str) -> PortResult<()> {
        std_fs::write(path, content).map_err(|e| fail("write", path, e))
    }

    fn append(&self, path: &str, content: &str) -> PortResult<()> {
        let mut file = std_fs::OpenOptions::new()
            .append(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| fail("append", path, e))?;
        file.write_all(content.as_bytes())
            .map_err(|e| fail("append", path, e))
    }

    fn exists(&self, path: &str) -> bool {
        Path::new(path).exists()
    }

    fn create_new(&self, path: &str, contents: &str) -> PortResult<()> {
        let mut file = std_fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| fail("create", path, e))?;
        file.write_all(contents.as_bytes())
            .map_err(|e| fail("create", path, e))
    }

    fn touch(&self, path: &str) -> PortResult<()> {
        if Path::new(path).exists() {
            return set_modified(path, SystemTime::now());
        }
        std_fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| fail("touch", path, e))?;
        Ok(())
    }

    fn set_times(&self, path: &str, modified_ms: u64) -> PortResult<()> {
        set_modified(path, ms_to_system_time(modified_ms))
    }

    fn set_mode(&self, path: &str, mode: u64) -> PortResult<()> {
        if mode > 4095 {
            return Err(PortError::new(format!(
                "cannot set mode '{path}': mode {mode} outside 0 …= 4095"
            )));
        }
        let meta = std_fs::metadata(path).map_err(|e| fail("set mode", path, e))?;
        let mut perms = meta.permissions();
        set_permissions_mode(&mut perms, mode);
        std_fs::set_permissions(path, perms).map_err(|e| fail("set mode", path, e))
    }

    fn remove(&self, path: &str) -> PortResult<()> {
        std_fs::remove_file(path).map_err(|e| fail("remove", path, e))
    }

    fn mkdir(&self, path: &str) -> PortResult<()> {
        std_fs::create_dir_all(path).map_err(|e| fail("create directory", path, e))
    }

    fn realpath(&self, path: &str) -> PortResult<String> {
        std_fs::canonicalize(path)
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| fail("resolve", path, e))
    }

    fn stat(&self, path: &str) -> PortResult<FileStat> {
        let meta = std_fs::metadata(path).map_err(|e| fail("stat", path, e))?;
        let kind = if meta.is_dir() {
            "directory"
        } else if meta.is_file() {
            "file"
        } else {
            return Err(PortError::new(format!(
                "cannot stat '{path}': not a file or directory"
            )));
        };
        Ok(FileStat {
            kind: kind.to_string(),
            size: meta.len(),
            modified: meta.modified().map(system_time_to_ms).unwrap_or(0),
            mode: stat_mode(&meta),
        })
    }

    fn copy(&self, from: &str, to: &str) -> PortResult<()> {
        if !Path::new(from).exists() {
            return Err(fail(
                "copy",
                from,
                std::io::Error::new(std::io::ErrorKind::NotFound, "no such file or directory"),
            ));
        }
        let same = match (std_fs::canonicalize(from), std_fs::canonicalize(to)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if same {
            return Err(PortError::new(format!(
                "cannot copy '{from}' onto its own source"
            )));
        }
        std_fs::copy(from, to)
            .map(|_| ())
            .map_err(|e| fail("copy", from, e))
    }

    fn rename(&self, from: &str, to: &str) -> PortResult<()> {
        let same = match (std_fs::canonicalize(from), std_fs::canonicalize(to)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if same {
            return Err(PortError::new(format!(
                "cannot rename '{from}' onto itself"
            )));
        }
        std_fs::rename(from, to).map_err(|e| fail("rename", from, e))
    }

    fn remove_dir(&self, path: &str) -> PortResult<()> {
        let meta =
            std_fs::symlink_metadata(path).map_err(|e| fail("remove directory", path, e))?;
        if meta.file_type().is_symlink() {
            return Err(PortError::new(format!(
                "cannot remove directory '{path}': not a directory (it is a symbolic link)"
            )));
        }
        std_fs::remove_dir_all(path).map_err(|e| fail("remove directory", path, e))
    }

    fn read_dir(&self, path: &str) -> PortResult<Vec<String>> {
        let mut names: Vec<String> = std_fs::read_dir(path)
            .map_err(|e| fail("read directory", path, e))?
            .map(|entry| entry.map(|e| file_name_of(&e)))
            .collect::<Result<_, _>>()
            .map_err(|e| fail("read directory", path, e))?;
        names.sort();
        Ok(names)
    }

    fn walk(&self, path: &str) -> PortResult<Vec<String>> {
        let start = Path::new(path);
        let meta = std_fs::metadata(start).map_err(|e| fail("walk", path, e))?;
        if !meta.is_dir() {
            return Err(PortError::new(format!(
                "cannot walk '{path}': not a directory"
            )));
        }
        let mut out = vec![path.to_string()];
        walk_into(start, &mut out)?;
        Ok(out)
    }

    fn read_bytes(&self, path: &str) -> PortResult<Vec<u8>> {
        std_fs::read(path).map_err(|e| fail("read", path, e))
    }

    fn write_bytes(&self, path: &str, bytes: &[u8]) -> PortResult<()> {
        std_fs::write(path, bytes).map_err(|e| fail("write", path, e))
    }

    fn append_bytes(&self, path: &str, bytes: &[u8]) -> PortResult<()> {
        let mut file = std_fs::OpenOptions::new()
            .append(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| fail("append", path, e))?;
        file.write_all(bytes).map_err(|e| fail("append", path, e))
    }

    fn temp_file(&self, dir: Option<&str>, prefix: Option<&str>) -> PortResult<String> {
        let dir = host_dir(dir);
        let path = Path::new(&dir);
        if !path.is_dir() {
            return Err(PortError::new(format!(
                "cannot create temporary file in '{dir}': not a directory"
            )));
        }
        unique_path(path, prefix.unwrap_or(""), false)
    }

    fn temp_dir(&self, dir: Option<&str>, prefix: Option<&str>) -> PortResult<String> {
        let dir = host_dir(dir);
        let path = Path::new(&dir);
        if !path.is_dir() {
            return Err(PortError::new(format!(
                "cannot create temporary directory in '{dir}': not a directory"
            )));
        }
        unique_path(path, prefix.unwrap_or(""), true)
    }
}

/// The directory a temporary entry goes in: the caller's, or the host's.
fn host_dir(dir: Option<&str>) -> String {
    match dir {
        Some(dir) => dir.to_string(),
        None => std::env::temp_dir().to_string_lossy().into_owned(),
    }
}
