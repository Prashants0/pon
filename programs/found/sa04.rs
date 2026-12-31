// WRONG ACCEPT. rustc rejects each expression under arithmetic_overflow. Tovi builds all four.
// Place: 128-bit constant operands in function bodies bypass the overflow diagnostic.
fn main() {
    println!("{:?}", i128::MAX + 1);
    println!("{:?}", i128::MIN - 1);
    println!("{:?}", u128::MAX * 2);
    println!("{:?}", -i128::MIN);
}
