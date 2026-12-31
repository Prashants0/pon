//! `Runtime::PrintF64` and `Runtime::FormatF64` against Rust's own texts.
#![cfg(target_arch = "aarch64")]
mod common;
use common::load::Image;
use common::random::Rng;
use tovi_codegen::*;
use tovi_ir::Ty;

/// Prints each number with both signs.
fn check(image: &Image, x: f64) {
    for x in [x, -x] {
        let expected = x.to_string();
        let got = image.print_f64(x);
        assert_eq!(std::str::from_utf8(got).unwrap(), expected, "{:#x}", x.to_bits());
        assert_eq!(image.format(FORMAT_F64, x.to_bits(), &mut vec![]), expected, "{:#x}", x.to_bits());
        assert_eq!(image.format(FORMAT_DEBUG, x.to_bits(), &mut vec![]), format!("{x:?}"), "{:#x}", x.to_bits());
    }
}

fn check_fixed(image: &Image, x: f64, digits: usize) {
    for x in [x, -x] {
        let got = image.format(FORMAT_FIXED + digits as u32, x.to_bits(), &mut vec![]).to_string();
        assert_eq!(got, format!("{x:.digits$}"), "{:#x}, {digits} digits", x.to_bits());
    }
}

fn image() -> Image {
    let main = common::Builder::new(0, &[], tovi_ir::Ty::Unit);
    let mut main = main;
    main.end(tovi_ir::Term::Return(None));
    Image::new(&[(tovi_ir::SymId(0), tovi_codegen::compile_fn(&main.finish()))], false)
}

/// TOVI_DECIMALS says how many of each random kind to try.
fn count() -> u64 { std::env::var("TOVI_DECIMALS").map_or(20_000, |n| n.parse().unwrap()) }

#[test]
fn special_numbers() {
    let image = image();
    for x in [
        0.0, 1.0, 0.1, 0.3, 1e21, 1e-7, 5e-324, f64::MAX, f64::MIN_POSITIVE,
        f64::INFINITY, f64::NAN, 9007199254740993.0, 1e22, 1e23,
        f64::from_bits(0x7ff8_0000_0000_0001), f64::from_bits(0x7ff0_0000_0000_0001),
        f64::from_bits(0x7fff_ffff_ffff_ffff),
    ] {
        check(&image, x);
    }
    // Smallest subnormals and limits between fixed and scientific `{:?}` forms.
    for bits in 0u64..=1000 {
        check(&image, f64::from_bits(bits));
    }
    for x in [1e-5f64, 1e-4, 1e15, 1e16, (1u64 << 53) as f64, ((1u64 << 53) - 1) as f64] {
        for near in -20i64..=20 {
            check(&image, f64::from_bits(x.to_bits().wrapping_add_signed(near)));
        }
    }
    // Around every power of two, where the numbers below are denser.
    for bits in (0..52).map(|k| 1u64 << k).chain((1..2047).map(|e| e << 52)) {
        for near in -20..=20 {
            check(&image, f64::from_bits(bits.wrapping_add_signed(near) & !(1 << 63)));
        }
    }
    // Powers of ten, and their neighbours.
    for e in -330..=308 {
        for digits in ["1", "2", "5", "9", "1.5", "9.99999999999999", "1.23456789012345", "9.999999999999999"] {
            let x: f64 = format!("{digits}e{e}").parse().unwrap();
            for x in [x, x.next_up(), x.next_down()] {
                check(&image, x.abs());
            }
        }
    }
}

#[test]
fn fixed_digits() {
    let image = image();
    for x in [0.0, 0.5, 1.5, 2.5, 0.125, 0.045, 1e-300, 5e-324, 1e21, f64::MAX, f64::INFINITY, f64::NAN] {
        for digits in [0, 1, 2, 3, 17, 300, 1100] {
            check_fixed(&image, x, digits);
        }
    }
    let mut r = Rng(9);
    for _ in 0..count() {
        let x = f64::from_bits(r.next());
        check_fixed(&image, x, r.below(30));
        check_fixed(&image, r.below(1 << 30) as f64 / 1024.0, r.below(12));
    }
}

