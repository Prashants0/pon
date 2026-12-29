// VALID PROGRAM REFUSED, very common. After `impl Default for P` (any trait), a macro that names P is refused:
// "`P` could capture a caller local". Without the impl, or with it below the call, the same call works. rustc prints "0 1".
// Place: macros.rs:726, the `for` of an impl header is read as a loop, up to the next `=`, `in`, `:` or `;`.
macro_rules! new { ($e:expr) => { P($e) } }
struct P(i32);
impl Default for P { fn default() -> P { P(0) } }
fn main() { let a = P::default(); let b = new!(1); println!("{} {}", a.0, b.0); }
