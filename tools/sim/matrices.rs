// Matrices of 4 x 4 (f32) and 3 x 3 (f64): products, and points that are turned by them.
#[derive(Clone, Copy)]
struct Mat4 { m: [[f32; 4]; 4] }
impl Mat4 {
    fn mul(&self, o: &Mat4) -> Mat4 {
        let mut r = Mat4 { m: [[0.0; 4]; 4] };
        for i in 0..4 {
            for j in 0..4 {
                r.m[i][j] = self.m[i][0] * o.m[0][j] + self.m[i][1] * o.m[1][j] + self.m[i][2] * o.m[2][j] + self.m[i][3] * o.m[3][j];
            }
        }
        r
    }
    fn point(&self, p: [f32; 4]) -> [f32; 4] {
        let mut r = [0.0; 4];
        for i in 0..4 { r[i] = self.m[i][0] * p[0] + self.m[i][1] * p[1] + self.m[i][2] * p[2] + self.m[i][3] * p[3]; }
        r
    }
}
#[derive(Clone, Copy)]
struct Mat3 { a: [f64; 9] }
impl Mat3 {
    fn mul(&self, o: &Mat3) -> Mat3 {
        let (a, b) = (&self.a, &o.a);
        Mat3 { a: [
            a[0] * b[0] + a[1] * b[3] + a[2] * b[6], a[0] * b[1] + a[1] * b[4] + a[2] * b[7], a[0] * b[2] + a[1] * b[5] + a[2] * b[8],
            a[3] * b[0] + a[4] * b[3] + a[5] * b[6], a[3] * b[1] + a[4] * b[4] + a[5] * b[7], a[3] * b[2] + a[4] * b[5] + a[5] * b[8],
            a[6] * b[0] + a[7] * b[3] + a[8] * b[6], a[6] * b[1] + a[7] * b[4] + a[8] * b[7], a[6] * b[2] + a[7] * b[5] + a[8] * b[8],
        ] }
    }
}

fn main() {
    let (s, c) = (0.01f32.sin(), 0.01f32.cos());
    let turn = Mat4 { m: [[c, -s, 0.0, 0.001], [s, c, 0.0, -0.002], [0.0, 0.0, 1.0, 0.0005], [0.0, 0.0, 0.0, 1.0]] };
    let mut all = turn;
    let mut points = vec![[1.0f32, 2.0, 3.0, 1.0]; 64];
    for i in 0..64 { points[i][0] = i as f32 * 0.1; points[i][2] = 5.0 - i as f32 * 0.05; }
    for k in 0..20000 {
        all = all.mul(&turn);
        if k % 64 == 0 { all = turn; }
        for p in points.iter_mut() { *p = turn.point(*p); }
    }
    println!("{:?} {:?}", all.m[0], points[7]);
    let (s, c) = (0.002f64.sin(), 0.002f64.cos());
    let a = Mat3 { a: [c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0] };
    let b = Mat3 { a: [1.0, 0.0, 0.0, 0.0, c, -s, 0.0, s, c] };
    let mut r = a;
    for _ in 0..2000000 { r = r.mul(&b); r = a.mul(&r); }
    println!("{:?}", r.a);
}
