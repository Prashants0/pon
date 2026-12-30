// A `static` or constant whose closure calls it again is refused with
// `recursive-constant`: its value is written where it is used.
static FACTORIAL: fn(usize) -> usize = |n| if n == 0 { 1 } else { n * FACTORIAL(n - 1) };

fn main() {
    println!("{}", FACTORIAL(6));
}
