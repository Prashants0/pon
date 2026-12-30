// An enum whose numbers are all taken cannot say itself that it is gone.
#[derive(Debug)]
struct D(u8);
impl Drop for D {
    fn drop(&mut self) { println!("d{}", self.0) }
}
enum F {
    A(D, bool),
    B(D),
    C(D),
}
enum G {
    A(D, char),
    B(D),
}
enum H<'a> {
    A(D, &'a u8),
    B(D),
}
enum I {
    A(D, std::num::NonZeroU8),
    B(D),
}
enum J {
    A(D, std::num::NonZeroU64),
    B,
}
fn main() {
    let f = F::A(D(1), true);
    let f2 = f;
    let g = G::A(D(2), 'x');
    let g2 = g;
    let k = 5;
    let h = H::A(D(3), &k);
    let h2 = h;
    let i = I::A(D(4), std::num::NonZeroU8::new(3).unwrap());
    let i2 = i;
    let j = J::A(D(5), std::num::NonZeroU64::new(3).unwrap());
    let j2 = j;
    println!("end");
    let z = [F::B(D(6)), F::C(D(7))];
    let y = z;
    println!("y");
    let w = [I::B(D(8)), I::B(D(9))];
    let u = w;
    println!("u");
}
