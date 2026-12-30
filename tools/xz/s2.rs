use std::sync::mpsc::*;
use std::thread;
use std::time::Duration;
fn run(bound: usize, kind: u8) -> (u64, u64) {
    let (tx, rx) = sync_channel::<(u64, String)>(bound);
    let mut all = Vec::new();
    for k in 0..6u64 { let tx = tx.clone(); all.push(thread::spawn(move || for i in 0..700u64 {
        let v = k * 1000 + i;
        if i % 3 == 0 { let mut m = (v, format!("{v}")); loop { match tx.try_send(m) { Ok(()) => break, Err(TrySendError::Full(b)) => { m = b; thread::yield_now() } Err(e) => panic!("{e}") } } }
        else { tx.send((v, format!("{v}"))).unwrap() }
    })); }
    drop(tx);
    let mut last = [0u64; 6]; let mut out = (0u64, 0u64);
    loop {
        let got = match kind {
            0 => match rx.recv() { Ok(x) => x, Err(_) => break },
            1 => match rx.recv_timeout(Duration::from_micros(50)) { Ok(x) => x, Err(RecvTimeoutError::Timeout) => continue, Err(_) => break },
            _ => match rx.try_recv() { Ok(x) => x, Err(TryRecvError::Empty) => { match rx.recv_timeout(Duration::from_millis(1)) { Ok(x) => x, Err(RecvTimeoutError::Timeout) => continue, Err(_) => break } } Err(_) => break },
        };
        assert_eq!(got.0.to_string(), got.1);
        let k = (got.0 / 1000) as usize; assert!(got.0 % 1000 + 1 > last[k], "order"); last[k] = got.0 % 1000 + 1;
        out.0 += got.0; out.1 += 1;
    }
    for a in all { a.join().unwrap(); }
    out
}
fn main() {
    for bound in [0, 1, 2, 17] { for kind in 0..3 { println!("{bound} {kind} {:?}", run(bound, kind)); } }
    // ends while others wait
    for bound in [0usize, 1] {
        let (tx, rx) = sync_channel::<String>(bound);
        let hs: Vec<_> = (0..8).map(|i| { let tx = tx.clone(); thread::spawn(move || { let mut n = 0; loop { match tx.send(format!("m{i}")) { Ok(()) => n += 1, Err(SendError(s)) => { assert_eq!(s, format!("m{i}")); return n } } } }) }).collect();
        let mut n = 0; for _ in 0..500 { rx.recv().unwrap(); n += 1; }
        thread::sleep(Duration::from_millis(5)); drop(rx);
        let sent: usize = hs.into_iter().map(|h| h.join().unwrap()).sum();
        println!("ended {} {}", n, sent >= 500 && sent <= 500 + bound);
    }
    let (tx, rx) = channel::<u8>(); let h = thread::spawn(move || rx.recv()); thread::sleep(Duration::from_millis(5)); drop(tx); println!("{:?}", h.join().unwrap());
}
