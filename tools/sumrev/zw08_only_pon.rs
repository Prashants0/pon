use std::hint::black_box;
trait Bits2 { fn B(self) -> u64; }
impl Bits2 for f32 { #[inline(always)] fn B(self) -> u64 {  self.to_bits() as u64 } }
fn f0(a: &[[f32; 4]], b: &[[f32; 4]], p: &[f32; 4], t: f32, n: usize, o: &mut [[f32; 4]]) -> u64 {
    let mut h = 7u64;
    let mut acc: f32 = 0.0;
    for i in 0..n {
        let r0 = [a[i][0], a[i][1], a[i][2], a[i][3]];
        let v0 = [r0[0] * t, r0[1] * t, r0[2], r0[3] * t];
        let v1 = [r0[0] + t, r0[1] + t, r0[2], r0[3] + t];
        o[0][1] = v1[1];
        o[0][2] = v1[2];
        o[i][0] = v0[0];
        o[i][1] = v0[1];
        o[i][2] = v0[2];
        o[i][3] = v0[3];
    }
    h.wrapping_add(acc.B() as u64)
}
fn main() {
    {
        let a = black_box([[2.5, 2.5, f32::from_bits(0x7f80_0001), 2.5], [2.5, 7.0, f32::from_bits(0x7f80_0001), 0.3], [1.0, 1.0, f32::from_bits(0x7f80_0001), 0.3], [1.0, 1.0, f32::from_bits(0x7f80_0001), 1.0], [7.0, 7.0, f32::from_bits(0x7f80_0001), 0.3]]);
        let b = black_box([[7.0, 0.3, f32::from_bits(0x7f80_0001), 2.5], [7.0, 7.0, f32::from_bits(0x7f80_0001), 1.0], [2.5, 2.5, f32::from_bits(0x7f80_0001), 0.3], [7.0, 2.5, f32::from_bits(0x7f80_0001), 1.0], [2.5, 0.3, f32::from_bits(0x7f80_0001), 2.5]]);
        let mut o = black_box([[0.3; 4]; 5]);
        for n in 0..5usize { let h = f0(&a, &b, &a[n], black_box(7.0), n, &mut o); println!("0 {n} {h}"); }
        for x in &o { for y in x { print!(" {:x}", y.B()); } println!(); }
    }
    {
        let a = black_box([[2.5, 2.5, f32::from_bits(0x7f80_0001), 2.5], [2.5, 7.0, f32::from_bits(0x7f80_0001), 0.3], [1.0, 1.0, f32::from_bits(0x7f80_0001), 0.3], [1.0, 1.0, f32::from_bits(0x7f80_0001), 1.0], [7.0, 7.0, f32::from_bits(0x7f80_0001), 0.3]]);
        let b = black_box([[7.0, 0.3, f32::from_bits(0x7f80_0001), 2.5], [7.0, 7.0, f32::from_bits(0x7f80_0001), 1.0], [2.5, 2.5, f32::from_bits(0x7f80_0001), 0.3], [7.0, 2.5, f32::from_bits(0x7f80_0001), 1.0], [2.5, 0.3, f32::from_bits(0x7f80_0001), 2.5]]);
        let mut o = black_box([[0.3; 4]; 5]);
        for n in 0..5usize { let h = f0(&a, &b, &a[n], black_box(7.0), n, &mut o); println!("0 {n} {h}"); }
        for x in &o { for y in x { print!(" {:x}", y.B()); } println!(); }
        for n in 0..5usize { let h = f0(&a, &b, &a[n], black_box(7.0), n, &mut o); println!("0 {n} {h}"); }
        for x in &o { for y in x { print!(" {:x}", y.B()); } println!(); }
    }
}