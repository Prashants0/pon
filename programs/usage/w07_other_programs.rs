// Starts itself in many ways: arguments, variables, folders, pipes and how a program ends.
use std::env;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio, exit};

const WINDOWS: bool = std::path::MAIN_SEPARATOR == '\\';
fn child(args: &[String]) {
    match args[0].as_str() {
        "args" => for a in &args[1..] { println!("{a:?}") },
        "vars" => {
            for v in ["TOVI_A", "TOVI_B", "TOVI_C", "tovi_a"] { println!("{v} {:?}", env::var(v)) }
            println!("{}", env::vars().filter(|v| v.0.starts_with("TOVI_")).count());
        }
        "spelling" => {
            let mut all: Vec<_> = env::vars().filter(|v| v.0.eq_ignore_ascii_case("ToviName")).collect();
            all.sort();
            println!("{all:?}");
        }
        "again" => { Command::new(env::current_exe().unwrap()).arg("spelling").env("TOVINAME", "3").status().unwrap(); }
        "folder" => println!("{:?}", env::current_dir().unwrap().file_name()),
        "much" => for i in 0..20000 { println!("out {i}"); eprintln!("err {i}") },
        "copy" => for l in io::stdin().lock().lines() { println!("<{}>", l.unwrap()) },
        "end" => exit(args[1].parse().unwrap()),
        "panic" => panic!("on purpose"),
        "wait" => { let mut s = String::new(); io::stdin().read_line(&mut s).unwrap(); }
        _ => unreachable!(),
    }
}

