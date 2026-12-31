// High. An unreachable arm changes drop order even when the match never executes.
// rustc 2024 and tovi71/74 print 1 2. tovi-boxes3 b80fb4228 prints 2 1 in both modes.
// lower/choose.rs scan_cuts records unreachable patterns. Filter using reachable
// decision rows before computing function-wide cuts and simulating loops.
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn f(v: Option<[D; 2]>, b: bool) {
    if b {
        match v {
            Some(_) => (),
            Some([x, y]) => drop(y),
            _ => (),
        }
    }
}
fn main() { f(Some([D(1), D(2)]), false); }
