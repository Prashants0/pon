// rustc (debug & -O): error[E0310] parameter type `T` may not live long enough; Tovi (debug & --release): accepts.
type StaticRef<T> = &'static T;
struct S<T>(T);
impl<T> S<T> {
    const X: Option<StaticRef<T>> = None;
}
fn main() {}
