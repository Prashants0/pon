// rustc: error[E0391], a loop: the length of an array in `D` needs `J`, and that needs the type of `K`, which is `D`. Tovi accepts it: no value depends on itself, since `K.len()` asks for no field of `D`.
struct D { a: [i32; J] }
impl D { const fn len(&self) -> usize { 3 } }
const K: D = D { a: [0; 3] };
const J: usize = K.len();
fn main() { println!("{}", K.a.len()); }
