// The same with variants of different sizes.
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
enum M {
    A(D, u64),
    B(E),
    C(E),
}
#[derive(Debug)]
struct E(Box<i32>);
impl Drop for E {
    fn drop(&mut self) {
        println!("e{}", self.0)
    }
}
fn mk(i: i32) -> M {
    match i {
        0 => M::A(d("a"), 7),
        1 => M::B(E(Box::new(3))),
        _ => M::C(E(Box::new(4))),
    }
}
fn main() {
    for i in 0..3 {
        let n = mk(i);
        if i < 2 {
            let m = n;
            println!("{m:?}");
        }
        println!("next")
    }
    let v: Vec<M> = (0..3).map(mk).collect();
    for x in v {
        println!("{x:?}")
    }
    let mut o = Some(mk(0));
    let t = o.take();
    println!("{o:?} {t:?}");
}
