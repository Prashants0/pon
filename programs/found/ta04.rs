// WRONG ACCEPT: `#[cfg(test)] #[macro_use] mod t { macro_rules! m { .. } }` exports `m!` into non-test `main()`.
// rustc --edition 2024 refuses: error: cannot find macro `m` in this scope.
// tovi36 check & build accept and print `42` (debug and --release).
// See: tovi check ta04.rs   vs   rustc --edition 2024 ta04.rs
#[cfg(test)]
#[macro_use]
mod t {
    macro_rules! m {
        () => { 42 };
    }
}

fn main() {
    println!("{}", m!());
}
