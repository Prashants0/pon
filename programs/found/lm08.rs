// Both debug and release: rustc rejects (E0308 or E0283): `As<'a>` is not given by `T: As<'static>`, Tovi took both lifetimes for the same.
trait As<'a> { type O; }
fn f<'a, T: As<'static, O = String>>(x: <T as As<'a>>::O) -> usize { x.len() }
struct S;
impl<'a> As<'a> for S { type O = String; }
fn main() { println!("{}", f::<S>(String::from("a"))); }
