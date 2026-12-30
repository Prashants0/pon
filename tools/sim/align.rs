use std::arch::asm;
use std::time::Instant;
const N: u64 = 40_000;
#[inline(never)] #[cfg(target_arch = "aarch64")]
unsafe fn two<const K: usize>(to: *mut u8) { unsafe { asm!("b 3f", ".p2align 6", ".rept {k}", "nop", ".endr", "3:", "2:", "eor {t:w}, {r:w}, {i:w}", "mul {t:w}, {t:w}, {m:w}", "lsr {t:w}, {t:w}, #24", "strb {t:w}, [{to}, {n}]", "add {n}, {n}, #1", "add {i:w}, {i:w}, #1", "cmp {i:w}, {e:w}", "b.lo 2b", k = const K, t = out(reg) _, r = in(reg) 5u64, m = in(reg) 2654435761u64, to = in(reg) to, n = inout(reg) 0u64 => _, i = inout(reg) 0u64 => _, e = in(reg) N) } }
#[inline(never)] #[cfg(target_arch = "aarch64")]
unsafe fn one<const K: usize>(to: *mut u8) { unsafe { asm!("b 3f", ".p2align 6", ".rept {k}", "nop", ".endr", "3:", "2:", "eor {t:w}, {r:w}, {n:w}", "mul {t:w}, {t:w}, {m:w}", "lsr {t:w}, {t:w}, #24", "strb {t:w}, [{to}, {n}]", "add {n}, {n}, #1", "cmp {n}, {e}", "b.lo 2b", k = const K, t = out(reg) _, r = in(reg) 5u64, m = in(reg) 2654435761u64, to = in(reg) to, n = inout(reg) 0u64 => _, e = in(reg) N) } }
#[inline(never)] #[cfg(target_arch = "aarch64")]
unsafe fn old<const K: usize>(to: *mut u8) { unsafe { asm!("mov {v:w}, #0", "b 4f", ".p2align 6", ".rept {k}", "nop", ".endr", "2:", "add {j:w}, {v:w}, #1", "eor {v:w}, {r:w}, {v:w}", "mul {v:w}, {v:w}, {m:w}", "lsr {v:w}, {v:w}, #24", "cmp {e}, {n}", "b.eq 5f", "strb {v:w}, [{to}, {n}]", "add {n}, {n}, #1", "mov {v}, {j}", "4:", "cmp {v:w}, {e:w}", "b.lo 2b", "5:", k = const K, v = out(reg) _, j = out(reg) _, r = in(reg) 5u64, m = in(reg) 2654435761u64, to = in(reg) to, n = inout(reg) 0u64 => _, e = in(reg) N) } }
#[inline(never)] #[cfg(target_arch = "x86_64")]
unsafe fn two<const K: usize>(to: *mut u8) { unsafe { asm!("jmp 3f", ".p2align 6", ".rept {k}*4", "nop", ".endr", "3:", "2:", "mov {t}, {r}", "xor {t:e}, {i:e}", "imul {t:e}, {t:e}, -1640531535", "shr {t:e}, 24", "mov byte ptr [{to} + {n}], {t:l}", "add {n}, 1", "add {i:e}, 1", "cmp {i:e}, 40000", "jb 2b", k = const K, t = out(reg) _, r = in(reg) 5u64, to = in(reg) to, n = inout(reg) 0u64 => _, i = inout(reg) 0u64 => _) } }
#[inline(never)] #[cfg(target_arch = "x86_64")]
unsafe fn one<const K: usize>(to: *mut u8) { unsafe { asm!("jmp 3f", ".p2align 6", ".rept {k}*4", "nop", ".endr", "3:", "2:", "mov {t:e}, {r:e}", "xor {t:e}, {n:e}", "imul {t:e}, {t:e}, -1640531535", "shr {t:e}, 24", "mov byte ptr [{to} + {n}], {t:l}", "add {n}, 1", "cmp {n:e}, 40000", "jb 2b", k = const K, t = out(reg) _, r = in(reg) 5u64, to = in(reg) to, n = inout(reg) 0u64 => _) } }
#[inline(never)] #[cfg(target_arch = "x86_64")]
unsafe fn old<const K: usize>(to: *mut u8) { unsafe { asm!("xor {v:e}, {v:e}", "jmp 4f", ".p2align 6", ".rept {k}*4", "nop", ".endr", "2:", "lea {j:e}, [{v} + 1]", "xor {v:e}, {r:e}", "imul {v:e}, {v:e}, -1640531535", "shr {v:e}, 24", "cmp {n}, {e}", "je 5f", "mov byte ptr [{to} + {n}], {v:l}", "add {n}, 1", "mov {v}, {j}", "4:", "cmp {v:e}, 40000", "jb 2b", "5:", k = const K, v = out(reg) _, j = out(reg) _, r = in(reg) 5u64, to = in(reg) to, n = inout(reg) 0u64 => _, e = in(reg) N) } }
fn time(f: unsafe fn(*mut u8), to: &mut [u8]) -> f64 { let mut best = f64::MAX; for _ in 0..300 { let t = Instant::now(); unsafe { f(to.as_mut_ptr()) }; best = best.min(t.elapsed().as_secs_f64()) } best * 1e9 / N as f64 }
macro_rules! all { ($to:expr, $($k:literal)*) => { $( println!("AT {:2} two {:.3} one {:.3} old {:.3}", $k * 4, time(two::<$k>, $to), time(one::<$k>, $to), time(old::<$k>, $to)); )* } }
fn main() { let mut v = vec![0u8; N as usize]; for _ in 0..2 { all!(&mut v, 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15); } }
