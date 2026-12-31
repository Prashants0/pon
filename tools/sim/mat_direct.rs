// The part of matrices.rs with 3 x 3 numbers
#[derive(Clone, Copy)]
struct Mat3 { a: [f64; 9] }
impl Mat3 {
    fn mul(&self, o: &Mat3) -> Mat3 {
        Mat3 { a: [
            self.a[0] * o.a[0] + self.a[1] * o.a[3] + self.a[2] * o.a[6], self.a[0] * o.a[1] + self.a[1] * o.a[4] + self.a[2] * o.a[7], self.a[0] * o.a[2] + self.a[1] * o.a[5] + self.a[2] * o.a[8],
            self.a[3] * o.a[0] + self.a[4] * o.a[3] + self.a[5] * o.a[6], self.a[3] * o.a[1] + self.a[4] * o.a[4] + self.a[5] * o.a[7], self.a[3] * o.a[2] + self.a[4] * o.a[5] + self.a[5] * o.a[8],
            self.a[6] * o.a[0] + self.a[7] * o.a[3] + self.a[8] * o.a[6], self.a[6] * o.a[1] + self.a[7] * o.a[4] + self.a[8] * o.a[7], self.a[6] * o.a[2] + self.a[7] * o.a[5] + self.a[8] * o.a[8],
        ] }
    }
}

fn main() {
    let (s, c) = (0.002f64.sin(), 0.002f64.cos());
    let a = Mat3 { a: [c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0] };
    let b = Mat3 { a: [1.0, 0.0, 0.0, 0.0, c, -s, 0.0, s, c] };
    let mut r = a;
    for _ in 0..2000000 { r = r.mul(&b); r = a.mul(&r); }
    println!("{:?}", r.a);
}
