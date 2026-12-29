trait A {
    fn v(&self) -> i32;
    fn n(&self) -> i32 {
        self.v() + 1
    }
}
struct P;
impl A for P {
    fn v(&self) {}
}
fn main() {
    P.n();
}
