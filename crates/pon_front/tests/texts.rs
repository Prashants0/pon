//! Random texts, compared, searched, cut and put together, against what `std` says. What is
//! looked for is written into the program once and held in a String once, because the two are
//! compiled in different ways. Lengths are around those where the ways change: 0 to 40 bytes.
mod common;
use common::*;
use std::fmt::Write;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ z >> 31) % n as u64) as usize
    }
}
/// Few letters, so that parts occur more than once.
const LETTERS: [char; 8] = ['a', 'b', '\n', '`', 'é', '\u{1}', '€', '😀'];
fn text(r: &mut Rng, most: usize) -> String {
    let (n, kinds) = (r.below(most + 1), 1 + r.below(LETTERS.len()));
    (0..n).map(|_| LETTERS[if r.below(3) > 0 { 0 } else { r.below(kinds) }]).collect()
}
/// Often a part of `a`, sometimes with a letter changed.
fn part(r: &mut Rng, a: &str) -> String {
    let list: Vec<char> = a.chars().collect();
    let from = [0, r.below(list.len() + 1)][r.below(2)];
    let to = [list.len(), from + r.below(list.len() - from + 1), (from + 1).min(list.len())][r.below(3)];
    let mut p = list[from..to].to_vec();
    if !p.is_empty() && r.below(3) == 0 { let i = r.below(p.len()); p[i] = LETTERS[r.below(LETTERS.len())] }
    if r.below(8) == 0 { text(r, 20) } else { p.into_iter().collect() }
}

fn all<'a>(parts: impl Iterator<Item = &'a str>) -> String { parts.map(|p| format!("{p:?} ")).collect() }

fn case(r: &mut Rng, src: &mut String, want: &mut String, n: usize) {
    let a = text(r, 40);
    let b = part(r, &a);
    let c = LETTERS[r.below(LETTERS.len())];
    writeln!(src, "fn t{n}() {{\n    let a = {a:?}.to_string();\n    let v = {b:?}.to_string();").unwrap();
    let mut both = |code: &str, value: String| {
        for with in ["v.as_str()".to_string(), format!("{b:?}")] {
            let code = code.replace('$', &with);
            if code.starts_with("for ") { writeln!(src, "    {code} {{ print!(\"{{:?}} \", p); }} println!();") } else { writeln!(src, "    println!(\"{{:?}}\", {code});") }.unwrap();
            writeln!(want, "{value}").unwrap();
        }
    };
    let s = b.as_str();
    both("a.as_str() == $", format!("{:?}", a == s));
    both("$ != a.as_str()", format!("{:?}", a != s));
    both("a.starts_with($)", format!("{:?}", a.starts_with(s)));
    both("a.ends_with($)", format!("{:?}", a.ends_with(s)));
    both("a.contains($)", format!("{:?}", a.contains(s)));
    both("a.find($)", format!("{:?}", a.find(s)));
    both("a.rfind($)", format!("{:?}", a.rfind(s)));
    both("a.strip_prefix($)", format!("{:?}", a.strip_prefix(s)));
    both("a.strip_suffix($)", format!("{:?}", a.strip_suffix(s)));
    both("a.split_once($)", format!("{:?}", a.split_once(s)));
    both("a.replace($, \"xy\")", format!("{:?}", a.replace(s, "xy")));
    both("for p in a.split($)", all(a.split(s)));
    both(&format!("a.find({c:?})"), format!("{:?}", a.find(c)));
    both(&format!("a.contains({c:?})"), format!("{:?}", a.contains(c)));
    both(&format!("a.starts_with({c:?})"), format!("{:?}", a.starts_with(c)));
    both(&format!("a.ends_with({c:?})"), format!("{:?}", a.ends_with(c)));
    both(&format!("for p in a.split({c:?})"), all(a.split(c)));
    both(&format!("a.rfind({c:?})"), format!("{:?}", a.rfind(c)));
    both(&format!("a.rfind(|x: char| x == {c:?})"), format!("{:?}", a.rfind(c)));
    both(&format!("for p in a.rsplit({c:?})"), all(a.rsplit(c)));
    both(&format!("(a.chars().count(), a.matches({c:?}).count(), a.matches($).count())"), format!("{:?}", (a.chars().count(), a.matches(c).count(), a.matches(s).count())));
    both("for p in a.lines()", all(a.lines()));
    let other = part(r, &a);
    writeln!(src, "    println!(\"{{}}\", match a.as_str() {{ {} _ => 9 }});", if other == b { format!("{b:?} => 1,") } else { format!("{b:?} => 1, {other:?} => 2,") }).unwrap();
    writeln!(want, "{}", if a == b { 1 } else if a == other { 2 } else { 9 }).unwrap();
    writeln!(src, "    let mut s = v.clone(); s.push_str(&a); s.push_str({b:?}); s += v.as_str(); println!(\"{{:?}}\", s);").unwrap();
    writeln!(want, "{:?}", format!("{b}{a}{b}{b}")).unwrap();
    // One character at a time, and in between.
    writeln!(src, "    let mut s = String::new(); for c in a.chars() {{ s.push(c); s.push({c:?}); s.push_str({b:?}); }} s.insert(0, {c:?}); s.insert_str({}, v.as_str()); println!(\"{{:?}}\", s);\n}}", c.len_utf8()).unwrap();
    writeln!(want, "{:?}", format!("{c}{b}{}", a.chars().map(|x| format!("{x}{c}{b}")).collect::<String>())).unwrap();
}

