//! The stable inputs and the in-process store of the macro expansion cache
//! (`spec/builtins/cache.md`, `docs/macro-cache-proposal.md`).
//!
//! This module owns the parts that must be deterministic across runs: the
//! 128-bit hasher, the canonical value encoding, the pre-expansion
//! `ExpansionWorld` fingerprint, and the per-compilation `MacroCache`.
//!
//! Phase A keeps the cache in memory for one package-tree compilation. It
//! stores the expanded [`Value`] directly (the same process produced it), so a
//! hit is byte-identical to the miss it replaces. Entries are only created for
//! successful expansions that neither observed the module context nor called
//! another macro; those two cases would require replaying observations, which
//! is deferred until the next phase.

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use xulo_core::ast::Program;

use crate::value::{AstNodeRepr, Value};

/// The compiler release that produced the cached expansion. `std` is a Rust
/// crate rather than a parsed module, so its implementation is covered by this
/// version component (`docs/macro-cache-proposal.md` §4.1).
pub const COMPILER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// One parsed module in the package tree, as it was before any expansion.
pub struct ModuleProgram {
    pub path: String,
    pub program: Rc<Program>,
}

/// The pre-expansion program snapshot handed to the expander.
///
/// One instance per package-tree compilation; it contains every loaded module
/// (dependencies first, no `std`). Per-module fingerprints are computed once;
/// a cacheable expansion keys on its defining module plus the module it is
/// expanded in, which is the exact code its implementation can reach.
pub struct ExpansionWorld {
    pub modules: Vec<ModuleProgram>,
    fingerprint: u128,
    module_hashes: HashMap<String, u128>,
}

impl ExpansionWorld {
    pub fn new(modules: Vec<ModuleProgram>) -> Self {
        let mut world = MacroHasher::new();
        let mut module_hashes = HashMap::new();
        for module in &modules {
            let mut hasher = MacroHasher::new();
            // The parsed AST's debug form is stable within one compilation.
            // A later phase can replace it with a structural encoder shared
            // with the input encoding.
            hasher.write(format!("{:?}", module.program).as_bytes());
            let hash = hasher.finish();
            module_hashes.insert(module.path.clone(), hash);
            world.write(module.path.as_bytes());
            world.write(b"\0");
            world.write(&hash.to_le_bytes());
        }
        Self {
            modules,
            fingerprint: world.finish(),
            module_hashes,
        }
    }

    /// A 128-bit fingerprint of every module's parsed program (diagnostics and
    /// the conservative fallback when a defining module is unknown).
    pub fn fingerprint(&self) -> u128 {
        self.fingerprint
    }

    /// The parsed-program fingerprint of one module.
    pub fn module_hash(&self, path: &str) -> Option<u128> {
        self.module_hashes.get(path).copied()
    }

    /// A shared copy of the per-module fingerprints, threaded into the
    /// expander so `invoke_macro` does not rebuild it per module.
    pub fn module_hashes(&self) -> Rc<HashMap<String, u128>> {
        Rc::new(self.module_hashes.clone())
    }
}

/// Combine the fingerprints of the defining module and the module being
/// expanded into the implementation component of a cache key.
///
/// A macro body executes against its defining module's snapshot
/// (`exec_base`), while `ast::lookup_*` queries the importing module's
/// snapshot (`ctx.base`); those two programs are the complete code its
/// expansion can reach. Other modules are deliberately excluded, so editing an
/// unrelated module does not invalidate the entry.
pub fn combine_impl_hash(defining: u128, importing: u128) -> u128 {
    let mut hasher = MacroHasher::new();
    hasher.write(&defining.to_le_bytes());
    hasher.write(&importing.to_le_bytes());
    hasher.finish()
}

/// The cache's public counters.
#[derive(Clone, Copy, Debug, Default)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub uncacheable: u64,
    pub evictions: u64,
}

/// One compilation's macro-cache metrics. The compiler exposes this on the
/// loaded package so callers can log hit rates and expansion time without the
/// cache affecting language output.
#[derive(Clone, Copy, Debug, Default)]
pub struct MacroCacheReport {
    pub enabled: bool,
    pub stats: CacheStats,
    /// Wall time spent in the macro-expansion pass.
    pub elapsed: Duration,
}