fn show(what: &str, r: io::Result<ExitStatus>) {
    match r {
        Ok(s) => println!("{what}: {} {:?} {s} {s:?}", s.success(), s.code()),
        Err(e) => println!("{what}: {:?} {:?} {e}", e.kind(), e.raw_os_error()),
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if !args.is_empty() { return child(&args) }
    let me = env::current_exe().unwrap();
    let me = || Command::new(&me);

    let hard = ["", " ", "a b", "a\tb", "\"", "\\", "\\\\", "a\\", "a b\\", "a\\\"b", "\\\\\"", "a b\\\\", "%PATH%", "^&|<>", "'", "ä 漢 😀", "-x=\"1 2\"", "*", "?.txt"];
    let o = me().arg("args").args(hard).output().unwrap();
    print!("{}", String::from_utf8(o.stdout).unwrap());
    println!("{:?}", Command::new("a b").args(hard));

    let mut c = me();
    c.arg("vars").env("TOVI_B", "2").env("TOVI_A", "ä b").env("TOVI_C", "").env_remove("TOVI_C");
    print!("{}", String::from_utf8(c.output().unwrap().stdout).unwrap());
    if WINDOWS { c.env_clear().env("SystemRoot", env::var("SystemRoot").unwrap_or_default()); } else { c.env_clear(); }
    c.env("TOVI_C", "3");
    print!("{}", String::from_utf8(c.output().unwrap().stdout).unwrap());

    // On Windows these are all the same name, which stays as it was written first.
    for (how, remove, clear) in [("spelling", false, false), ("spelling", true, false), ("spelling", true, true), ("again", false, false)] {
        let mut c = me();
        if clear { c.env_clear().env("SystemRoot", env::var("SystemRoot").unwrap_or_default()); }
        c.arg(how).env("ToviName", "1");
        if remove { c.env_remove("toviname"); }
        if how == "spelling" { c.env("TOVINAME", "2"); }
        println!("{:?}", String::from_utf8(c.output().unwrap().stdout));
    }
    let root = env::temp_dir().join(format!("tovi_other_{}", std::process::id()));
    fs::create_dir_all(root.join("a folder")).unwrap();
    print!("{}", String::from_utf8(me().arg("folder").current_dir(root.join("a folder")).output().unwrap().stdout).unwrap());
    show("no folder", me().arg("folder").current_dir(root.join("none")).status());

    let o = me().arg("much").output().unwrap();
    println!("{} {} {}", o.status, o.stdout.len(), o.stderr.len());
    let c = me().arg("much").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let o = c.wait_with_output().unwrap();
    println!("{} {} {}", o.status, o.stdout.len(), o.stderr.len());

    let mut c = me().arg("copy").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    println!("{}", c.id() > 0);
    c.stdin.take().unwrap().write_all("eins\nzwei ä".as_bytes()).unwrap();
    let mut s = String::new();
    c.stdout.take().unwrap().read_to_string(&mut s).unwrap();
    print!("{s}");
    show("copied", c.wait());

    // Through two programs, and with files at both ends
    let mut a = me().args(["args", "eins", "zwei"]).stdout(Stdio::piped()).spawn().unwrap();
    let o = me().arg("copy").stdin(a.stdout.take().unwrap()).output().unwrap();
    print!("{}", String::from_utf8(o.stdout).unwrap());
    show("first", a.wait());
    fs::write(root.join("in"), "x\ny\n").unwrap();
    let r = me().arg("copy").stdin(fs::File::open(root.join("in")).unwrap()).stdout(fs::File::create(root.join("out")).unwrap()).status();
    show("files", r);
    println!("{:?}", fs::read_to_string(root.join("out")));
    println!("{:?}", me().arg("copy").output().unwrap());

    for n in ["0", "1", "7", "255"] { show(n, me().args(["end", n]).status()) }
    if WINDOWS { for n in ["256", "-1", "-1073741819"] { show(n, me().args(["end", n]).status()) } }
    show("panic", me().arg("panic").stderr(Stdio::null()).status());
    let mut c = me().arg("wait").stdin(Stdio::piped()).spawn().unwrap();
    println!("{:?}", c.try_wait().unwrap());
    println!("{:?}", c.kill());
    show("killed", c.wait());
    println!("{:?} {:?}", c.kill(), c.try_wait().unwrap().map(|s| s.success()));
    let mut c = me().args(["end", "3"]).spawn().unwrap();
    while c.try_wait().unwrap().is_none() {}
    println!("{:?}", c.kill());
    show("ended", c.wait());

    show("none", Command::new("tovi-no-such-program").status());
    show("none", Command::new(root.join("none")).status());
    show("none", Command::new(root.join("none.exe")).status());
    show("no file", Command::new(root.join("in")).status().map_err(|e| if WINDOWS { e } else { io::Error::other("no program") }));
    show("folder", Command::new(root.join("a folder")).status());
    println!("{}", Command::new("").status().is_err());
    if WINDOWS {
        // Scripts go through cmd.exe, and names of commands are looked for in PATH.
        fs::write(root.join("a script.bat"), "@echo off\r\necho [%~1] [%~2] [%3]\r\nexit /b 5\r\n").unwrap();
        for args in [&["a b", "c", "d"][..], &["%PATH%", "x&y", "^"], &["", "a\\", "\"q\""], &["ä", "(", "!x!"]] {
            match Command::new(root.join("a script.bat")).args(args).output() {
                Ok(o) => println!("{} {:?}", o.status, String::from_utf8_lossy(&o.stdout)),
                Err(e) => println!("{e:?}"),
            }
        }
        for a in ["a\rb", "a\nb", "a\tb"] { println!("{:?}", Command::new(root.join("a script.bat")).arg(a).output().map(|o| o.stdout).map_err(|e| e.to_string())); }
        println!("{:?}", Command::new("cmd").args(["/c", "echo hi"]).output());
        // Two kinds of links: to a file and to a folder
        fs::write(root.join("real"), "x").unwrap();
        for how in [&["link", "real"][..], &["/J", "junction", "a folder"], &["/D", "folderlink", "a folder"]] {
            println!("{}", Command::new("cmd").args(["/c", "mklink"]).args(how).current_dir(&root).output().unwrap().status);
        }
        let kinds: Vec<_> = ["link", "junction", "folderlink", "real", "a folder"].iter().map(|n| fs::symlink_metadata(root.join(n)).unwrap().file_type()).collect();
        for a in &kinds { println!("{a:?} {:?}", kinds.iter().map(|b| a == b).collect::<Vec<_>>()); }
        let mut list: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap()).filter(|e| e.file_name() != "a script.bat").collect();
        list.sort_by_key(|e| e.file_name());
        for e in &list { println!("{:?} {:?} {}", e.file_name(), e.file_type().unwrap(), e.metadata().unwrap().file_type() == kinds[1]); }
        println!("{:?}", Command::new("CMD.exe").args(["/d", "/c", "exit 9"]).status());
        println!("{:?}", Command::new("x").env("PATH", &root).status().map_err(|e| e.kind()));
        fs::copy(env::current_exe().unwrap(), root.join("x.exe")).unwrap();
        println!("{:?}", Command::new("x").env("PATH", &root).args(["end", "4"]).status());
        println!("{:?}", Command::new(root.join("x")).args(["end", "5"]).status());
    }
    fs::remove_dir_all(&root).unwrap();
    println!("{}", Path::new(&root).exists());
}
