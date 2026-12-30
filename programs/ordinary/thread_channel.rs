use std::sync::mpsc::sync_channel;
use std::time::Duration;
use std::thread;
fn main(){
    let (tx,rx) = sync_channel(0);
    println!("{:?}",tx.try_send(3));
    println!("{:?}",rx.recv_timeout(Duration::from_millis(2)));
    let h = thread::spawn(move || {for n in 0..100 { tx.send(n).unwrap(); }});
    let mut sum = 0;
    for _ in 0..100 {sum += rx.recv().unwrap();}
    h.join().unwrap();
    println!("{} {:?}",sum,rx.try_recv());
    let (a,b) = sync_channel(1);
    a.send(9).unwrap();
    println!("{:?} {:?} {:?}",a.try_send(0),b.recv(),a.try_send(2));
    drop(b);
    println!("{:?}",a.try_send(1));
}