/// The kinds of module-context query a macro can make (`ast::lookup_*` and
/// `ast::fields_of`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryKind {
    Type,
    Function,
    Variable,
    Fields,
}

/// One context answer observed during an expansion, in execution order. A
/// candidate cache entry is only reused when every recorded answer matches the
/// current context (`spec/builtins/cache.md`, "Context observations").
#[derive(Clone)]
pub struct Observation {
    pub kind: QueryKind,
    pub arg: String,
    pub result: Value,
}

impl Observation {
    /// Whether two observations ask the same question and got structurally
    /// equal answers (not `Rc::ptr_eq`).
    pub fn same_as(&self, other: &Observation) -> bool {
        self.kind == other.kind
            && self.arg == other.arg
            && structurally_equal(&self.result, &other.result)
    }

    pub fn result_bytes(&self) -> usize {
        encode_value(&self.result).map_or(0, |bytes| bytes.len())
    }
}

/// Structural equality for cache inputs, outputs, and observations.
///
/// Values that cannot be compared structurally (functions, native closures,
/// promises, FFI handles) are never equal; a macro producing one is not
/// cacheable.
pub fn structurally_equal(a: &Value, b: &Value) -> bool {
    match (encode_value(a), encode_value(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The quota counters at a lookup/store site.
#[derive(Clone, Copy, Debug)]
pub struct QuotaBudget {
    pub step_limit: Option<u64>,
    pub step_used: u64,
    pub mem_limit: Option<u64>,
    pub mem_used: u64,
    pub depth_limit: Option<usize>,
}

/// What a successful expansion consumed. A hit is only valid when the current
/// budget still covers every dimension (`spec/builtins/cache.md`, "Quota").
#[derive(Clone, Copy, Debug)]
pub struct CacheUsage {
    pub steps: u64,
    pub memory: u64,
    pub depth: usize,
}

/// A cache hit: the stored output plus the usage to charge for it.
pub struct CacheHit {
    pub output: Value,
    pub steps: u64,
    pub memory: u64,
}

struct CacheEntry {
    /// The complete key material, kept to disambiguate a 128-bit digest
    /// collision.
    key: Vec<u8>,
    /// The canonical input, compared byte for byte before a hit.
    input: Vec<u8>,
    output: Value,
    /// The context answers this expansion depended on, replayed before a hit.
    observations: Vec<Observation>,
    steps: u64,
    memory: u64,
    depth: usize,
    /// Approximate retained size, for the eviction cap.
    bytes: usize,
}

impl CacheEntry {
    fn fits(&self, budget: QuotaBudget) -> bool {
        let steps_left = budget
            .step_limit
            .map(|limit| limit.saturating_sub(budget.step_used))
            .unwrap_or(u64::MAX);
        let memory_left = budget
            .mem_limit
            .map(|limit| limit.saturating_sub(budget.mem_used))
            .unwrap_or(u64::MAX);
        let depth_left = budget.depth_limit.unwrap_or(usize::MAX);
        self.steps <= steps_left && self.memory <= memory_left && self.depth <= depth_left
    }
}

/// The per-compilation cache.
#[derive(Default)]
pub struct MacroCache {
    entries: HashMap<u128, Vec<CacheEntry>>,
    /// Insertion order of digests, for FIFO eviction.
    order: VecDeque<u128>,
    entry_count: usize,
    bytes: usize,
    max_entries: usize,
    max_bytes: usize,
    stats: CacheStats,
    enabled: bool,
    compile_date: String,
}

/// The default cap: enough for a large package tree without unbounded growth.
const DEFAULT_MAX_ENTRIES: usize = 4096;
const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

impl MacroCache {
    /// The default: enabled unless `XULO_MACRO_CACHE=0`.
    pub fn from_env() -> Self {
        match std::env::var("XULO_MACRO_CACHE") {
            Ok(value) if value == "0" || value.eq_ignore_ascii_case("false") => Self::disabled(),
            _ => Self::enabled(),
        }
    }

    pub fn enabled() -> Self {
        Self {
            enabled: true,
            compile_date: compile_date(),
            ..Self::empty()
        }
    }

    pub fn disabled() -> Self {
        Self {
            enabled: false,
            compile_date: compile_date(),
            ..Self::empty()
        }
    }

    fn empty() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            entry_count: 0,
            bytes: 0,
            max_entries: DEFAULT_MAX_ENTRIES,
            max_bytes: DEFAULT_MAX_BYTES,
            stats: CacheStats::default(),
            enabled: false,
            compile_date: String::new(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn stats(&self) -> CacheStats {
        self.stats
    }

    /// The compile date recorded in every key. A hit is only valid for the
    /// same date (`spec/builtins/cache.md`, key component 6).
    pub fn compile_date(&self) -> &str {
        &self.compile_date
    }

    /// Replace the compile date. Tests use this to exercise date invalidation
    /// without waiting for midnight.
    pub fn set_compile_date(&mut self, date: impl Into<String>) {
        self.compile_date = date.into();
    }

    /// Build the complete key material for one invocation. The compiler
    /// version and compile date cover `std`; `quota` covers the definition's
    /// `#[macro(...)]` overrides, which are not part of the parsed AST.
    pub fn key(
        &self,
        qualified: &str,
        input: &[u8],
        impl_hash: u128,
        quota: [Option<u64>; 3],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        write_bytes(&mut out, qualified.as_bytes());
        write_bytes(&mut out, input);
        out.extend_from_slice(&impl_hash.to_le_bytes());
        write_bytes(&mut out, COMPILER_VERSION.as_bytes());
        write_bytes(&mut out, self.compile_date.as_bytes());
        for value in quota {
            match value {
                Some(n) => {
                    out.push(1);
                    out.extend_from_slice(&n.to_le_bytes());
                }
                None => out.push(0),
            }
        }
        out
    }

    /// Look up an entry. Only entries whose recorded observations still match
    /// the current context are eligible; `replay` re-runs each observation and
    /// compares structurally. The canonical input is compared again here.
    pub fn lookup(
        &mut self,
        key: &[u8],
        input: &[u8],
        budget: QuotaBudget,
        mut replay: impl FnMut(&[Observation]) -> bool,
    ) -> Option<CacheHit> {
        if !self.enabled {
            return None;
        }
        let digest = hash_bytes(key);
        let mut found = None;
        if let Some(bucket) = self.entries.get(&digest) {
            for entry in bucket {
                if entry.key == key
                    && entry.input == input
                    && entry.fits(budget)
                    && replay(&entry.observations)
                {
                    found = Some(CacheHit {
                        output: entry.output.clone(),
                        steps: entry.steps,
                        memory: entry.memory,
                    });
                    break;
                }
            }
        }
        if found.is_some() {
            self.stats.hits += 1;
        } else {
            self.stats.misses += 1;
        }
        found
    }

    /// Store a successful expansion. Entries with the same key and the same
    /// observation answers collapse; a different answer sequence under the
    /// same key keeps both variants (replay picks the right one).
    pub fn store(
        &mut self,
        key: Vec<u8>,
        input: Vec<u8>,
        output: Value,
        usage: CacheUsage,
        observations: Vec<Observation>,
    ) {
        if !self.enabled {
            return;
        }
        let digest = hash_bytes(&key);
        let output_bytes = encode_value(&output).map_or(0, |bytes| bytes.len());
        let observation_bytes: usize = observations
            .iter()
            .map(|observation| observation.arg.len() + observation.result_bytes())
            .sum();
        let bytes = key.len() + input.len() + output_bytes + observation_bytes + 64;
        {
            let bucket = self.entries.entry(digest).or_default();
            if bucket.iter().any(|entry| {
                entry.key == key && observations_match(&entry.observations, &observations)
            }) {
                return;
            }
            bucket.push(CacheEntry {
                key,
                input,
                output,
                observations,
                steps: usage.steps,
                memory: usage.memory,
                depth: usage.depth,
                bytes,
            });
        }
        self.entry_count += 1;
        self.bytes += bytes;
        self.order.push_back(digest);
        self.evict();
    }

    /// Bound the cache by entry count and approximate bytes (FIFO eviction).
    pub fn set_limits(&mut self, max_entries: usize, max_bytes: usize) {
        self.max_entries = max_entries;
        self.max_bytes = max_bytes;
        self.evict();
    }

    fn evict(&mut self) {
        while self.entry_count > self.max_entries || self.bytes > self.max_bytes {
            let Some(digest) = self.order.pop_front() else {
                break;
            };
            let Some(bucket) = self.entries.remove(&digest) else {
                continue;
            };
            for entry in &bucket {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
            }
            self.entry_count = self.entry_count.saturating_sub(bucket.len());
            self.stats.evictions += 1;
        }
    }

    /// Record a successful expansion that could not be reused (it called
    /// another macro, or produced an identity value).
    pub fn note_uncacheable(&mut self) {
        self.stats.uncacheable += 1;
    }
}

fn observations_match(a: &[Observation], b: &[Observation]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same_as(b))
}

/// Today's date as `YYYY-MM-DD`, using only the standard library.
pub fn compile_date() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// A dependency-free 128-bit FNV-1a hasher.
///
/// The output is stable across compiler builds and platforms, unlike
/// `std::collections::hash_map::DefaultHasher`, so a later on-disk cache can
/// reuse it.
pub struct MacroHasher {
    state: u128,
}

const FNV_OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const FNV_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

impl MacroHasher {
    pub fn new() -> Self {
        Self { state: FNV_OFFSET }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.state ^= u128::from(byte);
            self.state = self.state.wrapping_mul(FNV_PRIME);
        }
    }

    /// The 128-bit digest, also used as a map key (`[u8; 16]`).
    pub fn finish128(&self) -> [u8; 16] {
        self.state.to_le_bytes()
    }

    /// The digest as a `u128` (tests and fingerprints).
    pub fn finish(&self) -> u128 {
        self.state
    }
}

impl Default for MacroHasher {
    fn default() -> Self {
        Self::new()
    }
}

/// Hash a byte string.
pub fn hash_bytes(bytes: &[u8]) -> u128 {
    let mut hasher = MacroHasher::new();
    hasher.write(bytes);
    hasher.finish()
}

fn write_bytes(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u64).to_le_bytes());
    out.extend_from_slice(value);
}

