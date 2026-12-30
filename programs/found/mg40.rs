// High, 2c4271c41 and older ponq. rustc prints 2 1, Pon 1 2, both modes ARM64 and Rosetta.
// lower/holder.rs disappoint panics with the Err still in the parameter, so locals are freed first.
// Move it to an owned temporary for the failed unwrap before panic, so unwind drops it first. Also expect and unwrap_err.
#[derive(Debug)]
struct D(u8);
impl Drop for D { fn drop(&mut self) { println!("{}", self.0); } }
fn f(r: Result<(),D>) {
    let _a = D(1);
    r.unwrap();
}
fn main() {
    let _ = std::panic::catch_unwind(|| f(Err(D(2))));
}
