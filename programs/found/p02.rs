// BIGGER for nothing (output right): __text 620 -> 848 bytes. All four loops have a known length that is too short
// for 64 bytes and one more element, so the added code can never run; its test still runs at every call.
// See: size -m of the results of tovi26 and tovi27, --release
// Repair: in `group`, refuse `Op::Const(x) if x <= width` instead of the fixed `x < 16`.
struct St { b: [u8; 32], c: [u8; 64], d: [u16; 32], e: [u32; 16] }
impl St {
    fn mix(&mut self, k: u8) { for i in 0..32 { self.b[i] = (self.b[i] ^ k).wrapping_add(k); } for i in 0..64 { self.c[i] = (self.c[i] ^ k).wrapping_add(k); } }
    fn mix2(&mut self, k: u32) { for i in 0..32 { self.d[i] = (self.d[i] ^ k as u16).wrapping_add(3); } for i in 0..16 { self.e[i] = (self.e[i] ^ k).wrapping_add(3); } }
}
fn main() {
    let mut s = St { b: [1; 32], c: [2; 64], d: [3; 32], e: [4; 16] };
    for i in 0..1_000_000u32 { s.mix(i as u8); s.mix2(i); }
    println!("{} {} {} {}", s.b[5], s.c[63], s.d[31], s.e[15]);
}
