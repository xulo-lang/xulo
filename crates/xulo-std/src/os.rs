//! The `Os` namespace: process and host identity, the working directory, and
//! the environment. Every fallible operation reports its failure as a message
//! string (`Result<T, Error>` in the language); `pid`, `platform`, and `arch`
//! are total. The host state comes from the `os` capability; this module holds
//! only the language-level validation and result mapping.

use xulo_port_api::Os;

/// `Os::getenv(name)`: the value of an environment variable, or
/// `Result::Ok(null)` when the variable is unset. A variable whose bytes are
/// not valid UTF-8 is a failure, not a lie of `null`.
pub fn getenv(os: &dyn Os, name: &str) -> Result<Option<String>, String> {
    os.getenv(name).map_err(|error| error.message)
}

/// `Os::setenv(name, value)`: set an environment variable for this process.
/// A name that is empty or contains `=` is a failure — the OS would reject
/// it, and the host must not panic on a program's mistake.
pub fn setenv(os: &dyn Os, name: &str, value: &str) -> Result<(), String> {
    validate_env_name(name, "set")?;
    if value.contains('\0') {
        return Err(format!(
            "cannot set environment variable '{name}': name or value contains a NUL byte"
        ));
    }
    os.setenv(name, value).map_err(|error| error.message)
}

/// `Os::cwd()`: the process's current working directory as a string.
pub fn cwd(os: &dyn Os) -> Result<String, String> {
    os.cwd().map_err(|error| error.message)
}

/// `Os::chdir(path)`: change the process's current working directory.
pub fn chdir(os: &dyn Os, path: &str) -> Result<(), String> {
    os.chdir(path).map_err(|error| error.message)
}

/// `Os::pid()`: the process id. Total — every process has one.
pub fn pid(os: &dyn Os) -> i64 {
    os.pid()
}

/// `Os::platform()`: the operating-system family — `"linux"`, `"macos"`,
/// `"windows"`, … Total, because the program is always running on one.
pub fn platform(os: &dyn Os) -> &'static str {
    os.platform()
}

/// `Os::arch()`: the CPU architecture — `"x86_64"`, `"aarch64"`, … Total.
pub fn arch(os: &dyn Os) -> &'static str {
    os.arch()
}

/// `Os::unsetenv(name)`: remove a variable from this process's environment.
pub fn unsetenv(os: &dyn Os, name: &str) -> Result<(), String> {
    validate_env_name(name, "unset")?;
    os.unsetenv(name).map_err(|error| error.message)
}

/// `Os::tmp_dir()`: the host's temporary directory. Total; it does not probe
/// existence.
pub fn tmp_dir(os: &dyn Os) -> String {
    os.tmp_dir()
}

/// `Os::home_dir()`: the current user's home directory; an unset or empty
/// variable is `Err` (absence is a failure here, spec `modules/os.md`).
pub fn home_dir(os: &dyn Os) -> Result<String, String> {
    os.home_dir().map_err(|error| error.message)
}

/// `Os::host_name()`: the machine's name, or `Err` when the host will not say.
pub fn host_name(os: &dyn Os) -> Result<String, String> {
    os.host_name().map_err(|error| error.message)
}

/// `Os::user_name()`: the account the process runs as, or `Err`.
pub fn user_name(os: &dyn Os) -> Result<String, String> {
    os.user_name().map_err(|error| error.message)
}

/// `Os::exec_path()`: the executable the host started, with symbolic links
/// resolved (spec `modules/os.md`).
pub fn exec_path(os: &dyn Os) -> Result<String, String> {
    os.exec_path().map_err(|error| error.message)
}

/// `Os::cpu_count()`: the logical processors available to the process; at
/// least 1 (spec `modules/os.md`).
pub fn cpu_count(os: &dyn Os) -> i64 {
    os.cpu_count()
}

/// The environment-name rules the OS itself enforces (non-empty, no `=`, no
/// NUL); a violation is reported before the port call.
fn validate_env_name(name: &str, action: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(format!(
            "cannot {action} environment variable: name is empty"
        ));
    }
    if name.contains('=') {
        return Err(format!(
            "cannot {action} environment variable '{name}': name contains '='"
        ));
    }
    if name.contains('\0') {
        return Err(format!(
            "cannot {action} environment variable '{name}': name contains a NUL byte"
        ));
    }
    Ok(())
}
