//! Numbers from bytes and into bytes, where one wide access can do it and where it cannot: another order, a write in
//! between, bytes that are missing or there twice, signs, and places that overlap.
#[inline(never)]
fn four(b: &[u8; 8]) -> (u32, i32, u64, u16, u32) {
    let u = |i: usize| b[i] as u32;
    (u(1) | u(2) << 8 | u(3) << 16 | u(4) << 24, (u(3) << 16 | u(1) | u(4) << 24 | u(2) << 8) as i32, b[0] as u64 | (b[1] as u64) << 8 | (b[2] as u64) << 16 | (b[3] as u64) << 24,
     b[6] as u16 | (b[7] as u16) << 8, u(0) + (u(1) << 8) + (u(2) << 16) + (u(3) << 24))
}
#[inline(never)]
fn not(b: &[u8; 8]) -> [u32; 7] {
    let u = |i: usize| b[i] as u32;
    [u(3) | u(2) << 8 | u(1) << 16 | u(0) << 24, u(0) | u(1) << 8 | u(2) << 16, u(0) | u(1) << 8 | u(2) << 16 | u(4) << 24, u(0) | u(1) << 8 | u(1) << 16 | u(2) << 24,
     u(0) | u(1) << 9 | u(2) << 16 | u(3) << 24, u(0) << 8 | u(1) << 16, u(0) | u(0) << 8]
}
#[inline(never)]
fn signs(b: &[i8; 4]) -> i32 { b[0] as i32 | (b[1] as i32) << 8 | (b[2] as i32) << 16 | (b[3] as i32) << 24 }
#[inline(never)]
fn between(b: &mut [u8; 8], c: &mut [u8; 8], at: usize) -> u32 { let x = b[0] as u32; b[at & 7] = 77; let y = b[1] as u32; c[1] = 9; x | y << 8 | (b[2] as u32) << 16 | (b[3] as u32) << 24 }
#[inline(never)]
fn both(b: &[u8; 8]) -> (u32, u8, u8) { let (p, q, r, s) = (b[0], b[1], b[2], b[3]); (p as u32 | (q as u32) << 8 | (r as u32) << 16 | (s as u32) << 24, q, s) }
#[inline(never)]
fn put(b: &mut [u8; 8], x: u32, y: i16, z: u64) {
    b[0] = x as u8; b[1] = (x >> 8) as u8; b[2] = (x >> 16) as u8; b[3] = (x >> 24) as u8;
    b[5] = (y >> 8) as u8; b[4] = y as u8; b[7] = (z >> 40) as u8; b[6] = (z >> 32) as u8;
}
#[inline(never)]
fn put_not(b: &mut [u8; 8], x: u32) -> u8 { b[0] = (x >> 8) as u8; b[1] = x as u8; b[2] = x as u8; b[2] = (x >> 8) as u8; b[3] = x as u8; let y = b[3]; b[4] = (x >> 8) as u8; b[6] = x as u8; b[7] = (x >> 9) as u8; y }
#[inline(never)]
fn cross(b: &mut [u8], i: usize, j: usize, x: u16) { b[i] = x as u8; b[j] = (x >> 8) as u8; b[i + 1] = (x >> 8) as u8 }
#[inline(never)]
fn store(m: &mut [u8], at: usize, x: i32) -> Option<()> { m.get_mut(at..at + 4)?.copy_from_slice(&x.to_le_bytes()); Some(()) }
#[inline(never)]
fn load(m: &[u8], at: usize) -> Option<i32> { let b: [u8; 4] = m.get(at..at + 4)?.try_into().ok()?; Some(i32::from_le_bytes(b)) }
// The second byte is not the one after the first in the number that the first is taken from.
#[inline(never)]
fn cut_off(b: &mut [u8; 8], x: u32, z: i8) { let y = x as u16 as u64; b[0] = (y >> 8) as u8; b[1] = (x >> 16) as u8; let w = z as i32; b[4] = z as u8; b[5] = (w >> 8) as u8; b[6] = (w >> 16) as u8; b[7] = (w >> 24) as u8 }
fn small(x: u8) -> [u8; 4] { (x as u32).to_le_bytes() }
fn main() {
    let mut seed = 0x1234_5678_9ABC_DEF1u64;
    let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    let mut sum = 0u64;
    let mut m = vec![0u8; 41];
    for n in 0..200 {
        let x = next();
        let mut b = x.to_le_bytes();
        let s = [b[0] as i8, b[1] as i8, b[2] as i8, b[3] as i8];
        println!("{:?} {:?} {} {:?}", four(&b), not(&b), signs(&s), both(&b));
        let mut c = x.to_be_bytes();
        print!("{} {:?} ", between(&mut b, &mut c, n), c);
        put(&mut c, x as u32, (x >> 3) as i16, x);
        print!("{c:?} {} ", put_not(&mut b, x as u32));
        cross(&mut c, n % 7, x as usize % 8, x as u16);
        println!("{b:?} {c:?} {:?}", small(x as u8));
        let mut d = [1; 8];
        cut_off(&mut d, x as u32, x as i8);
        println!("{d:?}");
        store(&mut m, x as usize % 41, x as i32);
        println!("{:?} {:?}", load(&m, (x >> 9) as usize % 41), load(&m, x as usize % 41));
        let (h, i, f) = (x as u16, x as i64, f64::from_bits(x >> 2));
        assert!(u16::from_le_bytes(h.to_le_bytes()) == h && u16::from_be_bytes(h.to_be_bytes()) == h && i64::from_be_bytes(i.to_be_bytes()) == i && f64::from_bits(u64::from_be_bytes(f.to_be_bytes())) == f);
        assert!(u8::from_le_bytes([b[0]]) == b[0] && u32::from_le_bytes([b[0], b[1], 0, 0]) == b[0] as u32 + b[1] as u32 * 256);
        sum = sum.wrapping_mul(31).wrapping_add(u64::from_le_bytes(b)).wrapping_add(usize::from_le_bytes(c) as u64);
    }
    println!("{sum} {m:?}");
}
