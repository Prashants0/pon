// MEDIUM valid tt-muncher refused. rustc 2024 debug and -O print 119. Tovi debug
// and --release return too-deep. 120 expansions including the base fit in 128.
// Flat forwarding succeeds through 127 tokens. Nested addition and block output
// hit parse.rs MAX_NEST (341, 506, 869) before the macro limit in macros.rs.
// Use iterative group/expression parsing or a stack-tested budget that can
// accommodate 128 ordinary expansions plus their surrounding function.
macro_rules! m { () => {0}; ($x:tt $($r:tt)*) => {1 + m!($($r)*)} }
fn main(){let n=m!(x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x x );println!("{}",n);}
