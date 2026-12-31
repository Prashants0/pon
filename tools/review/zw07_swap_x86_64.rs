// Wrong with --release on x86-64: a vector on the stack and one in a register change places, and the helper is a general register
fn f(a: &[f64], b: &[f64], n: usize, t: f64) {
    let (mut s0, mut u0, mut l0, mut m0) = (t, a[0], 1.0, 2.0); let (mut s1, mut u1, mut l1, mut m1) = (t, a[1], 1.0, 2.0); let (mut s2, mut u2, mut l2, mut m2) = (t, a[2], 1.0, 2.0); let (mut s3, mut u3, mut l3, mut m3) = (t, a[3], 1.0, 2.0); let (mut s4, mut u4, mut l4, mut m4) = (t, a[4], 1.0, 2.0); let (mut s5, mut u5, mut l5, mut m5) = (t, a[5], 1.0, 2.0); let (mut s6, mut u6, mut l6, mut m6) = (t, a[6], 1.0, 2.0); let (mut s7, mut u7, mut l7, mut m7) = (t, a[7], 1.0, 2.0); let (mut s8, mut u8, mut l8, mut m8) = (t, a[8], 1.0, 2.0);
    let (mut x0, mut x1) = (b[0], b[1]);
    let mut i = 0;
    while i < n {
        i += 1;
        (l0, m0) = (s0, u0);  (s1, u1) = (s1, u1 + b[i + 1]); (l2, m2) = (s2, u2); (s2, u2) = (s2 + a[i], u2 + a[i + 1]);   (s4, u4) = (s4 + a[i], u4 + a[i + 1]); (l5, m5) = (s5, u5); (s5, u5) = (s5 + b[i + 0], u5 + b[i + 1]); (l6, m6) = (s6, u6); (s6, u6) = (s6 + b[i + 0], u6 + b[i + 1]);  (s7, u7) = (s7 + b[i + 0], u7 + b[i + 1]); (l8, m8) = (s8, u8); (s8, u8) = (s8, u8 + b[i]);
        if a[i] > b[i] { (l1, m1) = (s1, u1); (s1, u1) = (s1 + b[i + 2], u1 + b[i + 3]); (l1, m1) = (s1, u1); (s1, u1) = (s1 + b[i + 1], u1 + b[i + 2]); (l2, m2) = (s2, u2); (s2, u2) = (s2 + a[i], u2 + a[i + 1]);  (l4, m4) = (s4, u4); (s4, u4) = (s4 + a[i], u4 + a[i + 1]); (l4, m4) = (s4, u4); (s4, u4) = (s4 + a[i], u4 + a[i + 1]);  (s5, u5) = (s5 + b[i + 0], u5 + b[i + 1]); (l6, m6) = (s6, u6); (s6, u6) = (s6 + b[i + 2], u6 + b[i + 3]); (l7, m7) = (s7, u7); (s7, u7) = (s7 + b[i + 3], u7 + b[i + 4]); (l7, m7) = (s7, u7); (s7, u7) = (s7 + b[i + 1], u7 + b[i + 2]); }
        (x0, x1) = (x1 * t + b[i + 0], x0 * t + b[i + 1]);
    }
    println!("{:?} { }", [s0, u0, l0, m0, s1, u1, l1, m1, s2, u2, l2, m2, s3, u3, l3, m3, s4, u4, l4, m4, s5, u5, l5, m5, s6, u6, l6, m6, s7, u7, l7, m7, s8, u8, l8, m8], x0 + x1);
}
fn main() {
    let a: Vec<f64> = (0..48).map(|i| (i * i * 7 % 41) as f64 * 0.5 - 5.0).collect();
    let b: Vec<f64> = (0..48).map(|i| (i * i * 5 % 37) as f64 * 0.5 - 5.0).collect();
    for n in 0..9 { f(&a, &b, n, 1.0); }
}
