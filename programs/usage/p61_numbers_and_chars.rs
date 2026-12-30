// What numbers and characters can do beyond the most common.
use std::num::FpCategory;
macro_rules! ints { ($($t:ident $u:ident),*) => { $({
    let all: [$t; 9] = [0, 1, 2, 3, 7, 100, $t::MAX, $t::MIN, $t::MAX - 1];
    for a in all {
        println!("{} {} {} {} {} {:?} {:?} {} {}", stringify!($t), a.to_be(), a.to_le(), $t::from_be(a), $t::from_le(a), a.lowest_one(), a.highest_one(), a.isolate_lowest_one(), a.isolate_highest_one());
        for n in [0, 1, 7, $t::BITS - 1, $t::BITS, 200] { print!("{} {} ", a.unbounded_shl(n), a.unbounded_shr(n)); }
        println!();
        for b in all {
            if b != 0 { print!("{} {} ", a.wrapping_div_euclid(b), a.wrapping_rem_euclid(b)); }
            if a.checked_add(b).is_some() { print!("{} ", a.strict_add(b)) }
            if a.checked_sub(b).is_some() { print!("{} ", a.strict_sub(b)) }
            if a.checked_mul(b).is_some() { print!("{} ", a.strict_mul(b)) }
            if a.checked_div(b).is_some() { print!("{} {} {} {} ", a.strict_div(b), a.strict_rem(b), a.strict_div_euclid(b), a.strict_rem_euclid(b)) }
        }
        println!("{} {}", a.strict_shl(1), a.strict_shr(1));
        if a.checked_pow(2).is_some() { println!("{}", a.strict_pow(2)) }
        if a.checked_neg().is_some() { println!("{}", a.strict_neg()) }
    }
})* } }
macro_rules! signed { ($($t:ident $u:ident),*) => { $(
    for a in [0, 1, -1, 5, -100, $t::MAX, $t::MIN] {
        for b in [0, 1, 5, 100, $u::MAX, $u::MAX / 2, $u::MAX / 2 + 1] {
            println!("{} {} {:?} {:?} {} {}", a.wrapping_add_unsigned(b), a.wrapping_sub_unsigned(b), a.overflowing_add_unsigned(b), a.overflowing_sub_unsigned(b), a.saturating_add_unsigned(b), a.saturating_sub_unsigned(b));
            if a.checked_add_unsigned(b).is_some() { print!("{} ", a.strict_add_unsigned(b)) }
            if a.checked_sub_unsigned(b).is_some() { print!("{} ", a.strict_sub_unsigned(b)) }
        }
        if a != $t::MIN { print!("{} ", a.strict_abs()) }
    }
    for a in [0, 1, 5, 100, $u::MAX, $u::MAX / 2, $u::MAX / 2 + 1] {
        for b in [0, 1, -1, 5, -100, $t::MAX, $t::MIN] {
            println!("{} {} {:?} {:?} {}", a.wrapping_add_signed(b), a.wrapping_sub_signed(b), a.overflowing_add_signed(b), a.overflowing_sub_signed(b), a.saturating_sub_signed(b));
            if a.checked_add_signed(b).is_some() { print!("{} ", a.strict_add_signed(b)) }
            if a.checked_sub_signed(b).is_some() { print!("{} ", a.strict_sub_signed(b)) }
        }
        println!("{}", a.bit_width());
    }
)* } }
fn main() {
    ints!(i8 u8, i16 u16, i32 u32, i64 u64, i128 u128, isize usize, u8 u8, u16 u16, u32 u32, u64 u64, u128 u128, usize usize);
    signed!(i8 u8, i16 u16, i32 u32, i64 u64, i128 u128, isize usize);
    const A: u32 = 258u32.to_be();
    const B: i32 = 5i32.wrapping_rem_euclid(-3);
    println!("{A} {B}");
    for x in [0.0, -0.0, 1.0, -2.5, 0.3, 1e-310, 5e-324, f64::MAX, f64::MIN, f64::INFINITY, f64::NEG_INFINITY, 1e300, 1e-20] {
        println!("{:?} {:?} {:?} {:e}", x.classify(), x.next_up(), x.next_down(), x.asinh());
    }
    for x in [1.0f64, 1.5, 2.0, 100.0, 1e200, 0.5] { println!("{:?} {:?}", x.acosh(), (1.0 / x).atanh()) }
    for x in [0.0f32, -0.0, 1.0, -2.5, 0.3, 1e-40, f32::MAX, f32::INFINITY] { println!("{:?} {:?} {:?} {:?}", x.classify(), x.next_up(), x.next_down(), x.asinh()); }
    for x in [1.0f32, 1.5, 2.0, 0.5, -0.3] { println!("{:?} {:?}", x.acosh(), x.atanh()) }
    match f64::NAN.classify() { FpCategory::Nan => println!("nan"), FpCategory::Zero | FpCategory::Subnormal => println!("small"), _ => println!("other") }
    println!("{:?} {}", f64::NAN.next_up().is_nan(), FpCategory::Normal == 1.0f32.classify());
    println!("{} {} {} {}", std::f64::consts::GOLDEN_RATIO, std::f64::consts::EULER_GAMMA, std::f32::consts::GOLDEN_RATIO, std::f32::consts::EULER_GAMMA);
    let mut b = b'q'; b.make_ascii_uppercase(); println!("{b}"); b.make_ascii_lowercase(); println!("{b} {}", b.eq_ignore_ascii_case(&b'Q'));
}
