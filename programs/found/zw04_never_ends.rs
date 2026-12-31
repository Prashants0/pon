// zw04: sums e83dbf403, `tovi build --release --target x86_64-apple-darwin` (and any x86-64) never ends. a7f6cbb81 needs less than 0.1 s.
// It stays in `Writer::entries` in sums.rs. From reading: `split` sets `dom.idom[to] = new` for the head of the outer loop although `new` lies on a way back to it.
struct P { x: f32, y: f32, z: f32, w: f32 }
fn sums(b: &[f32], c: &[f32], p: &[P], n: usize, t: f32) -> [f32; 5] {
    let mut s1 = 0.0; let mut s3 = 0.0; let mut r1 = 0.0; let mut r2 = 0.0; let mut r3 = 0.0;
    let mut i = 0;
    'all: loop {
        s1 += b[i + 1];
        r2 = (r2 + b[n + 3]) * t;
        for j in (0..5).rev() {
            s3 += (b[n + 4] + b[j]);
            r2 += p[i % 8].z;
            r3 += p[i % 8].w;
            if n == 0 { break 'all; }
        }
        i += 1;
    }
    for k in 0..24 { r1 += c[k + 1]; r2 += c[k + 2]; }
    [s1, s3, r1, r2, r3]
}
fn main() {
    let b: Vec<f32> = (0..40).map(|i| i as f32 * 0.5).collect();
    let p: Vec<P> = b.iter().map(|&x| P { x, y: x, z: x, w: x }).collect();
    println!("{:?}", sums(&b, &b, &p, 0, 0.5));
}
