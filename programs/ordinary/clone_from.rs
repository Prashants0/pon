use std::collections::{BinaryHeap, BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Tr(i32);
impl Clone for Tr {
    fn clone(&self) -> Self { print!("C({})", self.0); Tr(self.0) }
    fn clone_from(&mut self, s: &Self) { print!("F({}<-{})", self.0, s.0); self.0 = s.0; }
}
impl Drop for Tr { fn drop(&mut self) { print!("D({})", self.0); } }

struct LogIter(usize);
impl Iterator for LogIter {
    type Item = i64;
    fn next(&mut self) -> Option<i64> {
        print!("n");
        if self.0 > 0 { self.0 -= 1; Some(self.0 as i64) } else { None }
    }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (0, None) }
}

struct NonClone(i32);
fn generic_cf<T: Clone>(a: &mut T, b: &T) { a.clone_from(b); }

fn main() {
    // Vec<i64> path calls, fn ptr, generic, and capacity reuse.
    {
        let mut a: Vec<i64> = Vec::with_capacity(12);
        a.extend([1, 2, 3, 4]);
        let b = vec![10i64, 20];
        Vec::<i64>::clone_from(&mut a, &b);
        print!("vec_i64_reuse:");
        a.extend(LogIter(4));
        println!(" {:?}", a);
        let c = vec![7i64, 8, 9];
        <Vec<i64>>::clone_from(&mut a, &c);
        let f: fn(&mut Vec<i64>, &Vec<i64>) = Vec::<i64>::clone_from;
        f(&mut a, &b);
        generic_cf(&mut a, &c);
        println!("vec_i64:{:?}", a);
    }

    // Vec<Tr>, String, Option, Result, Box, Box<[T]>, array, collections, refs.
    {
        let mut a = vec![Tr(1), Tr(2), Tr(3)];
        let b = vec![Tr(10), Tr(20)];
        print!("vec_shrink:"); a.clone_from(&b); print!(" grow:");
        let c = vec![Tr(30), Tr(40), Tr(50)];
        a.clone_from(&c); print!(" end:");
    }
    println!();
    {
        let mut s = String::with_capacity(16);
        s.push_str("hello");
        String::clone_from(&mut s, &String::from("world!"));
        println!("str:{s}");
    }
    {
        let mut o = Some(Tr(1));
        let p = Some(Tr(2));
        print!("opt:"); o.clone_from(&p);
        o.clone_from(&None);
        o.clone_from(&p);
        print!(" end:");
    }
    println!();
    {
        let mut r: Result<Tr, Tr> = Ok(Tr(1));
        let ok2: Result<Tr, Tr> = Ok(Tr(2));
        let er3: Result<Tr, Tr> = Err(Tr(3));
        print!("res:"); r.clone_from(&ok2); r.clone_from(&er3); r.clone_from(&er3); print!(" end:");
    }
    println!();
    {
        let mut a = Box::new(Tr(1));
        let b = Box::new(Tr(2));
        print!("box:"); a.clone_from(&b); print!(" end:");
    }
    println!();
    {
        let mut a: Box<[Tr]> = vec![Tr(1), Tr(2)].into_boxed_slice();
        let b: Box<[Tr]> = vec![Tr(10), Tr(20)].into_boxed_slice();
        let c: Box<[Tr]> = vec![Tr(30)].into_boxed_slice();
        print!("box_slice:"); a.clone_from(&b); a.clone_from(&c); print!(" end:");
    }
    println!();
    {
        let mut a = [Tr(1), Tr(2)];
        let b = [Tr(10), Tr(20)];
        print!("arr:"); a.clone_from(&b); print!(" end:");
    }
    println!();
    {
        let mut a: VecDeque<Tr> = vec![Tr(1), Tr(2)].into();
        let b: VecDeque<Tr> = vec![Tr(10), Tr(20), Tr(30)].into();
        print!("deq:"); a.clone_from(&b); print!(" end:");
    }
    println!();
    {
        let mut a = BinaryHeap::from(vec![Tr(1), Tr(2), Tr(3)]);
        let b = BinaryHeap::from(vec![Tr(10), Tr(20)]);
        print!("heap:"); a.clone_from(&b); print!(" end:");
    }
    println!();
    {
        let mut a = HashMap::new(); a.insert(1, Tr(1));
        let mut b = HashMap::new(); b.insert(1, Tr(10));
        print!("hash:"); a.clone_from(&b); print!(" end:");
    }
    println!();
    {
        let mut a = HashSet::new(); a.insert(Tr(1));
        let mut b = HashSet::new(); b.insert(Tr(10));
        print!("hset:"); a.clone_from(&b); print!(" end:");
    }
    println!();
    {
        let mut a = BTreeMap::new(); a.insert(1, Tr(1));
        let mut b = BTreeMap::new(); b.insert(1, Tr(10));
        print!("btree:"); a.clone_from(&b); print!(" end:");
    }
    println!();
    {
        let (x, y) = (NonClone(1), NonClone(2));
        let mut r: &NonClone = &x;
        let s: &NonClone = &y;
        r.clone_from(&s);
        println!("ref:{}", r.0);
    }
}
