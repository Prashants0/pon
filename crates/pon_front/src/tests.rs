use crate::{FnSig, Names, Prim, Sig, Sigs, Type, lex, scan, suggest};

#[test]
fn fast_body_skipping_agrees_with_the_simple_loop() {
    // Random text rich in the bytes that matter, at every alignment.
    let words: [&[u8]; 24] = [
        b"{", b"}", b"{", b"}", b"\n", b"\"", b"'", b"/", b"//", b"/*", b"*/", b"\\", b"r#\"", b"\"#", b"abc", b"    ",
        b"\n fn ", b"use ", b"\n#[", b"\r\n\t\timpl<", b"'a", b"'{'", b"\xC3\xA9", b"x + y; ",
    ];
    let mut seed = 1u64;
    for round in 0..20_000 {
        let mut s = Vec::new();
        for _ in 0..round % 120 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            s.extend_from_slice(words[(seed >> 33) as usize % words.len()]);
        }
        let (mut a, mut b) = (vec![], vec![]);
        assert_eq!((scan::skip_body(&s, 0, &mut a), &a), (scan::skip_scalar(&s, 0, (1, 0), true, &mut b), &b), "{:?}", String::from_utf8_lossy(&s));
    }
}

#[test]
fn body_skipping_ignores_braces_in_text() {
    for s in [
        "a } b", "{} } b", "\"}\" } b", "\"\\\"}\" } b", "'}' } b", "'\\'' } b", "// }\n } b", "/* } /* } */ } */ } b",
        "r\"}\\\" } b", "r#\"}\"}\"# } b", "'a: loop {} } b", "a / b } b", "\"\\\\\" } b", "br#\"\"}\"# } b", "xr\"\\\"}\" } b",
    ] {
        assert_eq!(scan::skip_body(s.as_bytes(), 0, &mut vec![]).0, Some(s.len() - 2), "{s}");
    }
    assert_eq!(scan::skip_body(b"\n\n\"\n\"/*\n*/ '\n", 0, &mut vec![]), (None, 5));
}

#[test]
fn integers() {
    let ok = |s: &str| lex::parse_int(s.as_bytes()).map(|(v, x)| (v, String::from_utf8(x.to_vec()).unwrap()));
    assert_eq!(ok("1_000"), Ok((1000, "".into())));
    assert_eq!(ok("0xFFi32"), Ok((255, "i32".into())));
    assert_eq!(ok("0b_1_u32"), Ok((1, "u32".into())));
    assert_eq!(ok("0o17usize"), Ok((15, "usize".into())));
    assert_eq!(ok("18446744073709551615"), Ok((u64::MAX as u128, "".into())));
    assert_eq!(ok("340282366920938463463374607431768211455"), Ok((u128::MAX, "".into())));
    assert_eq!(ok("340282366920938463463374607431768211456").unwrap_err().0, "literal-out-of-range");
    assert_eq!(ok("0x").unwrap_err().0, "bad-literal");
    assert_eq!(ok("0b12").unwrap_err().0, "bad-literal");
}

#[test]
fn signature_table() {
    let mut s = Sigs::new();
    assert!(s.lookup("f").is_none());
    let ids: Vec<_> = (0..500).map(|i| s.intern(&format!("name_{i}"))).collect();
    for (i, &id) in ids.iter().enumerate() {
        assert_eq!(s.intern(&format!("name_{i}")), id);
        assert_eq!(s.name(id), format!("name_{i}"));
        assert!(s.lookup(&format!("name_{i}")).is_none(), "no signature yet");
    }
    let sig = Sig::Fn(FnSig { params: vec![Type::Prim(Prim::I32)], ret: Type::Prim(Prim::Bool), has_self: false, generics: None, body: None, fixed: None });
    s.set(ids[7], Some(sig.clone()));
    assert_eq!(s.lookup("name_7"), Some((ids[7], &sig)));
    s.set(ids[7], None);
    assert!(s.lookup("name_7").is_none());
    assert_eq!(s.intern("name_7"), ids[7], "ids outlive signatures");
}

#[test]
fn suggestions_need_one_close_name() {
    let near = |n: &str, c: &[&str]| suggest(n.as_bytes(), c.iter().map(|s| s.as_bytes()));
    assert_eq!(near("cuont", &["count", "total"]).as_deref(), Some("count"));
    assert_eq!(near("cont", &["count", "conc"]), None, "a tie");
    assert_eq!(near("x", &["y"]), None, "too short");
    assert_eq!(near("Total", &["total"]).as_deref(), Some("total"));
    assert_eq!(near("collatz_lenght", &["collatz_length", "main"]).as_deref(), Some("collatz_length"));
}

#[test]
fn names_spread_over_a_table() {
    for (before, after) in [("fn_", ""), ("f", ""), ("item", "_x"), ("a_longer_name_", ""), ("test_case_number_", "_of_all")] {
        let mut used = vec![false; 8192];
        for i in 0..3000 { used[crate::lex::hash(format!("{before}{i}{after}").as_bytes()) as usize & 8191] = true }
        let used = used.iter().filter(|u| **u).count();
        // By chance it would be about 2512.
        assert!(used > 2300, "{before}..{after}: 3000 names in {used} places");
    }
}

#[test]
fn the_quick_search_for_a_few_names_finds_the_same() {
    let (parts, words) = (["a", "ab", "aba", "_", "b9", "›", " ", ";", "é", "aé", "‹", "mod", "\n"], ["a", "ab", "aba", "_", "b9", "é", "aéa", "mod"]);
    let mut seed = 7u64;
    let mut next = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % n };
    for round in 0..400 {
        let text: String = (0..round).map(|_| parts[next(parts.len())]).collect();
        let names = Names::new((0..next(4) + 1).map(|_| words[next(words.len())]));
        let mut slowly = vec![];
        names.find(&text, |i, w| { slowly.push((i as u32, w)); false });
        assert_eq!(names.places(&text), slowly, "{text:?}");
    }
}
