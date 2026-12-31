//! The form of programs for Windows, looked at on any computer. `tools/windows.py` runs them on Windows.
use std::process::Command;

fn u16_at(b: &[u8], at: usize) -> usize { u16::from_le_bytes(b[at..at + 2].try_into().unwrap()) as usize }
fn u32_at(b: &[u8], at: usize) -> usize { u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize }

const SOURCE: &str = r#"
static NAMES: [&str; 3] = ["one", "two", "three"];
fn main() {
    let n = std::env::args().count();
    println!("{} {:.3} {} {}", NAMES[n], 1.5f64.sin(), i64::MIN, n as f64 / 3.0);
    if n == 2 { eprintln!("two"); std::process::exit(7); }
}
"#;

#[test]
fn form_of_an_executable() {
    let dir = std::env::temp_dir().join(format!("tovi-windows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.rs"), SOURCE).unwrap();
    for mode in ["debug", "release"] {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tovi"));
        c.current_dir(&dir).args(["build", "--no-daemon", "--target", "x86_64-pc-windows-msvc", "main.rs", "-o", mode]);
        if mode == "release" { c.arg("--release"); }
        let out = c.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let b = std::fs::read(dir.join(mode)).unwrap();
        assert_eq!(&b[..2], b"MZ");
        let pe = u32_at(&b, 0x3C);
        assert_eq!((&b[pe..pe + 4], u16_at(&b, pe + 4), u16_at(&b, pe + 24)), (&b"PE\0\0"[..], 0x8664, 0x20B));
        // (address, size in memory, place in the file, size there, flags)
        let sections: Vec<[usize; 5]> = (0..u16_at(&b, pe + 6)).map(|k| {
            let s = pe + 24 + u16_at(&b, pe + 20) + 40 * k;
            [u32_at(&b, s + 12), u32_at(&b, s + 8), u32_at(&b, s + 20), u32_at(&b, s + 16), u32_at(&b, s + 36)]
        }).collect();
        let mut end = 0x1000;
        for s in &sections {
            assert_eq!(s[0], end, "sections follow each other");
            assert!(s[2] % 512 == 0 && s[3] % 512 == 0 && s[2] + s[3] <= b.len());
            assert_ne!(s[4] >> 28 & 0xA, 0xA, "nothing can be written and run");
            end = (s[0] + s[1]).next_multiple_of(0x1000);
        }
        assert_eq!(u32_at(&b, pe + 24 + 56), end, "size of the image");
        let entry = u32_at(&b, pe + 24 + 16);
        assert!(sections[0][4] & 0x2000_0000 != 0 && (sections[0][0]..sections[0][0] + sections[0][1]).contains(&entry));
        // Libraries and what is wanted from them
        let place = |at: usize| { let s = sections.iter().find(|s| (s[0]..s[0] + s[3]).contains(&at)).unwrap(); at - s[0] + s[2] };
        let text = |at: usize| { let t = &b[place(at)..]; String::from_utf8(t[..t.iter().position(|&c| c == 0).unwrap()].to_vec()).unwrap() };
        let mut libraries = vec![];
        let mut at = place(u32_at(&b, pe + 24 + 112 + 8));
        while u32_at(&b, at + 12) != 0 {
            let (names, addresses) = (place(u32_at(&b, at)), place(u32_at(&b, at + 16)));
            let mut n = 0;
            while u32_at(&b, names + 8 * n) != 0 {
                assert_eq!(b[names + 8 * n..][..8], b[addresses + 8 * n..][..8]);
                assert!(!text(u32_at(&b, names + 8 * n) + 2).is_empty());
                n += 1;
            }
            assert!(n > 0);
            libraries.push(text(u32_at(&b, at + 12)));
            at += 20;
        }
        assert_eq!(libraries, ["kernel32.dll", "ucrtbase.dll"]);
        // Frames of functions: in order, each with the way back to who called it.
        let (table, size) = (place(u32_at(&b, pe + 24 + 112 + 24)), u32_at(&b, pe + 24 + 112 + 28));
        let mut before = 0;
        let mut found = false;
        // Numbers that are none are written in code without a frame, between parts that have one.
        let nan = b.windows(10).position(|w| w == b"\x49\xB9NaN\0\0\0\0\0").unwrap() - sections[0][2] + sections[0][0];
        let mut around = [0; 2];
        for at in (table..table + size).step_by(12) {
            let (from, to, how) = (u32_at(&b, at), u32_at(&b, at + 4), place(u32_at(&b, at + 8)));
            assert!(before <= from && from < to && b[how] == 1 && b[how + 2] > 0);
            // `push` of a register or `sub rsp`
            assert!(b[place(from)] & 0xF8 == 0x50 || b[place(from)..][..1] == [0x41] || b[place(from)..][..3] == [0x48, 0x83, 0xEC] || b[place(from)..][..3] == [0x48, 0x81, 0xEC]);
            found |= from == entry;
            assert!(!(from..to).contains(&nan));
            if to < nan { around[0] = to } else if around[1] == 0 { around[1] = from }
            before = to;
        }
        assert!(found && size % 12 == 0);
        assert!(nan - around[0] < 32 && around[1] - nan < 128, "{nan} {around:?}");
        assert_eq!((b[place(around[0]) - 1], &b[place(around[1])..][..4]), (0xC3, &b"\x55\x48\x89\xE5"[..]));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same for Windows on ARM64: the machine, the libraries, and a record for every part of the code that moves the stack.
#[test]
fn form_of_an_executable_for_arm() {
    let dir = std::env::temp_dir().join(format!("tovi-windows-arm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.rs"), SOURCE).unwrap();
    for mode in ["debug", "release"] {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tovi"));
        c.current_dir(&dir).args(["build", "--no-daemon", "--target", "aarch64-pc-windows-msvc", "main.rs", "-o", mode]);
        if mode == "release" { c.arg("--release"); }
        let out = c.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let b = std::fs::read(dir.join(mode)).unwrap();
        let pe = u32_at(&b, 0x3C);
        assert_eq!((&b[..2], &b[pe..pe + 4], u16_at(&b, pe + 4), u16_at(&b, pe + 24)), (&b"MZ"[..], &b"PE\0\0"[..], 0xAA64, 0x20B));
        let sections: Vec<[usize; 5]> = (0..u16_at(&b, pe + 6)).map(|k| {
            let s = pe + 24 + u16_at(&b, pe + 20) + 40 * k;
            [u32_at(&b, s + 12), u32_at(&b, s + 8), u32_at(&b, s + 20), u32_at(&b, s + 16), u32_at(&b, s + 36)]
        }).collect();
        let mut end = 0x1000;
        for s in &sections {
            assert_eq!(s[0], end, "sections follow each other");
            assert_ne!(s[4] >> 28 & 0xA, 0xA, "nothing can be written and run");
            end = (s[0] + s[1]).next_multiple_of(0x1000);
        }
        assert_eq!(u32_at(&b, pe + 24 + 56), end, "size of the image");
        let entry = u32_at(&b, pe + 24 + 16);
        let code = sections[0][0]..sections[0][0] + sections[0][1];
        assert!(sections[0][4] & 0x2000_0000 != 0 && code.contains(&entry) && entry % 4 == 0);
        let place = |at: usize| { let s = sections.iter().find(|s| (s[0]..s[0] + s[3]).contains(&at)).unwrap(); at - s[0] + s[2] };
        let text = |at: usize| { let t = &b[place(at)..]; String::from_utf8(t[..t.iter().position(|&c| c == 0).unwrap()].to_vec()).unwrap() };
        let mut libraries = vec![];
        let mut at = place(u32_at(&b, pe + 24 + 112 + 8));
        while u32_at(&b, at + 12) != 0 { libraries.push(text(u32_at(&b, at + 12))); at += 20; }
        assert_eq!(libraries, ["kernel32.dll", "ucrtbase.dll"]);
        // Records: in order, none inside another, each begins where the stack pointer moves and says how to undo it.
        let (table, size) = (place(u32_at(&b, pe + 24 + 112 + 24)), u32_at(&b, pe + 24 + 112 + 28));
        assert!(size > 0 && size % 8 == 0);
        let (mut before, mut found, mut with_ends) = (0, false, 0);
        for at in (table..table + size).step_by(8) {
            let (from, how) = (u32_at(&b, at), u32_at(&b, at + 4));
            assert!(before <= from && from % 4 == 0 && how % 4 == 0 && code.contains(&from));
            let head = u32_at(&b, place(how));
            let (length, mut ends, mut words, mut at) = ((head & 0x3FFFF) * 4, head >> 22 & 31, head >> 27, place(how) + 4);
            if ends == 0 && words == 0 { (ends, words, at) = (u32_at(&b, at) & 0xFFFF, u32_at(&b, at) >> 16 & 0xFF, at + 4) }
            // No handler, and every end of the function with codes of its own; the steps end with `end`.
            assert!(length > 0 && head >> 18 & 0xF == 0 && words > 0, "{head:x}");
            let steps = &b[at + 4 * ends..][..4 * words];
            assert!(steps.contains(&0xE4), "{steps:x?}");
            let mut last = 0;
            for scope in (0..ends).map(|k| u32_at(&b, at + 4 * k)) {
                let (begin, index) = ((scope & 0x3FFFF) * 4, scope >> 22);
                assert!(last <= begin && begin < length && index < 4 * words && scope >> 18 & 0xF == 0 && steps[index..].contains(&0xE4), "{scope:x}");
                // What follows the codes of an end is a return or a jump.
                let n = steps[index..].iter().take_while(|&&c| c != 0xE4).fold((0, 0), |(n, skip), &c| if skip > 0 { (n, skip - 1) } else { (n + 1, match c { 0xC0..=0xDF => 1, 0xE0 => 3, _ => 0 }) }).0;
                let after = u32_at(&b, place(from + begin + 4 * n));
                assert!(after & 0xFFFF_FC1F == 0xD65F_0000 || after & 0xFFFF_FC1F == 0xD61F_0000 || after >> 26 == 5, "{after:08x} after {n} at {:x}", from + begin);
                last = begin;
                with_ends += 1;
            }
            let first = u32_at(&b, place(from));
            // `stp ..., [sp, -n]!`, `str ..., [sp, -n]!`, `sub sp, sp, n` or, in a later part of a long function, anything
            let moves = first & 0x7FC0_03E0 == 0x2980_03E0 || first & 0x3F60_0FE0 == 0x3C00_0FE0 & 0x3F60_0FE0 || first & 0xFF80_03FF == 0xD100_03FF;
            assert!(moves || steps[0] == 0xE5, "{first:08x} at {from:x}");
            found |= (from..from + length).contains(&entry);
            before = from + length;
        }
        assert!(found && with_ends > 10, "the first function has a record, and functions have ends: {with_ends}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What programs may name of the library for Windows, and which of its own parts they may not.
#[test]
fn helpers_are_private() {
    let dir = std::env::temp_dir().join(format!("tovi-windows-private-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let build = |body: &str| {
        std::fs::write(dir.join("a.rs"), format!("use std::path::*;\nfn main() {{ {body} }}\n")).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_tovi")).current_dir(&dir)
            .args(["build", "--no-daemon", "--target", "x86_64-pc-windows-msvc", "a.rs", "-o", "a.exe"]).output().unwrap();
        (out.status.code().unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    for good in [
        "for c in Path::new(\"c:a\").components() { if let Component::Prefix(p) = c { println!(\"{:?} {} {:?}\", p.kind(), p.kind().is_verbatim(), p.as_os_str()); } }",
        "match Path::new(\"a\").components().next() { Some(Component::Prefix(p)) => match p.kind() { Prefix::Disk(d) => println!(\"{d}\"), Prefix::VerbatimUNC(a, b) => println!(\"{a:?} {b:?}\"), _ => {} }, _ => {} }",
        "let m = std::fs::metadata(\".\").unwrap(); println!(\"{:?} {:?} {}\", m.file_type(), m.permissions(), m.permissions().readonly());",
        "println!(\"{:?} {:?} {:?}\", std::env::temp_dir(), std::env::current_exe(), absolute(\"a\"));",
        "let l = std::net::TcpListener::bind(\"127.0.0.1:0\").unwrap(); println!(\"{:?} {:?}\", l.local_addr(), std::process::Command::new(\"cmd\").arg(\"/c\").output());",
        "let _ = std::time::Instant::now().checked_duration_since(std::time::Instant::now()); println!(\"{:?}\", std::env::args().next());",
    ] {
        assert_eq!(build(good), (0, "built a.exe\n".into()), "{good}");
    }
    for bad in [
        "let _ = Path::new(\"a\").components().prefix_size();", "let _ = Path::new(\"a\").components().prefix;", "let _ = Component::Prefix(Prefix::Disk(1));",
        "if let Some(Component::Prefix(p)) = Path::new(\"c:\").components().next() { let _ = p.kind().size(); }", "let _ = std::env::args().next_os();",
        "let _ = sys_quote;", "let _ = std::process::sys_program;", "let _ = w_Sleep(1);", "let _: SysFd = 1;", "let _ = std::fs::metadata(\"a\").unwrap().mode;",
        "let _ = std::fs::metadata(\"a\").unwrap().file_type().regular;", "let _ = std::fs::read_dir(\"a\").unwrap().handle;",
        "let _ = std::net::TcpListener::bind(\"a\").unwrap().fd;", "let _ = std::process::Command::new(\"a\").program;", "let _ = instant_since;", "let _: SysReading;",
    ] {
        let (code, err) = build(bad);
        assert!(code == 1 && err.starts_with("error["), "{bad}\n{err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
