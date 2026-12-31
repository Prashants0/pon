// THE TEXT OF AN ERROR DEPENDS ON HISTORY (weight: low). Commit f06cc44c6. rustc refuses this too (E0405).
// In a fresh process: error[unknown-trait]: there is no trait `ToSocketAddrs`
// After any program with `std::net` in the same background process:
//   .. there is no trait `ToSocketAddrs` in this file; for that of the library write `std::net::ToSocketAddrs`
// PLACE: crates/tovi_front/src/instance.rs, `std_item` looks into NET_STD only if something has loaded it.
// REPAIR: load it when the flat name that is asked for is in the row "std::net" of names.rs MODULES.
fn f<T: ToSocketAddrs>(t: T) {}
fn main() { f(1); }
