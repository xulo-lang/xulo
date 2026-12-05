//! The compile-time macro sandbox (spec `builtins/sandbox.md`).
//!
//! Two layers enforce the same contract:
//!
//! - **call-site rejection**: [`resource_for_callee`] names the resource a
//!   syntactic call reaches, so a direct call fails early with a good span;
//! - **callee-side guard**: [`guard_namespace`] wraps the host natives when
//!   the built-in tree is built. The wrapper checks `Interpreter::in_sandbox`
//!   at execution time, which also covers indirect calls — a function value
//!   (`let f = std::fs::read; f(...)`) and a callback (`map(std::fs::read)`)
//!   never present their real target to the call-site check.
//!
//! `spawn`/`lock` are guarded at the operation (`interpreter/expr.rs`).

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use xulo_core::error::{ErrorKind, XuloError};

use super::{Interpreter, NativeFn};
use crate::value::Value;

/// The resource a callee name reaches, if any.
///
/// This is the early-rejection layer; the callee-side guard is authoritative.
pub(crate) fn resource_for_callee(callee: &str) -> Option<&'static str> {
    match callee {
        "print" | "println" => return Some("output"),
        _ => {}
    }
    // The prelude namespaces are not `std` modules; `Task` and the legacy
    // `Time::`/`Math::` spellings stay here until the language spec drops
    // them (ADR §4.3).
    if callee.starts_with("Task::") {
        return Some("concurrency");
    }
    if callee.starts_with("Time::") {
        return Some("wall-clock time");
    }
    if let Some(member) = callee.strip_prefix("Math::") {
        return matches!(member, "random" | "random_int").then_some("randomness");
    }
    let rest = callee.strip_prefix("std::")?;
    let mut parts = rest.split("::");
    let module = parts.next()?;
    let member = parts.next().unwrap_or("");
    if member.is_empty() {
        return xulo_std_face::resource_for_module(module);
    }
    xulo_std_face::resource_for_member(module, member)
}

/// A sandbox violation during compile-time execution.
pub(crate) fn sandbox_error(resource: &str, span: Range<usize>) -> super::RunError {
    super::RunError::Err(
        XuloError::new(
            ErrorKind::Semantic,
            format!("macro cannot access {resource}"),
        )
        .with_code("E1007")
        .with_note(
            "compile-time macros may not access output, the filesystem, network, environment, processes, concurrency, wall-clock time, or randomness",
        )
        .at(span),
    )
}

/// Wrap one native so it refuses to run during macro expansion.
pub(crate) fn guard_native(resource: &'static str, native: NativeFn) -> NativeFn {
    Rc::new(move |interp: &Interpreter, args: &[Value]| {
        if interp.in_sandbox() {
            // The native call carries no source span; the call-site check
            // supplies one for syntactically visible calls.
            return Err(sandbox_error(resource, 0..0));
        }
        native(interp, args)
    })
}

/// Wrap every native reachable through `value` (objects are rebuilt, so a
/// nested type object such as `std::process::Command` is covered too).
pub(crate) fn guard_all(resource: &'static str, value: Value) -> Value {
    match value {
        Value::Native(native) => Value::Native(guard_native(resource, native)),
        Value::Object(fields) => {
            let entries: Vec<(String, Value)> = fields
                .borrow()
                .iter()
                .map(|(name, value)| (name.clone(), guard_all(resource, value.clone())))
                .collect();
            Value::Object(Rc::new(RefCell::new(entries)))
        }
        other => other,
    }
}

/// Apply the manifest's profile/capability facts to one `std` module object.
///
/// A host module is gated as a whole; a pure module is gated member by member,
/// which is how `std::math::random` stays unavailable while `abs` remains.
pub(crate) fn guard_namespace(module: &str, value: Value) -> Value {
    let Value::Object(fields) = value else {
        return value;
    };
    let host = xulo_std_face::module_info(module)
        .is_some_and(|info| info.profile == xulo_std_face::Profile::Host);
    let entries: Vec<(String, Value)> = fields
        .borrow()
        .iter()
        .map(|(name, value)| {
            let resource = if host {
                xulo_std_face::resource_for_module(module)
            } else {
                xulo_std_face::member_capability(module, name)
                    .and_then(xulo_std_face::resource_for_capability)
            };
            match resource {
                Some(resource) => (name.clone(), guard_all(resource, value.clone())),
                None => (name.clone(), value.clone()),
            }
        })
        .collect();
    Value::Object(Rc::new(RefCell::new(entries)))
}
