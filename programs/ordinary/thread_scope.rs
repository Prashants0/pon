use std::thread;
fn work<'s, 'a: 's>(s: &'s thread::Scope<'s, '_>, v: &'a Vec<i32>) {
    s.spawn(move || v.len());
}
fn main() {
    let data = vec![1, 2, 3];
    let mut n = 4;
    thread::scope(|s| {
        work(s, &data);
        for _ in 0..2 {
            s.spawn(|| data.len());
        }
        s.spawn(|| n += 1);
    });
    println!("{}", n);
}
