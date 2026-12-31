// WRONG ACCEPT. rustc rejects each shift under arithmetic_overflow. Tovi builds even with a non-wide lhs.
// Place: Check constant shift counts before discarding the top 64 bits. Also check negative amounts.
fn main() {
    println!("{:?}", 1u8 << 18446744073709551616u128);
    println!("{:?}", 1u128 << 128);
    println!("{:?}", 1u128 << -1i128);
}
