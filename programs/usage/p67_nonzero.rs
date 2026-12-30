use std::num::*;
use std::collections::HashMap;
const N: NonZero<u32> = NonZero::new(5).unwrap(); const M: NonZeroU8 = NonZeroU8::new(3).unwrap(); const Z: Option<NonZeroU8> = NonZeroU8::new(0); static S: [u8; M.get() as usize] = [1; 3];
struct Id(NonZeroU64); impl Id { fn next(self) -> Id { Id(self.0.checked_add(1).expect("full")) } }
fn half(n: usize, by: NonZeroUsize) -> usize { n / by + n % by }
fn main() {
    println!("{N} {M:?} {Z:?} {S:?} {} {} {} {}", NonZeroU8::MIN, NonZeroI8::MIN, NonZero::<i128>::MAX, NonZeroU64::MAX);
    println!("{:?}", [0u8, 1, 2].map(NonZero::new)); println!("{:?}", [0u16, 1].into_iter().filter_map(NonZeroU16::new).collect::<Vec<_>>());
    let y: Option<NonZero<i64>> = NonZero::new(-3); let y = y.unwrap(); println!("{} {} {} {:?} {:?}", y.abs(), y.unsigned_abs(), -y, y.checked_neg(), y.is_negative());
    println!("{} {}", Id(NonZeroU64::MIN).next().0, half(17, NonZero::new(5).unwrap())); let mut k = 100u8; k /= M; k %= N.get() as u8; println!("{k}");
    let a = NonZeroU32::new(40).unwrap(); println!("{} {} {} {} {} {:?} {:?} {:?}", a.leading_zeros(), a.trailing_zeros(), a.count_ones(), a.ilog2(), a.ilog10(), a.checked_mul(a), a.checked_pow(9), a.saturating_pow(9));
    println!("{:?} {} {} {}", a.checked_next_power_of_two(), a.isqrt(), a.midpoint(NonZero::new(3).unwrap()), a.is_power_of_two());
    println!("{:?} {:?} {:?} {:?}", "0".parse::<NonZeroU8>(), "7".parse::<NonZero<u8>>(), "300".parse::<NonZeroU8>(), "".parse::<NonZeroI32>());
    println!("{:?} {:?} {} {}", NonZeroU8::try_from(0), NonZeroU8::try_from(9), u32::from(a), u32::from(a));
    let mut m: HashMap<NonZeroU32, &str> = HashMap::new(); m.insert(a, "x"); println!("{:?} {}", m.get(&NonZero::new(40).unwrap()), a > N);
    let mut b = a | 1; b |= N; println!("{b} {} {}", 2 | b, N | a); println!("{:>5}|{:<4}|{:03}", a, a, N);
    println!("{:?} {}", NonZeroI8::MIN.checked_abs(), NonZeroI8::MIN.wrapping_abs()); println!("{:?}", a.max(N)); let c = a; println!("{}", c == a);
}
