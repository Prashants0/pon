// WRONG REFUSAL with a wrong code (weight: middle). Commit f06cc44c6.
// `&`, `|`, `!`, `&=`, `|=` of Ipv4Addr and Ipv6Addr (stable since 1.75, the way to compute with netmasks) are missing,
// and the error is `bad-operator`, as if Rust had none either, and not `unsupported`.
// rustc, both modes: 192.168.1.0 / 192.168.1.255 / 192.168.1.0
// Tovi: error[bad-operator]: `&` cannot be applied to `Ipv4Addr`
// PLACE: crates/tovi_front/src/net.tovi. REPAIR: the impls of BitAnd, BitOr, Not, BitAndAssign, BitOrAssign, each also with `&`
// on either side, as in library/core/src/net/ip_addr.rs (`bitop_impls!`).
use std::net::Ipv4Addr;
fn main() {
    let a = Ipv4Addr::new(192, 168, 1, 77);
    let m = Ipv4Addr::from_bits(!0 << 8);
    println!("{}", a & m);
    println!("{}", a | !m);
    let mut b = a;
    b &= m;
    println!("{b}");
}
