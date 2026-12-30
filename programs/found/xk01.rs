// A loan of a sibling field survives a guarded binding through a mutable reference.
struct T { c: Option<u8>, w: i64 }
fn push(t: &mut T) -> i64 {
    let r = &mut t.w;
    match t.c {
        ref mut a if true => { let _ = a; }
        _ => {}
    }
    *r
}
fn main() { println!("{}", push(&mut T { c: None, w: 3 })); }
