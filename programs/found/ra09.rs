// MEDIUM (valid Rust refused): Supertrait lifetime bounds (`trait S: 'static`, `trait S<'a>: 'a`) and
// struct/associated-type `'static` bounds are not implied in generic functions.
// rustc --edition 2024 accepts and prints "42". tovi36 refuses with error[wrong-lifetime].
use std::fmt::Debug;
trait StaticDebug: 'static + Debug {}
impl StaticDebug for i32 {}
fn box_it<T: StaticDebug>(t: T) -> Box<dyn Debug + 'static> { Box::new(t) }
fn main() { println!("{:?}", box_it(42)); }
