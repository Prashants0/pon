// Sums of small numbers in a wider type, at every length and start: many at once must find what one after the other does.
macro_rules! sums {
    ($name:ident, $small:ty, [$($wide:ty),*]) => {
        fn $name(all: &[$small], sum: &mut u64) {
            for from in 0..9 {
                for len in (0..=70).chain([79, 80, 81, 96, 97, 127, 128, 129, 130, 144, 145, 192, 193, 194, 209, 240]) {
                    let s = &all[from..from + len];
                    $({
                        // A second result, so that this stays a loop over single numbers
                        let mut slow: $wide = 0;
                        for &x in s { slow = slow.wrapping_add(x as $wide); *sum = sum.wrapping_mul(31) ^ slow as u64 }
                        let mut own: $wide = 7;
                        for i in 1..s.len() { own = own.wrapping_add(s[i] as $wide) }
                        let own = if len == 0 { 0 } else { own.wrapping_add(s[0] as $wide).wrapping_sub(7) };
                        let ways = [s.iter().map(|&x| x as $wide).fold(0, |a: $wide, b| a.wrapping_add(b)), own, { let mut n = 0; for x in s { n = (*x as $wide).wrapping_add(n) } n }];
                        for w in ways { if w != slow { println!("{} into {}: {w}, not {slow}, for {len} from {from}", stringify!($small), stringify!($wide)) } }
                    })*
                }
            }
        }
    };
}
sums!(u8s, u8, [u32, i32, u64, i64, usize]);
sums!(i8s, i8, [u32, i32, u64, i64, isize]);
sums!(u16s, u16, [u32, i32, u64, i64, usize]);
sums!(i16s, i16, [u32, i32, u64, i64, isize]);
sums!(u32s, u32, [u64, i64, usize]);
sums!(i32s, i32, [u64, i64, isize]);

fn main() {
    let mut r = 12345u32;
    let mut next = || { r = r.wrapping_mul(1664525).wrapping_add(1013904223); r >> 7 };
    let mut sum = 7u64;
    // Numbers of all sizes, only the largest, only the smallest, and only -1
    for kind in 0..5 {
        let mut all = |max: u32| -> Vec<u32> { (0..256).map(|_| match kind { 0 => next(), 1 => max, 2 => max + 1, 3 => u32::MAX, _ => [0, 1, max, max + 1, u32::MAX][next() as usize % 5] }).collect() };
        u8s(&all(0x7f).iter().map(|&x| x as u8).collect::<Vec<_>>(), &mut sum);
        i8s(&all(0x7f).iter().map(|&x| x as i8).collect::<Vec<_>>(), &mut sum);
        u16s(&all(0x7fff).iter().map(|&x| x as u16).collect::<Vec<_>>(), &mut sum);
        i16s(&all(0x7fff).iter().map(|&x| x as i16).collect::<Vec<_>>(), &mut sum);
        u32s(&all(0x7fff_ffff).iter().map(|&x| x.rotate_left(9 * (kind == 0) as u32)).collect::<Vec<_>>(), &mut sum);
        i32s(&all(0x7fff_ffff).iter().map(|&x| x.rotate_left(9 * (kind == 0) as u32) as i32).collect::<Vec<_>>(), &mut sum);
        println!("{sum}");
    }
}
