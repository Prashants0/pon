use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::process::Command;
fn main() {
    // many entries, deep trees, odd names
    fs::create_dir("many").unwrap(); for i in 0..6000 { File::create(format!("many/file-with-a-longer-name-{i}")).unwrap(); }
    let mut n = 0; for e in fs::read_dir("many").unwrap() { let e = e.unwrap(); assert!(e.path().is_file()); n += 1; } println!("{n}");
    fs::remove_dir_all("many").unwrap();
    let mut p = std::path::PathBuf::from("deep"); for _ in 0..900 { p.push("abc"); } println!("{:?}", fs::create_dir_all(&p)); fs::write(p.join("x"), "1").unwrap(); println!("{:?}", fs::remove_dir_all("deep")); println!("{}", std::path::Path::new("deep").exists());
    Command::new("bash").arg("-c").arg("mkdir odd; cd odd; touch $'a\\xff\\xfeb' $'nl\\nx' ' sp ' '-n' $'\\xe2\\x82\\xac' $'\\xf0\\x9f\\x98' '...' ").status().unwrap();
    let mut v: Vec<_> = fs::read_dir("odd").unwrap().map(|e| e.unwrap()).collect(); v.sort_by_key(|e| e.file_name());
    for e in &v { println!("{:?} | {} | {:?} | {:?} | {}", e.file_name(), e.file_name().to_string_lossy(), e.path(), e.file_name().into_string().is_ok(), e.path().display()); fs::write(e.path(), "z").unwrap(); println!("{}", fs::read(e.path()).unwrap().len()); }
    fs::remove_dir_all("odd").unwrap();
    // big buffered writes and reads
    { let mut w = BufWriter::new(File::create("big").unwrap()); for i in 0..200000u32 { writeln!(w, "line {i} {}", i * 7).unwrap(); } w.flush().unwrap(); }
    let r = BufReader::new(File::open("big").unwrap()); let mut s = 0usize; let mut c = 0; for l in r.lines() { s += l.unwrap().len(); c += 1; } println!("{s} {c}");
    let mut f = OpenOptions::new().read(true).append(true).open("big").unwrap(); f.write_all(b"end\n").unwrap();
    let mut t = String::new(); f.read_to_string(&mut t).unwrap(); println!("{}", t.ends_with("end\n"));
    fs::write("huge", vec![7u8; 30_000_000]).unwrap(); println!("{}", fs::copy("huge", "huge2").unwrap()); println!("{}", fs::read("huge2").unwrap() == fs::read("huge").unwrap());
}