#[test]
fn as_std_says() {
    let mut r = Rng(1);
    for round in 0..40 {
        let (mut src, mut want) = (String::new(), String::new());
        for n in 0..15 { case(&mut r, &mut src, &mut want, n) }
        src += "fn main() {\n";
        for n in 0..15 { writeln!(src, "    t{n}();").unwrap() }
        src += "}\n";
        let p = match compile(&src) { Ok(p) => p, Err(d) => panic!("{src}\n{}", d.iter().map(|d| format!("{} {}\n", d.message, &src[d.start as usize..d.end as usize])).collect::<String>()) };
        let (out, _) = run(&p, "main", 200_000_000);
        for (i, (o, w)) in out.lines().zip(want.lines()).enumerate() { assert_eq!(o, w, "round {round}, line {i} of the output of\n{src}") }
        assert_eq!(out.len(), want.len());
    }
}

#[test]
fn text_lengths_and_appends() {
    let src = r#"
fn add(out: &mut String, n: u64) { out.push_str(&n.to_string()); }
fn kind(s: &str, first: bool) -> i32 {
    match s {
        "a" | "b" if first => 1,
        "é" => 2,
        "" => 3,
        "b" => 4,
        "一" | "long name with spaces" => 5,
        _ => 6,
    }
}
fn main() {
    let mut s = "x".to_string();
    add(&mut s, u64::MAX);
    s += &i64::MIN.to_string();
    let t = s + &'一'.to_string() + &false.to_string();
    println!("{t}");
    for w in ["a", "b", "é", "一", "long name with spaces", "abc", ""] {
        println!("{} {}", kind(w, true), kind(w, false));
    }
    for w in " \t\u{b}\u{c}é\u{2000}一\u{85}foo\u{a0} ".split_whitespace() { println!("{w}"); }
    println!("{:?}", "abaaaaababaaababaaaaaaab".find("aaaaaaab"));
}
"#;
    let p = compile(src).unwrap_or_else(|d| panic!("{d:#?}"));
    let (out, _) = run(&p, "main", 200_000);
    assert_eq!(out, format!("x{}{}一false\n1 6\n1 4\n2 2\n5 5\n5 5\n6 6\n3 3\né\n一\nfoo\nSome(16)\n", u64::MAX, i64::MIN));
}
