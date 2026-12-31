// Tovi ends with "stack overflow, aborting" (exit 134). Not of the commit about Send and Sync: tovi40 does the same.
// Right (rustc 2024): E0275, overflow evaluating the requirement `<u8 as H>::O == _`.
// Related, also older: `type X = Vec<X>; fn f(x: X) {}` gives error[internal-error] "`X` failed without an error"
// (rustc: E0391).
trait H { type O; }
impl H for u8 { type O = Vec<<u8 as H>::O>; }
fn f(x: <u8 as H>::O) {}
fn main() {}
