use std::sync::*;
use std::sync::atomic::*;
use std::thread;
fn main() {
    let l = Arc::new(RwLock::new((0u64, 0u64)));
    let hs: Vec<_> = (0..8).map(|k| { let l = l.clone(); thread::spawn(move || { let mut seen = 0; for i in 0..3000 { if (i + k) % 5 == 0 { let mut g = l.write().unwrap(); g.0 += 1; g.1 += 2; } else { let g = l.read().unwrap(); assert_eq!(g.0 * 2, g.1); assert!(g.0 >= seen); seen = g.0; } } }) }).collect();
    for h in hs { h.join().unwrap(); }
    println!("{:?}", *l.read().unwrap());
    let b = Arc::new(Barrier::new(8)); let leaders = Arc::new(AtomicUsize::new(0)); let step = Arc::new(AtomicUsize::new(0));
    let hs: Vec<_> = (0..8).map(|_| { let (b, l, s) = (b.clone(), leaders.clone(), step.clone()); thread::spawn(move || for r in 0..1500 { s.fetch_add(1, Ordering::SeqCst); if b.wait().is_leader() { l.fetch_add(1, Ordering::SeqCst); } assert!(s.load(Ordering::SeqCst) >= (r + 1) * 8); b.wait(); }) }).collect();
    for h in hs { h.join().unwrap(); }
    println!("{} {}", leaders.load(Ordering::SeqCst), step.load(Ordering::SeqCst));
    let mut times = 0;
    for r in 0..150u32 {
        let o = Arc::new((Once::new(), OnceLock::<String>::new(), LazyLock::new(|| vec![7u8; 100]), AtomicU32::new(0)));
        let hs: Vec<_> = (0..6).map(|i| { let o = o.clone(); thread::spawn(move || { o.0.call_once(|| { o.3.fetch_add(1, Ordering::Relaxed); }); let a = o.1.get_or_init(|| { o.3.fetch_add(100, Ordering::Relaxed); format!("{r}") }).clone(); (a, o.2.len() + i - i) }) }).collect();
        for h in hs { assert_eq!(h.join().unwrap(), (format!("{r}"), 100)); }
        times += o.3.load(Ordering::Relaxed);
    }
    println!("once {times}");
    let main = thread::current(); let turn = Arc::new(AtomicU32::new(0)); let t2 = turn.clone();
    let h = thread::spawn(move || for i in 0..20000u32 { while t2.load(Ordering::Acquire) != 2 * i + 1 { thread::park(); } t2.store(2 * i + 2, Ordering::Release); main.unpark(); });
    for i in 0..20000u32 { turn.store(2 * i + 1, Ordering::Release); h.thread().unpark(); while turn.load(Ordering::Acquire) != 2 * i + 2 { thread::park(); } }
    h.join().unwrap(); println!("park {}", turn.load(Ordering::Relaxed));
    let mut n = 0u64; for i in 0..3000u64 { n += thread::spawn(move || i).join().unwrap(); } println!("{n}");
    let hs: Vec<_> = (0..1000u64).map(|i| thread::spawn(move || { let v: Vec<u64> = (0..i).collect(); v.iter().sum::<u64>() })).collect();
    println!("{}", hs.into_iter().map(|h| h.join().unwrap()).sum::<u64>());
}
