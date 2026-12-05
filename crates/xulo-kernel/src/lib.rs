//! The kernel facade: the single surface the compiler and tools consume for
//! the runtime ABI and compile-time macro expansion (ADR §4.3, §10 Phase 1).
//!
//! `xulo-compiler` must not name `xulo_runtime` directly; it goes through this
//! crate. The `std` ABI stays an aggregation the compiler owns
//! (`backend.rs`'s `xulo_std::ffi::` segment), because the kernel interface
//! declares primitives, not the complete std API (ADR §4.3 rule 2).

/// The `extern "C"` kernel ABI: value/string/heap/print/panic/task entry
/// points compiled code calls.
pub mod abi {
    pub use xulo_runtime::runtime::*;
}

/// The compile-time macro machinery (expansion, collection, cache).
pub mod macro_system {
    pub use xulo_runtime::macro_system::*;
}

/// The macro cache's key material and per-compilation store.
pub mod macro_cache {
    pub use xulo_runtime::macro_cache::*;
}

/// The value model shared by the interpreter and the ABI.
pub mod value {
    pub use xulo_runtime::value::*;
}
