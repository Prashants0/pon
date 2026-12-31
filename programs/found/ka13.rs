// Both debug and release: rustc prints 18446744073709551615, Tovi reports internal-error in main.
struct S<const N: usize>;
impl<const N: usize> S<N> { const A: usize = [(); N].len(); }
fn main() { println!("{}", S::<{usize::MAX}>::A); }
