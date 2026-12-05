//! The compiler ↔ std compatibility gate (ADR §5.2–§5.5, batch 6b).
//!
//! A std version declares the kernel range it accepts in the manifest; this
//! crate release fixes the kernel version. A mismatch is a toolchain error
//! reported by `xupm`, never a language diagnostic.

/// The kernel version: this compiler release.
pub const KERNEL_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Check the pinned std manifest’s kernel range against this kernel.
///
/// A pre-format-2 manifest has no range yet; it is accepted (the format bump
/// and this check land together in the std-spec change). A malformed range or
/// a kernel outside it is an error.
pub fn check() -> Result<(), String> {
    let Some(range) = xulo_std_face::kernel_range() else {
        return Ok(());
    };
    if accepts(range, KERNEL_VERSION) {
        Ok(())
    } else {
        Err(format!(
            "std-incompatible: std {} accepts kernel {range}; this kernel is {KERNEL_VERSION} \
             (update xupm or use a std version compatible with this kernel)",
            xulo_std_face::STD_VERSION
        ))
    }
}

/// Whether `kernel` (a `MAJOR.MINOR.PATCH` version) lies in `range`
/// (`>=MAJOR.MINOR.PATCH, <MAJOR.MINOR.PATCH`, inclusive lower, exclusive
/// upper). Versions compare as tuples, so `0.10.0 > 0.9.0`.
pub fn accepts(range: &str, kernel: &str) -> bool {
    let Some((lower, upper)) = parse_range(range) else {
        return false;
    };
    let Some(version) = parse_version(kernel) else {
        return false;
    };
    lower <= version && version < upper
}

type Version = (u64, u64, u64);

fn parse_range(text: &str) -> Option<(Version, Version)> {
    let (lower, upper) = text.split_once(", ")?;
    let lower = lower.strip_prefix(">=")?;
    let upper = upper.strip_prefix('<')?;
    Some((parse_version(lower)?, parse_version(upper)?))
}

fn parse_version(text: &str) -> Option<Version> {
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}
