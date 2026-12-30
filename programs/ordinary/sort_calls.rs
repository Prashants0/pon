use std::cell::RefCell;
use std::cmp::Ordering;

struct DropZ;
impl Drop for DropZ { fn drop(&mut self) { print!("D"); } }
impl PartialEq for DropZ { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for DropZ {}
impl PartialOrd for DropZ { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for DropZ { fn cmp(&self, _: &Self) -> Ordering { print!("C"); Ordering::Equal } }

fn next_u32(s: &mut u64) -> u32 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*s >> 32) as u32
}

fn main() {
    // ZST with Drop: zero key/cmp calls for all sorts except sort_by_cached_key.
    for n in [0usize, 1, 2, 5, 25] {
        let mut calls = 0usize;
        let mut cached = 0usize;
        {
            let mut v: Vec<DropZ> = (0..n).map(|_| DropZ).collect();
            v.sort();
            v.sort_unstable();
            v.sort_by(|_, _| { calls += 1; Ordering::Less });
            v.sort_by_key(|_| { calls += 1; 0i32 });
            v.sort_unstable_by(|_, _| { calls += 1; Ordering::Less });
            v.sort_unstable_by_key(|_| { calls += 1; 0i32 });
            v.sort_by_cached_key(|_| { cached += 1; cached });
            print!("z{n}:{calls}:{cached}:");
        }
        println!();
    }

    // Exact call logs for lengths 0..=20 across all sort_by* methods.
    let mut seed = 12345u64;
    for n in [0usize, 1, 2, 3, 5, 10, 17, 20] {
        let base: Vec<i32> = (0..n).map(|_| (next_u32(&mut seed) % 10) as i32).collect();
        let mut log = String::new();
        let mut v = base.clone();
        v.sort_by(|a, b| { log.push_str(&format!("{a},{b};")); a.cmp(b) });
        println!("sb{n}:{log}");
        log.clear();
        let mut v = base.clone();
        v.sort_by_key(|x| { log.push_str(&format!("{x},")); *x });
        println!("sbk{n}:{log}");
        log.clear();
        let mut v = base.clone();
        v.sort_unstable_by(|a, b| { log.push_str(&format!("{a},{b};")); a.cmp(b) });
        println!("sub{n}:{log}");
        log.clear();
        let mut v = base.clone();
        v.sort_unstable_by_key(|x| { log.push_str(&format!("{x},")); *x });
        println!("subk{n}:{log}");
        log.clear();
        let mut v = base.clone();
        v.sort_by_cached_key(|x| { log.push_str(&format!("{x},")); *x });
        println!("sbck{n}:{log}");
    }

    // Sorted & strictly reversed inputs above length 20: exact comparison counts.
    for n in [21usize, 50, 100] {
        for rev in [false, true] {
            let mut v: Vec<i32> = if rev { (0..n).map(|i| (n - i) as i32).collect() } else { (0..n).map(|i| i as i32).collect() };
            let mut cnt = 0usize;
            v.sort_by(|a, b| { cnt += 1; a.cmp(b) });
            println!("mono_{n}_{rev}:{cnt}:{}:{}", v[0], v[n - 1]);
        }
    }

    // Custom Ord with Drop: zero drops during sort, exact cmp log on 0..=20.
    let log = RefCell::new(String::new());
    struct LogOrd<'a>(i32, &'a RefCell<String>);
    impl PartialEq for LogOrd<'_> { fn eq(&self, o: &Self) -> bool { self.0 == o.0 } }
    impl Eq for LogOrd<'_> {}
    impl PartialOrd for LogOrd<'_> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
    impl Ord for LogOrd<'_> {
        fn cmp(&self, o: &Self) -> Ordering {
            self.1.borrow_mut().push_str(&format!("{},{};", self.0, o.0));
            self.0.cmp(&o.0)
        }
    }
    let mut v: Vec<LogOrd> = [4, 1, 3, 2, 1].iter().map(|&x| LogOrd(x, &log)).collect();
    v.sort();
    println!("ord:{}", log.borrow());
}
