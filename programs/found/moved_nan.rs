// A float that is only moved keeps its bits, also those of a signalling NaN, while its neighbours are multiplied.
use std::hint::black_box;
fn scaled(a: &[[f32; 4]], t: f32, n: usize, o: &mut [[f32; 4]]) {
    for i in 0..n {
        let r = [a[i][0], a[i][1], a[i][2], a[i][3]];
        let v = [r[0] * t, r[1] * t, r[2], r[3] * t];
        let w = [r[0] + t, r[1] + t, r[2], r[3] + t];
        o[0][1] = w[1];
        o[0][2] = w[2];
        o[i][0] = v[0];
        o[i][1] = v[1];
        o[i][2] = v[2];
        o[i][3] = v[3];
    }
}
fn pairs(a: &[[f64; 2]], t: f64, o: &mut [[f64; 2]]) {
    for (p, q) in a.iter().zip(o.iter_mut()) { q[0] = p[0] * t; q[1] = p[1]; }
}
fn main() {
    let odd = f32::from_bits(0x7f80_0001);
    let a = black_box([[2.5, 2.5, odd, 2.5], [2.5, 7.0, odd, 0.3], [1.0, 1.0, odd, 0.3], [1.0, 1.0, odd, 1.0], [7.0, 7.0, odd, 0.3]]);
    let mut o = black_box([[0.3; 4]; 5]);
    for n in 0..5 {
        scaled(&a, black_box(7.0), n, &mut o);
        for x in &o { for y in x { print!(" {:x}", y.to_bits()) } }
        println!();
    }
    let odd = f64::from_bits(0x7ff0_0000_0000_0001);
    let mut o = [[0.0; 2]; 3];
    pairs(&black_box([[1.5, odd], [2.5, -odd], [odd.abs(), 3.0]])[..2], black_box(2.0), &mut o);
    for x in &o { for y in x { print!(" {:x}", y.to_bits()) } }
    println!();
}
