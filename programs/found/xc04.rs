// Fault (Medium, older: also in tovi44 and tovi48): valid Rust refused. From<io::Error> and From<fmt::Error> for one
// type are taken for the same implementation, because both types are called `Error`.
// Place: the name of an implementation, `<E as From<Error>>::from` (names of functions of impls in tovi_front)
// How to see it: tovi check xc04.rs
// expected (rustc): accepted, prints B(Error)      got: error[conflicting-impls], error[duplicate-name]
#[derive(Debug)]
enum E { A(std::io::Error), B(std::fmt::Error) }
impl From<std::io::Error> for E { fn from(e: std::io::Error) -> E { E::A(e) } }
impl From<std::fmt::Error> for E { fn from(e: std::fmt::Error) -> E { E::B(e) } }
fn main() { println!("{:?}", E::from(std::fmt::Error)); }
