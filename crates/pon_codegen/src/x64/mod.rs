//! x86-64 debug backend (shared encoder, atomics, runtime, release heap, and one-pass code generator).
pub mod atomic;
pub mod enc;
pub(crate) mod r#gen;
pub(crate) mod heap;
pub(crate) mod runtime;
pub(crate) mod win;
