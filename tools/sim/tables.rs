const A: [f64; 6] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
const B: [f64; 6] = [10.0, 20.0, 30.0, 40.0, 50.0, 60.0];
#[derive(Clone, Debug)]
struct P { x: f64, y: f64, z: f64, w: f64 }
fn fill(ps: &mut Vec<P>, k: f64, m: f64) {
    for (j, o) in ps.iter_mut().enumerate() {
        let i = j % 3;
        o.x = (A[i] * k + m) * k - m;
        o.y = (B[i + 1] * k + m) * k - m;
        o.z = (A[i + 2] * k + m) * k - m;
        o.w = (B[i + 3] * k + m) * k - m;
    }
}
fn main() {
    let n = std::env::args().count() + 3;
    let mut ps = vec![P { x: 0.0, y: 0.0, z: 0.0, w: 0.0 }; n];
    fill(&mut ps, n as f64, 0.5);
    for o in &ps { println!("{} {} {} {}", o.x, o.y, o.z, o.w); }
}
