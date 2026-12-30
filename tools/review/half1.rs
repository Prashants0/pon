// d is only moved or negated in o[1] and o[2]: its bits have to stay.
#[inline(never)]
fn f(a: &[[f32; 4]], s: f32, n: usize, o: &mut [[[f32; 4]; 5]; 3]) {
    for i in 0..n {
        let [x, y, z, d] = a[i];
        let zs = z * s;
        let g = [x * s, y * s, zs, d];
        o[0][i][0] = g[0] * 1.5; o[0][i][1] = g[1] * 2.5; o[0][i][2] = g[2] * 3.5; o[0][i][3] = g[3] * 4.5;
        let l = [x + s, y + s, zs, d];
        o[1][i][0] = l[0] * 2.5; o[1][i][1] = l[1] * 1.5; o[1][i][2] = l[2] * 0.5; o[1][i][3] = l[3] * 3.5;
        o[2][i][0] = -l[0]; o[2][i][1] = -l[1]; o[2][i][2] = -l[2]; o[2][i][3] = -l[3];
    }
}
fn main() {
    let a = std::hint::black_box([[1.0, 2.0, 3.0, f32::from_bits(0x7f80_0001)]; 5]);
    let mut o = std::hint::black_box([[[0.0; 4]; 5]; 3]);
    for n in 0..5 { f(&a, std::hint::black_box(7.0), n, &mut o); }
    for n in 0..4 { f(&a, std::hint::black_box(7.0), n, &mut o); }
    for x in &o[2] { print!("{:x} ", x[3].to_bits()); }
    println!("{:?}", &o[1][0][..3]);
}
