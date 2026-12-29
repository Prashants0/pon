// Both debug and release: rustc succeeds, Pon reports internal-error evaluating A.
const fn len<const N: usize>() -> usize { [(); N].len() }
const A: usize = len::<{usize::MAX}>();
fn main() {}
