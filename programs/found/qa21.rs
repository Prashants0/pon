// WRONG RESULT (silent), in tovi36, which allows $e in an inner definition (tovi33 refuses this file). What the outer macro was given is
// captured by a `let` of the inner one. rustc prints "112 60", Tovi "1102 17".
// $k is main's `x * 10` = 10, so add!(x) is 2 + 10 + 100; Tovi reads the x in $k as the inner macro's x = 100.
// Same place as qa01: tokens that come through $k into the inner definition must keep their origin when that one expands.
macro_rules! mk { ($n:ident, $k:expr) => { macro_rules! $n { ($e:expr) => {{ let x = 100; $e + $k + x }} } } }
macro_rules! two { ($a:expr) => {{ let x = 3; macro_rules! g { ($b:expr) => {{ let x = 7; $a + $b + x }} } g!(x) }} }
fn main() {
    let x = 1; mk!(add, x * 10);
    let x = 2; print!("{} ", add!(x));
    let x = 50; println!("{}", two!(x));
}
