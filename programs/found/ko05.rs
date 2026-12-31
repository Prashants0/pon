// Valid ordinary Rust refused (debug & --release): rustc accepts and prints `a`, tovi2d refuses with `error[wrong-signature]: the lifetimes of f are not those that it has in the trait`.
// Cause: block.rs:408 (`lives_agree` checks `known.contains(&(a, b))` without transitive closure, so `'a: 'b, 'b: 'c` does not imply `'a: 'c`).
trait Tr {
    fn f<'a, 'b, 'c>(&self, x: &'a str, y: &'b str, z: &'c str) -> &'c str
    where
        'a: 'b,
        'b: 'c;
}
struct S;
impl Tr for S {
    fn f<'a, 'b, 'c>(&self, x: &'a str, _y: &'b str, _z: &'c str) -> &'a str
    where
        'a: 'b,
        'b: 'c,
    {
        x
    }
}
fn main() {
    println!("{}", S.f("a", "b", "c"));
}
