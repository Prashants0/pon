// The same with `{:#?}`, where the text goes through one that indents it.
use std::fmt; #[derive(Debug)] struct S { a: N, b: Vec<(i32, N)> } struct N; #[derive(Debug)] struct U(N);
impl fmt::Debug for N { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("d"); f.write_str("D\n1") } }
struct M; impl fmt::Debug for M { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { print!("!"); f.debug_struct("M").field("n", &N).field("u", &U(N)).finish()?; print!("!"); f.debug_map().entry(&1, &N).finish()?; print!("!"); f.debug_set().entries([N]).finish() } }
fn main() { println!("a{:#?}b", S { a: N, b: vec![(1, N)] }); println!("a{:#?}b", M); println!("{:#?}", U(N)); println!("{:#?}", Some(N)); }
