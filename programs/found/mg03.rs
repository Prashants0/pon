// The same in a function that may leave early.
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
fn go(c: bool, i: i32) {
    let n = mk(i);
    if c {
        drop(n);
        println!("dropped")
    }
    println!("after")
}
fn main() {
    for i in 0..3 {
        go(true, i);
        go(false, i)
    }
}
