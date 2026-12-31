//! Runs whole programs both ways, as a file and from memory, and checks both
//! against the system's own tools. Single-threaded: see Cargo.toml.
#[cfg(not(target_arch = "aarch64"))]
fn main() {}

#[cfg(target_arch = "aarch64")]
mod arm64_tests {
use super::common::*;
use tovi_ir::*;
use tovi_link::{link, wait, Exit, Image, Stdio};
#[cfg(target_os = "macos")]
use tovi_link::macho;
use std::ffi::{c_char, c_int};
#[cfg(target_os = "macos")]
use std::ffi::c_void;
use std::fs::{self, File};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio as ProcStdio};

unsafe extern "C" {
    fn printf(format: *const c_char, ...) -> c_int;
    fn signal(sig: c_int, handler: usize) -> usize;
    #[cfg(target_os = "macos")]
    fn sigprocmask(how: c_int, set: *const u32, old: *mut u32) -> c_int;
    #[cfg(target_os = "linux")]
    fn sigprocmask(how: c_int, set: *const [u64; 16], old: *mut [u64; 16]) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    #[cfg(target_os = "macos")]
    fn getpid() -> c_int;
    #[cfg(target_os = "macos")]
    fn proc_pidinfo(pid: c_int, flavor: c_int, arg: u64, buf: *mut c_void, size: c_int) -> c_int;
    fn dup(fd: c_int) -> c_int;
}

