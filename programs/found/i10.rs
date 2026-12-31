// rustc --edition=2024 (debug and -O): exits 0, prints `safe safe`.
// Tovi (debug and --release): exit 1, `error[missing-trait]: \`T\` does not implement \`Give<X>\`, which \`Sub\` asks for where it is declared`
// and `error[type-mismatch]: expected \`X\`, found \`<T as Assoc>::Out\``.
// Place: crates/tovi_front/src/traits.rs (supertrait `where Self: ...` bounds and supertrait associated-type equalities like `Assoc<Out = X>` are not propagated into generic `givens`/`equal`).
trait Give<X> { fn get(&self) -> X; }
trait SubWhere<X> where Self: Give<X> {}
trait Assoc { type Out; fn out(&self) -> Self::Out; }
trait SubAssoc<X>: Assoc<Out = X> {}
struct Hold<'a>(&'a str);
impl<'a> Give<&'a str> for Hold<'a> { fn get(&self) -> &'a str { self.0 } }
impl<'a> SubWhere<&'a str> for Hold<'a> {}
impl<'a> Assoc for Hold<'a> { type Out = &'a str; fn out(&self) -> &'a str { self.0 } }
impl<'a> SubAssoc<&'a str> for Hold<'a> {}
fn read1<X, T: SubWhere<X>>(t: &T) -> X { t.get() }
fn read2<X, T: SubAssoc<X>>(t: &T) -> X { t.out() }
fn main() {
    let s = String::from("safe");
    let h = Hold(&s);
    println!("{} {}", read1(&h), read2(&h));
}
