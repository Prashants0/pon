fn main() {
    let data: Vec<u8> = (0u32..4_000_000).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let mut table = [0u32; 256];
    for i in 0..256u32 { let mut c = i; for _ in 0..8 { c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; } table[i as usize] = c; }
    let mut crc = !0u32;
    for &byte in &data { crc = table[((crc ^ byte as u32) & 0xff) as usize] ^ (crc >> 8); }
    let fnv = data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) { for &byte in chunk { a += u32::from(byte); b += a; } a %= 65521; b %= 65521; }
    println!("{crc:08x} {fnv:016x} {a} {b}");
}
