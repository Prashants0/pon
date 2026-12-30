#[derive(Debug, Clone, Copy, PartialEq)] struct P { x: u32, b: bool }
#[derive(Debug, Clone, Copy, PartialEq)] enum E { A(P), B(f32), C }
#[inline(never)] fn see(o: &Option<E>) -> i32 { match o { None => 0, Some(E::A(p)) => 1 + p.b as i32, Some(E::B(_)) => 3, Some(E::C) => 4 } }
#[inline(never)] fn make(n: i32) -> Option<E> { match n { 0 => None, 1 => Some(E::A(P { x: 5, b: true })), 2 => Some(E::B(1.5)), 3 => Some(E::C), _ => Some(E::A(P { x: 7, b: false })) } }
fn main() {
    let mut v: Vec<Option<E>> = Vec::new();
    for i in 0..5 { let m = make(i); v.push(m); println!("{} {:?} {:?}", see(&m), m, v[i as usize]); }
    let mut arr = [None; 3]; arr[1] = make(1); arr[2] = make(0);
    println!("{arr:?} {}", see(&arr[2]));
    let w: [Option<Option<E>>; 3] = [None, Some(None), Some(make(3))]; println!("{w:?}");
}