/// Canonical encoding of a macro input or context answer.
///
/// Returns `None` for values that cannot be compared structurally
/// (functions, native closures, promises, FFI handles, string builders),
/// values that contain a reference cycle, or values that exceed the encoding
/// budget. Such a macro is not cacheable. Shared (acyclic) sub-values are
/// allowed: the detector tracks the current encoding path, not every visited
/// allocation, so a DAG still encodes.
///
/// The node/byte budget is what keeps a shared DAG from expanding
/// exponentially: `[x, x]` nested 60 deep has 2^60 paths but is rejected after
/// `MAX_CANONICAL_NODES` visits. Exceeding the budget only forfeits caching;
/// the expansion itself still runs.
pub fn encode_value(value: &Value) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut path = Vec::new();
    let mut nodes = 0usize;
    encode_into(value, &mut out, &mut path, &mut nodes)?;
    Some(out)
}

/// The maximum number of values visited while encoding one input/output.
const MAX_CANONICAL_NODES: usize = 200_000;
/// The maximum canonical size for one value; larger values are not cached.
/// The disk layer's whole-entry cap (8 MiB) is larger than this, so a value
/// accepted here always fits an empty entry; the entry preflight is still
/// authoritative.
const MAX_CANONICAL_BYTES: usize = 4 * 1024 * 1024;

