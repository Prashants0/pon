//! x86-64 debug backend (shared encoder, atomics, runtime, and one-pass code generator).
pub mod atomic;
pub mod enc;
pub(crate) mod r#gen;
pub(crate) mod runtime;
