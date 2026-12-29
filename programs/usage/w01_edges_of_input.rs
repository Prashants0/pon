// Input and output at the edges of buffers: long lines, a last line without a line feed, text without one.
use std::io::{self, BufRead, Read, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    println!("{} arguments", args.len());
    for a in &args {
        println!("{a:?} has {} bytes", a.len());
    }
    let stdin = io::stdin();
    let mut first = String::new();
    println!("first line: {} bytes", stdin.lock().read_line(&mut first).unwrap());
    println!("{first:?}");
    let (mut longest, mut count) = (0, 0);
    let mut kept = Vec::new();
    for line in stdin.lock().lines().take(6) {
        let line = line.unwrap();
        longest = longest.max(line.len());
        count += 1;
        kept.push(line);
    }
    println!("{count} lines, the longest has {longest} bytes");
    let mut rest = String::new();
    let n = stdin.lock().read_to_string(&mut rest).unwrap();
    println!("the rest: {n} bytes, ends with {:?}", rest.chars().last());
    println!("after the end: {}", stdin.lock().read_line(&mut rest).unwrap());

    let out = io::stdout();
    let mut out = out.lock();
    for k in [4095usize, 4096, 4097, 9000] {
        let text = "x".repeat(k);
        out.write_all(text.as_bytes()).unwrap();
        out.write_all(b"|").unwrap();
        writeln!(out, "{k}\n{}", &text[..k % 7]).unwrap();
    }
    for line in &kept {
        write!(out, "{}", line).unwrap();
    }
    write!(out, "\r\n no line feed at the end, \u{e9}\u{4e16}\u{1f600}").unwrap();
    out.flush().unwrap();
    print!(", and what waits goes out before the end");
    std::process::exit(if args.len() == 7 { 41 } else { 1 });
}
