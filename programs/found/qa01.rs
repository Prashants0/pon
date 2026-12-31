// WRONG RESULT (silent). A macro defined inside another macro loses where its names came from. rustc prints "1 2", Tovi "5 50".
// inner!: x is the x of outer!'s body, Tovi takes main's. g!: $v is b!'s y, Tovi takes main's.
// Place: macros.rs Emit::emit gives every token of the inner definition the new context, also those that came in through $v
// or from the outer body; hygiene.rs visible() then falls back to the caller's names that stand before the definition.
macro_rules! a { ($v:expr) => {{ macro_rules! g { () => { $v } } g!() }} }
macro_rules! b { () => { match 2 { y => a!(y) } } }
fn main() {
    let x = 5; let y = 50; let _ = (x, y);
    macro_rules! outer { () => {{ let x = 1; macro_rules! inner { () => { x } } inner!() }} }
    println!("{} {}", outer!(), b!());
}
