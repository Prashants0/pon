// A long array of values with a `drop`.
#[derive(Debug)]
struct D(String);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0)
    }
}
fn d(s: &str) -> D {
    D(s.into())
}
fn main() {
    let a: [D; 40] = std::array::from_fn(|i| d(&i.to_string()));
    let b = a;
    println!("moved");
    drop(b);
    println!("end");
}
