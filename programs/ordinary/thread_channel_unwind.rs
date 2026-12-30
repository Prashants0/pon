use std::panic::catch_unwind;
use std::sync::mpsc::channel;
fn main() {
    let (tx, rx) = channel();
    let n = catch_unwind(|| {
        tx.send(17).unwrap();
        rx.recv().unwrap()
    });
    println!("{:?}", n);
}
