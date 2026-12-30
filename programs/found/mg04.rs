// A long array of such an enum is moved away: every element went away twice.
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
#[derive(Debug)]
enum W {
    A(D),
    B(D),
}
fn main() {
    let a: [W; 40] = std::array::from_fn(|i| {
        if i % 2 == 0 {
            W::A(d("x"))
        } else {
            W::B(d("y"))
        }
    });
    let b = a;
    println!("moved");
    drop(b);
    println!("end");
}
