use std::collections::VecDeque;

struct LogIter { cur: usize, end: usize }
impl Iterator for LogIter {
    type Item = i32;
    fn next(&mut self) -> Option<i32> {
        print!("n");
        if self.cur < self.end { let v = self.cur as i32; self.cur += 1; Some(v) } else { None }
    }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (0, None) }
}

struct DropZ;
impl Drop for DropZ { fn drop(&mut self) { print!("D"); } }

struct LogZIter(usize);
impl Iterator for LogZIter {
    type Item = DropZ;
    fn next(&mut self) -> Option<DropZ> {
        print!("n");
        if self.0 > 0 { self.0 -= 1; Some(DropZ) } else { None }
    }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (0, None) }
}

fn main() {
    // Exact initial capacities and growth on extend.
    for cap in [0usize, 3, 5, 6] {
        let mut d: VecDeque<i32> = VecDeque::with_capacity(cap);
        print!("ext{cap}:");
        d.extend(LogIter { cur: 0, end: 7 });
        println!(" {:?}", d);
    }

    // From<Vec> and Vec::from(VecDeque) preserve spare capacity and order when wrapped.
    {
        let mut v: Vec<i32> = Vec::with_capacity(10);
        v.extend([10, 20]);
        let mut d = VecDeque::from(v);
        print!("from_vec:");
        d.extend(LogIter { cur: 0, end: 5 });
        println!(" {:?}", d);
        let _ = d.pop_front();
        d.push_front(99);
        d.push_back(77);
        let mut v2: Vec<i32> = d.into();
        print!("to_vec:");
        v2.extend(LogIter { cur: 0, end: 2 });
        println!(" {:?}", v2);
    }

    // Non-power-of-two capacity wraparound across operations.
    for cap in [3usize, 5, 6, 9] {
        let mut d: VecDeque<i32> = VecDeque::with_capacity(cap);
        for i in 0..cap as i32 { d.push_back(i); }
        let _ = d.pop_front();
        d.push_back(100);
        d.push_front(-1);
        d.insert(2, 55);
        let rem = d.remove(1);
        let r: Vec<i32> = d.range(1..d.len() - 1).rev().copied().collect();
        d.rotate_left(2);
        let c = d.make_contiguous().to_vec();
        println!("wrap{cap}:{rem:?}:{r:?}:{c:?}");
    }

    // ZST with Drop: with_capacity(usize::MAX), reserve(usize::MAX), extend, From<Vec>, Into<Vec>.
    {
        let mut d: VecDeque<DropZ> = VecDeque::with_capacity(usize::MAX);
        d.reserve(usize::MAX);
        print!("zst:");
        d.extend(LogZIter(4));
        let v: Vec<DropZ> = d.into();
        let d2: VecDeque<DropZ> = v.into();
        print!(" len={} drops=", d2.len());
        drop(d2);
        println!();
    }
}
