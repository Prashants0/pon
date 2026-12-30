use std::{process::exit, thread::spawn};
struct D(i32);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0);
        match self.0 {
            1 => exit(7),
            3 => spawn(|| exit(33)).join().unwrap(),
            4 => spawn(|| { A.with(|_| {}); println!("inner"); exit(5) }).join().unwrap(),
            _ => {}
        }
    }
}
thread_local! {
    static A: D = D(0);
    static B: D = D(1);
    static C: D = D(2);
    static E: D = D(3);
    static F: D = D(4);
}
fn main() {
    A.with(|_| {});
    match std::env::args().nth(1).unwrap().as_str() {
        "0" => E.with(|_| {}),
        "1" => { B.with(|_| {}); C.with(|_| {}); }
        "2" => spawn(|| { A.with(|_| {}); B.with(|_| {}); C.with(|_| {}); println!("worker"); }).join().unwrap(),
        "3" => spawn(|| { A.with(|_| {}); B.with(|_| {}); println!("worker"); exit(3) }).join().unwrap(),
        _ => { F.with(|_| {}); C.with(|_| {}); }
    }
    println!("main");
}
