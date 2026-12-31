// Fault (Low): accepts invalid Rust: an own `Deref` for a `&` of an own type, which every `&T` has already (E0119).
// Older than the review (8c621ecf too). `Clone`, `Copy`, `Hash`, `Display` for `&S` are refused rightly.
// Place: the check for conflicts in crates/tovi_front knows the built-in implementations of `&T` for other traits, not `Deref`.
// How to see it: tovi check yg05.rs
// expected (rustc): error[E0119]: conflicting implementations of trait `Deref` for type `&S`      got: accepted
struct S;
impl std::ops::Deref for &S {
    type Target = i32;
    fn deref(&self) -> &i32 { &1 }
}
fn main() { println!("ok"); }
