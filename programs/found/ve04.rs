// ve04: memory that is never given back: every thread leaves 144 bytes (its Thread and its packet), every channel 96 bytes.
// rustc: 0 leaks (leaks --atExit -- PROGRAM). Pon 2886f5ee and 9d42cdb9, debug and release: 300 leaks for 24000 bytes.
// Same cause as ve01: JoinHandle, Sender and Receiver have a `drop` of their own in threads.pon and their fields are not dropped after it.
fn main() {
    for i in 0..100 { std::thread::spawn(move || i).join().unwrap(); }
    for i in 0..100 { let (tx, rx) = std::sync::mpsc::channel(); tx.send(i).unwrap(); assert!(rx.recv() == Ok(i)); }
}
