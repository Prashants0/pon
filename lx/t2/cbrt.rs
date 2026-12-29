// Prints one line per block: a sum over the bits of the results. The same lines must come from rustc.
fn main() {
    let mut a = std::env::args().skip(1); let n: u64 = a.next().unwrap().parse().unwrap(); let seed: u64 = a.next().unwrap().parse().unwrap();
    let what = a.next().unwrap(); let show = a.next().is_some();
    let mix = |h: u64, r: u64| (h ^ r).wrapping_mul(0x100000001b3).rotate_left(23);
    if what == "f32" {
        let mut h = 0u64;
        for i in seed..seed + n { let x = f32::from_bits(i as u32); let r = x.cbrt(); h = mix(h, r.to_bits() as u64); if show { println!("{i:08x} {:08x}", r.to_bits()); } if i & 0xffffff == 0xffffff { println!("{i:x} {h:016x}"); h = 0; } }
        println!("rest {h:016x}"); return;
    }
    let mut s = seed.wrapping_mul(0x9e3779b97f4a7c15) | 1; let mut h = 0u64;
    let mut put = |b: u64, h: &mut u64| { let r = f64::from_bits(b).cbrt().to_bits(); *h = mix(*h, r); if show { println!("{b:016x} {r:016x}"); } };
    for i in 0..n {
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        let b = match what.as_str() {
            "any" => s,
            "sub" => s >> (12 + (s & 51)) | (s & 1 << 63),
            "one" => (s & 0x000f_ffff_ffff_ffff) | ((1021 + i % 6) << 52),
            "cube" => { let q = ((s >> 47) + 1) as f64; ((q * q * q) * f64::from_bits((1023 - 900 + 3 * (i % 600)) << 52)).to_bits().wrapping_add(i % 5).wrapping_sub(2) }
            "half" => { let q = (s >> 11 | 1 << 52) * 2 + 1; let t = (q as u128 * q as u128) >> 54; let c = t * q as u128; let z = c.leading_zeros(); let m = ((c << z) >> 75) as u64; ((m & 0x000f_ffff_ffff_ffff) | ((1023 + 22 - z as u64 + 3 * (i % 300)) << 52)).wrapping_add(i / 3 % 3).wrapping_sub(1) }
            _ => { let e = [0u64, 1, 2, 0x7ff0000000000000, 0x7ff0000000000001, 0x7ff8000000000000, 0x7ff8000000001234, 0x7fefffffffffffff, 0x000fffffffffffff, 0x0010000000000000, 0x3ff0000000000000, 0x3fefffffffffffff, 0x3ff0000000000001, 0x401fffffffffffff, 0x4020000000000000, 0x4020000000000001, 0x3fbfffffffffffff, 0x3fc0000000000000]; let k = e[(i / 2 % 18) as usize]; k | (i & 1) << 63 }
        };
        put(b, &mut h);
        if i & 0xfffff == 0xfffff { println!("{i} {h:016x}"); }
    }
    println!("end {h:016x}");
}