#[test]
fn integers_and_bools() {
    let image = image();
    let check = |ty: Ty, v: u64| {
        // As a register holds it, with garbage where that is allowed.
        let (bits, text) = match ty {
            Ty::Bool => (v & 1, (v & 1 != 0).to_string()),
            Ty::I8 => (v << 32 | v as i8 as u32 as u64, (v as i8).to_string()),
            Ty::I16 => (v << 32 | v as i16 as u32 as u64, (v as i16).to_string()),
            Ty::I32 => (v, (v as i32).to_string()),
            Ty::I64 => (v, (v as i64).to_string()),
            _ => (tovi_ssa::interp::mask(ty, v), tovi_ssa::interp::mask(ty, v).to_string()),
        };
        for debug in [false, true] {
            let mode = format_mode(ty, debug);
            if ty != Ty::F64 {
                assert_eq!(image.format(mode, bits, &mut vec![]), text, "{ty:?}");
            }
        }
    };
    let mut r = Rng(3);
    let near = (0..64).map(|k| 1u64 << k).chain((0..20).map(|k| 10u64.pow(k))).chain([0, 0]);
    let near: Vec<u64> = near.flat_map(|v| (0..20).map(move |d| v.wrapping_add_signed(d - 10))).collect();
    for ty in common::random::TYPES {
        (0..70_000).for_each(|v| check(ty, v));
        near.iter().for_each(|&v| check(ty, v));
        (0..count()).for_each(|_| {
            let v = r.next();
            check(ty, v >> r.below(64));
        });
    }
}

#[test]
fn random_numbers() {
    let image = image();
    let seed = std::env::var("TOVI_SEED").map_or(1, |s| s.parse().unwrap());
    let mut r = Rng(seed);
    for _ in 0..count() {
        let bits = r.next();
        // Any bits; subnormal; few bits, so exact with few digits and often a
        // tie; short decimals; whole numbers; sums of short decimals.
        check(&image, f64::from_bits(bits));
        check(&image, f64::from_bits(bits >> 12 >> r.below(52)));
        check(&image, (bits >> 11) as f64 / 2f64.powi(r.below(80) as i32));
        check(&image, (bits >> 11 >> r.below(40)) as f64 * 2f64.powi(r.below(60) as i32 - 40));
        let digits = 10u64.pow(1 + r.below(17) as u32);
        check(&image, (bits % digits) as f64 / 10f64.powi(r.below(20) as i32));
        check(&image, format!("{}e{}", bits % digits, r.below(600) as i32 - 320).parse().unwrap());
        check(&image, (bits >> r.below(64)) as f64);
        check(&image, (r.below(1000) as f64) * 0.1 + r.below(100) as f64 * 0.01);
    }
}

#[test]
#[ignore]
fn twenty_million_random_f64() {
    use std::fmt::Write;
    let image = image();
    let total: u64 = std::env::var("TOVI_DECIMALS_MILLIONS").map_or(20_000_000, |n| n.parse::<u64>().unwrap() * 1_000_000);
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    let mut buf = [0u8; tovi_ir::FORMAT_ROOM as usize];
    let mut expected = String::with_capacity(64);
    for i in 0..total {
        let bits = r.next();
        let x = f64::from_bits(bits);
        expected.clear();
        write!(&mut expected, "{x}").unwrap();
        let got = image.format_fast(FORMAT_F64, bits, &mut buf);
        assert_eq!(got, expected, "Display mismatch at i={i} bits={bits:#018x}");
        expected.clear();
        write!(&mut expected, "{x:?}").unwrap();
        let got = image.format_fast(FORMAT_DEBUG, bits, &mut buf);
        assert_eq!(got, expected, "Debug mismatch at i={i} bits={bits:#018x}");
    }
    eprintln!("verified {total} random f64 bit patterns ({} Display+Debug checks)", total * 2);
}

