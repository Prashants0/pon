//! `Runtime::PrintF64` and `Runtime::FormatF64` against Rust's own texts.
mod common;
use common::load::Image;
use common::random::Rng;
use pon_codegen::*;
use pon_ir::Ty;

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
    let main = common::Builder::new(0, &[], pon_ir::Ty::Unit);
    let mut main = main;
    main.end(pon_ir::Term::Return(None));
    Image::new(&[(pon_ir::SymId(0), pon_codegen::compile_fn(&main.finish()))], false)
}

/// PON_DECIMALS says how many of each random kind to try.
fn count() -> u64 { std::env::var("PON_DECIMALS").map_or(20_000, |n| n.parse().unwrap()) }

#[test]
fn special_numbers() {
    let image = image();
    for x in [0.0, 1.0, 0.1, 0.3, 1e21, 1e-7, 5e-324, f64::MAX, f64::MIN_POSITIVE, f64::INFINITY, f64::NAN, 9007199254740993.0, 1e22, 1e23] {
        check(&image, x);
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
            _ => (pon_ssa::interp::mask(ty, v), pon_ssa::interp::mask(ty, v).to_string()),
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
    let seed = std::env::var("PON_SEED").map_or(1, |s| s.parse().unwrap());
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
