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
    let dir = std::env::temp_dir().join(format!("pon-windows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.rs"), SOURCE).unwrap();
    for mode in ["debug", "release"] {
        let mut c = Command::new(env!("CARGO_BIN_EXE_pon"));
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
