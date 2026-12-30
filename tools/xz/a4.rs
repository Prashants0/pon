// channels
use std::sync::mpsc::*; use std::sync::*; use std::thread; use std::time::*;
struct D(u32); impl Drop for D { fn drop(&mut self) { println!("drop {}", self.0) } }
fn ms(n: u64) -> Duration { Duration::from_millis(n) }
fn main() {
    let (s, r) = sync_channel::<u32>(0); println!("{:?} {:?}", s.try_send(1), r.try_recv());
    let s2 = s.clone(); let h = thread::spawn(move || { for i in 0..5 { s2.send(i).unwrap(); } }); println!("{:?}", (0..5).map(|_| r.recv().unwrap()).collect::<Vec<_>>()); h.join().unwrap();
    println!("{:?}", r.recv_timeout(ms(10))); let h = thread::spawn(move || s.send(9)); thread::sleep(ms(30)); drop(r); println!("{:?}", h.join().unwrap());
    let (s, r) = sync_channel::<u32>(0); let h = thread::spawn(move || r.recv()); let t = Instant::now(); let mut n = 0; while let Err(e) = s.try_send(3) { n += 1; if t.elapsed() > ms(5000) { println!("never {e:?}"); break } thread::yield_now() } let _ = n; println!("{:?}", h.join().unwrap());
    let (s, r) = sync_channel::<D>(2); s.send(D(1)).unwrap(); s.send(D(2)).unwrap(); println!("{:?} {}", s.try_send(D(3)), s.try_send(D(4)).unwrap_err()); drop(r.recv()); s.try_send(D(5)).unwrap(); println!("full"); drop(r); println!("gone"); match s.try_send(D(6)) { Err(TrySendError::Disconnected(d)) => println!("back {}", d.0), _ => println!("?") } println!("{:?} {}", s.send(D(7)), s.send(D(8)).unwrap_err());
    let (s, r) = channel::<D>(); s.send(D(11)).unwrap(); let s3 = s.clone(); drop(s); s3.send(D(12)).unwrap(); drop(s3); for d in &r { println!("got {}", d.0) } println!("{:?} {:?} {:?}", r.recv().map(|_| ()), r.try_recv().map(|_| ()), r.recv_timeout(ms(1)).map(|_| ()));
    let (s, r) = channel::<i32>(); let h = thread::spawn(move || (r.recv(), r.recv())); thread::sleep(ms(20)); s.send(1).unwrap(); thread::sleep(ms(20)); drop(s); println!("{:?}", h.join().unwrap());
    let (s, r) = channel::<i32>(); let h = thread::spawn(move || r.recv_timeout(ms(60000))); thread::sleep(ms(20)); let s4 = s.clone(); drop(s); thread::sleep(ms(20)); drop(s4); println!("{:?}", h.join().unwrap());
    let (s, r) = channel::<i32>(); let h = thread::spawn(move || { let _s = s; panic!("sender dies") }); println!("{:?}", r.recv()); println!("{}", h.join().is_err());
    let (s, r) = sync_channel::<i32>(1); s.send(1).unwrap(); let h = thread::spawn(move || s.send(2)); thread::sleep(ms(20)); let h2 = thread::spawn(move || { let _r = r; panic!("receiver dies") }); println!("{:?} {}", h.join().unwrap(), h2.join().is_err());
    for bound in [0usize, 1, 3, 100] { let (s, r) = sync_channel::<u64>(bound); let hs: Vec<_> = (0..6u64).map(|k| { let s = s.clone(); thread::spawn(move || for i in 0..500 { s.send(k * 1000 + i).unwrap() }) }).collect(); drop(s); let mut last = [None; 6]; let mut sum = 0; let mut ok = true; for x in r { let k = (x / 1000) as usize; ok &= last[k].is_none_or(|l| l < x); last[k] = Some(x); sum += x; } for h in hs { h.join().unwrap() } println!("{bound} {sum} {ok}"); }
    let (s, r) = channel(); let r = Arc::new(Mutex::new(r)); let hs: Vec<_> = (0..5).map(|_| { let r = r.clone(); thread::spawn(move || { let mut n = 0u64; loop { let x = r.lock().unwrap().recv(); match x { Ok(v) => n += v, Err(_) => return n } } }) }).collect(); for i in 0..5000u64 { s.send(i).unwrap() } drop(s); println!("{}", hs.into_iter().map(|h| h.join().unwrap()).sum::<u64>());
    let (s, r) = channel::<i32>(); s.send(1).unwrap(); s.send(2).unwrap(); println!("{:?} {:?}", r.try_iter().collect::<Vec<_>>(), (s, r)); 
    let (s, r) = sync_channel::<String>(5); s.send("a".into()).unwrap(); drop(s); println!("{:?}", r.into_iter().collect::<Vec<_>>());
    let e: Box<dyn std::error::Error> = Box::new(RecvError); println!("{e} {} {} {}", TryRecvError::Empty, RecvTimeoutError::Timeout, SendError(3)); println!("{:?} {:?}", TrySendError::from(SendError(1)), RecvTimeoutError::from(RecvError));
}
