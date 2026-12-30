// Values without bytes, but with a `drop`.
#[derive(Debug)]
struct Z;
impl Drop for Z {
    fn drop(&mut self) {
        println!("z")
    }
}
fn main() {
    let a = [Z, Z, Z];
    let [x, ..] = &a;
    println!("{x:?}");
    let o = Some(Z);
    let t = (Z, 1, Z);
    let (q, _, _) = t;
    println!("{q:?} {o:?}");
}
