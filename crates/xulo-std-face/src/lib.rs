//! The machine-readable face of `std`, read from
//! `std-spec/signature-manifest.toml`.
//!
//! Two consumers share one parse so their facts cannot drift:
//!
//! - `xulo-semantic`'s `--profile` capability gate (F8);
//! - `xulo-runtime`'s compile-time macro sandbox (`E1007`).
//!
//! The crate is a leaf (no dependencies), like `xulo-core`.

use std::sync::OnceLock;

/// The std compatibility line this compiler release fixes (ADR §5.5).
/// A patch release inside the line is resolved by the toolchain, not
/// negotiated per program.
pub const STD_LINE: &str = "0.1";

/// The default std version shipped with this compiler release.
pub const STD_VERSION: &str = "0.1.0";

/// The kernel compatibility range the manifest declares (`kernel = "..."`),
/// if the field has landed (manifest format 2).
pub fn kernel_range() -> Option<&'static str> {
    static RANGE: OnceLock<Option<String>> = OnceLock::new();
    RANGE
        .get_or_init(|| {
            MANIFEST.lines().find_map(|raw| {
                let line = raw.trim();
                let rest = line.strip_prefix("kernel")?.trim_start();
                let value = rest.strip_prefix('=')?.trim();
                Some(unquote(value))
            })
        })
        .as_deref()
}

/// The std manifest, compiled into the binary. Builds already require the
/// `std-spec` submodule (`xulo-semantic` includes the same file).
const MANIFEST: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../std-spec/signature-manifest.toml"
));

/// A module's platform profile (`std-spec/modules/README.md` §1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Reaches no host capability (`std::math`'s deterministic members and
    /// the other pure modules).
    Pure,
    /// Reaches one or more host capabilities; unavailable when they are.
    Host,
}

/// One `[[module.member]]` entry: only the facts this crate exposes.
#[derive(Clone, Debug)]
pub struct Member {
    pub name: String,
    /// The member-level capability gate (`std::math::random`'s `entropy`).
    pub capability: Option<String>,
}

/// One `[[module]]` entry.
#[derive(Clone, Debug)]
pub struct Module {
    pub name: String,
    pub profile: Profile,
    /// Capabilities the module requires (`capabilities = [...]`).
    pub required: Vec<String>,
    /// Capabilities the module may use but does not require
    /// (`std::http`'s `clock`).
    pub optional: Vec<String>,
    pub members: Vec<Member>,
}

/// Every module in manifest order.
pub fn modules() -> &'static [Module] {
    static MODULES: OnceLock<Vec<Module>> = OnceLock::new();
    MODULES.get_or_init(parse)
}

/// One module by name (`fs`, `math`, … — no `std::` prefix).
pub fn module_info(name: &str) -> Option<&'static Module> {
    modules().iter().find(|module| module.name == name)
}

/// One member of one module.
pub fn member_info(module: &str, member: &str) -> Option<&'static Member> {
    module_info(module)?
        .members
        .iter()
        .find(|entry| entry.name == member)
}

/// A member's capability gate (`std::math::random` → `entropy`).
pub fn member_capability(module: &str, member: &str) -> Option<&'static str> {
    member_info(module, member).and_then(|entry| entry.capability.as_deref())
}

/// The resource a capability names, in the wording the `E1007` diagnostic
/// uses (`spec/builtins/sandbox.md`).
pub fn resource_for_capability(capability: &str) -> Option<&'static str> {
    Some(match capability {
        "fs" => "the filesystem",
        "net" => "the network",
        "os" => "the environment",
        "process" => "processes",
        "clock" => "wall-clock time",
        "io" => "output and the process streams",
        "entropy" => "randomness",
        _ => return None,
    })
}

/// The resource a whole module reaches, or `None` for a pure module.
///
/// A host module is gated as a whole (`std-spec/modules/README.md` §1.1), so
/// the label is the module's dominant capability. `std::os` requires
/// `{os, fs}` and reads as "the environment".
pub fn resource_for_module(module: &str) -> Option<&'static str> {
    let info = module_info(module)?;
    if info.profile != Profile::Host {
        return None;
    }
    for capability in ["os", "fs", "net", "process", "clock", "io"] {
        if info.required.iter().any(|required| required == capability) {
            return resource_for_capability(capability);
        }
    }
    info.required
        .iter()
        .find_map(|capability| resource_for_capability(capability))
}

/// The resource one module member reaches: the whole module for a host
/// module, or the member's own capability (a pure module's `random`).
pub fn resource_for_member(module: &str, member: &str) -> Option<&'static str> {
    if let Some(info) = module_info(module)
        && info.profile == Profile::Host
    {
        return resource_for_module(module);
    }
    member_capability(module, member).and_then(resource_for_capability)
}

fn parse() -> Vec<Module> {
    let mut modules: Vec<Module> = Vec::new();
    let mut current: Option<Module> = None;
    let mut member: Option<Member> = None;
    let mut in_type = false;

    for raw in MANIFEST.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[module]]" {
            finish_member(&mut current, &mut member);
            finish_module(&mut modules, &mut current);
            in_type = false;
            current = Some(Module {
                name: String::new(),
                profile: Profile::Pure,
                required: Vec::new(),
                optional: Vec::new(),
                members: Vec::new(),
            });
            continue;
        }
        if line == "[[module.member]]" {
            finish_member(&mut current, &mut member);
            in_type = false;
            member = Some(Member {
                name: String::new(),
                capability: None,
            });
            continue;
        }
        if line.starts_with("[[module.type") {
            finish_member(&mut current, &mut member);
            in_type = true;
            continue;
        }
        if in_type {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if let Some(entry) = member.as_mut() {
            match key {
                "name" => entry.name = unquote(value),
                "capability" => entry.capability = Some(unquote(value)),
                _ => {}
            }
            continue;
        }
        let Some(module) = current.as_mut() else {
            continue;
        };
        match key {
            "name" => module.name = unquote(value),
            "profile" => {
                module.profile = if unquote(value) == "host" {
                    Profile::Host
                } else {
                    Profile::Pure
                };
            }
            "capabilities" => {
                module.required = unquote_array(value);
            }
            "optional_capabilities" => {
                module.optional = unquote_array(value);
            }
            _ => {}
        }
    }
    finish_member(&mut current, &mut member);
    finish_module(&mut modules, &mut current);
    modules
}

fn finish_member(current: &mut Option<Module>, member: &mut Option<Member>) {
    if let Some(member) = member.take()
        && let Some(module) = current.as_mut()
    {
        module.members.push(member);
    }
}

fn finish_module(modules: &mut Vec<Module>, current: &mut Option<Module>) {
    if let Some(module) = current.take()
        && !module.name.is_empty()
    {
        modules.push(module);
    }
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches('"').to_string()
}

fn unquote_array(value: &str) -> Vec<String> {
    let inner = value
        .strip_prefix('[')
        .unwrap_or(value)
        .strip_suffix(']')
        .unwrap_or(value);
    if inner.trim().is_empty() {
        return Vec::new();
    }
    inner.split(',').map(unquote).collect()
}
