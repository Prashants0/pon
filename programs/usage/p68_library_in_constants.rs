use std::num::NonZero; use std::time::Duration;
const N: NonZero<u32> = NonZero::<u32>::new(5).unwrap(); const N2: NonZero<u32> = N.checked_add(3).unwrap(); const L: [u32; 6] = [N.leading_zeros(), N2.trailing_zeros(), N.count_ones().get(), N2.ilog2(), N.isqrt().get(), N.midpoint(N2).get()]; const S: NonZero<i8> = NonZero::<i8>::MIN.saturating_abs(); const NEG: bool = NonZero::<i32>::MIN.is_negative();
const D: Duration = Duration::from_millis(1500); const DS: (u64, u128, u32, f64) = (D.as_secs(), D.as_millis(), D.subsec_nanos(), D.as_secs_f64()); const D2: Option<Duration> = D.checked_add(Duration::from_secs(u64::MAX)); const D3: Duration = D.saturating_sub(Duration::from_secs(9)); const D4: bool = D3.is_zero();
const C: (Option<char>, Option<char>, bool, usize) = (std::char::from_u32(0x41), std::char::from_digit(11, 16), '\n'.is_control(), '😀'.len_utf16());
const ARR: [i32; 5] = [1, 2, 3, 4, 5]; const CH: (&[[i32; 2]], &[i32]) = ARR.as_chunks::<2>(); const FL: &[i32] = [[1, 2], [3, 4]].as_flattened(); const F: Option<&[i32; 2]> = ARR.first_chunk::<2>(); const SP: Option<(&[i32], &[i32])> = ARR.split_at_checked(9);
const T: &str = "  ab\t".trim_ascii(); const TB: &[u8] = b" x ".trim_ascii_start(); const AS: bool = "é".is_ascii(); const E: bool = b"ab".eq_ignore_ascii_case(b"AB"); const R: &[i32] = std::slice::from_ref(&7);
const FC: std::num::FpCategory = 1e-310f64.classify(); const UP: f64 = 1.0f64.next_up(); const DN: f32 = 1.0f32.next_down();
const fn sum(v: &[u8]) -> u32 { let (mut i, mut s) = (0, 0); while i < v.len() { s += v[i] as u32; i += 1 } s }
const fn tail(v: &[u8]) -> u8 { match v.split_last_chunk::<2>() { Some((_, [a, _])) => *a, None => 0 } }
const MU: [u8; 4] = { let mut a = [1, 2, 3, 4]; let (c, _) = a.as_chunks_mut::<2>(); c[1][0] = 9; if let Some(f) = a.first_chunk_mut::<1>() { f[0] = 7 } a.as_mut_slice()[1] = 8; a };
fn main() { println!("{N} {N2} {L:?} {S} {NEG}"); println!("{D:?} {DS:?} {D2:?} {D3:?} {D4}"); println!("{C:?}"); println!("{CH:?} {FL:?} {F:?} {SP:?}"); println!("{T:?} {TB:?} {AS} {E} {R:?}"); println!("{FC:?} {UP:?} {DN:?}"); println!("{} {} {MU:?}", sum(T.as_bytes()), tail(b"xyz")); }
