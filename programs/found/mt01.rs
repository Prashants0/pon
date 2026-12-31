// Low: rustc accepts this and prints 3 times `any`; Tovi refuses it with `borrow-conflict`: the binding of an arm that is
// never reached behind `ref mut m` counts as a borrow of the same value. Found by random programs (seed 246589, --release).
enum State { Add(Vec<i32>), B { b: Vec<i32> } }
fn f(s: &mut State) {
    let mut n = 0;
    while n < 3 {
        match *s {
            ref mut m => { println!("any"); if let State::Add(v) = m { v.push(1) } }
            State::Add(ref l) | State::B { b: ref l } if l.len() > 9 => {}
        }
        n += 1;
    }
}
fn main() { f(&mut State::Add(vec![])); f(&mut State::B { b: vec![] }); }
