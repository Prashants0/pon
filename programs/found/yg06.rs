// Fault (Low): a derived `==` calls the `eq` of the fields in another order than Rust. rustc 1.100.1 first compares the fields whose
// written type is a plain number, `bool`, `char` or a `&` of one, then the others in order. So an own `eq` that counts, prints or
// panics is called in Tovi where Rust does not call it. Structs and enum variants; debug and release. Older than the review
// (8c621ecf too). Not affected: `<` and `partial_cmp` (in order), an alias (`type I = i32`), `&str`, `T`, tuples, arrays, Option.
// Place: where `derive(PartialEq)` is compared field by field (crates/tovi_front/src/lower, `==` of a struct or enum).
// How to see it: tovi run --no-daemon yg06.rs
// expected (rustc): false 0 / false 0 / true 1         got: false 1 / false 1 / true 1
use std::cell::Cell;
struct L(Cell<u32>);
impl PartialEq for L { fn eq(&self, _: &L) -> bool { self.0.set(self.0.get() + 1); true } }
#[derive(PartialEq)]
struct A { a: L, b: i32 }
#[derive(PartialEq)]
enum E { B(L, bool) }
fn l() -> L { L(Cell::new(0)) }
fn main() {
    let x = A { a: l(), b: 1 };
    println!("{} {}", x == A { a: l(), b: 2 }, x.a.0.get());
    let y = E::B(l(), true);
    let r = y == E::B(l(), false);
    let E::B(n, _) = &y;
    println!("{r} {}", n.0.get());
    let x = A { a: l(), b: 1 };
    println!("{} {}", x == A { a: l(), b: 1 }, x.a.0.get());
}