fn tag(out: &mut Vec<u8>, tag: u8) {
    out.push(tag);
}

fn bytes(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u64).to_le_bytes());
    out.extend_from_slice(value);
}

/// Reject a single field/string that is already larger than the whole budget
/// before copying it into the output buffer.
fn check_len(len: usize) -> Option<()> {
    if len > MAX_CANONICAL_BYTES {
        None
    } else {
        Some(())
    }
}

fn encode_into(
    value: &Value,
    out: &mut Vec<u8>,
    path: &mut Vec<*const ()>,
    nodes: &mut usize,
) -> Option<()> {
    *nodes += 1;
    if *nodes > MAX_CANONICAL_NODES {
        return None;
    }
    encode_body(value, out, path, nodes)?;
    if out.len() > MAX_CANONICAL_BYTES {
        return None;
    }
    Some(())
}

fn encode_body(
    value: &Value,
    out: &mut Vec<u8>,
    path: &mut Vec<*const ()>,
    nodes: &mut usize,
) -> Option<()> {
    match value {
        Value::Int(n) => {
            tag(out, 0);
            out.extend_from_slice(&n.to_le_bytes());
        }
        Value::UInt(n) => {
            tag(out, 1);
            out.extend_from_slice(&n.to_le_bytes());
        }
        Value::Float(n) => {
            tag(out, 2);
            out.extend_from_slice(&n.to_bits().to_le_bytes());
        }
        Value::Float32(n) => {
            tag(out, 3);
            out.extend_from_slice(&n.to_bits().to_le_bytes());
        }
        Value::String(s) => {
            check_len(s.len())?;
            tag(out, 4);
            bytes(out, s.as_bytes());
        }
        Value::Boolean(b) => {
            tag(out, 5);
            out.push(u8::from(*b));
        }
        Value::Null => tag(out, 6),
        Value::List(items) | Value::Set(items) => {
            let ptr = Rc::as_ptr(items) as *const ();
            if path.contains(&ptr) {
                return None;
            }
            tag(
                out,
                if matches!(value, Value::List(_)) {
                    7
                } else {
                    8
                },
            );
            path.push(ptr);
            let items = items.borrow();
            out.extend_from_slice(&(items.len() as u64).to_le_bytes());
            for item in items.iter() {
                encode_into(item, out, path, nodes)?;
            }
            path.pop();
        }
        Value::Object(fields) => {
            let ptr = Rc::as_ptr(fields) as *const ();
            if path.contains(&ptr) {
                return None;
            }
            tag(out, 9);
            path.push(ptr);
            let fields = fields.borrow();
            out.extend_from_slice(&(fields.len() as u64).to_le_bytes());
            for (name, item) in fields.iter() {
                check_len(name.len())?;
                bytes(out, name.as_bytes());
                encode_into(item, out, path, nodes)?;
            }
            path.pop();
        }
        Value::Enum {
            enum_name,
            tag: variant,
            payload,
        } => {
            check_len(enum_name.len())?;
            check_len(variant.len())?;
            tag(out, 10);
            bytes(out, enum_name.as_bytes());
            bytes(out, variant.as_bytes());
            match payload {
                Some(item) => {
                    tag(out, 1);
                    encode_into(item, out, path, nodes)?;
                }
                None => tag(out, 0),
            }
        }
        Value::AstNode(node) => {
            check_len(node.kind.len())?;
            check_len(node.span.file.len())?;
            tag(out, 11);
            bytes(out, node.kind.as_bytes());
            bytes(out, node.span.file.as_bytes());
            out.extend_from_slice(&(node.span.start as u64).to_le_bytes());
            out.extend_from_slice(&(node.span.end as u64).to_le_bytes());
            out.extend_from_slice(&node.span.line.to_le_bytes());
            out.extend_from_slice(&node.span.column.to_le_bytes());
            match &node.text {
                Some(text) => {
                    check_len(text.len())?;
                    tag(out, 1);
                    bytes(out, text.as_bytes());
                }
                None => tag(out, 0),
            }
            out.extend_from_slice(&(node.fields.len() as u64).to_le_bytes());
            for (name, item) in &node.fields {
                check_len(name.len())?;
                bytes(out, name.as_bytes());
                encode_into(item, out, path, nodes)?;
            }
            match &node.repr {
                AstNodeRepr::Statement(statement) => {
                    let debug = format!("{statement:?}");
                    check_len(debug.len())?;
                    tag(out, 0);
                    bytes(out, debug.as_bytes());
                }
                AstNodeRepr::Expression(expression) => {
                    let debug = format!("{expression:?}");
                    check_len(debug.len())?;
                    tag(out, 1);
                    bytes(out, debug.as_bytes());
                }
                AstNodeRepr::Constructed => tag(out, 2),
            }
        }
        Value::Ptr(_)
        | Value::StringBuilder(_)
        | Value::Function(_)
        | Value::Native(_)
        | Value::Promise(_) => return None,
    }
    Some(())
}
