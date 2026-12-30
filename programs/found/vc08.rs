// What a method has written in a loop is there when the loop panics.
struct H {
    n: i32,
    m: i32,
}
impl Drop for H {
    fn drop(&mut self) {
        println!("H {} {}", self.n, self.m);
    }
}
impl H {
    fn go(&mut self, k: i32) {
        while self.n < 100 {
            self.n += 1;
            if self.n == k {
                panic!("p")
            }
            self.m += 2;
        }
    }
}
fn main() {
    let mut h = H { n: 0, m: 0 };
    h.go(std::env::args().count() as i32 + 3);
}
