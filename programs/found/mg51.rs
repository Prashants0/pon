// What a panic carries was a `String` where Rust has a `&'static str`, and the
// other way round, for the panics of the library.
use std::fmt;
use std::panic::catch_unwind;

struct Bad;

impl fmt::Display for Bad {
    fn fmt(&self, _: &mut fmt::Formatter) -> fmt::Result { Err(fmt::Error) }
}

fn say(name: &str, f: fn()) {
    let e = catch_unwind(f).unwrap_err();
    println!("{name}: {}", if e.is::<String>() { "String" } else if e.is::<&str>() { "&str" } else { "?" });
}

fn main() {
    say("format!", || { let s = format!("{Bad}"); println!("{s}"); });
    say("println!", || println!("{Bad}"));
    say("eprint!", || eprint!("{:>4}", Bad));
    say("to_string", || drop(Bad.to_string()));
    say("deque", || { let v = std::collections::VecDeque::from([1]); println!("{}", v[v.len()]); });
    say("windows", || println!("{}", [1, 2].windows(std::hint::black_box(0)).count()));
    say("chunks", || println!("{}", [1, 2].chunks(std::hint::black_box(0)).count()));
    say("capacity", || { let v = Vec::<i32>::with_capacity(usize::MAX); println!("{}", v.len()); });
    say("unwrap", || { let n: Option<i32> = None; println!("{}", n.unwrap()); });
    say("index", || { let v = vec![1]; println!("{}", v[v.len()]); });
    say("text", || panic!("text"));
    say("number", || panic!("{}", std::hint::black_box(4)));
}
