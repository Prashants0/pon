struct U {}
impl U {
fn set(m: &mut [Vec<f64>]) -> &[f64] {
    let mut k = 2;
    while k > 0 {
        k -= 1;
        m[k].insert(k % m.len(), 1.0f64);
    }
    return &m[0usize];
}
}
fn main() {
    let mut n: [Vec<f64>; 2] = [Vec::new(), vec![1.0f64]];
    let y = U::set(&mut n);
    println!("{:?}", y);
}
