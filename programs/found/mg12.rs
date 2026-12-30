// An enum that contains itself.
#[derive(Debug)]
struct D(String);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0)
    }
}
fn d(s: &str) -> D {
    D(s.into())
}
#[derive(Debug)]
enum P {
    A(D, bool),
    B(Box<P>),
    C(D),
}
fn main() {
    let mut p = P::A(d("1"), true);
    for i in 0..3 {
        p = if i == 1 {
            P::C(d("c"))
        } else {
            P::B(Box::new(p))
        };
        println!("{p:?}")
    }
    let q = std::mem::replace(&mut p, P::A(d("9"), false));
    println!("{q:?} {p:?}");
    let o = Some(q);
    if let Some(P::B(b)) = o {
        println!("{b:?}")
    }
}