fn tmp(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn write_executable(name: &str, bytes: &[u8]) -> PathBuf {
    let path = tmp(name);
    let _ = fs::remove_file(&path); // a new inode; see the note on `macho`
    fs::write(&path, bytes).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[derive(PartialEq, Debug)]
struct Outcome { exit: Exit, out: String, err: String }

fn outcome(exit: Exit, out: &str, err: &str) -> Outcome {
    Outcome { exit, out: out.into(), err: err.into() }
}

fn run_image(image: &Image, cwd: &Path, input: &str) -> Outcome {
    let (i, o, e) = (tmp("stdin"), tmp("stdout"), tmp("stderr"));
    fs::write(&i, input).unwrap();
    let files = [File::open(&i).unwrap(), File::create(&o).unwrap(), File::create(&e).unwrap()];
    let io = Stdio { stdin: files[0].as_raw_fd(), stdout: files[1].as_raw_fd(), stderr: files[2].as_raw_fd() };
    let exit = wait(image.spawn(io, cwd).unwrap()).unwrap();
    Outcome { exit, out: fs::read_to_string(o).unwrap(), err: fs::read_to_string(e).unwrap() }
}

fn run_file(path: &Path) -> Outcome {
    let o = Command::new(path).stdin(ProcStdio::null()).output().unwrap();
    let exit = match o.status.code() {
        Some(c) => Exit::Code(c),
        None => Exit::Signal(o.status.signal().unwrap()),
    };
    Outcome { exit, out: String::from_utf8(o.stdout).unwrap(), err: String::from_utf8(o.stderr).unwrap() }
}

/// Run both ways and expect the same.
fn both(name: &str, p: &Owned, want: Outcome) {
    let p = p.program();
    let image = Image::load(&p).unwrap();
    assert_eq!(run_image(&image, Path::new("/"), ""), want, "from memory");
    // What Start and the functions reach, each step over the routines found in the one before.
    let mut code: Vec<&CompiledFn> = p.funcs.iter().map(|f| f.code).chain(p.runtime.iter().filter(|(r, _)| *r == Runtime::Start).map(|(_, c)| c)).collect();
    let mut k = 0;
    while k < code.len() {
        for r in &code[k].relocs {
            let next = p.runtime.iter().find(|(n, _)| r.target == Target::Runtime(*n)).map(|(_, c)| c);
            code.extend(next.filter(|c| !code.iter().any(|d| std::ptr::eq(*c, *d))));
        }
        k += 1;
    }
    let relocs = code.iter().flat_map(|c| &c.relocs);
    let used: Vec<Import> = relocs.filter_map(|r| match r.target { Target::Import(i) => Some(i), _ => None }).chain([Import::Setvbuf]).collect();
    let path = write_executable(name, &link(&p, None, Platform::host(), &[]).unwrap());
    verify(&path, &used);
    assert_eq!(run_file(&path), want, "from a file");
}

/// Run a system tool, expect success, return what it printed.
fn tool(args: &[&str], path: &Path) -> String {
    let o = Command::new(args[0]).args(&args[1..]).arg(path).output().unwrap();
    let text = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{args:?} {path:?}: {text}");
    text
}

fn verify(path: &Path, used: &[Import]) {
    #[cfg(target_os = "macos")]
    {
        tool(&["codesign", "--verify", "--strict"], path);
        for args in [&["otool", "-l"][..], &["xcrun", "llvm-objdump", "--macho", "--all-headers"], &["nm"]] {
            // These symbols are not tool diagnostics.
            let text = tool(args, path).replace("_ferror", "").replace("___error", "").replace("_strerror", "").replace("_tovi_print_error", "");
            for bad in ["malformed", "past end", "warning", "error", "invalid"] {
                assert!(!text.to_lowercase().contains(bad), "{args:?}: {text}");
            }
        }
        let fixups = tool(&["dyld_info", "-validate_only"], path);
        assert!(!fixups.contains("rror"), "{fixups}");
        let fixups = tool(&["dyld_info", "-fixups"], path);
        for i in Import::ALL {
            let sym = i.symbol();
            if sym.is_empty() { continue; }
            let there = fixups.lines().any(|l| l.ends_with(&format!("libSystem/{sym}")));
            assert_eq!(there, used.iter().any(|u| u.symbol() == sym), "{i:?}: {fixups}");
        }
    }
    #[cfg(target_os = "linux")]
    {
        let text = tool(&["readelf", "-h", "-l", "-d", "-D", "-W", "-r"], path);
        assert!(text.contains("AArch64") && text.contains("DYN") && text.contains("libc.so.6"), "{text}");
        assert!(text.contains("GNU_RELRO") && text.contains("BIND_NOW"), "missing full RELRO: {text}");
        let relocs: Vec<&str> = text.lines().filter(|l| l.contains("R_AARCH64_GLOB_DAT")).collect();
        for i in Import::ALL {
            let sym = i.symbol_for(Platform::LinuxArm64);
            if sym.is_empty() || i.uses_linux_dlsym() { continue; }
            let there = relocs.iter().any(|l| l.split_whitespace().any(|w| w == sym || w.starts_with(&format!("{sym}@"))));
            assert_eq!(there, used.iter().any(|u| u.symbol_for(Platform::LinuxArm64) == sym), "{i:?}: {text}");
        }
        let has_dlsym = relocs.iter().any(|l| l.contains("dlsym@"));
        assert_eq!(has_dlsym, used.iter().any(|u| u.uses_linux_dlsym()), "dlsym: {text}");
    }
}

// ---------------------------------------------------------------- the tests

fn encodings_match_the_system_assembler() {
    let (words, text): (Vec<u32>, Vec<&str>) = samples().into_iter().unzip();
    let (s, o) = (tmp("enc.s"), tmp("enc.o"));
    fs::write(&s, text.join("\n") + "\n").unwrap();
    let got: Vec<u32> = if cfg!(target_os = "macos") {
        tool(&["as", "-arch", "arm64", "-o", o.to_str().unwrap()], &s);
        let dump = tool(&["otool", "-X", "-t"], &o);
        dump.lines()
            .flat_map(|l| l.split_whitespace().skip(1).map(|w| u32::from_str_radix(w, 16).unwrap()).collect::<Vec<_>>())
            .collect()
    } else {
        tool(&["as", "-o", o.to_str().unwrap()], &s);
        let dump = tool(&["objdump", "-d"], &o);
        dump.lines()
            .filter_map(|l| {
                let mut p = l.split_whitespace();
                p.next().filter(|a| a.ends_with(':'))?;
                let h = p.next().filter(|h| h.len() == 8)?;
                u32::from_str_radix(h, 16).ok()
            })
            .collect()
    };
    assert_eq!(got, words);
}

fn hello_with_printf_arguments() {
    let main = if cfg!(target_os = "linux") {
        Asm::new()
            .op(FRAME).op(movz(1, 42, 0)).text(2, "né").text(0, "hello %d %s\n")
            .bl(Target::Import(Import::Printf)).op(UNFRAME).op(RET).done()
    } else {
        Asm::new()
            .op(FRAME).op(sub_imm(SP, SP, 16))
            .op(movz(8, 42, 0)).op(store(8, SP, 0)).text(9, "né").op(store(9, SP, 8))
            .text(0, "hello %d %s\n").bl(Target::Import(Import::Printf))
            .op(add_imm(SP, SP, 16)).op(UNFRAME).op(RET).done()
    };
    // Not a tty, so this also shows that exit flushes stdout.
    both("hello", &Owned::new(start(), vec![main]), outcome(Exit::Code(0), "hello 42 né\n", ""));
}

/// A table of `count` addresses, each of the next one, and the last of a text after them.
fn chain(count: u32, gap: u32, text: &str) -> Table {
    let links: Vec<u32> = (0..count).map(|i| i * gap).collect();
    let mut bytes = vec![7; (count * gap) as usize];
    for &l in &links { bytes[l as usize..][..8].copy_from_slice(&(l as u64 + gap as u64).to_le_bytes()) }
    bytes.extend_from_slice(text.as_bytes());
    bytes.push(0);
    Table { writable: vec![], bytes, links, funcs: vec![] }
}

fn aligned_statics() {
    let mut first = chain(1, 8, "0123456789abcde");
    first.writable.push((0, SymId(8), 8));
    let mut second = chain(1, 16, "0123456789abcdef0123456789abcde");
    second.writable.push((0, SymId(9), 16));
    // Return the low four bits of the address of the second static.
    let main = Asm::new().table(0, first).table(0, second).op(load(0, 0, 0)).op(0x92400c00).op(RET);
    both("aligned", &Owned::new(start_with_result(), vec![main.done()]), outcome(Exit::Code(0), "", ""));
}

fn addresses_in_tables() {
    let chains = [(1, 8, "a\n"), (5000, 8, "b\n"), (3, 40_000, "c\n"), (9, 16_376, "d\n"), (0, 8, "e\n"), (700, 24, "f\n")];
    // One function with several, and one with one, after which come others.
    for split in [6, 1, 3] {
        let mut funcs = vec![];
        for (k, part) in [&chains[..split], &chains[split..]].into_iter().enumerate() {
            let mut a = Asm::new().op(FRAME);
            for &(count, gap, text) in part {
                a = a.table(0, chain(count, gap, text));
                for _ in 0..count { a = a.op(load(0, 0, 0)) }
                a = a.bl(Target::Import(Import::Printf));
            }
            if k == 0 { a = a.bl(func(1)) }
            funcs.push(a.op(UNFRAME).op(RET).done());
        }
        both("tables", &Owned::new(start(), funcs), outcome(Exit::Code(0), "a\nb\nc\nd\ne\nf\n", ""));
    }
}

/// Functions called by the addresses in a table that has an address of its own as well.
fn functions_in_tables() {
    let say = |text: &str| Asm::new().op(FRAME).text(0, text).bl(Target::Import(Import::Printf)).op(UNFRAME).op(RET).done();
    let mut bytes = vec![0; 40];
    bytes[16..24].copy_from_slice(&32u64.to_le_bytes());
    bytes[32..].copy_from_slice(b"three\n\0\0");
    let table = Table { writable: vec![], bytes, links: vec![16], funcs: vec![(0, SymId(1)), (8, SymId(2)), (24, SymId(1))] };
    let mut main = Asm::new().op(FRAME);
    for at in [0, 1, 3] { main = main.table(9, table.clone()).op(load(9, 9, at * 8)).op(blr(9)) }
    main = main.table(9, table).op(load(0, 9, 16)).bl(Target::Import(Import::Printf)).op(UNFRAME).op(RET);
    both("functions", &Owned::new(start(), vec![main.done(), say("one\n"), say("two\n")]), outcome(Exit::Code(0), "one\ntwo\none\nthree\n", ""));
}

/// Calls every import that the tests below do not through its stub, in a way
/// that tells them apart.
fn every_import_reaches_its_function() {
    use CFn::*;
    let c = |f| Target::Import(Import::C(f));
    let show = |a: Asm| if cfg!(target_os = "linux") {
        a.op(mov(1, 0)).text(0, "%lld ").bl(Target::Import(Import::Printf))
    } else {
        a.op(store(0, SP, 0)).text(0, "%lld ").bl(Target::Import(Import::Printf))
    };
    let mut a = Asm::new().op(FRAME).op(sub_imm(SP, SP, 96));
    // 1000 * f(3, 2) as an integer.
    for f in [Import::Fmod].into_iter().chain([Pow, Sin, Cos, Tan, Atan2, Exp, Ln, Log2, Log10].map(Import::C)) {
        a = a.op(movz(9, 3, 0)).op(0x9e62_0120).op(movz(9, 2, 0)).op(0x9e62_0121); // scvtf d0, x9; scvtf d1, x9
        a = a.bl(Target::Import(f));
        a = show(a.op(movz(9, 1000, 0)).op(0x9e62_0121).op(0x1e61_0800).op(0x9e78_0000)); // fmul d0, d0, d1; fcvtzs x0, d0
    }
    // x at sp + 16: "AAAAAAAA", a copy of 3 of them moved up by one, all from the heap.
    a = a.op(movz(0, 8, 0)).bl(c(Malloc)).op(movz(1, 64, 0)).bl(c(Realloc)).op(store(0, SP, 88));
    a = a.op(movz(1, 65, 0)).op(movz(2, 8, 0)).bl(c(Memset));
    a = a.op(add_imm(0, SP, 16)).op(load(1, SP, 88)).op(movz(2, 8, 0)).bl(c(Memcpy));
    a = a.op(add_imm(0, SP, 18)).text(1, "bcdefg").op(movz(2, 7, 0)).bl(c(Memmove));
    a = a.op(add_imm(0, SP, 16)).op(load(1, SP, 88)).op(movz(2, 2, 0)).bl(c(Memcmp));
    a = show(a);
    a = a.op(load(0, SP, 88)).bl(c(Free));
    a = if cfg!(target_os = "linux") {
        a.op(add_imm(0, SP, 40)).op(movz(1, 40, 0)).text(2, "<%s>\n").op(add_imm(3, SP, 16))
    } else {
        a.op(add_imm(0, SP, 40)).op(movz(1, 40, 0)).text(2, "<%s>\n").op(add_imm(8, SP, 16)).op(store(8, SP, 0))
    };
    a = a.bl(Target::Import(Import::Snprintf));
    // The stub for stdout must leave x1 and x2 alone.
    a = a.op(add_imm(1, SP, 40)).op(movz(2, 11, 0)).bl(Target::Import(Import::C(CFn::Stdout))).op(load(3, 0, 0));
    a = a.op(mov(0, 1)).op(movz(1, 1, 0)).bl(Target::Import(Import::C(CFn::Fwrite)));
    // calloc gives eight zeros, seen as an empty string; write goes past stdio.
    a = a.op(movz(0, 2, 0)).op(movz(1, 4, 0)).bl(c(Calloc)).op(load(0, 0, 0));
    a = show(a);
    a = a.op(movz(0, 2, 0)).text(1, "direct").op(movz(2, 6, 0)).bl(c(Write));
    a = a.text(0, "250").op(movz(1, 0, 0)).bl(Target::Import(Import::Strtod)).op(0x9e78_0000); // fcvtzs x0, d0
    let main = a.op(add_imm(SP, SP, 96)).op(UNFRAME).op(RET).done();
    let out = "1000 9000 141 -989 -142 982 20085 1098 1584 477 0 <AAbcdefg>\n0 ";
    both("imports", &Owned::new(start_with_result(), vec![main]), outcome(tovi_link::Exit::Code(250), out, "direct"));
}

fn calls_and_exit_codes() {
    // main calls 2, 2 tail-calls 1 through its address: 40 + 2.
    let main = Asm::new().op(FRAME).op(movz(0, 0, 0)).bl(func(2)).op(UNFRAME).op(RET).done();
    let one = Asm::new().op(add_imm(0, 0, 2)).op(RET).done();
    let two = Asm::new().op(FRAME).op(add_imm(0, 0, 40)).addr(16, func(1)).op(blr(16)).op(UNFRAME).op(RET).done();
    both("calls", &Owned::new(start_with_result(), vec![main, one, two]), outcome(Exit::Code(42), "", ""));

    // exit through the import's address, and only the low 8 bits count.
    // Its two names are one symbol.
    for exit in [Import::Exit, Import::C(CFn::Exit)] {
        let main = Asm::new().op(FRAME).op(movz(0, 256 + 7, 0)).addr(16, Target::Import(exit)).op(blr(16)).op(BRK).done();
        both("exit7", &Owned::new(start(), vec![main]), outcome(Exit::Code(7), "", ""));
    }
}

fn main_need_not_be_first() {
    let bad = Asm::new().op(BRK).done();
    let main = Asm::new().op(movz(0, 9, 0)).op(RET).done();
    let mut p = Owned::new(start_with_result(), vec![bad, main]);
    p.main = SymId(1);
    p.runtime.reverse(); // nor Start
    both("second", &p, outcome(Exit::Code(9), "", ""));
}

fn panics_report_file_and_line() {
    let main = Asm::new().op(FRAME).text(0, "before\n").bl(Target::Import(Import::Printf)).bl(func(2)).op(BRK).done();
    let other = Asm::new().op(RET).done();
    // Two strings, so the second one's offset matters.
    let fails = Asm::new()
        .op(FRAME).text(4, "unused").text(0, "attempt to add with overflow").addr(1, Target::FnLine)
        .op(movz(2, 3, 0)).op(movz(3, 9, 0)).bl(Target::Runtime(Runtime::Panic)).op(BRK).done();
    let want = "panicked at dir/test.tovi:24:9:\nattempt to add with overflow\n";
    let mut p = Owned::new(start(), vec![main, other, fails]);
    both("panic", &p, outcome(Exit::Code(101), "before\n", want));
    // Function 2 stands in the last of three files.
    p.files = ["main.rs", "", "a/mod.rs"].map(String::from).into();
    both("panic", &p, outcome(Exit::Code(101), "before\n", &want.replace("dir/test.tovi", "a/mod.rs")));
    let mut program = p.program();
    program.funcs[2].file = 3;
    assert!(link(&program, None, Platform::host(), &[]).unwrap_err().contains("function 2 is in file 3 of 3"));
}

fn crashes_report_the_signal() {
    let trap = Asm::new().op(BRK).done();
    both("trap", &Owned::new(start(), vec![trap]), outcome(Exit::Signal(5), "", ""));
    let null = Asm::new().op(movz(1, 0, 0)).op(store(1, 1, 0)).op(RET).done();
    both("null", &Owned::new(start(), vec![null]), outcome(Exit::Signal(11), "", ""));
    // Code and constants are not writable.
    let write = Asm::new().addr(1, Target::FnLine).op(add_imm(1, 1, 0)).op(store(1, 1, 0)).op(RET).done();
    let p = Owned::new(start(), vec![write]);
    let Exit::Signal(s) = run_image(&Image::load(&p.program()).unwrap(), Path::new("/"), "").exit else { panic!() };
    assert!(s == 10 || s == 11);
}

fn large_programs() {
    for (count, words) in [(3000, 85), (400, 4000)] {
        let p = large(count, words);
        both("large", &p, outcome(Exit::Code(0), &large_output(count as u64), ""));
    }
}

fn sizes_around_page_boundaries() {
    // The end of code and constants moves over the 4 KB and 16 KB boundaries.
    for pad in (0..4400).step_by(97).chain(3700..3860) {
        let mut main = Asm::new().op(FRAME).text(0, "ok\n").bl(Target::Import(Import::Printf)).op(UNFRAME).op(RET);
        for _ in 0..pad {
            main = main.op(NOP);
        }
        let p = Owned::new(start(), vec![main.done()]);
        let image = Image::load(&p.program()).unwrap();
        assert_eq!(run_image(&image, Path::new("/"), ""), outcome(Exit::Code(0), "ok\n", ""), "{pad}");
        if pad % 20 == 0 {
            both("pages", &p, outcome(Exit::Code(0), "ok\n", ""));
        }
    }
}

fn files_are_deterministic_and_named() {
    let p = large(50, 40);
    let bytes = link(&p.program(), None, Platform::host(), &[]).unwrap();
    assert!(bytes == link(&large(50, 40).program(), None, Platform::host(), &[]).unwrap());
    #[cfg(target_os = "macos")]
    {
        let path = write_executable("same", &bytes);
        let names = tool(&["nm"], &path);
        assert!(names.contains("t _tovi_start\n") && names.contains("t _tovi_fn_49\n") && names.contains("U _printf\n"), "{names}");
        let text = tool(&["otool", "-tV"], &path);
        assert!(text.contains("_tovi_fn_0:") && text.contains("symbol stub for: _printf"), "{text}");
        assert!(tool(&["codesign", "-dv"], &path).contains("Identifier=test\n"));

        let uuid = |b: &[u8]| tool(&["dwarfdump", "--uuid"], &write_executable("uuid", b));
        let other = uuid(&macho(&large(51, 40).program()).unwrap());
        assert_eq!(uuid(&bytes), uuid(&bytes));
        assert_ne!(uuid(&bytes), other);
    }
}

fn a_changed_byte_breaks_the_signature() {
    #[cfg(target_os = "macos")]
    {
        let mut bytes = macho(&large(50, 40).program()).unwrap();
        bytes[5000] ^= 1;
        let path = write_executable("tampered", &bytes);
        assert!(!Command::new("codesign").arg("--verify").arg(&path).output().unwrap().status.success());
    }
}

fn mistakes_are_errors() {
    fn error(change: impl FnOnce(&mut Owned)) -> String {
        let nop = Asm::new().op(RET).done();
        let mut p = Owned::new(start(), vec![nop.clone(), nop]);
        change(&mut p);
        let a = link(&p.program(), None, Platform::host(), &[]).unwrap_err();
        assert_eq!(a, Image::load(&p.program()).err().unwrap());
        a
    }
    let has = |e: String, part: &str| assert!(e.contains(part), "{e}");
    has(error(|p| p.funcs[1] = Asm::new().bl(func(77)).done()), "function 77 is not defined");
    has(error(|p| p.funcs[1] = Asm::new().bl(func(1_000_000_000)).done()), "function 1000000000 is not defined");
    has(error(|p| p.main = SymId(2)), "main, function 2, is not defined");
    has(error(|p| { p.runtime.truncate(1); p.funcs[1] = Asm::new().bl(Target::Runtime(Runtime::Panic)).done() }), "Panic is not defined");
    has(error(|p| drop(p.runtime.remove(0))), "Start is missing");
    has(error(|p| p.runtime.push((Runtime::Panic, panic()))), "defined twice");
    has(error(|p| p.funcs[0] = CompiledFn::default()), "no code");
    has(error(|p| p.funcs[0] = Asm::new().addr(0, Target::Str(0)).done()), "only 0 strings");
    has(error(|p| p.funcs[0] = Asm::new().bl(Target::FnLine).done()), "branch to data");
    has(error(|p| p.funcs[0].relocs.push(Reloc { at: 9, kind: RelocKind::Branch26, target: Target::Main })), "past the end");
    has(error(|p| p.funcs[0].relocs.push(Reloc { at: 0, kind: RelocKind::Page21, target: Target::Main })), "not adrp");
    has(error(|p| p.runtime[1].1 = Asm::new().addr(0, Target::FnLine).done()), "no source line");
    has(error(|p| {
        p.funcs[1] = Asm::new().bl(Target::Runtime(Runtime::Malloc)).bl(Target::Import(Import::C(CFn::Free))).done();
        p.runtime.push((Runtime::Malloc, Asm::new().addr(0, Target::Heap).op(RET).done()));
    }), "both tiers");
    has(error(|p| p.funcs[1] = Asm::new().bl(Target::Runtime(Runtime::Malloc)).done()), "Malloc is not defined");

    let nop = Asm::new().op(RET).done();
    let p = Owned::new(start(), vec![nop]);
    let mut program = p.program();
    program.funcs.push(ProgramFn { sym: SymId(0), file: 0, line: 1, code: &p.funcs[0] });
    has(link(&program, None, Platform::host(), &[]).unwrap_err(), "function 0 is defined twice");
}

fn unused_runtime_and_tables_are_omitted() {
    let marker = b"TOVI_FLOAT_TABLE_MARKER_7331".to_vec();
    let mut rt_with_table = Asm::new().addr(0, Target::Table(0)).op(RET).done();
    rt_with_table.tables.push(std::sync::Arc::new(Table { writable: vec![], bytes: marker.clone(), links: vec![], funcs: vec![] }));
    let mut p_unused = Owned::new(start(), vec![Asm::new().op(RET).done()]);
    p_unused.runtime.push((Runtime::FormatF64, rt_with_table.clone()));
    let bin_unused = link(&p_unused.program(), None, Platform::host(), &[]).unwrap();
    assert!(!bin_unused.windows(marker.len()).any(|w| w == marker.as_slice()), "unused runtime table leaked into binary");

    let mut p_used = Owned::new(start(), vec![Asm::new().op(FRAME).bl(Target::Runtime(Runtime::FormatF64)).op(UNFRAME).op(RET).done()]);
    p_used.runtime.push((Runtime::FormatF64, rt_with_table));
    let bin_used = link(&p_used.program(), None, Platform::host(), &[]).unwrap();
    assert!(bin_used.windows(marker.len()).any(|w| w == marker.as_slice()), "used runtime table missing from binary");
}

/// The front end counts what it makes by itself from 2^31.
fn functions_with_high_numbers() {
    const MADE: u32 = 1 << 31;
    let main = Asm::new().op(FRAME).bl(func(MADE | 5)).op(UNFRAME).op(RET).done();
    let made = Asm::new().op(FRAME).bl(func(MADE)).op(add_imm(0, 0, 2)).op(UNFRAME).op(RET).done();
    let last = Asm::new().addr(1, Target::FnLineOf(SymId(MADE | 5))).op(load32(0, 1)).op(RET).done();
    let p = Owned::new(start_with_result(), vec![main, made, last]);
    let mut program = p.program();
    (program.funcs[1].sym, program.funcs[1].line, program.funcs[2].sym) = (SymId(MADE | 5), 40, SymId(MADE));
    let want = outcome(Exit::Code(42), "", "");
    assert_eq!(run_file(&write_executable("high", &link(&program, None, Platform::host(), &[]).unwrap())), want);
    assert_eq!(run_image(&Image::load(&program).unwrap(), Path::new("/"), ""), want);
    program.funcs[2].sym = SymId(MADE | 1);
    assert!(link(&program, None, Platform::host(), &[]).unwrap_err().contains("function 2147483648 is not defined"));
    program.funcs[2].sym = SymId(MADE | 5);
    assert!(link(&program, None, Platform::host(), &[]).unwrap_err().contains("function 2147483653 is defined twice"));
}

fn branches_out_of_range_are_errors() {
    // 130 MB of code between main and the function it calls.
    let main = Asm::new().op(FRAME).bl(func(2)).op(UNFRAME).op(RET).done();
    let far = CompiledFn { code: Code::Arm64(vec![NOP; 130 << 18]), ..Default::default() };
    let p = Owned::new(start(), vec![main, far, Asm::new().op(RET).done()]);
    let e = Image::load(&p.program()).err().unwrap();
    assert!(e.contains("out of range"), "{e}");
}

/// Print what a child sees: directory, input, open files, signal state.
extern "C" fn report_state() {
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).unwrap();
    let skip_stop = if cfg!(target_os = "linux") { 19 } else { 17 };
    let handlers = (1..32).filter(|&s| s != 9 && s != skip_stop && unsafe { signal(s, 0) } != 0).count();
    let mask_nonzero: u64 = {
        #[cfg(target_os = "macos")]
        {
            let mut m = 0u32;
            unsafe { sigprocmask(1, std::ptr::null(), &mut m) };
            m as u64
        }
        #[cfg(target_os = "linux")]
        {
            let mut m = [0u64; 16];
            unsafe { sigprocmask(0, std::ptr::null(), &mut m) };
            m[0]
        }
    };
    let cwd = std::env::current_dir().unwrap();
    println!("{} {input} {:?} {} {}", cwd.display(), open_files(), handlers, mask_nonzero);
}

fn open_files() -> Vec<i32> {
    #[cfg(target_os = "macos")]
    {
        let mut list = [[0i32; 2]; 512];
        let n = unsafe { proc_pidinfo(getpid(), 1, 0, list.as_mut_ptr().cast(), 4096) };
        let mut fds: Vec<i32> = list[..n as usize / 8].iter().map(|f| f[0]).collect();
        fds.sort();
        fds
    }
    #[cfg(target_os = "linux")]
    {
        let dir = fs::read_dir("/proc/self/fd").unwrap();
        let mut fds: Vec<i32> = dir.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
        fds.sort();
        // `read_dir` itself opens one directory descriptor temporarily (the highest fd), which drops on return.
        fds.pop();
        fds
    }
}

extern "C" fn ignore(_: c_int) {}

fn child_state() {
    let main = Asm::new().op(FRAME).call_address(report_state as *const () as usize).op(UNFRAME).op(RET).done();
    let p = Owned::new(start(), vec![main]);
    let image = Image::load(&p.program()).unwrap();
    // Give the parent a handler, an ignored signal, a mask and many open files.
    #[cfg(target_os = "macos")]
    let old_mask = 1u32 << 29; // SIGUSR1
    #[cfg(target_os = "linux")]
    let old_mask = { let mut m = [0u64; 16]; m[0] = 1u64 << 9; m }; // SIGUSR1 = 10
    unsafe {
        signal(15, ignore as *const () as usize);
        signal(1, 1);
        #[cfg(target_os = "macos")]
        sigprocmask(3, &old_mask, std::ptr::null_mut());
        #[cfg(target_os = "linux")]
        sigprocmask(2, &old_mask, std::ptr::null_mut());
    }
    let extra: Vec<File> = (0..700).map_while(|_| File::open("/dev/null").ok()).collect();
    let kept: Vec<c_int> = extra.iter().take(3).map(|f| unsafe { dup(f.as_raw_fd()) }).collect(); // no CLOEXEC
    let before = open_files();
    let dir = fs::canonicalize(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let got = run_image(&image, &dir, "typed");
    assert_eq!(got, outcome(Exit::Code(0), &format!("{} typed [0, 1, 2] 0 0\n", dir.display()), ""));
    // The parent keeps its own state.
    #[cfg(target_os = "macos")]
    {
        let mut mask = 0u32;
        unsafe {
            sigprocmask(3, &0, &mut mask);
            assert_ne!(signal(15, 0), 0);
            assert_eq!(signal(1, 0), 1);
        }
        assert_eq!(mask, old_mask);
    }
    #[cfg(target_os = "linux")]
    {
        let mut mask = [0u64; 16];
        let zero = [0u64; 16];
        unsafe {
            sigprocmask(2, &zero, &mut mask);
            assert_ne!(signal(15, 0), 0);
            assert_eq!(signal(1, 0), 1);
        }
        assert_eq!(mask[0], old_mask[0]);
    }
    assert_eq!(before, open_files());
    drop((extra, kept));
}

fn stdio_may_be_shared_or_swapped() {
    let p = Owned::new(start(), vec![
        Asm::new().op(FRAME).text(0, "out\n").bl(Target::Import(Import::Printf))
            .op(movz(0, 2, 0)).text(1, "err\n").bl(Target::Import(Import::Dprintf)).op(UNFRAME).op(RET).done(),
    ]);
    let image = Image::load(&p.program()).unwrap();
    let both = File::create(tmp("both")).unwrap();
    let fd = both.as_raw_fd();
    let pid = image.spawn(Stdio { stdin: 0, stdout: fd, stderr: fd }, Path::new("/")).unwrap();
    assert_eq!(wait(pid), Ok(Exit::Code(0)));
    // printf is held back until exit when stdout is a file.
    assert_eq!(fs::read_to_string(tmp("both")).unwrap(), "err\nout\n");

    // Pass descriptors 1 and 2 crosswise. Point them at files for a moment.
    let (a, b) = (File::create(tmp("a")).unwrap(), File::create(tmp("b")).unwrap());
    unsafe extern "C" { fn dup2(a: c_int, b: c_int) -> c_int; fn close(a: c_int) -> c_int; }
    let result = unsafe {
        let saved = (dup(1), dup(2));
        dup2(a.as_raw_fd(), 1);
        dup2(b.as_raw_fd(), 2);
        let r = image.spawn(Stdio { stdin: 0, stdout: 2, stderr: 1 }, Path::new("/")).and_then(wait);
        dup2(saved.0, 1);
        dup2(saved.1, 2);
        close(saved.0);
        close(saved.1);
        r
    };
    assert_eq!(result, Ok(Exit::Code(0)));
    assert_eq!(fs::read_to_string(tmp("a")).unwrap(), "err\n");
    assert_eq!(fs::read_to_string(tmp("b")).unwrap(), "out\n");
}

fn spawn_errors_are_reported() {
    let p = large(3, 20);
    let image = Image::load(&p.program()).unwrap();
    let before = open_files();
    let io = || Stdio { stdin: 0, stdout: 1, stderr: 2 };
    assert!(image.spawn(io(), Path::new("/no/such/dir")).unwrap_err().contains("/no/such/dir"));
    assert!(image.spawn(io(), Path::new("/etc/hosts")).is_err());
    assert!(image.spawn(Stdio { stdin: 0, stdout: 999, stderr: 2 }, Path::new("/")).unwrap_err().contains("stdout"));
    assert_eq!(before, open_files());
    assert!(wait(0).is_err() && wait(-1).is_err() && wait(1).is_err());
}

fn pending_c_output_is_not_repeated() {
    // This process's own buffered printf text must not come out of the child too.
    let out = Command::new(std::env::current_exe().unwrap()).env("PENDING_OUTPUT", "1").output().unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "pending\nchild\n");
}

fn pending_output_process() {
    let main = Asm::new().op(FRAME).text(0, "child\n").bl(Target::Import(Import::Printf)).op(UNFRAME).op(RET).done();
    let image = Image::load(&Owned::new(start(), vec![main]).program()).unwrap();
    unsafe { printf(c"pending\n".as_ptr()) };
    let pid = image.spawn(Stdio { stdin: 0, stdout: 1, stderr: 2 }, Path::new("/")).unwrap();
    wait(pid).unwrap();
}

/// Virtual and resident bytes of this process.
fn memory() -> (u64, u64) {
    #[cfg(target_os = "macos")]
    {
        let mut info = [0u64; 12];
        let n = unsafe { proc_pidinfo(getpid(), 4, 0, info.as_mut_ptr().cast(), 96) };
        assert_eq!(n, 96);
        (info[0], info[1])
    }
    #[cfg(target_os = "linux")]
    {
        let s = fs::read_to_string("/proc/self/statm").unwrap();
        let mut it = s.split_whitespace().map(|w| w.parse::<u64>().unwrap() * 4096);
        (it.next().unwrap(), it.next().unwrap())
    }
}

fn thousands_of_images_do_not_leak() {
    let p = large(300, 85);
    let program = p.program();
    let bad = Owned::new(start(), vec![Asm::new().bl(func(5)).done()]);
    let round = || {
        drop(Image::load(&program).unwrap());
        assert!(Image::load(&bad.program()).is_err());
    };
    (0..200).for_each(|_| round());
    let (fds, before) = (open_files(), memory());
    (0..5000).for_each(|_| round());
    let null = File::open("/dev/null").unwrap();
    for _ in 0..1000 {
        let image = Image::load(&program).unwrap();
        let fd = null.as_raw_fd();
        let pid = image.spawn(Stdio { stdin: fd, stdout: fd, stderr: fd }, Path::new("/")).unwrap();
        drop(image); // while the child may still be running
        assert_eq!(wait(pid), Ok(Exit::Code(0)));
    }
    drop(null);
    let after = memory();
    // One leaked image per round would be over 700 MB.
    assert!(after.0 < before.0 + (8 << 20) && after.1 < before.1 + (8 << 20), "{before:?} -> {after:?}");
    assert_eq!(fds, open_files());
    assert_eq!(unsafe { waitpid(-1, std::ptr::null_mut(), 1) }, -1, "children remain");
}

fn glibc_symbol_versioning() {
    #[cfg(target_os = "linux")]
    {
        // Program that calls exp(0.5) so we can compare versioned vs unversioned ELF bindings.
        let main = Asm::new()
            .op(FRAME)
            .op(0x1e66_1000) // fmov d0, #0.5
            .bl(Target::Import(Import::C(CFn::Exp)))
            .op(UNFRAME)
            .op(RET)
            .done();
        let p = Owned::new(start(), vec![main]);
        let prog = p.program();
        let ver_path = write_executable("glibc_ver", &tovi_link::elf_arm64(&prog).unwrap());
        let unver_path = write_executable("glibc_unver", &tovi_link::elf_arm64_unversioned(&prog).unwrap());
        let bind = |path: &Path| {
            let o = Command::new(path).env("LD_DEBUG", "bindings").output().unwrap();
            assert!(o.status.success());
            let err = String::from_utf8_lossy(&o.stderr);
            err.lines().filter(|l| l.contains("`exp'")).collect::<Vec<_>>().join("\n")
        };
        let b_ver = bind(&ver_path);
        let b_unver = bind(&unver_path);
        println!("versioned   exp binding: {b_ver}");
        println!("unversioned exp binding: {b_unver}");
        assert!(b_ver.contains("libm.so.6") && b_ver.contains("`exp'"), "expected dlsym exp from libm, got: {b_ver}");
        let ver_info = String::from_utf8(
            Command::new("readelf").args(["-V", "-W"]).arg(&ver_path).output().unwrap().stdout
        ).unwrap();
        assert!(!ver_info.contains("GLIBC_2.29"), "ELF must not require GLIBC_2.29:\n{ver_info}");
        assert!(!ver_info.contains("GLIBC_2.27"), "ELF must not require GLIBC_2.27:\n{ver_info}");
    }
}

pub fn main() {
    if std::env::var_os("PENDING_OUTPUT").is_some() {
        return pending_output_process();
    }
    let filter = std::env::args().skip(1).find(|a| !a.starts_with('-')).unwrap_or_default();
    let mut failed = 0;
    macro_rules! run {
        ($($name:ident)*) => {$(
            if stringify!($name).contains(&filter) {
                let t = std::time::Instant::now();
                let ok = std::panic::catch_unwind($name).is_ok();
                failed += !ok as i32;
                println!("test {} ... {} ({} ms)", stringify!($name), if ok { "ok" } else { "FAILED" }, t.elapsed().as_millis());
            }
        )*};
    }
    run!(
        encodings_match_the_system_assembler
        hello_with_printf_arguments
        addresses_in_tables
        aligned_statics
        functions_in_tables
        every_import_reaches_its_function
        calls_and_exit_codes
        main_need_not_be_first
        panics_report_file_and_line
        crashes_report_the_signal
        large_programs
        sizes_around_page_boundaries
        files_are_deterministic_and_named
        a_changed_byte_breaks_the_signature
        mistakes_are_errors
        unused_runtime_and_tables_are_omitted
        functions_with_high_numbers
        branches_out_of_range_are_errors
        child_state
        stdio_may_be_shared_or_swapped
        spawn_errors_are_reported
        pending_c_output_is_not_repeated
        thousands_of_images_do_not_leak
        glibc_symbol_versioning
    );
    println!("{failed} failed");
    std::process::exit((failed > 0) as i32);
}
}

#[cfg(target_arch = "aarch64")]
mod common;

#[cfg(target_arch = "aarch64")]
fn main() {
    arm64_tests::main();
}
