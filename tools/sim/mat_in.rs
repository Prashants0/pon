// The part of matrices.rs with 3 x 3 numbers, with both products in the loop itself
#[derive(Clone, Copy)]
struct Mat3 { a: [f64; 9] }
fn main() {
    let (s, c) = (0.002f64.sin(), 0.002f64.cos());
    let a = Mat3 { a: [c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0] };
    let b = Mat3 { a: [1.0, 0.0, 0.0, 0.0, c, -s, 0.0, s, c] };
    let mut r = a;
    for _ in 0..2000000 { r = { let (a, b) = (r.a, b.a);
        Mat3 { a: [
            a[0] * b[0] + a[1] * b[3] + a[2] * b[6], a[0] * b[1] + a[1] * b[4] + a[2] * b[7], a[0] * b[2] + a[1] * b[5] + a[2] * b[8],
            a[3] * b[0] + a[4] * b[3] + a[5] * b[6], a[3] * b[1] + a[4] * b[4] + a[5] * b[7], a[3] * b[2] + a[4] * b[5] + a[5] * b[8],
            a[6] * b[0] + a[7] * b[3] + a[8] * b[6], a[6] * b[1] + a[7] * b[4] + a[8] * b[7], a[6] * b[2] + a[7] * b[5] + a[8] * b[8],
        ] } }; r = { let (a, b) = (a.a, r.a);
        Mat3 { a: [
            a[0] * b[0] + a[1] * b[3] + a[2] * b[6], a[0] * b[1] + a[1] * b[4] + a[2] * b[7], a[0] * b[2] + a[1] * b[5] + a[2] * b[8],
            a[3] * b[0] + a[4] * b[3] + a[5] * b[6], a[3] * b[1] + a[4] * b[4] + a[5] * b[7], a[3] * b[2] + a[4] * b[5] + a[5] * b[8],
            a[6] * b[0] + a[7] * b[3] + a[8] * b[6], a[6] * b[1] + a[7] * b[4] + a[8] * b[7], a[6] * b[2] + a[7] * b[5] + a[8] * b[8],
        ] } }; }
    println!("{:?}", r.a);
}
