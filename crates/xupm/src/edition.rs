//! Language editions (docs/toolchain-management.md).
//!
//! An edition is a calendar-year snapshot of the language rules. The first
//! edition's year is decided when the first stable release ships, so this
//! build supports none yet: [`SUPPORTED`] stays empty, and `xupm` neither
//! writes the field in `xupm new` nor warns about a missing one. Filling it in
//! later activates both behaviours without further changes.

use std::io::Write;

/// The editions this build understands, oldest first. Empty until the first
/// stable release names one.
pub const SUPPORTED: &[&str] = &[];

/// The edition a package gets when it declares none: the latest supported.
pub fn latest() -> Option<&'static str> {
    SUPPORTED.last().copied()
}

/// Warn for packages that declare no edition while the toolchain supports at
/// least one. `packages` holds the names of packages that have a manifest but
/// no `edition`; an explicit file outside a project cannot declare one, so
/// callers leave it out. Writes to `out` and does nothing before the first
/// edition exists.
pub fn warn_missing(
    packages: &[&str],
    supported: &[&str],
    out: &mut dyn Write,
) -> std::io::Result<()> {
    let Some(latest) = supported.last() else {
        return Ok(());
    };
    match packages {
        [] => Ok(()),
        [_] => writeln!(
            out,
            "warning: `xupm.toml` does not declare `edition`\n  = note: \
             assuming edition {latest} (the latest supported edition)\n  = help: \
             add `edition = \"{latest}\"` under `[package]`"
        ),
        packages => writeln!(
            out,
            "warning: {} packages do not declare `edition`\n  = note: assuming \
             edition {latest} (the latest supported edition)\n  = help: add \
             `edition = \"{latest}\"` to: {}",
            packages.len(),
            packages.join(", ")
        ),
    }
}
