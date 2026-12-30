// The same for a box that is gone: a drop must not find it again.
struct V {
    a: Option<Box<i32>>,
    n: i32,
}
impl Drop for V {
    fn drop(&mut self) {
        println!("{:?} {}", self.a, self.n);
    }
}
impl V {
    fn go(&mut self, k: i32) {
        while self.n < 100 {
            if self.n == 1 {
                self.a = None;
            }
            self.n += 1;
            if self.n == k {
                panic!("p")
            }
        }
    }
}
fn main() {
    let mut h = V { a: Some(Box::new(1)), n: 0 };
    h.go(std::env::args().count() as i32 + 3);
}
