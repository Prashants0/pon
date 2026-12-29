struct E(i32);
impl PartialEq<&i32> for E { fn eq(&self, o: &&i32) -> bool { self.0 == **o } }
fn main() {
    let x = 7;
    println!("{}", E(7) == &x);
}
