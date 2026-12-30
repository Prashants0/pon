// The end of the program does not wait for a thread that keeps stdout, and leaves what that thread has not finished.
use std::io::Write;
fn main() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = std::io::stdout().lock();
        writeln!(out, "locked").unwrap();
        write!(out, "part").unwrap();
        tx.send(()).unwrap();
        loop { std::thread::sleep(std::time::Duration::from_secs(1)) }
    });
    rx.recv().unwrap();
}
