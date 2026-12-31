// Fault (Critical, new, x86-64 --release only): `v[i] = 0.5;` writes to a wild address when the register
// allocator keeps `i` on the stack. Mostly a segmentation fault; memory of others is written if the address exists.
// Place: crates/tovi_emit/src/x64/out.rs:1719, XOp::StoreIdx with a float value: the index is read into R11
//   (SCRATCH_G1), then emit_store_mem -> read_xmm -> mv -> make builds the constant in R11 as well (out.rs:750):
//       movq -0xa8(%rbp), %r11 ; movabsq $0x402d000000000000, %r11 ; movq %r11, %xmm15 ; movsd %xmm15, (%rdi,%r11,8)
// Cure: read the float value first (xc = read_xmm(m.c)), then base and index. The symbolic check does not see it,
//   because make() for floats does not tell the trace that R11 is lost, and the use of the index is noted before.
// How to see it: on Linux x86-64, `tovi build --release xl02.rs && ./xl02`. tovi_fuzz finds it at once with the allocator's
//   fallbacks (force 1 and 2). Debug builds and ARM are right.
// Expected (rustc -O): 708 [14.5, 0.5, 0.5, 0.0, 0.0, 1.5, 0.0, 15.5, 0.0, 1.5, 2.5, 0.0, 0.0, 2.5, 0.0, 3.5, 2.5, 0.0, 0.0, 3.5]
#[inline(never)]
fn mark(v: &mut [f64], a: &[usize], n: usize) -> usize {
    let mut i0 = a[0];
    let mut i1 = a[1];
    let mut i2 = a[2];
    let mut i3 = a[3];
    let mut i4 = a[4];
    let mut i5 = a[5];
    let mut i6 = a[6];
    let mut i7 = a[7];
    let mut i8 = a[8];
    let mut i9 = a[9];
    let mut i10 = a[10];
    let mut i11 = a[11];
    let mut i12 = a[12];
    let mut i13 = a[13];
    let mut i14 = a[14];
    let mut i15 = a[15];
    let mut k = 0;
    while k < n {
        v[i0] = 0.5;
        v[i1] = 1.5;
        v[i2] = 2.5;
        v[i3] = 3.5;
        v[i4] = 4.5;
        v[i5] = 5.5;
        v[i6] = 6.5;
        v[i7] = 7.5;
        v[i8] = 8.5;
        v[i9] = 9.5;
        v[i10] = 10.5;
        v[i11] = 11.5;
        v[i12] = 12.5;
        v[i13] = 13.5;
        v[i14] = 14.5;
        v[i15] = 15.5;
        i0 = (i0 + 1) % v.len();
        i1 = (i1 + 2) % v.len();
        i2 = (i2 + 3) % v.len();
        i3 = (i3 + 4) % v.len();
        i4 = (i4 + 5) % v.len();
        i5 = (i5 + 6) % v.len();
        i6 = (i6 + 7) % v.len();
        i7 = (i7 + 8) % v.len();
        i8 = (i8 + 9) % v.len();
        i9 = (i9 + 10) % v.len();
        i10 = (i10 + 11) % v.len();
        i11 = (i11 + 12) % v.len();
        i12 = (i12 + 13) % v.len();
        i13 = (i13 + 14) % v.len();
        i14 = (i14 + 15) % v.len();
        i15 = (i15 + 16) % v.len();
        k += 1;
    }
    i0 + i1 + i2 + i3 + i4 + i5 + i6 + i7 + i8 + i9 + i10 + i11 + i12 + i13 + i14 + i15
}
fn main() {
    let mut v = vec![0.0; 100];
    let a: Vec<usize> = (0..16).map(|k| k * 5).collect();
    let s = mark(&mut v, &a, 3);
    println!("{s} {:?}", &v[..20]);
}
