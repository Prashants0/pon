// rustc (debug & -O): compile error (attempt to divide by zero in unused trait default const); Tovi (debug & --release): accepts.
trait Tr {
    const BAD: i32 = 1 / 0;
}
fn main() {}
