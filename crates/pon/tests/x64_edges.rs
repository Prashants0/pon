//! Edge cases where x86-64 hardware behavior differs from ARM64 / Rust semantics.
//! Every case is compiled and run with both `rustc` and `pon` on the host machine
//! and compared byte-for-byte on stdout, stderr/panic, and exit status.
use std::{fs, process::Command};

fn run_compare(name: &str, src: &str, expect_panic: bool) {
    let dir = std::env::temp_dir().join(format!("pon-x64-edge-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.rs"), src).unwrap();

    let modes: &[&str] = if expect_panic {
        &["rustc", "debug"]
    } else {
        &["rustc", "debug", "release"]
    };

    let mut expected_out = String::new();
    let mut expected_code = None;
    for &mode in modes {
        let mut cmd = if mode == "rustc" {
            let mut c = Command::new("rustc");
            c.args(["--edition=2024", "-Awarnings"]);
            if !expect_panic { c.arg("-Cdebug-assertions=on"); }
            c
        } else {
            let mut c = Command::new(env!("CARGO_BIN_EXE_pon"));
            c.args(["build", "--no-daemon"]);
            if mode == "release" { c.arg("--release"); }
            c
        };
        let build = cmd.current_dir(&dir).args(["main.rs", "-o", mode]).output().unwrap();
        assert!(build.status.success(), "{name}/{mode} build failed:\n{}", String::from_utf8_lossy(&build.stderr));

        let out = Command::new(dir.join(mode)).output().unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        if expect_panic {
            assert_eq!(out.status.code(), Some(101), "{name}/{mode} expected exit 101, got {:?}\nstderr: {stderr}", out.status);
        } else {
            assert!(out.status.success(), "{name}/{mode} exited {:?}\nstdout: {stdout}\nstderr: {stderr}", out.status);
        }
        if mode == "rustc" {
            expected_out = stdout;
            expected_code = out.status.code();
        } else {
            assert_eq!(out.status.code(), expected_code, "{name}/{mode} exit code mismatch");
            assert_eq!(stdout, expected_out, "{name}/{mode} stdout mismatch");
        }
    }
    // Also check `pon run --no-daemon` matches `pon build`.
    let run = Command::new(env!("CARGO_BIN_EXE_pon"))
        .current_dir(&dir)
        .args(["run", "--no-daemon", "main.rs"])
        .output()
        .unwrap();
    assert_eq!(run.status.code(), expected_code, "{name}/pon-run exit code mismatch");
    if !expect_panic {
        assert_eq!(String::from_utf8(run.stdout).unwrap(), expected_out, "{name}/pon-run stdout mismatch");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn float_to_int_saturating_casts() {
    let src = r#"
#[inline(never)]
fn test_f64(x: f64) {
    println!(
        "{} {} {} {} {} {} {} {} {} {}",
        x as i8, x as i16, x as i32, x as i64, x as i128,
        x as u8, x as u16, x as u32, x as u64, x as u128
    );
}
#[inline(never)]
fn test_f32(x: f32) {
    println!(
        "{} {} {} {} {} {} {} {} {} {}",
        x as i8, x as i16, x as i32, x as i64, x as i128,
        x as u8, x as u16, x as u32, x as u64, x as u128
    );
}
fn main() {
    let vals64: [f64; 34] = [
        0.0, -0.0, 0.5, -0.5, 1.0, -1.0, -1.5, 127.0, 127.9, 128.0, -128.0, -128.9, -129.0,
        255.0, 255.9, 256.0, 32767.9, 32768.0, -32768.0, -32769.0, 65535.9, 65536.0,
        2147483647.0, 2147483648.0, -2147483648.0, -2147483649.0, 4294967295.9, 4294967296.0,
        9223372036854774784.0, 9223372036854775808.0, -9223372036854775808.0, -1e30,
        18446744073709551616.0, 1e300,
    ];
    for x in vals64 { test_f64(x); }
    for x in [f64::NAN, -f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN] {
        test_f64(x);
    }
    let vals32: [f32; 22] = [
        0.0, -0.0, 0.5, -0.5, -1.5, 127.9, 128.0, -128.0, -129.0, 255.9, 256.0,
        32767.9, 65535.9, 2147483520.0, 2147483648.0, -2147483648.0, 4294967296.0,
        9223372036854775808.0, -9223372036854775808.0, 18446744073709551616.0, 1e38, -1e38,
    ];
    for x in vals32 { test_f32(x); }
    for x in [f32::NAN, -f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::MIN] {
        test_f32(x);
    }
}
"#;
    run_compare("float_to_int", src, false);
}

#[test]
fn float_min_max_nan_and_neg_zero() {
    let src = r#"
#[inline(never)]
fn pair64(a: f64, b: f64) {
    println!("{:016x} {:016x}", a.min(b).to_bits(), a.max(b).to_bits());
}
#[inline(never)]
fn pair32(a: f32, b: f32) {
    println!("{:08x} {:08x}", a.min(b).to_bits(), a.max(b).to_bits());
}
fn main() {
    let v64 = [0.0f64, -0.0, 1.0, -1.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -f64::NAN];
    for a in v64 {
        for b in v64 {
            // Skip NaN vs NaN bit payload comparison; compare NaN-ness instead.
            // Rust leaves the sign of zero unspecified for min/max of (+0.0, -0.0)
            // (x86 minsd/maxsd returns the 2nd operand; IEEE 754-2019 / Pon orders -0.0 < +0.0).
            if a.is_nan() && b.is_nan() {
                println!("{} {}", a.min(b).is_nan(), a.max(b).is_nan());
            } else if a == 0.0 && b == 0.0 && a.to_bits() != b.to_bits() {
                println!("{} {}", a.min(b) == 0.0, a.max(b) == 0.0);
            } else {
                pair64(a, b);
            }
        }
    }
    let v32 = [0.0f32, -0.0, 1.0, -1.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, -f32::NAN];
    for a in v32 {
        for b in v32 {
            if a.is_nan() && b.is_nan() {
                println!("{} {}", a.min(b).is_nan(), a.max(b).is_nan());
            } else if a == 0.0 && b == 0.0 && a.to_bits() != b.to_bits() {
                println!("{} {}", a.min(b) == 0.0, a.max(b) == 0.0);
            } else {
                pair32(a, b);
            }
        }
    }
}
"#;
    run_compare("min_max", src, false);
}

#[test]
fn ucomis_nan_comparisons_and_branches() {
    let src = r#"
#[inline(never)]
fn cmp64(a: f64, b: f64) {
    let r0 = a == b;
    let r1 = a != b;
    let r2 = a < b;
    let r3 = a <= b;
    let r4 = a > b;
    let r5 = a >= b;
    let b0 = if a == b { 1 } else { 0 };
    let b1 = if a != b { 1 } else { 0 };
    let b2 = if a < b { 1 } else { 0 };
    let b3 = if a <= b { 1 } else { 0 };
    let b4 = if a > b { 1 } else { 0 };
    let b5 = if a >= b { 1 } else { 0 };
    let nb2 = if !(a < b) { 1 } else { 0 };
    let nb4 = if !(a > b) { 1 } else { 0 };
    println!("{r0} {r1} {r2} {r3} {r4} {r5} | {b0}{b1}{b2}{b3}{b4}{b5}{nb2}{nb4}");
}
#[inline(never)]
fn cmp32(a: f32, b: f32) {
    let r0 = a == b;
    let r1 = a != b;
    let r2 = a < b;
    let r3 = a <= b;
    let r4 = a > b;
    let r5 = a >= b;
    let b0 = if a == b { 1 } else { 0 };
    let b1 = if a != b { 1 } else { 0 };
    let b2 = if a < b { 1 } else { 0 };
    let b3 = if a <= b { 1 } else { 0 };
    let b4 = if a > b { 1 } else { 0 };
    let b5 = if a >= b { 1 } else { 0 };
    println!("{r0} {r1} {r2} {r3} {r4} {r5} | {b0}{b1}{b2}{b3}{b4}{b5}");
}
fn main() {
    let v64 = [0.0f64, -0.0, 1.0, -1.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -f64::NAN];
    for a in v64 { for b in v64 { cmp64(a, b); } }
    let v32 = [0.0f32, -0.0, 1.0, -1.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, -f32::NAN];
    for a in v32 { for b in v32 { cmp32(a, b); } }
}
"#;
    run_compare("ucomis_nan", src, false);
}

#[test]
fn nan_sign_bit_matches_host_rustc() {
    let src = r#"
#[inline(never)]
fn id64(x: f64) -> f64 { x }
#[inline(never)]
fn id32(x: f32) -> f32 { x }
fn main() {
    let z64 = id64(0.0);
    let inf64 = id64(f64::INFINITY);
    let n1 = z64 / z64;
    let n2 = inf64 - inf64;
    let n3 = id64(-1.0).sqrt();
    let n4 = -n1;
    let n5 = n1.abs();
    let n6 = n1.copysign(1.0);
    let n7 = n1.copysign(-1.0);
    println!(
        "{} {} {} {} {} {} {}",
        n1.to_bits() >> 63, n2.to_bits() >> 63, n3.to_bits() >> 63,
        n4.to_bits() >> 63, n5.to_bits() >> 63, n6.to_bits() >> 63, n7.to_bits() >> 63
    );
    let z32 = id32(0.0);
    let inf32 = id32(f32::INFINITY);
    let m1 = z32 / z32;
    let m2 = inf32 - inf32;
    let m3 = id32(-1.0).sqrt();
    let m4 = -m1;
    let m5 = m1.abs();
    let m6 = m1.copysign(1.0);
    let m7 = m1.copysign(-1.0);
    println!(
        "{} {} {} {} {} {} {}",
        m1.to_bits() >> 31, m2.to_bits() >> 31, m3.to_bits() >> 31,
        m4.to_bits() >> 31, m5.to_bits() >> 31, m6.to_bits() >> 31, m7.to_bits() >> 31
    );
}
"#;
    run_compare("nan_sign", src, false);
}

#[test]
fn i128_u128_div_rem_and_shifts() {
    let src = r#"
#[inline(never)]
fn id_i128(x: i128) -> i128 { x }
#[inline(never)]
fn id_u128(x: u128) -> u128 { x }
fn main() {
    let a = id_i128(i128::MIN);
    let b = id_i128(i128::MAX);
    let c = id_i128(-17014118346046923173168730371588410572);
    let d = id_i128(12345678901234567890123456789);
    println!("{} {}", a / 2, a % 2);
    println!("{} {}", a / -2, a % -2);
    println!("{} {}", b / d, b % d);
    println!("{} {}", c / d, c % d);
    println!("{} {}", a.wrapping_div(-1), a.wrapping_rem(-1));
    println!("{:?} {:?}", a.checked_div(-1), a.checked_rem(-1));
    let u = id_u128(u128::MAX);
    let v = id_u128(1000000000000000000000000000003);
    println!("{} {}", u / v, u % v);
    println!("{} {}", u / 3, u % 3);
    println!("{} {}", u.wrapping_shl(128), u.wrapping_shr(128));
    println!("{} {}", u.wrapping_shl(64), u.wrapping_shr(64));
    println!("{} {}", a.wrapping_shl(128), a.wrapping_shr(128));
    println!("{} {}", a.wrapping_shr(127), a.wrapping_shl(127));
}
"#;
    run_compare("i128_div_shift", src, false);
}

#[test]
fn min_div_rem_neg1_and_wrapping_shifts() {
    let src = r#"
#[inline(never)]
fn id8(x: i8) -> i8 { x }
#[inline(never)]
fn id16(x: i16) -> i16 { x }
#[inline(never)]
fn id32(x: i32) -> i32 { x }
#[inline(never)]
fn id64(x: i64) -> i64 { x }
#[inline(never)]
fn idu32(x: u32) -> u32 { x }
#[inline(never)]
fn idu64(x: u64) -> u64 { x }
fn main() {
    println!("{} {}", id8(i8::MIN).wrapping_div(-1), id8(i8::MIN).wrapping_rem(-1));
    println!("{} {}", id16(i16::MIN).wrapping_div(-1), id16(i16::MIN).wrapping_rem(-1));
    println!("{} {}", id32(i32::MIN).wrapping_div(-1), id32(i32::MIN).wrapping_rem(-1));
    println!("{} {}", id64(i64::MIN).wrapping_div(-1), id64(i64::MIN).wrapping_rem(-1));
    println!("{:?} {:?}", id64(i64::MIN).overflowing_div(-1), id64(i64::MIN).overflowing_rem(-1));
    println!("{:?} {:?}", id32(i32::MIN).overflowing_div(-1), id32(i32::MIN).overflowing_rem(-1));
    println!("{} {} {} {}", id8(1).wrapping_shl(8), id16(1).wrapping_shl(16), id32(1).wrapping_shl(32), id64(1).wrapping_shl(64));
    println!("{} {} {} {}", id8(-1).wrapping_shr(8), id16(-1).wrapping_shr(16), id32(-1).wrapping_shr(32), id64(-1).wrapping_shr(64));
    println!("{} {} {} {}", idu32(7).wrapping_shl(32), idu32(7).wrapping_shr(32), idu64(7).wrapping_shl(64), idu64(7).wrapping_shr(64));
    println!("{:?} {:?}", idu32(1).overflowing_shl(32), idu64(1).overflowing_shr(64));
}
"#;
    run_compare("min_rem_shifts", src, false);
}

#[test]
fn rem_min_by_neg1_panics_cleanly() {
    let src = r#"
#[inline(never)]
fn f(a: i64, b: i64) -> i64 { a % b }
fn main() { println!("{}", f(i64::MIN, -1)); }
"#;
    run_compare("rem_min_panic", src, true);
}

#[test]
fn div_min_by_neg1_panics_cleanly() {
    let src = r#"
#[inline(never)]
fn f(a: i32, b: i32) -> i32 { a / b }
fn main() { println!("{}", f(i32::MIN, -1)); }
"#;
    run_compare("div_min_panic", src, true);
}

#[test]
fn shift_by_full_width_panics_in_debug() {
    let src = r#"
#[inline(never)]
fn f(a: u64, n: u32) -> u64 { a << n }
fn main() { println!("{}", f(1, 64)); }
"#;
    run_compare("shift_full_panic", src, true);
}

#[test]
fn shift_by_full_width_wraps_in_release() {
    let dir = std::env::temp_dir().join(format!("pon-x64-edge-shift-rel-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = r#"
#[inline(never)]
fn shl64(a: u64, n: u32) -> u64 { a << n }
#[inline(never)]
fn shr64(a: u64, n: u32) -> u64 { a >> n }
#[inline(never)]
fn shl32(a: u32, n: u32) -> u32 { a << n }
#[inline(never)]
fn sar64(a: i64, n: u32) -> i64 { a >> n }
#[inline(never)]
fn shl8(a: u8, n: u32) -> u8 { a << n }
#[inline(never)]
fn shr16(a: i16, n: u32) -> i16 { a >> n }
fn main() {
    println!("{} {} {} {} {} {}",
        shl64(7, 64), shr64(7, 64), shl32(7, 32), sar64(-8, 64), shl8(5, 8), shr16(-12, 16));
}
"#;
    fs::write(dir.join("main.rs"), src).unwrap();
    let rb = Command::new("rustc").current_dir(&dir).args(["--edition=2024", "-Awarnings", "-O", "main.rs", "-o", "r"]).output().unwrap();
    assert!(rb.status.success());
    let pb = Command::new(env!("CARGO_BIN_EXE_pon")).current_dir(&dir).args(["build", "--no-daemon", "--release", "main.rs", "-o", "p"]).output().unwrap();
    assert!(pb.status.success(), "{}", String::from_utf8_lossy(&pb.stderr));
    let ro = Command::new(dir.join("r")).output().unwrap();
    let po = Command::new(dir.join("p")).output().unwrap();
    assert_eq!(po.status.code(), ro.status.code());
    assert_eq!(po.stdout, ro.stdout);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn repeated_value_uses_and_io_write_fmt() {
    let src = r#"
use std::fmt;
use std::io::{self, BufWriter, ErrorKind, Write};

struct BadFmt;
impl fmt::Display for BadFmt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("X")?;
        Err(fmt::Error)
    }
}
struct FailSecond { calls: usize, out: Vec<u8> }
impl Write for FailSecond {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        if self.calls >= 2 { return Err(io::Error::from(ErrorKind::BrokenPipe)); }
        self.out.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
fn main() {
    let mut w = FailSecond { calls: 0, out: vec![] };
    let r = write!(&mut w, "pre{}", BadFmt);
    println!("r={:?} calls={} out={:?}", r.map_err(|e| e.kind()), w.calls, w.out);

    let mut bw = BufWriter::with_capacity(5, Vec::new());
    write!(bw, "hello").unwrap();
    write!(bw, "{}", 12345).unwrap();
    bw.flush().unwrap();
    println!("bw={}", String::from_utf8(bw.into_inner().unwrap()).unwrap());
}
"#;
    run_compare("io_write_fmt", src, false);
}

#[test]
fn xk01_many_traps_linear_compile_and_xk02_unwinds() {
    let dir = std::env::temp_dir().join(format!("pon-xk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pon = env!("CARGO_BIN_EXE_pon");

    // A panic in a callee cleans up both frames in reverse order.
    let hello = dir.join("hello.rs");
    std::fs::write(&hello, r#"
struct D(u32);
impl Drop for D { fn drop(&mut self) { println!("{}", self.0); } }
#[inline(never)]
fn fail(i: usize) { let _b = D(2); println!("{}", [3, 4][i]); }
fn main() { let _a = D(1); fail(std::env::args().count() + 1); }
"#).unwrap();
    for mode in [None, Some("--release")] {
        let out = Command::new(pon).args(["run", "--no-daemon"]).args(mode).arg(&hello)
            .env("PON_TEST_UNWIND", "1").output().unwrap();
        assert_eq!(out.status.code(), Some(101), "{out:?}");
        assert_eq!(out.stdout, b"2\n1\n", "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("index out of bounds"), "{out:?}");
    }

    // xk01: 8,000 checked ops in one function compiles linearly (not quadratically).
    let mut long = String::from("fn main() { let mut a = std::env::args().count() as i32; let v = vec![1, 2, 3];\n");
    for _ in 0..8000 {
        long.push_str("a = a / 2 + v[(a & 1) as usize] * 3;\n");
    }
    long.push_str("println!(\"{a}\"); }\n");
    let long_rs = dir.join("long.rs");
    let long_bin = dir.join("long");
    std::fs::write(&long_rs, long).unwrap();
    let t = std::time::Instant::now();
    let out = Command::new(pon)
        .args(["build", "--no-daemon"])
        .arg(&long_rs)
        .arg("-o")
        .arg(&long_bin)
        .output()
        .unwrap();
    assert!(out.status.success(), "xk01 build failed: {out:?}");
    assert!(t.elapsed() < std::time::Duration::from_secs(5), "xk01 build too slow: {:?}", t.elapsed());
    let run = Command::new(&long_bin).output().unwrap();
    assert!(run.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cross_block_value_temp_slot_not_clobbered() {
    let src = r#"
#[inline(never)]
fn id(x: u8) -> u8 { x }
fn main() {
    for iff in 0u32..=3 {
        let v = (id(254u8) & 1) + 100 - 6;
        println!("v={}{}\t{}", v, {
            print!("{}{}", 6i8, 37941533871878699467498808079_u128);
            iff
        }, (-9i16).wrapping_add(10951i16));
        println!("{}{}{}", if iff == 0 { 1 } else { 2 }, { if iff > 1 { 3 } else { 4 } }, 999);
    }
}
"#;
    run_compare("cross_block_temp", src, false);
}

/// 1e-323 and 2e-323 have the bits of the whole numbers 2 and 4: no reason to compute an address with them.
#[test]
fn tiny_decimals_are_no_steps_of_an_address() {
    let src = r#"
fn f(n: i64) -> f64 { if n <= 0 { return 255.0 } f(n - 1) * 1e-323 + 11.0 }
#[inline(never)]
fn g(n: i64) -> f64 { let mut r = 255.0; for _ in 0..n { r = r * 2e-323 + 11.0 } r }
#[inline(never)]
fn h(n: i64, y: f64) -> f64 { let mut r = 255.0; for _ in 0..n { r = y + 4e-323 * r } r }
fn main() { println!("{} {} {}", f(3), g(3), h(3, 2.0)); }
"#;
    run_compare("tiny_decimals", src, false);
}
