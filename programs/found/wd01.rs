// WRONG ACCEPT (high, older than 814f72ff; the missing neighbour of wb03).
// rustc: E0726, implicit elided lifetime not allowed here. Tovi: accepted, prints 3.
// `impl Q for O<W>` (trait) and `impl W` are refused rightly, but the header of an `impl` WITHOUT a trait is not looked at
// when the type with the lifetime stands inside another: O<W>, O<&W>, O<(T, W)>, O<Vec<W>>, O<[W; 1]>, O<Box<dyn G<W>>>,
// O<<S as Tr>::A>, O<Ref<u8>>.
// Place: block.rs asks `self.tt.leaves(&s.around.this, true)` only for `impl Trait for ..`.
// Repair: ask the same for the `impl` without a trait.
struct W<'a>(&'a u8);
struct O<T>(T);
impl O<W> { fn a(&self) -> u8 { *self.0.0 } }
fn main() { println!("{}", O(W(&3)).a()); }
