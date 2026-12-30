use std::collections::*;
struct R(u64); impl R { fn n(&mut self, k: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % k as u64) as usize } }
fn main() {
    let mut r = R(12345); let mut all = 0u64;
    for round in 0..300 {
        let mut d: VecDeque<i32> = if round % 3 == 0 { VecDeque::new() } else { VecDeque::with_capacity(r.n(12)) }; let mut m: Vec<i32> = vec![]; let mut k = 0;
        for _ in 0..60 {
            match r.n(12) { 0..=2 => { k += 1; d.push_back(k); m.push(k) } 3 | 4 => { k += 1; d.push_front(k); m.insert(0, k) } 5 => { assert_eq!(d.pop_front(), if m.is_empty() { None } else { Some(m.remove(0)) }) } 6 => { assert_eq!(d.pop_back(), m.pop()) }
                7 => d.reserve_exact(r.n(9)), 8 => d.shrink_to(r.n(12)), 9 => d.shrink_to_fit(), 10 => { d.try_reserve(r.n(6)).unwrap(); } _ => { let n = r.n(3); if n < d.len() { d.rotate_left(n); m.rotate_left(n) } } }
            assert!(d.iter().eq(m.iter())); let (a, b) = d.as_slices(); all = all.wrapping_mul(31).wrapping_add(a.len() as u64 * 100 + b.len() as u64);
        }
    }
    println!("{all}"); let mut d = VecDeque::from([1u8, 2]); println!("{:?} {:?} {:?}", d.try_reserve(usize::MAX), d.try_reserve_exact(usize::MAX / 2 + 1), d.try_reserve_exact(3)); let mut z = VecDeque::from([(), ()]); z.shrink_to(1); z.reserve_exact(5); println!("{:?} {:?}", z.try_reserve(9), z.try_reserve(usize::MAX));
    let mut h: HashMap<i32, i32> = HashMap::from([(1, 2)]); println!("{:?} {:?} {:?}", h.try_reserve(10), h.try_reserve(usize::MAX), h.try_reserve(usize::MAX / 4)); h.shrink_to(1); println!("{h:?}"); let mut s = HashSet::from([1]); println!("{:?} {}", s.try_reserve(4), s.try_reserve(usize::MAX - 5).unwrap_err()); s.shrink_to(0); let mut b = BinaryHeap::from([3, 4]); b.reserve_exact(3); b.shrink_to(1); println!("{:?} {:?} {:?}", b.try_reserve(3), b.try_reserve_exact(1), b.try_reserve(usize::MAX)); println!("{b:?}");
}
