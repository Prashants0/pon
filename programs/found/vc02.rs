// A drop on the way of a panic, a return or a break looks at what it has (rustc refuses all but vc02).
struct G<'a>(&'a mut i32);
impl Drop for G<'_> {
    fn drop(&mut self) {
        *self.0 += 1;
        println!("d{}", self.0);
    }
}
struct W<'a, 'b> {
    a: G<'a>,
    b: &'b mut i32,
}
fn main() {
    let (mut x, mut y) = (1, 2);
    let _w = W { a: G(&mut x), b: &mut y };
    y += 1;
    println!("{y}");
}
