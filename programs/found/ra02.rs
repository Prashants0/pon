// CRITICAL (two &mut to one place / aliasing UB): Flow::meet does not expand Type::Of aliases in impl headers,
// matching lifetimes positionally instead of through the alias (also breaks `type StaticWrap<T> = Wrap<'static, T>` and `type Swap<X, Y> = Pair<Y, X>`).
// rustc --edition 2024 refuses (lifetime may not live long enough). tovi36 accepts (debug and --release) and prints "20 20" via two simultaneous &mut i32 to y.
type Flip<'a, 'b> = (&'b mut i32, &'a mut i32);
trait TakeFirst<'a> { fn take_first(self) -> &'a mut i32; }
impl<'a, 'b> TakeFirst<'a> for Flip<'a, 'b> { fn take_first(self) -> &'a mut i32 { self.1 } }
fn bad<'a, 'b>(a: &'a mut i32, b: &'b mut i32) -> &'a mut i32 {
    (a, b).take_first()
}
fn main() {
    let mut x = 1;
    let mut y = 2;
    let r = bad(&mut x, &mut y);
    let r2 = &mut y;
    *r = 10;
    *r2 = 20;
    println!("{} {}", *r, *r2);
}
