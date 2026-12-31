// rustc (edition 2024, debug & -O): prints 12
// tovi65 (debug & --release): error[type-mismatch]: every closure has a type of its own... (does not coerce fn items or non-capturing closures to fn ptr across match arms without annotation; mislabels fn items as closures)
fn a(x: i32) -> i32 {
    x + 1
}

fn b(x: i32) -> i32 {
    x + 2
}

fn main() {
    let f = match 1 {
        0 => a,
        _ => b,
    };
    println!("{}", f(10));
}