fn check_f32(image: &Image, x: f32) {
    for x in [x, -x] {
        let expected = x.to_string();
        let got = image.print_f32(x);
        assert_eq!(std::str::from_utf8(got).unwrap(), expected, "f32 print {:#010x}", x.to_bits());
        assert_eq!(image.format(FORMAT_F32, x.to_bits() as u64, &mut vec![]), expected, "f32 display {:#010x}", x.to_bits());
        assert_eq!(image.format(FORMAT_F32_DEBUG, x.to_bits() as u64, &mut vec![]), format!("{x:?}"), "f32 debug {:#010x}", x.to_bits());
    }
}

#[test]
fn f32_numbers() {
    let image = image();
    for x in [
        0.0f32, 1.0, 0.1, 0.3, 1e20, 1e-7, f32::from_bits(1), f32::from_bits(2),
        f32::MAX, f32::MIN_POSITIVE, f32::INFINITY, f32::NAN, 16777216.0, 16777218.0,
        f32::from_bits(0x7fc0_0001), f32::from_bits(0x7f80_0001), f32::from_bits(0x7fff_ffff),
    ] {
        check_f32(&image, x);
    }
    for bits in 0u32..=1000 {
        check_f32(&image, f32::from_bits(bits));
    }
    for x in [1e-5f32, 1e-4, 1e15, 1e16, (1u32 << 24) as f32, ((1u32 << 24) - 1) as f32] {
        for near in -20i32..=20 {
            check_f32(&image, f32::from_bits(x.to_bits().wrapping_add_signed(near)));
        }
    }
    // Around every power of two.
    for bits in (0..23).map(|k| 1u32 << k).chain((1..255).map(|e| e << 23)) {
        for near in -16i32..=16 {
            check_f32(&image, f32::from_bits(bits.wrapping_add_signed(near) & !(1 << 31)));
        }
    }
    // Powers of ten and their neighbours.
    for e in -46..=38 {
        for digits in ["1", "2", "5", "9", "1.5", "9.999999", "1.234567"] {
            let x: f32 = format!("{digits}e{e}").parse().unwrap();
            for x in [x, x.next_up(), x.next_down()] {
                check_f32(&image, x.abs());
            }
        }
    }
    let mut r = Rng(0x517c_c1b7_2722_0a95);
    for _ in 0..count() {
        let bits = r.next() as u32;
        check_f32(&image, f32::from_bits(bits));
        check_f32(&image, f32::from_bits(bits >> 9 >> r.below(23)));
    }
}

#[test]
#[ignore]
fn twenty_million_random_f32() {
    use std::fmt::Write;
    let image = image();
    let total: u64 = std::env::var("TOVI_DECIMALS_MILLIONS").map_or(20_000_000, |n| n.parse::<u64>().unwrap() * 1_000_000);
    let mut r = Rng(0x517c_c1b7_2722_0a95);
    let mut buf = [0u8; tovi_ir::FORMAT_ROOM as usize];
    let mut expected = String::with_capacity(64);
    for i in 0..total {
        let bits = r.next() as u32;
        let x = f32::from_bits(bits);
        expected.clear();
        write!(&mut expected, "{x}").unwrap();
        let got = image.format_fast(FORMAT_F32, bits as u64, &mut buf);
        assert_eq!(got, expected, "f32 Display mismatch at i={i} bits={bits:#010x}");
        expected.clear();
        write!(&mut expected, "{x:?}").unwrap();
        let got = image.format_fast(FORMAT_F32_DEBUG, bits as u64, &mut buf);
        assert_eq!(got, expected, "f32 Debug mismatch at i={i} bits={bits:#010x}");
    }
    eprintln!("verified {total} random f32 bit patterns ({} Display+Debug checks)", total * 2);
}
