use std::hint::black_box;
#[inline(never)]
fn scale(from: &[[f32; 4]], to: &mut [[f32; 4]]) {
    for (p, q) in from.iter().zip(to.iter_mut()) {
        q[0] = p[0] * 1.5 * 2.5;
        q[1] = p[1] * 2.5 * 3.5;
        q[2] = p[2] * 3.5 * 4.5;
        q[3] = p[3];
    }
}
#[inline(never)]
fn mixed(p: &[f32; 4], t: f32, tag: f32) -> [f32; 4] {
    let (a, b, c) = (p[0] + t, p[1] + t, p[2] + t);
    [a * 1.5 * a, b * 2.5 * b, c * 3.5 * c, tag]
}
#[inline(never)]
fn turned(from: &[f32; 4], i: usize) -> u32 {
    let r = [from[0] * 1.5 * 2.5, from[1] * 2.5 * 3.5, from[2] * 3.5 * 4.5, from[3]];
    r[i & 3].to_bits()
}
fn main() {
    let tag = f32::from_bits(black_box(0x7f80_0001));
    let from = black_box(vec![[1.0f32, 2.0, 3.0, tag], [4.0, 5.0, 6.0, 7.0]]);
    let mut to = vec![[0.0f32; 4]; 2];
    scale(&from, &mut to);
    println!("{:?} {:#x} {:?}", &to[0][..3], to[0][3].to_bits(), to[1]);
    let m = mixed(&from[0], black_box(1.0), tag);
    println!("{:?} {:#x}", &m[..3], m[3].to_bits());
    println!("{:#x} {:#x}", turned(&from[0], black_box(3)), turned(&from[0], black_box(1)));
}
