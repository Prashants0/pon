use std::thread;
use std::time::Duration;
fn start<'s, 'a>(s: &'s thread::Scope<'s, '_>, v: &'a Vec<String>) {
    s.spawn(move || { thread::sleep(Duration::from_millis(50)); println!("{v:?}"); });
}
fn main() {
    thread::scope(|s| {
        let v = vec!["first".to_string(), "second".to_string()];
        start(s, &v);
        drop(v);
        let w = vec!["other text".to_string(); 3];
        println!("{}", w.len());
    });
}
