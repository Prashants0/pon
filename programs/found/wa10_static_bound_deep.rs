// Fault (High, in every version until 797984ca): a dangling reference is accepted. The lifetimes that bounds ask for were
// followed only through 12 other implementations, and what came after that counted as right.
// expected (rustc): E0597, `x` does not live long enough     got: accepted, and prints what the memory holds then
trait P { fn p(&self) -> &'static u8; }
impl P for &'static u8 { fn p(&self) -> &'static u8 { self } }
struct W<T>(T);
impl<T: P> P for W<T> { fn p(&self) -> &'static u8 { self.0.p() } }
fn main() {
    let r;
    { let x = 5u8; r = W(W(W(W(W(W(W(W(W(W(W(W(W(&x))))))))))))).p(); }
    println!("{}", r);
}
