// WRONG RESULT (debug and --release, const and runtime): `#[repr(u64)]` / `#[repr(usize)]` enum discriminants with bit 63 set
// sign-extend when cast to `u128` or `i128` (`u128::MAX` / `-1` instead of `18446744073709551615`).
// rustc: 18446744073709551615 18446744073709551615 18446744073709551615 18446744073709551615
// tovi36: 340282366920938463463374607431768211455 -1 340282366920938463463374607431768211455 -1
// See: tovi build --no-daemon ta01.rs -o p && ./p   vs   rustc --edition 2024 ta01.rs -o r && ./r
#[repr(u64)]
#[derive(Clone, Copy)]
enum E {
    A = u64::MAX,
    B = 1,
}

const CU: u128 = E::A as u128;
const CI: i128 = E::A as i128;

fn cast_rt(e: E) -> (u128, i128) {
    (e as u128, e as i128)
}

fn main() {
    let (u, i) = cast_rt(E::A);
    println!("{CU} {CI} {u} {i}");
}
