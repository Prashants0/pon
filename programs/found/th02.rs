// Lines printed by several threads never mix, also with what a `fmt` prints itself. main only reports whether that is so.
use std::fmt;
use std::process::Command;
struct P(i32);
impl fmt::Display for P { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { println!("[{}", self.0); write!(f, "{}]", self.0) } }
fn main() {
    if std::env::args().len() > 1 {
        let hs: Vec<_> = (0..6).map(|t| std::thread::spawn(move || for i in 0..200 {
            if t < 3 { println!("{}", P(t)) } else { println!("t{t} {i} {:.1} {} {}", 1.5, 2.5f32, "text") }
        })).collect();
        for h in hs { h.join().unwrap() }
        return;
    }
    let me = std::env::current_exe().unwrap();
    for _ in 0..20 {
        let out = Command::new(&me).arg("x").output().unwrap().stdout;
        let text = String::from_utf8(out).unwrap();
        let mut open = None;
        let (mut lines, mut bad) = (0, 0);
        for l in text.lines() {
            lines += 1;
            if let Some(o) = open.take() { if l != format!("{o}]") { bad += 1 } }
            else if let Some(o) = l.strip_prefix('[') { open = Some(o.to_string()) }
            else if !(l.starts_with('t') && l.ends_with(" 1.5 2.5 text")) { bad += 1 }
        }
        if lines != 1800 || bad != 0 { println!("{lines} lines, {bad} bad") }
    }
    println!("done");
}
