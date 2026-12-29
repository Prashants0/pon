use std::io::{self, BufRead, Read, Write};
fn main() {
    let a: Vec<String> = std::env::args().collect(); let k: u32 = a.get(1).map_or(0, |x| x.parse().unwrap());
    let e = |r: io::Result<usize>| match r { Ok(n) => eprintln!("ok {n}"), Err(e) => eprintln!("{:?} {e}", e.kind()) };
    match k {
        0 => { let mut s = String::new(); let r = io::stdin().read_line(&mut s); eprintln!("{s:?}"); e(r); }
        1 => { let mut v = vec![]; let r = io::stdin().lock().read_to_end(&mut v); eprintln!("{}", v.len()); e(r); }
        2 => { let mut s = String::new(); let r = io::stdin().read_to_string(&mut s); eprintln!("{}", s.len()); e(r); }
        3 => { println!("one line"); eprintln!("after"); }
        4 => { print!("no line end"); eprintln!("after"); }
        5 => { for i in 0..3000 { println!("many lines {i}"); } eprintln!("after"); }
        6 => { print!("{}", "x".repeat(100000)); e(io::stdout().flush().map(|_| 0)); }
        7 => { e(io::stdout().write(b"abc\n")); e(io::stdout().write(b"abc")); e(io::stdout().flush().map(|_| 0)); e(io::stdout().write_all(b"q").map(|_| 0)); }
        8 => { let mut n = 0; for l in io::stdin().lock().lines() { match l { Ok(l) => n += l.len(), Err(x) => { eprintln!("{x:?}"); break; } } } println!("{n}"); }
        9 => { eprint!("to stderr"); println!("then stdout"); }
        10 => { println!("before"); let o = std::process::Command::new("sh").arg("-c").arg("echo child; ls -l /proc/self/fd | wc -l").status(); println!("{o:?}"); }
        11 => { let f = std::fs::File::open("/etc/passwd").unwrap(); println!("{:?}", f.metadata().unwrap().is_file()); print!("x"); std::process::exit(3); }
        12 => { print!("pending"); panic!("stop {}", 1); }
        13 => { print!("pending"); let v: Vec<i32> = vec![]; println!("{}", v[a.len()]); }
        14 => { print!("pending"); std::process::abort(); }
        15 => { let mut s = String::new(); while io::stdin().read_line(&mut s).unwrap() > 0 { print!("<{}>", s.trim_end()); s.clear(); io::stdout().flush().unwrap(); } println!("end"); }
        16 => { let mut b = [0u8; 10]; loop { match io::stdin().read(&mut b) { Ok(0) => break, Ok(n) => println!("{:?}", &b[..n]), Err(x) => { println!("{x:?}"); break; } } } }
        17 => { let o = io::stdout(); let mut o = o.lock(); for i in 0..2000 { writeln!(o, "{i:0>200}").unwrap(); } }
        18 => { let mut s = String::new(); io::stdin().read_line(&mut s).unwrap(); let c = std::process::Command::new("cat").output().unwrap(); println!("{s:?} {:?}", String::from_utf8_lossy(&c.stdout)); }
        19 => { std::fs::write("made", "content").unwrap(); println!("{}", std::fs::read_to_string("made").unwrap()); eprintln!("{}", std::fs::read_to_string("made").unwrap()); let f = std::fs::File::create("fd").unwrap(); println!("stray"); eprintln!("stray2"); drop(f); eprintln!("{:?}", std::fs::read_to_string("fd").unwrap()); }
        _ => {}
    }
}
