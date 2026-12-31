use crate::{FnSig, Names, Prim, Sig, Sigs, Type, lex, lower_fn, marks, scan, suggest};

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
    let sig = Sig::Fn(FnSig { params: vec![Type::Prim(Prim::I32)], ret: Type::Prim(Prim::Bool), has_self: false, danger: false, typed: false, generics: None, body: None, fixed: None, tracked: false });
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

/// One of each kind of token, and what could run together with others.
const TOKENS: [&str; 86] = [
    "a", "r", "b", "br", "c", "cr", "e", "x1", "_", "_a", "'a", "'r", "'_", "1", "0", "1_", "1u8", "0x1", "0b1", "1.0", "1.", "1e3", "1f32", "\"s\"", "b\"s\"", "r\"s\"", "r#\"s\"#", "br#\"s\"#",
    "'c'", "b'c'", "'\\n'", "fn", "self", "crate", "as", "where", "true", "(", ")", "[", "]", "{", "}", ",", ";", ":", "::", ".", "..", "...", "..=", "->", "=>", "<-", "#", "?", "@", "$", "~",
    "=", "!", "&&", "||", "+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "==", "!=", "<", "<=", ">", ">=", "+=", "-=", "/=", "<<=", ">>=", "&=", "|=",
];
fn lexed(s: &str) -> Vec<(lex::T, &str, u32)> {
    let (mut lx, mut all) = (lex::Lexer::new(s, false), vec![]);
    loop {
        lx.next();
        if lx.tok == lex::T::Eof { return all }
        assert!(lx.tok != lex::T::Bad && all.len() < 99, "{s:?}");
        all.push((lx.tok, &s[lx.start as usize..lx.end as usize], marks::context_of(s.as_bytes(), lx.start)));
    }
}
#[test]
fn tokens_stay_apart() {
    for a in TOKENS {
        for b in TOKENS {
            for (x, y) in [(0, 0), (1, 0), (0, 16), (17, 1), (0x1234, 0xFFFF)] {
                for group in [false, true] {
                    let mut s = String::new();
                    for (t, c) in [(a, x), (b, y)] {
                        if group { marks::open(&mut s, marks::Group::Expr) }
                        if c != 0 { marks::context(&mut s, c) }
                        marks::token(&mut s, t);
                        if group { marks::close(&mut s) }
                    }
                    let all = lexed(&s);
                    let tokens: Vec<_> = all.iter().filter(|t| !matches!(t.0, lex::T::Open | lex::T::Close)).map(|t| (t.1, t.2)).collect();
                    assert_eq!(tokens, [(a, x), (b, y)], "{s:?}");
                    assert_eq!(all.len(), if group { 6 } else { 2 });
                    assert_eq!(lexed(std::str::from_utf8(&marks::plain(s.as_bytes())).unwrap()).iter().map(|t| t.1).collect::<Vec<_>>(), [a, b], "{s:?}");
                }
            }
        }
    }
}
#[test]
fn marks_are_only_between_tokens() {
    let mut s = String::new();
    marks::defined(&mut s, &[(1, 0), (0x20, 0x1F)]);
    marks::context(&mut s, 5);
    marks::token(&mut s, "x");
    let all = lexed(&s);
    assert_eq!(all.iter().map(|t| (t.0, t.2)).collect::<Vec<_>>(), [(lex::T::Defined, 0), (lex::T::Semi, 0), (lex::T::Ident, 5)]);
    assert_eq!(marks::pairs(all[0].1.as_bytes()), [(1, 0), (0x20, 0x1F)]);
    // The same bytes in a text, a character or a comment are nobody's marks.
    for c in ['\u{1}', '\u{2}', '\u{3}', '\u{4}', '\u{10}', '\u{1f}'] {
        for t in [format!("\"{c}\u{10}a\""), format!("r#\"{c}\"#"), format!("b\"{c}\""), format!("'{c}'")] {
            let s = format!("/* {c}\u{10} */ {t} a // {c}\u{10}\n a");
            assert_eq!(lexed(&s).iter().map(|t| (t.1, t.2)).collect::<Vec<_>>(), [(&*t, 0), ("a", 0), ("a", 0)]);
            assert_eq!(marks::plain(t.as_bytes()), t.as_bytes());
        }
        // Elsewhere they are an error in what someone wrote.
        for s in [format!("fn main() {{ {c}\u{10} let a = 1; }}"), format!("{c}fn main() {{}}"), format!("fn main() {{ let {c}\u{11}a = 1; }}")] {
            let found = scan::scan(&s, false).and_then(|items| {
                let mut sigs = Sigs::new();
                for i in &items { let id = sigs.intern(&i.name); sigs.set(id, Some(i.sig.clone())) }
                items.iter().try_for_each(|i| lower_fn(&s[i.start as usize..i.end as usize], i, &sigs).map(|_| ()))
            });
            assert!(found.is_err_and(|d| d[0].message.contains("unexpected character")), "{s:?}");
        }
    }
}

#[test]
fn a_trial_forgets_special_impls_with_their_types() {
    let mut sigs = Sigs::new();
    let sym = sigs.intern("Trait");
    let mut tt = crate::types::Types::new(&sigs);
    let bit = crate::Known::Debug.bit();
    tt.attempt(|tt| {
        tt.new_object(sym, vec![], None, bit, bit, 0);
        assert!(tt.custom_for_some());
        tt.attempt(|tt| { tt.new_object(sym, vec![], None, bit, 0, 0); });
        assert!(tt.custom_for_some());
    });
    tt.new_object(sym, vec![], None, bit, 0, 0);
    assert!(!tt.custom_for_some());
}

#[test]
fn only_one_shot_checks_can_discard_scalar_bodies() {
    let s = "fn f(x: u32) -> u32 { let mut y = x; while y < 5 { y = y.wrapping_add(1); } y }";
    let items = scan::scan(s, false).unwrap();
    let item = &items[0];
    let mut sigs = Sigs::new();
    let id = sigs.intern(&item.name);
    sigs.set(id, Some(item.sig.clone()));
    let full = lower_fn(s, item, &sigs).unwrap();
    assert!(!full.ir.insts.is_empty());
    sigs.omit_call_sites();
    let checked = lower_fn(s, item, &sigs).unwrap();
    assert!(checked.ir.insts.is_empty());
    assert_eq!(checked.uses, full.uses);
    assert_eq!(checked.callees, full.callees);
}

#[test]
fn one_shot_checks_keep_lowering_errors() {
    // Both signatures fit until lowering adds the environment or function
    // address and the hidden result pointer.
    for (s, message) in [
        ("fn f(){let g=|a:u64,b:u64,c:u64,d:u64,e:u64,f:u64,g:u64|(a,b);let _=g(0,1,2,3,4,5,6);}", "the closure, its parameters and result"),
        ("fn f(g:fn(u64,u64,u64,u64,u64,u64,u64,u64)->(u64,u64)){let _=g(0,1,2,3,4,5,6,7);}", "the arguments and result need too many registers"),
    ] {
        let items = scan::scan(s, false).unwrap();
        let item = &items[0];
        let mut sigs = Sigs::new();
        let id = sigs.intern(&item.name);
        sigs.set(id, Some(item.sig.clone()));
        let full = lower_fn(s, item, &sigs).err().unwrap();
        assert!(full[0].message.starts_with(message), "{full:?}");
        sigs.omit_call_sites();
        assert_eq!(lower_fn(s, item, &sigs).err().unwrap(), full);
    }
}
